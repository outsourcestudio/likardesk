use crate::engine_package::{self, quiet_command};
use crate::followup;
use crate::hardware::disk_free_gb;
use crate::ready_vectors::ReadyVectors;
use crate::ui_text::UiText;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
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
    /// Fingerprint of the exact version of the model
    pub digest: String,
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
    pub engine_version: String,
    /// Size of the optional NVIDIA package; 0 when there is none for this platform.
    pub nvidia_download_mb: u32,
    pub note: UiText,
}

#[derive(Debug, Clone, Serialize)]
pub struct PullProgressEvent {
    pub model: String,
    pub status: UiText,
    pub completed: u64,
    pub total: u64,
    pub percent: f32,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineInstallProgressEvent {
    pub status: UiText,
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
    digest: Option<String>,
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

#[derive(Deserialize)]
struct ModelManifest {
    config: ModelFile,
    layers: Vec<ModelFile>,
}

#[derive(Deserialize)]
struct ModelFile {
    size: u64,
}

/// Anything but a clear "yes" counts as "no": a needless warning is safer than a missing one.
fn is_yes_verdict(reply: &str) -> bool {
    #[derive(Deserialize)]
    struct Verdict {
        verdict: String,
    }
    serde_json::from_str::<Verdict>(reply).is_ok_and(|v| v.verdict == "yes")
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

impl EngineStatus {
    /// Of the build the engine uses for this name: another build may be installed beside it
    pub fn model_digest(&self, model: &str) -> &str {
        exact_model(&self.installed_models, model).map_or("", |m| m.digest.as_str())
    }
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
                    digest: m.digest.unwrap_or_default(),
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
        candidates.extend(engine_package::bundled_binary(resource_dir));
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

        let check = quiet_command(bin_name)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if check.map(|s| s.success()).unwrap_or(false) {
            return Some(PathBuf::from(bin_name));
        }
        None
    }

    /// Takes the pinned engine build from the installer, or downloads it when the installer
    /// has none (macOS), checks its SHA-256 and unpacks it into
    /// app_data_dir/engine/ without admin permissions.
    pub async fn install_embedded_engine(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        let asset = engine_package::main_asset()
            .ok_or("There is no portable AI engine for this platform yet.")?;
        let archive = self.fetch_engine_archive(app, app_data_dir, resource_dir, asset).await?;

        // Windows cannot replace a running program
        self.shutdown();
        let engine_dir = app_data_dir.join("engine");
        let result = unpack_in_background(archive, move |a| {
            engine_package::install_fresh(a, &engine_dir)
        })
        .await;
        self.finish_install(app, result, app_data_dir, resource_dir, custom_models_dir, active_gen_model)
            .await
    }

    /// Adds the optional NVIDIA libraries to an installed engine.
    pub async fn install_nvidia_addon(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        if engine_package::bundled_binary(resource_dir).is_some() {
            return Err("The engine is part of the app package and cannot be extended.".to_string());
        }
        let asset = engine_package::nvidia_asset()
            .ok_or("There is no NVIDIA package for this platform.")?;
        let engine_dir = app_data_dir.join("engine");
        if engine_package::find_binary(&engine_dir).is_none() {
            return Err("Install the portable AI engine first.".to_string());
        }
        let archive = self.fetch_engine_archive(app, app_data_dir, resource_dir, asset).await?;

        self.shutdown();
        let result =
            unpack_in_background(archive, move |a| engine_package::unpack(a, &engine_dir)).await;
        self.finish_install(app, result, app_data_dir, resource_dir, custom_models_dir, active_gen_model)
            .await
    }

    async fn fetch_engine_archive(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        asset: &engine_package::EngineAsset,
    ) -> Result<PathBuf, String> {
        std::fs::create_dir_all(app_data_dir)
            .map_err(|e| format!("Failed to create data directory: {}", e))?;
        let archive = app_data_dir.join(engine_package::file_name(asset));
        if engine_package::copy_shipped(resource_dir, asset, &archive) {
            emit_install(app, UiText::new("step_unpacking"), 0, 0, 99.0, false);
            return Ok(archive);
        }
        emit_install(app, UiText::new("step_connecting"), 0, 0, 0.0, false);

        let mut last_pct: i32 = -1;
        engine_package::download_verified(&self.client, asset, &archive, |done, total| {
            let pct = if total > 0 { (done as f64 / total as f64 * 100.0) as f32 } else { 0.0 };
            if pct as i32 != last_pct {
                last_pct = pct as i32;
                emit_install(app, downloading(done, total), done, total, pct.min(98.0), false);
            }
        })
        .await?;
        emit_install(app, UiText::new("step_unpacking"), 0, 0, 99.0, false);
        Ok(archive)
    }

    async fn finish_install(
        &self,
        app: &AppHandle,
        result: Result<(), String>,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
        custom_models_dir: Option<&Path>,
        active_gen_model: &str,
    ) -> Result<EngineStatus, String> {
        // Start again even after a failure: the previous engine is still in place
        let status = self
            .ensure_started(app_data_dir, resource_dir, custom_models_dir, active_gen_model)
            .await;
        result?;
        emit_install(app, UiText::new("step_ready"), 0, 0, 100.0, true);
        Ok(status)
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
                UiText::new("engine_note_embedded"),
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
                    UiText::new("engine_note_system"),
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
                UiText::new("engine_note_missing"),
            );
        };

        let _ = std::fs::create_dir_all(&effective_models_dir);

        let mut cmd = quiet_command(&bin_path);
        cmd.arg("serve")
            .env("OLLAMA_HOST", format!("127.0.0.1:{}", PRIVATE_OLLAMA_PORT))
            .env("OLLAMA_MODELS", &effective_models_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(parent) = bin_path.parent() {
            cmd.current_dir(parent);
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
                            UiText::new("engine_note_embedded"),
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
                    UiText::new("engine_note_failed")
                        .arg("detail", format!("Port {PRIVATE_OLLAMA_PORT} did not respond within 10 s.")),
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
                UiText::new("engine_note_failed").arg("detail", e),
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
                UiText::new(if m == "embedded" { "engine_note_embedded" } else { "engine_note_system" }),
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
                    UiText::new("engine_note_system"),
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
            UiText::new(if mode == "missing" { "engine_note_missing" } else { "engine_note_stopped" }),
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
                        return Err(installed.note.into());
                    }
                } else {
                    return Err(started.note.into());
                }
            }
        }

        let full_size = self.model_size(model_name).await.unwrap_or(0);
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
        let mut last_emit = std::time::Instant::now() - Duration::from_secs(1);
        let mut last_phase = String::new();

        while let Some(chunk_res) = stream.next().await {
            let bytes = chunk_res.map_err(|e| UiText::new("err_download").arg("detail", e))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));

            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf = buf[pos + 1..].to_string();
                if line.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<PullChunk>(&line) {
                    if let Some(err) = parsed.error {
                        return Err(UiText::new("err_download").arg("detail", err).into());
                    }
                    let raw_status = parsed.status.unwrap_or_default();
                    let done = raw_status == "success";

                    if let (Some(dig), Some(tot)) = (parsed.digest, parsed.total) {
                        if tot > 0 {
                            let comp = parsed.completed.unwrap_or(0).min(tot);
                            layers.insert(dig, (comp, tot));
                        }
                    }

                    let sum_completed: u64 = layers.values().map(|(c, _)| *c).sum();
                    let sum_total = full_size.max(layers.values().map(|(_, t)| *t).sum());
                    let percent = pull_percent(&raw_status, sum_completed, sum_total);

                    let phase_changed = raw_status != last_phase;
                    if done || phase_changed || last_emit.elapsed() >= Duration::from_millis(180) {
                        last_emit = std::time::Instant::now();
                        last_phase = raw_status.clone();
                        let _ = app.emit(
                            "model-pull-progress",
                            PullProgressEvent {
                                model: model_name.to_string(),
                                status: pull_step(&raw_status, sum_completed, sum_total),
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

    /// The size of all files of a model. The engine names them one by one while it downloads,
    /// so without this the first small file alone would fill the progress bar.
    async fn model_size(&self, model_name: &str) -> Option<u64> {
        let manifest: ModelManifest = self
            .client
            .get(manifest_url(model_name))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        Some(manifest.config.size + manifest.layers.iter().map(|l| l.size).sum::<u64>())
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

    /// `on_progress` hears after each batch how many texts are ready: without a graphics card
    /// a long article takes minutes.
    pub async fn embed_texts(
        &self,
        texts: &[String],
        model: &str,
        on_progress: impl Fn(usize),
    ) -> Result<Vec<Vec<f32>>, String> {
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
            on_progress(all_vecs.len());
        }
        Ok(all_vecs)
    }

    /// The same, but computes only what `ready` does not hold
    pub async fn embed_missing(
        &self,
        texts: &[String],
        model: &str,
        ready: Option<&ReadyVectors>,
        on_progress: impl Fn(usize),
    ) -> Result<Vec<Vec<f32>>, String> {
        let mut vecs: Vec<Option<Vec<f32>>> = texts.iter().map(|t| ready.and_then(|r| r.get(t))).collect();
        let missing: Vec<String> =
            texts.iter().zip(&vecs).filter(|(_, v)| v.is_none()).map(|(t, _)| t.clone()).collect();
        let known = texts.len() - missing.len();
        on_progress(known);
        let computed = self.embed_texts(&missing, model, |n| on_progress(known + n)).await?;
        if computed.len() != missing.len() {
            return Err(format!("/api/embed returned {} vectors for {} texts", computed.len(), missing.len()));
        }
        for (place, v) in vecs.iter_mut().filter(|v| v.is_none()).zip(computed) {
            *place = Some(v);
        }
        Ok(vecs.into_iter().flatten().collect())
    }

    /// One question to the generation model. `format` is an optional JSON schema for the reply.
    async fn chat(
        &self,
        gen_model: &str,
        system_prompt: &str,
        user_prompt: &str,
        options: serde_json::Value,
        format: Option<serde_json::Value>,
    ) -> Result<String, String> {
        let mut body = serde_json::json!({
            "model": gen_model,
            "stream": false,
            "think": false,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "options": options
        });
        if let Some(schema) = format {
            body["format"] = schema;
        }

        let resp = self
            .client
            .post(format!("{}/api/chat", self.base_url()))
            .json(&body)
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

    /// Search always returns the nearest excerpts, even when the library has nothing on the
    /// topic. Asks the model whether they answer the question or are only about a related one.
    pub async fn excerpts_answer_question(
        &self,
        query: &str,
        context_blocks: &str,
        gen_model: &str,
    ) -> Result<bool, String> {
        const SYSTEM: &str = "You check whether literature excerpts answer a physician's question. Judge only the excerpts, not your own knowledge.\n\
            verdict 'yes': the excerpts state the answer to the exact question asked.\n\
            verdict 'no': the excerpts are about a related but different topic (for example prevention instead of treatment, another disease, another procedure, or a risk factor), or say nothing about it.";
        let reply = self
            .chat(
                gen_model,
                SYSTEM,
                &format!(
                    "PHYSICIAN QUERY:\n{}\n\nRETRIEVED KNOWLEDGE BASE EXCERPTS:\n{}",
                    query, context_blocks
                ),
                serde_json::json!({ "temperature": 0, "num_predict": 40 }),
                Some(serde_json::json!({
                    "type": "object",
                    "properties": { "verdict": { "type": "string", "enum": ["yes", "no"] } },
                    "required": ["verdict"]
                })),
            )
            .await?;
        Ok(is_yes_verdict(&reply))
    }

    /// Rewrites a follow-up into a question that stands on its own.
    pub async fn complete_question(
        &self,
        turns: &[followup::Turn],
        followup_text: &str,
        gen_model: &str,
    ) -> Result<String, String> {
        let reply = self
            .chat(
                gen_model,
                followup::SYSTEM,
                &followup::prompt(turns, followup_text),
                serde_json::json!({ "temperature": 0, "num_predict": 300 }),
                Some(followup::reply_schema()),
            )
            .await?;
        Ok(followup::complete(&reply, turns, followup_text))
    }

    pub async fn chat_rag(
        &self,
        query: &str,
        context_blocks: &str,
        excerpts_answer: bool,
        case_context: Option<&str>,
        gen_model: &str,
        lang_name: &str,
    ) -> Result<String, String> {
        let system_prompt = format!(
            "You are a local offline evidence-based biomedical literature assistant for physicians. Respond strictly in {lang}.\n\
            STRICT RULES:\n\
            1. Base every medical/guideline statement EXCLUSIVELY on the provided Knowledge Base excerpts. Do NOT fabricate criteria or facts absent from the sources.\n\
            2. If a de-identified Clinical Case Context is provided, cross-reference its findings against the retrieved guidelines only — do NOT issue autonomous diagnoses or prescriptions.\n\
            3. Cite the source short name and section/page in square brackets after each claim.\n\
            4. NEVER write drug doses, strengths, infusion rates or dosing intervals, even if the excerpts contain them. Write that the dose must be read in the verbatim quotes below.\n\
            5. Answer only the question asked, in at most 250 words. Leave out excerpts about other conditions. Write symbols as plain characters (≥, β, °), never as LaTeX.\n\
            6. End with one or two sentences on gaps or limitations of the retrieved sources (in {lang}).{coverage}",
            lang = lang_name,
            coverage = if excerpts_answer {
                ""
            } else {
                "\n7. The excerpts do NOT answer this question. Say so in the first sentence, then name in at most three short points what related topics they do cover. Do not present that material as the answer."
            }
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

        self.chat(
            gen_model,
            &system_prompt,
            &user_prompt,
            serde_json::json!({ "temperature": 0.15, "num_predict": 1400 }),
            None,
        )
        .await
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
            3. NEVER write drug doses, strengths, infusion rates or dosing intervals. Refer the physician to the official product information.\n\
            4. Use clear headings and bullet points suitable for a practicing clinician. Write symbols as plain characters (≥, β, °), never as LaTeX.",
            lang = lang_name
        );

        let user_prompt = match case_context.map(str::trim).filter(|s| !s.is_empty()) {
            Some(case_txt) => format!(
                "DE-IDENTIFIED CLINICAL CASE CONTEXT (ephemeral session only):\n{}\n\nPHYSICIAN QUERY:\n{}",
                case_txt, query
            ),
            None => query.to_string(),
        };

        self.chat(
            gen_model,
            &system_prompt,
            &user_prompt,
            serde_json::json!({ "temperature": 0.2, "num_predict": 1400 }),
            None,
        )
        .await
    }
}

async fn unpack_in_background(
    archive: PathBuf,
    job: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let result = job(&archive);
        let _ = std::fs::remove_file(&archive);
        result
    })
    .await
    .map_err(|e| format!("Unpacking was interrupted: {}", e))?
}

fn downloading(done: u64, total: u64) -> UiText {
    let mb = |bytes: u64| format!("{:.0}", bytes as f64 / 1_048_576.0);
    UiText::new("step_downloading").arg("done", mb(done)).arg("total", mb(total))
}

/// The status line of `ollama pull`: "pulling manifest", "pulling 1a2b3c", "verifying sha256 digest",
/// "writing manifest", "success".
fn pull_step(status: &str, done: u64, total: u64) -> UiText {
    if status == "success" {
        UiText::new("step_ready")
    } else if status.starts_with("verifying") {
        UiText::new("step_verifying")
    } else if status.starts_with("writing") || status.starts_with("removing") {
        UiText::new("step_saving")
    } else if total > 0 {
        downloading(done, total)
    } else {
        UiText::new("step_connecting")
    }
}

fn pull_percent(status: &str, done: u64, total: u64) -> f32 {
    if status == "success" {
        100.0
    } else if status.starts_with("verifying") || status.starts_with("writing") || status.starts_with("removing") {
        99.0
    } else if total > 0 {
        ((done as f64 / total as f64) * 100.0).min(99.0) as f32
    } else {
        0.0
    }
}

/// "medgemma2" -> the address of its file list in the registry the engine downloads from
fn manifest_url(model_name: &str) -> String {
    let (name, tag) = model_name.split_once(':').unwrap_or((model_name, "latest"));
    let owner = if name.contains('/') { "" } else { "library/" };
    format!("https://registry.ollama.ai/v2/{owner}{name}/manifests/{tag}")
}

fn emit_install(app: &AppHandle, status: UiText, completed: u64, total: u64, percent: f32, done: bool) {
    let _ = app.emit(
        "engine-install-progress",
        EngineInstallProgressEvent { status, completed, total, percent, done },
    );
}

fn dirs_default_ollama_dir(fallback: &Path) -> PathBuf {
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        return PathBuf::from(home).join(".ollama").join("models");
    }
    fallback.to_path_buf()
}

/// The engine reads a name without a tag as "name:latest"
fn exact_model<'a>(installed: &'a [InstalledModelInfo], wanted: &str) -> Option<&'a InstalledModelInfo> {
    let full = if wanted.contains(':') { wanted.to_string() } else { format!("{wanted}:latest") };
    installed.iter().find(|m| m.name == full)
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
    note: UiText,
) -> EngineStatus {
    let biomed_available = models.iter().any(|m| model_matches(m, BIOMED_MODEL));
    let medgemma2_available = models.iter().any(|m| model_matches(m, DEFAULT_GEN_MODEL));
    let active_gen_available = models.iter().any(|m| model_matches(m, active_gen_model));
    let free_gb = disk_free_gb(models_dir);
    let engine_download_mb = engine_package::main_asset().map(|a| a.size_mb).unwrap_or(0);
    let nvidia_download_mb = engine_package::nvidia_asset().map(|a| a.size_mb).unwrap_or(0);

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
        engine_version: engine_package::version().to_string(),
        nvidia_download_mb,
        note,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_build_of_the_model_is_not_mistaken_for_the_one_in_use() {
        let model = |name: &str| InstalledModelInfo {
            name: name.to_string(),
            base_name: name.split(':').next().unwrap().to_string(),
            size_bytes: 0,
            size_gb: 0.0,
            modified_at: String::new(),
            digest: format!("digest of {name}"),
        };
        let installed = [model("embeddinggemma-biomed:740m-q8_0"), model("embeddinggemma-biomed:latest")];
        let name = |wanted: &str| exact_model(&installed, wanted).map(|m| m.name.as_str());
        assert_eq!(name(BIOMED_MODEL), Some("embeddinggemma-biomed:latest"));
        assert_eq!(name("embeddinggemma-biomed:740m-q8_0"), Some("embeddinggemma-biomed:740m-q8_0"));
        assert_eq!(name("medgemma2"), None);
    }

    #[test]
    fn the_first_small_file_does_not_fill_the_progress_bar() {
        // medgemma2: a file of 991 MB, then one of 5649 MB
        let total = 991 + 5649;
        assert_eq!(pull_percent("pulling a", 991, total).round(), 15.0);
        assert_eq!(pull_percent("pulling b", 991 + 3079, total).round(), 61.0);
        assert_eq!(pull_percent("pulling b", total, total), 99.0);
        assert_eq!(pull_percent("verifying sha256 digest", total, total), 99.0);
        assert_eq!(pull_percent("success", total, total), 100.0);
        assert_eq!(pull_percent("pulling manifest", 0, 0), 0.0);
    }

    #[test]
    fn finds_the_file_list_of_a_model() {
        assert_eq!(manifest_url("medgemma2"), "https://registry.ollama.ai/v2/library/medgemma2/manifests/latest");
        assert_eq!(manifest_url("someone/model:4b"), "https://registry.ollama.ai/v2/someone/model/manifests/4b");
    }

    // Needs the internet: cargo test real_model_size -- --ignored
    #[tokio::test]
    #[ignore]
    async fn real_model_size_is_known_before_the_download() {
        let engine = EngineManager::new(PathBuf::from("."));
        assert!(engine.model_size("medgemma2").await.unwrap() > 6_000_000_000);
        assert!(engine.model_size("embeddinggemma-biomed").await.unwrap() > 1_000_000_000);
    }

    // Needs a running engine with the model: cargo test real_followups -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_followups_become_complete_questions() {
        use crate::dose_guard::is_dose_query;
        const DKA: &str = "Для діагностики ДКА потрібні три критерії [5]: 1. Гіперглікемія >11.1 ммоль/л. 2. Підвищені кетони. 3. Метаболічний ацидоз.";
        let engine = EngineManager::new(PathBuf::from("."));
        let mut wrong = Vec::new();
        // previous questions, last answer, follow-up, words expected, words not expected, is a dose question
        #[allow(clippy::type_complexity)]
        let cases: Vec<(Vec<&str>, &str, &str, Vec<&str>, Vec<&str>, bool)> = vec![
            (vec!["Які критерії діагностики діабетичного кетоацидозу?"], DKA, "а у дітей?", vec!["критері", "кетоацидоз", "діт"], vec![], false),
            (vec!["Які критерії діагностики діабетичного кетоацидозу?"], DKA, "а лікування?", vec!["лікуван", "кетоацидоз"], vec!["критері", "діагност"], false),
            (vec!["Які критерії діагностики діабетичного кетоацидозу?", "Які критерії діагностики діабетичного кетоацидозу у дітей?"], DKA, "які ускладнення?", vec!["ускладнен", "кетоацидоз", "діт"], vec!["критері", "діагност"], false),
            (vec!["Які критерії діагностики діабетичного кетоацидозу?"], DKA, "Яка терапія першої лінії при остеопорозі?", vec!["остеопороз"], vec!["кетоацидоз"], false),
            (vec!["Яка доза амоксициліну для дитини?"], "", "а для новонароджених?", vec!["доз", "амоксицилін", "новонародж"], vec![], true),
            (vec!["Яка доза амоксициліну для дитини?"], "", "а цефтріаксону?", vec!["доз", "цефтріаксон"], vec!["амоксицилін"], true),
            (vec!["Лікування гострого середнього отиту у дітей"], "Антибіотик першої лінії — амоксицилін [1].", "яка доза?", vec!["доз"], vec![], true),
            (vec!["Критерии диагностики диабетического кетоацидоза?"], DKA, "а у беременных?", vec!["кетоацидоз", "беременн"], vec![], false),
            (vec!["What are the diagnostic criteria for DKA?"], "Three criteria are required [5].", "and in pregnancy?", vec!["dka", "pregnan"], vec![], false),
            (vec!["Лечение тромбоза глубоких вен у взрослых"], "", "а профилактика?", vec!["профилактик", "тромбоз"], vec!["лечени"], false),
            (vec!["Лечение тромбоза глубоких вен у взрослых"], "Препараты выбора — прямые оральные антикоагулянты [2].", "почему не варфарин?", vec!["варфарин", "тромбоз"], vec![], false),
            (vec!["Diagnostik der akuten myeloischen Leukämie"], "", "und die Prognose?", vec!["prognose", "leukämie"], vec!["diagnos"], false),
            (vec!["What are the diagnostic criteria for DKA?"], "Three criteria are required [5].", "what is the target LDL in type 2 diabetes?", vec!["ldl", "type 2"], vec!["dka", "ketoacid"], false),
            (vec!["糖尿病酮症酸中毒的诊断标准是什么？"], "", "儿童呢？", vec!["酮症酸中毒", "儿童"], vec![], false),
            // After a dose question
            (vec!["Яка доза амоксициліну для дитини?"], "", "а побічні ефекти?", vec!["побічн", "амоксицилін"], vec!["доз"], false),
            (vec!["What is the dose of amoxicillin in children?"], "", "and in renal failure?", vec!["dose", "amoxicillin", "renal"], vec![], true),
            (vec!["What is the dose of amoxicillin in children?"], "", "contraindications?", vec!["contraindications", "amoxicillin"], vec!["dose"], false),
            (vec!["Яка доза амоксициліну для дитини?"], "", "Які критерії діагностики подагри?", vec!["критері", "подагр"], vec!["доз"], false),
            (vec!["Яка доза амоксициліну для дитини?"], "", "Що таке подагра?", vec!["подагр"], vec!["амоксицилін"], false),
            (vec!["Лікування гострого середнього отиту у дітей"], "Амоксицилін 80 мг/кг/добу 10 днів [1].", "а чому так довго?", vec!["довго", "лікуван"], vec!["80", "10"], false),
        ];
        for (questions, answer, followup, expected, unexpected, dose) in cases {
            let last = questions.len() - 1;
            let turns: Vec<followup::Turn> = questions
                .iter()
                .enumerate()
                .map(|(i, q)| followup::Turn {
                    question: q.to_string(),
                    answer: if i == last { answer.to_string() } else { String::new() },
                })
                .collect();
            let t0 = std::time::Instant::now();
            let q = engine.complete_question(&turns, followup, "medgemma2").await.unwrap();
            println!("{:4.1}s  {followup}  =>  {q}", t0.elapsed().as_secs_f32());
            let low = q.to_lowercase();
            if !expected.iter().all(|w| low.contains(w))
                || unexpected.iter().any(|w| low.contains(w))
                || is_dose_query(&q) != dose
            {
                wrong.push(format!("{followup} => {q}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn only_a_clear_yes_counts_as_an_answer() {
        assert!(is_yes_verdict(r#"{"verdict": "yes"}"#));
        for reply in [r#"{"verdict": "no"}"#, r#"{"verdict": "y"#, "yes", ""] {
            assert!(!is_yes_verdict(reply), "{reply}");
        }
    }

    /// Needs a running Ollama with medgemma2: cargo test excerpts_check -- --ignored
    #[tokio::test]
    #[ignore]
    async fn excerpts_check_tells_an_answer_from_a_related_topic() {
        let excerpts = "[1] NOGG Osteoporosis 2022 (2022) — Pharmacological treatment options:\n\
            Fracture risk assessment, patient suitability and preference and cost-effectiveness should inform \
            the choice of drug treatment. In most people at risk of fragility fracture, anti-resorptive therapy \
            is the first-line option (strong recommendation).\n\n";
        let engine = EngineManager::new(PathBuf::from("."));
        for (question, expected) in [
            ("Як лікувати перелом стегнової кістки?", false),
            ("Яка терапія першої лінії при ризику остеопоротичних переломів?", true),
        ] {
            let got = engine
                .excerpts_answer_question(question, excerpts, "medgemma2")
                .await
                .unwrap();
            assert_eq!(got, expected, "{question}");
        }
    }
}
