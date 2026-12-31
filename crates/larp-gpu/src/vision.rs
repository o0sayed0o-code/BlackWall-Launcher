//! Black Wall Vision & Black Wall Vision ULTRA — native single-pass D3D12
//! visual clarity, 3-scale crystal detail pyramid, dark-channel atmospheric
//! dehaze, 6-band spectral color grading (including tropical crystal water),
//! optical specular micro-bloom, and cinema skin-tone protection.
//!
//! Runs natively pre-UI and pre-FrameGen with 0 bytes diff in game shaders or
//! shader cache, full SDR BT.709 & HDR10 BT.2020 PQ support, and live F10
//! Split-Screen comparison (`Original | Active` and `Vision | ULTRA`).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// Tier 1: Everyday lightweight Black Wall Vision presets (`< 0.35 ms`).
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

/// Tier 2: Cinema-grade Black Wall Vision ULTRA presets (`~0.6–0.9 ms`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum UltraPreset {
    /// Tropical island daylight (Thailand / Maldives crystal turquoise water,
    /// sunlit emerald palms, zero haze, soft golden rim, natural skin lock).
    ParadiseCrystal = 0,
    /// 70mm Hollywood theatrical mastering (deep ACES blacks, optical halation).
    CinemaImax = 1,
    /// Maximum 3-scale sculptural clarity & crisp true-to-life realism.
    HyperPhotoreal = 2,
    /// Wet-asphalt luxury neon glow, electric cyan/magenta pops & deep night blacks.
    ViceNightlife = 3,
}

impl UltraPreset {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::CinemaImax,
            2 => Self::HyperPhotoreal,
            3 => Self::ViceNightlife,
            _ => Self::ParadiseCrystal,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ParadiseCrystal => "Paradise Crystal",
            Self::CinemaImax => "Cinema IMAX",
            Self::HyperPhotoreal => "Hyper Photoreal",
            Self::ViceNightlife => "Vice Nightlife",
        }
    }

    pub fn strengths(self) -> UltraStrengths {
        match self {
            // Natural cinema-grade recalibration: crystal turquoise island water,
            // clean sky, natural fresh foliage (zero phone-HDR neon), 90% skin lock,
            // and zero night black-crush.
            Self::ParadiseCrystal => UltraStrengths {
                denoise: 0.12,
                clarity_3scale: 0.44,
                dehaze: 0.32,
                contrast: 0.24,
                vibrance: 0.30,
                aqua_crystal: 0.78,
                sky_azure: 0.34,
                foliage_emerald: 0.22,
                specular_bloom: 0.18,
                golden_rim: 0.12,
                warmth: 0.01,
            },
            Self::CinemaImax => UltraStrengths {
                denoise: 0.15,
                clarity_3scale: 0.40,
                dehaze: 0.28,
                contrast: 0.36,
                vibrance: 0.22,
                aqua_crystal: 0.22,
                sky_azure: 0.22,
                foliage_emerald: 0.14,
                specular_bloom: 0.26,
                golden_rim: 0.14,
                warmth: -0.02,
            },
            Self::HyperPhotoreal => UltraStrengths {
                denoise: 0.10,
                clarity_3scale: 0.48,
                dehaze: 0.34,
                contrast: 0.28,
                vibrance: 0.24,
                aqua_crystal: 0.24,
                sky_azure: 0.22,
                foliage_emerald: 0.16,
                specular_bloom: 0.12,
                golden_rim: 0.06,
                warmth: 0.00,
            },
            Self::ViceNightlife => UltraStrengths {
                denoise: 0.16,
                clarity_3scale: 0.40,
                dehaze: 0.20,
                contrast: 0.30,
                vibrance: 0.38,
                aqua_crystal: 0.34,
                sky_azure: 0.24,
                foliage_emerald: 0.14,
                specular_bloom: 0.34,
                golden_rim: 0.16,
                warmth: 0.01,
            },
        }
    }
}

