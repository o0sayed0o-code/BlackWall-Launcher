//! v1.5.0 Safe In-Launcher Mod Hotkey & Gamepad Combo Configurator + Cross-Mod
//! & Black Wall Reserved-Key Conflict Detector.
//!
//! Design & safety invariants:
//! - NEVER hex-patches compiled `.dll` / `.asi` binaries.
//! - Edits ONLY real config files (`.ini`, `.cfg`) located inside the launcher's
//!   validated `mods/`, VISE `plugins/`, or runner directories.
//! - Preserves all comments, sections, and unrelated user data (e.g. Kerosene's
//!   saved vehicles and `remember.*` options) and writes a `.bak` backup once.
//! - Detects hotkey collisions across ALL enabled mods (including hardcoded DLLs
//!   matched against the curated catalog) and against Black Wall's built-in keys
//!   (`F5`, `F6`, `F7`, `F8`, `F9`, `F10`).

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::config::Config;

use super::catalog_data::CATALOG;

/// Black Wall's own built-in emulator/overlay hotkeys that mods should avoid.
const BLACKWALL_RESERVED_KEYS: &[(&str, &str, &str)] = &[
    ("f5", "Black Wall (F5)", "Black Wall (F5)"),
    ("f6", "Black Wall (F6 Mouse)", "Black Wall (F6 الماوس)"),
    ("f7", "Black Wall (F7 First-Person)", "Black Wall (F7 منظور أول)"),
    ("f9", "Black Wall (F9 Perf Overlay)", "Black Wall (F9 شريط الأداء)"),
    ("f10", "Black Wall (F10 Menu)", "Black Wall (F10 قائمة الإعدادات)"),
];

