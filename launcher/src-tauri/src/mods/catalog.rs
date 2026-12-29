//! Curated Black Wall v1.4.0 Mods Catalog & Opt-In VISE 1.2.1 Installer.
//!
//! Strict safety invariants:
//! - ZERO automatic network calls: `list_catalog` is 100% offline/local.
//! - Network downloads ONLY occur when the user explicitly clicks Install/Update.
//! - Strict HTTPS allowlist (`github.com`, `objects.githubusercontent.com`,
//!   `release-assets.githubusercontent.com`, `codeload.github.com`) via GitHub web
//!   `releases/latest` + `expanded_assets/<tag>` (avoids `api.github.com` 403 rate limits).
//! - Mandatory SHA-256 verification for pinned bundles (VISE 1.2.1) and whenever GitHub
//!   publishes a digest in `expanded_assets`.
//! - Safe ZIP extraction with zip-slip rejection, extension allowlist (never `.exe`/`.bat`/`.cmd`/`.ps1`),
//!   150 MiB cap, and transactional rollback manifests under `<base>/mod-catalog-backups/<id>/`.

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State, async_runtime};

use super::{check_dir, list as list_installed_mods, metadata, runner, safe_name, updates, vise_config};
use crate::{Launcher, Reply, change_mod, config::Config, platform, reply, settings};

const MAX_DOWNLOAD_BYTES: u64 = 150 * 1024 * 1024;
const MAX_HTML_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 512;
const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 300 * 1024 * 1024;
const BACKUP_ROOT: &str = "mod-catalog-backups";

/// Verified SHA-256 for official `letilav0/VISE` v1.2.1 `VISE-Runner-Bundle-1.2.1-windows-x64.zip`.
pub const VISE_121_PINNED_SHA256: &str =
    "b874dc72a866b4664751e998f58dc87a9cf3fdd95afe233f6984e1f7f20348aa";

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    AutoZip,
    AutoFile,
    ViseRunner,
    ManualRelease,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    ModsDir,
    VisePlugins,
    RunnerRoot,
}

#[derive(Clone, Copy, Debug)]
pub struct CatalogModSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub repo: &'static str,
    pub homepage_url: &'static str,
    pub latest_known_tag: &'static str,
    pub install_mode: InstallMode,
    pub asset_include: &'static [&'static str],
    pub asset_exclude: &'static [&'static str],
    pub pinned_tag: Option<&'static str>,
    pub pinned_sha256: Option<&'static str>,
    pub target_kind: TargetKind,
    pub requires: &'static [&'static str],
    pub conflicts_with: &'static [&'static str],
    pub detect_files: &'static [&'static str],
    pub hotkeys: &'static str,
    pub perf_impact: &'static str,
    pub summary_en: &'static str,
    pub summary_ar: &'static str,
    pub notes_en: &'static str,
    pub notes_ar: &'static str,
    pub is_new: bool,
}