/// Live Split-Screen comparison mode (`0` = Off, `1` = Original | Active, `2` = Vision | ULTRA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SplitMode {
    Off = 0,
    OriginalVsActive = 1,
    VisionVsUltra = 2,
}

impl SplitMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::OriginalVsActive,
            2 => Self::VisionVsUltra,
            _ => Self::Off,
        }
    }
}

/// Normalized Tier 1 optical strengths fed directly to `vision_scene`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionStrengths {
    pub denoise: f32,
    pub clarity: f32,
    pub contrast: f32,
    pub vibrance: f32,
    pub warmth: f32,
}

/// Normalized Tier 2 ULTRA optical strengths fed directly to `vision_ultra_scene`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UltraStrengths {
    pub denoise: f32,
    pub clarity_3scale: f32,
    pub dehaze: f32,
    pub contrast: f32,
    pub vibrance: f32,
    pub aqua_crystal: f32,
    pub sky_azure: f32,
    pub foliage_emerald: f32,
    pub specular_bloom: f32,
    pub golden_rim: f32,
    pub warmth: f32,
}

/// Tier 1 frame parameters handed to [`crate::planes::Layer::Vision`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionParams {
    pub strengths: VisionStrengths,
    pub split_enabled: bool,
    pub split_pos: f32,
    pub color_filter_reduction: f32,
}

/// Tier 2 ULTRA frame parameters handed to [`crate::planes::Layer::VisionUltra`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UltraParams {
    pub ultra: UltraStrengths,
    /// User's Tier 1 strengths used on the left side when `split_mode == VisionVsUltra`.
    pub tier1: VisionStrengths,
    pub split_mode: SplitMode,
    pub split_pos: f32,
    pub color_filter_reduction: f32,
}

/// Resolved presenter dispatch for the current frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActiveVision {
    Standard(VisionParams),
    Ultra(UltraParams),
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static PRESET: AtomicU8 = AtomicU8::new(Preset::VividClear as u8);
static ULTRA_ENABLED: AtomicBool = AtomicBool::new(false);
static ULTRA_PRESET: AtomicU8 = AtomicU8::new(UltraPreset::ParadiseCrystal as u8);
static DENOISE: AtomicU32 = AtomicU32::new(0.25_f32.to_bits());
static CLARITY: AtomicU32 = AtomicU32::new(0.42_f32.to_bits());
static CONTRAST: AtomicU32 = AtomicU32::new(0.30_f32.to_bits());
static VIBRANCE: AtomicU32 = AtomicU32::new(0.38_f32.to_bits());
static WARMTH: AtomicU32 = AtomicU32::new(0.0_f32.to_bits());
static SPLIT_MODE: AtomicU8 = AtomicU8::new(SplitMode::Off as u8);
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

pub fn ask_ultra_enabled(value: Option<f64>) {
    ULTRA_ENABLED.store(value.is_some_and(|v| v >= 0.5), Ordering::Relaxed);
}

pub fn is_ultra_enabled() -> bool {
    ULTRA_ENABLED.load(Ordering::Relaxed)
}

pub fn ask_ultra_preset(value: Option<f64>) {
    let idx = value.map(|v| v.round().clamp(0.0, 3.0) as u8).unwrap_or(0);
    ULTRA_PRESET.store(idx, Ordering::Relaxed);
}