/// Supported gamepad buttons for combo editors (e.g. `RB+Left`, `LB+A`).
pub const GAMEPAD_BUTTONS: &[&str] = &[
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "LS", "RS", "View", "Menu", "Up", "Down", "Left",
    "Right",
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHotkeyBinding {
    pub key: String,
    pub label_en: String,
    pub label_ar: String,
    pub value: String,
    pub default_value: String,
    /// `"keyboard"` | `"gamepad"`
    pub kind: String,
    pub section: Option<String>,
    pub editable: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHotkeyConflict {
    pub binding_key: String,
    pub value: String,
    pub with_name: String,
    pub is_reserved_blackwall: bool,
    pub message_en: String,
    pub message_ar: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHotkeyInfo {
    pub mod_name: String,
    pub mod_path: String,
    pub enabled: bool,
    pub config_path: Option<String>,
    pub editable: bool,
    pub display_hotkey: String,
    pub bindings: Vec<ModHotkeyBinding>,
    pub conflicts: Vec<ModHotkeyConflict>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyUpdate {
    pub key: String,
    pub value: String,
    pub section: Option<String>,
}

/// Scans all discovered mods (native + VISE plugins/scripts), reads editable
/// hotkey configs where present, falls back to documented catalog hotkeys for
/// hardcoded binary mods, and computes cross-mod + Black Wall key conflicts.
pub fn list_mod_hotkeys(config: &Config) -> Vec<ModHotkeyInfo> {
    let mod_list = super::list(config);
    let mut infos: Vec<ModHotkeyInfo> = Vec::new();

    for m in &mod_list.mods {
        infos.push(inspect_mod_entry(&m.name, &m.path, &m.folder, m.enabled && !m.conflict && !m.shadowed));
    }
    if let Some(vise) = &mod_list.vise {
        for p in &vise.plugins {
            let p_path = vise.plugins_dir.join(&p.name);
            infos.push(inspect_mod_entry(
                &p.name,
                &p_path,
                &vise.plugins_dir,
                vise.enabled && p.enabled && !p.conflict,
            ));
        }
        for s in &vise.scripts {
            let s_path = vise.scripts_dir.join(&s.name);
            infos.push(inspect_mod_entry(
                &s.name,
                &s_path,
                &vise.scripts_dir,
                vise.enabled && s.enabled && !s.conflict,
            ));
        }
    }

    compute_conflicts(&mut infos);
    infos
}

fn inspect_mod_entry(mod_name: &str, mod_path: &Path, folder: &Path, enabled: bool) -> ModHotkeyInfo {
    let lower = mod_name.to_ascii_lowercase();
    let stem = mod_name
        .rsplit_once('.')
        .map_or(mod_name, |(s, _)| s);
    let stem_lower = stem.to_ascii_lowercase();

    // 1. First-class schema: Kerosene.asi -> mods/Kerosene/settings.ini
    if stem_lower == "kerosene" {
        let cfg = folder.join("Kerosene").join("settings.ini");
        if cfg.is_file()
            && let Ok(bindings) = read_kerosene_hotkeys(&cfg)
        {
            let display = summarize_bindings(&bindings);
            return ModHotkeyInfo {
                mod_name: mod_name.to_owned(),
                mod_path: mod_path.to_string_lossy().into_owned(),
                enabled,
                config_path: Some(cfg.to_string_lossy().into_owned()),
                editable: true,
                display_hotkey: display,
                bindings,
                conflicts: Vec::new(),
            };
        }
    }

    // 2. First-class schema: ViceHook.dll -> mods/ViceHook.ini
    if stem_lower == "vicehook" {
        let cfg = folder.join("ViceHook.ini");
        if cfg.is_file()
            && let Ok(bindings) = read_vicehook_hotkeys(&cfg)
        {
            let display = summarize_bindings(&bindings);
            return ModHotkeyInfo {
                mod_name: mod_name.to_owned(),
                mod_path: mod_path.to_string_lossy().into_owned(),
                enabled,
                config_path: Some(cfg.to_string_lossy().into_owned()),
                editable: true,
                display_hotkey: display,
                bindings,
                conflicts: Vec::new(),
            };
        }
    }

    // 3. Generic safe INI/CFG config auto-detection beside the mod or inside `<stem>/`
    let candidates = [
        folder.join(format!("{stem}.ini")),
        folder.join(format!("{stem}.cfg")),
        folder.join(stem).join("settings.ini"),
        folder.join(stem).join("config.ini"),
        folder.join(stem).join(format!("{stem}.ini")),
    ];
    for cfg in candidates {
        if cfg.is_file()
            && !is_non_hotkey_data_ini(&cfg)
            && let Ok(bindings) = read_generic_ini_hotkeys(&cfg)
            && !bindings.is_empty()
        {
            let display = summarize_bindings(&bindings);
            return ModHotkeyInfo {
                mod_name: mod_name.to_owned(),
                mod_path: mod_path.to_string_lossy().into_owned(),
                enabled,
                config_path: Some(cfg.to_string_lossy().into_owned()),
                editable: true,
                display_hotkey: display,
                bindings,
                conflicts: Vec::new(),
            };
        }
    }

    // 4. Hardcoded binary mod (no editable config file yet): match catalog documented hotkey
    let doc_hotkey = catalog_hotkey_for_file(&lower, &stem_lower).unwrap_or_default();
    let mut bindings = Vec::new();
    for (idx, token) in extract_documented_keys(&doc_hotkey).into_iter().enumerate() {
        bindings.push(ModHotkeyBinding {
            key: format!("fixed_{idx}"),
            label_en: "Activation Key (Fixed by Mod)".into(),
            label_ar: "زر التشغيل (ثابت من مطوّر المود)".into(),
            value: token.clone(),
            default_value: token,
            kind: if is_gamepad_combo(&doc_hotkey) {
                "gamepad".into()
            } else {
                "keyboard".into()
            },
            section: None,
            editable: false,
        });
    }

    ModHotkeyInfo {
        mod_name: mod_name.to_owned(),
        mod_path: mod_path.to_string_lossy().into_owned(),
        enabled,
        config_path: None,
        editable: false,
        display_hotkey: doc_hotkey,
        bindings,
        conflicts: Vec::new(),
    }
}

fn is_non_hotkey_data_ini(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "pandamart.ini"
            | "vehicles_saved.ini"
            | "outfits.ini"
            | "look_items.ini"
            | "bodyshape.ini"
            | "restore_point.ini"
            | "saved_npcs.ini"
            | "state.ini"
            | "wear_look.ini"
    )
}

fn catalog_hotkey_for_file(file_lower: &str, stem_lower: &str) -> Option<String> {
    if stem_lower.starts_with("phonemod") {
        return Some("In-Game Smartphone (D-Pad)".into());
    }
    for spec in CATALOG {
        let id_clean = spec.id.replace('-', "");
        let stem_clean = stem_lower.replace(['-', '_', ' '], "");
        if spec.detect_files.iter().any(|f| {
            let fl = f.to_ascii_lowercase();
            fl == file_lower || fl.ends_with(&format!("/{file_lower}")) || fl.ends_with(&format!("\\{file_lower}"))
        }) || stem_clean == id_clean
            || (!id_clean.is_empty() && stem_clean.starts_with(&id_clean) && id_clean.len() >= 4)
        {
            if !spec.hotkeys.is_empty() {
                return Some(spec.hotkeys.to_owned());
            }
        }
    }
    None
}

/// Extracts concrete key tokens like `F4`, `F8`, `F11`, `Insert`, `Delete` from
/// human-readable catalog hotkey descriptions for conflict detection.
fn extract_documented_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let lower = text.to_ascii_lowercase();
    if lower.contains("automatic") || lower.contains("smartphone") || lower.contains("phone") || lower.contains("pause") {
        return keys;
    }
    for raw in text.split(['/', '·', ',', '(', ')']) {
        let tok = raw.trim();
        let norm = normalize_key_token(tok);
        if is_single_conflict_key(&norm) && !keys.iter().any(|k: &String| k.eq_ignore_ascii_case(tok)) {
            keys.push(tok.to_owned());
        }
    }
    keys
}

fn is_single_conflict_key(norm: &str) -> bool {
    matches!(
        norm,
        "f1" | "f2"
            | "f3"
            | "f4"
            | "f5"
            | "f6"
            | "f7"
            | "f8"
            | "f9"
            | "f10"
            | "f11"
            | "f12"
            | "insert"
            | "delete"
            | "home"
            | "end"
            | "page up"
            | "page down"
            | "numpad0"
            | "numpad5"
            | "num *"
            | "num*"
            | "`"
    )
}

fn is_gamepad_combo(val: &str) -> bool {
    let parts: Vec<&str> = val.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|part| GAMEPAD_BUTTONS.iter().any(|b| b.eq_ignore_ascii_case(part)))
}

fn read_kerosene_hotkeys(path: &Path) -> Result<Vec<ModHotkeyBinding>> {
    let text = fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let map = parse_flat_ini(&text);

    const SPECS: &[(&str, &str, &str, &str, &str)] = &[
        ("menu_key", "Open Menu (Keyboard)", "فتح قائمة المود (كيبورد)", "F4", "keyboard"),
        ("menu_pad", "Open Menu (Controller)", "فتح قائمة المود (كنترولر)", "RB+Left", "gamepad"),
        ("favorites_key", "Favorites Menu (Keyboard)", "المفضلة (كيبورد)", "none", "keyboard"),
        ("favorites_pad", "Favorites Menu (Controller)", "المفضلة (كنترولر)", "RB+Up", "gamepad"),
        ("clean_key", "Clean / Photo Mode (Keyboard)", "وضع التصوير النظيف (كيبورد)", "F3", "keyboard"),
        ("ghost_key", "Ghost / Invisible (Keyboard)", "وضع التخفّي (كيبورد)", "F2", "keyboard"),
        ("noclip_key", "Noclip / Free Fly (Keyboard)", "الطيران الحر Noclip (كيبورد)", "F12", "keyboard"),
        ("first_person_key", "First Person Toggle (Keyboard)", "منظور الشخص الأول (كيبورد)", "End", "keyboard"),
        ("spooner_key", "Object Spooner (Keyboard)", "محرّر العناصر Spooner (كيبورد)", "none", "keyboard"),
        ("waypoint_key", "Teleport to Waypoint", "الانتقال للعلامة Waypoint", "none", "keyboard"),
        ("auto_drive_key", "Auto Drive", "القيادة التلقائية", "none", "keyboard"),
        ("vehicle_jump_key", "Vehicle Jump", "قفز المركبة", "none", "keyboard"),
        ("search_key", "Quick Search", "بحث سريع", "none", "keyboard"),
        ("reload_plugins_pad", "Reload Plugins (Controller)", "إعادة تحميل الإضافات (كنترولر)", "none", "gamepad"),
    ];

    let mut out = Vec::new();
    for &(key, en, ar, def, kind) in SPECS {
        let val = map.get(key).cloned().unwrap_or_else(|| def.to_owned());
        out.push(ModHotkeyBinding {
            key: key.to_owned(),
            label_en: en.to_owned(),
            label_ar: ar.to_owned(),
            value: val,
            default_value: def.to_owned(),
            kind: kind.to_owned(),
            section: None,
            editable: true,
        });
    }
    Ok(out)
}

fn read_vicehook_hotkeys(path: &Path) -> Result<Vec<ModHotkeyBinding>> {
    let text = fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let map = parse_sectioned_ini(&text);

    let console_val = map
        .get(&("keys".into(), "console_key".into()))
        .cloned()
        .unwrap_or_else(|| "`".into());
    let reload_val = map
        .get(&("keys".into(), "reload_key".into()))
        .cloned()
        .unwrap_or_else(|| "Insert".into());

    Ok(vec![
        ModHotkeyBinding {
            key: "console_key".into(),
            label_en: "ViceHook Console Key".into(),
            label_ar: "زر فتح سجل/كونسول ViceHook".into(),
            value: console_val,
            default_value: "`".into(),
            kind: "keyboard".into(),
            section: Some("keys".into()),
            editable: true,
        },
        ModHotkeyBinding {
            key: "reload_key".into(),
            label_en: "Reload ASI Plugins Key".into(),
            label_ar: "زر إعادة تحميل إضافات ASI".into(),
            value: reload_val,
            default_value: "Insert".into(),
            kind: "keyboard".into(),
            section: Some("keys".into()),
            editable: true,
        },
    ])
}

fn read_generic_ini_hotkeys(path: &Path) -> Result<Vec<ModHotkeyBinding>> {
    let text = fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let mut section: Option<String> = None;
    let mut out = Vec::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = Some(line[1..line.len() - 1].trim().to_owned());
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let kl = key.to_ascii_lowercase();
        let is_hotkey_key = kl.ends_with("_key")
            || kl.ends_with("_pad")
            || kl.ends_with("hotkey")
            || kl == "key"
            || kl == "hotkey"
            || kl == "togglekey"
            || kl == "menukey"
            || kl == "openkey"
            || kl == "consolekey"
            || kl == "reloadkey";
        if !is_hotkey_key {
            continue;
        }
        let val = v.split(['#', ';']).next().unwrap_or_default().trim();
        let kind = if kl.ends_with("_pad") || is_gamepad_combo(val) {
            "gamepad"
        } else {
            "keyboard"
        };
        let pretty = key.replace('_', " ");
        out.push(ModHotkeyBinding {
            key: key.to_owned(),
            label_en: pretty.clone(),
            label_ar: pretty,
            value: val.to_owned(),
            default_value: val.to_owned(),
            kind: kind.to_owned(),
            section: section.clone(),
            editable: true,
        });
    }
    Ok(out)
}

