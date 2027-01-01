//! M6: Local Offline LLM Sidecar Manager, Model Catalog (Qwen3-4B / Qwen3-1.7B),
//! Opt-In Verified `llama-server` Downloader, Resource Governor (auto-unloads before Play!),
//! Grammar-Constrained Tool Calls, Controlled RAG, Claim Verifier, and Grounded Deterministic Chat.
//!
//! Strict separation of powers:
//! - The LLM NEVER picks raw setting values directly.
//! - Its structured tool calls route into `engine::generate_plan` + `validator::validate_changes`.
//! - Every claim in free-text replies passes `verify_claims` against ground truth.
//! - NEITHER `.gguf` models NOR `llama-server.exe` are ever downloaded automatically;
//!   downloading ONLY happens when the user explicitly clicks Download in the UI.

use std::{
    fs::{self, File},
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{config::Config, hardware::Hardware, settings::Values};

use super::{
    apply::{AuditEntry, load_undo_stack},
    compare::{CompareInput, compare_profiles, list_available_profiles},
    contracts::{Goal, PlanProposal, RuntimeCaps},
    engine::{EngineInput, generate_plan},
    kb::{ISSUE_CATALOG, knowledge_base},
    observer::choose_goal_for_session,
    profile::{DeviceProfile, classify_device},
    session_store::SessionRecord,
};

const GGUF_MAGIC: &[u8; 4] = b"GGUF";
const MAX_MODEL_DOWNLOAD_BYTES: u64 = 4_500_000_000; // 4.5 GB safety cap
const MAX_SIDECAR_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024; // 250 MB safety cap
const MAX_SIDECAR_EXTRACTED_BYTES: u64 = 400 * 1024 * 1024; // 400 MB zip-bomb cap
const MAX_SIDECAR_ZIP_ENTRIES: usize = 256;
const LLAMA_CPP_RELEASES_WEB: &str = "https://github.com/ggml-org/llama.cpp/releases";
/// Pinned official `ggml-org/llama.cpp` Windows x64 CPU release + verified SHA-256.
/// Uses direct `github.com/releases/download` (zero `api.github.com` 403 rate limits!).
const PINNED_SIDECAR_WIN_NAME: &str = "llama-b13762-bin-win-cpu-x64.zip";
const PINNED_SIDECAR_WIN_URL: &str =
    "https://github.com/ggml-org/llama.cpp/releases/download/b13762/llama-b13762-bin-win-cpu-x64.zip";
const PINNED_SIDECAR_WIN_SHA256: &str =
    "cfce628e9e7cd1b917cbfe371a20664ae53ac45dda018f9acca37d7a74f00dfe";
const USER_AGENT: &str = "BlackWall-Launcher/1.6.0";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub license: &'static str,
    pub size_gb: f32,
    pub min_ram_gb: f32,
    pub download_url: &'static str,
    /// Optional pinned SHA-256 hex (verified when populated; GGUF header + size always verified).
    pub sha256: Option<&'static str>,
    pub summary_en: &'static str,
    pub summary_ar: &'static str,
}

pub const MODEL_CATALOG: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "qwen3-4b",
        name: "Qwen3-4B Instruct (Q4_K_M)",
        filename: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        license: "Apache-2.0",
        size_gb: 2.50,
        min_ram_gb: 8.0,
        download_url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        sha256: None,
        summary_en: "Recommended default: strongest Arabic/English reasoning and strict JSON tool-calling (~2.5 GB, auto-unloads before Play).",
        summary_ar: "الافتراضي الموصى به: أدق فهم عربي/إنجليزي والتزام صارم بالأدوات (~2.5 GB، يُفرَّغ تلقائياً قبل بدء اللعب).",
    },
    ModelCatalogEntry {
        id: "qwen3-1.7b",
        name: "Qwen3-1.7B Instruct (Q4_K_M)",
        filename: "Qwen3-1.7B-Q4_K_M.gguf",
        license: "Apache-2.0",
        size_gb: 1.20,
        min_ram_gb: 6.0,
        download_url: "https://huggingface.co/Qwen/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf",
        sha256: None,
        summary_en: "Light mode for <= 8 GB RAM PCs: fast CPU replies with ~1.2 GB disk footprint.",
        summary_ar: "الوضع الخفيف للأجهزة ذات 8 GB RAM أو أقل: ردود سريعة على المعالج بحجم ~1.2 GB.",
    },
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub active_model_id: String,
    pub recommended_model_id: String,
    pub installed_path: Option<PathBuf>,
    pub installed_size_mb: Option<u64>,
    pub sidecar_binary_found: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidecar_path: Option<PathBuf>,
    pub sidecar_running: bool,
    pub mode: String, // "sidecar_llm" | "deterministic_offline"
    pub catalog: Vec<ModelCatalogState>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogState {
    pub id: String,
    pub name: String,
    pub license: String,
    pub size_gb: f32,
    pub min_ram_gb: f32,
    pub installed: bool,
    pub path: Option<PathBuf>,
    pub summary_en: String,
    pub summary_ar: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub stage: String, // "downloading" | "verifying" | "done" | "error"
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String, // "user" | "assistant"
    pub text: String,
    pub source: String, // "local_llm" | "grounded_engine"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<PlanProposal>,
    #[serde(default)]
    pub cited_keys: Vec<String>,
    #[serde(default)]
    pub verified: bool,
    pub timestamp: u64,
}

/// Grammar-constrained JSON schema returned by `llama-server` when local LLM is running.
#[derive(Debug, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
enum LlmToolCall {
    ProposePlan {
        #[serde(default)]
        goal: String,
        #[serde(default)]
        explanation: String,
    },
    ExplainSetting {
        #[serde(default)]
        key: String,
    },
    ExplainFinding {
        #[serde(default)]
        finding_id: String,
    },
    SummarizeSession,
    DiagnoseStutter,
    CompareProfiles {
        #[serde(default)]
        left: String,
        #[serde(default)]
        right: String,
    },
    ExplainMod {
        #[serde(default)]
        mod_id: String,
    },
    CheckModConflicts,
    Answer {
        #[serde(default)]
        text: String,
        #[serde(default)]
        cited_keys: Vec<String>,
    },
}

struct RunningSidecar {
    child: Child,
    port: u16,
    token: String,
    model_path: PathBuf,
}

#[derive(Clone, Default)]
pub struct SidecarGovernor {
    inner: Arc<Mutex<Option<RunningSidecar>>>,
}

impl SidecarGovernor {
    pub fn is_running(&self) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(proc) = guard.as_mut() {
            match proc.child.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                }
            }
        }
        false
    }

    /// Resource Governor hook: ALWAYS called before launching `blackwall.exe` so
    /// 100% of RAM & shared UMA VRAM is returned to GTA VI!
    pub fn unload_for_gameplay(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut proc) = guard.take() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    }

    fn ensure_started(
        &self,
        sidecar_exe: &Path,
        model_path: &Path,
        logical_cores: usize,
    ) -> Result<(u16, String)> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(proc) = guard.as_mut() {
            if proc.model_path == model_path && matches!(proc.child.try_wait(), Ok(None)) {
                return Ok((proc.port, proc.token.clone()));
            }
            let _ = proc.child.kill();
            let _ = proc.child.wait();
            *guard = None;
        }

        // Memory guard (mmap-aware): require a safe free-RAM floor without falsely blocking
        // 9–10 GB UMA handhelds like Legion Go when llama-server maps GGUF weights via mmap.
        if let Some(avail) = available_os_ram_bytes() {
            let file_len = fs::metadata(model_path).map_or(2_500_000_000, |m| m.len());
            let need = (file_len / 2).clamp(1_000_000_000, 1_800_000_000);
            ensure!(
                avail >= need,
                "Not enough free RAM ({:.1} GB free) to load local LLM safely.",
                avail as f64 / 1_073_741_824.0
            );
        }

        // Bind strictly on loopback 127.0.0.1 with an ephemeral free port + random session token.
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        drop(listener);

        let token = generate_session_token();
        let threads = (logical_cores / 2).clamp(2, 6);

        let mut cmd = Command::new(sidecar_exe);
        if let Some(sidecar_dir) = sidecar_exe.parent() {
            cmd.current_dir(sidecar_dir);
        }
        cmd.args([
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--model",
            &model_path.to_string_lossy(),
            "--ctx-size",
            "2048",
            "--threads",
            &threads.to_string(),
            "--parallel",
            "1",
            "--no-webui",
            "--reasoning",
            "off",
            "--gpu-layers",
            "0",
            "--api-key",
            &token,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "Starting llama-server sidecar at {}",
                sidecar_exe.display()
            )
        })?;

        // Wait up to 30s for loopback /health readiness (Qwen3-4B Q4_K_M cold load ~4–12s).
        let client = Client::builder().timeout(Duration::from_secs(2)).build()?;
        let health_url = format!("http://127.0.0.1:{port}/health");
        let mut ready = false;
        for _ in 0..120 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            if let Ok(resp) = client.get(&health_url).bearer_auth(&token).send()
                && resp.status().is_success()
            {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }

        if !ready {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Local LLM sidecar timed out waiting for loopback health.");
        }

        *guard = Some(RunningSidecar {
            child,
            port,
            token: token.clone(),
            model_path: model_path.to_owned(),
        });
        Ok((port, token))
    }
}

impl Drop for SidecarGovernor {
    fn drop(&mut self) {
        if Arc::strong_count(&self.inner) == 1 {
            self.unload_for_gameplay();
        }
    }
}

pub fn models_dir(base: &Path) -> PathBuf {
    base.join("assistant").join("models")
}

pub fn sidecar_runtime_dir(base: &Path) -> PathBuf {
    base.join("assistant").join("runtime")
}

pub fn find_sidecar_binary(base: &Path, runner_exe: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    let mut candidates = vec![
        sidecar_runtime_dir(base).join(exe_name),
        base.join("assistant").join("bin").join(exe_name),
    ];
    if let Some(dir) = runner_exe.parent() {
        candidates.push(dir.join("assistant").join("runtime").join(exe_name));
        candidates.push(dir.join("assistant").join(exe_name));
        candidates.push(dir.join(exe_name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn validate_gguf_file(path: &Path) -> Result<u64> {
    let meta = fs::metadata(path).with_context(|| format!("Reading {}", path.display()))?;
    ensure!(
        meta.is_file() && meta.len() >= 1_000_000,
        "File is too small to be a valid GGUF model."
    );
    let mut f = File::open(path)?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)?;
    ensure!(
        &magic == GGUF_MAGIC,
        "Not a valid GGUF file (missing GGUF magic header)."
    );
    Ok(meta.len())
}

pub fn resolve_installed_model(base: &Path, config: &Config) -> Option<PathBuf> {
    let custom = &config.assistant.llm_model_path;
    if custom.is_file() && validate_gguf_file(custom).is_ok() {
        return Some(custom.clone());
    }
    let id = config.assistant.llm_model.as_str();
    if id == "none" {
        return None;
    }
    if let Some(entry) = MODEL_CATALOG.iter().find(|m| m.id == id) {
        let p = models_dir(base).join(entry.filename);
        if p.is_file() && validate_gguf_file(&p).is_ok() {
            return Some(p);
        }
    }
    if let Some(dir) = config.paths.larp_exe.parent()
        && let Some(entry) = MODEL_CATALOG.iter().find(|m| m.id == id)
    {
        let p = dir.join("assistant").join("models").join(entry.filename);
        if p.is_file() && validate_gguf_file(&p).is_ok() {
            return Some(p);
        }
    }
    None
}

pub fn model_status(
    base: &Path,
    config: &Config,
    profile: &DeviceProfile,
    governor: &SidecarGovernor,
) -> ModelStatus {
    let installed_path = resolve_installed_model(base, config);
    let installed_size_mb = installed_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len() / 1_048_576);
    let sidecar_path = find_sidecar_binary(base, &config.paths.larp_exe);
    let sidecar_binary_found = sidecar_path.is_some();
    let sidecar_running = governor.is_running();

    let catalog = MODEL_CATALOG
        .iter()
        .map(|m| {
            let local = models_dir(base).join(m.filename);
            let bundled = config
                .paths
                .larp_exe
                .parent()
                .map(|d| d.join("assistant").join("models").join(m.filename));
            let found = if local.is_file() {
                Some(local)
            } else {
                bundled.filter(|p| p.is_file())
            };
            ModelCatalogState {
                id: m.id.into(),
                name: m.name.into(),
                license: m.license.into(),
                size_gb: m.size_gb,
                min_ram_gb: m.min_ram_gb,
                installed: found.is_some(),
                path: found,
                summary_en: m.summary_en.into(),
                summary_ar: m.summary_ar.into(),
            }
        })
        .collect();

    let mode = if installed_path.is_some() && sidecar_binary_found {
        "sidecar_llm"
    } else {
        "deterministic_offline"
    }
    .into();

    ModelStatus {
        active_model_id: config.assistant.llm_model.clone(),
        recommended_model_id: profile.recommended_llm_model.clone(),
        installed_path,
        installed_size_mb,
        sidecar_binary_found,
        sidecar_path,
        sidecar_running,
        mode,
        catalog,
    }
}

/// Strict HTTPS host allowlist for official `ggml-org/llama.cpp` GitHub Release downloads.
fn is_allowed_github_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && matches!(
            parsed.host_str(),
            Some(
                "api.github.com"
                    | "github.com"
                    | "objects.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
            )
        )
}

fn parse_valid_sha256_hex(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .strip_prefix("sha256:")
        .or_else(|| raw.trim().strip_prefix("SHA256:"))
        .unwrap_or(raw.trim());
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed.to_ascii_lowercase())
    } else {
        None
    }
}

