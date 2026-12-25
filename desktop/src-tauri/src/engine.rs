use crate::hardware::disk_free_gb;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const BIOMED_MODEL: &str = "embeddinggemma-biomed";
pub const DEFAULT_GEN_MODEL: &str = "medgemma2";
const SYSTEM_OLLAMA_URL: &str = "http://127.0.0.1:11434";
const PRIVATE_OLLAMA_PORT: u16 = 18434;
const PRIVATE_OLLAMA_URL: &str = "http://127.0.0.1:18434";

#[derive(Debug, Clone, Serialize)]
pub struct InstalledModelInfo {
    pub name: String,
    pub base_name: String,
    pub size_bytes: u64,
    pub size_gb: f64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub engine_running: bool,
    pub engine_mode: String, // "system" | "embedded" | "missing" | "stopped"
    pub base_url: String,
    pub biomed_available: bool,
    pub medgemma2_available: bool,
    pub active_gen_model: String,
    pub active_gen_available: bool,
    pub installed_models: Vec<InstalledModelInfo>,
    pub models_dir: String,
    pub is_custom_models_dir: bool,
    pub disk_free_gb: f64,
    pub engine_download_mb: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PullProgressEvent {
    pub model: String,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub percent: f32,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineInstallProgressEvent {
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub percent: f32,
    pub done: bool,
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    models: Option<Vec<TagModel>>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    name: String,
    size: Option<u64>,
    modified_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EmbedResponse {
    embeddings: Vec<Vec<f32>>,
}

#[derive(Debug, Deserialize)]
struct PullChunk {
    status: Option<String>,
    digest: Option<String>,
    completed: Option<u64>,
    total: Option<u64>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    message: Option<ChatMessageOut>,
}

#[derive(Debug, Deserialize)]
struct ChatMessageOut {
    content: String,
}

pub struct EngineManager {
    pub client: Client,
    state: Mutex<EngineInner>,
}

struct EngineInner {
    base_url: String,
    mode: String,
    child: Option<Child>,
    models_dir: PathBuf,
    is_custom_models_dir: bool,
}

impl EngineManager {
    pub fn new(default_models_dir: PathBuf) -> Self {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(300))
            .build()
            .expect("Failed to create HTTP client");
        Self {
            client,
            state: Mutex::new(EngineInner {
                base_url: SYSTEM_OLLAMA_URL.to_string(),
                mode: "stopped".to_string(),
                child: None,
                models_dir: default_models_dir,
                is_custom_models_dir: false,
            }),
        }
    }

    pub fn base_url(&self) -> String {
        self.state.lock().unwrap().base_url.clone()
    }

    pub fn shutdown(&self) {
        let mut inner = self.state.lock().unwrap();
        if let Some(mut child) = inner.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    async fn probe_url(&self, url: &str) -> Option<Vec<InstalledModelInfo>> {
        let resp = self
            .client
            .get(format!("{}/api/tags", url))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let data: TagsResponse = resp.json().await.ok()?;
        let models = data
            .models
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let size_bytes = m.size.unwrap_or(0);
                let size_gb = ((size_bytes as f64) / (1024.0 * 1024.0 * 1024.0) * 100.0).round() / 100.0;
                let base_name = m.name.split(':').next().unwrap_or(&m.name).to_string();
                InstalledModelInfo {
                    name: m.name,
                    base_name,
                    size_bytes,
                    size_gb,
                    modified_at: m.modified_at.unwrap_or_default(),
                }
            })
            .collect();
        Some(models)
    }

    fn locate_ollama_binary(app_data_dir: &Path, resource_dir: Option<&Path>) -> Option<PathBuf> {
        let bin_name = if cfg!(target_os = "windows") {
            "ollama.exe"
        } else {
            "ollama"
        };

        let mut candidates: Vec<PathBuf> = Vec::new();
        // 1. Bundled inside app package resources (store/self-contained builds)
        if let Some(res) = resource_dir {
            candidates.push(res.join("ollama").join(bin_name));
            candidates.push(res.join("ollama").join("bin").join(bin_name));
            candidates.push(res.join(bin_name));
        }
        // 2. Auto-downloaded portable engine inside user app_data_dir (zero admin rights!)
        candidates.push(app_data_dir.join("engine").join(bin_name));
        candidates.push(app_data_dir.join("engine").join("bin").join(bin_name));

        // 3. Existing local installation (reused so users don't duplicate binaries)
        if cfg!(target_os = "macos") {
            candidates.push(PathBuf::from("/Applications/Ollama.app/Contents/Resources/ollama"));
            candidates.push(PathBuf::from("/usr/local/bin/ollama"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/ollama"));
        } else if cfg!(target_os = "windows") {
            if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
                candidates.push(
                    PathBuf::from(local_app)
                        .join("Programs")
                        .join("Ollama")
                        .join("ollama.exe"),
                );
            }
        } else {
            candidates.push(PathBuf::from("/usr/local/bin/ollama"));
            candidates.push(PathBuf::from("/usr/bin/ollama"));
        }

        for c in candidates {
            if c.exists() {
                return Some(c);
            }
        }

        let check = Command::new(bin_name)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if check.map(|s| s.success()).unwrap_or(false) {
            return Some(PathBuf::from(bin_name));
        }
        None
    }

    fn platform_engine_asset() -> (&'static str, &'static str, u32) {
        if cfg!(target_os = "macos") {
            (
                "https://github.com/ollama/ollama/releases/latest/download/ollama-darwin.tgz",
                "ollama-darwin.tgz",
                195,
            )
        } else if cfg!(target_os = "windows") {
            if cfg!(target_arch = "aarch64") {
                (
                    "https://github.com/ollama/ollama/releases/latest/download/ollama-windows-arm64.zip",
                    "ollama-windows-arm64.zip",
                    467,
                )
            } else {
                (
                    "https://github.com/ollama/ollama/releases/latest/download/ollama-windows-amd64.zip",
                    "ollama-windows-amd64.zip",
                    1810,
                )
            }
        } else if cfg!(target_arch = "aarch64") {
            (
                "https://github.com/ollama/ollama/releases/latest/download/ollama-linux-arm64.tar.zst",
                "ollama-linux-arm64.tar.zst",
                1820,
            )
        } else {
            (
                "https://github.com/ollama/ollama/releases/latest/download/ollama-linux-amd64.tar.zst",
                "ollama-linux-amd64.tar.zst",
                1760,
            )
        }
    }

    /// Downloads and extracts the official MIT portable AI engine into app_data_dir/engine/
    /// without requiring admin permissions or separate manual installation.
    pub async fn install_embedded_engine(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        let (url, filename, _est_mb) = Self::platform_engine_asset();
        let engine_dir = app_data_dir.join("engine");
        std::fs::create_dir_all(&engine_dir)
            .map_err(|e| format!("Failed to create engine directory: {}", e))?;

        let archive_path = engine_dir.join(filename);
        let _ = app.emit(
            "engine-install-progress",
            EngineInstallProgressEvent {
                status: format!("Downloading portable local AI engine ({})…", filename),
                completed: 0,
                total: 0,
                percent: 0.0,
                done: false,
            },
        );

        let resp = self
            .client
            .get(url)
            .header("User-Agent", "LikarDesk/0.1")
            .send()
            .await
            .map_err(|e| format!("Failed to download portable engine: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Engine download failed with HTTP {}", resp.status()));
        }

        let total = resp.content_length().unwrap_or(0);
        let mut file = std::fs::File::create(&archive_path)
            .map_err(|e| format!("Failed to create archive file: {}", e))?;
        let mut stream = resp.bytes_stream();
        let mut downloaded: u64 = 0;
        let mut last_pct: i32 = -1;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| format!("Download stream interrupted: {}", e))?;
            file.write_all(&bytes)
                .map_err(|e| format!("Disk write error: {}", e))?;
            downloaded += bytes.len() as u64;
            let pct = if total > 0 {
                ((downloaded as f64 / total as f64) * 100.0).min(100.0) as f32
            } else {
                0.0
            };
            let pct_i = pct as i32;
            if pct_i != last_pct {
                last_pct = pct_i;
                let _ = app.emit(
                    "engine-install-progress",
                    EngineInstallProgressEvent {
                        status: format!(
                            "Downloading portable AI engine: {:.1} / {:.1} MB",
                            downloaded as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0
                        ),
                        completed: downloaded,
                        total,
                        percent: pct,
                        done: false,
                    },
                );
            }
        }
        drop(file);

