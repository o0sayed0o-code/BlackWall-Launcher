//! Curated Black Wall v1.4.1 Mods Catalog (49 Live-Verified Mods) &
//! Bulletproof Opt-In VISE 1.2.1 Installer.
//!
//! Strict safety invariants:
//! - ZERO automatic network calls: `list_catalog` is 100% offline/local.
//! - Network downloads ONLY occur when the user explicitly clicks Install/Update.
//! - Strict HTTPS allowlist (`github.com`, `objects.githubusercontent.com`,
//!   `release-assets.githubusercontent.com`, `codeload.github.com`, `git.gtahub.st`)
//!   with zero `api.github.com` 403 rate limits.
//! - Streamed temp-file downloads (64 KiB chunks) with SHA-256 verification
//!   (pinned VISE 1.2.1 SHA-256, GitHub `expanded_assets` digest, or Forgejo `SHA256SUMS.txt`).
//! - Safe ZIP extraction with zip-slip rejection, per-mod `ExtractRule` layout precision,
//!   safe skipping of bundled helper `.exe`/`.cmd`/`.bat`/`.ps1` scripts (never executing them!),
//!   user config preservation (`settings.ini`, `vise.ini`, `*.toml`), and transactional 1-click rollback.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State, async_runtime};
use tempfile::NamedTempFile;

use super::{
    catalog_data::CATALOG, check_dir, list as list_installed_mods, metadata, runner, safe_name,
    updates, vise_config,
};
use crate::{Launcher, Reply, change_mod, config::Config, platform, reply, settings};

/// 750 MiB download ceiling (accommodates PandaMart ~284 MB & VI Emotes ~567 MB cleanly via disk streaming).
const MAX_DOWNLOAD_BYTES: u64 = 750 * 1024 * 1024;
const MAX_HTML_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 4096;
const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 1536 * 1024 * 1024;
const BACKUP_ROOT: &str = "mod-catalog-backups";

/// Verified SHA-256 for official `letilav0/VISE` v1.2.1 `VISE-Runner-Bundle-1.2.1-windows-x64.zip`.
pub const VISE_121_PINNED_SHA256: &str =
    "b874dc72a866b4664751e998f58dc87a9cf3fdd95afe233f6984e1f7f20348aa";

const DEFAULT_VICEHOOK_INI: &[u8] =
    b"[vicehook]\r\nreload_key=145\r\n";

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceHost {
    GitHub,
    GitHubSemverTag,
    GtaHub,
}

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
    ViseScripts,
    RunnerRoot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractRule {
    /// Strip a single non-semantic top-level wrapper folder, skip helper scripts/docs, keep allowed payload files.
    AutoStrip,
    /// Extract ONLY entries located under `<optional_wrapper>/<subpath>/` (case-insensitive) and strip that prefix.
    Subdir(&'static str),
    /// Keep ONLY entries whose path (after optional single-wrapper strip) begins with one of the listed directories.
    KeepDirs(&'static [&'static str]),
    /// Extract ONLY matching payload filenames (leaf match, placed directly in `target_dir`).
    OnlyFiles(&'static [&'static str]),
    /// Dedicated safe pure-Rust VISE v1.2.1 Runner Bundle installer (never executes Install-VISE.cmd/.ps1).
    ViseBundle,
}

#[derive(Clone, Copy, Debug)]
pub struct CatalogModSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub source_host: SourceHost,
    pub repo: &'static str,
    pub homepage_url: &'static str,
    pub latest_known_tag: &'static str,
    pub install_mode: InstallMode,
    pub extract_rule: ExtractRule,
    pub asset_include: &'static [&'static str],
    pub asset_exclude: &'static [&'static str],
    pub pinned_tag: Option<&'static str>,
    pub pinned_sha256: Option<&'static str>,
    pub target_kind: TargetKind,
    pub approx_size: &'static str,
    pub requires: &'static [&'static str],
    pub conflicts_with: &'static [&'static str],
    pub detect_files: &'static [&'static str],
    pub hotkeys: &'static str,
    pub perf_impact: &'static str,
    pub summary_en: &'static str,
    pub summary_ar: &'static str,
    pub details_en: &'static str,
    pub details_ar: &'static str,
    pub includes_en: &'static [&'static str],
    pub includes_ar: &'static [&'static str],
    pub notes_en: &'static str,
    pub notes_ar: &'static str,
    pub is_new: bool,
}

pub fn catalog_specs() -> &'static [CatalogModSpec] {
    CATALOG
}