fn parse_expanded_assets_html(html: &str, suffix: &str) -> Option<(String, String, String)> {
    let pattern = format!(
        r#"href="(/ggml-org/llama\.cpp/releases/download/[^"]+/(llama-[^"<>]+{}))"[\s\S]{{0,2400}}?sha256:([0-9a-fA-F]{{64}})"#,
        regex::escape(suffix)
    );
    let re = Regex::new(&pattern).ok()?;
    let cap = re.captures(html)?;
    let url = format!("https://github.com{}", &cap[1]);
    let name = cap[2].to_owned();
    let sha = parse_valid_sha256_hex(&cap[3])?;
    if is_allowed_github_url(&url) {
        Some((name, url, sha))
    } else {
        None
    }
}

/// Fallback release discovery via GitHub web release HTML (`github.com/releases`, never `api.github.com`),
/// scanning recent `b<digits>` binary release tags and requiring an embedded 64-hex SHA-256 digest.
fn discover_sidecar_from_github_web(client: &Client) -> Result<(String, String, String)> {
    let suffix = if cfg!(windows) {
        "-bin-win-cpu-x64.zip"
    } else {
        "-bin-ubuntu-x64.zip"
    };
    let page = client
        .get(LLAMA_CPP_RELEASES_WEB)
        .send()
        .context("Could not reach official ggml-org/llama.cpp releases page")?
        .error_for_status()
        .context("GitHub releases page returned HTTP error")?
        .text()
        .context("Reading GitHub releases page")?;

    let re_tag = Regex::new(r#"/ggml-org/llama\.cpp/releases/tag/(b\d+)"#)?;
    let mut tags: Vec<String> = Vec::new();
    for cap in re_tag.captures_iter(&page) {
        let t = cap[1].to_owned();
        if !tags.contains(&t) {
            tags.push(t);
            if tags.len() >= 6 {
                break;
            }
        }
    }

    for tag in tags {
        let assets_url = format!(
            "https://github.com/ggml-org/llama.cpp/releases/expanded_assets/{tag}"
        );
        if !is_allowed_github_url(&assets_url) {
            continue;
        }
        if let Ok(resp) = client.get(&assets_url).send()
            && resp.status().is_success()
            && let Ok(html) = resp.text()
            && let Some(found) = parse_expanded_assets_html(&html, suffix)
        {
            return Ok(found);
        }
    }

    bail!("Could not locate a SHA-256 verified llama-server release archive on GitHub.")
}

/// Explicit user-triggered `llama-server` sidecar download from official `ggml-org/llama.cpp`
/// GitHub Releases with mandatory fail-closed SHA-256 verification.
/// Uses the cryptographically pinned official direct release URL first (ZERO `api.github.com`
/// calls, immune to 403 rate limits!), with a web-release fallback if rotated.
/// NEVER invoked automatically — ONLY runs when the user clicks Download in the Local AI tab!
pub fn download_sidecar_with_progress(
    base: &Path,
    mut on_progress: impl FnMut(ModelDownloadProgress),
) -> Result<PathBuf> {
    on_progress(ModelDownloadProgress {
        model_id: "llama-server".into(),
        downloaded_bytes: 0,
        total_bytes: None,
        stage: "downloading".into(),
    });

    let redirect_policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("Too many redirects while downloading llama-server.")
        } else if !is_allowed_github_url(attempt.url().as_str()) {
            attempt.error("Blocked redirect outside official GitHub release hosts.")
        } else {
            attempt.follow()
        }
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(USER_AGENT)
        .redirect(redirect_policy)
        .build()?;

    let (asset_name, download_url, expected_sha, mut resp) = if cfg!(windows) {
        ensure!(
            is_allowed_github_url(PINNED_SIDECAR_WIN_URL),
            "Invalid pinned sidecar URL."
        );
        let pinned_sha = parse_valid_sha256_hex(PINNED_SIDECAR_WIN_SHA256)
            .context("Invalid pinned SHA-256 digest.")?;
        match client.get(PINNED_SIDECAR_WIN_URL).send() {
            Ok(r) if r.status().is_success() => (
                PINNED_SIDECAR_WIN_NAME.to_owned(),
                PINNED_SIDECAR_WIN_URL.to_owned(),
                pinned_sha,
                r,
            ),
            _ => {
                let (name, url, sha) = discover_sidecar_from_github_web(&client)?;
                let r = client
                    .get(&url)
                    .send()
                    .context("Could not download llama-server archive")?
                    .error_for_status()
                    .context("llama-server archive download returned HTTP error")?;
                (name, url, sha, r)
            }
        }
    } else {
        let (name, url, sha) = discover_sidecar_from_github_web(&client)?;
        let r = client
            .get(&url)
            .send()
            .context("Could not download llama-server archive")?
            .error_for_status()
            .context("llama-server archive download returned HTTP error")?;
        (name, url, sha, r)
    };
    ensure!(
        is_allowed_github_url(&download_url),
        "Blocked non-GitHub sidecar download URL."
    );

    let runtime_dir = sidecar_runtime_dir(base);
    fs::create_dir_all(&runtime_dir)?;
    let part_zip = runtime_dir.join(format!("{asset_name}.part"));

    let total = resp.content_length();
    if let Some(len) = total {
        ensure!(
            len <= MAX_SIDECAR_DOWNLOAD_BYTES,
            "llama-server archive exceeds 250 MB safety cap."
        );
    }

    let mut file = File::create(&part_zip)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    let download_res: Result<()> = (|| {
        loop {
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            downloaded += n as u64;
            ensure!(
                downloaded <= MAX_SIDECAR_DOWNLOAD_BYTES,
                "llama-server download exceeded safety cap."
            );
            file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            if downloaded - last_emit >= 1024 * 1024 {
                last_emit = downloaded;
                on_progress(ModelDownloadProgress {
                    model_id: "llama-server".into(),
                    downloaded_bytes: downloaded,
                    total_bytes: total,
                    stage: "downloading".into(),
                });
            }
        }
        file.flush()?;
        Ok(())
    })();
    drop(file);

    if let Err(err) = download_res {
        let _ = fs::remove_file(&part_zip);
        return Err(err);
    }

    on_progress(ModelDownloadProgress {
        model_id: "llama-server".into(),
        downloaded_bytes: downloaded,
        total_bytes: total,
        stage: "verifying".into(),
    });

    let actual_sha = format!("{:x}", hasher.finalize());
    if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        let _ = fs::remove_file(&part_zip);
        bail!(
            "SHA-256 verification failed for {} (expected {}, got {}).",
            asset_name,
            expected_sha,
            actual_sha
        );
    }

    let extracted = extract_verified_sidecar_zip(&part_zip, &runtime_dir);
    let _ = fs::remove_file(&part_zip);
    let exe_path = extracted?;

    on_progress(ModelDownloadProgress {
        model_id: "llama-server".into(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        stage: "done".into(),
    });
    Ok(exe_path)
}

/// Safely extracts ONLY `llama-server(.exe)`, its sibling runtime libraries (`*.dll` / `*.so*`),
/// and `LICENSE*` from a verified release ZIP archive into `dest_dir`, validating PE/ELF magic.
pub(crate) fn extract_verified_sidecar_zip(zip_path: &Path, dest_dir: &Path) -> Result<PathBuf> {
    let exe_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };

    let f = File::open(zip_path).with_context(|| format!("Opening {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(f).context("Reading llama-server ZIP archive")?;
    ensure!(
        archive.len() <= MAX_SIDECAR_ZIP_ENTRIES,
        "llama-server archive contains too many entries."
    );

    fs::create_dir_all(dest_dir)?;
    let staging = dest_dir.join(format!(".staging-{}", std::process::id()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging)?;

    let result: Result<PathBuf> = (|| {
        let mut total_extracted: u64 = 0;
        let mut staged_files: Vec<String> = Vec::new();

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let raw_name = entry.name().to_owned();
            // Reject zip-slip traversal or absolute paths
            if raw_name.contains("..")
                || raw_name.starts_with('/')
                || raw_name.starts_with('\\')
                || raw_name.contains(':')
            {
                bail!("Unsafe path in llama-server archive: {raw_name}");
            }
            let Some(enclosed) = entry.enclosed_name() else {
                bail!("Unsafe enclosed path in llama-server archive: {raw_name}");
            };
            if entry.is_dir() {
                continue;
            }
            let Some(file_name) = enclosed.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = file_name.to_ascii_lowercase();
            let keep = if cfg!(windows) {
                lower == "llama-server.exe"
                    || lower.ends_with(".dll")
                    || lower.starts_with("license")
            } else {
                lower == "llama-server"
                    || lower.ends_with(".so")
                    || lower.contains(".so.")
                    || lower.starts_with("license")
            };
            if !keep {
                continue;
            }

            let out_path = staging.join(file_name);
            let mut out = File::create(&out_path)?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = entry.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                total_extracted += n as u64;
                ensure!(
                    total_extracted <= MAX_SIDECAR_EXTRACTED_BYTES,
                    "Extracted llama-server archive exceeded safety cap."
                );
                out.write_all(&buf[..n])?;
            }
            out.flush()?;
            staged_files.push(file_name.to_owned());
        }

        let staged_exe = staging.join(exe_name);
        let meta = fs::metadata(&staged_exe).map_err(|_| {
            anyhow!("Verified archive did not contain required binary '{exe_name}'.")
        })?;
        // Modern llama.cpp Windows builds ship `llama-server.exe` as a ~10 KB PE launcher stub
        // backed by `llama-server-impl.dll` + `llama.dll` + `ggml*.dll` (>= 1 MB total).
        ensure!(
            meta.is_file() && meta.len() >= 4 * 1024,
            "Extracted '{exe_name}' is unexpectedly small ({} bytes).",
            meta.len()
        );
        if meta.len() < 64 * 1024 {
            let has_runtime_lib = staged_files.iter().any(|name| {
                let l = name.to_ascii_lowercase();
                l == "llama-server-impl.dll"
                    || l == "llama.dll"
                    || l.starts_with("libllama.so")
            });
            ensure!(
                has_runtime_lib && total_extracted >= 1_000_000,
                "Extracted '{exe_name}' stub ({} bytes) is missing its sibling llama runtime libraries.",
                meta.len()
            );
        }

        let mut exe_file = File::open(&staged_exe)?;
        let mut magic = [0u8; 4];
        exe_file.read_exact(&mut magic)?;
        if cfg!(windows) {
            ensure!(
                &magic[..2] == b"MZ",
                "Extracted llama-server.exe is missing a valid Windows PE (MZ) header."
            );
        } else {
            ensure!(
                &magic == b"\x7fELF",
                "Extracted llama-server is missing a valid ELF header."
            );
        }
        drop(exe_file);

        // Move verified files into dest_dir
        for name in staged_files {
            let src = staging.join(&name);
            let dst = dest_dir.join(&name);
            if dst.exists() {
                let _ = fs::remove_file(&dst);
            }
            fs::rename(&src, &dst)
                .with_context(|| format!("Installing {} into {}", name, dest_dir.display()))?;
        }

        Ok(dest_dir.join(exe_name))
    })();

    let _ = fs::remove_dir_all(&staging);
    result
}