        let _ = app.emit(
            "engine-install-progress",
            EngineInstallProgressEvent {
                status: "Extracting portable local AI engine…".to_string(),
                completed: total,
                total,
                percent: 99.0,
                done: false,
            },
        );

        // Extract archive using native OS tools
        let extract_res = if filename.ends_with(".tgz") {
            Command::new("tar")
                .args(["-xzf", archive_path.to_str().unwrap_or(""), "-C", engine_dir.to_str().unwrap_or("")])
                .status()
        } else if filename.ends_with(".tar.zst") {
            Command::new("tar")
                .args(["--zstd", "-xf", archive_path.to_str().unwrap_or(""), "-C", engine_dir.to_str().unwrap_or("")])
                .status()
        } else {
            Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!(
                        "Expand-Archive -Force -Path '{}' -DestinationPath '{}'",
                        archive_path.display(),
                        engine_dir.display()
                    ),
                ])
                .status()
        };

        let _ = std::fs::remove_file(&archive_path);

        match extract_res {
            Ok(s) if s.success() => {}
            Ok(s) => return Err(format!("Failed to extract portable engine (exit code {:?}).", s.code())),
            Err(e) => return Err(format!("Failed to launch archive extractor: {}", e)),
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for p in [engine_dir.join("ollama"), engine_dir.join("bin").join("ollama")] {
                if p.exists() {
                    if let Ok(meta) = std::fs::metadata(&p) {
                        let mut perms = meta.permissions();
                        perms.set_mode(0o755);
                        let _ = std::fs::set_permissions(&p, perms);
                    }
                }
            }
        }

        let _ = app.emit(
            "engine-install-progress",
            EngineInstallProgressEvent {
                status: "Portable AI engine ready — starting…".to_string(),
                completed: total,
                total,
                percent: 100.0,
                done: true,
            },
        );

        Ok(self
            .ensure_started(app_data_dir, resource_dir, custom_models_dir, active_gen_model)
            .await)
    }

    pub async fn ensure_started(
        &self,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> EngineStatus {
        let effective_models_dir = custom_models_dir
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| app_data_dir.join("models"));
        let is_custom = custom_models_dir.is_some();

        {
            let mut inner = self.state.lock().unwrap();
            inner.models_dir = effective_models_dir.clone();
            inner.is_custom_models_dir = is_custom;
        }

        // 1. Reuse already-running private embedded engine if alive
        if let Some(models) = self.probe_url(PRIVATE_OLLAMA_URL).await {
            let mut inner = self.state.lock().unwrap();
            inner.base_url = PRIVATE_OLLAMA_URL.to_string();
            inner.mode = "embedded".to_string();
            return build_status(
                true,
                "embedded",
                PRIVATE_OLLAMA_URL,
                models,
                active_gen_model,
                &effective_models_dir,
                is_custom,
                "Embedded isolated AI engine is active.",
            );
        }

        // 2. If user did NOT set a custom models dir, reuse an already-running system Ollama (11434)
        if !is_custom {
            if let Some(models) = self.probe_url(SYSTEM_OLLAMA_URL).await {
                let mut inner = self.state.lock().unwrap();
                inner.base_url = SYSTEM_OLLAMA_URL.to_string();
                inner.mode = "system".to_string();
                let sys_dir = dirs_default_ollama_dir(&effective_models_dir);
                return build_status(
                    true,
                    "system",
                    SYSTEM_OLLAMA_URL,
                    models,
                    active_gen_model,
                    &sys_dir,
                    false,
                    "Connected to existing local AI engine (shared models folder, zero duplication).",
                );
            }
        }

        // 3. Spawn private isolated `ollama serve` on 127.0.0.1:18434
        let Some(bin_path) = Self::locate_ollama_binary(app_data_dir, resource_dir) else {
            let mut inner = self.state.lock().unwrap();
            inner.mode = "missing".to_string();
            return build_status(
                false,
                "missing",
                PRIVATE_OLLAMA_URL,
                vec![],
                active_gen_model,
                &effective_models_dir,
                is_custom,
                "Portable local AI engine is not yet installed. Click any Download button and LikarDesk will install it automatically (no manual Ollama setup required).",
            );
        };

        let _ = std::fs::create_dir_all(&effective_models_dir);

        let mut cmd = Command::new(&bin_path);
        cmd.arg("serve")
            .env("OLLAMA_HOST", format!("127.0.0.1:{}", PRIVATE_OLLAMA_PORT))
            .env("OLLAMA_MODELS", &effective_models_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin_path.parent() {
            cmd.current_dir(parent);
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        match cmd.spawn() {
            Ok(child) => {
                {
                    let mut inner = self.state.lock().unwrap();
                    inner.child = Some(child);
                    inner.base_url = PRIVATE_OLLAMA_URL.to_string();
                    inner.mode = "embedded".to_string();
                }

                for _ in 0..25 {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    if let Some(models) = self.probe_url(PRIVATE_OLLAMA_URL).await {
                        return build_status(
                            true,
                            "embedded",
                            PRIVATE_OLLAMA_URL,
                            models,
                            active_gen_model,
                            &effective_models_dir,
                            is_custom,
                            "Embedded local AI engine started (isolated, zero admin rights).",
                        );
                    }
                }

                build_status(
                    false,
                    "stopped",
                    PRIVATE_OLLAMA_URL,
                    vec![],
                    active_gen_model,
                    &effective_models_dir,
                    is_custom,
                    "Embedded engine started, but port 18434 did not respond within 10s.",
                )
            }
            Err(e) => build_status(
                false,
                "stopped",
                PRIVATE_OLLAMA_URL,
                vec![],
                active_gen_model,
                &effective_models_dir,
                is_custom,
                &format!("Failed to start local AI engine: {}", e),
            ),
        }
    }

    pub async fn restart_embedded(
        &self,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> EngineStatus {
        self.shutdown();
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.ensure_started(app_data_dir, resource_dir, custom_models_dir, active_gen_model)
            .await
    }

    pub async fn status(&self, active_gen_model: &str) -> EngineStatus {
        let (url, mode, models_dir, is_custom) = {
            let inner = self.state.lock().unwrap();
            (
                inner.base_url.clone(),
                inner.mode.clone(),
                inner.models_dir.clone(),
                inner.is_custom_models_dir,
            )
        };
        if let Some(models) = self.probe_url(&url).await {
            let m = if mode == "stopped" { "system" } else { &mode };
            let dir = if m == "system" && !is_custom {
                dirs_default_ollama_dir(&models_dir)
            } else {
                models_dir
            };
            return build_status(
                true,
                m,
                &url,
                models,
                active_gen_model,
                &dir,
                is_custom,
                "Local AI engine is ready.",
            );
        }
        if !is_custom && url != SYSTEM_OLLAMA_URL {
            if let Some(models) = self.probe_url(SYSTEM_OLLAMA_URL).await {
                let mut inner = self.state.lock().unwrap();
                inner.base_url = SYSTEM_OLLAMA_URL.to_string();
                inner.mode = "system".to_string();
                let dir = dirs_default_ollama_dir(&models_dir);
                return build_status(
                    true,
                    "system",
                    SYSTEM_OLLAMA_URL,
                    models,
                    active_gen_model,
                    &dir,
                    false,
                    "Connected to existing local AI engine.",
                );
            }
        }
        build_status(
            false,
            &mode,
            &url,
            vec![],
            active_gen_model,
            &models_dir,
            is_custom,
            "Local AI engine is stopped.",
        )
    }

    pub async fn pull_model(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        model_name: &str,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        let st = self.status(active_gen_model).await;
        if !st.engine_running {
            let started = self
                .ensure_started(app_data_dir, resource_dir, custom_models_dir, active_gen_model)
                .await;
            if !started.engine_running {
                if started.engine_mode == "missing" {
                    let installed = self
                        .install_embedded_engine(
                            app,
                            app_data_dir,
                            resource_dir,
                            custom_models_dir,
                            active_gen_model,
                        )
                        .await?;
                    if !installed.engine_running {
                        return Err(installed.message);
                    }
                } else {
                    return Err(started.message);
                }
            }
        }

        let url = format!("{}/api/pull", self.base_url());
        let resp = self
            .client
            .post(&url)
            .json(&serde_json::json!({ "model": model_name, "stream": true }))
            .send()
            .await
            .map_err(|e| format!("Failed to reach local AI engine: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Engine returned HTTP {}", resp.status()));
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let mut layers: std::collections::HashMap<String, (u64, u64)> =
            std::collections::HashMap::new();
        let mut last_percent: f32 = 0.0;
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        let mut last_phase = String::new();

        while let Some(chunk_res) = stream.next().await {
            let bytes = chunk_res.map_err(|e| format!("Download stream error: {}", e))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));

            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf = buf[pos + 1..].to_string();
                if line.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<PullChunk>(&line) {
                    if let Some(err) = parsed.error {
                        return Err(format!("Model pull error: {}", err));
                    }
                    let raw_status = parsed.status.unwrap_or_else(|| "Downloading…".to_string());
                    let done = raw_status == "success";

                    if let (Some(dig), Some(tot)) = (parsed.digest, parsed.total) {
                        if tot > 0 {
                            let comp = parsed.completed.unwrap_or(0).min(tot);
                            layers.insert(dig, (comp, tot));
                        }
                    }

                    let sum_completed: u64 = layers.values().map(|(c, _)| *c).sum();
                    let sum_total: u64 = layers.values().map(|(_, t)| *t).sum();

                    let percent = if done {
                        100.0
                    } else if raw_status.contains("verifying") || raw_status.contains("writing") {
                        last_percent.max(99.0)
                    } else if sum_total > 0 {
                        let p = ((sum_completed as f64 / sum_total as f64) * 100.0).min(99.0) as f32;
                        last_percent.max(p)
                    } else {
                        last_percent
                    };
                    last_percent = percent;

                    let phase_changed = raw_status != last_phase;
                    if done || phase_changed || last_emit.elapsed() >= Duration::from_millis(180) {
                        last_emit = std::time::Instant::now();
                        last_phase = raw_status.clone();
                        let display_status = if sum_total > 0 && !done {
                            format!(
                                "{} · {:.0} / {:.0} MB",
                                raw_status,
                                sum_completed as f64 / 1_048_576.0,
                                sum_total as f64 / 1_048_576.0
                            )
                        } else {
                            raw_status
                        };
                        let _ = app.emit(
                            "model-pull-progress",
                            PullProgressEvent {
                                model: model_name.to_string(),
                                status: display_status,
                                completed: sum_completed,
                                total: sum_total,
                                percent,
                                done,
                            },
                        );
                    }
                }
            }
        }

        Ok(self.status(active_gen_model).await)
    }

    pub async fn delete_model(
        &self,
        model_name: &str,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        let url = format!("{}/api/delete", self.base_url());
        let resp = self
            .client
            .delete(&url)
            .json(&serde_json::json!({ "model": model_name }))
            .send()
            .await
            .map_err(|e| format!("Failed to delete model: {}", e))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Failed to delete model '{}': {}", model_name, body));
        }

        Ok(self.status(active_gen_model).await)
    }

    pub async fn embed_texts(&self, texts: &[String], model: &str) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let url = format!("{}/api/embed", self.base_url());
        let mut all_vecs = Vec::with_capacity(texts.len());

        for batch in texts.chunks(16) {
            let resp = self
                .client
                .post(&url)
                .json(&serde_json::json!({
                    "model": model,
                    "input": batch,
                }))
                .send()
                .await
                .map_err(|e| format!("Embedding request failed: {}", e))?;

            if !resp.status().is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("/api/embed error: {}", body));
            }
            let parsed: EmbedResponse = resp
                .json()
                .await
                .map_err(|e| format!("Failed to parse /api/embed response: {}", e))?;

            for v in parsed.embeddings {
                all_vecs.push(l2_normalize(&v));
            }
        }
        Ok(all_vecs)
    }

    pub async fn chat_rag(
        &self,
        query: &str,
        context_blocks: &str,
        case_context: Option<&str>,
        gen_model: &str,
        lang_name: &str,
    ) -> Result<String, String> {
        let system_prompt = format!(
            "You are a local offline evidence-based biomedical literature assistant for physicians. Respond strictly in {lang}.\n\
            STRICT RULES:\n\
            1. Base every medical/guideline statement EXCLUSIVELY on the provided Knowledge Base excerpts. Do NOT fabricate dosages, criteria, or facts absent from the sources.\n\
            2. If a de-identified Clinical Case Context is provided, cross-reference its findings against the retrieved guidelines only — do NOT issue autonomous diagnoses or prescriptions.\n\
            3. Cite the source short name and section/page in square brackets after each claim.\n\
            4. End with a brief section summarizing gaps, missing data, or limitations of the retrieved sources (in {lang}).",
            lang = lang_name
        );

        let user_prompt = match case_context.map(str::trim).filter(|s| !s.is_empty()) {
            Some(case_txt) => format!(
                "DE-IDENTIFIED CLINICAL CASE CONTEXT (ephemeral session only, not stored):\n{}\n\nPHYSICIAN QUERY:\n{}\n\nRETRIEVED KNOWLEDGE BASE EXCERPTS:\n{}",
                case_txt, query, context_blocks
            ),
            None => format!(
                "PHYSICIAN QUERY:\n{}\n\nRETRIEVED KNOWLEDGE BASE EXCERPTS:\n{}",
                query, context_blocks
            ),
        };

        let url = format!("{}/api/chat", self.base_url());
        let resp = self
            .client
            .post(&url)
            .json(&serde_json::json!({
                "model": gen_model,
                "stream": false,
                "think": false,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ],
                "options": {
                    "temperature": 0.15,
                    "num_predict": 950
                }
            }))
            .send()
            .await
            .map_err(|e| format!("{} request failed: {}", gen_model, e))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("/api/chat error: {}", body));
        }

        let parsed: ChatResponse = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse /api/chat response: {}", e))?;

        Ok(parsed
            .message
            .map(|m| m.content)
            .unwrap_or_else(|| "Empty response from model.".to_string()))
    }

    pub async fn chat_direct(
        &self,
        query: &str,
        case_context: Option<&str>,
        gen_model: &str,
        lang_name: &str,
    ) -> Result<String, String> {
        let system_prompt = format!(
            "You are a local offline biomedical reference assistant for physicians. Respond clearly, concisely, and systematically in {lang}.\n\
            STRICT RULES:\n\
            1. Provide educational and general reference synthesis only; do NOT diagnose or prescribe for an individual patient.\n\
            2. Clearly note when information relies on general medical knowledge rather than cited local protocols, and state uncertainties honestly.\n\
            3. Use clear headings and bullet points suitable for a practicing clinician.",
            lang = lang_name
        );

        let user_prompt = match case_context.map(str::trim).filter(|s| !s.is_empty()) {
            Some(case_txt) => format!(
                "DE-IDENTIFIED CLINICAL CASE CONTEXT (ephemeral session only):\n{}\n\nPHYSICIAN QUERY:\n{}",
                case_txt, query
            ),
            None => query.to_string(),
        };

        let url = format!("{}/api/chat", self.base_url());
        let resp = self
            .client
            .post(&url)
            .json(&serde_json::json!({
                "model": gen_model,
                "stream": false,
                "think": false,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ],
                "options": {
                    "temperature": 0.2,
                    "num_predict": 950
                }
            }))
            .send()
            .await
            .map_err(|e| format!("{} request failed: {}", gen_model, e))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("/api/chat error: {}", body));
        }

        let parsed: ChatResponse = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse /api/chat response: {}", e))?;

        Ok(parsed
            .message
            .map(|m| m.content)
            .unwrap_or_else(|| "Empty response from model.".to_string()))
    }
}

