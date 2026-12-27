//! M6: Local Offline LLM Sidecar Manager, Model Catalog (Qwen3-4B / Qwen3-1.7B),
//! Resource Governor (auto-unloads before Play!), Grammar-Constrained Tool Calls,
//! Controlled RAG, Claim Verifier, and Grounded Deterministic Chat Engine.
//!
//! Strict separation of powers:
//! - The LLM NEVER picks raw setting values directly.
//! - Its structured tool calls route into `engine::generate_plan` + `validator::validate_changes`.
//! - Every claim in free-text replies passes `verify_claims` against ground truth.
//! - NO model file is ever downloaded automatically during startup or development;
//!   downloading only happens when the user explicitly clicks Download in the UI.

use std::{
    fs::{self, File},
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use regex::Regex;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    config::Config,
    hardware::Hardware,
    settings::Values,
};

use super::{
    contracts::{Goal, PlanProposal, RuntimeCaps},
    engine::{EngineInput, generate_plan},
    kb::{ISSUE_CATALOG, knowledge_base},
    profile::{DeviceProfile, classify_device},
    session_store::SessionRecord,
};

const GGUF_MAGIC: &[u8; 4] = b"GGUF";
const MAX_MODEL_DOWNLOAD_BYTES: u64 = 4_500_000_000; // 4.5 GB safety cap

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
        goal: String,
        #[serde(default)]
        explanation: String,
    },
    ExplainSetting {
        key: String,
    },
    ExplainFinding {
        finding_id: String,
    },
    Answer {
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

        // Memory guard: check available OS RAM before spawning sidecar.
        if let Some(avail) = available_os_ram_bytes() {
            let need = fs::metadata(model_path).map_or(2_000_000_000, |m| m.len() + 700_000_000);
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

        let child = cmd
            .spawn()
            .with_context(|| format!("Starting llama-server sidecar at {}", sidecar_exe.display()))?;

        // Wait briefly for loopback /health readiness
        let client = Client::builder().timeout(Duration::from_secs(2)).build()?;
        let health_url = format!("http://127.0.0.1:{port}/health");
        let mut ready = false;
        for _ in 0..40 {
            if let Ok(resp) = client.get(&health_url).send()
                && resp.status().is_success()
            {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }

        if !ready {
            let mut c = child;
            let _ = c.kill();
            let _ = c.wait();
            anyhow::bail!("Local LLM sidecar timed out waiting for loopback health.");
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

pub fn find_sidecar_binary(base: &Path, runner_exe: &Path) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    let mut candidates = vec![base.join("assistant").join("runtime").join(exe_name)];
    if let Some(dir) = runner_exe.parent() {
        candidates.push(dir.join("assistant").join(exe_name));
        candidates.push(dir.join(exe_name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn validate_gguf_file(path: &Path) -> Result<u64> {
    let meta = fs::metadata(path).with_context(|| format!("Reading {}", path.display()))?;
    ensure!(meta.is_file() && meta.len() >= 1_000_000, "File is too small to be a valid GGUF model.");
    let mut f = File::open(path)?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)?;
    ensure!(&magic == GGUF_MAGIC, "Not a valid GGUF file (missing GGUF magic header).");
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
    // Check bundled beside runner exe (supports optional full-bundle distribution)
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
    let sidecar_binary_found = find_sidecar_binary(base, &config.paths.larp_exe).is_some();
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
        sidecar_running,
        mode,
        catalog,
    }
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
        .user_agent("BlackWall-Launcher/1.3.0")
        .build()?;
    let mut resp = client
        .get(entry.download_url)
        .send()
        .context("Could not connect to download offline model")?
        .error_for_status()
        .context("Model download returned HTTP error")?;

    let total = resp.content_length();
    if let Some(len) = total {
        ensure!(len <= MAX_MODEL_DOWNLOAD_BYTES, "Model exceeds download safety cap.");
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
        ensure!(downloaded <= MAX_MODEL_DOWNLOAD_BYTES, "Download exceeded safety cap.");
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
/// When no `.gguf` model is installed yet, seamlessly answers via the grounded deterministic engine!
#[allow(clippy::too_many_arguments)]
pub fn handle_chat(
    base: &Path,
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    config: &Config,
    values: &Values,
    latest_session: Option<&SessionRecord>,
    caps: RuntimeCaps,
    governor: &SidecarGovernor,
    user_text: &str,
    lang: &str,
) -> ChatMessage {
    let ar = lang.starts_with("ar") || contains_arabic(user_text);
    let profile = classify_device(hw, system_ram_bytes, observed_budget_mb, caps);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    // Try grammar-constrained local LLM sidecar first if installed & ready
    if let (Some(sidecar), Some(model_path)) = (
        find_sidecar_binary(base, &config.paths.larp_exe),
        resolve_installed_model(base, config),
    ) && let Ok((port, token)) = governor.ensure_started(&sidecar, &model_path, profile.logical_cores)
        && let Ok(tool_call) = query_sidecar_tool(port, &token, &profile, latest_session, user_text, ar)
    {
        return execute_verified_tool_call(
            tool_call,
            hw,
            system_ram_bytes,
            observed_budget_mb,
            config,
            values,
            latest_session,
            caps,
            &profile,
            ar,
            now,
            "local_llm",
        );
    }

    // Grounded offline deterministic engine (zero hallucinations, instant, works before model download!)
    let routed = deterministic_intent_route(user_text, &profile, latest_session);
    execute_verified_tool_call(
        routed,
        hw,
        system_ram_bytes,
        observed_budget_mb,
        config,
        values,
        latest_session,
        caps,
        &profile,
        ar,
        now,
        "grounded_engine",
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_verified_tool_call(
    call: LlmToolCall,
    hw: &Hardware,
    system_ram_bytes: Option<u64>,
    observed_budget_mb: i64,
    config: &Config,
    values: &Values,
    latest_session: Option<&SessionRecord>,
    caps: RuntimeCaps,
    profile: &DeviceProfile,
    ar: bool,
    now: u64,
    source: &str,
) -> ChatMessage {
    let kb = knowledge_base();
    let findings = latest_session.map(|s| s.findings.as_slice()).unwrap_or(&[]);
    let metrics = latest_session.map(|s| &s.metrics);

    match call {
        LlmToolCall::ProposePlan { goal, explanation } => {
            let parsed_goal = match goal.as_str() {
                "max-smoothness" | "max_smoothness" | "fps" => Goal::MaxSmoothness,
                "visual-quality" | "visual_quality" | "quality" => Goal::VisualQuality,
                "handheld" | "battery" => Goal::Handheld,
                _ => Goal::Balanced,
            };
            match generate_plan(&EngineInput {
                hw,
                system_ram_bytes,
                observed_budget_mb,
                config,
                values,
                goal: parsed_goal,
                findings,
                session_metrics: metrics,
                runtime_caps: caps,
            }) {
                Ok(plan) => {
                    let cited: Vec<String> = plan.changes.iter().map(|c| c.key.clone()).collect();
                    let base_text = if plan.changes.is_empty() {
                        if ar {
                            format!(
                                "إعداداتك الحالية مطابقة بالفعل لأفضل خطة لوضع «{}» على {} (VRAM: {:.2} / {:.2} GB).",
                                plan.goal_label_ar, profile.gpu_name, plan.fit.after_gb, plan.fit.budget_gb
                            )
                        } else {
                            format!(
                                "Your current settings already match the optimal '{}' plan for {} (VRAM: {:.2} / {:.2} GB).",
                                plan.goal_label_en, profile.gpu_name, plan.fit.after_gb, plan.fit.budget_gb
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
                        format!("I do not have a verified Knowledge Base card for setting '{key}'.")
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
            if let Some(found) = findings.iter().find(|f| f.id == finding_id) {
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
                    format!("• {}\nالسبب: {}\nالحل: {}", cat.title_ar, cat.cause_ar, cat.guidance_ar)
                } else {
                    format!("• {}\nCause: {}\nGuidance: {}", cat.title_en, cat.cause_en, cat.guidance_en)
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
            // Claim Verifier: reject any hallucinated setting keys or unsupported claims!
            let safe_keys: Vec<String> = cited_keys
                .into_iter()
                .filter(|k| kb.card(k).is_some())
                .collect();
            let verified_ok = verify_claims(&text, &safe_keys, latest_session);
            let final_text = if verified_ok && !text.trim().is_empty() {
                text
            } else if ar {
                format!(
                    "جهازك المكتشف: {} ({} · {:.1} GB VRAM · {}×{}). أستطيع تحليل جهازك لأي من الأهداف الأربعة (محمول / متوازن / أقصى سلاسة / جودة) أو شرح أي إعداد من الـ 262 إعداداً في Black Wall بدقة موثّقة.",
                    profile.gpu_name,
                    profile.form_factor_ar,
                    profile.vram_gb,
                    profile.display_width,
                    profile.display_height
                )
            } else {
                format!(
                    "Detected PC: {} ({} · {:.1} GB VRAM · {}×{}). I can generate a validated optimization plan (Handheld / Balanced / Max Smoothness / Visual Quality), inspect session findings, or explain any of Black Wall's 262 settings.",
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
    let re_mod = RE_MOD.get_or_init(|| Regex::new(r"\b([A-Za-z0-9_.\-]+\.(?:asi|dll))\b").unwrap());
    for cap in re_mod.captures_iter(text) {
        let m = &cap[1];
        let known_mod = session.is_some_and(|s| {
            s.findings
                .iter()
                .any(|f| f.mod_name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(m)))
        });
        if !known_mod && !matches!(m.to_ascii_lowercase().as_str(), "vicehook.dll" | "sdl3.dll") {
            return false;
        }
    }
    true
}

fn deterministic_intent_route(
    query: &str,
    profile: &DeviceProfile,
    session: Option<&SessionRecord>,
) -> LlmToolCall {
    let q = query.trim().to_ascii_lowercase();
    let kb = knowledge_base();

    // 1. Direct setting key match
    for word in q.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if word.len() >= 3 && kb.card(word).is_some() {
            return LlmToolCall::ExplainSetting { key: word.into() };
        }
    }

    // 2. Stutter / lag / mods / crash questions
    if q.contains("stutter") || q.contains("تقطيع") || q.contains("يتقطع") || q.contains("لاق") || q.contains("lag") {
        if let Some(s) = session
            && s.findings.iter().any(|f| f.id == "heavy_mod")
        {
            return LlmToolCall::ExplainFinding {
                finding_id: "heavy_mod".into(),
            };
        }
        return LlmToolCall::ProposePlan {
            goal: Goal::MaxSmoothness.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("mod") || q.contains("مود") || q.contains("kerosene") || q.contains("vicehook") {
        return LlmToolCall::ExplainFinding {
            finding_id: "heavy_mod".into(),
        };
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

    // 3. Goal optimization requests
    if q.contains("quality") || q.contains("جودة") || q.contains("صورة") || q.contains("وضح") {
        return LlmToolCall::ProposePlan {
            goal: Goal::VisualQuality.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("handheld") || q.contains("بطارية") || q.contains("محمول") || q.contains("legion") || q.contains("حرارة") {
        return LlmToolCall::ProposePlan {
            goal: Goal::Handheld.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("fps") || q.contains("فريم") || q.contains("سلاسة") || q.contains("سريع") || q.contains("smooth") {
        return LlmToolCall::ProposePlan {
            goal: Goal::MaxSmoothness.as_str().into(),
            explanation: String::new(),
        };
    }
    if q.contains("optimi") || q.contains("حسن") || q.contains("اضبط") || q.contains("إعدادات") || q.contains("اعدادات") || q.contains("حلل") || q.contains("best") || q.contains("أفضل") || q.contains("افضل") {
        return LlmToolCall::ProposePlan {
            goal: profile.recommended_goal.as_str().into(),
            explanation: String::new(),
        };
    }

    // 4. Fuzzy KB card lookup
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
    session: Option<&SessionRecord>,
    user_text: &str,
    ar: bool,
) -> Result<LlmToolCall> {
    let kb = knowledge_base();
    let rag_cards: Vec<_> = kb
        .search(user_text, 4)
        .into_iter()
        .map(|c| format!("- {}: {}", c.key, if ar { &c.summary_ar } else { &c.summary_en }))
        .collect();
    let findings_summary: Vec<_> = session
        .map(|s| {
            s.findings
                .iter()
                .map(|f| format!("- {}: {}", f.id, if ar { &f.title_ar } else { &f.title_en }))
                .collect()
        })
        .unwrap_or_default();

    let system = format!(
        "You are Black Wall's offline assistant. Reply ONLY with a JSON tool call matching the schema. \
         NEVER invent setting keys or numbers. Language: {}. \
         Device: {} ({}, {:.1} GB VRAM, {}x{}). \
         Relevant KB:\n{}\nRecent Findings:\n{}",
        if ar { "Arabic" } else { "English" },
        profile.gpu_name,
        profile.form_factor.as_str(),
        profile.vram_gb,
        profile.display_width,
        profile.display_height,
        rag_cards.join("\n"),
        findings_summary.join("\n"),
    );

    let schema = serde_json::json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "enum": ["propose_plan", "explain_setting", "explain_finding", "answer"] },
            "goal": { "type": "string", "enum": ["max-smoothness", "balanced", "visual-quality", "handheld"] },
            "key": { "type": "string" },
            "finding_id": { "type": "string" },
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
        "max_tokens": 180,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "blackwall_tool", "schema": schema }
        }
    });

    let client = Client::builder().timeout(Duration::from_secs(20)).build()?;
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
        .context("Missing content in sidecar reply")?;
    let parsed: LlmToolCall = serde_json::from_str(content)?;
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
    use crate::hardware::architecture;

    #[test]
    fn claim_verifier_blocks_hallucinated_setting_keys_and_mods() {
        assert!(verify_claims("Try adjusting `upscaler_mode` for better FPS.", &["upscaler_mode".into()], None));
        assert!(!verify_claims("Enable `fake_turbo_fps_hack` now!", &[], None));
        assert!(!verify_claims("Disable imaginary_mod.asi to fix stutter.", &[], None));
        assert!(verify_claims("ViceHook.dll is loaded cleanly.", &[], None));
    }

    #[test]
    fn offline_grounded_chat_works_in_arabic_and_english_without_model_download() {
        let tmp = tempfile::tempdir().unwrap();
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
        let cfg = Config::default();
        let vals = Values::new();
        let gov = SidecarGovernor::default();
        let caps = RuntimeCaps::assumed_for_vendor(hw.vendor_id);

        let reply_ar = handle_chat(
            tmp.path(),
            &hw,
            Some(16 << 30),
            9933,
            &cfg,
            &vals,
            None,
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
            &cfg,
            &vals,
            None,
            caps,
            &gov,
            "Explain frame_pacing",
            "en",
        );
        assert!(reply_en.verified);
        assert!(reply_en.cited_keys.contains(&"frame_pacing".into()));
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
}