fn parse_flat_ini(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') || trimmed.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            map.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    map
}

fn parse_sectioned_ini(text: &str) -> HashMap<(String, String), String> {
    let mut map = HashMap::new();
    let mut sec = String::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            sec = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            map.insert((sec.clone(), k.trim().to_ascii_lowercase()), v.trim().to_owned());
        }
    }
    map
}

fn summarize_bindings(bindings: &[ModHotkeyBinding]) -> String {
    let active: Vec<&str> = bindings
        .iter()
        .filter(|b| !is_unset_key(&b.value))
        .take(3)
        .map(|b| b.value.as_str())
        .collect();
    if active.is_empty() {
        "Unassigned".into()
    } else {
        active.join(" · ")
    }
}

fn is_unset_key(v: &str) -> bool {
    let l = v.trim().to_ascii_lowercase();
    l.is_empty() || l == "none" || l == "off" || l == "0" || l == "auto"
}

pub(crate) fn normalize_key_token(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace(" + ", "+")
        .replace("+ ", "+")
        .replace(" +", "+")
}

/// Computes conflicts across ALL enabled mods + Black Wall's reserved keys.
pub(crate) fn compute_conflicts(infos: &mut [ModHotkeyInfo]) {
    // Map normalized key -> list of (mod_index, mod_name, binding_key, raw_value)
    let mut by_key: BTreeMap<String, Vec<(usize, String, String, String)>> = BTreeMap::new();

    for (idx, info) in infos.iter().enumerate() {
        if !info.enabled {
            continue;
        }
        for b in &info.bindings {
            if is_unset_key(&b.value) {
                continue;
            }
            let norm = normalize_key_token(&b.value);
            if norm.is_empty() {
                continue;
            }
            by_key
                .entry(norm)
                .or_default()
                .push((idx, info.mod_name.clone(), b.key.clone(), b.value.clone()));
        }
    }

    for (idx, info) in infos.iter_mut().enumerate() {
        info.conflicts.clear();
        if !info.enabled {
            continue;
        }
        for b in &info.bindings {
            if is_unset_key(&b.value) {
                continue;
            }
            let norm = normalize_key_token(&b.value);
            // 1. Check Black Wall reserved keys
            if let Some((_, bw_en, bw_ar)) = BLACKWALL_RESERVED_KEYS.iter().find(|(k, _, _)| *k == norm) {
                info.conflicts.push(ModHotkeyConflict {
                    binding_key: b.key.clone(),
                    value: b.value.clone(),
                    with_name: (*bw_en).to_owned(),
                    is_reserved_blackwall: true,
                    message_en: format!(
                        "Key '{}' conflicts with {bw_en}. Choose another key to avoid overlap.",
                        b.value
                    ),
                    message_ar: format!(
                        "المفتاح '{}' يتعارض مع {bw_ar} — يرجى اختيار مفتاح آخر لتجنب التعارض.",
                        b.value
                    ),
                });
            }
            // 2. Check collisions with OTHER active enabled mods
            if let Some(holders) = by_key.get(&norm) {
                for (other_idx, other_mod, other_bkey, _) in holders {
                    if *other_idx == idx {
                        continue;
                    }
                    let already = info.conflicts.iter().any(|c| {
                        c.binding_key == b.key && c.with_name.eq_ignore_ascii_case(other_mod)
                    });
                    if !already {
                        info.conflicts.push(ModHotkeyConflict {
                            binding_key: b.key.clone(),
                            value: b.value.clone(),
                            with_name: other_mod.clone(),
                            is_reserved_blackwall: false,
                            message_en: format!(
                                "Conflicts with {} ({other_bkey}) on '{}'. Choose a different key or disable one mod first.",
                                other_mod, b.value
                            ),
                            message_ar: format!(
                                "يتعارض مع المود {} على المفتاح '{}' — يجب اختيار مفاتيح أخرى أو إيقاف أحد المودين أولاً.",
                                other_mod, b.value
                            ),
                        });
                    }
                }
            }
        }
    }
}

