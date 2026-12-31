//! The display planes of a present, drawn into the window's back buffer.
//!
//! The title hands the display one or two planes with each present
//! (`frame_end`): its back buffer, and, where its video settings ask for a
//! user interface of its own size (its Series S preset does), a second
//! back buffer that its HUD phase draws the whole interface into: start
//! screen, menus, map, HUD (`pass_rphase_hud_postfx_q`; with one plane it
//! draws the interface into a target of its own and lays that over its
//! back buffer itself). Each plane covers the whole screen (the placement
//! it passes is the constant 0, 0, 1, 1) whatever its size, and the
//! console's display lays them over each other.
//!
//! The window's back buffer has the first plane's resolution. Later planes
//! are sampled over the full buffer and blended in the order the title
//! gives them, so a 4K interface scales to a 1080p scene. The interface is
//! premultiplied by its alpha when drawn into its cleared target, so the
//! composition uses blend factors one and one minus source alpha.
//!
//! Not read in the title: the blend its own one-plane path uses for the
//! same picture, and the order under an HDR output mode, where `frame_end`
//! gives the interface first (the layer reports no such mode).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const SOURCE: &str = concat!(include_str!("transfer.hlsl"), r#"
Texture2D<float4> plane : register(t0);
SamplerState stretch : register(s0);
cbuffer Params : register(b0) {
    float paper_white_nits;
    uint flags;
    float reduction;
    float inv_w;
    float inv_h;
    float v_denoise;
    float v_clarity;
    float v_contrast;
    float v_vibrance;
    float v_warmth;
    float v_split_pos;
    float u_dehaze;
    float u_aqua;
    float u_sky;
    float u_foliage;
    float u_bloom;
    float u_golden;
    float t1_denoise;
    float t1_clarity;
    float t1_contrast;
    float t1_vibrance;
    float t1_warmth;
};
struct Corner {
    float4 at : SV_Position;
    float2 uv : TEXCOORD0;
};
Corner corner(uint i : SV_VertexID) {
    Corner c;
    c.uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    c.at = float4(c.uv.x * 2.0 - 1.0, 1.0 - c.uv.y * 2.0, 0.0, 1.0);
    return c;
}
float4 correct_scene(Corner c) : SV_Target {
    float4 col = plane.Sample(stretch, c.uv);
    if (reduction > 0.0) {
        bool hdr = (flags & 1u) != 0u;
        bool srgb_view = (flags & 4u) != 0u;
        float3 rgb = hdr ? pq_to_nits(col.rgb) : (srgb_view ? col.rgb : srgb_to_linear(col.rgb));
        // Only neutralise the excess shared by red and green. Limit the
        // blue lift to 30% of its light so saturated yellows stay yellow.
        float lift = reduction * clamp(min(rgb.r, rgb.g) - rgb.b, 0.0, 0.30 * rgb.b);
        // Subtract the added luminance in BT.2020 or BT.709, respectively.
        rgb += lift * (float3(0.0, 0.0, 1.0) - (hdr ? 0.0593 : 0.0722));
        if (lift > 0.0 || srgb_view)
            col.rgb = hdr ? nits_to_pq(rgb) : linear_to_srgb(rgb);
    }
    return col;
}
float3 bw_to_lin(float3 raw, bool hdr, bool srgb_view, float hdr_scale) {
    if (hdr) return max(pq_to_nits(raw) / hdr_scale, 0.0);
    return srgb_view ? max(raw, 0.0) : srgb_to_linear(saturate(raw));
}
float3 bw_from_lin(float3 lin, bool hdr, float hdr_scale) {
    if (hdr) return nits_to_pq(max(lin, 0.0) * hdr_scale);
    return linear_to_srgb(saturate(lin));
}
float bw_luma(float3 lin, bool hdr) {
    float3 w = hdr ? float3(0.2627, 0.6780, 0.0593) : float3(0.2126, 0.7152, 0.0722);
    return max(dot(lin, w), 0.0);
}
float4 vision_scene(Corner c) : SV_Target {
    bool hdr = (flags & 1u) != 0u;
    bool srgb_view = (flags & 4u) != 0u;
    bool split_on = (flags & 8u) != 0u;
    float hdr_scale = max(paper_white_nits, 80.0);
    float4 col = plane.Sample(stretch, c.uv);

    if (split_on) {
        float edge = clamp(inv_w * 1.5, 0.0010, 0.0030);
        if (abs(c.uv.x - v_split_pos) <= edge) {
            float3 line_rgb = hdr ? nits_to_pq(float3(1.0, 1.0, 1.0) * hdr_scale * 1.15) : float3(0.92, 0.95, 1.0);
            return float4(line_rgb, col.a);
        }
        if (c.uv.x < v_split_pos) {
            if (srgb_view && !hdr) col.rgb = linear_to_srgb(saturate(col.rgb));
            return col;
        }
    }

    float3 lin = bw_to_lin(col.rgb, hdr, srgb_view, hdr_scale);
    float2 dx = float2(inv_w, 0.0);
    float2 dy = float2(0.0, inv_h);

    // Stage 1: Edge-preserving anti-dither bilateral de-noise + 1px taps shared with clarity
    bool need_taps = (v_denoise > 0.001) || (v_clarity > 0.001);
    float3 n_lin = lin, s_lin = lin, e_lin = lin, w_lin = lin;
    if (need_taps) {
        n_lin = bw_to_lin(plane.Sample(stretch, c.uv - dy).rgb, hdr, srgb_view, hdr_scale);
        s_lin = bw_to_lin(plane.Sample(stretch, c.uv + dy).rgb, hdr, srgb_view, hdr_scale);
        e_lin = bw_to_lin(plane.Sample(stretch, c.uv + dx).rgb, hdr, srgb_view, hdr_scale);
        w_lin = bw_to_lin(plane.Sample(stretch, c.uv - dx).rgb, hdr, srgb_view, hdr_scale);
    }
    if (v_denoise > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln = sqrt(bw_luma(n_lin, hdr));
        float ls = sqrt(bw_luma(s_lin, hdr));
        float le = sqrt(bw_luma(e_lin, hdr));
        float lw = sqrt(bw_luma(w_lin, hdr));
        float sigma = 0.032 + 0.052 * v_denoise;
        float inv_s2 = 1.0 / (sigma * sigma);
        float wn = exp(-((ln - lc) * (ln - lc)) * inv_s2);
        float ws = exp(-((ls - lc) * (ls - lc)) * inv_s2);
        float we = exp(-((le - lc) * (le - lc)) * inv_s2);
        float ww = exp(-((lw - lc) * (lw - lc)) * inv_s2);
        float wsum = 1.0 + wn + ws + we + ww;
        float3 smooth_lin = (lin + n_lin * wn + s_lin * ws + e_lin * we + w_lin * ww) / wsum;
        lin = lerp(lin, smooth_lin, v_denoise * 0.68);
    }

    // Stage 2: Luma-only micro-contrast & anti-ringing clarity (zero colored halos)
    if (v_clarity > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln = sqrt(bw_luma(n_lin, hdr));
        float ls = sqrt(bw_luma(s_lin, hdr));
        float le = sqrt(bw_luma(e_lin, hdr));
        float lw = sqrt(bw_luma(w_lin, hdr));
        float avg4 = 0.25 * (ln + ls + le + lw);
        float mn = min(lc, min(min(ln, ls), min(le, lw)));
        float mx = max(lc, max(max(ln, ls), max(le, lw)));
        float lobe = max(mx - mn, 0.0);
        // Anti-ringing clamp bounds fine sharpen proportionally to local contrast
        float fine = clamp(lc - avg4, -0.35 * lobe, 0.35 * lobe);

        // Wide diagonal taps (2.5 px) for genuine 3D local micro-contrast
        float2 d2 = float2(inv_w * 2.5, inv_h * 2.5);
        float l_ne = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, c.uv + float2(d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_nw = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, c.uv + float2(-d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_se = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, c.uv + float2(d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_sw = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, c.uv + float2(-d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float wide = clamp(lc - 0.25 * (l_ne + l_nw + l_se + l_sw), -0.10, 0.10);

        float shadow_guard = smoothstep(0.03, 0.16, lc);
        float hi_guard = 1.0 / (1.0 + 0.30 * lc * lc);
        float delta_p = v_clarity * shadow_guard * hi_guard * (fine * 0.95 + wide * 0.42);
        float new_p = max(lc + delta_p, 0.0);
        float scale = (lc > 1e-4) ? ((new_p * new_p) / max(lc * lc, 1e-5)) : 1.0;
        lin *= clamp(scale, 0.65, 1.55);
    }

    // Stage 3: Filmic black-point dehaze & highlight-safe S-curve contrast
    if (v_contrast > 0.001) {
        float l0 = bw_luma(lin, hdr);
        float dehaze = 0.014 * v_contrast * exp(-l0 * 5.0);
        float l_dh = max(l0 - dehaze, 0.0);
        // Smooth S-curve around mid-grey (0.18 linear) with HDR shoulder preservation
        float t = l_dh / (l_dh + 0.35);
        float s_delta = (t - 0.34) * t * (1.0 - t) * (1.35 * v_contrast);
        float l1 = max(l_dh + s_delta * (1.0 / (1.0 + 0.5 * l_dh)), 0.0);
        float c_scale = (l0 > 1e-5) ? (l1 / l0) : 1.0;
        lin *= clamp(c_scale, 0.60, 1.45);
    }

    // Legacy optional yellow-cast reduction (if also set)
    if (reduction > 0.001) {
        float lift = reduction * clamp(min(lin.r, lin.g) - lin.b, 0.0, 0.30 * lin.b);
        lin += lift * (float3(0.0, 0.0, 1.0) - (hdr ? 0.0593 : 0.0722));
        lin = max(lin, 0.0);
    }

    // Stage 4a: Luminance-preserving color warmth balance
    if (abs(v_warmth) > 0.001) {
        float l_before = bw_luma(lin, hdr);
        lin.r *= (1.0 + 0.14 * v_warmth);
        lin.b *= (1.0 - 0.14 * v_warmth);
        float l_after = bw_luma(lin, hdr);
        if (l_after > 1e-5) lin *= (l_before / l_after);
    }

    // Stage 4b: Skin-safe perceptual vibrance (boosts muted colors, protects skin tones)
    if (v_vibrance > 0.001) {
        float3 p = hdr ? (lin / (1.0 + lin)) : pow(saturate(lin), 1.0 / 2.2);
        float mx = max(p.r, max(p.g, p.b));
        float mn = min(p.r, min(p.g, p.b));
        float sat = (mx > 1e-4) ? ((mx - mn) / mx) : 0.0;
        float rb = max(p.r - p.b, 1e-4);
        float gb = max(p.g - p.b, 0.0);
        float hue_ratio = gb / rb;
        float is_warm = step(p.g, p.r) * step(p.b, p.g);
        float skin_hue = smoothstep(0.14, 0.28, hue_ratio) * (1.0 - smoothstep(0.68, 0.84, hue_ratio));
        float skin_mask = is_warm * skin_hue * smoothstep(0.04, 0.14, rb) * (1.0 - smoothstep(0.45, 0.68, sat));
        float boost = v_vibrance * 0.68 * (1.0 - sat) * (1.0 - 0.78 * skin_mask);
        float l_now = bw_luma(lin, hdr);
        lin = max(lerp(float3(l_now, l_now, l_now), lin, 1.0 + boost), 0.0);
    }

    col.rgb = bw_from_lin(lin, hdr, hdr_scale);
    return col;
}
float3 bw_run_tier1_lin(
    float2 uv, float3 lin, bool hdr, bool srgb_view, float hdr_scale,
    float d_n, float d_cl, float d_ct, float d_vb, float d_wm, float red
) {
    float2 dx = float2(inv_w, 0.0);
    float2 dy = float2(0.0, inv_h);
    bool need_taps = (d_n > 0.001) || (d_cl > 0.001);
    float3 n_lin = lin, s_lin = lin, e_lin = lin, w_lin = lin;
    if (need_taps) {
        n_lin = bw_to_lin(plane.Sample(stretch, uv - dy).rgb, hdr, srgb_view, hdr_scale);
        s_lin = bw_to_lin(plane.Sample(stretch, uv + dy).rgb, hdr, srgb_view, hdr_scale);
        e_lin = bw_to_lin(plane.Sample(stretch, uv + dx).rgb, hdr, srgb_view, hdr_scale);
        w_lin = bw_to_lin(plane.Sample(stretch, uv - dx).rgb, hdr, srgb_view, hdr_scale);
    }
    if (d_n > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln = sqrt(bw_luma(n_lin, hdr));
        float ls = sqrt(bw_luma(s_lin, hdr));
        float le = sqrt(bw_luma(e_lin, hdr));
        float lw = sqrt(bw_luma(w_lin, hdr));
        float sigma = 0.032 + 0.052 * d_n;
        float inv_s2 = 1.0 / (sigma * sigma);
        float wn = exp(-((ln - lc) * (ln - lc)) * inv_s2);
        float ws = exp(-((ls - lc) * (ls - lc)) * inv_s2);
        float we = exp(-((le - lc) * (le - lc)) * inv_s2);
        float ww = exp(-((lw - lc) * (lw - lc)) * inv_s2);
        float wsum = 1.0 + wn + ws + we + ww;
        float3 smooth_lin = (lin + n_lin * wn + s_lin * ws + e_lin * we + w_lin * ww) / wsum;
        lin = lerp(lin, smooth_lin, d_n * 0.68);
    }
    if (d_cl > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln = sqrt(bw_luma(n_lin, hdr));
        float ls = sqrt(bw_luma(s_lin, hdr));
        float le = sqrt(bw_luma(e_lin, hdr));
        float lw = sqrt(bw_luma(w_lin, hdr));
        float avg4 = 0.25 * (ln + ls + le + lw);
        float mn = min(lc, min(min(ln, ls), min(le, lw)));
        float mx = max(lc, max(max(ln, ls), max(le, lw)));
        float fine = clamp(lc - avg4, -0.35 * max(mx - mn, 0.0), 0.35 * max(mx - mn, 0.0));
        float2 d2 = float2(inv_w * 2.5, inv_h * 2.5);
        float l_ne = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, uv + float2(d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_nw = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, uv + float2(-d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_se = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, uv + float2(d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float l_sw = sqrt(bw_luma(bw_to_lin(plane.Sample(stretch, uv + float2(-d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale), hdr));
        float wide = clamp(lc - 0.25 * (l_ne + l_nw + l_se + l_sw), -0.10, 0.10);
        float delta_p = d_cl * smoothstep(0.03, 0.16, lc) * (1.0 / (1.0 + 0.30 * lc * lc)) * (fine * 0.95 + wide * 0.42);
        float new_p = max(lc + delta_p, 0.0);
        float sc = (lc > 1e-4) ? ((new_p * new_p) / max(lc * lc, 1e-5)) : 1.0;
        lin *= clamp(sc, 0.65, 1.55);
    }
    if (d_ct > 0.001) {
        float l0 = bw_luma(lin, hdr);
        float l_dh = max(l0 - 0.014 * d_ct * exp(-l0 * 5.0), 0.0);
        float t = l_dh / (l_dh + 0.35);
        float l1 = max(l_dh + (t - 0.34) * t * (1.0 - t) * (1.35 * d_ct) * (1.0 / (1.0 + 0.5 * l_dh)), 0.0);
        lin *= clamp((l0 > 1e-5) ? (l1 / l0) : 1.0, 0.60, 1.45);
    }
    if (red > 0.001) {
        float lift = red * clamp(min(lin.r, lin.g) - lin.b, 0.0, 0.30 * lin.b);
        lin = max(lin + lift * (float3(0.0, 0.0, 1.0) - (hdr ? 0.0593 : 0.0722)), 0.0);
    }
    if (abs(d_wm) > 0.001) {
        float lb = bw_luma(lin, hdr);
        lin.r *= (1.0 + 0.14 * d_wm);
        lin.b *= (1.0 - 0.14 * d_wm);
        float la = bw_luma(lin, hdr);
        if (la > 1e-5) lin *= (lb / la);
    }
    if (d_vb > 0.001) {
        float3 p = hdr ? (lin / (1.0 + lin)) : pow(saturate(lin), 1.0 / 2.2);
        float mx = max(p.r, max(p.g, p.b));
        float mn = min(p.r, min(p.g, p.b));
        float sat = (mx > 1e-4) ? ((mx - mn) / mx) : 0.0;
        float rb = max(p.r - p.b, 1e-4);
        float hue_ratio = max(p.g - p.b, 0.0) / rb;
        float skin_mask = step(p.g, p.r) * step(p.b, p.g)
            * smoothstep(0.14, 0.28, hue_ratio) * (1.0 - smoothstep(0.68, 0.84, hue_ratio))
            * smoothstep(0.04, 0.14, rb) * (1.0 - smoothstep(0.45, 0.68, sat));
        float boost = d_vb * 0.68 * (1.0 - sat) * (1.0 - 0.78 * skin_mask);
        float ln = bw_luma(lin, hdr);
        lin = max(lerp(float3(ln, ln, ln), lin, 1.0 + boost), 0.0);
    }
    return lin;
}
float4 vision_ultra_scene(Corner c) : SV_Target {
    bool hdr = (flags & 1u) != 0u;
    bool srgb_view = (flags & 4u) != 0u;
    bool split_on = (flags & 8u) != 0u;
    bool split_left_vision = (flags & 16u) != 0u;
    float hdr_scale = max(paper_white_nits, 80.0);
    float4 col = plane.Sample(stretch, c.uv);

    if (split_on) {
        float edge = clamp(inv_w * 1.5, 0.0010, 0.0030);
        if (abs(c.uv.x - v_split_pos) <= edge) {
            float3 line_rgb = hdr ? nits_to_pq(float3(1.0, 1.0, 1.0) * hdr_scale * 1.2) : float3(0.95, 0.98, 1.0);
            return float4(line_rgb, col.a);
        }
        if (c.uv.x < v_split_pos) {
            if (split_left_vision) {
                float3 t1_lin = bw_to_lin(col.rgb, hdr, srgb_view, hdr_scale);
                t1_lin = bw_run_tier1_lin(c.uv, t1_lin, hdr, srgb_view, hdr_scale,
                    t1_denoise, t1_clarity, t1_contrast, t1_vibrance, t1_warmth, reduction);
                col.rgb = bw_from_lin(t1_lin, hdr, hdr_scale);
                return col;
            }
            if (srgb_view && !hdr) col.rgb = linear_to_srgb(saturate(col.rgb));
            return col;
        }
    }

    float3 lin = bw_to_lin(col.rgb, hdr, srgb_view, hdr_scale);
    float2 dx = float2(inv_w, 0.0);
    float2 dy = float2(0.0, inv_h);

    // 13-tap 3-scale optical pyramid + shared specular bloom energy
    float3 n1 = bw_to_lin(plane.Sample(stretch, c.uv - dy).rgb, hdr, srgb_view, hdr_scale);
    float3 s1 = bw_to_lin(plane.Sample(stretch, c.uv + dy).rgb, hdr, srgb_view, hdr_scale);
    float3 e1 = bw_to_lin(plane.Sample(stretch, c.uv + dx).rgb, hdr, srgb_view, hdr_scale);
    float3 w1 = bw_to_lin(plane.Sample(stretch, c.uv - dx).rgb, hdr, srgb_view, hdr_scale);

    // Stage 1: Edge-preserving anti-dither bilateral polish
    if (v_denoise > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln = sqrt(bw_luma(n1, hdr));
        float ls = sqrt(bw_luma(s1, hdr));
        float le = sqrt(bw_luma(e1, hdr));
        float lw = sqrt(bw_luma(w1, hdr));
        float sigma = 0.028 + 0.048 * v_denoise;
        float inv_s2 = 1.0 / (sigma * sigma);
        float wn = exp(-((ln - lc) * (ln - lc)) * inv_s2);
        float ws = exp(-((ls - lc) * (ls - lc)) * inv_s2);
        float we = exp(-((le - lc) * (le - lc)) * inv_s2);
        float ww = exp(-((lw - lc) * (lw - lc)) * inv_s2);
        float3 sm = (lin + n1 * wn + s1 * ws + e1 * we + w1 * ww) / (1.0 + wn + ws + we + ww);
        lin = lerp(lin, sm, v_denoise * 0.62);
    }

    // Scale 2 (2.5 px diagonal) + Scale 3 (5.5 px wide local tone mapping)
    float2 d2 = float2(inv_w * 2.5, inv_h * 2.5);
    float3 c_ne = bw_to_lin(plane.Sample(stretch, c.uv + float2(d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_nw = bw_to_lin(plane.Sample(stretch, c.uv + float2(-d2.x, -d2.y)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_se = bw_to_lin(plane.Sample(stretch, c.uv + float2(d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_sw = bw_to_lin(plane.Sample(stretch, c.uv + float2(-d2.x, d2.y)).rgb, hdr, srgb_view, hdr_scale);

    float2 d3 = float2(inv_w * 5.5, inv_h * 5.5);
    float3 c_n3 = bw_to_lin(plane.Sample(stretch, c.uv - float2(0.0, d3.y)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_s3 = bw_to_lin(plane.Sample(stretch, c.uv + float2(0.0, d3.y)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_e3 = bw_to_lin(plane.Sample(stretch, c.uv + float2(d3.x, 0.0)).rgb, hdr, srgb_view, hdr_scale);
    float3 c_w3 = bw_to_lin(plane.Sample(stretch, c.uv - float2(d3.x, 0.0)).rgb, hdr, srgb_view, hdr_scale);

    // Stage 2: 3-Scale Crystal Detail Pyramid (hue-preserving, zero color halos)
    if (v_clarity > 0.001) {
        float lc = sqrt(bw_luma(lin, hdr));
        float ln1 = sqrt(bw_luma(n1, hdr));
        float ls1 = sqrt(bw_luma(s1, hdr));
        float le1 = sqrt(bw_luma(e1, hdr));
        float lw1 = sqrt(bw_luma(w1, hdr));
        float mn1 = min(lc, min(min(ln1, ls1), min(le1, lw1)));
        float mx1 = max(lc, max(max(ln1, ls1), max(le1, lw1)));
        float fine = clamp(lc - 0.25 * (ln1 + ls1 + le1 + lw1), -0.34 * max(mx1 - mn1, 0.0), 0.34 * max(mx1 - mn1, 0.0));

        float avg2 = 0.25 * (sqrt(bw_luma(c_ne, hdr)) + sqrt(bw_luma(c_nw, hdr)) + sqrt(bw_luma(c_se, hdr)) + sqrt(bw_luma(c_sw, hdr)));
        float med = clamp(lc - avg2, -0.10, 0.10);

        float avg3 = 0.25 * (sqrt(bw_luma(c_n3, hdr)) + sqrt(bw_luma(c_s3, hdr)) + sqrt(bw_luma(c_e3, hdr)) + sqrt(bw_luma(c_w3, hdr)));
        float broad = clamp(lc - avg3, -0.09, 0.09);

        float shadow_guard = smoothstep(0.03, 0.16, lc);
        float hi_guard = 1.0 / (1.0 + 0.34 * lc * lc);
        float delta_p = v_clarity * shadow_guard * hi_guard * (fine * 0.92 + med * 0.44 + broad * 0.28);
        float new_p = max(lc + delta_p, 0.0);
        float sc = (lc > 1e-4) ? ((new_p * new_p) / max(lc * lc, 1e-5)) : 1.0;
        lin *= clamp(sc, 0.62, 1.62);
    }

    // Stage 3: Sky-safe dark-channel atmospheric dehaze (strips grey air veil cleanly)
    if (u_dehaze > 0.001) {
        float l_now = bw_luma(lin, hdr);
        float dark_ch = min(lin.r, min(lin.g, lin.b));
        float sky_guard = 1.0 - smoothstep(0.48, 0.98, l_now);
        float veil = dark_ch * (0.24 * u_dehaze) * sky_guard;
        float3 dh = max(lin - veil, 0.0);
        // Gently recover midtone luminance so dehaze adds clarity without darkening scenes
        float l_dh = bw_luma(dh, hdr);
        float recover = (l_dh > 1e-4) ? lerp(1.0, clamp(l_now / l_dh, 1.0, 1.16), 0.55) : 1.0;
        lin = dh * recover;
    }

    // Stage 4: ACES-inspired filmic black depth & highlight shoulder
    if (v_contrast > 0.001) {
        float l0 = bw_luma(lin, hdr);
        float toe = 0.016 * v_contrast * exp(-l0 * 5.2);
        float l_toe = max(l0 - toe, 0.0);
        float t = l_toe / (l_toe + 0.34);
        float s_delta = (t - 0.33) * t * (1.0 - t) * (1.50 * v_contrast);
        float l1 = max(l_toe + s_delta * (1.0 / (1.0 + 0.55 * l_toe)), 0.0);
        lin *= clamp((l0 > 1e-5) ? (l1 / l0) : 1.0, 0.58, 1.48);
    }

    // Legacy optional yellow-cast reduction (if also set)
    if (reduction > 0.001) {
        float lift = reduction * clamp(min(lin.r, lin.g) - lin.b, 0.0, 0.30 * lin.b);
        lin = max(lin + lift * (float3(0.0, 0.0, 1.0) - (hdr ? 0.0593 : 0.0722)), 0.0);
    }

    // Stage 5: 6-Band Selective Spectral Cinema Color Engine (Thailand Crystal Water + Skin Lock!)
    {
        float3 p = hdr ? (lin / (1.0 + lin)) : pow(saturate(lin), 1.0 / 2.2);
        float mx = max(p.r, max(p.g, p.b));
        float mn = min(p.r, min(p.g, p.b));
        float sat = (mx > 1e-4) ? ((mx - mn) / mx) : 0.0;
        float rb = max(p.r - p.b, 1e-4);
        float hue_ratio = max(p.g - p.b, 0.0) / rb;
        // Strict Cinema Skin-Tone Lock across all complexions (84% protection)
        float skin_mask = step(p.g, p.r) * step(p.b, p.g)
            * smoothstep(0.14, 0.28, hue_ratio) * (1.0 - smoothstep(0.68, 0.84, hue_ratio))
            * smoothstep(0.04, 0.14, rb) * (1.0 - smoothstep(0.45, 0.68, sat));

        // Band A: Tropical Crystal Turquoise Water (transforms dull ocean/pools into bright sunlit aqua)
        if (u_aqua > 0.001) {
            float cool_lead = max(p.g, p.b) - p.r;
            float is_water_hue = smoothstep(0.025, 0.12, cool_lead)
                * smoothstep(0.76, 0.96, p.b / max(p.g, 1e-4))
                * (1.0 - smoothstep(0.84, 0.98, mn))
                * (1.0 - skin_mask);
            // Exclude pure deep sky zenith (where B >> G) so sky uses Band B cleanly
            float aqua_band = is_water_hue * (1.0 - smoothstep(0.18, 0.34, p.b - p.g));
            float a = aqua_band * u_aqua;
            if (a > 0.001) {
                lin.r *= (1.0 - 0.18 * a);
                lin.g *= (1.0 + 0.14 * a);
                lin.b *= (1.0 + 0.22 * a);
                // Sunlit crystal water clarity brightness lift
                lin *= (1.0 + 0.09 * a * (1.0 - smoothstep(0.65, 1.0, mx)));
            }
        }

        // Band B: Coastal Azure Sky (deepens pale coastal skies, keeps clouds pure white)
        if (u_sky > 0.001) {
            float sky_mask = smoothstep(0.05, 0.18, p.b - p.r)
                * smoothstep(0.02, 0.14, p.b - p.g)
                * (1.0 - smoothstep(0.86, 0.99, mn))
                * (1.0 - skin_mask);
            float sk = sky_mask * u_sky;
            if (sk > 0.001) {
                lin.r *= (1.0 - 0.10 * sk);
                lin.g *= (1.0 + 0.04 * sk);
                lin.b *= (1.0 + 0.18 * sk);
            }
        }

        // Band C: Sunlit Tropical Emerald Foliage (fresh tropical palm & grass vitality)
        if (u_foliage > 0.001) {
            float green_lead = p.g - max(p.r, p.b);
            float fol_mask = smoothstep(0.02, 0.11, green_lead) * (1.0 - skin_mask);
            float fg = fol_mask * u_foliage;
            if (fg > 0.001) {
                lin.r *= (1.0 - 0.06 * fg);
                lin.g *= (1.0 + 0.14 * fg);
                lin.b *= (1.0 + 0.05 * fg);
            }
        }

        // Band D: Golden Specular Rim (warm sunlight kiss on bright highlights & chrome)
        if (u_golden > 0.001) {
            float l_g = bw_luma(lin, hdr);
            float warm_hi = smoothstep(0.45, 0.88, l_g) * step(p.b, p.r) * (1.0 - skin_mask);
            float gld = warm_hi * u_golden;
            if (gld > 0.001) {
                lin.r *= (1.0 + 0.08 * gld);
                lin.g *= (1.0 + 0.03 * gld);
                lin.b *= (1.0 - 0.06 * gld);
            }
        }

        // Warmth balance
        if (abs(v_warmth) > 0.001) {
            float lb = bw_luma(lin, hdr);
            lin.r *= (1.0 + 0.14 * v_warmth);
            lin.b *= (1.0 - 0.14 * v_warmth);
            float la = bw_luma(lin, hdr);
            if (la > 1e-5) lin *= (lb / la);
        }

        // Band E: Global Skin-Locked Perceptual Vibrance
        if (v_vibrance > 0.001) {
            float boost = v_vibrance * 0.72 * (1.0 - sat) * (1.0 - 0.84 * skin_mask);
            float l_now = bw_luma(lin, hdr);
            lin = max(lerp(float3(l_now, l_now, l_now), lin, 1.0 + boost), 0.0);
        }
    }

    // Stage 6: Optical Specular Micro-Bloom / Cinema Halation (uses existing 8 wide taps!)
    if (u_bloom > 0.001) {
        float3 bsum =
            c_ne * smoothstep(0.68, 1.15, bw_luma(c_ne, hdr)) +
            c_nw * smoothstep(0.68, 1.15, bw_luma(c_nw, hdr)) +
            c_se * smoothstep(0.68, 1.15, bw_luma(c_se, hdr)) +
            c_sw * smoothstep(0.68, 1.15, bw_luma(c_sw, hdr)) +
            c_n3 * smoothstep(0.68, 1.15, bw_luma(c_n3, hdr)) +
            c_s3 * smoothstep(0.68, 1.15, bw_luma(c_s3, hdr)) +
            c_e3 * smoothstep(0.68, 1.15, bw_luma(c_e3, hdr)) +
            c_w3 * smoothstep(0.68, 1.15, bw_luma(c_w3, hdr));
        float3 bloom = (bsum * 0.125) * float3(1.03, 1.01, 0.98);
        // Attenuate slightly if pixel is already at ceiling so highlights never blow out
        float l_cur = bw_luma(lin, hdr);
        float head = 1.0 / (1.0 + 0.65 * l_cur);
        lin += bloom * (0.24 * u_bloom * head);
    }

    col.rgb = bw_from_lin(lin, hdr, hdr_scale);
    return col;
}
float4 texel(Corner c) : SV_Target {
    float4 col = plane.Sample(stretch, c.uv);
    // flags & 2: SDR UI plane over HDR10 PQ back buffer (un-premultiply before sRGB->PQ, then re-premultiply)
    if ((flags & 2u) != 0u) {
        float alpha = saturate(col.a);
        float3 straight = col.rgb / max(alpha, 1e-4);
        float3 lin709 = pow(saturate(straight), 2.2);
        float3 lin2020 = float3(
            0.6274039 * lin709.r + 0.3292830 * lin709.g + 0.0433131 * lin709.b,
            0.0690973 * lin709.r + 0.9195404 * lin709.g + 0.0113623 * lin709.b,
            0.0163914 * lin709.r + 0.0880133 * lin709.g + 0.8955953 * lin709.b
        );
        col.rgb = nits_to_pq(lin2020 * paper_white_nits) * alpha;
        col.a = alpha;
    }
    return col;
}
"#);

/// Views of planes, in a heap of ours used as a ring: a view lasts until
/// its list has run, and a present records one for each plane it draws.
const VIEWS: u32 = 64;

/// What the planes are drawn with: the heap of their views, the root
/// signature, and a pipeline for each back buffer format and pass kind
/// (`None`: the host refused).
struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, PassKind, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match Pass::new(device) {
        Ok(pass) => Some(pass),
        Err(e) => {
            tracing::warn!(error = %e, "present planes: nothing to draw them with, only the first is shown, if it has the window's size");
            None
        }
    })
    .as_ref()
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Pass> {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: 22,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at the live parameter, range and
        // sampler; the blob's bytes are used before it is dropped; plain
        // heap creation and queries.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                root,
                made: Mutex::default(),
            })
        }
    }

    /// Pipeline for the target format and the layer being drawn.
    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT, kind: PassKind) -> Option<ID3D12PipelineState> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, pipeline)) = made.iter().find(|m| (m.0, m.1) == (format.0, kind)) {
            return pipeline.clone();
        }
        let pipeline = match self.make(device, format, kind) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                tracing::warn!(error = %e, format = format.0, ?kind, "present planes: no pipeline to draw one, it is not shown");
                None
            }
        };
        made.push((format.0, kind, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT, kind: PassKind) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
        // The regular scene and UI shaders contain no correction math or branch.
        let entry = match kind {
            PassKind::Corrected => s!("correct_scene"),
            PassKind::Vision => s!("vision_scene"),
            PassKind::VisionUltra => s!("vision_ultra_scene"),
            PassKind::Scene | PassKind::Overlay => s!("texel"),
        };
        let ps = crate::host::compile(SOURCE, entry, s!("ps_5_1"))?;
        let blend = kind == PassKind::Overlay;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: blend.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call.
        unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PassKind {
    Scene,
    Overlay,
    Corrected,
    Vision,
    VisionUltra,
}

impl Layer {
    fn kind(&self) -> PassKind {
        match self {
            Self::Scene => PassKind::Scene,
            Self::Overlay => PassKind::Overlay,
            Self::Corrected(_) => PassKind::Corrected,
            Self::Vision(_) => PassKind::Vision,
            Self::VisionUltra(_) => PassKind::VisionUltra,
        }
    }
}

pub(crate) enum Layer {
    Scene,
    Overlay,
    Corrected(f32),
    Vision(crate::vision::VisionParams),
    VisionUltra(crate::vision::UltraParams),
}

/// Records into `list`, a list of the layer's own, the draw of `plane`
/// over all of `back`: `back` a render target of `size` and `format`,
/// `plane` readable by pixel shaders and viewed as `viewed`; overlays blend
/// over what `back` holds, scenes replace it. The draw sets the list's
/// descriptor heap, root signature, pipeline, target, viewport, scissor
/// and topology and puts none of them back. False if nothing was drawn.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    layer: Layer,
) -> bool {
    let Some(pass) = pass(&host.device) else { return false };
    let Some(pipeline) = pass.pipeline(&host.device, format, layer.kind()) else { return false };
    draw(pass, &host.device, list, &pipeline, host.rtv(0, Some(back), None), size, plane, viewed, layer, crate::hdr::hdr_active());
    true
}

fn draw(
    pass: &Pass,
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    pipeline: &ID3D12PipelineState,
    target: D3D12_CPU_DESCRIPTOR_HANDLE,
    size: [u32; 2],
    plane: &ID3D12Resource,
    viewed: DXGI_FORMAT,
    layer: Layer,
    hdr: bool,
) {
    let slot = pass.next.fetch_add(1, Ordering::Relaxed) % VIEWS;
    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: viewed,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
        },
    };
    let cpu = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: pass.cpu + (slot * pass.step) as usize };
    let gpu = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: pass.gpu + u64::from(slot * pass.step) };
    // SAFETY: an open list; a slot of our heap; live resources and objects
    // (the pass's own live as long as the process).
    unsafe {
        device.CreateShaderResourceView(plane, Some(&view), cpu);
        crate::shows::wrote(cpu, Some(plane), "as a pass's view of a plane");
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(pipeline);
        list.SetGraphicsRootDescriptorTable(0, gpu);
        let blend = matches!(layer, Layer::Overlay);
        let mut flags: u32 = if hdr && blend {
            2
        } else if hdr {
            1
        } else {
            0
        };
        let is_srgb_view = matches!(
            viewed,
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        );
        let mut c = [0.0_f32; 22];
        c[0] = crate::hdr::paper_white();
        c[3] = 1.0_f32 / (size[0].max(1) as f32);
        c[4] = 1.0_f32 / (size[1].max(1) as f32);
        c[10] = 0.5_f32;
        match layer {
            Layer::Corrected(strength) => {
                if is_srgb_view {
                    flags |= 4;
                }
                c[2] = strength;
            }
            Layer::Vision(vp) => {
                if is_srgb_view {
                    flags |= 4;
                }
                if vp.split_enabled {
                    flags |= 8;
                }
                c[2] = vp.color_filter_reduction;
                c[5] = vp.strengths.denoise;
                c[6] = vp.strengths.clarity;
                c[7] = vp.strengths.contrast;
                c[8] = vp.strengths.vibrance;
                c[9] = vp.strengths.warmth;
                c[10] = vp.split_pos;
            }
            Layer::VisionUltra(up) => {
                if is_srgb_view {
                    flags |= 4;
                }
                if up.split_mode != crate::vision::SplitMode::Off {
                    flags |= 8;
                }
                if up.split_mode == crate::vision::SplitMode::VisionVsUltra {
                    flags |= 16;
                }
                c[2] = up.color_filter_reduction;
                c[5] = up.ultra.denoise;
                c[6] = up.ultra.clarity_3scale;
                c[7] = up.ultra.contrast;
                c[8] = up.ultra.vibrance;
                c[9] = up.ultra.warmth;
                c[10] = up.split_pos;
                c[11] = up.ultra.dehaze;
                c[12] = up.ultra.aqua_crystal;
                c[13] = up.ultra.sky_azure;
                c[14] = up.ultra.foliage_emerald;
                c[15] = up.ultra.specular_bloom;
                c[16] = up.ultra.golden_rim;
                c[17] = up.tier1.denoise;
                c[18] = up.tier1.clarity;
                c[19] = up.tier1.contrast;
                c[20] = up.tier1.vibrance;
                c[21] = up.tier1.warmth;
            }
            Layer::Scene | Layer::Overlay => {}
        }
        let mut constants = [0u32; 22];
        for i in 0..22 {
            constants[i] = c[i].to_bits();
        }
        constants[1] = flags;
        list.SetGraphicsRoot32BitConstants(1, constants.len() as u32, constants.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: size[0] as f32,
            Height: size[1] as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT {
            left: 0,
            top: 0,
            right: size[0] as i32,
            bottom: size[1] as i32,
        }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(
            4,
        ));
        list.DrawInstanced(3, 1, 0, 0);
    }
}

#[cfg(all(test, windows))]
#[test]
fn color_filter_and_overlay_shader_compiles() {
    use windows::core::s;
    crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1")).unwrap();
    crate::host::compile(SOURCE, s!("texel"), s!("ps_5_1")).unwrap();
    crate::host::compile(SOURCE, s!("correct_scene"), s!("ps_5_1")).unwrap();
    crate::host::compile(SOURCE, s!("vision_scene"), s!("ps_5_1")).unwrap();
    crate::host::compile(SOURCE, s!("vision_ultra_scene"), s!("ps_5_1")).unwrap();
}

#[cfg(all(test, windows))]
mod tests;