fn dirs_default_ollama_dir(fallback: &Path) -> PathBuf {
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        return PathBuf::from(home).join(".ollama").join("models");
    }
    fallback.to_path_buf()
}

fn model_matches(installed: &InstalledModelInfo, wanted: &str) -> bool {
    if wanted.contains(':') {
        installed.name == wanted
    } else {
        installed.base_name == wanted || installed.name == format!("{}:latest", wanted)
    }
}

fn build_status(
    running: bool,
    mode: &str,
    url: &str,
    models: Vec<InstalledModelInfo>,
    active_gen_model: &str,
    models_dir: &Path,
    is_custom_models_dir: bool,
    msg: &str,
) -> EngineStatus {
    let biomed_available = models.iter().any(|m| model_matches(m, BIOMED_MODEL));
    let medgemma2_available = models.iter().any(|m| model_matches(m, DEFAULT_GEN_MODEL));
    let active_gen_available = models.iter().any(|m| model_matches(m, active_gen_model));
    let free_gb = disk_free_gb(models_dir);
    let (_, _, engine_download_mb) = EngineManager::platform_engine_asset();

    EngineStatus {
        engine_running: running,
        engine_mode: mode.to_string(),
        base_url: url.to_string(),
        biomed_available,
        medgemma2_available,
        active_gen_model: active_gen_model.to_string(),
        active_gen_available,
        installed_models: models,
        models_dir: models_dir.display().to_string(),
        is_custom_models_dir,
        disk_free_gb: free_gb,
        engine_download_mb,
        message: msg.to_string(),
    }
}

pub fn query_prefix(key: &str) -> &'static str {
    match key {
        "clinical_guideline" => "task: clinical guideline | query: ",
        "diagnosis_workup" => "task: diagnosis and workup | query: ",
        "treatment_plan" => "task: treatment plan | query: ",
        "search_result" => "task: search result | query: ",
        "classification" => "task: classification | query: ",
        _ => "",
    }
}

pub fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
    v.iter().map(|x| x / norm).collect()
}

pub fn truncate_mrl(v: &[f32], dim: usize) -> Vec<f32> {
    if dim == 0 || dim >= v.len() {
        return l2_normalize(v);
    }
    l2_normalize(&v[..dim])
}