pub fn ultra_preset() -> UltraPreset {
    UltraPreset::from_u8(ULTRA_PRESET.load(Ordering::Relaxed))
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
    let idx = value.map(|v| v.round().clamp(0.0, 2.0) as u8).unwrap_or(0);
    SPLIT_MODE.store(idx, Ordering::Relaxed);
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
pub fn split_mode() -> SplitMode {
    SplitMode::from_u8(SPLIT_MODE.load(Ordering::Relaxed))
}
pub fn split_enabled() -> bool {
    split_mode() != SplitMode::Off
}
pub fn split_pos() -> f32 {
    f32::from_bits(SPLIT_POS.load(Ordering::Relaxed))
}

/// Resolves whether Tier 2 ULTRA, Tier 1 Standard Vision, or exact 0.00 ms bypass runs.
pub fn active(color_filter_reduction: f32) -> Option<ActiveVision> {
    if is_ultra_enabled() {
        return Some(ActiveVision::Ultra(UltraParams {
            ultra: ultra_preset().strengths(),
            tier1: preset().params(),
            split_mode: split_mode(),
            split_pos: split_pos(),
            color_filter_reduction,
        }));
    }
    if !is_enabled() {
        return None;
    }
    let strengths = preset().params();
    let split = split_mode() != SplitMode::Off;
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
    Some(ActiveVision::Standard(VisionParams {
        strengths,
        split_enabled: split,
        split_pos: split_pos(),
        color_filter_reduction,
    }))
}

pub(crate) fn set_unavailable(bad: bool) {
    UNAVAILABLE.store(bad, Ordering::Relaxed);
}

pub fn status() -> String {
    let any_on = is_enabled() || is_ultra_enabled();
    if any_on && UNAVAILABLE.load(Ordering::Relaxed) {
        return "Black Wall Vision unavailable for this picture format.".into();
    }
    if is_ultra_enabled() {
        let p = ultra_preset().label();
        return match split_mode() {
            SplitMode::OriginalVsActive => format!("ULTRA Active ({p} · Split: Original | ULTRA)."),
            SplitMode::VisionVsUltra => format!("ULTRA Active ({p} · Split: Vision | ULTRA)."),
            SplitMode::Off => format!("ULTRA Active ({p} · 3-Scale Cinema D3D12)."),
        };
    }
    if is_enabled() {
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
        ask_ultra_enabled(Some(0.0));
        ask_preset(Some(1.0)); // XeSS Crystal
        ask_enabled(Some(0.0));
        assert!(active(0.0).is_none());

        ask_enabled(Some(1.0));
        let Some(ActiveVision::Standard(p)) = active(0.0) else {
            panic!("vision should activate immediately on toggle ON");
        };
        assert_eq!(preset(), Preset::XessCrystal);
        assert!((p.strengths.clarity - 0.46).abs() < 1e-5);
        assert!((p.strengths.denoise - 0.10).abs() < 1e-5);

        ask_enabled(Some(0.0));
        ask_preset(Some(0.0));
        ask_split(Some(0.0));
    }

    #[test]
    fn ultra_toggle_activates_independently_and_supports_dual_split_modes() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ask_enabled(Some(0.0));
        ask_ultra_preset(Some(0.0)); // Paradise Crystal
        ask_split(Some(2.0)); // Vision | ULTRA
        ask_split_pos(Some(55.0));
        ask_ultra_enabled(Some(1.0));

        let Some(ActiveVision::Ultra(u)) = active(0.0) else {
            panic!("ULTRA should activate cleanly even when Tier 1 is off");
        };
        assert_eq!(ultra_preset(), UltraPreset::ParadiseCrystal);
        assert!(u.ultra.aqua_crystal >= 0.75);
        assert!(u.ultra.clarity_3scale >= 0.40 && u.ultra.clarity_3scale <= 0.55);
        assert_eq!(u.split_mode, SplitMode::VisionVsUltra);
        assert!((u.split_pos - 0.55).abs() < 1e-5);
        assert!(status().contains("Paradise Crystal"));

        ask_ultra_enabled(Some(0.0));
        ask_split(Some(0.0));
        ask_split_pos(Some(50.0));
        assert!(active(0.0).is_none());
    }

    #[test]
    fn custom_sliders_and_split_position_clamp_safely() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ask_ultra_enabled(Some(0.0));
        ask_preset(Some(5.0)); // Custom
        ask_denoise(Some(150.0));
        ask_clarity(Some(-20.0));
        ask_contrast(Some(55.0));
        ask_vibrance(Some(40.0));
        ask_warmth(Some(-80.0));
        ask_split(Some(1.0));
        ask_split_pos(Some(99.0));
        ask_enabled(Some(1.0));

        let Some(ActiveVision::Standard(p)) = active(0.25) else {
            panic!("expected standard vision");
        };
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