/// Explicit user-triggered model download (NEVER invoked automatically!).
pub fn download_model_with_progress(
    base: &Path,
    model_id: &str,
    mut on_progress: impl FnMut(ModelDownloadProgress),
) -> Result<PathBuf> {
    let entry = MODEL_CATALOG
        .iter()
        .find(|m| m.id == model_id)
        .context("Unknown offline model ID.")?;
    let dir = models_dir(base);
    fs::create_dir_all(&dir)?;
    let target = dir.join(entry.filename);
    let part = dir.join(format!("{}.part", entry.filename));

    on_progress(ModelDownloadProgress {
        model_id: model_id.into(),
        downloaded_bytes: 0,
        total_bytes: None,
        stage: "downloading".into(),
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(3600))
        .user_agent(USER_AGENT)
        .build()?;
    let mut resp = client
        .get(entry.download_url)
        .send()
        .context("Could not connect to download offline model")?
        .error_for_status()
        .context("Model download returned HTTP error")?;

    let total = resp.content_length();
    if let Some(len) = total {
        ensure!(
            len <= MAX_MODEL_DOWNLOAD_BYTES,
            "Model exceeds download safety cap."
        );
    }

    let mut file = File::create(&part)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        ensure!(
            downloaded <= MAX_MODEL_DOWNLOAD_BYTES,
            "Download exceeded safety cap."
        );
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        if downloaded - last_emit >= 4 * 1024 * 1024 {
            last_emit = downloaded;
            on_progress(ModelDownloadProgress {
                model_id: model_id.into(),
                downloaded_bytes: downloaded,
                total_bytes: total,
                stage: "downloading".into(),
            });
        }
    }
    file.flush()?;
    drop(file);

    on_progress(ModelDownloadProgress {
        model_id: model_id.into(),
        downloaded_bytes: downloaded,
        total_bytes: total,
        stage: "verifying".into(),
    });

    validate_gguf_file(&part)?;
    if let Some(expected_sha) = entry.sha256 {
        let actual = format!("{:x}", hasher.finalize());
        ensure!(
            actual.eq_ignore_ascii_case(expected_sha),
            "Model SHA-256 verification failed."
        );
    }

    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    fs::rename(&part, &target)?;

    on_progress(ModelDownloadProgress {
        model_id: model_id.into(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        stage: "done".into(),
    });
    Ok(target)
}

/// Process a user message in Arabic or English.
/// Uses the grammar-constrained local LLM sidecar if BOTH model & `llama-server` are installed,
/// and ALWAYS routes setting proposals through the deterministic Expert Engine + Strict Validator,
/// and verifies every free-text claim through `verify_claims` (zero hallucinations!).
/// When no `.gguf` model or `llama-server` is installed, seamlessly answers via the grounded engine!
#[allow(clippy::too_many_arguments)]
pub fn handle_chat(
    base: &Path,
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    observed_vram_peak_mb: Option<u32>,
    config: &Config,
    values: &Values,
    sessions: &[SessionRecord],
    recent_audit: &[AuditEntry],
    caps: RuntimeCaps,
    governor: &SidecarGovernor,
    user_text: &str,
    lang: &str,
) -> ChatMessage {
    let ar = lang.starts_with("ar") || contains_arabic(user_text);
    let profile = classify_device(hw, system_ram_bytes, observed_budget_mb, caps);
    let latest_session = sessions.last();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    // Try grammar-constrained local LLM sidecar first if BOTH binary & model are installed
    if let (Some(sidecar), Some(model_path)) = (
        find_sidecar_binary(base, &config.paths.larp_exe),
        resolve_installed_model(base, config),
    ) && let Ok((port, token)) =
        governor.ensure_started(&sidecar, &model_path, profile.logical_cores)
        && let Ok(tool_call) =
            query_sidecar_tool(port, &token, &profile, config, latest_session, user_text, ar)
    {
        return execute_verified_tool_call(
            base,
            tool_call,
            hw,
            system_ram_bytes,
            observed_budget_mb,
            observed_vram_peak_mb,
            config,
            values,
            sessions,
            recent_audit,
            caps,
            &profile,
            ar,
            now,
            "local_llm",
        );
    }

    // Grounded offline deterministic engine (zero hallucinations, instant, works before download!)
    let routed = deterministic_intent_route(user_text, &profile, latest_session);
    execute_verified_tool_call(
        base,
        routed,
        hw,
        system_ram_bytes,
        observed_budget_mb,
        observed_vram_peak_mb,
        config,
        values,
        sessions,
        recent_audit,
        caps,
        &profile,
        ar,
        now,
        "grounded_engine",
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_verified_tool_call(
    base: &Path,
    call: LlmToolCall,
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    observed_vram_peak_mb: Option<u32>,
    config: &Config,
    values: &Values,
    sessions: &[SessionRecord],
    recent_audit: &[AuditEntry],
    caps: RuntimeCaps,
    profile: &DeviceProfile,
    ar: bool,
    now: u64,
    source: &str,
) -> ChatMessage {
    let kb = knowledge_base();
    let latest_session = sessions.last();
    let findings = latest_session.map(|s| s.findings.as_slice()).unwrap_or(&[]);
    let metrics = latest_session.map(|s| &s.metrics);
    let peak_mb = observed_vram_peak_mb.or_else(|| metrics.and_then(|m| m.vram_peak_mb));

    let favorite = super::apply::load_favorite(base);
    let run_engine = |goal: Goal, explicit: bool| {
        generate_plan(&EngineInput {
            hw,
            system_ram_bytes,
            observed_budget_mb,
            observed_vram_peak_mb: peak_mb,
            config,
            values,
            goal,
            findings,
            session_metrics: metrics,
            runtime_caps: caps,
            recent_audit,
            recent_sessions: sessions,
            explicit_goal_request: explicit,
            current_session_ended_at: latest_session.map(|s| s.ended_at),
            favorite: favorite.as_ref(),
        })
    };

    match call {
        LlmToolCall::SummarizeSession => {
            if let Some(session) = latest_session {
                let m = &session.metrics;
                let goal = choose_goal_for_session(config, profile);
                let plan = run_engine(goal, false).ok();
                let cited: Vec<String> = plan
                    .as_ref()
                    .map(|p| p.changes.iter().map(|c| c.key.clone()).collect())
                    .unwrap_or_default();

                let mut lines: Vec<String> = Vec::new();
                if ar {
                    lines.push(format!(
                        "ملخص آخر جلسة لعب ({} دقيقة · {}):",
                        (session.duration_secs + 30) / 60,
                        session.analysis_mode
                    ));
                    if let Some(fps) = m.p50_fps.or(m.avg_fps) {
                        let low = m
                            .p1_low_fps
                            .map(|l| format!(" · 1% Low: {:.1}", l))
                            .unwrap_or_default();
                        lines.push(format!("• الإطارات: متوسط فعلي {:.1} FPS{}", fps, low));
                    }
                    if let (Some(peak), Some(budget)) = (m.vram_peak_mb, m.vram_budget_mb) {
                        let pct = if budget > 0 {
                            (peak as f32 / budget as f32) * 100.0
                        } else {
                            0.0
                        };
                        lines.push(format!(
                            "• ذروة VRAM الفعلية: {:.2} / {:.2} GB ({:.0}%)",
                            peak as f32 / 1024.0,
                            budget as f32 / 1024.0,
                            pct
                        ));
                    }
                    if m.ram_pressure_hits > 0 {
                        let free = m
                            .min_free_ram_mb
                            .map(|mb| format!(" (أدنى متاح: {} MB)", mb))
                            .unwrap_or_default();
                        lines.push(format!(
                            "• ضغط RAM النظام: {} مرات{}",
                            m.ram_pressure_hits, free
                        ));
                    }
                    if session.findings.is_empty() {
                        lines.push("• النتيجة: جلسة نظيفة ومستقرة بدون اختناقات مرصودة.".into());
                    } else {
                        lines.push(format!("• الملاحظات المرصودة ({}):", session.findings.len()));
                        for f in &session.findings {
                            lines.push(format!("  - {}: {}", f.title_ar, f.detail_ar));
                        }
                    }
                    if let Some(ref p) = plan {
                        if !p.changes.is_empty() {
                            lines.push(format!(
                                "• تم تجهيز خطة تحسين موثّقة ({} تعديلات آمنة) يمكنك مراجعتها أدناه.",
                                p.changes.len()
                            ));
                        } else if !session.findings.is_empty() {
                            lines.push("• جميع الإعدادات الآمنة داخل اللعبة وصلت بالفعل لأخف حد موصى به؛ راجع الإرشادات أدناه (مثل وضع الطاقة TDP أو المودات).".into());
                        }
                    }
                } else {
                    lines.push(format!(
                        "Latest gameplay session summary ({} min · {}):",
                        (session.duration_secs + 30) / 60,
                        session.analysis_mode
                    ));
                    if let Some(fps) = m.p50_fps.or(m.avg_fps) {
                        let low = m
                            .p1_low_fps
                            .map(|l| format!(" · 1% Low: {:.1}", l))
                            .unwrap_or_default();
                        lines.push(format!("• Frame rate: {:.1} median FPS{}", fps, low));
                    }
                    if let (Some(peak), Some(budget)) = (m.vram_peak_mb, m.vram_budget_mb) {
                        let pct = if budget > 0 {
                            (peak as f32 / budget as f32) * 100.0
                        } else {
                            0.0
                        };
                        lines.push(format!(
                            "• Observed VRAM peak: {:.2} / {:.2} GB ({:.0}%)",
                            peak as f32 / 1024.0,
                            budget as f32 / 1024.0,
                            pct
                        ));
                    }
                    if m.ram_pressure_hits > 0 {
                        let free = m
                            .min_free_ram_mb
                            .map(|mb| format!(" (min free: {} MB)", mb))
                            .unwrap_or_default();
                        lines.push(format!(
                            "• System RAM pressure: {} hits{}",
                            m.ram_pressure_hits, free
                        ));
                    }
                    if session.findings.is_empty() {
                        lines.push("• Result: Clean, steady session with no bottlenecks detected.".into());
                    } else {
                        lines.push(format!("• Detected findings ({}):", session.findings.len()));
                        for f in &session.findings {
                            lines.push(format!("  - {}: {}", f.title_en, f.detail_en));
                        }
                    }
                    if let Some(ref p) = plan {
                        if !p.changes.is_empty() {
                            lines.push(format!(
                                "• Prepared a validated corrective plan ({} safe changes) for review below.",
                                p.changes.len()
                            ));
                        } else if !session.findings.is_empty() {
                            lines.push("• All safe in-game settings are already at their recommended performance floor; see advisories below (TDP / mods).".into());
                        }
                    }
                }

                ChatMessage {
                    role: "assistant".into(),
                    text: lines.join("\n"),
                    source: source.into(),
                    proposal: plan,
                    cited_keys: cited,
                    verified: true,
                    timestamp: now,
                }
            } else {
                let goal = choose_goal_for_session(config, profile);
                let plan = run_engine(goal, false).ok();
                let cited: Vec<String> = plan
                    .as_ref()
                    .map(|p| p.changes.iter().map(|c| c.key.clone()).collect())
                    .unwrap_or_default();
                let text = if ar {
                    format!(
                        "لم يتم تسجيل جلسة لعب بعد. بناءً على عتاد جهازك ({} · {:.1} GB VRAM)، جهّزت لك خطة مبدئية آمنة لوضع «{}».",
                        profile.gpu_name,
                        profile.vram_gb,
                        goal.label_ar()
                    )
                } else {
                    format!(
                        "No gameplay session has been recorded yet. Based on your hardware ({} · {:.1} GB VRAM), here is a validated baseline '{}' plan.",
                        profile.gpu_name,
                        profile.vram_gb,
                        goal.label_en()
                    )
                };
                ChatMessage {
                    role: "assistant".into(),
                    text,
                    source: source.into(),
                    proposal: plan,
                    cited_keys: cited,
                    verified: true,
                    timestamp: now,
                }
            }
        }
        LlmToolCall::DiagnoseStutter => {
            let goal = choose_goal_for_session(config, profile);
            let plan = run_engine(goal, false).ok();
            let cited: Vec<String> = plan
                .as_ref()
                .map(|p| p.changes.iter().map(|c| c.key.clone()).collect())
                .unwrap_or_default();

            let mut lines: Vec<String> = Vec::new();
            if findings.is_empty() {
                if ar {
                    lines.push(
                        "لم تُسجَّل جلسة تقطيع حالياً. لتقليل التقطيع، فعّل `frame_pacing` وثبّت سقف `frame_rate` مناسباً مع خفض `upscaler_mode` عند الحاجة."
                            .into(),
                    );
                } else {
                    lines.push(
                        "No recent stutter session is recorded yet. To minimize stutter, enable `frame_pacing`, cap `frame_rate` cleanly, and step down `upscaler_mode` if GPU-bound."
                            .into(),
                    );
                }
            } else {
                if ar {
                    lines.push(format!(
                        "تشخيص أسباب التقطيع والهبوط من آخر جلسة ({} ملاحظات):",
                        findings.len()
                    ));
                    for f in findings {
                        lines.push(format!("• {}: {}", f.title_ar, f.detail_ar));
                    }
                    if let Some(ref p) = plan {
                        if !p.changes.is_empty() {
                            lines.push(format!(
                                "جهّزت خطة علاجية موثّقة بـ {} تعديلات آمنة أدناه.",
                                p.changes.len()
                            ));
                        } else {
                            lines.push("الإعدادات الآمنة داخل اللعبة وصلت بالفعل لأخف حد؛ راجع التنبيهات حول وضع الطاقة TDP أو المودات.".into());
                        }
                    }
                } else {
                    lines.push(format!(
                        "Stutter & frame-drop diagnosis from your latest session ({} findings):",
                        findings.len()
                    ));
                    for f in findings {
                        lines.push(format!("• {}: {}", f.title_en, f.detail_en));
                    }
                    if let Some(ref p) = plan {
                        if !p.changes.is_empty() {
                            lines.push(format!(
                                "Prepared a validated corrective plan with {} safe changes below.",
                                p.changes.len()
                            ));
                        } else {
                            lines.push("All safe in-game levers are already at their floor; check the advisories below (TDP / mods).".into());
                        }
                    }
                }
            }

            ChatMessage {
                role: "assistant".into(),
                text: lines.join("\n"),
                source: source.into(),
                proposal: plan,
                cited_keys: cited,
                verified: true,
                timestamp: now,
            }
        }
        LlmToolCall::CompareProfiles { left, right } => {
            let undo_stack = load_undo_stack(base);
            let cmp = compare_profiles(&CompareInput {
                hw,
                system_ram_bytes,
                observed_budget_mb,
                observed_vram_peak_mb: peak_mb,
                config,
                active_values: values,
                runtime_caps: caps,
                sessions,
                audit_log: recent_audit,
                undo_stack: &undo_stack,
                left_profile: (!left.trim().is_empty()).then_some(left.trim()),
                right_profile: (!right.trim().is_empty()).then_some(right.trim()),
            });
            let cited: Vec<String> = cmp.diffs.iter().map(|d| d.key.clone()).collect();
            let mut lines: Vec<String> = Vec::new();
            if ar {
                lines.push(format!(
                    "مقارنة البروفايلات: «{}» مقابل «{}» ({} فروقات فعلية · {} إعداد مشترك):",
                    cmp.left_profile,
                    cmp.right_profile,
                    cmp.diffs.len(),
                    cmp.identical_count
                ));
                if let (Some(lt), Some(rt)) = (&cmp.left_telemetry, &cmp.right_telemetry) {
                    let lf = lt.p50_fps.or(lt.avg_fps).map_or("—".into(), |v| format!("{v:.1} FPS"));
                    let rf = rt.p50_fps.or(rt.avg_fps).map_or("—".into(), |v| format!("{v:.1} FPS"));
                    let ll = lt.p1_low_fps.map_or("—".into(), |v| format!("{v:.1}"));
                    let rl = rt.p1_low_fps.map_or("—".into(), |v| format!("{v:.1}"));
                    lines.push(format!(
                        "• نتائج اللعب المسجلة: {} ({} · 1% Low {}) مقابل {} ({} · 1% Low {})",
                        cmp.left_profile, lf, ll, cmp.right_profile, rf, rl
                    ));
                }
                lines.push(format!(
                    "• تقدير VRAM: {} ({:.1} GB) مقابل {} ({:.1} GB)",
                    cmp.left_profile,
                    cmp.left_vram.estimated_gb,
                    cmp.right_profile,
                    cmp.right_vram.estimated_gb
                ));
                for d in cmp.diffs.iter().take(8) {
                    lines.push(format!(
                        "  - {} (`{}`): {} ⇄ {} — {}",
                        d.label, d.key, d.left_value, d.right_value, d.note_ar
                    ));
                }
                lines.push(format!("• الخلاصة: {}", cmp.verdict_ar));
            } else {
                lines.push(format!(
                    "Profile Comparison: \"{}\" vs \"{}\" ({} diff(s) · {} shared):",
                    cmp.left_profile,
                    cmp.right_profile,
                    cmp.diffs.len(),
                    cmp.identical_count
                ));
                if let (Some(lt), Some(rt)) = (&cmp.left_telemetry, &cmp.right_telemetry) {
                    let lf = lt.p50_fps.or(lt.avg_fps).map_or("—".into(), |v| format!("{v:.1} FPS"));
                    let rf = rt.p50_fps.or(rt.avg_fps).map_or("—".into(), |v| format!("{v:.1} FPS"));
                    let ll = lt.p1_low_fps.map_or("—".into(), |v| format!("{v:.1}"));
                    let rl = rt.p1_low_fps.map_or("—".into(), |v| format!("{v:.1}"));
                    lines.push(format!(
                        "• Recorded gameplay: {} ({} · 1% Low {}) vs {} ({} · 1% Low {})",
                        cmp.left_profile, lf, ll, cmp.right_profile, rf, rl
                    ));
                }
                lines.push(format!(
                    "• Estimated VRAM: {} ({:.1} GB) vs {} ({:.1} GB)",
                    cmp.left_profile,
                    cmp.left_vram.estimated_gb,
                    cmp.right_profile,
                    cmp.right_vram.estimated_gb
                ));
                for d in cmp.diffs.iter().take(8) {
                    lines.push(format!(
                        "  - {} (`{}`): {} ⇄ {} — {}",
                        d.label, d.key, d.left_value, d.right_value, d.note_en
                    ));
                }
                lines.push(format!("• Verdict: {}", cmp.verdict_en));
            }
            ChatMessage {
                role: "assistant".into(),
                text: lines.join("\n"),
                source: source.into(),
                proposal: cmp.hybrid_plan,
                cited_keys: cited,
                verified: true,
                timestamp: now,
            }
        }
        LlmToolCall::ExplainMod { mod_id } => {
            let catalog = crate::mods::catalog::list_catalog(base, config);
            let total_mods = catalog.items.len();
            let needle = mod_id.trim().to_ascii_lowercase();
            let item = catalog.items.iter().find(|i| {
                i.id.eq_ignore_ascii_case(&needle)
                    || i.name.to_ascii_lowercase().contains(&needle)
                    || i.repo.to_ascii_lowercase().contains(&needle)
            });
            let text = if let Some(m) = item {
                if ar {
                    let status = if m.installed {
                        format!(
                            "مثبّت{}",
                            m.installed_version
                                .as_deref()
                                .map_or(String::new(), |v| format!(" ({v})"))
                        )
                    } else {
                        "غير مثبّت (متاح في تبويب المودات ← كتالوج المودات)".into()
                    };
                    let req = if m.requires.is_empty() {
                        "لا يوجد (مستقل)".into()
                    } else {
                        m.requires.join(" + ")
                    };
                    let conf = if m.conflicts_with.is_empty() {
                        "لا يوجد تعارض معروف".into()
                    } else {
                        m.conflicts_with.join(", ")
                    };
                    let inc = m
                        .includes_ar
                        .iter()
                        .map(|s| format!("  - {s}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    format!(
                        "• {} ({}) — الحالة: {}\n{}\n• ماذا يحتوي:\n{}\n• ملاحظات: {}\n• الاختصارات: {} · المتطلبات: {} · التعارضات: {} · الحجم: {} · أثر الأداء: {}\n• الرابط الموثّق: {}",
                        m.name,
                        m.latest_known_tag,
                        status,
                        m.details_ar,
                        inc,
                        m.notes_ar,
                        m.hotkeys,
                        req,
                        conf,
                        m.approx_size,
                        m.perf_impact,
                        m.homepage_url
                    )
                } else {
                    let status = if m.installed {
                        format!(
                            "Installed{}",
                            m.installed_version
                                .as_deref()
                                .map_or(String::new(), |v| format!(" ({v})"))
                        )
                    } else {
                        "Not installed (available in Mods → Mods Catalog)".into()
                    };
                    let req = if m.requires.is_empty() {
                        "None (standalone)".into()
                    } else {
                        m.requires.join(" + ")
                    };
                    let conf = if m.conflicts_with.is_empty() {
                        "None known".into()
                    } else {
                        m.conflicts_with.join(", ")
                    };
                    let inc = m
                        .includes_en
                        .iter()
                        .map(|s| format!("  - {s}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    format!(
                        "• {} ({}) — Status: {}\n{}\n• What's included:\n{}\n• Notes: {}\n• Hotkeys: {} · Requires: {} · Conflicts: {} · Size: {} · Perf impact: {}\n• Verified link: {}",
                        m.name,
                        m.latest_known_tag,
                        status,
                        m.details_en,
                        inc,
                        m.notes_en,
                        m.hotkeys,
                        req,
                        conf,
                        m.approx_size,
                        m.perf_impact,
                        m.homepage_url
                    )
                }
            } else if ar {
                format!(
                    "لم أجد موداً باسم «{mod_id}» في كتالوج Black Wall الموثّق ({total_mods} موداً). افتح تبويب المودات ← كتالوج المودات لتصفّح الكل."
                )
            } else {
                format!(
                    "No curated mod matching '{mod_id}' was found in Black Wall's {total_mods}-mod catalog. Open Mods → Mods Catalog to inspect all verified mods."
                )
            };
            ChatMessage {
                role: "assistant".into(),
                text,
                source: source.into(),
                proposal: None,
                cited_keys: vec![],
                verified: true,
                timestamp: now,
            }
        }
        LlmToolCall::CheckModConflicts => {
            let catalog = crate::mods::catalog::list_catalog(base, config);
            let total_mods = catalog.items.len();
            let installed: Vec<_> = catalog.items.iter().filter(|i| i.installed).collect();
            let missing_deps: Vec<_> = installed
                .iter()
                .filter(|i| !i.missing_requirements.is_empty())
                .collect();
            let conflicts: Vec<_> = installed
                .iter()
                .filter(|i| !i.active_conflicts.is_empty())
                .collect();

            let mut lines = Vec::new();
            if ar {
                lines.push(format!(
                    "فحص المودات والكتالوج الموثّق ({total_mods} موداً في v1.4.2): {} مثبّتة · VISE: {} · ViceHook: {}",
                    installed.len(),
                    if catalog.vise_installed {
                        if catalog.vise_enabled { "مثبّت ومفعّل" } else { "مثبّت ومتوقف" }
                    } else {
                        "غير مثبّت"
                    },
                    if catalog.vicehook_installed { "مثبّت" } else { "غير مثبّت" }
                ));
                if !missing_deps.is_empty() {
                    for m in &missing_deps {
                        lines.push(format!(
                            "• نقص متطلب: {} يحتاج تثبيت: {}",
                            m.name,
                            m.missing_requirements.join(", ")
                        ));
                    }
                }
                if !conflicts.is_empty() {
                    for m in &conflicts {
                        lines.push(format!(
                            "• تعارض محتمل: {} قد يتعارض مع: {}",
                            m.name,
                            m.active_conflicts.join(", ")
                        ));
                    }
                }
                if missing_deps.is_empty() && conflicts.is_empty() {
                    lines.push("• النتيجة: لا توجد تعارضات أو متطلبات ناقصة بين المودات المثبّتة حالياً!".into());
                }
                lines.push(format!(
                    "• يمكنك استعراض وتثبيت جميع المودات الـ {total_mods} أو VISE 1.2.1 بأمان من تبويب المودات ← كتالوج المودات."
                ));
            } else {
                lines.push(format!(
                    "Curated Mods & Conflict Check ({total_mods} catalog mods in v1.4.2): {} installed · VISE: {} · ViceHook: {}",
                    installed.len(),
                    if catalog.vise_installed {
                        if catalog.vise_enabled { "installed & enabled" } else { "installed & disabled" }
                    } else {
                        "not installed"
                    },
                    if catalog.vicehook_installed { "installed" } else { "not installed" }
                ));
                if !missing_deps.is_empty() {
                    for m in &missing_deps {
                        lines.push(format!(
                            "• Missing requirement: {} requires: {}",
                            m.name,
                            m.missing_requirements.join(", ")
                        ));
                    }
                }
                if !conflicts.is_empty() {
                    for m in &conflicts {
                        lines.push(format!(
                            "• Potential conflict: {} conflicts with: {}",
                            m.name,
                            m.active_conflicts.join(", ")
                        ));
                    }
                }
                if missing_deps.is_empty() && conflicts.is_empty() {
                    lines.push("• Result: Zero conflicts or missing loader requirements detected across installed mods!".into());
                }
                lines.push(format!(
                    "• Browse and install any of the {total_mods} verified mods or VISE 1.2.1 safely in Mods → Mods Catalog."
                ));
            }
            ChatMessage {
                role: "assistant".into(),
                text: lines.join("\n"),
                source: source.into(),
                proposal: None,
                cited_keys: vec![],
                verified: true,
                timestamp: now,
            }
        }
        LlmToolCall::ProposePlan { goal, explanation } => {
            let parsed_goal = match goal.as_str() {
                "max-smoothness" | "max_smoothness" | "fps" => Goal::MaxSmoothness,
                "visual-quality" | "visual_quality" | "quality" => Goal::VisualQuality,
                "handheld" | "battery" => Goal::Handheld,
                "balanced" => Goal::Balanced,
                _ => profile.recommended_goal,
            };
            match run_engine(parsed_goal, true) {
                Ok(plan) => {
                    let cited: Vec<String> = plan.changes.iter().map(|c| c.key.clone()).collect();
                    let base_text = if plan.changes.is_empty() && !findings.is_empty() {
                        if ar {
                            format!(
                                "جميع الإعدادات الآمنة لوضع «{}» وصلت بالفعل لأخف حد موصى به على {}. راجع التنبيهات والإرشادات أدناه (وضع الطاقة TDP / المودات).",
                                plan.goal_label_ar, profile.gpu_name
                            )
                        } else {
                            format!(
                                "All safe in-game settings for '{}' are already at their recommended performance floor on {}. Review the advisories below (TDP / mods).",
                                plan.goal_label_en, profile.gpu_name
                            )
                        }
                    } else if plan.changes.is_empty() {
                        if ar {
                            format!(
                                "إعداداتك الحالية مطابقة بالفعل لأفضل خطة لوضع «{}» على {} (VRAM: {:.2} / {:.2} GB).",
                                plan.goal_label_ar,
                                profile.gpu_name,
                                plan.fit.after_gb,
                                plan.fit.budget_gb
                            )
                        } else {
                            format!(
                                "Your current settings already match the optimal '{}' plan for {} (VRAM: {:.2} / {:.2} GB).",
                                plan.goal_label_en,
                                profile.gpu_name,
                                plan.fit.after_gb,
                                plan.fit.budget_gb
                            )
                        }
                    } else if ar {
                        format!(
                            "جهّزت خطة «{}» الموثّقة لجهازك ({}) بـ {} تغييرات آمنة (VRAM: {:.2} ← {:.2} GB من أصل {:.2} GB). يمكنك مراجعة كل عنصر وتفعيله فردياً أو تطبيقه كبروفايل AI Tuned أدناه.",
                            plan.goal_label_ar,
                            profile.form_factor_ar,
                            plan.changes.len(),
                            plan.fit.before_gb,
                            plan.fit.after_gb,
                            plan.fit.budget_gb
                        )
                    } else {
                        format!(
                            "Prepared a validated '{}' plan for your {} with {} safe changes (VRAM: {:.2} → {:.2} GB of {:.2} GB). Review each item individually or apply as 'AI Tuned' below.",
                            plan.goal_label_en,
                            profile.form_factor_en,
                            plan.changes.len(),
                            plan.fit.before_gb,
                            plan.fit.after_gb,
                            plan.fit.budget_gb
                        )
                    };
                    let text = if !explanation.trim().is_empty()
                        && verify_claims(&explanation, &cited, latest_session)
                    {
                        format!("{explanation}\n\n{base_text}")
                    } else {
                        base_text
                    };
                    ChatMessage {
                        role: "assistant".into(),
                        text,
                        source: source.into(),
                        proposal: Some(plan),
                        cited_keys: cited,
                        verified: true,
                        timestamp: now,
                    }
                }
                Err(err) => ChatMessage {
                    role: "assistant".into(),
                    text: if ar {
                        format!("تعذّر توليد خطة تتجاوز فحص الأمان: {err}")
                    } else {
                        format!("Could not produce a plan passing strict validation: {err}")
                    },
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![],
                    verified: true,
                    timestamp: now,
                },
            }
        }
        LlmToolCall::ExplainSetting { key } => {
            if let Some(card) = kb.card(&key) {
                let text = if ar {
                    format!(
                        "• {} (`{}`)\n{}\nمتى تعدّله: {}\nالتأثير: FPS {:+} · VRAM {:+} · CPU {:+} · الجودة {:+}",
                        card.label,
                        card.key,
                        card.summary_ar,
                        card.when_to_change_ar,
                        card.effects.fps,
                        card.effects.vram,
                        card.effects.cpu,
                        card.effects.quality
                    )
                } else {
                    format!(
                        "• {} (`{}`)\n{}\nWhen to change: {}\nImpact: FPS {:+} · VRAM {:+} · CPU {:+} · Quality {:+}",
                        card.label,
                        card.key,
                        card.summary_en,
                        card.when_to_change_en,
                        card.effects.fps,
                        card.effects.vram,
                        card.effects.cpu,
                        card.effects.quality
                    )
                };
                ChatMessage {
                    role: "assistant".into(),
                    text,
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![card.key.clone()],
                    verified: true,
                    timestamp: now,
                }
            } else {
                ChatMessage {
                    role: "assistant".into(),
                    text: if ar {
                        format!("لا أملك بطاقة معرفة مؤكدة للإعداد '{key}'.")
                    } else {
                        format!(
                            "I do not have a verified Knowledge Base card for setting '{key}'."
                        )
                    },
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![],
                    verified: true,
                    timestamp: now,
                }
            }
        }
        LlmToolCall::ExplainFinding { finding_id } => {
            if let Some(found) = findings.iter().find(|f| {
                f.id == finding_id
                    || (finding_id == "heavy_mod" && f.id == "heavy_mod_startup")
            }) {
                let text = if ar {
                    format!("• {}\n{}", found.title_ar, found.detail_ar)
                } else {
                    format!("• {}\n{}", found.title_en, found.detail_en)
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text,
                    source: source.into(),
                    proposal: None,
                    cited_keys: found.related_settings.clone(),
                    verified: true,
                    timestamp: now,
                };
            }
            if let Some(cat) = ISSUE_CATALOG.iter().find(|i| i.id == finding_id) {
                let text = if ar {
                    format!(
                        "• {}\nالسبب: {}\nالحل: {}",
                        cat.title_ar, cat.cause_ar, cat.guidance_ar
                    )
                } else {
                    format!(
                        "• {}\nCause: {}\nGuidance: {}",
                        cat.title_en, cat.cause_en, cat.guidance_en
                    )
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text,
                    source: source.into(),
                    proposal: None,
                    cited_keys: cat.related_settings.iter().map(|s| (*s).into()).collect(),
                    verified: true,
                    timestamp: now,
                };
            }
            ChatMessage {
                role: "assistant".into(),
                text: if ar {
                    "لم تُسجَّل هذه المشكلة في الجلسات الأخيرة.".into()
                } else {
                    "No verified record of that issue was found in recent sessions.".into()
                },
                source: source.into(),
                proposal: None,
                cited_keys: vec![],
                verified: true,
                timestamp: now,
            }
        }
        LlmToolCall::Answer { text, cited_keys } => {
            if text == "__V15_BACKGROUND_CLEANER__" {
                let scan = crate::background_cleaner::scan_background_apps(
                    &config.launch.background_cleaner_exclusions,
                    &crate::background_cleaner::CleanerState::default(),
                );
                let reply = if ar {
                    format!(
                        "ميزة «منظّف تطبيقات الخلفية» (v1.5.0) اختيارية وآمنة 100% وموصى بها بشدة للأجهزة الضعيفة أو ذات 16 GB RAM:\n\
                         • الرام الحر حالياً: {} MB (الموصى به قبل اللعب >= {} MB لمنع خنق عمال الشيدرز).\n\
                         • التطبيقات الثقيلة المرصودة بالخلفية الآن: {} تطبيق(ات) يمكنها تحرير ~{} MB RAM.\n\
                         • يمكنك تفعيل `backgroundCleaner` مباشرة من بطاقة «تسريع الشيدر وتنظيف الخلفية» داخل نافذة المساعد هذه أو من الإعدادات، مع اختيار وضع التأكيد قبل اللعب (`confirm`) أو التنظيف التلقائي الصامت (`auto`). النظام والتعريفات والكنترولر محمية بالكامل.",
                        scan.ram.avail_phys_mb,
                        scan.ram.recommended_min_mb,
                        scan.apps.len(),
                        scan.total_recoverable_mb
                    )
                } else {
                    format!(
                        "Black Wall v1.5.0's opt-in Background App Cleaner (Game Boost) is strongly recommended for <= 16 GB RAM & handheld PCs:\n\
                         • Current free RAM: {} MB (recommended before Play: >= {} MB to keep full pipeline worker threads).\n\
                         • Detected heavy background apps right now: {} app(s) (~{} MB recoverable).\n\
                         • Toggle `backgroundCleaner` directly from the Shader & RAM Boost card inside this Assistant window (or Settings), choosing either a 1-click preview popup (`confirm`) or silent boost (`auto`). Windows, GPU drivers, audio, and controller utilities are strictly protected.",
                        scan.ram.avail_phys_mb,
                        scan.ram.recommended_min_mb,
                        scan.apps.len(),
                        scan.total_recoverable_mb
                    )
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text: reply,
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec!["backgroundCleaner".into(), "backgroundCleanerMode".into()],
                    verified: true,
                    timestamp: now,
                };
            }
            if text == "__V15_SHADER_SPEEDUP__" {
                let ram = crate::background_cleaner::ram_headroom();
                let warm = crate::process::prewarm::cache_looks_warm(&config.paths.cache_dir);
                let reply = if ar {
                    format!(
                        "تحسينات تسريع الشيدرز والـ Pipelines في v1.5.0 (صفر تأثير على الجودة والكاش):\n\
                         1. حالة كاش الشيدرز: {} · الرام الحر الآن: {} MB.\n\
                         2. وضع تحضير الشيدرز الحالي (`prepareMode`): `{}` — يُنصح بـ `balanced` (أسرع 3–5×) وتشغيل «تحضير الشيدرز» مرة واحدة في أول تشغيل أو تفعيل التسخين الخلفي الصامت (`backgroundPreWarm`).\n\
                         3. وضع الإقلاع السريع (`preloadNoDepthMode`): `{}` — اضبطه على `drawn` للأجهزة محدودة الرام.\n\
                         4. استثناء مجلد الكاش في Windows Defender من «النظام ← فحص الجهاز» يسرّع قراءة ~7,700 ملف كاش عند كل إقلاع بنسبة ~15–35%.\n\
                         5. فعّل `backgroundCleaner` من نافذة المساعد إذا كان الرام الحر أقل من 4,500 MB لمنع هبوط عمال التحميل إلى خيط واحد.",
                        if warm { "دافئ وجاهز" } else { "بارد (يُنصح بتحضير الشيدرز لأول مرة)" },
                        ram.avail_phys_mb,
                        config.launch.prepare_mode,
                        config.launch.preload_no_depth_mode
                    )
                } else {
                    format!(
                        "Black Wall v1.5.0 Safe Shader & Pipeline Speedups (zero quality or cache changes):\n\
                         1. Shader cache status: {} · Live free RAM: {} MB.\n\
                         2. Prepare mode (`prepareMode`): `{}` — use `balanced` (3–5x faster) and run Prepare Shaders once on first setup, or enable Silent Background Pre-Warm (`backgroundPreWarm`).\n\
                         3. Quick Launch (`preloadNoDepthMode`): `{}` — set to `drawn` on <= 16 GB RAM PCs.\n\
                         4. Add the opt-in Windows Defender cache folder exclusion in System → PC Setup for ~15–35% faster daily pipeline startup.\n\
                         5. Enable `backgroundCleaner` right inside this Assistant window when free RAM is below 4,500 MB so pipeline workers never throttle to 1 thread.",
                        if warm { "Warm & ready" } else { "Cold (first-time Prepare Shaders recommended)" },
                        ram.avail_phys_mb,
                        config.launch.prepare_mode,
                        config.launch.preload_no_depth_mode
                    )
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text: reply,
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![
                        "prepareMode".into(),
                        "backgroundPreWarm".into(),
                        "preloadNoDepthMode".into(),
                        "backgroundCleaner".into(),
                    ],
                    verified: true,
                    timestamp: now,
                };
            }
            if text == "__V16_VISION__" {
                let vision_on = values.get("vision_enabled").is_some_and(|v| v == "on");
                let preset = values
                    .get("vision_preset")
                    .map(String::as_str)
                    .unwrap_or("vivid_clear");
                let ultra_on = values.get("vision_ultra_enabled").is_some_and(|v| v == "on");
                let ultra_preset = values
                    .get("vision_ultra_preset")
                    .map(String::as_str)
                    .unwrap_or("paradise_crystal");
                let upscaler = values
                    .get("upscaler")
                    .map(String::as_str)
                    .unwrap_or("auto");
                let reply = if ar {
                    format!(
                        "محركا Black Wall Vision وBlack Wall Vision ULTRA (ميزة حصرية مدمجة بـ D3D12 · فرق 0 بايت في الشيدرز · القوائم والـ HUD محمية 100%):\n\
                         • الطبقة 1 — Black Wall Vision (< 0.35 ms، تأثير ~0.0 FPS): {} (البروفايل: `{preset}` · تقنية رفع الدقة: `{upscaler}`).\n\
                         • الطبقة 2 — ✦✦ Black Wall Vision ULTRA (~0.4 ms · نقاء سينمائي طبيعي): {} (البروفايل: `{ultra_preset}`) — وضوح عدسة ذكي يهدّئ قرمشة العشب، إزالة ضباب نهارية فقط ورؤية ليلية صافية بلا سحق للسواد، ألوان طيفية نظيفة لـ 6 نطاقات (مياه تايلاند الفيروزية + حماية بشرة 90%) وتوهّج بصري ناعم، مع خيار «تخفيف تقطيع الليل» (`lighting_quality ← low`) اختيارياً بجانبها.\n\
                         • البروفايلات الأربعة لـ ULTRA: جزر تايلاند الكريستالية (`paradise_crystal`) · فيلم سينمائي IMAX (`cinema_imax`) · واقعية قصوى (`hyper_photoreal`) · ليونيدا الليلية (`vice_nightlife`).\n\
                         • مفتاحان مستقلان ON/OFF في الإعدادات ← الرسومات وحياً داخل اللعبة عبر F10، مع مقارنة شاشة منقسمة بثلاثة أوضاع: إيقاف · الأصل | النشط · أو مقارنة مباشرة بين Vision | ULTRA!",
                        if vision_on { "مفعّل (ON)" } else { "متوقف (OFF)" },
                        if ultra_on { "مفعّل (ON)" } else { "متوقف (OFF)" },
                    )
                } else {
                    format!(
                        "Black Wall Vision & Black Wall Vision ULTRA (Exclusive Native D3D12 Engines · 0-byte shader diff · HUD 100% untouched):\n\
                         • Tier 1 — Black Wall Vision (< 0.35 ms, ~0.0 FPS impact): {} (preset: `{preset}` · upscaler: `{upscaler}`).\n\
                         • Tier 2 — ✦✦ Black Wall Vision ULTRA (~0.4 ms · Natural Cinema Mastery): {} (preset: `{ultra_preset}`) — variance-aware 9-tap lens clarity (zero phone-HDR grass crunch), daylight-only dehaze with zero night black-crush, 6-band clean spectral color (tropical Thailand turquoise water + 90% skin lock) & subtle optical bloom, plus an opt-in Night Stutter Relief (`lighting_quality → low`) toggle right beside it.\n\
                         • 4 Flagship ULTRA Presets: Paradise Crystal (`paradise_crystal`) · Cinema IMAX (`cinema_imax`) · Hyper Photoreal (`hyper_photoreal`) · Vice Nightlife (`vice_nightlife`).\n\
                         • Two independent ON/OFF switches in Settings → Graphics AND live inside gameplay via F10, plus 3-mode Live Split-Screen: Off · Original | Active · or Vision | ULTRA side by side!",
                        if vision_on { "ON" } else { "OFF" },
                        if ultra_on { "ON" } else { "OFF" },
                    )
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text: reply,
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![
                        "vision_enabled".into(),
                        "vision_preset".into(),
                        "vision_ultra_enabled".into(),
                        "vision_ultra_preset".into(),
                        "vision_split".into(),
                    ],
                    verified: true,
                    timestamp: now,
                };
            }
            if text == "__V15_MOD_HOTKEYS__" {
                let hotkeys = crate::mods::hotkeys::list_mod_hotkeys(config);
                let conflicts: usize = hotkeys.iter().map(|h| h.conflicts.len()).sum();
                let editable: usize = hotkeys.iter().filter(|h| h.editable).count();
                let reply = if ar {
                    format!(
                        "محرّر أزرار المودات في v1.5.0 (تبويب المودات ← المثبّتة):\n\
                         • المودات القابلة لتعديل الأزرار مباشرة من اللانشر: {editable} (مثل Kerosene الكيبورد + اختصارات الكنترولر وViceHook).\n\
                         • تعارضات المفاتيح المكتشفة حالياً: {conflicts}.\n\
                         • افتح زر «الأزرار» بجانب أي مود لاختيار مفتاح مختلف وتجنب التعارض مع المودات الأخرى أو أزرار Black Wall (F5–F10)."
                    )
                } else {
                    format!(
                        "v1.5.0 In-Launcher Mod Hotkey Configurator (Mods → Installed):\n\
                         • Editable config-backed mods detected: {editable} (including Kerosene keyboard + gamepad combos & ViceHook).\n\
                         • Active keybind conflicts detected right now: {conflicts}.\n\
                         • Click 'Hotkeys' next to any installed mod to pick non-conflicting keys and avoid Black Wall's reserved F5–F10 keys."
                    )
                };
                return ChatMessage {
                    role: "assistant".into(),
                    text: reply,
                    source: source.into(),
                    proposal: None,
                    cited_keys: vec![],
                    verified: true,
                    timestamp: now,
                };
            }

            let safe_keys: Vec<String> = cited_keys
                .into_iter()
                .filter(|k| kb.card(k).is_some())
                .collect();
            let verified_ok = verify_claims(&text, &safe_keys, latest_session);
            let final_text = if verified_ok && !text.trim().is_empty() {
                text
            } else if ar {
                format!(
                    "جهازك المكتشف: {} ({} · {:.1} GB VRAM · {}×{}). أستطيع تحليل آخر جلسة لعب، أو تشخيص التقطيع، أو توليد خطة لأي من الأهداف الأربعة (محمول / متوازن / أقصى سلاسة / جودة)، أو شرح أي إعداد من الـ 262 إعداداً في Black Wall بدقة موثّقة.",
                    profile.gpu_name,
                    profile.form_factor_ar,
                    profile.vram_gb,
                    profile.display_width,
                    profile.display_height
                )
            } else {
                format!(
                    "Detected PC: {} ({} · {:.1} GB VRAM · {}×{}). I can summarize your latest gameplay session, diagnose stutter, generate a validated optimization plan (Handheld / Balanced / Max Smoothness / Visual Quality), or explain any of Black Wall's 262 settings.",
                    profile.gpu_name,
                    profile.form_factor_en,
                    profile.vram_gb,
                    profile.display_width,
                    profile.display_height
                )
            };
            ChatMessage {
                role: "assistant".into(),
                text: final_text,
                source: source.into(),
                proposal: None,
                cited_keys: safe_keys,
                verified: true,
                timestamp: now,
            }
        }
    }
}

/// Claim Verifier (Hallucination Firewall): verifies that every backticked setting
/// key or `.asi`/`.dll` mod name mentioned in LLM text actually exists in the KB
/// or recorded session findings. Returns `false` if any hallucinated identifier appears.
pub fn verify_claims(text: &str, allowed_keys: &[String], session: Option<&SessionRecord>) -> bool {
    let kb = knowledge_base();
    static RE_TICK: OnceLock<Regex> = OnceLock::new();
    let re_tick = RE_TICK.get_or_init(|| Regex::new(r"`([a-z][a-z0-9_]{2,40})`").unwrap());
    for cap in re_tick.captures_iter(text) {
        let key = &cap[1];
        if kb.card(key).is_none() && !allowed_keys.iter().any(|k| k == key) {
            return false;
        }
    }

    static RE_MOD: OnceLock<Regex> = OnceLock::new();
    let re_mod =
        RE_MOD.get_or_init(|| Regex::new(r"\b([A-Za-z0-9_.\-]+\.(?:asi|dll))\b").unwrap());
    for cap in re_mod.captures_iter(text) {
        let m = &cap[1];
        let known_mod = session.is_some_and(|s| {
            s.findings
                .iter()
                .any(|f| f.mod_name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(m)))
        });
        let in_catalog = crate::mods::catalog::catalog_specs()
            .iter()
            .any(|s| s.detect_files.iter().any(|f| f.eq_ignore_ascii_case(m)));
        if !known_mod
            && !in_catalog
            && !matches!(
                m.to_ascii_lowercase().as_str(),
                "vicehook.dll" | "sdl3.dll" | "vise_core.dll" | "xinput1_4.dll" | "libxess_fg.dll" | "libxell.dll"
            )
        {
            return false;
        }
    }
    true
}

fn deterministic_intent_route(
    query: &str,
    profile: &DeviceProfile,
    _session: Option<&SessionRecord>,
) -> LlmToolCall {
    let q = query.trim().to_ascii_lowercase();
    let kb = knowledge_base();

    // 1. Direct setting key match
    for word in q.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if word.len() >= 3 && kb.card(word).is_some() {
            return LlmToolCall::ExplainSetting { key: word.into() };
        }
    }

    // 1.5 Profile comparison intent (MUST precede generic "أفضل" / "best"!)
    if q.contains("قارن")
        || q.contains("مقارن")
        || q.contains("فروق")
        || q.contains("الفرق بين")
        || q.contains("بروفايل")
        || q.contains("compare")
        || q.contains("my profile")
        || q.contains("profile diff")
        || q.contains(" vs ")
    {
        return LlmToolCall::CompareProfiles {
            left: String::new(),
            right: String::new(),
        };
    }

    // 2. Session report / summary (MUST precede generic "حلل" / "analyze"!)
    if q.contains("آخر جلسة")
        || q.contains("اخر جلسة")
        || q.contains("الجلسة الأخيرة")
        || q.contains("الجلسة الاخيرة")
        || q.contains("تقرير")
        || q.contains("ملخص الجلسة")
        || q.contains("last session")
        || q.contains("latest session")
        || q.contains("recent session")
        || q.contains("session report")
        || q.contains("session summary")
    {
        return LlmToolCall::SummarizeSession;
    }

    // 2.6 v1.6.0 Black Wall Vision, Vision ULTRA & AMD Clarity (XeSS vs FSR) Intent
    if q.contains("vision")
        || q.contains("فيجن")
        || q.contains("ultra")
        || q.contains("الترا")
        || q.contains("ألترا")
        || q.contains("تايلند")
        || q.contains("تايلاند")
        || q.contains("paradise")
        || q.contains("imax")
        || q.contains("photoreal")
        || q.contains("nightlife")
        || q.contains("الوان")
        || q.contains("ألوان")
        || q.contains("فريش")
        || q.contains("بهتان")
        || q.contains("ضباب")
        || q.contains("vivid")
        || q.contains("dehaze")
        || q.contains("vibrance")
        || q.contains("split screen")
        || q.contains("split-screen")
        || q.contains("شاشة منقسمة")
        || q.contains("بديل dlss")
        || q.contains("xess")
    {
        return LlmToolCall::Answer {
            text: "__V16_VISION__".into(),
            cited_keys: vec![
                "vision_enabled".into(),
                "vision_preset".into(),
                "vision_ultra_enabled".into(),
                "vision_ultra_preset".into(),
                "vision_split".into(),
            ],
        };
    }

    // 2.5 v1.5.0 Shader/Pipeline Speedup, Background App Cleaner & Mod Hotkeys Intents
    if q.contains("خلفية")
        || q.contains("تطبيقات")
        || q.contains("تنظيف")
        || q.contains("background")
        || q.contains("cleaner")
        || q.contains("game boost")
        || q.contains("boost")
        || q.contains("close apps")
    {
        return LlmToolCall::Answer {
            text: "__V15_BACKGROUND_CLEANER__".into(),
            cited_keys: vec!["backgroundCleaner".into(), "backgroundCleanerMode".into()],
        };
    }
    if q.contains("شيدر")
        || q.contains("بابينق")
        || q.contains("تجهيز")
        || q.contains("تحضير")
        || q.contains("انتظار")
        || q.contains("shader")
        || q.contains("pipeline")
        || q.contains("defender")
        || q.contains("prewarm")
        || q.contains("pre-warm")
        || q.contains("quick launch")
    {
        return LlmToolCall::Answer {
            text: "__V15_SHADER_SPEEDUP__".into(),
            cited_keys: vec![
                "prepareMode".into(),
                "backgroundPreWarm".into(),
                "preloadNoDepthMode".into(),
                "backgroundCleaner".into(),
            ],
        };
    }
    if q.contains("ازرار")
        || q.contains("أزرار")
        || q.contains("مفاتيح")
        || q.contains("hotkey")
        || q.contains("keybind")
    {
        return LlmToolCall::Answer {
            text: "__V15_MOD_HOTKEYS__".into(),
            cited_keys: vec![],
        };
    }

    // 3. Stutter / lag diagnosis -> comprehensive multi-finding breakdown + plan
    if q.contains("stutter")
        || q.contains("تقطيع")
        || q.contains("يتقطع")
        || q.contains("تتقطع")
        || q.contains("لاق")
        || q.contains("lag")
        || q.contains("تهنيق")
    {
        return LlmToolCall::DiagnoseStutter;
    }
    if q.contains("تعارض")
        || q.contains("conflict")
        || q.contains("كتالوج")
        || q.contains("catalog")
        || q.contains("فحص المودات")
        || q.contains("check mod")
        || q.contains("mod list")
    {
        return LlmToolCall::CheckModConflicts;
    }
        // Check if query asks specifically about one of the curated catalog mods
    for spec in crate::mods::catalog::catalog_specs() {
        let id_lc = spec.id.to_ascii_lowercase();
        let name_short = spec.name.split('(').next().unwrap_or(spec.name).trim().to_ascii_lowercase();
        if q.contains(&id_lc) || (name_short.len() >= 4 && q.contains(&name_short)) {
            return LlmToolCall::ExplainMod {
                mod_id: spec.id.to_owned(),
            };
        }
    }
    if q.contains("mod") || q.contains("مود") {
        return LlmToolCall::CheckModConflicts;
    }
    if q.contains("vram") || q.contains("ذاكرة") || q.contains("الرام") || q.contains("ممتلئ") {
        return LlmToolCall::ExplainFinding {
            finding_id: "vram_pressure".into(),
        };
    }
    if q.contains("crash") || q.contains("كرش") || q.contains("انهيار") || q.contains("توقف") {
        return LlmToolCall::ExplainFinding {
            finding_id: "gpu_hang".into(),
        };
    }

    // 4. Goal optimization requests
    if q.contains("quality") || q.contains("جودة") || q.contains("صورة") || q.contains("وضح") {
        return LlmToolCall::ProposePlan {
            goal: Goal::VisualQuality.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("handheld")
        || q.contains("بطارية")
        || q.contains("محمول")
        || q.contains("legion")
        || q.contains("حرارة")
    {
        return LlmToolCall::ProposePlan {
            goal: Goal::Handheld.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("fps")
        || q.contains("فريم")
        || q.contains("سلاسة")
        || q.contains("سريع")
        || q.contains("smooth")
    {
        return LlmToolCall::ProposePlan {
            goal: Goal::MaxSmoothness.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("optimi")
        || q.contains("حسن")
        || q.contains("اضبط")
        || q.contains("إعدادات")
        || q.contains("اعدادات")
        || q.contains("حلل")
        || q.contains("حلّل")
        || q.contains("best")
        || q.contains("أفضل")
        || q.contains("افضل")
    {
        return LlmToolCall::ProposePlan {
            goal: profile.recommended_goal.as_str().into(),
            explanation: String::new(),
        };
    }

    // 5. Fuzzy KB card lookup
    if let Some(hit) = kb.search(query, 1).first() {
        return LlmToolCall::ExplainSetting {
            key: hit.key.clone(),
        };
    }

    LlmToolCall::Answer {
        text: String::new(),
        cited_keys: vec![],
    }
}

fn query_sidecar_tool(
    port: u16,
    token: &str,
    profile: &DeviceProfile,
    config: &Config,
    session: Option<&SessionRecord>,
    user_text: &str,
    ar: bool,
) -> Result<LlmToolCall> {
    let kb = knowledge_base();
    let rag_cards: Vec<_> = kb
        .search(user_text, 4)
        .into_iter()
        .map(|c| {
            format!(
                "- {}: {}",
                c.key,
                if ar { &c.summary_ar } else { &c.summary_en }
            )
        })
        .collect();
    let findings_summary: Vec<_> = session
        .map(|s| {
            s.findings
                .iter()
                .map(|f| {
                    format!(
                        "- {}: {}",
                        f.id,
                        if ar { &f.title_ar } else { &f.title_en }
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let profiles_list = list_available_profiles(config).join(", ");
    let live_ram = crate::background_cleaner::ram_headroom();
    let cache_warm = crate::process::prewarm::cache_looks_warm(&config.paths.cache_dir);
    let system = format!(
        "You are Black Wall v1.6.0's offline assistant. Reply ONLY with a JSON tool call matching the schema. \
         NEVER invent setting keys or numbers. Language: {}. \
         Device: {} ({}, {:.1} GB VRAM, {}x{}). \
         Live RAM: {} MB free / {} MB total (low_headroom={}). \
         v1.6.0 Features: backgroundCleaner={} (mode={}), prepareMode={}, preloadNoDepthMode={}, backgroundPreWarm={}, cacheWarm={}. \
         Engine & Safety Capabilities: Black Wall Vision v2 & Black Wall Vision ULTRA v2 (v1.6.0 exclusive dual-tier native D3D12 pre-UI clarity engine: Tier 1 Black Wall Vision <0.35ms ~0.0 FPS cost with 6 presets incl. Vivid Clear / XeSS Crystal Detail / Photoreal Filmic / Vice Neon / AMD FSR Rescue / Custom; Tier 2 Black Wall Vision ULTRA ~0.4ms fast 9-tap natural cinema clarity with variance-aware grass softening, daylight-only dehaze, zero night black-crush, 6-band clean spectral color incl. tropical Thailand turquoise water & 90% skin lock, soft optical bloom, 4 presets: Paradise Crystal / Cinema IMAX / Hyper Photoreal / Vice Nightlife; two independent ON/OFF switches + opt-in Night Stutter Relief lighting_quality->low toggle + live F10 3-mode Split-Screen Off / Original|Active / Vision|ULTRA, SDR+HDR10, 0-byte shader diff, HUD untouched); Thermal Heat-Soak Drift detector (thermal_drift: warns on fan curve/Slow Charging/FSR instead of blindly lowering quality) & Night Draw-Spike detector (night_draw_spike: recommends lighting_quality->low before cutting textures/draw_scale); on AMD GPUs without DLSS, Intel XeSS DP4a delivers cleaner neural edges than FSR 3.1 at ~1.4 FPS cost and equal VRAM; Classic 0-byte shader diff preserved (AMD VODKA core untouched + Series S -1.5 manual_mip_bias auto-cleanup under FSR/DLSS/XeSS + fast-bcpack BC7 + 48 MiB mip pacing); NVIDIA Classic upgrades (Ray Reconstruction >=32 jitter phases, auto Model E from Balanced up & Model F for Performance, profile-aware DXCache tracking); Frame Gen <20 real FPS artifact warning; Background Cleaner permanently protects Windows, GPU drivers, controllers, OneDrive & GoogleDriveFS and only guards user-closed apps; AI features ★ Favorite Baseline anchoring with 🧪 Experimental Trial badges, inline ★ Favorite vs AI comparison, automatic learning from Undo, Restore ★ Favorite, and Dismiss (stops repeating declined trials during healthy runs while active monitoring immediately wakes up for any real VRAM >=92%, crash, or sharp FPS collapse), zero-FPS-cost regression filtering, Wait-for-New-Session anti-cascade guard, and crash-safe Do-No-Harm protection. \
         Guidance: Advise first-time users ONLY when cacheWarm=false to run Prepare Shaders (Balanced) once; if backgroundCleaner=false on <=16 GB / low free RAM PCs recommend enabling it, otherwise recommend closing remaining heavy apps and enabling Windows Defender cache exclusion in System -> PC Setup. \
         Saved Profiles (active: {}): [{}]. \
         Relevant KB:\n{}\nRecent Findings:\n{}",
        if ar { "Arabic" } else { "English" },
        profile.gpu_name,
        profile.form_factor.as_str(),
        profile.vram_gb,
        profile.display_width,
        profile.display_height,
        live_ram.avail_phys_mb,
        live_ram.total_phys_mb,
        live_ram.low_headroom,
        config.launch.background_cleaner,
        config.launch.background_cleaner_mode,
        config.launch.prepare_mode,
        config.launch.preload_no_depth_mode,
        config.launch.background_pre_warm,
        cache_warm,
        config.active_profile,
        profiles_list,
        rag_cards.join("\n"),
        findings_summary.join("\n"),
    );

    let schema = serde_json::json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "enum": ["propose_plan", "explain_setting", "explain_finding", "summarize_session", "diagnose_stutter", "compare_profiles", "explain_mod", "check_mod_conflicts", "answer"] },
            "goal": { "type": "string", "enum": ["max-smoothness", "balanced", "visual-quality", "handheld"] },
            "key": { "type": "string" },
            "finding_id": { "type": "string" },
            "mod_id": { "type": "string" },
            "left": { "type": "string" },
            "right": { "type": "string" },
            "explanation": { "type": "string" },
            "text": { "type": "string" },
            "cited_keys": { "type": "array", "items": { "type": "string" } }
        },
        "required": ["tool"]
    });

    let body = serde_json::json!({
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user_text}
        ],
        "temperature": 0.1,
        "max_tokens": 384,
        "chat_template_kwargs": { "enable_thinking": false },
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "blackwall_tool", "schema": schema }
        }
    });

    let client = Client::builder().timeout(Duration::from_secs(45)).build()?;
    let payload = serde_json::to_vec(&body)?;
    let raw = client
        .post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(payload)
        .send()?
        .error_for_status()?
        .bytes()?;
    let resp: serde_json::Value = serde_json::from_slice(&raw)?;

    let content = resp["choices"][0]["message"]["content"]
        .as_str()
        .context("Missing content in sidecar reply")?
        .trim();
    let trimmed = content
        .strip_prefix("```json")
        .or_else(|| content.strip_prefix("```"))
        .map(|s| s.trim().trim_end_matches("```").trim())
        .unwrap_or(content);
    let parsed: LlmToolCall = serde_json::from_str(trimmed)?;
    Ok(parsed)
}

fn contains_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

fn generate_session_token() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut h = Sha256::new();
    h.update(now.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    format!("{:x}", h.finalize())
}

fn available_os_ram_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: valid sized struct.
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return Some(status.ullAvailPhys);
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::contracts::{Finding, SessionMetrics, Severity};
    use crate::hardware::architecture;
    use zip::write::SimpleFileOptions;

    fn sample_hw() -> Hardware {
        Hardware {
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
        }
    }

    #[test]
    fn claim_verifier_blocks_hallucinated_setting_keys_and_mods() {
        assert!(verify_claims(
            "Try adjusting `upscaler_mode` for better FPS.",
            &["upscaler_mode".into()],
            None
        ));
        assert!(!verify_claims("Enable `fake_turbo_fps_hack` now!", &[], None));
        assert!(!verify_claims(
            "Disable imaginary_mod.asi to fix stutter.",
            &[],
            None
        ));
        assert!(verify_claims("ViceHook.dll is loaded cleanly.", &[], None));
    }

    #[test]
    fn offline_grounded_chat_works_in_arabic_and_english_without_model_download() {
        let tmp = tempfile::tempdir().unwrap();
        let hw = sample_hw();
        let cfg = Config::default();
        let vals = Values::new();
        let gov = SidecarGovernor::default();
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        let reply_ar = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            None,
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "أفضل إعدادات لجهازي المحمول",
            "ar",
        );
        assert!(reply_ar.verified);
        assert!(reply_ar.proposal.is_some());
        assert_eq!(reply_ar.proposal.unwrap().goal, Goal::Handheld);

        let reply_en = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            None,
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "Explain frame_pacing",
            "en",
        );
        assert!(reply_en.verified);
        assert!(reply_en.cited_keys.contains(&"frame_pacing".into()));
    }

    #[test]
    fn session_summary_and_stutter_queries_report_all_findings_and_metrics() {
        let tmp = tempfile::tempdir().unwrap();
        let hw = sample_hw();
        let cfg = Config::default();
        let vals = Values::new();
        let gov = SidecarGovernor::default();
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        let session = SessionRecord {
            id: "s-latest".into(),
            started_at: 1000,
            ended_at: 1600,
            duration_secs: 600,
            live_monitored: true,
            analysis_mode: "live".into(),
            metrics: SessionMetrics {
                avg_fps: Some(21.4),
                p50_fps: Some(21.4),
                p1_low_fps: Some(13.2),
                vram_peak_mb: Some(9800),
                vram_budget_mb: Some(9933),
                ram_pressure_hits: 3,
                min_free_ram_mb: Some(746),
                ..Default::default()
            },
            findings: vec![
                Finding {
                    id: "vram_pressure".into(),
                    severity: Severity::Warn,
                    confidence: 0.96,
                    title_en: "VRAM near limit".into(),
                    title_ar: "VRAM قريب من الحد".into(),
                    detail_en: "Peak VRAM reached 9800 / 9933 MB".into(),
                    detail_ar: "ذروة VRAM وصلت 9800 / 9933 MB".into(),
                    evidence: vec![],
                    related_settings: vec!["texture_detail".into()],
                    mod_name: None,
                    session_id: Some("s-latest".into()),
                },
                Finding {
                    id: "heavy_mod_startup".into(),
                    severity: Severity::Info,
                    confidence: 0.90,
                    title_en: "Mod startup spike".into(),
                    title_ar: "تهيئة مود عند البداية".into(),
                    detail_en: "Kerosene.asi took 46.1 ms during startup".into(),
                    detail_ar: "Kerosene.asi استغرق 46.1 ms عند البداية".into(),
                    evidence: vec![],
                    related_settings: vec![],
                    mod_name: Some("Kerosene.asi".into()),
                    session_id: Some("s-latest".into()),
                },
            ],
            recommended_plan: None,
            dismissed: false,
            active_profile: Some("AI Tuned".into()),
        };

        // Clicking "حلّل آخر جلسة لعب" MUST summarize real metrics + findings (not generic Balanced plan!)
        let summary_ar = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            Some(9800),
            &cfg,
            &vals,
            &[session.clone()],
            &[],
            caps,
            &gov,
            "حلّل آخر جلسة لعب",
            "ar",
        );
        assert!(summary_ar.text.contains("21.4"), "Expected real FPS in summary: {}", summary_ar.text);
        assert!(summary_ar.text.contains("VRAM"), "Expected VRAM in summary: {}", summary_ar.text);
        assert!(summary_ar.text.contains("Kerosene.asi"), "Expected mod finding in summary: {}", summary_ar.text);

        // Stutter query MUST list ALL active findings AND attach a validated plan
        let stutter_ar = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            Some(9800),
            &cfg,
            &vals,
            &[session],
            &[],
            caps,
            &gov,
            "لماذا اللعبة تتقطع؟",
            "ar",
        );
        assert!(stutter_ar.text.contains("VRAM"));
        assert!(stutter_ar.text.contains("Kerosene.asi"));
        assert!(stutter_ar.proposal.is_some(), "Stutter diagnosis must include a validated plan");
    }

    #[test]
    fn gguf_validator_rejects_corrupt_files_and_accepts_magic_header() {
        let tmp = tempfile::tempdir().unwrap();
        let bad = tmp.path().join("bad.gguf");
        fs::write(&bad, vec![0u8; 2_000_000]).unwrap();
        assert!(validate_gguf_file(&bad).is_err());

        let good = tmp.path().join("good.gguf");
        let mut data = vec![0u8; 2_000_000];
        data[..4].copy_from_slice(b"GGUF");
        fs::write(&good, data).unwrap();
        assert!(validate_gguf_file(&good).is_ok());
    }

    #[test]
    fn sidecar_security_checks_allowlist_sha256_and_zip_extraction() {
        assert!(is_allowed_github_url(PINNED_SIDECAR_WIN_URL));
        assert!(parse_valid_sha256_hex(PINNED_SIDECAR_WIN_SHA256).is_some());
        assert!(is_allowed_github_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/llama.zip"
        ));
        assert!(!is_allowed_github_url("http://github.com/ggml-org/llama.cpp"));
        assert!(!is_allowed_github_url("https://evil.example.com/llama.zip"));

        let sha = "a".repeat(64);
        assert_eq!(
            parse_valid_sha256_hex(&format!("sha256:{sha}")),
            Some(sha.clone())
        );
        let sample_html = format!(
            r#"<a href="/ggml-org/llama.cpp/releases/download/b13762/llama-b13762-bin-win-cpu-x64.zip">dl</a><span>sha256:{sha}</span>"#
        );
        let parsed = parse_expanded_assets_html(&sample_html, "-bin-win-cpu-x64.zip").unwrap();
        assert_eq!(parsed.0, "llama-b13762-bin-win-cpu-x64.zip");
        assert_eq!(parsed.2, sha);
        assert!(parse_valid_sha256_hex("not-a-hash").is_none());

        // Test ZIP extraction: valid PE binary + DLL succeeds, zip-slip & non-MZ fail!
        let tmp = tempfile::tempdir().unwrap();
        let exe_name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };

        // 1) Good ZIP (monolithic binary)
        let good_zip = tmp.path().join("good.zip");
        {
            let file = File::create(&good_zip).unwrap();
            let mut z = zip::ZipWriter::new(file);
            z.start_file(format!("build/bin/{exe_name}"), SimpleFileOptions::default()).unwrap();
            let mut bin = vec![0u8; 70 * 1024];
            if cfg!(windows) {
                bin[0] = b'M';
                bin[1] = b'Z';
            } else {
                bin[..4].copy_from_slice(b"\x7fELF");
            }
            z.write_all(&bin).unwrap();
            if cfg!(windows) {
                z.start_file("build/bin/ggml.dll", SimpleFileOptions::default()).unwrap();
                z.write_all(b"MZfake-dll").unwrap();
            }
            z.finish().unwrap();
        }
        let dest = tmp.path().join("runtime");
        let installed = extract_verified_sidecar_zip(&good_zip, &dest).expect("valid sidecar zip");
        assert!(installed.is_file());
        if cfg!(windows) {
            assert!(dest.join("ggml.dll").is_file());
        }

        // 1b) Good thin-stub ZIP (llama.cpp b13762 layout: 10 KB llama-server.exe + llama-server-impl.dll)
        let stub_zip = tmp.path().join("stub.zip");
        {
            let file = File::create(&stub_zip).unwrap();
            let mut z = zip::ZipWriter::new(file);
            z.start_file(exe_name, SimpleFileOptions::default()).unwrap();
            let mut stub = vec![0u8; 10_240];
            if cfg!(windows) {
                stub[0] = b'M';
                stub[1] = b'Z';
            } else {
                stub[..4].copy_from_slice(b"\x7fELF");
            }
            z.write_all(&stub).unwrap();
            let lib_name = if cfg!(windows) { "llama-server-impl.dll" } else { "libllama.so.0" };
            z.start_file(lib_name, SimpleFileOptions::default()).unwrap();
            let mut lib = vec![0u8; 1_100_000];
            if cfg!(windows) {
                lib[0] = b'M';
                lib[1] = b'Z';
            }
            z.write_all(&lib).unwrap();
            z.finish().unwrap();
        }
        let dest_stub = tmp.path().join("runtime-stub");
        assert!(extract_verified_sidecar_zip(&stub_zip, &dest_stub).is_ok());

        // 1c) Bare 10 KB stub WITHOUT sibling runtime libraries must be REJECTED
        let bare_stub_zip = tmp.path().join("bare-stub.zip");
        {
            let file = File::create(&bare_stub_zip).unwrap();
            let mut z = zip::ZipWriter::new(file);
            z.start_file(exe_name, SimpleFileOptions::default()).unwrap();
            let mut stub = vec![0u8; 10_240];
            if cfg!(windows) {
                stub[0] = b'M';
                stub[1] = b'Z';
            } else {
                stub[..4].copy_from_slice(b"\x7fELF");
            }
            z.write_all(&stub).unwrap();
            z.finish().unwrap();
        }
        assert!(extract_verified_sidecar_zip(&bare_stub_zip, &tmp.path().join("r1c")).is_err());

        // 2) Zip-slip traversal rejected
        let slip_zip = tmp.path().join("slip.zip");
        {
            let file = File::create(&slip_zip).unwrap();
            let mut z = zip::ZipWriter::new(file);
            z.start_file("../evil.dll", SimpleFileOptions::default()).unwrap();
            z.write_all(b"boom").unwrap();
            z.finish().unwrap();
        }
        assert!(extract_verified_sidecar_zip(&slip_zip, &tmp.path().join("r2")).is_err());

        // 3) Invalid magic rejected
        let bad_magic_zip = tmp.path().join("badmagic.zip");
        {
            let file = File::create(&bad_magic_zip).unwrap();
            let mut z = zip::ZipWriter::new(file);
            z.start_file(exe_name, SimpleFileOptions::default()).unwrap();
            z.write_all(&vec![0x55u8; 70 * 1024]).unwrap();
            z.finish().unwrap();
        }
        assert!(extract_verified_sidecar_zip(&bad_magic_zip, &tmp.path().join("r3")).is_err());

        // 4) Optional real-archive integration check when BLACKWALL_TEST_SIDECAR_ZIP is provided
        if let Ok(real_zip) = std::env::var("BLACKWALL_TEST_SIDECAR_ZIP") {
            let real_dest = tmp.path().join("real-runtime");
            let exe = extract_verified_sidecar_zip(Path::new(&real_zip), &real_dest)
                .expect("real official llama-server ZIP must extract cleanly");
            let status = Command::new(&exe)
                .current_dir(&real_dest)
                .arg("--version")
                .status()
                .expect("spawn extracted llama-server --version");
            assert!(status.success(), "extracted llama-server --version must exit 0");
        }
    }

    #[test]
    fn chat_routes_arabic_and_english_profile_comparison_to_verified_tool() {
        let tmp = tempfile::tempdir().unwrap();
        let hw = sample_hw();
        let mut cfg = Config::default();
        cfg.active_profile = "AI Tuned".into();
        cfg.profiles.insert(
            "Profile 1".into(),
            crate::config::SettingsProfile {
                launch: cfg.launch.portable(),
                settings: Values::from([
                    ("upscaler_mode".into(), "balanced".into()),
                    ("draw_scale".into(), "50%".into()),
                ]),
            },
        );
        let vals = Values::from([
            ("upscaler_mode".into(), "performance".into()),
            ("draw_scale".into(), "60%".into()),
        ]);
        let gov = SidecarGovernor::default();
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        let reply_ar = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            Some(7300),
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "قارن بين بروفايلي وتعديل الذكاء",
            "ar",
        );
        assert!(reply_ar.verified);
        assert!(reply_ar.text.contains("Profile 1"));
        assert!(reply_ar.text.contains("AI Tuned"));
        assert!(reply_ar.proposal.is_some());

        let reply_en = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            Some(7300),
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "Compare my profile vs AI Tuned",
            "en",
        );
        assert!(reply_en.verified);
        assert!(reply_en.text.contains("Profile Comparison"));
        assert!(reply_en.proposal.is_some());
    }

    #[test]
    fn chat_explains_catalog_mods_and_checks_mod_conflicts_deterministically() {
        let tmp = tempfile::tempdir().unwrap();
        let hw = sample_hw();
        let cfg = Config::default();
        let vals = Values::new();
        let gov = SidecarGovernor::default();
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        let vise_reply = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            8000,
            None,
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "ما هو VISE؟",
            "ar",
        );
        assert!(vise_reply.verified);
        assert!(vise_reply.text.contains("VISE"));
        assert!(vise_reply.text.contains("https://github.com/letilav0/VISE"));

        let conf_reply = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            8000,
            None,
            &cfg,
            &vals,
            &[],
            &[],
            caps,
            &gov,
            "Check mod conflicts & catalog",
            "en",
        );
        assert!(conf_reply.verified);
        assert!(conf_reply.text.contains("49 catalog mods"));
    }
}