/// Validates that `target` lies strictly inside one of the launcher's allowed
/// mod directories (`mods/`, extra mods folder, or VISE `plugins/`/`scripts/`).
fn validate_mod_config_path(config: &Config, target: &Path) -> Result<PathBuf> {
    ensure!(target.is_absolute() && target.is_file(), "Mod config file not found");
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    ensure!(matches!(ext.as_str(), "ini" | "cfg"), "Only .ini and .cfg mod config files can be edited");
    let canonical = target.canonicalize().context("Resolving mod config path")?;
    let mod_list = super::list(config);
    let mut allowed_roots: Vec<PathBuf> = mod_list
        .folders
        .into_iter()
        .filter(|f| f.exists)
        .filter_map(|f| f.path.canonicalize().ok())
        .collect();
    if let Some(vise) = mod_list.vise {
        if let Ok(p) = vise.plugins_dir.canonicalize() {
            allowed_roots.push(p);
        }
        if let Ok(s) = vise.scripts_dir.canonicalize() {
            allowed_roots.push(s);
        }
    }
    ensure!(
        allowed_roots.iter().any(|root| canonical.starts_with(root)),
        "Refused to edit file outside the managed mods folders"
    );
    Ok(canonical)
}

fn validate_hotkey_value(val: &str) -> Result<String> {
    let trimmed = val.trim();
    ensure!(trimmed.len() <= 32, "Hotkey value is too long");
    ensure!(
        !trimmed.chars().any(|c| c.is_control() || c == '\r' || c == '\n' || c == '='),
        "Hotkey contains invalid characters"
    );
    if trimmed.is_empty() {
        return Ok("none".into());
    }
    Ok(trimmed.to_owned())
}

