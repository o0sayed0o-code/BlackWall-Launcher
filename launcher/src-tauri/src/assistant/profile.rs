//! M2 (Part 1): Deterministic Device Profiler.
//! Classifies GPU vendor/tier, VRAM budget, system RAM, CPU cores, display, and
//! form factor (Desktop / Laptop / Handheld such as Lenovo Legion Go or ROG Ally).

use serde::{Deserialize, Serialize};

use crate::hardware::Hardware;

use super::contracts::{Goal, RuntimeCaps};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FormFactor {
    Desktop,
    Laptop,
    Handheld,
}

impl FormFactor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Laptop => "laptop",
            Self::Handheld => "handheld",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop PC",
            Self::Laptop => "Laptop",
            Self::Handheld => "Handheld Gaming PC",
        }
    }

    pub fn label_ar(self) -> &'static str {
        match self {
            Self::Desktop => "حاسوب مكتبي",
            Self::Laptop => "لابتوب",
            Self::Handheld => "جهاز ألعاب محمول (Handheld)",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProfile {
    pub form_factor: FormFactor,
    pub form_factor_en: String,
    pub form_factor_ar: String,
    pub vendor: GpuVendor,
    pub arch: String,
    pub gpu_name: String,
    /// Performance tier 1 (handheld/entry) .. 5 (flagship 20 GB+).
    pub gpu_tier: u8,
    pub vram_gb: f32,
    pub effective_vram_budget_gb: f32,
    pub system_ram_gb: f32,
    pub is_uma_apu: bool,
    pub logical_cores: usize,
    pub display_width: u32,
    pub display_height: u32,
    pub driver_label: String,
    pub recommended_goal: Goal,
    pub recommended_llm_model: String,
    pub supports_dlss: bool,
    pub supports_rr: bool,
    pub supports_dlss_fg: bool,
    pub supports_dlss_mfg: bool,
    pub supports_fsr_fg: bool,
    pub supports_reflex: bool,
    pub supports_int8_rr: bool,
}

/// Detect total installed physical RAM on the current host (bytes).
pub fn detect_system_ram_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `status` has valid `dwLength` and lives for the call.
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() && status.ullTotalPhys > 0 {
            return Some(status.ullTotalPhys);
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

pub fn classify_device(
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    caps: RuntimeCaps,
) -> DeviceProfile {
    let gpu_name = hw
        .gpu
        .clone()
        .unwrap_or_else(|| "Unknown GPU".into());
    let lower = gpu_name.to_ascii_lowercase();

    let vendor = match hw.vendor_id {
        Some(0x10de) => GpuVendor::Nvidia,
        Some(0x1002) => GpuVendor::Amd,
        Some(0x8086) => GpuVendor::Intel,
        _ => {
            if matches!(hw.arch.as_str(), "turing" | "ampere" | "ada" | "blackwell")
                || lower.contains("nvidia")
                || lower.contains("geforce")
                || lower.contains("rtx")
                || lower.contains("gtx")
            {
                GpuVendor::Nvidia
            } else if hw.arch.starts_with("rdna")
                || lower.contains("amd")
                || lower.contains("radeon")
            {
                GpuVendor::Amd
            } else if hw.arch == "arc" || lower.contains("intel") {
                GpuVendor::Intel
            } else {
                GpuVendor::Unknown
            }
        }
    };

    let vram_bytes = hw.vram_bytes.unwrap_or_default();
    let vram_mib = (vram_bytes as f64 / 1_048_576.0).round() as i64;
    let vram_gb = (vram_bytes as f64 / 1_073_741_824.0) as f32;
    let model = crate::budget::vram::model();
    let budget_mib = model.budget(vram_mib, observed_budget_mb, 0);
    let effective_vram_budget_gb = (budget_mib as f32 / 1024.0).max(0.0);

    // Derive total RAM from OS query or SMBIOS memory modules fallback.
    let smbios_ram: u64 = hw.memory_modules.iter().map(|m| m.capacity_bytes).sum();
    let ram_bytes = system_ram_bytes.unwrap_or(smbios_ram);
    let system_ram_gb = (ram_bytes as f64 / 1_073_741_824.0) as f32;

    let display_width = hw.display_width.unwrap_or(1920);
    let display_height = hw.display_height.unwrap_or(1080);

    let is_amd_apu = vendor == GpuVendor::Amd
        && (lower.contains("radeon(tm) graphics")
            || lower == "amd radeon graphics"
            || lower.contains("radeon graphics")
            || lower.contains("780m")
            || lower.contains("680m")
            || lower.contains("890m")
            || lower.contains("880m")
            || lower.contains("760m")
            || lower.contains("740m")
            || lower.contains("van gogh")
            || lower.contains("aerith")
            || lower.contains("z1"));
    let is_intel_igpu = vendor == GpuVendor::Intel
        && (lower.contains("arc(tm) graphics")
            || lower.contains("arc 140v")
            || lower.contains("arc 130v")
            || lower.contains("iris")
            || lower.contains("uhd"));
    let is_uma_apu = is_amd_apu || is_intel_igpu;

    let is_laptop_gpu = lower.contains("laptop")
        || lower.contains("mobile")
        || lower.contains("max-q")
        || lower.ends_with(" m")
        || lower.contains("rtx 2050");

    // Handheld gaming PC detection (Lenovo Legion Go, ROG Ally, Steam Deck, MSI Claw, Ayaneo, GPD).
    let handheld_display = matches!(
        (display_width, display_height),
        (1280, 800) | (1280, 720) | (1920, 1200) | (1920, 1080) | (2560, 1600) | (1600, 900)
    );
    let form_factor = if is_uma_apu
        && hw.additional_adapters.is_empty()
        && (handheld_display || hw.logical_cores <= 16)
    {
        // Note: 1280x800 / 2560x1600 / 1920x1080 on Ryzen Z1 Extreme / Radeon 780M / Arc 140V APUs
        // without a discrete dGPU should default to Handheld optimization heuristics.
        if matches!((display_width, display_height), (1280, 800) | (1280, 720) | (2560, 1600))
            || lower.contains("780m")
            || lower.contains("z1")
            || lower.contains("van gogh")
            || lower.contains("aerith")
            || lower.contains("140v")
            || (is_amd_apu && vram_gb <= 8.5)
        {
            FormFactor::Handheld
        } else {
            FormFactor::Laptop
        }
    } else if is_laptop_gpu || (is_uma_apu && !hw.additional_adapters.is_empty()) {
        FormFactor::Laptop
    } else {
        FormFactor::Desktop
    };

    let gpu_tier = classify_gpu_tier(vendor, &hw.arch, &lower, vram_gb, is_uma_apu);

    let is_nvidia = vendor == GpuVendor::Nvidia;
    let is_rtx = is_nvidia && (lower.contains("rtx") || matches!(hw.arch.as_str(), "ampere" | "ada" | "blackwell"));
    let supports_dlss = is_rtx && caps.dlss_sr_ready;
    let supports_rr = is_rtx && caps.dlss_rr_ready;
    let supports_dlss_fg = is_nvidia
        && matches!(hw.arch.as_str(), "ada" | "blackwell")
        && caps.streamline_fg_ready;
    let supports_dlss_mfg = is_nvidia
        && (hw.arch == "blackwell" || caps.mfg_unlocker_ready)
        && caps.streamline_fg_ready;
    let supports_fsr_fg = caps.fsr_ready;
    let supports_reflex = is_nvidia;
    let supports_int8_rr = is_rtx && matches!(hw.arch.as_str(), "turing" | "ampere");

    let recommended_goal = if form_factor == FormFactor::Handheld {
        Goal::Handheld
    } else {
        Goal::Balanced
    };

    // Per user decision: default Qwen3-4B (more accurate) on systems with >= 8 GB OS RAM
    // (including 16 GB UMA handhelds like Legion Go with 6 GB VRAM + ~9.7 GB OS RAM),
    // auto-fallback to lighter Qwen3-1.7B on constrained < 8 GB OS RAM systems.
    let recommended_llm_model = if system_ram_gb > 0.5 && system_ram_gb < 8.0 {
        "qwen3-1.7b".into()
    } else {
        "qwen3-4b".into()
    };

    DeviceProfile {
        form_factor,
        form_factor_en: form_factor.label_en().into(),
        form_factor_ar: form_factor.label_ar().into(),
        vendor,
        arch: hw.arch.clone(),
        gpu_name,
        gpu_tier,
        vram_gb,
        effective_vram_budget_gb,
        system_ram_gb,
        is_uma_apu,
        logical_cores: hw.logical_cores,
        display_width,
        display_height,
        driver_label: hw
            .driver_version
            .clone()
            .or_else(|| hw.driver.clone())
            .unwrap_or_else(|| "Unknown".into()),
        recommended_goal,
        recommended_llm_model,
        supports_dlss,
        supports_rr,
        supports_dlss_fg,
        supports_dlss_mfg,
        supports_fsr_fg,
        supports_reflex,
        supports_int8_rr,
    }
}

fn classify_gpu_tier(
    vendor: GpuVendor,
    arch: &str,
    lower: &str,
    vram_gb: f32,
    is_uma_apu: bool,
) -> u8 {
    if is_uma_apu {
        return 1;
    }
    let compact = lower.replace(' ', "");
    match vendor {
        GpuVendor::Nvidia => {
            if compact.contains("5090")
                || compact.contains("4090")
                || compact.contains("3090")
                || vram_gb >= 19.5
            {
                5
            } else if compact.contains("5080")
                || compact.contains("5070ti")
                || compact.contains("4080")
                || compact.contains("4070tisuper")
                || (matches!(arch, "ada" | "blackwell") && vram_gb >= 15.0)
            {
                4
            } else if compact.contains("5070")
                || compact.contains("4070")
                || compact.contains("3080")
                || compact.contains("3070ti")
                || vram_gb >= 10.5
            {
                3
            } else if compact.contains("5060")
                || compact.contains("4060")
                || compact.contains("3070")
                || compact.contains("3060")
                || compact.contains("2080")
                || compact.contains("2070")
                || compact.contains("2060")
                || vram_gb >= 7.5
            {
                2
            } else {
                1
            }
        }
        GpuVendor::Amd => {
            if compact.contains("7900xtx") || compact.contains("7900xt") || vram_gb >= 19.5 {
                5
            } else if compact.contains("9070")
                || compact.contains("7900gre")
                || compact.contains("7800xt")
                || compact.contains("6950")
                || compact.contains("6900")
                || compact.contains("6800")
                || vram_gb >= 15.0
            {
                4
            } else if compact.contains("7700")
                || compact.contains("6750")
                || compact.contains("6700")
                || vram_gb >= 10.5
            {
                3
            } else if compact.contains("7600")
                || compact.contains("6650")
                || compact.contains("6600")
                || vram_gb >= 7.5
            {
                2
            } else {
                1
            }
        }
        GpuVendor::Intel => {
            if compact.contains("b580") || compact.contains("a770") || vram_gb >= 11.5 {
                3
            } else if compact.contains("a750") || compact.contains("b570") || vram_gb >= 7.5 {
                2
            } else {
                1
            }
        }
        GpuVendor::Unknown => {
            if vram_gb >= 15.0 {
                4
            } else if vram_gb >= 11.0 {
                3
            } else if vram_gb >= 7.5 {
                2
            } else {
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::architecture;

    fn mock_hw(gpu: &str, vendor_id: u32, vram_gb: f64, w: u32, h: u32, cores: usize) -> Hardware {
        Hardware {
            gpu: Some(gpu.into()),
            arch: architecture(Some(gpu)),
            vendor_id: Some(vendor_id),
            vram_bytes: Some((vram_gb * 1_073_741_824.0) as usize),
            display_width: Some(w),
            display_height: Some(h),
            logical_cores: cores,
            os: "Windows 11".into(),
            driver: None,
            driver_version: None,
            additional_adapters: vec![],
            memory_modules: vec![],
        }
    }

    #[test]
    fn classifies_legion_go_as_handheld_tier1_amd() {
        let hw = mock_hw("AMD Radeon(TM) Graphics", 0x1002, 6.0, 1280, 800, 16);
        let p = classify_device(&hw, Some(16 << 30), 9933, RuntimeCaps::assumed_for_vendor(hw.vendor_id));
        assert_eq!(p.form_factor, FormFactor::Handheld);
        assert_eq!(p.vendor, GpuVendor::Amd);
        assert_eq!(p.gpu_tier, 1);
        assert!(p.is_uma_apu);
        assert_eq!(p.recommended_goal, Goal::Handheld);
        assert!(!p.supports_dlss);
        assert!(!p.supports_rr);
        assert!(!p.supports_reflex);
        assert_eq!(p.recommended_llm_model, "qwen3-4b");
    }

    #[test]
    fn classifies_rtx_5090_and_low_ram_correctly() {
        let hw = mock_hw("NVIDIA GeForce RTX 5090", 0x10de, 32.0, 3840, 2160, 24);
        let p = classify_device(&hw, Some(64 << 30), 0, RuntimeCaps::assumed_for_vendor(hw.vendor_id));
        assert_eq!(p.form_factor, FormFactor::Desktop);
        assert_eq!(p.vendor, GpuVendor::Nvidia);
        assert_eq!(p.gpu_tier, 5);
        assert!(p.supports_dlss && p.supports_dlss_fg && p.supports_dlss_mfg);

        let low = mock_hw("NVIDIA GeForce RTX 3060 Laptop GPU", 0x10de, 6.0, 1920, 1080, 12);
        let lp = classify_device(&low, Some(7 << 30), 0, RuntimeCaps::assumed_for_vendor(low.vendor_id));
        assert_eq!(lp.form_factor, FormFactor::Laptop);
        assert!(lp.supports_int8_rr);
        assert_eq!(lp.recommended_llm_model, "qwen3-1.7b");
    }
}