pub fn find_spec(mod_id: &str) -> Option<&'static CatalogModSpec> {
    CATALOG
        .iter()
        .find(|spec| spec.id.eq_ignore_ascii_case(mod_id.trim()))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemView {
    pub id: String,
    pub name: String,
    pub author: String,
    pub category: String,
    pub source_host: SourceHost,
    pub repo: String,
    pub homepage_url: String,
    pub latest_known_tag: String,
    pub install_mode: InstallMode,
    pub target_kind: TargetKind,
    pub approx_size: String,
    pub requires: Vec<String>,
    pub conflicts_with: Vec<String>,
    pub hotkeys: String,
    pub perf_impact: String,
    pub summary_en: String,
    pub summary_ar: String,
    pub details_en: String,
    pub details_ar: String,
    pub includes_en: Vec<String>,
    pub includes_ar: Vec<String>,
    pub notes_en: String,
    pub notes_ar: String,
    pub is_new: bool,
    pub pinned_sha256: Option<String>,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub missing_requirements: Vec<String>,
    pub active_conflicts: Vec<String>,
    pub can_rollback: bool,
    /// Direct toggle metadata when this catalog mod is installed (`"file" | "plugin" | "script" | "vise"`).
    pub toggle_kind: Option<String>,
    pub toggle_target: Option<String>,
    pub toggle_enabled: Option<bool>,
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

fn push_dir_names(dir: &Path, out: &mut Vec<String>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(n) = entry.file_name().to_str() {
                out.push(n.to_ascii_lowercase());
            }
        }
    }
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
    for folder in &installed.folders {
        push_dir_names(&folder.path, &mut filenames);
        push_dir_names(&folder.path.join("stream"), &mut filenames);
    }
    if let Ok(run_dir) = runner(config) {
        push_dir_names(&run_dir.join("packages"), &mut filenames);
        push_dir_names(&run_dir.join("plugins"), &mut filenames);
        push_dir_names(&run_dir.join("scripts"), &mut filenames);
        if run_dir.join("LeonidaExchange").is_dir() {
            filenames.push("leonidaexchange.asi".into());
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
        let manifest_hit = load_backup_manifest(base, spec.id).is_some_and(|m| {
            m.created_files.iter().any(|p| p.exists())
                || m.overwritten.iter().any(|o| o.destination.exists())
        });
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
            let (toggle_kind, toggle_target, toggle_enabled) =
                resolve_catalog_toggle(spec, &installed_list, manifest.as_ref());
            CatalogItemView {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                author: spec.author.to_owned(),
                category: spec.category.to_owned(),
                source_host: spec.source_host,
                repo: spec.repo.to_owned(),
                homepage_url: spec.homepage_url.to_owned(),
                latest_known_tag: spec.latest_known_tag.to_owned(),
                install_mode: spec.install_mode,
                target_kind: spec.target_kind,
                approx_size: spec.approx_size.to_owned(),
                requires: spec.requires.iter().map(|s| (*s).to_owned()).collect(),
                conflicts_with: spec.conflicts_with.iter().map(|s| (*s).to_owned()).collect(),
                hotkeys: spec.hotkeys.to_owned(),
                perf_impact: spec.perf_impact.to_owned(),
                summary_en: spec.summary_en.to_owned(),
                summary_ar: spec.summary_ar.to_owned(),
                details_en: spec.details_en.to_owned(),
                details_ar: spec.details_ar.to_owned(),
                includes_en: spec.includes_en.iter().map(|s| (*s).to_owned()).collect(),
                includes_ar: spec.includes_ar.iter().map(|s| (*s).to_owned()).collect(),
                notes_en: spec.notes_en.to_owned(),
                notes_ar: spec.notes_ar.to_owned(),
                is_new: spec.is_new,
                pinned_sha256: spec.pinned_sha256.map(str::to_owned),
                installed: is_installed,
                installed_version: manifest.as_ref().map(|m| m.tag.clone()),
                missing_requirements,
                active_conflicts,
                can_rollback: manifest.is_some(),
                toggle_kind,
                toggle_target,
                toggle_enabled,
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

fn resolve_catalog_toggle(
    spec: &CatalogModSpec,
    installed: &super::ModList,
    manifest: Option<&BackupManifest>,
) -> (Option<String>, Option<String>, Option<bool>) {
    if spec.id == "vise" {
        if let Some(v) = &installed.vise {
            return (Some("vise".into()), None, Some(v.enabled));
        }
        return (None, None, None);
    }
    let manifest_names: Vec<String> = manifest
        .map(|m| {
            m.created_files
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
                .map(|s| s.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();

    let matches_name = |name: &str| {
        let lower = name.to_ascii_lowercase();
        let base = lower
            .strip_suffix(".disabled")
            .or_else(|| lower.strip_suffix(".off"))
            .unwrap_or(&lower);
        spec.detect_files.iter().any(|needle| {
            let n = needle.to_ascii_lowercase();
            base == n || base.starts_with(&n)
        }) || manifest_names.iter().any(|mn| mn == base)
    };

    if let Some(m) = installed.mods.iter().find(|m| matches_name(&m.name)) {
        return (
            Some("file".into()),
            Some(m.path.to_string_lossy().into_owned()),
            Some(m.enabled),
        );
    }
    if let Some(v) = &installed.vise {
        if let Some(p) = v.plugins.iter().find(|p| matches_name(&p.name)) {
            return (Some("plugin".into()), Some(p.name.clone()), Some(p.enabled));
        }
        if let Some(s) = v.scripts.iter().find(|s| matches_name(&s.name)) {
            return (Some("script".into()), Some(s.name.clone()), Some(s.enabled));
        }
    }
    (None, None, None)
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
            | "git.gtahub.st"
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
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("BlackWall-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("Building HTTPS client")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedAsset {
    pub(crate) tag: String,
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) expected_sha256: Option<String>,
}

fn matches_asset_rules(name: &str, include: &[&str], exclude: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    include
        .iter()
        .all(|tok| lower.contains(&tok.to_ascii_lowercase()))
        && !exclude
            .iter()
            .any(|tok| lower.contains(&tok.to_ascii_lowercase()))
}

pub(crate) fn parse_expanded_assets_html(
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

    matches.sort_by_key(|(_, name, _)| name.len());
    let (pos, name, url) = matches.into_iter().next()?;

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

pub(crate) fn parse_sha256sums(sums: &str, target_filename: &str) -> Option<String> {
    let re = Regex::new(r"^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$").ok()?;
    for line in sums.lines() {
        if let Some(cap) = re.captures(line) {
            let hash = cap.get(1)?.as_str();
            let raw_name = cap.get(2)?.as_str().trim();
            let leaf = raw_name.rsplit(['/', '\\']).next().unwrap_or(raw_name);
            if leaf.eq_ignore_ascii_case(target_filename) {
                return Some(hash.to_ascii_lowercase());
            }
        }
    }
    None
}

#[derive(Deserialize)]
struct ForgejoRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ForgejoAsset>,
}

#[derive(Deserialize)]
struct ForgejoAsset {
    name: String,
    browser_download_url: String,
}

pub(crate) fn parse_forgejo_releases_json(
    json: &str,
    include: &[&str],
    exclude: &[&str],
) -> Result<(ResolvedAsset, Option<String>)> {
    let releases: Vec<ForgejoRelease> =
        serde_json::from_str(json).context("Parsing Forgejo releases JSON")?;
    let pick = |allow_prerelease: bool| {
        for rel in &releases {
            if rel.draft || (!allow_prerelease && rel.prerelease) {
                continue;
            }
            let mut candidates: Vec<&ForgejoAsset> = rel
                .assets
                .iter()
                .filter(|a| {
                    allowed_download_host(&a.browser_download_url)
                        && matches_asset_rules(&a.name, include, exclude)
                })
                .collect();
            candidates.sort_by_key(|a| a.name.len());
            if let Some(chosen) = candidates.into_iter().next() {
                let sums_url = rel
                    .assets
                    .iter()
                    .find(|a| {
                        allowed_download_host(&a.browser_download_url)
                            && a.name.eq_ignore_ascii_case("SHA256SUMS.txt")
                    })
                    .map(|a| a.browser_download_url.clone());
                return Some((
                    ResolvedAsset {
                        tag: rel.tag_name.clone(),
                        name: chosen.name.clone(),
                        url: chosen.browser_download_url.clone(),
                        expected_sha256: None,
                    },
                    sums_url,
                ));
            }
        }
        None
    };
    pick(false)
        .or_else(|| pick(true))
        .context("No compatible Windows release file found on GTAHub")
}

fn fetch_text_capped(client: &Client, url: &str) -> Result<String> {
    ensure!(allowed_download_host(url), "Refused untrusted metadata host");
    let resp = client.get(url).send()?;
    ensure!(
        resp.status().is_success(),
        "Host returned HTTP {} for {url}",
        resp.status().as_u16()
    );
    let mut buf = Vec::new();
    resp.take(MAX_HTML_BYTES + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() as u64 <= MAX_HTML_BYTES, "Release metadata too large");
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn resolve_github_tag(spec: &CatalogModSpec) -> Result<String> {
    if let Some(pinned) = spec.pinned_tag {
        return Ok(pinned.to_owned());
    }
    if spec.source_host == SourceHost::GitHub {
        let client = http_client(false)?;
        let latest_url = format!("https://github.com/{}/releases/latest", spec.repo);
        let resp = client
            .get(&latest_url)
            .send()
            .with_context(|| format!("Checking latest release for {}", spec.repo))?;
        if let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok())
            && (allowed_download_host(loc) || loc.starts_with('/'))
            && let Some(tag) = loc
                .rsplit("/releases/tag/")
                .next()
                .filter(|t| !t.is_empty() && !t.contains('/') && t.len() <= 128 && *t != loc)
        {
            return Ok(tag.to_owned());
        }
    }
    // Fallback (and primary path for GitHubSemverTag such as ViceX): read `/releases` HTML.
    let client = http_client(true)?;
    let html = fetch_text_capped(&client, &format!("https://github.com/{}/releases", spec.repo))?;
    let pat = if spec.source_host == SourceHost::GitHubSemverTag {
        format!(
            r"(?i)/{}/releases/tag/(v\d+\.\d+\.\d+)",
            regex::escape(spec.repo)
        )
    } else {
        format!(
            r#"(?i)/{}/releases/tag/([^"<>?/\s]+)"#,
            regex::escape(spec.repo)
        )
    };
    let re = Regex::new(&pat)?;
    re.captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
        .with_context(|| format!("No release tag found for {}", spec.repo))
}

fn resolve_latest_release_asset(spec: &CatalogModSpec) -> Result<ResolvedAsset> {
    ensure!(
        spec.install_mode != InstallMode::ManualRelease,
        "{} uses its own installer — click Open Official Releases to download safely.",
        spec.name
    );

    if spec.source_host == SourceHost::GtaHub {
        let client = http_client(true)?;
        let api_url = format!(
            "https://git.gtahub.st/api/v1/repos/{}/releases?limit=10",
            spec.repo
        );
        let json = fetch_text_capped(&client, &api_url)
            .with_context(|| format!("Checking latest release on GTAHub for {}", spec.repo))?;
        let (mut asset, sums_url) =
            parse_forgejo_releases_json(&json, spec.asset_include, spec.asset_exclude)?;
        if let Some(sums_url) = sums_url
            && let Ok(sums_text) = fetch_text_capped(&client, &sums_url)
        {
            asset.expected_sha256 = parse_sha256sums(&sums_text, &asset.name);
        }
        if let Some(pinned_sha) = spec.pinned_sha256 {
            asset.expected_sha256 = Some(pinned_sha.to_ascii_lowercase());
        }
        return Ok(asset);
    }

    let tag = resolve_github_tag(spec)?;
    let client = http_client(true)?;
    let expanded_url = format!(
        "https://github.com/{}/releases/expanded_assets/{tag}",
        spec.repo
    );
    let html_str = fetch_text_capped(&client, &expanded_url)
        .with_context(|| format!("Fetching release assets for {} ({tag})", spec.repo))?;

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

/// Stream a verified download directly into a temporary file (uses ~64 KiB RAM even for 500+ MB packs).
fn download_verified_to_tempfile(
    url: &str,
    expected_sha256: Option<&str>,
    mut on_percent: impl FnMut(u8),
) -> Result<(NamedTempFile, String)> {
    ensure!(
        allowed_download_host(url),
        "Refused download from untrusted host"
    );
    let client = http_client(true)?;
    let mut resp = client.get(url).send().context("Downloading release asset")?;
    ensure!(
        resp.status().is_success(),
        "Download failed with HTTP {}",
        resp.status().as_u16()
    );
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD_BYTES {
        bail!("Release file exceeds the 750 MiB safety limit");
    }

    let mut temp = NamedTempFile::new().context("Creating temporary download file")?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0u64;
    let mut last_pct = 0u8;
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written > MAX_DOWNLOAD_BYTES {
            bail!("Release file exceeded the 750 MiB safety limit while downloading");
        }
        hasher.update(&buf[..n]);
        temp.write_all(&buf[..n])?;
        if total > 0 {
            let pct = ((written * 100) / total).min(100) as u8;
            if pct >= last_pct.saturating_add(5) || pct == 100 {
                last_pct = pct;
                on_percent(pct);
            }
        }
    }
    ensure!(written > 0, "Downloaded file is empty");
    temp.flush()?;
    temp.as_file_mut().seek(SeekFrom::Start(0))?;

    let actual_hex = format!("{:x}", hasher.finalize());
    if let Some(expected) = expected_sha256 {
        ensure!(
            actual_hex.eq_ignore_ascii_case(expected),
            "SHA-256 verification failed (expected {expected}, got {actual_hex})"
        );
    }
    Ok((temp, actual_hex))
}

/// Extension allowlist for mod archives: NEVER extracts `.exe`, `.bat`, `.cmd`, `.ps1`, `.sh`, `.vbs`, `.msi`, `.scr`, `.com`.
pub(crate) fn is_allowed_mod_extension(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower_name = file_name.to_ascii_lowercase();
    if matches!(
        lower_name.as_str(),
        "license" | "readme" | "notice" | "third-party" | "version"
    ) {
        return true;
    }
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "exe"
            | "bat"
            | "cmd"
            | "ps1"
            | "sh"
            | "vbs"
            | "msi"
            | "scr"
            | "com"
            | "pif"
            | "lnk"
            | "reg"
            | "url"
            | "dll.exe"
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
            | "dds"
            | "tga"
            | "mp3"
            | "wav"
            | "ogg"
            | "opus"
            | "flac"
            | "html"
            | "htm"
            | "css"
            | "js"
            | "ttf"
            | "otf"
            | "woff"
            | "woff2"
            | "dat"
            | "bin"
            | "pdb"
            | "sym"
            | "lic"
            | "log"
            | "csv"
            | "tsv"
            | "fx"
            | "hlsl"
            | "shader"
            | "zcd"
            | "zdr"
            | "ztyp"
            | "ytd"
            | "ydr"
            | "ycd"
            | "ymap"
            | "ytyp"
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
        ensure!(
            matches!(c, Component::Normal(_)),
            "Unsafe path component in archive"
        );
    }
    Ok(Some(clean))
}

fn path_to_slash(p: &Path) -> String {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn slash_to_pathbuf(s: &str) -> PathBuf {
    let mut pb = PathBuf::new();
    for part in s.split('/').filter(|p| !p.is_empty()) {
        pb.push(part);
    }
    pb
}

fn strip_single_wrapper_paths(paths: &[String]) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    let mut first_segments = BTreeSet::new();
    for p in paths {
        let Some((first, _rest)) = p.split_once('/') else {
            return None;
        };
        first_segments.insert(first.to_owned());
        if first_segments.len() > 1 {
            return None;
        }
    }
    let wrapper = first_segments.into_iter().next()?;
    let lc = wrapper.to_ascii_lowercase();
    let semantic = matches!(
        lc.as_str(),
        "plugins"
            | "scripts"
            | "mods"
            | "bin"
            | "profiles"
            | "packages"
            | "leonidaexchange"
            | "vise"
            | "kerosene"
            | "pandamart"
            | "assets"
            | "data"
            | "config"
            | "examples"
    );
    if semantic {
        None
    } else {
        Some(wrapper)
    }
}

fn is_vise_proxy_binary(bytes: &[u8]) -> bool {
    let bootstrap = b"vise_core_bootstrap\0";
    let flag: Vec<u8> = "VISE_XINPUT_NO_BOOTSTRAP\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.starts_with(b"MZ")
        && bytes.windows(bootstrap.len()).any(|s| s == bootstrap)
        && bytes.windows(flag.len()).any(|s| s == flag)
}

fn is_preserved_user_config(rel_slash: &str) -> bool {
    let lc = rel_slash.to_ascii_lowercase();
    matches!(
        lc.as_str(),
        "vise.ini"
            | "vicehook.ini"
            | "plugins/vise-menu-settings.json"
            | "plugins/vise-mnk.ini"
            | "kerosene/settings.ini"
            | "pandamart.ini"
            | "vivr.toml"
            | "vivr_host.toml"
            | "vivr_hud.toml"
            | "gta6-custom-radio/radio.ini"
            | "variableweather.ini"
            | "x3inferno.ini"
    )
}

/// Extract ZIP archive entries according to `rule` after strict zip-slip, size, and extension checks.
/// Helper executables/scripts (`.cmd`, `.bat`, `.ps1`, `.exe`, `.sh`) bundled inside official mod
/// archives are SAFELY SKIPPED — never extracted and never executed.
pub(crate) fn extract_zip_for_rule<R: Read + Seek>(
    reader: R,
    rule: ExtractRule,
) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(reader).context("Opening ZIP archive")?;
    ensure!(
        archive.len() <= MAX_ZIP_FILES,
        "Archive contains too many entries (limit: {MAX_ZIP_FILES})"
    );

    // Pass 1: sanitize ALL entry names first (reject zip-slip even on skipped entries!).
    let mut all_paths: Vec<(usize, String, u64)> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(clean) = sanitize_zip_rel_path(entry.name())? else {
            continue;
        };
        if clean
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .is_some_and(|s| s == "__MACOSX")
        {
            continue;
        }
        all_paths.push((i, path_to_slash(&clean), entry.size()));
    }

    let raw_slash_list: Vec<String> = all_paths.iter().map(|(_, s, _)| s.clone()).collect();
    let wrapper = strip_single_wrapper_paths(&raw_slash_list);

    // Determine which entries to keep and their final destination relative paths.
    let mut plan: Vec<(usize, PathBuf, u64)> = Vec::new();
    for (idx, slash, size) in &all_paths {
        let unwrapped = match &wrapper {
            Some(w) => slash
                .strip_prefix(&format!("{w}/"))
                .unwrap_or(slash.as_str()),
            None => slash.as_str(),
        };
        let unwrapped_path = slash_to_pathbuf(unwrapped);
        if !is_allowed_mod_extension(&unwrapped_path) {
            continue;
        }
        let lc = unwrapped.to_ascii_lowercase();

        let final_rel: Option<String> = match rule {
            ExtractRule::AutoStrip => {
                // Skip non-runtime documentation/source directories when alongside payload.
                if lc.starts_with("docs/")
                    || lc.starts_with("source/")
                    || lc.starts_with("src/")
                    || lc.starts_with("third-party-licenses/")
                {
                    None
                } else if let Some(rest) = unwrapped.strip_prefix("mods/").or_else(|| {
                    if lc.starts_with("mods/") {
                        Some(&unwrapped[5..])
                    } else {
                        None
                    }
                }) {
                    Some(rest.to_owned())
                } else {
                    Some(unwrapped.to_owned())
                }
            }
            ExtractRule::Subdir(sub) => {
                let prefix = format!("{}/", sub.trim_matches('/').to_ascii_lowercase());
                if lc.starts_with(&prefix) {
                    let rest = &unwrapped[prefix.len()..];
                    if rest.is_empty() {
                        None
                    } else {
                        Some(rest.to_owned())
                    }
                } else {
                    // Also handle double-wrapped archives where `<sub/>` sits one folder deeper.
                    let needle = format!("/{prefix}");
                    if let Some(pos) = lc.find(&needle) {
                        let rest = &unwrapped[pos + needle.len()..];
                        if rest.is_empty() {
                            None
                        } else {
                            Some(rest.to_owned())
                        }
                    } else {
                        None
                    }
                }
            }
            ExtractRule::KeepDirs(dirs) => {
                let matched = dirs.iter().any(|d| {
                    let pref = format!("{}/", d.trim_matches('/').to_ascii_lowercase());
                    lc.starts_with(&pref)
                });
                if matched {
                    Some(unwrapped.to_owned())
                } else {
                    None
                }
            }
            ExtractRule::OnlyFiles(files) => {
                let leaf = unwrapped.rsplit('/').next().unwrap_or(unwrapped);
                if files.iter().any(|f| leaf.eq_ignore_ascii_case(f)) {
                    Some(leaf.to_owned())
                } else {
                    None
                }
            }
            ExtractRule::ViseBundle => {
                // Keep ONLY verified VISE runtime files — skip optional/kerosene.zip, sdk/, tools/, docs/, licenses/, scripts.
                let keep = matches!(
                    lc.as_str(),
                    "xinput1_4.dll"
                        | "vise_core.dll"
                        | "vicehook.dll"
                        | "vise.ini"
                        | "vise-bundle.json"
                ) || lc.starts_with("profiles/")
                    || lc.starts_with("plugins/")
                    || lc.starts_with("scripts/");
                if keep {
                    Some(unwrapped.to_owned())
                } else {
                    None
                }
            }
        };

        if let Some(dest) = final_rel {
            let clean_dest = sanitize_zip_rel_path(&dest)?.context("Empty target path")?;
            plan.push((*idx, clean_dest, *size));
        }
    }

    ensure!(
        !plan.is_empty(),
        "Archive contained no installable mod files (executables and installer scripts are skipped for safety)"
    );

    // Deduplicate destination paths & enforce uncompressed cap while reading.
    let mut seen_dest = HashSet::new();
    let mut total_uncompressed = 0u64;
    let mut out: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(plan.len());
    for (idx, rel, size) in plan {
        let key = path_to_slash(&rel).to_ascii_lowercase();
        if !seen_dest.insert(key) {
            continue;
        }
        total_uncompressed = total_uncompressed.saturating_add(size);
        ensure!(
            total_uncompressed <= MAX_ZIP_UNCOMPRESSED_BYTES,
            "Archive uncompressed size exceeds the safety limit"
        );
        let entry = archive.by_index(idx)?;
        let mut data = Vec::with_capacity(size.min(4 * 1024 * 1024) as usize);
        entry
            .take(MAX_ZIP_UNCOMPRESSED_BYTES + 1)
            .read_to_end(&mut data)?;
        out.push((rel, data));
    }

    if rule == ExtractRule::ViseBundle {
        let has_core = out
            .iter()
            .any(|(p, _)| path_to_slash(p).eq_ignore_ascii_case("vise_core.dll"));
        let proxy_bytes = out
            .iter()
            .find(|(p, _)| path_to_slash(p).eq_ignore_ascii_case("xinput1_4.dll"))
            .map(|(_, b)| b.as_slice());
        ensure!(has_core, "VISE bundle is missing vise_core.dll");
        let proxy = proxy_bytes.context("VISE bundle is missing xinput1_4.dll")?;
        ensure!(
            is_vise_proxy_binary(proxy),
            "xinput1_4.dll inside bundle failed VISE binary marker check"
        );
    }

    Ok(out)
}

fn build_vise_installer_manifest_bytes(
    tag: &str,
    entries: &[(PathBuf, Vec<u8>)],
) -> Result<Vec<u8>> {
    let mut installed_files: Vec<String> = Vec::new();
    let mut file_hashes: BTreeMap<String, String> = BTreeMap::new();
    for (rel, data) in entries {
        let slash = path_to_slash(rel);
        let hex = format!("{:x}", Sha256::digest(data));
        file_hashes.insert(slash.clone(), hex);
        installed_files.push(slash);
    }
    installed_files.sort();
    installed_files.dedup();
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let manifest = serde_json::json!({
        "schema": "vise.installer_manifest.v1",
        "installed_at_unix": now_secs,
        "bundle_name": format!("VISE-Runner-Bundle-{}-windows-x64", tag.trim_start_matches('v')),
        "trainer_menu": "vise-menu",
        "runner_exes": ["blackwall.exe"],
        "installed_files": installed_files,
        "file_hashes": file_hashes,
    });
    serde_json::to_vec_pretty(&manifest).context("Serializing .vise-install-manifest.json")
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
        TargetKind::ViseScripts => {
            if let Ok(cfg) = vise_config(run_dir) {
                cfg.scripts
            } else {
                run_dir.join("scripts")
            }
        }
    };
    fs::create_dir_all(&dir).with_context(|| format!("Creating target folder {}", dir.display()))?;
    ensure!(check_dir(&dir)?, "Target folder is not safe: {}", dir.display());
    Ok(dir)
}

/// Write extracted files transactionally with backup manifest for 1-click rollback.
/// Preserves pre-existing user configuration files (`vise.ini`, `Kerosene/settings.ini`, etc.).
pub(crate) fn commit_files_with_backup(
    base: &Path,
    spec: &CatalogModSpec,
    tag: &str,
    sha256: &str,
    target_dir: &Path,
    files: &[(PathBuf, Vec<u8>)],
) -> Result<Vec<String>> {
    let bdir = backup_dir(base, spec.id);
    let over_dir = bdir.join("overwritten");
    fs::create_dir_all(&over_dir)?;

    let mut prepared: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(files.len() + 2);
    for (rel, bytes) in files {
        let slash = path_to_slash(rel);
        let dest = target_dir.join(rel);
        // Preserve user's existing config/settings files on reinstall/update!
        if is_preserved_user_config(&slash) && metadata(&dest)?.is_some_and(|m| m.is_file()) {
            continue;
        }
        prepared.push((rel.clone(), bytes.clone()));
    }

    if spec.install_mode == InstallMode::ViseRunner {
        // Ensure ViceHook.ini uses Scroll Lock (145) if not present so Insert stays free for VISE Menu.
        let vh_ini = target_dir.join("ViceHook.ini");
        if metadata(&vh_ini)?.is_none() {
            prepared.push((PathBuf::from("ViceHook.ini"), DEFAULT_VICEHOOK_INI.to_vec()));
        }
        // Ensure mods/ and mods/stream/ directories exist cleanly (preserving all user mods!).
        let _ = fs::create_dir_all(target_dir.join("mods").join("stream"));
        // Write official `.vise-install-manifest.json` (`vise.installer_manifest.v1`) so
        // `mods::list()` validates `xinput1_4.dll` with `can_toggle: true` & 0 warnings!
        let manifest_bytes = build_vise_installer_manifest_bytes(tag, &prepared)?;
        prepared.push((PathBuf::from(".vise-install-manifest.json"), manifest_bytes));
    }

    let mut created_files = Vec::new();
    let mut overwritten = Vec::new();
    let mut installed_rel = Vec::new();

    for (idx, (rel, bytes)) in prepared.iter().enumerate() {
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
        let mut f =
            fs::File::create(&dest).with_context(|| format!("Writing {}", dest.display()))?;
        f.write_all(bytes)?;
        installed_rel.push(path_to_slash(rel));

        if spec.source_host == SourceHost::GitHub
            && let Some(ext) = dest.extension().and_then(|s| s.to_str())
            && (ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi"))
            && spec.install_mode != InstallMode::ViseRunner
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
        // Also handle a VISE proxy that the user toggled off (`xinput1_4.dll.off`)!
        let actual_path = if metadata(created)?.is_some_and(|m| m.is_file()) {
            Some(created.clone())
        } else if spec.id == "vise"
            && created
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("xinput1_4.dll"))
        {
            let off = created.with_file_name("xinput1_4.dll.off");
            if metadata(&off)?.is_some_and(|m| m.is_file()) {
                Some(off)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(target) = actual_path {
            fs::remove_file(&target)
                .with_context(|| format!("Removing {}", target.display()))?;
            touched += 1;
            let mut cur = target.parent();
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
        "{} uses its own external installer — click Open Official Releases to install safely.",
        spec.name
    );
    let target_dir = resolve_target_dir(config, spec.target_kind)?;

    let host_label = match spec.source_host {
        SourceHost::GtaHub => "GTAHub",
        SourceHost::GitHub | SourceHost::GitHubSemverTag => "GitHub",
    };
    emit(
        "resolving",
        10,
        &format!("Resolving {} on {host_label}…", spec.repo),
    );
    let asset = resolve_latest_release_asset(spec)?;

    emit(
        "downloading",
        20,
        &format!("Downloading {} ({})…", asset.name, asset.tag),
    );
    let (mut temp_file, sha256) = download_verified_to_tempfile(
        &asset.url,
        asset.expected_sha256.as_deref(),
        |pct| {
            let scaled = 20 + ((u16::from(pct) * 60) / 100) as u8;
            emit(
                "downloading",
                scaled,
                &format!("Downloading {} ({pct}%)", asset.name),
            );
        },
    )?;

    emit("extracting", 85, "Verifying SHA-256 & extracting safely…");
    let entries: Vec<(PathBuf, Vec<u8>)> = match spec.install_mode {
        InstallMode::AutoZip | InstallMode::ViseRunner => {
            extract_zip_for_rule(temp_file.as_file_mut(), spec.extract_rule)?
        }
        InstallMode::AutoFile => {
            let clean = sanitize_zip_rel_path(&asset.name)?.context("Invalid asset filename")?;
            ensure!(
                is_allowed_mod_extension(&clean),
                "Blocked file extension for {}",
                asset.name
            );
            let mut bytes = Vec::new();
            temp_file.as_file_mut().read_to_end(&mut bytes)?;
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
            install_catalog_mod_sync(
                &launcher.base,
                &config,
                &mod_id,
                |stage, percent, detail| {
                    let _ = app.emit(
                        "mod-catalog-progress",
                        CatalogProgressEvent {
                            id: mod_id.clone(),
                            stage: stage.to_owned(),
                            percent,
                            detail: detail.to_owned(),
                        },
                    );
                },
            )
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
        change_mod(&launcher, || {
            uninstall_or_rollback_catalog_mod(&launcher.base, &mod_id)
        })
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
    use std::io::{self, Write};

    #[test]
    fn catalog_all_49_entries_are_unique_https_and_fully_bilingual() {
        assert_eq!(CATALOG.len(), 49, "Expected all 49 verified curated mods");
        let mut ids = HashSet::new();
        let valid_categories = [
            "loaders",
            "trainers",
            "pc_fixes",
            "phone",
            "fun",
            "multiplayer",
        ];
        for spec in CATALOG {
            assert!(ids.insert(spec.id), "Duplicate catalog id: {}", spec.id);
            assert!(
                valid_categories.contains(&spec.category),
                "Invalid category: {}",
                spec.category
            );
            let expected_url = match spec.source_host {
                SourceHost::GtaHub => format!("https://git.gtahub.st/{}", spec.repo),
                SourceHost::GitHub | SourceHost::GitHubSemverTag => {
                    format!("https://github.com/{}", spec.repo)
                }
            };
            assert_eq!(
                spec.homepage_url, expected_url,
                "Homepage URL mismatch for {}",
                spec.id
            );
            assert!(allowed_download_host(spec.homepage_url));
            assert!(!spec.summary_en.is_empty() && !spec.summary_ar.is_empty());
            assert!(!spec.details_en.is_empty() && !spec.details_ar.is_empty());
            assert!(
                !spec.includes_en.is_empty() && !spec.includes_ar.is_empty(),
                "Missing includes list for {}",
                spec.id
            );
            assert!(!spec.notes_en.is_empty() && !spec.notes_ar.is_empty());
            assert!(!spec.approx_size.is_empty());
            assert!(matches!(spec.perf_impact, "low" | "medium" | "high"));
            for &req in spec.requires {
                assert!(
                    find_spec(req).is_some(),
                    "{} requires unknown id {}",
                    spec.id,
                    req
                );
            }
            for &conf in spec.conflicts_with {
                assert!(
                    find_spec(conf).is_some(),
                    "{} conflicts with unknown id {}",
                    spec.id,
                    conf
                );
            }
        }
        let vise = find_spec("vise").unwrap();
        assert_eq!(vise.pinned_sha256, Some(VISE_121_PINNED_SHA256));
        assert_eq!(vise.pinned_sha256.unwrap().len(), 64);
    }

    #[test]
    fn asset_matchers_pick_exact_windows_builds_for_github_and_gtahub() {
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

        // Forgejo JSON matcher for WorldSmith & JF PC Native Controls
        let ws = find_spec("worldsmith").unwrap();
        let forgejo_json = r#"[{
            "tag_name": "v2026.12.29.4",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": "Install.cmd", "browser_download_url": "https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/releases/download/v2026.12.29.4/Install.cmd"},
                {"name": "worldsmith.dll", "browser_download_url": "https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/releases/download/v2026.12.29.4/worldsmith.dll"},
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/releases/download/v2026.12.29.4/SHA256SUMS.txt"}
            ]
        }]"#;
        let (ws_asset, sums) =
            parse_forgejo_releases_json(forgejo_json, ws.asset_include, ws.asset_exclude).unwrap();
        assert_eq!(ws_asset.name, "worldsmith.dll");
        assert!(sums.is_some());
        let sha = parse_sha256sums(
            "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *worldsmith.dll\n",
            "worldsmith.dll",
        );
        assert_eq!(
            sha.as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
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

    fn fake_vise_proxy_bytes() -> Vec<u8> {
        let mut buf = b"MZfake-vise-proxy-header\0vise_core_bootstrap\0".to_vec();
        for ch in "VISE_XINPUT_NO_BOOTSTRAP\0".encode_utf16() {
            buf.extend_from_slice(&ch.to_le_bytes());
        }
        buf
    }

    #[test]
    fn zip_extractor_skips_helper_scripts_blocks_traversal_and_enforces_rules() {
        // Zip-slip MUST still fail!
        let evil_slip = make_test_zip(&[("../evil.dll", b"MZ")]);
        assert!(extract_zip_for_rule(io::Cursor::new(&evil_slip), ExtractRule::AutoStrip).is_err());

        // Executable-only archives MUST still fail (0 installable mod files)!
        let exe_only = make_test_zip(&[("Setup.exe", b"MZ"), ("Install.cmd", b"@echo off")]);
        assert!(extract_zip_for_rule(io::Cursor::new(&exe_only), ExtractRule::AutoStrip).is_err());

        // Helper .bat/.exe beside valid DLL MUST be skipped cleanly!
        let mixed = make_test_zip(&[
            ("cpVICE.exe", b"MZ"),
            ("cpVICE.dll", b"MZdll"),
            ("README.txt", b"hi"),
        ]);
        let files = extract_zip_for_rule(
            io::Cursor::new(&mixed),
            ExtractRule::OnlyFiles(&["cpVICE.dll"]),
        )
        .unwrap();
        let names: Vec<String> = files.iter().map(|(p, _)| path_to_slash(p)).collect();
        assert_eq!(names, vec!["cpVICE.dll"]);

        // Subdir("mods") skips install.bat & bin/xinput1_4.dll and strips mods/!
        let kerosene_like = make_test_zip(&[
            ("install.bat", b"@echo off"),
            ("bin/xinput1_4.dll", b"MZ"),
            ("mods/Kerosene.asi", b"MZasi"),
            ("mods/Kerosene/items.txt", b"items"),
            ("mods/Kerosene/update.bat", b"@echo off"),
        ]);
        let k_files = extract_zip_for_rule(
            io::Cursor::new(&kerosene_like),
            ExtractRule::Subdir("mods"),
        )
        .unwrap();
        let k_names: Vec<String> = k_files.iter().map(|(p, _)| path_to_slash(p)).collect();
        assert_eq!(k_names, vec!["Kerosene.asi", "Kerosene/items.txt"]);

        // KeepDirs(["plugins", "scripts"]) for LoronsoDev RadioVolume / Discord Phone
        let multi = make_test_zip(&[
            ("README.md", b"doc"),
            ("plugins/RadioVolume.asi", b"MZ"),
            ("scripts/radio_volume_ui.luau", b"-- luau"),
        ]);
        let m_files = extract_zip_for_rule(
            io::Cursor::new(&multi),
            ExtractRule::KeepDirs(&["plugins", "scripts"]),
        )
        .unwrap();
        let m_names: Vec<String> = m_files.iter().map(|(p, _)| path_to_slash(p)).collect();
        assert_eq!(
            m_names,
            vec!["plugins/RadioVolume.asi", "scripts/radio_volume_ui.luau"]
        );
    }

    #[test]
    fn vise_bundle_install_skips_cmd_registers_manifest_and_integrates_with_mods_list_and_toggle() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        let run_dir = temp.path().join("runner");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(run_dir.join("mods")).unwrap();
        let exe = run_dir.join("blackwall.exe");
        fs::write(&exe, b"MZfake-runner").unwrap();
        // Existing user mod must stay untouched!
        fs::write(run_dir.join("mods").join("Kerosene.asi"), b"user-mod").unwrap();

        let proxy = fake_vise_proxy_bytes();
        let vise_zip = make_test_zip(&[
            ("VISE-Runner-Bundle-1.2.1-windows-x64/Install-VISE.cmd", b"@echo off"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/Install-VISE.ps1", b"# ps1"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/optional/kerosene.zip", b"PK"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/docs/compat-layer.md", b"docs"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/sdk/luau/vise.d.luau", b"sdk"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/xinput1_4.dll", &proxy),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/vise_core.dll", b"MZcore"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/ViceHook.dll", b"MZvh"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/vise.ini", b"[vise]\ntick_hz = 60\n"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/vise-bundle.json", b"{\"version\":\"1.2.1\"}"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/profiles/1.0.2.1.json", b"{}"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/plugins/vise-luau.asi", b"MZluau"),
            ("VISE-Runner-Bundle-1.2.1-windows-x64/scripts/lib/game_ui.luau", b"-- ui"),
        ]);

        let spec = find_spec("vise").unwrap();
        let extracted = extract_zip_for_rule(io::Cursor::new(&vise_zip), spec.extract_rule).unwrap();
        let rel_names: Vec<String> = extracted.iter().map(|(p, _)| path_to_slash(p)).collect();
        assert!(!rel_names.iter().any(|n| n.ends_with(".cmd") || n.ends_with(".ps1")));
        assert!(!rel_names.iter().any(|n| n.starts_with("docs/") || n.starts_with("sdk/") || n.starts_with("optional/")));
        assert!(rel_names.contains(&"xinput1_4.dll".to_owned()));
        assert!(rel_names.contains(&"vise_core.dll".to_owned()));

        commit_files_with_backup(&base, spec, "v1.2.1", VISE_121_PINNED_SHA256, &run_dir, &extracted)
            .unwrap();

        let mut cfg = Config::default();
        cfg.paths.larp_exe = exe;
        let list = list_installed_mods(&cfg);
        assert!(list.warnings.is_empty(), "Unexpected warnings: {:?}", list.warnings);
        let vise_state = list.vise.expect("VISE must be detected cleanly");
        assert!(vise_state.enabled, "VISE must be enabled right after install");
        assert!(vise_state.can_toggle, "VISE must be toggleable with verified manifest");

        // Toggle OFF and back ON cleanly
        super::super::set_vise_enabled(&cfg, false).unwrap();
        assert!(!list_installed_mods(&cfg).vise.unwrap().enabled);
        super::super::set_vise_enabled(&cfg, true).unwrap();
        assert!(list_installed_mods(&cfg).vise.unwrap().enabled);

        // Rollback removes VISE cleanly while preserving user's mods/Kerosene.asi!
        uninstall_or_rollback_catalog_mod(&base, "vise").unwrap();
        assert!(list_installed_mods(&cfg).vise.is_none());
        assert!(run_dir.join("mods").join("Kerosene.asi").is_file());
    }

    #[test]
    fn install_commit_preserves_existing_user_settings_and_rolls_back_cleanly() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        let target = temp.path().join("mods");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(target.join("Kerosene")).unwrap();

        let settings_ini = target.join("Kerosene").join("settings.ini");
        fs::write(&settings_ini, b"update_check=0\n").unwrap();

        let spec = find_spec("kerosene").unwrap();
        let files = vec![
            (PathBuf::from("Kerosene.asi"), b"new-asi".to_vec()),
            (PathBuf::from("Kerosene/settings.ini"), b"update_check=1\n".to_vec()),
        ];
        commit_files_with_backup(&base, spec, "v0.15.0-alpha", "deadbeef", &target, &files)
            .unwrap();
        assert!(target.join("Kerosene.asi").is_file());
        // User's settings.ini MUST be preserved!
        assert_eq!(fs::read(&settings_ini).unwrap(), b"update_check=0\n");

        let restored = uninstall_or_rollback_catalog_mod(&base, "kerosene").unwrap();
        assert_eq!(restored, 1);
        assert!(!target.join("Kerosene.asi").exists());
        assert_eq!(fs::read(&settings_ini).unwrap(), b"update_check=0\n");
    }

    #[test]
    #[ignore = "Local QA audit against real downloaded mod ZIPs (set BLACKWALL_AUDIT_ZIPS_DIR)"]
    fn audit_all_real_downloaded_zips_in_scratch() {
        let root_str = std::env::var("BLACKWALL_AUDIT_ZIPS_DIR")
            .expect("Set BLACKWALL_AUDIT_ZIPS_DIR to run real-archive QA audit");
        let root = Path::new(&root_str);
        // 1. Real VISE 1.2.1 end-to-end install + mods::list() + toggle + rollback!
        let vise_path = root.join("VISE-Runner-Bundle-1.2.1-windows-x64.zip");
        assert!(vise_path.is_file(), "Missing real VISE 1.2.1 zip");
        let vise_file = fs::File::open(&vise_path).unwrap();
        let vise_spec = find_spec("vise").unwrap();
        let vise_entries = extract_zip_for_rule(vise_file, vise_spec.extract_rule).unwrap();
        assert!(vise_entries.len() > 50, "Expected full VISE runtime payload");

        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("base");
        let run_dir = tmp.path().join("runner");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&run_dir).unwrap();
        let exe = run_dir.join("blackwall.exe");
        fs::write(&exe, b"MZfake").unwrap();

        let installed = commit_files_with_backup(
            &base,
            vise_spec,
            "v1.2.1",
            VISE_121_PINNED_SHA256,
            &run_dir,
            &vise_entries,
        )
        .unwrap();
        assert!(installed.contains(&"xinput1_4.dll".to_owned()));
        assert!(installed.contains(&"vise_core.dll".to_owned()));
        assert!(installed.contains(&".vise-install-manifest.json".to_owned()));

        let mut cfg = Config::default();
        cfg.paths.larp_exe = exe;
        let mlist = list_installed_mods(&cfg);
        assert!(mlist.warnings.is_empty(), "REAL VISE warnings: {:?}", mlist.warnings);
        let v = mlist.vise.expect("REAL VISE must be detected");
        assert!(v.enabled && v.can_toggle, "REAL VISE must be enabled & toggleable");
        assert!(v.plugins.iter().any(|p| p.name.eq_ignore_ascii_case("vise-luau.asi")));

        super::super::set_vise_enabled(&cfg, false).unwrap();
        assert!(!list_installed_mods(&cfg).vise.unwrap().enabled);
        super::super::set_vise_enabled(&cfg, true).unwrap();
        assert!(list_installed_mods(&cfg).vise.unwrap().enabled);

        // 2. Every real downloaded AutoZip mod in scratch/audit_zips/pkgs/!
        let pkgs_dir = root.join("pkgs");
        let mut tested = 0usize;
        for spec in CATALOG {
            if spec.install_mode != InstallMode::AutoZip {
                continue;
            }
            let zpath = pkgs_dir.join(format!("{}.zip", spec.id));
            if !zpath.is_file() {
                continue;
            }
            let f = fs::File::open(&zpath).unwrap();
            let entries = extract_zip_for_rule(f, spec.extract_rule)
                .unwrap_or_else(|e| panic!("REAL ZIP extract FAILED for {}: {e:#}", spec.id));
            assert!(!entries.is_empty(), "Empty extract for {}", spec.id);
            let tdir = resolve_target_dir(&cfg, spec.target_kind).unwrap();
            let res = commit_files_with_backup(&base, spec, spec.latest_known_tag, "audit", &tdir, &entries)
                .unwrap_or_else(|e| panic!("REAL ZIP commit FAILED for {}: {e:#}", spec.id));
            assert!(!res.is_empty(), "Empty commit for {}", spec.id);
            let detected = detect_installed_ids(&base, &cfg);
            assert!(
                detected.contains(spec.id),
                "Installed {} was NOT detected by detect_installed_ids (files: {:?})",
                spec.id,
                res.iter().take(5).collect::<Vec<_>>()
            );
            uninstall_or_rollback_catalog_mod(&base, spec.id)
                .unwrap_or_else(|e| panic!("Rollback FAILED for {}: {e:#}", spec.id));
            tested += 1;
        }
        assert!(tested >= 20, "Expected at least 20 real mod ZIPs audited, got {tested}");

        // Finally rollback VISE itself cleanly!
        uninstall_or_rollback_catalog_mod(&base, "vise").unwrap();
        assert!(list_installed_mods(&cfg).vise.is_none());
    }
}