/// Safely updates one or more hotkey entries in a validated mod `.ini`/`.cfg`
/// file while preserving all comments, unrelated lines, and formatting, and
/// creating a one-time `.bak` backup before the first edit.
pub fn save_mod_hotkeys(
    config: &Config,
    config_path: &Path,
    updates: &[HotkeyUpdate],
) -> Result<Vec<ModHotkeyInfo>> {
    ensure!(!updates.is_empty(), "No hotkey changes provided");
    let canonical = validate_mod_config_path(config, config_path)?;

    let mut validated: Vec<(Option<String>, String, String)> = Vec::with_capacity(updates.len());
    for u in updates {
        let key = u.key.trim();
        ensure!(
            !key.is_empty()
                && key.len() <= 64
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
            "Invalid hotkey config key: {key}"
        );
        let val = validate_hotkey_value(&u.value)?;
        let sec = u
            .section
            .as_ref()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        validated.push((sec, key.to_owned(), val));
    }

    let original = fs::read_to_string(&canonical).context("Reading mod config file")?;
    let line_ending = if original.contains("\r\n") { "\r\n" } else { "\n" };

    // Create a one-time `.bak` backup so the user can always recover their exact original file.
    let backup = canonical.with_extension("ini.bak");
    if !backup.exists() {
        let _ = fs::copy(&canonical, &backup);
    }

    let updated = apply_ini_updates(&original, &validated, line_ending)?;
    let tmp = canonical.with_extension("ini.bwtmp");
    fs::write(&tmp, updated.as_bytes()).context("Writing temporary mod config")?;
    if fs::rename(&tmp, &canonical).is_err() {
        fs::write(&canonical, updated.as_bytes()).context("Saving mod config")?;
        let _ = fs::remove_file(&tmp);
    }

    Ok(list_mod_hotkeys(config))
}

