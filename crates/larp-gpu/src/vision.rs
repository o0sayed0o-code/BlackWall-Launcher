//! Black Wall Vision — native single-pass D3D12 visual clarity, anti-dither,
//! filmic dehaze, and skin-safe vibrance engine running pre-UI and pre-FrameGen.
//!
//! Designed to bring crisp clarity and natural color depth to AMD Radeon,
//! handheld APUs (FSR 3.1 / Intel XeSS DP4a), and NVIDIA/Intel GPUs alike with
//! zero game-shader or cache changes and < 0.35 ms GPU cost.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// Curated visual clarity presets selectable live via `F10` or Launcher UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Preset {
    /// Everyday balanced clarity & color depth (default when enabled).
    VividClear = 0,
    /// Tuned specifically on top of Intel XeSS DP4a (minimal de-noise, crisp detail).
    XessCrystal = 1,
    /// Grounded cinema look: deeper filmic shadows, protected highlights.
    Photoreal = 2,
    /// Vibrant tropical sunshine & nightlife neon without crushing detail.
    ViceNeon = 3,
    /// Engineered for 720p-800p AMD FSR 3.1: cleans dither grain before micro-sharpen.
    FsrRescue = 4,
    /// Full manual control over individual sliders.
    Custom = 5,
}

impl Preset {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::XessCrystal,
            2 => Self::Photoreal,
            3 => Self::ViceNeon,
            4 => Self::FsrRescue,
            5 => Self::Custom,
            _ => Self::VividClear,
        }
    }

    pub fn params(self) -> VisionStrengths {
        match self {
            Self::VividClear => VisionStrengths {
                denoise: 0.25,
                clarity: 0.42,
                contrast: 0.30,
                vibrance: 0.38,
                warmth: 0.00,
            },
            Self::XessCrystal => VisionStrengths {
                denoise: 0.10,
                clarity: 0.46,
                contrast: 0.34,
                vibrance: 0.40,
                warmth: 0.00,
            },
            Self::Photoreal => VisionStrengths {
                denoise: 0.20,
                clarity: 0.36,
                contrast: 0.42,
                vibrance: 0.22,
                warmth: -0.04,
            },
            Self::ViceNeon => VisionStrengths {
                denoise: 0.15,
                clarity: 0.38,
                contrast: 0.28,
                vibrance: 0.55,
                warmth: 0.05,
            },
            Self::FsrRescue => VisionStrengths {
                denoise: 0.48,
                clarity: 0.48,
                contrast: 0.26,
                vibrance: 0.32,
                warmth: 0.00,
            },
            Self::Custom => VisionStrengths {
                denoise: custom_denoise(),
                clarity: custom_clarity(),
                contrast: custom_contrast(),
                vibrance: custom_vibrance(),
                warmth: custom_warmth(),
            },
        }
    }
}

/// Normalized optical stage strengths fed directly to the D3D12 pixel shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionStrengths {
    /// `[0.0, 1.0]` Edge-preserving anti-dither de-noise.
    pub denoise: f32,
    /// `[0.0, 1.0]` Luma-only micro-contrast & anti-ringing clarity.
    pub clarity: f32,
    /// `[0.0, 1.0]` Filmic black-point dehaze & midtone S-curve.
    pub contrast: f32,
    /// `[0.0, 1.0]` Skin-safe perceptual vibrance.
    pub vibrance: f32,
    /// `[-0.5, 0.5]` Luminance-preserving color warmth shift.
    pub warmth: f32,
}

/// Full active frame parameters handed to [`crate::planes::Layer::Vision`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionParams {
    pub strengths: VisionStrengths,
    pub split_enabled: bool,
    pub split_pos: f32,
    pub color_filter_reduction: f32,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static PRESET: AtomicU8 = AtomicU8::new(Preset::VividClear as u8);
static DENOISE: AtomicU32 = AtomicU32::new(0.25_f32.to_bits());
static CLARITY: AtomicU32 = AtomicU32::new(0.42_f32.to_bits());
static CONTRAST: AtomicU32 = AtomicU32::new(0.30_f32.to_bits());
static VIBRANCE: AtomicU32 = AtomicU32::new(0.38_f32.to_bits());
static WARMTH: AtomicU32 = AtomicU32::new(0.0_f32.to_bits());
static SPLIT_ENABLED: AtomicBool = AtomicBool::new(false);
static SPLIT_POS: AtomicU32 = AtomicU32::new(0.50_f32.to_bits());
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);

fn store_pct(slot: &AtomicU32, value: Option<f64>, default: f32) {
    let v = value
        .map(|x| (x as f32 / 100.0).clamp(0.0, 1.0))
        .unwrap_or(default);
    slot.store(v.to_bits(), Ordering::Relaxed);
}

