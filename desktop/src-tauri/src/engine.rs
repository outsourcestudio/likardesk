use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const BIOMED_MODEL: &str = "embeddinggemma-biomed";
pub const GEN_MODEL: &str = "medgemma2";
const SYSTEM_OLLAMA_URL: &str = "http://127.0.0.1:11434";
const PRIVATE_OLLAMA_PORT: u16 = 18434;
const PRIVATE_OLLAMA_URL: &str = "http://127.0.0.1:18434";

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub engine_running: bool,
    pub engine_mode: String, // "system" | "embedded" | "missing" | "stopped"
    pub base_url: String,
    pub biomed_available: bool,
    pub medgemma2_available: bool,
    pub installed_models: Vec<String>,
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

#[derive(Debug, Deserialize)]
struct TagsResponse {
    models: Option<Vec<TagModel>>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct EmbedResponse {
    embeddings: Vec<Vec<f32>>,
}

#[derive(Debug, Deserialize)]
struct PullChunk {
    status: Option<String>,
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
}

impl EngineManager {
    pub fn new() -> Self {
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

    async fn probe_url(&self, url: &str) -> Option<Vec<String>> {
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
        let names = data
            .models
            .unwrap_or_default()
            .into_iter()
            .map(|m| m.name.split(':').next().unwrap_or(&m.name).to_string())
            .collect();
        Some(names)
    }

    fn locate_ollama_binary(resource_dir: Option<&Path>) -> Option<PathBuf> {
        let bin_name = if cfg!(target_os = "windows") {
            "ollama.exe"
        } else {
            "ollama"
        };

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(res) = resource_dir {
            candidates.push(res.join("ollama").join(bin_name));
            candidates.push(res.join(bin_name));
        }

        if cfg!(target_os = "macos") {
            candidates.push(PathBuf::from("/Applications/Ollama.app/Contents/Resources/ollama"));
            candidates.push(PathBuf::from("/usr/local/bin/ollama"));
            candidates.push(PathBuf::from("/opt/homebrew/bin/ollama"));
        } else if cfg!(target_os = "windows") {
            if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
                candidates.push(PathBuf::from(local_app).join("Programs").join("Ollama").join("ollama.exe"));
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

        // Last resort: rely on PATH lookup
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

    pub async fn ensure_started(
        &self,
        app_data_dir: &Path,
        resource_dir: Option<&Path>,
    ) -> EngineStatus {
        // 1. Reuse already-running private engine if alive
        if let Some(models) = self.probe_url(PRIVATE_OLLAMA_URL).await {
            let mut inner = self.state.lock().unwrap();
            inner.base_url = PRIVATE_OLLAMA_URL.to_string();
            inner.mode = "embedded".to_string();
            return build_status(true, "embedded", PRIVATE_OLLAMA_URL, models, "Вбудований локальний рушій активний.");
        }

        // 2. Reuse already-running system Ollama (11434) to avoid duplicating GBs of models
        if let Some(models) = self.probe_url(SYSTEM_OLLAMA_URL).await {
            let mut inner = self.state.lock().unwrap();
            inner.base_url = SYSTEM_OLLAMA_URL.to_string();
            inner.mode = "system".to_string();
            return build_status(true, "system", SYSTEM_OLLAMA_URL, models, "Підключено до локального рушія (моделі не дублюються).");
        }

        // 3. Spawn private isolated `ollama serve` on 127.0.0.1:18434
        let Some(bin_path) = Self::locate_ollama_binary(resource_dir) else {
            let mut inner = self.state.lock().unwrap();
            inner.mode = "missing".to_string();
            return build_status(
                false,
                "missing",
                PRIVATE_OLLAMA_URL,
                vec![],
                "Локальний AI-рушій не знайдено у пакеті. Для dev-режиму встановіть Ollama >= 0.40.22 або покладіть бінарник у resources/ollama/.",
            );
        };

        let models_dir = app_data_dir.join("models");
        let _ = std::fs::create_dir_all(&models_dir);

        let mut cmd = Command::new(&bin_path);
        cmd.arg("serve")
            .env("OLLAMA_HOST", format!("127.0.0.1:{}", PRIVATE_OLLAMA_PORT))
            .env("OLLAMA_MODELS", &models_dir)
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
                            "Вбудований локальний рушій запущено (ізольовано від системи).",
                        );
                    }
                }

                build_status(
                    false,
                    "stopped",
                    PRIVATE_OLLAMA_URL,
                    vec![],
                    "Рушій запущено, але порт 18434 не відповів за 10 с.",
                )
            }
            Err(e) => build_status(
                false,
                "stopped",
                PRIVATE_OLLAMA_URL,
                vec![],
                &format!("Не вдалося запустити локальний рушій: {}", e),
            ),
        }
    }

    pub async fn status(&self) -> EngineStatus {
        let (url, mode) = {
            let inner = self.state.lock().unwrap();
            (inner.base_url.clone(), inner.mode.clone())
        };
        if let Some(models) = self.probe_url(&url).await {
            let m = if mode == "stopped" { "system" } else { &mode };
            return build_status(true, m, &url, models, "Локальний рушій готовий до роботи.");
        }
        // Fallback probe of 11434 if private port wasn't active
        if url != SYSTEM_OLLAMA_URL {
            if let Some(models) = self.probe_url(SYSTEM_OLLAMA_URL).await {
                let mut inner = self.state.lock().unwrap();
                inner.base_url = SYSTEM_OLLAMA_URL.to_string();
                inner.mode = "system".to_string();
                return build_status(true, "system", SYSTEM_OLLAMA_URL, models, "Підключено до локального рушія.");
            }
        }
        build_status(false, &mode, &url, vec![], "Локальний AI-рушій зупинено.")
    }

    pub async fn pull_model(&self, app: &AppHandle, model_name: &str) -> Result<EngineStatus, String> {
        let url = format!("{}/api/pull", self.base_url());
        let resp = self
            .client
            .post(&url)
            .json(&serde_json::json!({ "model": model_name, "stream": true }))
            .send()
            .await
            .map_err(|e| format!("Помилка з'єднання з локальним рушієм: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Рушій повернув помилку HTTP {}", resp.status()));
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();

        while let Some(chunk_res) = stream.next().await {
            let bytes = chunk_res.map_err(|e| format!("Помилка завантаження: {}", e))?;
            buf.push_str(&String::from_utf8_lossy(&bytes));

            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf = buf[pos + 1..].to_string();
                if line.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<PullChunk>(&line) {
                    if let Some(err) = parsed.error {
                        return Err(format!("Помилка завантаження моделі: {}", err));
                    }
                    let completed = parsed.completed.unwrap_or(0);
                    let total = parsed.total.unwrap_or(0);
                    let percent = if total > 0 {
                        ((completed as f64 / total as f64) * 100.0).min(100.0) as f32
                    } else {
                        0.0
                    };
                    let status = parsed.status.unwrap_or_else(|| "Завантаження...".to_string());
                    let done = status == "success";
                    let _ = app.emit(
                        "model-pull-progress",
                        PullProgressEvent {
                            model: model_name.to_string(),
                            status,
                            completed,
                            total,
                            percent,
                            done,
                        },
                    );
                }
            }
        }

        Ok(self.status().await)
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
                .map_err(|e| format!("Помилка запиту ембеддингів: {}", e))?;

            if !resp.status().is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("Помилка /api/embed: {}", body));
            }
            let parsed: EmbedResponse = resp
                .json()
                .await
                .map_err(|e| format!("Помилка розбору відповіді /api/embed: {}", e))?;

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
                "model": GEN_MODEL,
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
            .map_err(|e| format!("MedGemma 2 request failed: {}", e))?;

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
        lang_name: &str,
    ) -> Result<String, String> {
        let system_prompt = format!(
            "You are MedGemma 2, a local offline biomedical reference assistant for physicians. Respond clearly, concisely, and systematically in {lang}.\n\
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
                "model": GEN_MODEL,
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
            .map_err(|e| format!("MedGemma 2 request failed: {}", e))?;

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

fn build_status(
    running: bool,
    mode: &str,
    url: &str,
    models: Vec<String>,
    msg: &str,
) -> EngineStatus {
    let biomed_available = models.iter().any(|m| m == BIOMED_MODEL);
    let medgemma2_available = models.iter().any(|m| m == GEN_MODEL);
    EngineStatus {
        engine_running: running,
        engine_mode: mode.to_string(),
        base_url: url.to_string(),
        biomed_available,
        medgemma2_available,
        installed_models: models,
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
