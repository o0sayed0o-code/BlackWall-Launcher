//! M2 (Part 2): Strict Fail-Closed Validator.
//!
//! This is the SINGLE security & correctness gate for every setting change —
//! whether produced by the deterministic Expert Engine or requested via a
//! constrained local LLM tool call. Anything invalid, unsafe, vendor-mismatched,
//! denylisted, or over VRAM budget is unconditionally rejected.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    budget,
    config::Config,
    hardware::Hardware,
    settings::{DEFAULT, Page, SETTINGS, Values},
};

use super::{
    contracts::{
        FitSummary, MAX_CHANGES_PER_PLAN, RiskLevel, SettingChange, SettingTarget,
        TUNABLE_LAUNCH_KEYS, TUNABLE_SETTINGS_KEYS, is_denylisted,
    },
    profile::{DeviceProfile, GpuVendor},
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ValidationRejection {
    pub key: String,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct ValidatedResult {
    pub changes: Vec<SettingChange>,
    pub candidate_config: Config,
    pub candidate_values: Values,
    pub fit: FitSummary,
    pub risk: RiskLevel,
    pub plan_hash: String,
}

/// Read the current effective string value of a tunable key from `(Config, Values)`.
pub fn current_value(config: &Config, values: &Values, key: &str, target: SettingTarget) -> String {
    match target {
        SettingTarget::LaunchOption => match key {
            "console" => config.launch.console.clone(),
            "resolution" => config.launch.resolution.clone(),
            "dlssPreset" => config.launch.dlss_preset.clone(),
            "rrPreset" => config.launch.rr_preset.clone(),
            "dlssInt8" => config.launch.dlss_int8.clone(),
            "subrenderWorkers" => config.launch.subrender_workers.to_string(),
            "lazyPipelines" => config.launch.lazy_pipelines.to_string(),
            "allowTearing" => config.launch.allow_tearing.to_string(),
            "vsync" => config.launch.vsync.to_string(),
            "asyncCompute" => config.launch.async_compute.to_string(),
            "deferLists" => config.launch.defer_lists.clone(),
            "preludeUploads" => config.launch.prelude_uploads.clone(),
            "rainFix" => config.launch.rain_fix.to_string(),
            "useMfgUnlocker" => config.launch.use_mfg_unlocker.to_string(),
            "rrForceOn" => config.launch.rr_force_on.to_string(),
            "fgAhead" => config.launch.fg_ahead.to_string(),
            "vramRefusalPark" => config.launch.vram_refusal_park.to_string(),
            "xeMfg" => config.launch.xe_mfg.to_string(),
            "prepareRamGuard" => config.launch.prepare_ram_guard.to_string(),
            "prepareMode" => config.launch.prepare_mode.clone(),
            "preloadNoDepthMode" => config.launch.preload_no_depth_mode.clone(),
            "backgroundPreWarm" => config.launch.background_pre_warm.to_string(),
            "backgroundCleaner" => config.launch.background_cleaner.to_string(),
            "backgroundCleanerMode" => config.launch.background_cleaner_mode.clone(),
            _ => String::new(),
        },
        SettingTarget::SettingsIni => values
            .get(key)
            .cloned()
            .unwrap_or_else(|| DEFAULT.to_owned()),
    }
}

/// Apply one validated `SettingChange` onto `(Config, Values)`.
pub fn apply_change_in_memory(
    config: &mut Config,
    values: &mut Values,
    change: &SettingChange,
) -> Result<(), String> {
    match change.target {
        SettingTarget::LaunchOption => match change.key.as_str() {
            "console" => config.launch.console = change.to.clone(),
            "resolution" => config.launch.resolution = change.to.clone(),
            "dlssPreset" => config.launch.dlss_preset = change.to.clone(),
            "rrPreset" => config.launch.rr_preset = change.to.clone(),
            "dlssInt8" => config.launch.dlss_int8 = change.to.clone(),
            "subrenderWorkers" => {
                let n: u8 = change
                    .to
                    .parse()
                    .map_err(|_| format!("invalid subrenderWorkers '{}'", change.to))?;
                if n != 0 && !(5..=8).contains(&n) {
                    return Err(format!("subrenderWorkers out of range: {n}"));
                }
                config.launch.subrender_workers = n;
            }
            "lazyPipelines" => config.launch.lazy_pipelines = parse_bool(&change.to)?,
            "allowTearing" => config.launch.allow_tearing = parse_bool(&change.to)?,
            "vsync" => config.launch.vsync = parse_bool(&change.to)?,
            "asyncCompute" => config.launch.async_compute = parse_bool(&change.to)?,
            "deferLists" => config.launch.defer_lists = change.to.clone(),
            "preludeUploads" => config.launch.prelude_uploads = change.to.clone(),
            "rainFix" => config.launch.rain_fix = parse_bool(&change.to)?,
            "useMfgUnlocker" => config.launch.use_mfg_unlocker = parse_bool(&change.to)?,
            "rrForceOn" => config.launch.rr_force_on = parse_bool(&change.to)?,
            "fgAhead" => config.launch.fg_ahead = parse_bool(&change.to)?,
            "vramRefusalPark" => config.launch.vram_refusal_park = parse_bool(&change.to)?,
            "xeMfg" => config.launch.xe_mfg = parse_bool(&change.to)?,
            "prepareRamGuard" => config.launch.prepare_ram_guard = parse_bool(&change.to)?,
            "prepareMode" => config.launch.prepare_mode = change.to.clone(),
            "preloadNoDepthMode" => config.launch.preload_no_depth_mode = change.to.clone(),
            "backgroundPreWarm" => config.launch.background_pre_warm = parse_bool(&change.to)?,
            "backgroundCleaner" => config.launch.background_cleaner = parse_bool(&change.to)?,
            "backgroundCleanerMode" => config.launch.background_cleaner_mode = change.to.clone(),
            other => return Err(format!("unknown launch option '{other}'")),
        },
        SettingTarget::SettingsIni => {
            if change.to == DEFAULT {
                values.remove(&change.key);
            } else {
                values.insert(change.key.clone(), change.to.clone());
            }
        }
    }
    Ok(())
}

fn parse_bool(s: &str) -> Result<bool, String> {
    match s {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("expected boolean 'true'/'false', got '{s}'")),
    }
}

fn is_valid_launch_value(key: &str, value: &str) -> bool {
    match key {
        "console" => matches!(value, "series-s" | "series-x"),
        "resolution" => {
            value == DEFAULT
                || SETTINGS
                    .iter()
                    .find(|s| s.key == "resolution")
                    .is_some_and(|s| s.choices.iter().any(|c| c.text == value))
        }
        "dlssPreset" => matches!(value, "default" | "K" | "J" | "M" | "L"),
        "rrPreset" => crate::config::RR_PRESETS.contains(&value),
        "dlssInt8" => crate::config::DLSS_INT8_MODES.contains(&value),
        "subrenderWorkers" => matches!(value, "0" | "5" | "6" | "7" | "8"),
        "lazyPipelines" | "allowTearing" | "vsync" | "asyncCompute" | "rainFix"
        | "useMfgUnlocker" | "rrForceOn" | "fgAhead" | "vramRefusalPark" | "xeMfg"
        | "prepareRamGuard" | "backgroundPreWarm" | "backgroundCleaner" => {
            matches!(value, "true" | "false")
        }
        "prepareMode" => matches!(value, "balanced" | "fast" | "full"),
        "preloadNoDepthMode" => matches!(value, "auto" | "drawn"),
        "backgroundCleanerMode" => matches!(value, "confirm" | "auto"),
        "deferLists" => matches!(value, "default" | "off" | "on" | "auto"),
        "preludeUploads" => matches!(value, "default" | "on" | "all"),
        _ => false,
    }
}

/// Strict fail-closed validation of a proposed list of changes.
/// Strips true no-ops (`from == to`), verifies all 9 hard invariants, and returns
/// either a cryptographically hashed `ValidatedResult` or the complete rejection list.
/// Resolves the effective value of a setting, mapping an omitted/default `settings.ini`
/// key to its runtime layer default when defined by `SETTINGS`.
pub(crate) fn effective_setting_value(
    config: &Config,
    values: &Values,
    key: &str,
    target: SettingTarget,
) -> String {
    let raw = current_value(config, values, key, target);
    if target == SettingTarget::SettingsIni
        && raw == DEFAULT
        && let Some(layer_def) = SETTINGS
            .iter()
            .find(|s| s.key == key)
            .and_then(|s| s.target.layer_default())
    {
        return layer_def.to_owned();
    }
    raw
}

/// Returns true when a proposed change would leave the effective runtime value unchanged
/// (either identical to `current_value` or matching the setting's built-in layer default).
pub(crate) fn is_effective_noop(config: &Config, values: &Values, ch: &SettingChange) -> bool {
    let actual_from = current_value(config, values, &ch.key, ch.target);
    if actual_from == ch.to {
        return true;
    }
    ch.target == SettingTarget::SettingsIni
        && actual_from == DEFAULT
        && SETTINGS
            .iter()
            .find(|s| s.key == ch.key)
            .and_then(|s| s.target.layer_default())
            .is_some_and(|d| d == ch.to)
}

pub fn validate_changes(
    profile: &DeviceProfile,
    hw: &Hardware,
    config: &Config,
    values: &Values,
    proposed: &[SettingChange],
    observed_budget_mb: i64,
    allow_experimental: bool,
) -> Result<ValidatedResult, Vec<ValidationRejection>> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    let mut effective = Vec::new();

    for ch in proposed {
        // Guard 1: Denylist & Allowlist
        if is_denylisted(&ch.key) {
            errors.push(ValidationRejection {
                key: ch.key.clone(),
                code: "DENYLISTED".into(),
                message: format!("Key '{}' is strictly protected and cannot be modified by the assistant.", ch.key),
            });
            continue;
        }
        let in_allowlist = match ch.target {
            SettingTarget::LaunchOption => TUNABLE_LAUNCH_KEYS.contains(&ch.key.as_str()),
            SettingTarget::SettingsIni => TUNABLE_SETTINGS_KEYS.contains(&ch.key.as_str()),
        };
        if !in_allowlist {
            errors.push(ValidationRejection {
                key: ch.key.clone(),
                code: "NOT_TUNABLE".into(),
                message: format!("Key '{}' is outside the assistant's verified allowlist.", ch.key),
            });
            continue;
        }

        // Duplicate key check
        if !seen.insert((ch.target as u8, ch.key.clone())) {
            errors.push(ValidationRejection {
                key: ch.key.clone(),
                code: "DUPLICATE_KEY".into(),
                message: format!("Duplicate proposed change for '{}'.", ch.key),
            });
            continue;
        }

        // Guard 2: Choice membership
        match ch.target {
            SettingTarget::LaunchOption => {
                if !is_valid_launch_value(&ch.key, &ch.to) {
                    errors.push(ValidationRejection {
                        key: ch.key.clone(),
                        code: "INVALID_CHOICE".into(),
                        message: format!("Invalid launch value '{}' for '{}'.", ch.to, ch.key),
                    });
                    continue;
                }
            }
            SettingTarget::SettingsIni => {
                let Some(def) = SETTINGS.iter().find(|s| s.key == ch.key) else {
                    errors.push(ValidationRejection {
                        key: ch.key.clone(),
                        code: "UNKNOWN_SETTING".into(),
                        message: format!("Setting '{}' does not exist in SETTINGS.", ch.key),
                    });
                    continue;
                };
                if def.page != Page::Picture && ch.key != "lighting_quality" {
                    errors.push(ValidationRejection {
                        key: ch.key.clone(),
                        code: "NON_PICTURE_SETTING".into(),
                        message: format!("Setting '{}' is not a verified Picture setting.", ch.key),
                    });
                    continue;
                }
                let valid = ch.to == DEFAULT || def.choices.iter().any(|c| c.text == ch.to);
                if !valid {
                    errors.push(ValidationRejection {
                        key: ch.key.clone(),
                        code: "INVALID_CHOICE".into(),
                        message: format!("Value '{}' is not a valid choice for '{}'.", ch.to, ch.key),
                    });
                    continue;
                }
            }
        }

        // Guard 3: Experimental opt-in check (turning OFF is always allowed; turning ON is blocked)
        if !allow_experimental
            && ((matches!(ch.key.as_str(), "neural_rendering" | "frame_warp") && ch.to == "on")
                || (matches!(ch.key.as_str(), "rrForceOn" | "xeMfg") && ch.to == "true"))
        {
            errors.push(ValidationRejection {
                key: ch.key.clone(),
                code: "EXPERIMENTAL_BLOCKED".into(),
                message: format!("Experimental setting '{}' cannot be auto-enabled.", ch.key),
            });
            continue;
        }

        // Guard 4: Vendor / hardware compatibility gate
        let is_nvidia = profile.vendor == GpuVendor::Nvidia;
        if !is_nvidia {
            let nvidia_only_hit = match (ch.key.as_str(), ch.to.as_str()) {
                ("upscaler", "dlss")
                | ("frame_generator", "dlss")
                | ("ray_reconstruction", "on")
                | ("raw_reflections", "on")
                | ("reflex", "on" | "boost")
                | ("frame_warp", "on")
                | ("neural_rendering", "on")
                | ("upscaler_sharpener", "nis")
                | ("useMfgUnlocker", "true")
                | ("rrForceOn", "true")
                | ("fgAhead", "true") => true,
                ("dlssPreset", v) if v != DEFAULT => true,
                ("rrPreset", v) if v != "auto" => true,
                ("dlssInt8", v) if v != "off" => true,
                _ => false,
            };
            if nvidia_only_hit {
                errors.push(ValidationRejection {
                    key: ch.key.clone(),
                    code: "VENDOR_MISMATCH".into(),
                    message: format!(
                        "NVIDIA-only setting '{}={}' is not supported on {:?} hardware.",
                        ch.key, ch.to, profile.vendor
                    ),
                });
                continue;
            }
        }

        // Strip true no-ops (including when `default` already resolves to the exact same layer default)
        if is_effective_noop(config, values, ch) {
            continue;
        }
        let actual_from = current_value(config, values, &ch.key, ch.target);
        let mut normalized = ch.clone();
        normalized.from = actual_from;
        effective.push(normalized);
    }

    // Guard 5: Plan size cap
    if effective.len() > MAX_CHANGES_PER_PLAN {
        errors.push(ValidationRejection {
            key: "*".into(),
            code: "TOO_MANY_CHANGES".into(),
            message: format!(
                "Plan has {} changes, exceeding limit of {}.",
                effective.len(),
                MAX_CHANGES_PER_PLAN
            ),
        });
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    // Apply all effective changes onto a candidate copy for cross-setting & VRAM checks.
    let mut candidate_config = config.clone();
    let mut candidate_values = values.clone();
    for ch in &effective {
        if let Err(msg) = apply_change_in_memory(&mut candidate_config, &mut candidate_values, ch) {
            errors.push(ValidationRejection {
                key: ch.key.clone(),
                code: "APPLY_ERROR".into(),
                message: msg,
            });
        }
    }

    // Guard 6: Cross-setting dependency verification on final candidate state
    let get_s = |k: &str| {
        candidate_values
            .get(k)
            .map(String::as_str)
            .unwrap_or(DEFAULT)
    };
    let upscaler = get_s("upscaler");
    let upscaler_mode = get_s("upscaler_mode");
    let rr = get_s("ray_reconstruction");
    let raw_refl = get_s("raw_reflections");
    let fg = get_s("frame_generation");
    let fg_gen = get_s("frame_generator");

    if raw_refl == "on" && rr != "on" {
        errors.push(ValidationRejection {
            key: "raw_reflections".into(),
            code: "DEPENDENCY_MISSING".into(),
            message: "raw_reflections=on requires ray_reconstruction=on.".into(),
        });
    }
    if rr == "on" && (!profile.supports_rr || !matches!(upscaler, "default" | "dlss")) {
        errors.push(ValidationRejection {
            key: "ray_reconstruction".into(),
            code: "DEPENDENCY_MISSING".into(),
            message: "ray_reconstruction=on requires an RTX GPU with DLSS active.".into(),
        });
    }
    if matches!(fg, "2x" | "3x" | "4x") {
        if upscaler == "off" {
            errors.push(ValidationRejection {
                key: "frame_generation".into(),
                code: "DEPENDENCY_MISSING".into(),
                message: "frame_generation requires an active upscaler (not off).".into(),
            });
        }
        if matches!(fg, "3x" | "4x") && !profile.supports_dlss_mfg {
            errors.push(ValidationRejection {
                key: "frame_generation".into(),
                code: "HARDWARE_UNSUPPORTED".into(),
                message: format!("frame_generation={fg} requires NVIDIA Blackwell or MFG unlocker."),
            });
        }
        if fg_gen == "dlss" && !profile.supports_dlss_fg && !profile.supports_dlss_mfg {
            errors.push(ValidationRejection {
                key: "frame_generator".into(),
                code: "HARDWARE_UNSUPPORTED".into(),
                message: "DLSS Frame Generation requires an RTX 40/50 GPU with Streamline ready.".into(),
            });
        }
        if fg_gen == "fsr" && !profile.supports_fsr_fg {
            errors.push(ValidationRejection {
                key: "frame_generator".into(),
                code: "RUNTIME_MISSING".into(),
                message: "FSR Frame Generation requires the FSR runtime.".into(),
            });
        }
    }
    if upscaler_mode == "native" && candidate_config.launch.console == "series-s" {
        let dlss_active = profile.vendor == GpuVendor::Nvidia && matches!(upscaler, "default" | "dlss");
        let output = if candidate_config.launch.resolution == DEFAULT {
            crate::hardware::auto_output(
                &candidate_config.launch.console,
                candidate_config.launch.ultrawide,
                hw.display_width.zip(hw.display_height),
            )
        } else {
            candidate_config.launch.resolution.clone()
        };
        let native_ok = dlss_active && matches!(output.as_str(), "1920x1080" | "2560x1440");
        if !native_ok {
            errors.push(ValidationRejection {
                key: "upscaler_mode".into(),
                code: "DEPENDENCY_MISSING".into(),
                message: "upscaler_mode=native on Series S is only supported with DLSS at 1080p/1440p.".into(),
            });
        }
    }

    // Guard 7: Built-in Config::validate() check on candidate LaunchOptions
    if let Err(err) = candidate_config.validate() {
        errors.push(ValidationRejection {
            key: "config".into(),
            code: "CONFIG_INVALID".into(),
            message: format!("Candidate config failed launcher validation: {err:#}"),
        });
    }

    // Guard 8: Authoritative VRAM Budget Check via `budget::evaluate_with_observed`
    let before_fit = budget::evaluate_with_observed(hw, config, values, observed_budget_mb);
    let after_fit =
        budget::evaluate_with_observed(hw, &candidate_config, &candidate_values, observed_budget_mb);
    let worsens_over =
        before_fit.verdict == "over" && after_fit.estimated_gb > before_fit.estimated_gb + 0.01;
    let newly_over = before_fit.verdict != "over" && after_fit.verdict == "over";
    if newly_over || worsens_over {
        errors.push(ValidationRejection {
            key: "vram".into(),
            code: "VRAM_OVER_BUDGET".into(),
            message: format!(
                "Proposed settings estimate {:.2} GB VRAM vs {:.2} GB safe budget (verdict: over).",
                after_fit.estimated_gb, after_fit.budget_gb
            ),
        });
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let risk = effective
        .iter()
        .map(|c| c.risk)
        .max()
        .unwrap_or(RiskLevel::Safe);

    // Guard 9: Deterministic integrity fingerprint
    let plan_hash = compute_plan_hash(config, values, &effective);

    Ok(ValidatedResult {
        changes: effective,
        candidate_config,
        candidate_values,
        fit: FitSummary {
            before_verdict: before_fit.verdict.into(),
            after_verdict: after_fit.verdict.into(),
            before_gb: (before_fit.estimated_gb * 100.0).round() / 100.0,
            after_gb: (after_fit.estimated_gb * 100.0).round() / 100.0,
            budget_gb: (after_fit.budget_gb * 100.0).round() / 100.0,
            observed_peak_gb: None,
        },
        risk,
        plan_hash,
    })
}

pub fn compute_plan_hash(config: &Config, values: &Values, changes: &[SettingChange]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(serde_json::to_vec(&config.launch).unwrap_or_default());
    hasher.update(b"|");
    hasher.update(serde_json::to_vec(values).unwrap_or_default());
    hasher.update(b"|");
    hasher.update(serde_json::to_vec(changes).unwrap_or_default());
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::contracts::{EffectVector, RuntimeCaps};
    use crate::assistant::profile::classify_device;
    use crate::hardware::architecture;

    fn change(key: &str, target: SettingTarget, to: &str) -> SettingChange {
        SettingChange {
            key: key.into(),
            label: key.into(),
            target,
            from: DEFAULT.into(),
            to: to.into(),
            reason_id: "test".into(),
            reason_en: "test".into(),
            reason_ar: "اختبار".into(),
            effect: EffectVector::default(),
            requires_restart: false,
            risk: RiskLevel::Safe,
        }
    }

    fn amd_handheld() -> (Hardware, DeviceProfile) {
        let hw = Hardware {
            gpu: Some("AMD Radeon(TM) Graphics".into()),
            arch: architecture(Some("AMD Radeon(TM) Graphics")),
            vendor_id: Some(0x1002),
            vram_bytes: Some(6 << 30),
            display_width: Some(1280),
            display_height: Some(800),
            logical_cores: 16,
            os: "Windows 11".into(),
            driver: None,
            driver_version: None,
            additional_adapters: vec![],
            memory_modules: vec![],
        };
        let profile = classify_device(&hw, Some(16 << 30), 9933, RuntimeCaps::assumed_for_vendor(hw.vendor_id));
        (hw, profile)
    }

    /// Adversarial fuzz / hallucination guard: validator MUST reject 100% of
    /// forbidden, vendor-mismatched, hallucinated, experimental, and OOM proposals.
    #[test]
    fn adversarial_hallucinations_are_100_percent_rejected() {
        let (hw, profile) = amd_handheld();
        let cfg = Config::default();
        let vals = Values::new();

        let bad_cases = vec![
            // Denylisted paths, shader cache, hotkeys, controller remaps
            change("shaderReplace", SettingTarget::LaunchOption, "C:\\evil"),
            change("cacheDir", SettingTarget::LaunchOption, "C:\\evil"),
            change("shaderReplace", SettingTarget::LaunchOption, "C:\\evil\\shaders"),
            change("prepareMode", SettingTarget::LaunchOption, "instant_hack"),
            change("menu_key", SettingTarget::SettingsIni, "F1"),
            change("panel_key", SettingTarget::SettingsIni, "F2"),
            change("first_person_key", SettingTarget::SettingsIni, "F3"),
            change("controller_remap_a", SettingTarget::SettingsIni, "b"),
            // Hallucinated setting / choice
            change("magic_fps_boost", SettingTarget::SettingsIni, "ultra"),
            change("upscaler_mode", SettingTarget::SettingsIni, "super_mega_ultra"),
            change("frame_rate", SettingTarget::SettingsIni, "999"),
            // Untested page key
            change("bvh_quality", SettingTarget::SettingsIni, "ultra"),
            // Vendor mismatch: NVIDIA options on AMD handheld
            change("upscaler", SettingTarget::SettingsIni, "dlss"),
            change("ray_reconstruction", SettingTarget::SettingsIni, "on"),
            change("reflex", SettingTarget::SettingsIni, "boost"),
            change("frame_generator", SettingTarget::SettingsIni, "dlss"),
            change("dlssPreset", SettingTarget::LaunchOption, "K"),
            change("dlssInt8", SettingTarget::LaunchOption, "m-int8"),
            change("useMfgUnlocker", SettingTarget::LaunchOption, "true"),
            // Experimental auto-enable blocked
            change("neural_rendering", SettingTarget::SettingsIni, "on"),
            change("frame_warp", SettingTarget::SettingsIni, "on"),
            // Dependency violations
            change("raw_reflections", SettingTarget::SettingsIni, "on"),
            change("frame_generation", SettingTarget::SettingsIni, "4x"),
            change("upscaler_mode", SettingTarget::SettingsIni, "native"),
        ];

        for bad in bad_cases {
            let res = validate_changes(&profile, &hw, &cfg, &vals, &[bad.clone()], 9933, false);
            assert!(
                res.is_err(),
                "Validator FAILED TO REJECT adversarial input: {}={}",
                bad.key,
                bad.to
            );
        }
    }

    #[test]
    fn vram_over_budget_proposal_is_rejected_on_small_gpu() {
        let hw = Hardware {
            gpu: Some("NVIDIA GeForce RTX 3050 Laptop GPU".into()),
            arch: architecture(Some("NVIDIA GeForce RTX 3050 Laptop GPU")),
            vendor_id: Some(0x10de),
            vram_bytes: Some(4 << 30),
            display_width: Some(1920),
            display_height: Some(1080),
            logical_cores: 12,
            os: "Windows 11".into(),
            driver: None,
            driver_version: None,
            additional_adapters: vec![],
            memory_modules: vec![],
        };
        let profile = classify_device(&hw, Some(16 << 30), 0, RuntimeCaps::assumed_for_vendor(hw.vendor_id));
        let cfg = Config::default();
        let vals = Values::new();
        let bomb = vec![
            change("console", SettingTarget::LaunchOption, "series-x"),
            change("resolution", SettingTarget::LaunchOption, "3840x2160"),
            change("upscaler_mode", SettingTarget::SettingsIni, "quality"),
        ];
        let res = validate_changes(&profile, &hw, &cfg, &vals, &bomb, 0, false);
        assert!(res.is_err(), "4K Series X on 4 GB VRAM must be rejected");
    }
}