pub fn ask_enabled(value: Option<f64>) {
    ENABLED.store(value.is_some_and(|v| v >= 0.5), Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn ask_preset(value: Option<f64>) {
    let idx = value.map(|v| v.round().clamp(0.0, 5.0) as u8).unwrap_or(0);
    PRESET.store(idx, Ordering::Relaxed);
}

pub fn preset() -> Preset {
    Preset::from_u8(PRESET.load(Ordering::Relaxed))
}

pub fn ask_denoise(value: Option<f64>) {
    store_pct(&DENOISE, value, 0.25);
}

pub fn ask_clarity(value: Option<f64>) {
    store_pct(&CLARITY, value, 0.42);
}

pub fn ask_contrast(value: Option<f64>) {
    store_pct(&CONTRAST, value, 0.30);
}

pub fn ask_vibrance(value: Option<f64>) {
    store_pct(&VIBRANCE, value, 0.38);
}

pub fn ask_warmth(value: Option<f64>) {
    let v = value
        .map(|x| (x as f32 / 100.0).clamp(-0.5, 0.5))
        .unwrap_or(0.0);
    WARMTH.store(v.to_bits(), Ordering::Relaxed);
}

pub fn ask_split(value: Option<f64>) {
    SPLIT_ENABLED.store(value.is_some_and(|v| v >= 0.5), Ordering::Relaxed);
}

pub fn ask_split_pos(value: Option<f64>) {
    let v = value
        .map(|x| (x as f32 / 100.0).clamp(0.10, 0.90))
        .unwrap_or(0.50);
    SPLIT_POS.store(v.to_bits(), Ordering::Relaxed);
}

pub fn custom_denoise() -> f32 {
    f32::from_bits(DENOISE.load(Ordering::Relaxed))
}
pub fn custom_clarity() -> f32 {
    f32::from_bits(CLARITY.load(Ordering::Relaxed))
}
pub fn custom_contrast() -> f32 {
    f32::from_bits(CONTRAST.load(Ordering::Relaxed))
}
pub fn custom_vibrance() -> f32 {
    f32::from_bits(VIBRANCE.load(Ordering::Relaxed))
}
pub fn custom_warmth() -> f32 {
    f32::from_bits(WARMTH.load(Ordering::Relaxed))
}
pub fn split_enabled() -> bool {
    SPLIT_ENABLED.load(Ordering::Relaxed)
}
pub fn split_pos() -> f32 {
    f32::from_bits(SPLIT_POS.load(Ordering::Relaxed))
}

/// Returns `Some(VisionParams)` when Black Wall Vision is enabled and has non-zero
/// effect (or active split-screen preview), else `None` for the exact 0.00 ms bypass.
pub fn active_params(color_filter_reduction: f32) -> Option<VisionParams> {
    if !is_enabled() {
        return None;
    }
    let strengths = preset().params();
    let split = split_enabled();
    let has_effect = strengths.denoise > 0.001
        || strengths.clarity > 0.001
        || strengths.contrast > 0.001
        || strengths.vibrance > 0.001
        || strengths.warmth.abs() > 0.001
        || color_filter_reduction > 0.001
        || split;
    if !has_effect {
        return None;
    }
    Some(VisionParams {
        strengths,
        split_enabled: split,
        split_pos: split_pos(),
        color_filter_reduction,
    })
}

pub(crate) fn set_unavailable(bad: bool) {
    UNAVAILABLE.store(bad, Ordering::Relaxed);
}

pub fn status() -> String {
    if is_enabled() && UNAVAILABLE.load(Ordering::Relaxed) {
        "Black Wall Vision unavailable for this picture format.".into()
    } else if is_enabled() {
        let p = match preset() {
            Preset::VividClear => "Vivid Clear",
            Preset::XessCrystal => "XeSS Crystal Detail",
            Preset::Photoreal => "Photoreal Filmic",
            Preset::ViceNeon => "Vice Neon",
            Preset::FsrRescue => "AMD FSR Rescue",
            Preset::Custom => "Custom",
        };
        if split_enabled() {
            format!("Active ({p} · Split-Screen Before | After).")
        } else {
            format!("Active ({p} · Pre-UI native D3D12).")
        }
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn master_toggle_off_returns_none_and_remembers_preset() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ask_preset(Some(1.0)); // XeSS Crystal
        ask_enabled(Some(0.0));
        assert!(active_params(0.0).is_none());

        ask_enabled(Some(1.0));
        let p = active_params(0.0).expect("vision should activate immediately on toggle ON");
        assert_eq!(preset(), Preset::XessCrystal);
        assert!((p.strengths.clarity - 0.46).abs() < 1e-5);
        assert!((p.strengths.denoise - 0.10).abs() < 1e-5);

        // Reset clean state for other tests
        ask_enabled(Some(0.0));
        ask_preset(Some(0.0));
        ask_split(Some(0.0));
    }

    #[test]
    fn custom_sliders_and_split_position_clamp_safely() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ask_preset(Some(5.0)); // Custom
        ask_denoise(Some(150.0));
        ask_clarity(Some(-20.0));
        ask_contrast(Some(55.0));
        ask_vibrance(Some(40.0));
        ask_warmth(Some(-80.0));
        ask_split(Some(1.0));
        ask_split_pos(Some(99.0));
        ask_enabled(Some(1.0));

        let p = active_params(0.25).unwrap();
        assert_eq!(p.strengths.denoise, 1.0);
        assert_eq!(p.strengths.clarity, 0.0);
        assert!((p.strengths.contrast - 0.55).abs() < 1e-5);
        assert!((p.strengths.vibrance - 0.40).abs() < 1e-5);
        assert_eq!(p.strengths.warmth, -0.5);
        assert!(p.split_enabled);
        assert_eq!(p.split_pos, 0.90);
        assert!((p.color_filter_reduction - 0.25).abs() < 1e-5);

        ask_enabled(Some(0.0));
        ask_preset(Some(0.0));
        ask_split(Some(0.0));
        ask_split_pos(Some(50.0));
    }
}