/// All 19 curated mods (every single GitHub repository verified live HTTP 200).
pub const CATALOG: &[CatalogModSpec] = &[
    // --- 1. Loaders & Frameworks ---
    CatalogModSpec {
        id: "vicehook",
        name: "ViceHook (+ ViceMenu)",
        author: "0x000NULL",
        category: "loaders",
        repo: "0x000NULL/vicehook",
        homepage_url: "https://github.com/0x000NULL/vicehook",
        latest_known_tag: "v0.37.0",
        install_mode: InstallMode::AutoZip,
        asset_include: &["vicehook-", "windows-x64.zip"],
        asset_exclude: &[".sha256", "dotnet", "conformance", "loader"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["vicehook.dll"],
        hotkeys: "F4 (ViceMenu)",
        perf_impact: "low",
        summary_en: "Core native ASI script loader and hook runtime required by Kerosene and ViceHook ASI mods.",
        summary_ar: "المُحمِّل الأساسي لإضافات ASI ومُشغّل الخطافات اللازم لمود Kerosene ومودات ViceHook.",
        notes_en: "Install first if you use Kerosene.asi or other ViceHook plugins. Stable on both AMD and NVIDIA.",
        notes_ar: "ثبّته أولاً إذا كنت تستخدم Kerosene.asi أو إضافات ViceHook. مستقر تماماً على AMD وNVIDIA.",
        is_new: true,
    },
    CatalogModSpec {
        id: "vise",
        name: "VISE (VI Script Extender)",
        author: "letilav0",
        category: "loaders",
        repo: "letilav0/VISE",
        homepage_url: "https://github.com/letilav0/VISE",
        latest_known_tag: "v1.2.1",
        install_mode: InstallMode::ViseRunner,
        asset_include: &["vise-runner-bundle-", "windows-x64.zip"],
        asset_exclude: &["linux", "sdk", "manager", "kelvaroq"],
        pinned_tag: Some("v1.2.1"),
        pinned_sha256: Some(VISE_121_PINNED_SHA256),
        target_kind: TargetKind::RunnerRoot,
        requires: &[],
        conflicts_with: &["viper"],
        detect_files: &["vise_core.dll", "xinput1_4.dll"],
        hotkeys: "Automatic (xinput1_4 proxy)",
        perf_impact: "low",
        summary_en: "Official VISE v1.2.1 Script Extender runner bundle with SHA-256 verification. Unlocks Luau scripts and VISE plugins.",
        summary_ar: "حزمة التشغيل الرسمية لموسّع السكربتات VISE v1.2.1 مع تحقق SHA-256 صارم. يفتح باب إضافات VISE وسكربتات Luau.",
        notes_en: "100% opt-in. Installs alongside blackwall.exe and can be toggled on/off anytime from the Installed tab. Avoid combining xinput1_4.dll with VIper.",
        notes_ar: "اختياري بالكامل. يُثبّت بجانب blackwall.exe ويمكن تشغيله أو إيقافه بضغطة واحدة من تبويب المثبّتة. تجنب جمعه مع VIper على نفس ملف xinput1_4.dll.",
        is_new: true,
    },
    CatalogModSpec {
        id: "viper",
        name: "VIper Framework",
        author: "viper-community",
        category: "loaders",
        repo: "viper-community/viper",
        homepage_url: "https://github.com/viper-community/viper",
        latest_known_tag: "v0.3.12",
        install_mode: InstallMode::AutoZip,
        asset_include: &["viper-framework", ".zip"],
        asset_exclude: &[".sig", ".toml", "install"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &["vise"],
        detect_files: &["viper_core.dll", "viper_trainer.dll"],
        hotkeys: "F5 (Trainer UI)",
        perf_impact: "low",
        summary_en: "Modular community modding framework with built-in ASI loader, hot-reload, KBM helper, and HTML overlay trainer.",
        summary_ar: "إطار عمل معياري للمودات مع محمّل ASI وإعادة تحميل فورية وواجهة Trainer مدمجة.",
        notes_en: "Alternative loader ecosystem to VISE. Avoid running both VISE and VIper xinput1_4 proxies simultaneously.",
        notes_ar: "منظومة بديلة لـ VISE. تجنّب تفعيل وكيل xinput1_4 لكل من VISE وVIper معاً في نفس الوقت.",
        is_new: true,
    },
    // --- 2. Trainers & Mod Menus ---
    CatalogModSpec {
        id: "kerosene",
        name: "Kerosene",
        author: "ACDevkit",
        category: "trainers",
        repo: "ACDevkit/Kerosene",
        homepage_url: "https://github.com/ACDevkit/Kerosene",
        latest_known_tag: "v0.15.0-alpha",
        install_mode: InstallMode::AutoZip,
        asset_include: &["kerosene", "-larp.zip"],
        asset_exclude: &["victory", "darner", "sha256"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &["vicehook"],
        conflicts_with: &[],
        detect_files: &["kerosene.asi"],
        hotkeys: "F5 / Controller LB+DPad",
        perf_impact: "medium",
        summary_en: "Feature-rich trainer & sandbox menu (LARP edition) with vehicle/ped spawning, teleports, weather, and saved state.",
        summary_ar: "قائمة تعديلات شاملة (نسخة LARP المتوافقة) لاستدعاء المركبات والشخصيات والانتقال الفوري والطقس وحفظ الإعدادات.",
        notes_en: "Automatically selects the -larp.zip build (never victory-darner). Disabling update_check/workshop/previews in Kerosene/settings.ini minimizes startup hitching.",
        notes_ar: "يختار نسخة -larp.zip تلقائياً. تعطيل فحص التحديثات والمعاينات في Kerosene/settings.ini يقلل التقطيع عند بداية اللعبة.",
        is_new: true,
    },
    CatalogModSpec {
        id: "menyoo-dx12",
        name: "Menyoo DX12",
        author: "joeplenty",
        category: "trainers",
        repo: "joeplenty/menyoo-dx12",
        homepage_url: "https://github.com/joeplenty/menyoo-dx12",
        latest_known_tag: "v4.3.2",
        install_mode: InstallMode::AutoZip,
        asset_include: &["menyoo-dx12", "windows-x64.zip"],
        asset_exclude: &["online", "server", "linux"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["menyoo", "menyoo-dx12.dll"],
        hotkeys: "F8",
        perf_impact: "medium",
        summary_en: "Classic Menyoo-style DX12 overlay trainer with Object Spooner, vehicle customizer, wardrobe, and world controls.",
        summary_ar: "قائمة Menyoo الشهيرة بواجهة DX12 تشمل أداة Object Spooner وتعديل المركبات والملابس والتحكم بالعالم.",
        notes_en: "Installs the clean single-player Windows x64 build (excludes server/online bundles).",
        notes_ar: "يثبّت نسخة اللعب الفردي لنظام Windows x64 تلقائياً بدون ملفات السيرفر.",
        is_new: true,
    },
    CatalogModSpec {
        id: "worldsmith",
        name: "WorldSmith Trainer VI",
        author: "Coalmeow",
        category: "trainers",
        repo: "Coalmeow/WorldSmithTrainerVI",
        homepage_url: "https://github.com/Coalmeow/WorldSmithTrainerVI",
        latest_known_tag: "source",
        install_mode: InstallMode::ManualRelease,
        asset_include: &[],
        asset_exclude: &[],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["worldsmith.dll", "worldsmith.asi"],
        hotkeys: "F6",
        perf_impact: "low",
        summary_en: "Lightweight world & entity sandbox trainer focused on clean editing tools and minimal overlay overhead.",
        summary_ar: "أداة Trainer خفيفة لبناء العالم والتحكم بالكائنات بأقل استهلاك ممكن للموارد.",
        notes_en: "Currently published as source on GitHub without a prebuilt binary zip — click Open GitHub to inspect or build.",
        notes_ar: "منشور حالياً ككود مصدري على GitHub بدون ملف مضغوط جاهز — اضغط فتح GitHub للاطلاع أو البناء.",
        is_new: true,
    },
    CatalogModSpec {
        id: "m0-mod-menu",
        name: "M0 Mod Menu",
        author: "PyromancerFlange",
        category: "trainers",
        repo: "PyromancerFlange/gta-6-mod-menu",
        homepage_url: "https://github.com/PyromancerFlange/gta-6-mod-menu",
        latest_known_tag: "v1.0.0",
        install_mode: InstallMode::ManualRelease,
        asset_include: &[],
        asset_exclude: &[],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["m0", "gta6modmenu"],
        hotkeys: "Insert / F4",
        perf_impact: "low",
        summary_en: "Compact trainer menu covering player cheats, weapons, time/weather, and quick teleport presets.",
        summary_ar: "قائمة تعديلات خفيفة وسريعة لقدرات اللاعب والأسلحة والطقس والانتقال السريع.",
        notes_en: "Upstream distributes a .rar archive — click Open GitHub Releases to download and extract safely into your mods folder.",
        notes_ar: "المطور يرفع الإصدار بصيغة .rar — اضغط فتح الإصدارات لتنزيله وفك ضغطه بأمان داخل مجلد المودات.",
        is_new: true,
    },
    CatalogModSpec {
        id: "sunsetx",
        name: "SunsetX Mod Menu",
        author: "diablo4466",
        category: "trainers",
        repo: "diablo4466/SunsetX-Mod-Menu-GTA-6-PC",
        homepage_url: "https://github.com/diablo4466/SunsetX-Mod-Menu-GTA-6-PC",
        latest_known_tag: "v4.0",
        install_mode: InstallMode::AutoZip,
        asset_include: &["sunsetx", ".zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["sunsetx"],
        hotkeys: "F4 / Num*",
        perf_impact: "low",
        summary_en: "Styled Vice-themed mod menu featuring player god-mode, vehicle spawner, weapons, and quick freeroam utilities.",
        summary_ar: "قائمة مودات بتصميم مستوحى من فايس سيتي تشمل خيارات اللاعب والمركبات والأسلحة وأدوات اللعب الحر.",
        notes_en: "Avoid running multiple heavy trainers active at once to prevent hotkey overlaps.",
        notes_ar: "تجنب تشغيل أكثر من قائمة Trainer ثقيلة في آن واحد لتفادي تعارض الاختصارات.",
        is_new: true,
    },
    CatalogModSpec {
        id: "cpvice",
        name: "cpVICE",
        author: "zPorto",
        category: "trainers",
        repo: "zPorto/cpVICE",
        homepage_url: "https://github.com/zPorto/cpVICE",
        latest_known_tag: "v1.3.0",
        install_mode: InstallMode::AutoZip,
        asset_include: &["cpvice", "win64.zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["cpvice"],
        hotkeys: "F6",
        perf_impact: "low",
        summary_en: "Clean, responsive trainer & developer utility focused on quick freeroam testing and vehicle/world tweaks.",
        summary_ar: "أداة Trainer نظيفة وسريعة الاستجابة مخصصة لتجربة اللعب الحر وتعديلات المركبات والعالم.",
        notes_en: "Extracts cleanly into your Black Wall mods folder with automatic rollback support.",
        notes_ar: "يُثبّت بنظافة داخل مجلد المودات مع دعم كامل للتراجع التلقائي.",
        is_new: true,
    },
    CatalogModSpec {
        id: "gta6master",
        name: "GTA6Master",
        author: "oakboat",
        category: "trainers",
        repo: "oakboat/gta6master",
        homepage_url: "https://github.com/oakboat/gta6master",
        latest_known_tag: "2026-11-30",
        install_mode: InstallMode::AutoZip,
        asset_include: &["gta6master", "x64.zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["gta6master"],
        hotkeys: "F4 / Lua 5.4 scripts",
        perf_impact: "medium",
        summary_en: "All-in-one trainer paired with a built-in Lua 5.4 scripting engine for custom community freeroam scripts.",
        summary_ar: "قائمة Trainer متكاملة مدمجة مع محرك سكربتات Lua 5.4 لتشغيل سكربتات المجتمع المخصصة.",
        notes_en: "Runs standalone in the mods folder; includes Lua script support.",
        notes_ar: "يعمل بشكل مستقل داخل مجلد المودات مع دعم تشغيل سكربتات Lua.",
        is_new: true,
    },
    // --- 3. Phone & In-Game Apps ---
    CatalogModSpec {
        id: "pandamart",
        name: "PandaMart (PhoneMod)",
        author: "Leering",
        category: "phone",
        repo: "Leering/PandaMart",
        homepage_url: "https://github.com/Leering/PandaMart",
        latest_known_tag: "v8",
        install_mode: InstallMode::AutoZip,
        asset_include: &["pandamart", ".zip"],
        asset_exclude: &["build-assets", "source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &["vcnetwork"],
        detect_files: &["pandamart"],
        hotkeys: "In-game Phone",
        perf_impact: "low",
        summary_en: "Adds an interactive PandaMart shopping & delivery app directly inside the in-game smartphone.",
        summary_ar: "يضيف تطبيق PandaMart للتسوق وطلب التوصيل مباشرة داخل الهاتف الذكي في اللعبة.",
        notes_en: "Conflicts with VC Network if both hook the same phone app slot — choose one or pair with VISE More App Slots.",
        notes_ar: "قد يتعارض مع VC Network عند استخدام نفس خانة تطبيقات الهاتف — اختر أحدهما أو ثبّت VISE More App Slots.",
        is_new: true,
    },
    CatalogModSpec {
        id: "vcnetwork",
        name: "VC Network",
        author: "boink821-ux",
        category: "phone",
        repo: "boink821-ux/VCnetwork",
        homepage_url: "https://github.com/boink821-ux/VCnetwork",
        latest_known_tag: "v1.8.0",
        install_mode: InstallMode::AutoZip,
        asset_include: &["vc.network", ".zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &["pandamart"],
        detect_files: &["vcnetwork", "vc.network"],
        hotkeys: "In-game Phone",
        perf_impact: "low",
        summary_en: "In-game phone network app adding Vice City web services, contacts, and custom phone features.",
        summary_ar: "تطبيق شبكة هاتف داخل اللعبة يضيف خدمات فايس سيتي الإلكترونية وميزات هاتف إضافية.",
        notes_en: "Avoid installing alongside PandaMart unless using separate phone app slots.",
        notes_ar: "تجنب دمجه مع PandaMart في نفس خانة التطبيقات لتفادي التعارض.",
        is_new: true,
    },
    CatalogModSpec {
        id: "more-app-slots",
        name: "VISE More App Slots",
        author: "grosskeks",
        category: "phone",
        repo: "grosskeks/More-App-slots",
        homepage_url: "https://github.com/grosskeks/More-App-slots",
        latest_known_tag: "1.0.0",
        install_mode: InstallMode::AutoFile,
        asset_include: &["vise-more-tiles.asi"],
        asset_exclude: &[],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::VisePlugins,
        requires: &["vise"],
        conflicts_with: &[],
        detect_files: &["vise-more-tiles.asi"],
        hotkeys: "Automatic (Phone UI)",
        perf_impact: "low",
        summary_en: "Expands the in-game phone home screen with extra app tile slots for custom phone mods.",
        summary_ar: "يوسّع شاشة الهاتف داخل اللعبة بإضافة خانات تطبيقات إضافية لدعم عدة مودات هاتف معاً.",
        notes_en: "Requires VISE v1.2.1+. Installs directly into your VISE plugins folder.",
        notes_ar: "يتطلب VISE v1.2.1 أو أحدث. يُثبّت مباشرة داخل مجلد إضافات VISE.",
        is_new: true,
    },
    // --- 4. Controls & QoL ---
    CatalogModSpec {
        id: "truekeys",
        name: "TrueKeys",
        author: "FiveNine",
        category: "controls",
        repo: "FiveNine/truekeys",
        homepage_url: "https://github.com/FiveNine/truekeys",
        latest_known_tag: "v0.6.3",
        install_mode: InstallMode::AutoZip,
        asset_include: &["truekeys", "windows.zip"],
        asset_exclude: &[".exe"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["truekeys"],
        hotkeys: "Custom truekeys.ini",
        perf_impact: "low",
        summary_en: "Alternative keyboard & mouse input mapper with custom WM_INPUT handling for PC players.",
        summary_ar: "أداة بديلة لتخصيص أزرار الكيبورد والماوس مع دعم مباشر لـ WM_INPUT للاعبي الحاسوب.",
        notes_en: "Black Wall already includes native M&K bindings and auto-detects truekeys.ini (setting LARP_MOUSE_RAW_THREAD=0). Disable built-in M&K if you prefer TrueKeys.",
        notes_ar: "يدعم Black Wall الكيبورد والماوس أصلاً ويتعرف على truekeys.ini تلقائياً. عطّل ربط المفاتيح المدمج إذا أردت الاعتماد على TrueKeys فقط.",
        is_new: true,
    },
    // --- 5. World, Audio & Gameplay Extensions ---
    CatalogModSpec {
        id: "custom-radio",
        name: "GTA 6 Custom Radio Station",
        author: "kunaiss",
        category: "extensions",
        repo: "kunaiss/GTA-6-Custom-Radio-Station",
        homepage_url: "https://github.com/kunaiss/GTA-6-Custom-Radio-Station",
        latest_known_tag: "v2.1.0",
        install_mode: InstallMode::AutoZip,
        asset_include: &["gta6-custom-radio.zip"],
        asset_exclude: &[".cmd"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::VisePlugins,
        requires: &["vise"],
        conflicts_with: &[],
        detect_files: &["customradio", "custom_radio", "custom-radio"],
        hotkeys: "Vehicle Radio Wheel",
        perf_impact: "low",
        summary_en: "Play your own MP3/OGG/WAV music tracks as a native in-game custom radio station inside vehicles.",
        summary_ar: "شغّل ملفاتك الصوتية (MP3/OGG/WAV) كمحطة راديو مخصصة داخل المركبات في اللعبة.",
        notes_en: "Requires VISE. Extracts safely without running external .cmd scripts.",
        notes_ar: "يتطلب VISE. يُثبّت بأمان بدون تشغيل أي سكربتات .cmd خارجية.",
        is_new: true,
    },
    CatalogModSpec {
        id: "vicenet",
        name: "ViceNET (AI NPC Chat)",
        author: "trevaun23",
        category: "extensions",
        repo: "trevaun23/ViceNET",
        homepage_url: "https://github.com/trevaun23/ViceNET",
        latest_known_tag: "2.4.3",
        install_mode: InstallMode::AutoZip,
        asset_include: &["vicenet", "vise.zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::VisePlugins,
        requires: &["vise"],
        conflicts_with: &[],
        detect_files: &["vicenet"],
        hotkeys: "Configurable in ViceNET config",
        perf_impact: "medium",
        summary_en: "Dynamic AI-powered NPC conversation and world interaction plugin for VISE.",
        summary_ar: "إضافة تفاعل ومحادثة ذكية ديناميكية مع الشخصيات غير القابلة للعب (NPCs) عبر VISE.",
        notes_en: "Requires VISE v1.2.1+. Note: running an extra external LLM while playing consumes extra RAM/CPU.",
        notes_ar: "يتطلب VISE v1.2.1 أو أحدث. ملاحظة: تشغيل نموذج محادثة إضافي أثناء اللعب يستهلك قدراً إضافياً من الرام والمعالج.",
        is_new: true,
    },
    CatalogModSpec {
        id: "extended-shops",
        name: "ExtendedShops",
        author: "iMex6K",
        category: "extensions",
        repo: "iMex6K/ExtendedShops",
        homepage_url: "https://github.com/iMex6K/ExtendedShops",
        latest_known_tag: "v1.3.4",
        install_mode: InstallMode::AutoZip,
        asset_include: &["extendedshops", ".zip"],
        asset_exclude: &["setup", ".exe"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::VisePlugins,
        requires: &["vise"],
        conflicts_with: &[],
        detect_files: &["extendedshops"],
        hotkeys: "In-game Shops (E / Context)",
        perf_impact: "low",
        summary_en: "Adds expanded enterable shops, interactive store inventories, and economy features across Leonida.",
        summary_ar: "يوسّع المتاجر القابلة للدخول والتسوق التفاعلي والأنشطة الاقتصادية في عالم اللعبة.",
        notes_en: "Requires VISE. Automatically selects the clean .zip build (skips Setup.exe).",
        notes_ar: "يتطلب VISE. يختار ملف .zip النظيف تلقائياً ويتجاهل ملفات .exe.",
        is_new: true,
    },
    CatalogModSpec {
        id: "vicehustling",
        name: "VICEHUSTLING",
        author: "Sylvester404",
        category: "extensions",
        repo: "Sylvester404/VICEHUSTLING",
        homepage_url: "https://github.com/Sylvester404/VICEHUSTLING",
        latest_known_tag: "1.7.1",
        install_mode: InstallMode::AutoZip,
        asset_include: &["vicehustling", ".zip"],
        asset_exclude: &["source"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::VisePlugins,
        requires: &["vise"],
        conflicts_with: &[],
        detect_files: &["vicehustling"],
        hotkeys: "In-game Freeroam Prompts",
        perf_impact: "low",
        summary_en: "Freeroam street-hustling, side-missions, and dynamic progression gameplay plugin for VISE.",
        summary_ar: "إضافة مهام جانبية وأنشطة تطور اقتصادي ديناميكية للعب الحر عبر VISE.",
        notes_en: "Requires VISE. Automatically excludes the GitHub -source.zip archive.",
        notes_ar: "يتطلب VISE. يستبعد أرشيف الكود المصدري تلقائياً ويثبّت نسخة اللعب الجاهزة.",
        is_new: true,
    },
    // --- 6. Multiplayer ---
    CatalogModSpec {
        id: "vi-mp",
        name: "VI-MP (Multiplayer)",
        author: "VI-MP Team",
        category: "multiplayer",
        repo: "VI-MP/VI-MP",
        homepage_url: "https://github.com/VI-MP/VI-MP",
        latest_known_tag: "v0.3.9",
        install_mode: InstallMode::AutoZip,
        asset_include: &["vi-mp-v", "windows-x64.zip"],
        asset_exclude: &["server", "runtimes", "setup", ".exe"],
        pinned_tag: None,
        pinned_sha256: None,
        target_kind: TargetKind::ModsDir,
        requires: &[],
        conflicts_with: &[],
        detect_files: &["vi-mp", "vimp"],
        hotkeys: "Multiplayer Overlay",
        perf_impact: "medium",
        summary_en: "Community multiplayer client enabling private co-op & freeroam sessions with friends.",
        summary_ar: "عميل اللعب الجماعي المجتمعي لتشغيل جلسات لعب مشترك وحر مع الأصدقاء على سيرفرات خاصة.",
        notes_en: "Installs the Windows x64 client package (excludes Linux/server/Setup.exe). Disable trainers when joining strict servers.",
        notes_ar: "يثبّت حزمة العميل لنظام Windows x64 فقط. يُنصح بتعطيل قوائم Trainer عند الدخول لسيرفرات اللعب الجماعي.",
        is_new: true,
    },
];

pub fn catalog_specs() -> &'static [CatalogModSpec] {
    CATALOG
}

pub fn find_spec(mod_id: &str) -> Option<&'static CatalogModSpec> {
    CATALOG.iter().find(|spec| spec.id.eq_ignore_ascii_case(mod_id.trim()))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemView {
    pub id: String,
    pub name: String,
    pub author: String,
    pub category: String,
    pub repo: String,
    pub homepage_url: String,
    pub latest_known_tag: String,
    pub install_mode: InstallMode,
    pub target_kind: TargetKind,
    pub requires: Vec<String>,
    pub conflicts_with: Vec<String>,
    pub hotkeys: String,
    pub perf_impact: String,
    pub summary_en: String,
    pub summary_ar: String,
    pub notes_en: String,
    pub notes_ar: String,
    pub is_new: bool,
    pub pinned_sha256: Option<String>,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub missing_requirements: Vec<String>,
    pub active_conflicts: Vec<String>,
    pub can_rollback: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    pub items: Vec<CatalogItemView>,
    pub vise_installed: bool,
    pub vise_enabled: bool,
    pub vicehook_installed: bool,
    pub mods_dir_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub id: String,
    pub tag: String,
    pub asset_name: String,
    pub sha256: String,
    pub installed_files: Vec<String>,
    pub target_dir: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogProgressEvent {
    id: String,
    stage: String,
    percent: u8,
    detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    id: String,
    repo: String,
    tag: String,
    sha256: String,
    target_dir: PathBuf,
    created_files: Vec<PathBuf>,
    overwritten: Vec<OverwrittenBackup>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OverwrittenBackup {
    destination: PathBuf,
    backup_file: String,
}

fn backup_dir(base: &Path, mod_id: &str) -> PathBuf {
    base.join(BACKUP_ROOT).join(mod_id)
}

fn load_backup_manifest(base: &Path, mod_id: &str) -> Option<BackupManifest> {
    let path = backup_dir(base, mod_id).join("manifest.json");
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Detect installed mod IDs locally without any network access.
pub fn detect_installed_ids(base: &Path, config: &Config) -> HashSet<String> {
    let installed = list_installed_mods(config);
    let mut filenames: Vec<String> = Vec::new();
    for m in &installed.mods {
        filenames.push(m.name.to_ascii_lowercase());
    }
    if let Some(v) = &installed.vise {
        filenames.push("vise_core.dll".into());
        for p in &v.plugins {
            filenames.push(p.name.to_ascii_lowercase());
        }
        for s in &v.scripts {
            filenames.push(s.name.to_ascii_lowercase());
        }
    }
    // Also scan immediate subdirectories of default mods folder (e.g. Kerosene/, PandaMart/)
    for folder in &installed.folders {
        if let Ok(entries) = fs::read_dir(&folder.path) {
            for entry in entries.flatten() {
                if let Some(n) = entry.file_name().to_str() {
                    filenames.push(n.to_ascii_lowercase());
                }
            }
        }
    }

    let mut found = HashSet::new();
    for spec in CATALOG {
        if spec.id == "vise" {
            if installed.vise.is_some() {
                found.insert(spec.id.to_owned());
            }
            continue;
        }
        let manifest_hit = load_backup_manifest(base, spec.id)
            .is_some_and(|m| m.created_files.iter().any(|p| p.exists()) || m.overwritten.iter().any(|o| o.destination.exists()));
        let file_hit = spec.detect_files.iter().any(|needle| {
            let n = needle.to_ascii_lowercase();
            filenames.iter().any(|f| f == &n || f.starts_with(&n))
        });
        if manifest_hit || file_hit {
            found.insert(spec.id.to_owned());
        }
    }
    found
}

/// Build the offline Mods Catalog state (ZERO network calls!).
pub fn list_catalog(base: &Path, config: &Config) -> CatalogView {
    let installed_list = list_installed_mods(config);
    let installed_ids = detect_installed_ids(base, config);
    let vise_installed = installed_list.vise.is_some();
    let vise_enabled = installed_list.vise.as_ref().is_some_and(|v| v.enabled);
    let vicehook_installed = installed_ids.contains("vicehook");
    let mods_dir_ready = runner(config).is_ok();

    let items = CATALOG
        .iter()
        .map(|spec| {
            let manifest = load_backup_manifest(base, spec.id);
            let is_installed = installed_ids.contains(spec.id);
            let missing_requirements = spec
                .requires
                .iter()
                .filter(|&&req| !installed_ids.contains(req))
                .map(|s| (*s).to_owned())
                .collect();
            let active_conflicts = spec
                .conflicts_with
                .iter()
                .filter(|&&c| installed_ids.contains(c))
                .map(|s| (*s).to_owned())
                .collect();
            CatalogItemView {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                author: spec.author.to_owned(),
                category: spec.category.to_owned(),
                repo: spec.repo.to_owned(),
                homepage_url: spec.homepage_url.to_owned(),
                latest_known_tag: spec.latest_known_tag.to_owned(),
                install_mode: spec.install_mode,
                target_kind: spec.target_kind,
                requires: spec.requires.iter().map(|s| (*s).to_owned()).collect(),
                conflicts_with: spec.conflicts_with.iter().map(|s| (*s).to_owned()).collect(),
                hotkeys: spec.hotkeys.to_owned(),
                perf_impact: spec.perf_impact.to_owned(),
                summary_en: spec.summary_en.to_owned(),
                summary_ar: spec.summary_ar.to_owned(),
                notes_en: spec.notes_en.to_owned(),
                notes_ar: spec.notes_ar.to_owned(),
                is_new: spec.is_new,
                pinned_sha256: spec.pinned_sha256.map(str::to_owned),
                installed: is_installed,
                installed_version: manifest.as_ref().map(|m| m.tag.clone()),
                missing_requirements,
                active_conflicts,
                can_rollback: manifest.is_some(),
            }
        })
        .collect();

    CatalogView {
        items,
        vise_installed,
        vise_enabled,
        vicehook_installed,
        mods_dir_ready,
    }
}

fn allowed_download_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default().to_ascii_lowercase();
    matches!(
        host.as_str(),
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "codeload.github.com"
    )
}

fn http_client(follow_redirects: bool) -> Result<Client> {
    let policy = if follow_redirects {
        Policy::custom(|attempt| {
            if attempt.previous().len() >= 6 {
                return attempt.error("Too many redirects");
            }
            if !allowed_download_host(attempt.url().as_str()) {
                return attempt.error("Blocked redirect to untrusted host");
            }
            attempt.follow()
        })
    } else {
        Policy::none()
    };
    Client::builder()
        .https_only(true)
        .referer(false)
        .redirect(policy)
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("BlackWall-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("Building HTTPS client")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResolvedAsset {
    tag: String,
    name: String,
    url: String,
    expected_sha256: Option<String>,
}

fn matches_asset_rules(name: &str, include: &[&str], exclude: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    include.iter().all(|tok| lower.contains(&tok.to_ascii_lowercase()))
        && !exclude.iter().any(|tok| lower.contains(&tok.to_ascii_lowercase()))
}

fn parse_expanded_assets_html(
    repo: &str,
    tag: &str,
    html: &str,
    include: &[&str],
    exclude: &[&str],
) -> Option<ResolvedAsset> {
    let href_re = Regex::new(r#"href="(/[^"]+/releases/download/[^"]+)""#).ok()?;
    let sha_re = Regex::new(r"(?i)sha256:([0-9a-f]{64})").ok()?;
    let repo_prefix = format!("/{}/releases/download/", repo.to_ascii_lowercase());

    let mut matches: Vec<(usize, String, String)> = Vec::new();
    for cap in href_re.captures_iter(html) {
        let Some(m) = cap.get(1) else { continue };
        let path = m.as_str();
        if !path.to_ascii_lowercase().starts_with(&repo_prefix) {
            continue;
        }
        let filename = path.rsplit('/').next().unwrap_or_default().to_owned();
        if filename.is_empty() || !matches_asset_rules(&filename, include, exclude) {
            continue;
        }
        matches.push((m.end(), filename, format!("https://github.com{path}")));
    }

    // Prefer exact/shorter names when multiple match (e.g. viper-framework.zip over install bundle).
    matches.sort_by_key(|(_, name, _)| name.len());
    let (pos, name, url) = matches.into_iter().next()?;

    // GitHub places the sha256:<64hex> badge in the same list item right after the download link.
    let window_end = (pos + 2400).min(html.len());
    let window = &html[pos..window_end];
    let next_li = window.find("</li>").unwrap_or(window.len());
    let expected_sha256 = sha_re
        .captures(&window[..next_li])
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_ascii_lowercase());

    Some(ResolvedAsset {
        tag: tag.to_owned(),
        name,
        url,
        expected_sha256,
    })
}

fn resolve_latest_release_asset(spec: &CatalogModSpec) -> Result<ResolvedAsset> {
    ensure!(
        spec.install_mode != InstallMode::ManualRelease,
        "{} must be downloaded manually from GitHub Releases.",
        spec.name
    );

    let tag = if let Some(pinned) = spec.pinned_tag {
        pinned.to_owned()
    } else {
        let client = http_client(false)?;
        let latest_url = format!("https://github.com/{}/releases/latest", spec.repo);
        let resp = client
            .get(&latest_url)
            .send()
            .with_context(|| format!("Checking latest release for {}", spec.repo))?;
        let loc = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .context("Repository does not publish a latest GitHub release")?;
        ensure!(
            allowed_download_host(loc) || loc.starts_with('/'),
            "Untrusted redirect location for {}",
            spec.repo
        );
        loc.rsplit("/releases/tag/")
            .next()
            .filter(|t| !t.is_empty() && !t.contains('/') && t.len() <= 128)
            .context("Could not parse release tag from GitHub redirect")?
            .to_owned()
    };

    let client = http_client(true)?;
    let expanded_url = format!("https://github.com/{}/releases/expanded_assets/{tag}", spec.repo);
    let resp = client
        .get(&expanded_url)
        .send()
        .with_context(|| format!("Fetching release assets for {} ({tag})", spec.repo))?;
    ensure!(
        resp.status().is_success(),
        "GitHub returned HTTP {} for {} ({tag})",
        resp.status().as_u16(),
        spec.repo
    );
    let mut html = Vec::new();
    resp.take(MAX_HTML_BYTES + 1).read_to_end(&mut html)?;
    ensure!(html.len() as u64 <= MAX_HTML_BYTES, "Release asset page too large");
    let html_str = String::from_utf8_lossy(&html);

    let mut asset = parse_expanded_assets_html(
        spec.repo,
        &tag,
        &html_str,
        spec.asset_include,
        spec.asset_exclude,
    )
    .with_context(|| format!("No compatible Windows release file found in {} ({tag})", spec.repo))?;

    if let Some(pinned_sha) = spec.pinned_sha256 {
        asset.expected_sha256 = Some(pinned_sha.to_ascii_lowercase());
    }
    Ok(asset)
}

fn download_verified_bytes(
    url: &str,
    expected_sha256: Option<&str>,
    mut on_percent: impl FnMut(u8),
) -> Result<(Vec<u8>, String)> {
    ensure!(allowed_download_host(url), "Refused download from untrusted host");
    let client = http_client(true)?;
    let mut resp = client.get(url).send().context("Downloading release asset")?;
    ensure!(
        resp.status().is_success(),
        "Download failed with HTTP {}",
        resp.status().as_u16()
    );
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD_BYTES {
        bail!("Release file exceeds the 150 MiB safety limit");
    }

    let mut out = Vec::with_capacity(total.min(8 * 1024 * 1024) as usize);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut last_pct = 0u8;
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if (out.len() + n) as u64 > MAX_DOWNLOAD_BYTES {
            bail!("Release file exceeded the 150 MiB safety limit while downloading");
        }
        hasher.update(&buf[..n]);
        out.extend_from_slice(&buf[..n]);
        if total > 0 {
            let pct = ((out.len() as u64 * 100) / total).min(100) as u8;
            if pct >= last_pct.saturating_add(5) || pct == 100 {
                last_pct = pct;
                on_percent(pct);
            }
        }
    }
    ensure!(!out.is_empty(), "Downloaded file is empty");
    let actual_hex = format!("{:x}", hasher.finalize());
    if let Some(expected) = expected_sha256 {
        ensure!(
            actual_hex.eq_ignore_ascii_case(expected),
            "SHA-256 verification failed (expected {}, got {})",
            expected,
            actual_hex
        );
    }
    Ok((out, actual_hex))
}

/// Extension allowlist for mod archives: NEVER extracts `.exe`, `.bat`, `.cmd`, `.ps1`, `.vbs`, `.msi`, `.scr`, `.com`.
pub(crate) fn is_allowed_mod_extension(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower_name = file_name.to_ascii_lowercase();
    if matches!(lower_name.as_str(), "license" | "readme" | "notice" | "third-party") {
        return true;
    }
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "exe" | "bat" | "cmd" | "ps1" | "vbs" | "msi" | "scr" | "com" | "pif" | "lnk" | "reg" | "dll.exe"
    ) {
        return false;
    }
    matches!(
        ext.as_str(),
        "dll"
            | "asi"
            | "ini"
            | "json"
            | "toml"
            | "lua"
            | "luau"
            | "txt"
            | "md"
            | "cfg"
            | "xml"
            | "yaml"
            | "yml"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "svg"
            | "ico"
            | "mp3"
            | "wav"
            | "ogg"
            | "flac"
            | "html"
            | "htm"
            | "css"
            | "js"
            | "ttf"
            | "otf"
            | "woff2"
            | "dat"
            | "bin"
            | "pdb"
            | "sym"
            | "lic"
            | "log"
            | "csv"
            | "fx"
            | "hlsl"
            | "shader"
    )
}

/// Sanitize a ZIP entry path and reject zip-slip traversal or absolute paths.
pub(crate) fn sanitize_zip_rel_path(raw: &str) -> Result<Option<PathBuf>> {
    ensure!(!raw.contains('\0'), "Archive entry contains NUL byte");
    let normalized = raw.replace('\\', "/");
    if normalized.ends_with('/') {
        return Ok(None);
    }
    ensure!(
        !normalized.starts_with('/') && !normalized.contains(':'),
        "Archive entry uses an absolute or drive-prefixed path: {raw}"
    );
    let mut clean = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || !safe_name(part) {
            bail!("Archive entry attempts path traversal or uses an unsafe name: {raw}");
        }
        clean.push(part);
    }
    if clean.as_os_str().is_empty() {
        return Ok(None);
    }
    for c in clean.components() {
        ensure!(matches!(c, Component::Normal(_)), "Unsafe path component in archive");
    }
    Ok(Some(clean))
}

/// Extract ZIP archive entries into memory after full zip-slip, size, and extension checks.
pub(crate) fn extract_zip_entries_safe(
    zip_bytes: &[u8],
    strip_single_wrapper: bool,
) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let reader = io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader).context("Opening ZIP archive")?;
    ensure!(
        archive.len() <= MAX_ZIP_FILES,
        "Archive contains too many entries (limit: {MAX_ZIP_FILES})"
    );

    let mut raw_entries: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut total_uncompressed = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = sanitize_zip_rel_path(entry.name())? else {
            continue;
        };
        // Skip macOS metadata & blocked executables cleanly (reject executables explicitly if top-level payload!).
        if rel
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .is_some_and(|s| s == "__MACOSX")
        {
            continue;
        }
        if !is_allowed_mod_extension(&rel) {
            let ext = rel.extension().and_then(|e| e.to_str()).unwrap_or_default();
            if matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "bat" | "cmd" | "ps1" | "vbs" | "msi" | "scr" | "com"
            ) {
                bail!(
                    "Archive contains a blocked executable/script file: {}",
                    rel.display()
                );
            }
            continue;
        }
        let size = entry.size();
        total_uncompressed = total_uncompressed.saturating_add(size);
        ensure!(
            total_uncompressed <= MAX_ZIP_UNCOMPRESSED_BYTES,
            "Archive uncompressed size exceeds the 300 MiB safety limit"
        );
        let mut data = Vec::with_capacity(size.min(4 * 1024 * 1024) as usize);
        entry
            .take(MAX_ZIP_UNCOMPRESSED_BYTES + 1)
            .read_to_end(&mut data)?;
        raw_entries.push((rel, data));
    }
    ensure!(
        !raw_entries.is_empty(),
        "Archive contained no installable mod files"
    );

    if strip_single_wrapper {
        let first_segments: BTreeSet<String> = raw_entries
            .iter()
            .filter_map(|(p, _)| {
                if p.components().count() > 1 {
                    p.components()
                        .next()
                        .and_then(|c| c.as_os_str().to_str())
                        .map(str::to_owned)
                } else {
                    None
                }
            })
            .collect();
        let all_nested = raw_entries.iter().all(|(p, _)| p.components().count() > 1);
        if all_nested && first_segments.len() == 1 {
            let wrapper = first_segments.iter().next().unwrap();
            // Do NOT strip semantic mod asset dirs like "plugins", "scripts", "Kerosene", "VISE", "mods"
            let wrapper_lc = wrapper.to_ascii_lowercase();
            let preserve_dir = matches!(
                wrapper_lc.as_str(),
                "plugins" | "scripts" | "vise" | "kerosene" | "pandamart" | "assets" | "data" | "config"
            );
            if !preserve_dir {
                raw_entries = raw_entries
                    .into_iter()
                    .filter_map(|(p, d)| p.strip_prefix(wrapper).ok().map(|s| (s.to_path_buf(), d)))
                    .collect();
            }
        }
        // Also strip a leading "mods/" prefix if we're extracting into mods/.
        if raw_entries.iter().all(|(p, _)| {
            p.components().count() > 1
                && p.components()
                    .next()
                    .and_then(|c| c.as_os_str().to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("mods"))
        }) {
            raw_entries = raw_entries
                .into_iter()
                .filter_map(|(p, d)| p.strip_prefix("mods").ok().map(|s| (s.to_path_buf(), d)))
                .collect();
        }
    }

    Ok(raw_entries)
}

fn resolve_target_dir(config: &Config, target: TargetKind) -> Result<PathBuf> {
    let run_dir = runner(config)?;
    let dir = match target {
        TargetKind::RunnerRoot => run_dir.to_path_buf(),
        TargetKind::ModsDir => run_dir.join("mods"),
        TargetKind::VisePlugins => {
            if let Ok(cfg) = vise_config(run_dir) {
                cfg.plugins
            } else {
                run_dir.join("plugins")
            }
        }
    };
    fs::create_dir_all(&dir).with_context(|| format!("Creating target folder {}", dir.display()))?;
    ensure!(check_dir(&dir)?, "Target folder is not safe: {}", dir.display());
    Ok(dir)
}

/// Write extracted files transactionally with backup manifest for 1-click rollback.
pub(crate) fn commit_files_with_backup(
    base: &Path,
    spec: &CatalogModSpec,
    tag: &str,
    sha256: &str,
    target_dir: &Path,
    files: &[(PathBuf, Vec<u8>)],
) -> Result<Vec<String>> {
    let bdir = backup_dir(base, spec.id);
    // If an older backup exists from a prior install of the same mod, keep overwritten originals safe
    // or clear only when re-installing fresh.
    let over_dir = bdir.join("overwritten");
    fs::create_dir_all(&over_dir)?;

    let mut created_files = Vec::new();
    let mut overwritten = Vec::new();
    let mut installed_rel = Vec::new();

    for (idx, (rel, bytes)) in files.iter().enumerate() {
        let dest = target_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if metadata(&dest)?.is_some_and(|m| m.is_file()) {
            let backup_name = format!(
                "{idx:04}_{}",
                dest.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file.bak")
            );
            fs::copy(&dest, over_dir.join(&backup_name))?;
            overwritten.push(OverwrittenBackup {
                destination: dest.clone(),
                backup_file: backup_name,
            });
        } else {
            created_files.push(dest.clone());
        }
        let mut f = fs::File::create(&dest)
            .with_context(|| format!("Writing {}", dest.display()))?;
        f.write_all(bytes)?;
        installed_rel.push(rel.display().to_string());

        // Auto-link DLL/ASI files in mod-sources.json so Check for Updates recognizes them.
        if let Some(ext) = dest.extension().and_then(|s| s.to_str())
            && (ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"))
            && spec.target_kind != TargetKind::RunnerRoot
        {
            let _ = updates::record_source(base, &dest, spec.repo, tag);
        }
    }

    let manifest = BackupManifest {
        id: spec.id.to_owned(),
        repo: spec.repo.to_owned(),
        tag: tag.to_owned(),
        sha256: sha256.to_owned(),
        target_dir: target_dir.to_path_buf(),
        created_files,
        overwritten,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    settings::atomic_write(&bdir.join("manifest.json"), &manifest_bytes)?;
    Ok(installed_rel)
}

/// Remove installed files & restore any overwritten backups for `mod_id`.
pub fn uninstall_or_rollback_catalog_mod(base: &Path, mod_id: &str) -> Result<usize> {
    let spec = find_spec(mod_id).context("Unknown catalog mod ID")?;
    let bdir = backup_dir(base, spec.id);
    let manifest = load_backup_manifest(base, spec.id)
        .context("No rollback manifest found for this mod (was it installed manually?)")?;
    let over_dir = bdir.join("overwritten");
    let mut touched = 0usize;

    for created in &manifest.created_files {
        if metadata(created)?.is_some_and(|m| m.is_file()) {
            fs::remove_file(created)
                .with_context(|| format!("Removing {}", created.display()))?;
            touched += 1;
            // Clean up empty parent directories up to target_dir (never remove target_dir itself).
            let mut cur = created.parent();
            while let Some(p) = cur {
                if p == manifest.target_dir {
                    break;
                }
                if fs::remove_dir(p).is_err() {
                    break;
                }
                cur = p.parent();
            }
        }
    }

    for entry in &manifest.overwritten {
        let src = over_dir.join(&entry.backup_file);
        if src.is_file() {
            if let Some(parent) = entry.destination.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src, &entry.destination)
                .with_context(|| format!("Restoring {}", entry.destination.display()))?;
            touched += 1;
        }
    }

    let _ = fs::remove_dir_all(&bdir);
    Ok(touched)
}

pub fn install_catalog_mod_sync(
    base: &Path,
    config: &Config,
    mod_id: &str,
    mut emit: impl FnMut(&str, u8, &str),
) -> Result<InstallResult> {
    let spec = find_spec(mod_id).context("Unknown catalog mod ID")?;
    ensure!(
        spec.install_mode != InstallMode::ManualRelease,
        "{} is distributed as source or .rar — open its GitHub release page to install manually.",
        spec.name
    );
    let target_dir = resolve_target_dir(config, spec.target_kind)?;

    emit("resolving", 10, &format!("Resolving {} on GitHub…", spec.repo));
    let asset = resolve_latest_release_asset(spec)?;

    emit(
        "downloading",
        25,
        &format!("Downloading {} ({})…", asset.name, asset.tag),
    );
    let (bytes, sha256) = download_verified_bytes(
        &asset.url,
        asset.expected_sha256.as_deref(),
        |pct| {
            let scaled = 25 + ((u16::from(pct) * 55) / 100) as u8;
            emit("downloading", scaled, &format!("Downloading {} ({pct}%)", asset.name));
        },
    )?;

    emit("extracting", 85, "Verifying SHA-256 & extracting safely…");
    let entries: Vec<(PathBuf, Vec<u8>)> = match spec.install_mode {
        InstallMode::AutoZip => extract_zip_entries_safe(&bytes, true)?,
        InstallMode::ViseRunner => {
            // Strip top-level wrapper only if archive wraps VISE files inside a versioned folder.
            extract_zip_entries_safe(&bytes, true)?
        }
        InstallMode::AutoFile => {
            let clean = sanitize_zip_rel_path(&asset.name)?
                .context("Invalid asset filename")?;
            ensure!(
                is_allowed_mod_extension(&clean),
                "Blocked file extension for {}",
                asset.name
            );
            vec![(clean, bytes)]
        }
        InstallMode::ManualRelease => unreachable!(),
    };

    emit("installing", 95, "Installing files & saving rollback backup…");
    let installed_files =
        commit_files_with_backup(base, spec, &asset.tag, &sha256, &target_dir, &entries)?;
    emit("done", 100, &format!("Installed {} ({})", spec.name, asset.tag));

    Ok(InstallResult {
        id: spec.id.to_owned(),
        tag: asset.tag,
        asset_name: asset.name,
        sha256,
        installed_files,
        target_dir: target_dir.display().to_string(),
    })
}

#[tauri::command]
pub fn list_mod_catalog(state: State<'_, Launcher>, config: Config) -> CatalogView {
    list_catalog(&state.base, &config)
}

#[tauri::command]
pub async fn install_catalog_mod(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    mod_id: String,
) -> Reply<InstallResult> {
    let launcher = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        change_mod(&launcher, || {
            install_catalog_mod_sync(&launcher.base, &config, &mod_id, |stage, percent, detail| {
                let _ = app.emit(
                    "mod-catalog-progress",
                    CatalogProgressEvent {
                        id: mod_id.clone(),
                        stage: stage.to_owned(),
                        percent,
                        detail: detail.to_owned(),
                    },
                );
            })
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn uninstall_catalog_mod(
    state: State<'_, Launcher>,
    mod_id: String,
) -> Reply<usize> {
    let launcher = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        change_mod(&launcher, || uninstall_or_rollback_catalog_mod(&launcher.base, &mod_id))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_catalog_repo(mod_id: String, releases: Option<bool>) -> Reply<()> {
    reply((|| {
        let spec = find_spec(&mod_id).context("Unknown catalog mod ID")?;
        let url = if releases.unwrap_or(false) {
            format!("{}/releases", spec.homepage_url)
        } else {
            spec.homepage_url.to_owned()
        };
        platform::open(url.as_ref())
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn catalog_all_19_entries_are_unique_https_github_and_bilingual() {
        assert_eq!(CATALOG.len(), 19, "Expected all 19 curated mods");
        let mut ids = HashSet::new();
        let valid_categories = ["loaders", "trainers", "phone", "controls", "extensions", "multiplayer"];
        for spec in CATALOG {
            assert!(ids.insert(spec.id), "Duplicate catalog id: {}", spec.id);
            assert!(valid_categories.contains(&spec.category), "Invalid category: {}", spec.category);
            assert!(spec.homepage_url.starts_with("https://github.com/"), "Non-GitHub URL: {}", spec.homepage_url);
            assert_eq!(spec.homepage_url, format!("https://github.com/{}", spec.repo));
            assert!(!spec.summary_en.is_empty() && !spec.summary_ar.is_empty());
            assert!(!spec.notes_en.is_empty() && !spec.notes_ar.is_empty());
            assert!(matches!(spec.perf_impact, "low" | "medium" | "high"));
            for &req in spec.requires {
                assert!(find_spec(req).is_some(), "{} requires unknown id {}", spec.id, req);
            }
            for &conf in spec.conflicts_with {
                assert!(find_spec(conf).is_some(), "{} conflicts with unknown id {}", spec.id, conf);
            }
        }
        let vise = find_spec("vise").unwrap();
        assert_eq!(vise.pinned_sha256, Some(VISE_121_PINNED_SHA256));
        assert_eq!(vise.pinned_sha256.unwrap().len(), 64);
    }

    #[test]
    fn asset_matchers_pick_exact_windows_builds_and_exclude_wrong_packages() {
        // Kerosene must pick -larp.zip and reject -victory-darner.zip
        let kerosene = find_spec("kerosene").unwrap();
        let html = r#"
            <li><a href="/ACDevkit/Kerosene/releases/download/v0.15.0-alpha/Kerosene-0.15.0-alpha-victory-darner.zip">v</a></li>
            <li><a href="/ACDevkit/Kerosene/releases/download/v0.15.0-alpha/Kerosene-0.15.0-alpha-larp.zip">l</a> sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef</li>
        "#;
        let picked = parse_expanded_assets_html(
            kerosene.repo,
            "v0.15.0-alpha",
            html,
            kerosene.asset_include,
            kerosene.asset_exclude,
        )
        .unwrap();
        assert_eq!(picked.name, "Kerosene-0.15.0-alpha-larp.zip");
        assert_eq!(
            picked.expected_sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );

        // PandaMart must exclude build-assets.zip
        let panda = find_spec("pandamart").unwrap();
        let p_html = r#"
            <li><a href="/Leering/PandaMart/releases/download/v8/PandaMart-v8-build-assets.zip">b</a></li>
            <li><a href="/Leering/PandaMart/releases/download/v8/PandaMart-v8.zip">m</a></li>
        "#;
        let p_picked = parse_expanded_assets_html(
            panda.repo,
            "v8",
            p_html,
            panda.asset_include,
            panda.asset_exclude,
        )
        .unwrap();
        assert_eq!(p_picked.name, "PandaMart-v8.zip");

        // VICEHUSTLING must exclude -source.zip
        let vh = find_spec("vicehustling").unwrap();
        let vh_html = r#"
            <li><a href="/Sylvester404/VICEHUSTLING/releases/download/1.7.1/VICEHUSTLING-1.7.1-source.zip">s</a></li>
            <li><a href="/Sylvester404/VICEHUSTLING/releases/download/1.7.1/VICEHUSTLING-1.7.1.zip">b</a></li>
        "#;
        let vh_picked = parse_expanded_assets_html(
            vh.repo,
            "1.7.1",
            vh_html,
            vh.asset_include,
            vh.asset_exclude,
        )
        .unwrap();
        assert_eq!(vh_picked.name, "VICEHUSTLING-1.7.1.zip");
    }

    fn make_test_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in files {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(data).unwrap();
            }
            zw.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn zip_extractor_blocks_traversal_and_executables_and_strips_wrapper() {
        let evil_slip = make_test_zip(&[("../evil.dll", b"MZ")]);
        assert!(extract_zip_entries_safe(&evil_slip, true).is_err());

        let evil_exe = make_test_zip(&[("Setup.exe", b"MZ")]);
        assert!(extract_zip_entries_safe(&evil_exe, true).is_err());

        let evil_cmd = make_test_zip(&[("Install.cmd", b"@echo off")]);
        assert!(extract_zip_entries_safe(&evil_cmd, true).is_err());

        let clean = make_test_zip(&[
            ("ViceHook-0.37.0/ViceHook.dll", b"MZfake"),
            ("ViceHook-0.37.0/ViceHook.ini", b"[core]\n"),
        ]);
        let extracted = extract_zip_entries_safe(&clean, true).unwrap();
        let names: Vec<String> = extracted.iter().map(|(p, _)| p.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(names, vec!["ViceHook.dll", "ViceHook.ini"]);
    }

    #[test]
    fn install_commit_and_rollback_restore_preexisting_files_cleanly() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        let target = temp.path().join("mods");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&target).unwrap();

        let existing = target.join("Kerosene.ini");
        fs::write(&existing, b"original=1").unwrap();

        let spec = find_spec("kerosene").unwrap();
        let files = vec![
            (PathBuf::from("Kerosene.asi"), b"new-asi".to_vec()),
            (PathBuf::from("Kerosene.ini"), b"updated=2".to_vec()),
        ];
        commit_files_with_backup(&base, spec, "v0.15.0-alpha", "deadbeef", &target, &files).unwrap();
        assert!(target.join("Kerosene.asi").is_file());
        assert_eq!(fs::read(&existing).unwrap(), b"updated=2");

        let restored = uninstall_or_rollback_catalog_mod(&base, "kerosene").unwrap();
        assert_eq!(restored, 2);
        assert!(!target.join("Kerosene.asi").exists());
        assert_eq!(fs::read(&existing).unwrap(), b"original=1");
        assert!(load_backup_manifest(&base, "kerosene").is_none());
    }

    #[test]
    fn dependency_and_conflict_detection_flags_missing_loaders_and_phone_clashes() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        let run = temp.path().join("run");
        let mods_dir = run.join("mods");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&mods_dir).unwrap();
        fs::write(run.join("blackwall.exe"), b"exe").unwrap();
        // Kerosene without ViceHook + PandaMart + VC Network together
        fs::write(mods_dir.join("Kerosene.asi"), b"asi").unwrap();
        fs::write(mods_dir.join("PandaMart.dll"), b"dll").unwrap();
        fs::write(mods_dir.join("VCNetwork.dll"), b"dll").unwrap();

        let mut cfg = Config::default();
        cfg.paths.larp_exe = run.join("blackwall.exe");
        let view = list_catalog(&base, &cfg);
        let kerosene = view.items.iter().find(|i| i.id == "kerosene").unwrap();
        assert!(kerosene.installed);
        assert_eq!(kerosene.missing_requirements, vec!["vicehook"]);

        let panda = view.items.iter().find(|i| i.id == "pandamart").unwrap();
        assert!(panda.installed);
        assert_eq!(panda.active_conflicts, vec!["vcnetwork"]);
    }
}
