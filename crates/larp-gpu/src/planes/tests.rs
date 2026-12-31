use super::*;
use crate::host::transition;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::core::Interface;

// Exercise the presentation shader itself. A float target keeps quantization
// out of the transfer-function comparison. Never install the WARP pass in
// the process-wide cache used by the real presenter.
#[test]
fn color_filter_sdr_and_hdr10_pixels() -> windows::core::Result<()> {
    // SAFETY: all command resources live through the blocking fence wait.
    unsafe {
        let adapter = CreateDXGIFactory1::<IDXGIFactory4>()?.EnumWarpAdapter::<IDXGIAdapter>()?;
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device)?;
        let device = device.unwrap();
        let pass = Pass::new(&device)?;
        let queue: ID3D12CommandQueue =
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())?;
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
        let rtvs: ID3D12DescriptorHeap =
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: 1,
                ..Default::default()
            })?;
        let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let make = |format, width, height| -> windows::core::Result<ID3D12Resource> {
            let mut texture = None;
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: width,
                    Height: height,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: format,
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    ..Default::default()
                },
                rt,
                None,
                &mut texture,
            )?;
            Ok(texture.unwrap())
        };

        let format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let mut signal = 0;
        let mut pixel =
            |source: [f32; 4], layer: Layer, hdr: bool| -> windows::core::Result<[f32; 4]> {
                allocator.Reset()?;
                let list: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, kind, &allocator, None)?;
                let panel = make(format, 1, 1)?;
                let back = make(format, 1, 1)?;
                device.CreateRenderTargetView(&panel, None, rtv);
                list.ClearRenderTargetView(rtv, &source, None);
                list.ResourceBarrier(&[transition(
                    &panel,
                    rt,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                )]);
                device.CreateRenderTargetView(&back, None, rtv);
                list.ClearRenderTargetView(rtv, &[0.0; 4], None);
                let pipeline = pass.pipeline(&device, format, layer.kind()).unwrap();
                draw(
                    &pass,
                    &device,
                    &list,
                    &pipeline,
                    rtv,
                    [1, 1],
                    &panel,
                    format,
                    layer,
                    hdr,
                );
                list.ResourceBarrier(&[transition(&back, rt, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
                let mut bytes = 0;
                device.GetCopyableFootprints(
                    &back.GetDesc(),
                    0,
                    1,
                    0,
                    Some(&mut footprint),
                    None,
                    None,
                    Some(&mut bytes),
                );
                let mut readback: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES {
                        Type: D3D12_HEAP_TYPE_READBACK,
                        ..Default::default()
                    },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Flags: D3D12_RESOURCE_FLAG_NONE,
                        ..crate::poolheap::buffer_desc(bytes)
                    },
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut readback,
                )?;
                let readback = readback.unwrap();
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&readback),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: footprint,
                    },
                };
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&back),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                list.Close()?;
                queue.ExecuteCommandLists(&[Some(list.cast()?)]);
                signal += 1;
                queue.Signal(&fence, signal)?;
                fence.SetEventOnCompletion(signal, Default::default())?;
                assert_eq!(fence.GetCompletedValue(), signal);
                let mut data = std::ptr::null_mut();
                readback.Map(0, None, Some(&mut data))?;
                let result = *data.cast::<[f32; 4]>();
                readback.Unmap(0, Some(&D3D12_RANGE::default()));
                Ok(result)
            };

        // Encode independently of the shader, from linear BT.709 or BT.2020 nits.
        for hdr in [false, true] {
            let encode = |v: f64| -> f32 {
                if hdr {
                    let y = (v / 10000.0).powf(2610.0 / 16384.0);
                    ((3424.0 + 2413.0 * 32.0 * y) / (4096.0 + 2392.0 * 32.0 * y))
                        .powf(2523.0 / 32.0) as f32
                } else if v <= 0.0031308 {
                    (12.92 * v) as f32
                } else {
                    (1.055 * v.powf(1.0 / 2.4) - 0.055) as f32
                }
            };
            let scale = if hdr { 1000.0 } else { 1.0 };
            let source = [
                encode(0.9 * scale),
                encode(0.8 * scale),
                encode(0.4 * scale),
                1.0,
            ];
            let overlay = pixel(source, Layer::Overlay, hdr)?;
            assert_eq!(pixel(source, Layer::Scene, hdr)?, source);
            assert_eq!(pixel(source, Layer::Corrected(0.0), hdr)?, source);
            for grey_or_yellow in [[0.5, 0.5, 0.5, 1.0], [1.0, 1.0, 0.0, 1.0]] {
                assert_eq!(
                    pixel(grey_or_yellow, Layer::Corrected(1.0), hdr)?,
                    grey_or_yellow
                );
            }
            for strength in [0.25, 0.5, 0.75, 1.0] {
                let got = pixel(source, Layer::Corrected(strength), hdr)?;
                let lift = 0.12 * f64::from(strength);
                let loss = lift * if hdr { 0.0593 } else { 0.0722 };
                for (channel, linear) in [0.9 - loss, 0.8 - loss, 0.4 + lift - loss]
                    .into_iter()
                    .enumerate()
                {
                    let expected = encode(linear * scale);
                    assert!(
                        (got[channel] - expected).abs() < 0.0001,
                        "HDR {hdr}, {strength}, {got:?}, channel {channel}: {expected}"
                    );
                }
                assert_eq!(got[3], 1.0);
            }
            assert_eq!(pixel(source, Layer::Overlay, hdr)?, overlay);
        }

        // Black Wall Vision live WARP GPU verification (SDR + HDR10 + Skin Protection + Split-Screen)
        let vision_zero = crate::vision::VisionParams {
            strengths: crate::vision::VisionStrengths {
                denoise: 0.0,
                clarity: 0.0,
                contrast: 0.0,
                vibrance: 0.0,
                warmth: 0.0,
            },
            split_enabled: false,
            split_pos: 0.5,
            color_filter_reduction: 0.0,
        };
        let muted_teal = [0.22_f32, 0.44_f32, 0.48_f32, 1.0_f32];
        let natural_skin = [0.68_f32, 0.50_f32, 0.40_f32, 1.0_f32];
        let got_zero = pixel(muted_teal, Layer::Vision(vision_zero), false)?;
        for ch in 0..3 {
            assert!(
                (got_zero[ch] - muted_teal[ch]).abs() < 0.001,
                "zero-strength vision must preserve pixel: {got_zero:?} vs {muted_teal:?}"
            );
        }

        // Vivid Clear boosts muted teal chroma noticeably while protecting human skin tones
        let vivid = crate::vision::VisionParams {
            strengths: crate::vision::Preset::VividClear.params(),
            split_enabled: false,
            split_pos: 0.5,
            color_filter_reduction: 0.0,
        };
        let teal_out = pixel(muted_teal, Layer::Vision(vivid), false)?;
        let skin_out = pixel(natural_skin, Layer::Vision(vivid), false)?;
        for px in [teal_out, skin_out] {
            assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        }
        let sat = |c: [f32; 4]| {
            let mx = c[0].max(c[1]).max(c[2]);
            let mn = c[0].min(c[1]).min(c[2]);
            (mx - mn) / mx.max(1e-4)
        };
        let teal_gain = sat(teal_out) - sat(muted_teal);
        let skin_gain = sat(skin_out) - sat(natural_skin);
        assert!(
            teal_gain > 0.04,
            "muted teal should become noticeably fresher: gain={teal_gain:.4}"
        );
        assert!(
            skin_gain < teal_gain,
            "skin protection must limit skin saturation gain ({skin_gain:.4}) below teal ({teal_gain:.4})"
        );

        // HDR10 PQ Vision stays finite and valid
        let hdr_sample = [0.45_f32, 0.52_f32, 0.58_f32, 1.0_f32];
        let hdr_out = pixel(hdr_sample, Layer::Vision(vivid), true)?;
        assert!(hdr_out.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));

        // Split-Screen Before | After: left side (uv=0.5 < split=0.8) stays unmodified; right side (uv=0.5 > split=0.2) is enhanced
        let mut split_left = vivid;
        split_left.split_enabled = true;
        split_left.split_pos = 0.80;
        let left_px = pixel(muted_teal, Layer::Vision(split_left), false)?;
        for ch in 0..3 {
            assert!(
                (left_px[ch] - muted_teal[ch]).abs() < 0.001,
                "left side of split-screen must remain original: {left_px:?}"
            );
        }
        let mut split_right = vivid;
        split_right.split_enabled = true;
        split_right.split_pos = 0.20;
        let right_px = pixel(muted_teal, Layer::Vision(split_right), false)?;
        for ch in 0..3 {
            assert!(
                (right_px[ch] - teal_out[ch]).abs() < 0.001,
                "right side of split-screen must match enhanced vision: {right_px:?} vs {teal_out:?}"
            );
        }

        // Black Wall Vision ULTRA live WARP GPU verification (Paradise Crystal + Skin Lock + HDR10 + Dual Split)
        let paradise = crate::vision::UltraParams {
            ultra: crate::vision::UltraPreset::ParadiseCrystal.strengths(),
            tier1: crate::vision::Preset::VividClear.params(),
            split_mode: crate::vision::SplitMode::Off,
            split_pos: 0.5,
            color_filter_reduction: 0.0,
        };
        let dull_ocean = [0.22_f32, 0.36_f32, 0.39_f32, 1.0_f32];
        let ocean_ultra = pixel(dull_ocean, Layer::VisionUltra(paradise), false)?;
        let skin_ultra = pixel(natural_skin, Layer::VisionUltra(paradise), false)?;
        for px in [ocean_ultra, skin_ultra] {
            assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        }
        let ocean_gain = sat(ocean_ultra) - sat(dull_ocean);
        let skin_ultra_gain = sat(skin_ultra) - sat(natural_skin);
        assert!(
            ocean_gain > 0.05 && ocean_ultra[2] > dull_ocean[2] && ocean_ultra[1] > dull_ocean[1],
            "Paradise Crystal must transform dull ocean into brighter crystal turquoise: {dull_ocean:?} -> {ocean_ultra:?} (gain={ocean_gain:.4})"
        );
        assert!(
            skin_ultra_gain < ocean_gain * 0.5,
            "90% Cinema Skin Lock must keep skin saturation gain ({skin_ultra_gain:.4}) minimal vs crystal water ({ocean_gain:.4})"
        );

        // ZERO NIGHT BLACK-CRUSH VERIFICATION: dark night shadows (RGB ~22/255) must stay
        // readable (>= original brightness) across BOTH Tier 1 Vision and ALL 4 ULTRA presets!
        let night_shadow = [0.085_f32, 0.090_f32, 0.098_f32, 1.0_f32];
        let pure_black = [0.0_f32, 0.0_f32, 0.0_f32, 1.0_f32];
        let luma_srgb = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let night_orig_l = luma_srgb(night_shadow);

        let night_t1 = pixel(night_shadow, Layer::Vision(vivid), false)?;
        assert!(
            luma_srgb(night_t1) >= night_orig_l - 0.002,
            "Tier 1 Vision must NEVER crush dark night shadows: orig={night_orig_l:.4} -> {night_t1:?}"
        );
        let black_t1 = pixel(pure_black, Layer::Vision(vivid), false)?;
        assert!(luma_srgb(black_t1) < 0.001, "Tier 1 must keep pure black 0.0: {black_t1:?}");

        // NATURAL DAYTIME GRASS VERIFICATION: sunlit grass must NOT explode into phone-HDR neon!
        let sunlit_grass = [0.46_f32, 0.56_f32, 0.22_f32, 1.0_f32];
        let grass_ultra = pixel(sunlit_grass, Layer::VisionUltra(paradise), false)?;
        let grass_sat_gain = sat(grass_ultra) - sat(sunlit_grass);
        assert!(
            grass_sat_gain < 0.05 && grass_ultra[1] <= sunlit_grass[1] + 0.08,
            "Paradise Crystal must keep sunlit grass natural without phone-HDR neon blowup: {sunlit_grass:?} -> {grass_ultra:?} (sat_gain={grass_sat_gain:.4})"
        );

        // Verify ALL 4 ULTRA presets in SDR, HDR10, dark night visibility & pure-black preservation
        for up in [
            crate::vision::UltraPreset::ParadiseCrystal,
            crate::vision::UltraPreset::CinemaImax,
            crate::vision::UltraPreset::HyperPhotoreal,
            crate::vision::UltraPreset::ViceNightlife,
        ] {
            let params = crate::vision::UltraParams {
                ultra: up.strengths(),
                tier1: crate::vision::Preset::VividClear.params(),
                split_mode: crate::vision::SplitMode::Off,
                split_pos: 0.5,
                color_filter_reduction: 0.0,
            };
            let night_out = pixel(night_shadow, Layer::VisionUltra(params), false)?;
            assert!(
                luma_srgb(night_out) >= night_orig_l,
                "{up:?} must NEVER crush dark night visibility: orig={night_orig_l:.4} -> {night_out:?}"
            );
            let blk_out = pixel(pure_black, Layer::VisionUltra(params), false)?;
            assert!(luma_srgb(blk_out) < 0.001, "{up:?} must keep pure black 0.0: {blk_out:?}");
            for hdr_flag in [false, true] {
                let out = pixel(hdr_sample, Layer::VisionUltra(params), hdr_flag)?;
                assert!(out.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0), "{up:?} hdr={hdr_flag} -> {out:?}");
            }
        }

        // Dual Split-Screen: Original | ULTRA and Vision | ULTRA
        let mut orig_vs_ultra = paradise;
        orig_vs_ultra.split_mode = crate::vision::SplitMode::OriginalVsActive;
        orig_vs_ultra.split_pos = 0.80;
        let left_orig = pixel(dull_ocean, Layer::VisionUltra(orig_vs_ultra), false)?;
        for ch in 0..3 {
            assert!((left_orig[ch] - dull_ocean[ch]).abs() < 0.001);
        }

        let mut vis_vs_ultra = paradise;
        vis_vs_ultra.split_mode = crate::vision::SplitMode::VisionVsUltra;
        vis_vs_ultra.split_pos = 0.80;
        let left_vis = pixel(muted_teal, Layer::VisionUltra(vis_vs_ultra), false)?;
        for ch in 0..3 {
            assert!(
                (left_vis[ch] - teal_out[ch]).abs() < 0.002,
                "left side of Vision | ULTRA split must match Tier 1 Vision: {left_vis:?} vs {teal_out:?}"
            );
        }
        vis_vs_ultra.split_pos = 0.20;
        let right_ultra = pixel(dull_ocean, Layer::VisionUltra(vis_vs_ultra), false)?;
        for ch in 0..3 {
            assert!(
                (right_ultra[ch] - ocean_ultra[ch]).abs() < 0.002,
                "right side of Vision | ULTRA split must match ULTRA: {right_ultra:?} vs {ocean_ultra:?}"
            );
        }
    }
    Ok(())
}