fn apply_ini_updates(
    original: &str,
    updates: &[(Option<String>, String, String)],
    eol: &str,
) -> Result<String> {
    let mut pending: Vec<(Option<String>, String, String, bool)> = updates
        .iter()
        .map(|(s, k, v)| (s.clone(), k.clone(), v.clone(), false))
        .collect();
    let mut out_lines: Vec<String> = Vec::new();
    let mut current_section: Option<String> = None;

    for raw in original.trim_start_matches('\u{feff}').lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = Some(trimmed[1..trimmed.len() - 1].trim().to_owned());
            out_lines.push(raw.to_owned());
            continue;
        }
        if !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && !trimmed.starts_with(';')
            && let Some((lhs, _)) = raw.split_once('=')
        {
            let key_clean = lhs.trim();
            if let Some(slot) = pending.iter_mut().find(|(sec, k, _, done)| {
                !*done
                    && k.eq_ignore_ascii_case(key_clean)
                    && match (sec, &current_section) {
                        (Some(want), Some(cur)) => want.eq_ignore_ascii_case(cur),
                        (None, None) => true,
                        (None, Some(_)) => true,
                        (Some(_), None) => false,
                    }
            }) {
                let spaced = lhs.ends_with(' ');
                let new_line = if spaced {
                    format!("{key_clean} = {}", slot.2)
                } else {
                    format!("{key_clean}={}", slot.2)
                };
                out_lines.push(new_line);
                slot.3 = true;
                continue;
            }
        }
        out_lines.push(raw.to_owned());
    }

    // Append any missing keys cleanly (under their section if specified).
    let mut remaining_by_section: BTreeMap<Option<String>, Vec<(String, String)>> = BTreeMap::new();
    for (sec, k, v, done) in pending {
        if !done {
            remaining_by_section.entry(sec).or_default().push((k, v));
        }
    }
    for (sec, pairs) in remaining_by_section {
        if let Some(sec_name) = sec {
            if !current_section
                .as_ref()
                .is_some_and(|c| c.eq_ignore_ascii_case(&sec_name))
            {
                out_lines.push(format!("[{sec_name}]"));
            }
        }
        for (k, v) in pairs {
            out_lines.push(format!("{k}={v}"));
        }
    }

    let mut result = out_lines.join(eol);
    if original.ends_with('\n') {
        result.push_str(eol);
    }
    if result.is_empty() {
        bail!("Refused to write empty mod config");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kerosene_ini_updates_preserve_comments_and_remember_options() {
        let sample = "# Kerosene settings\nmenu_key=F4\nmenu_pad=RB+Left\nremember.player.God Mode=1\n";
        let updated = apply_ini_updates(
            sample,
            &[
                (None, "menu_key".into(), "F8".into()),
                (None, "menu_pad".into(), "RB+A".into()),
            ],
            "\n",
        )
        .unwrap();
        assert!(updated.contains("# Kerosene settings"));
        assert!(updated.contains("menu_key=F8"));
        assert!(updated.contains("menu_pad=RB+A"));
        assert!(updated.contains("remember.player.God Mode=1"));
    }

    #[test]
    fn vicehook_sectioned_ini_updates_preserve_spacing() {
        let sample = "[keys]\nconsole_key = `\nreload_key = Insert\n";
        let updated = apply_ini_updates(
            sample,
            &[(Some("keys".into()), "reload_key".into(), "Home".into())],
            "\n",
        )
        .unwrap();
        assert!(updated.contains("[keys]"));
        assert!(updated.contains("console_key = `"));
        assert!(updated.contains("reload_key = Home"));
    }

    #[test]
    fn conflict_detector_flags_cross_mod_and_blackwall_reserved_collisions() {
        let mut infos = vec![
            ModHotkeyInfo {
                mod_name: "Kerosene.asi".into(),
                mod_path: "mods/Kerosene.asi".into(),
                enabled: true,
                config_path: Some("mods/Kerosene/settings.ini".into()),
                editable: true,
                display_hotkey: "F4".into(),
                bindings: vec![ModHotkeyBinding {
                    key: "menu_key".into(),
                    label_en: "Menu".into(),
                    label_ar: "القائمة".into(),
                    value: "F4".into(),
                    default_value: "F4".into(),
                    kind: "keyboard".into(),
                    section: None,
                    editable: true,
                }],
                conflicts: vec![],
            },
            ModHotkeyInfo {
                mod_name: "ViceX.asi".into(),
                mod_path: "mods/ViceX.asi".into(),
                enabled: true,
                config_path: None,
                editable: false,
                display_hotkey: "F4".into(),
                bindings: vec![ModHotkeyBinding {
                    key: "fixed_0".into(),
                    label_en: "Activation".into(),
                    label_ar: "التشغيل".into(),
                    value: "F4".into(),
                    default_value: "F4".into(),
                    kind: "keyboard".into(),
                    section: None,
                    editable: false,
                }],
                conflicts: vec![],
            },
            ModHotkeyInfo {
                mod_name: "BadMod.asi".into(),
                mod_path: "mods/BadMod.asi".into(),
                enabled: true,
                config_path: None,
                editable: false,
                display_hotkey: "F10".into(),
                bindings: vec![ModHotkeyBinding {
                    key: "fixed_0".into(),
                    label_en: "Activation".into(),
                    label_ar: "التشغيل".into(),
                    value: "F10".into(),
                    default_value: "F10".into(),
                    kind: "keyboard".into(),
                    section: None,
                    editable: false,
                }],
                conflicts: vec![],
            },
        ];

        compute_conflicts(&mut infos);
        assert_eq!(infos[0].conflicts.len(), 1);
        assert_eq!(infos[0].conflicts[0].with_name, "ViceX.asi");
        assert_eq!(infos[1].conflicts.len(), 1);
        assert_eq!(infos[1].conflicts[0].with_name, "Kerosene.asi");
        assert_eq!(infos[2].conflicts.len(), 1);
        assert!(infos[2].conflicts[0].is_reserved_blackwall);

        // Disabling ViceX clears the cross-mod conflict immediately!
        infos[1].enabled = false;
        compute_conflicts(&mut infos);
        assert!(infos[0].conflicts.is_empty());
        assert!(infos[1].conflicts.is_empty());
    }
}
