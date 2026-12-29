mod catalog;
mod db;
mod dose_guard;
mod engine;
mod engine_package;
mod export;
mod followup;
mod hardware;
mod ingest_pdf;
mod ingest_pmc;
mod jats_tables;
mod name_match;
mod plain_math;
mod ready_vectors;
mod ui_text;
mod updates;

use catalog::Catalog;
use db::{DocDetail, DocSummary, LibraryDb, LibraryStats, NewChunk, NewDocument, SearchHit};
use dose_guard::{is_dose_query, mask_doses};
use name_match::NameMatcher;
use plain_math::plain_math;
use engine::{query_prefix, EngineManager, EngineStatus, BIOMED_MODEL, DEFAULT_GEN_MODEL};
use hardware::{detect_hardware, HardwareInfo};
use ingest_pdf::{extract_ephemeral_case_file, parse_local_file, EphemeralCaseDoc};
use ingest_pmc::fetch_and_parse_pmc;
use ready_vectors::ReadyVectors;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use ui_text::UiText;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

pub struct AppState {
    pub db: Arc<LibraryDb>,
    pub engine: Arc<EngineManager>,
    /// True until the engine start made at launch has finished
    pub engine_starting: Arc<AtomicBool>,
    pub app_data_dir: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub pack_install_lock: Arc<tokio::sync::Mutex<()>>,
    /// The published list of sets, if it has been downloaded
    pub catalog: std::sync::RwLock<Option<Catalog>>,
    /// The new version found by the last check
    pub app_update: tokio::sync::Mutex<Option<tauri_plugin_updater::Update>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackIndexFile {
    pub schema_version: String,
    /// See `Catalog::revision`
    pub revision: u64,
    pub packs: Vec<PackIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackIndexEntry {
    pub pack_id: String,
    pub file: String,
    pub version: String,
    pub specialty_uk: String,
    pub specialty_ru: String,
    pub specialty_en: String,
    pub doc_count: usize,
    pub licenses: HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackFullFile {
    pub pack_id: String,
    pub version: String,
    pub specialty_uk: String,
    pub specialty_ru: String,
    pub specialty_en: String,
    pub description: String,
    pub license_notice: String,
    pub documents: Vec<PackDocEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackDocEntry {
    pub pmcid: String,
    pub doi: String,
    pub short: String,
    pub year: Option<i32>,
    pub condition: String,
    pub title: String,
    pub journal: String,
    pub license: String,
    pub license_url: String,
    pub source_url: String,
    pub xml_api_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppOverview {
    pub hardware: HardwareInfo,
    pub engine: EngineStatus,
    pub engine_starting: bool,
    pub nvidia_installed: bool,
    pub engine_bundled: bool,
    pub stats: LibraryStats,
    pub hai_def_accepted: bool,
    pub onboarding_completed: bool,
    pub ui_lang: Option<String>,
    pub system_langs: Vec<String>,
    pub packs: Vec<PackIndexEntry>,
    pub pack_changes: HashMap<String, PackChanges>,
    pub version: String,
    pub updates_auto: bool,
}

/// What an update of an installed set would do
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PackChanges {
    /// Articles that were not in the set when it was installed
    pub added: usize,
    /// Installed articles that the set no longer has: withdrawn or replaced
    pub removed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackInstallProgress {
    pub pack_id: String,
    pub current: usize,
    pub total: usize,
    pub percent: f64,
    pub doc_short: String,
    pub status: UiText,
    pub done: bool,
}

/// `current` counts from 1 and is still being worked on; `share` is its finished part, 0 to 1.
fn pack_percent(current: usize, total: usize, share: f64) -> f64 {
    ((current as f64 - 1.0 + share) / total.max(1) as f64 * 100.0).clamp(0.0, 100.0)
}

fn indexing_status(ready: usize, all: usize) -> UiText {
    UiText::new("step_indexing").arg("n", format!("{ready} / {all}"))
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallPackResult {
    pub stats: LibraryStats,
    pub installed_now: usize,
    pub already_present: usize,
    pub failed: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportFileResult {
    pub file_name: String,
    pub ok: bool,
    pub doc_id: Option<String>,
    pub chunks: usize,
    pub warning: Option<UiText>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub elapsed_ms: u128,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RagResponse {
    pub query: String,
    pub answer: String,
    /// The question is about a dose: no AI text, only verbatim quotes are shown.
    pub dose_only: bool,
    /// How many doses written by the model were masked in `answer`.
    pub masked_doses: usize,
    /// False when the quotes found are only about a related topic: the interface warns.
    pub sources_answer: bool,
    pub elapsed_ms: u128,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirectChatResponse {
    pub query: String,
    pub answer: String,
    /// The question is about a dose: no AI text, only verbatim quotes are shown.
    pub dose_only: bool,
    /// How many doses written by the model were masked in `answer`.
    pub masked_doses: usize,
    pub elapsed_ms: u128,
}

fn lang_code_to_name(code: &str) -> &'static str {
    match code {
        "uk" => "Ukrainian",
        "fr" => "French",
        "es" => "Spanish",
        "de" => "German",
        "it" => "Italian",
        "cs" => "Czech",
        "bg" => "Bulgarian",
        "pl" => "Polish",
        "tr" => "Turkish",
        "pt" => "Portuguese",
        "zh-CN" | "zh" => "Simplified Chinese",
        "ja" => "Japanese",
        "th" => "Thai",
        "id" => "Indonesian",
        "ko" => "Korean",
        "vi" => "Vietnamese",
        "ro" => "Romanian",
        "nl" => "Dutch",
        "hi" => "Hindi",
        "ar" => "Arabic",
        "he" => "Hebrew",
        _ => "English",
    }
}

fn locate_packs_dir(resource_dir: Option<&PathBuf>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(res) = resource_dir {
        candidates.push(res.join("packs"));
        candidates.push(res.join("_up_").join("_up_").join("packs"));
        candidates.push(res.clone());
    }
    // Dev mode: running from desktop/src-tauri or desktop/
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("packs"));
        candidates.push(cwd.join("..").join("packs"));
        candidates.push(cwd.join("..").join("..").join("packs"));
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest_dir.join("..").join("..").join("packs"));

    for c in candidates {
        if c.join("index.json").exists() {
            return Some(c);
        }
    }
    None
}

fn bundled_index(resource_dir: Option<&PathBuf>) -> Result<PackIndexFile, String> {
    let dir = locate_packs_dir(resource_dir)
        .ok_or_else(|| "The preset list packs/index.json is missing.".to_string())?;
    let raw = std::fs::read_to_string(dir.join("index.json"))
        .map_err(|e| format!("Cannot read packs/index.json: {}", e))?;
    serde_json::from_str(&raw).map_err(|e| format!("Cannot parse packs/index.json: {}", e))
}

fn bundled_pack(resource_dir: Option<&PathBuf>, pack_id: &str) -> Result<PackFullFile, String> {
    let dir = locate_packs_dir(resource_dir)
        .ok_or_else(|| "The presets folder packs/ is missing.".to_string())?;
    let path = dir.join(format!("{}.json", pack_id));
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("Cannot open the preset {}: {}", pack_id, e))?;
    serde_json::from_str(&raw).map_err(|e| format!("Cannot parse the preset {}: {}", pack_id, e))
}

impl PackIndexEntry {
    fn of(pack: &PackFullFile) -> Self {
        let mut licenses = HashMap::new();
        for d in &pack.documents {
            *licenses.entry(d.license.clone()).or_insert(0) += 1;
        }
        Self {
            pack_id: pack.pack_id.clone(),
            file: format!("{}.json", pack.pack_id),
            version: pack.version.clone(),
            specialty_uk: pack.specialty_uk.clone(),
            specialty_ru: pack.specialty_ru.clone(),
            specialty_en: pack.specialty_en.clone(),
            doc_count: pack.documents.len(),
            licenses,
        }
    }
}

impl AppState {
    /// Reads the published sets, when they are newer than those inside the application
    fn newer_packs<T>(&self, read: impl FnOnce(&[PackFullFile]) -> T) -> Option<T> {
        let bundled = bundled_index(self.resource_dir.as_ref()).map_or(0, |i| i.revision);
        let catalog = self.catalog.read().unwrap();
        catalog.as_ref().filter(|c| c.revision > bundled).map(|c| read(&c.packs))
    }

    fn pack_index(&self) -> Result<Vec<PackIndexEntry>, String> {
        match self.newer_packs(|packs| packs.iter().map(PackIndexEntry::of).collect()) {
            Some(index) => Ok(index),
            None => Ok(bundled_index(self.resource_dir.as_ref())?.packs),
        }
    }

    fn pack(&self, pack_id: &str) -> Result<PackFullFile, String> {
        let newer = self.newer_packs(|packs| packs.iter().find(|p| p.pack_id == pack_id).cloned());
        newer.flatten().map_or_else(|| bundled_pack(self.resource_dir.as_ref(), pack_id), Ok)
    }

    /// Search vectors made in advance for this set with the installed model: those inside the
    /// application, or the published ones. Without them the vectors are computed here.
    async fn ready_vectors(&self, pack_id: &str, model_digest: &str) -> Option<ReadyVectors> {
        let bundled = locate_packs_dir(self.resource_dir.as_ref())
            .and_then(|dir| ReadyVectors::load(&dir, pack_id, model_digest));
        if bundled.is_some() && self.newer_packs(|_| ()).is_none() {
            return bundled;
        }
        let published = async {
            let name = ready_vectors::file_name(pack_id, model_digest)?;
            let file = self.catalog.read().unwrap().as_ref()?.ready_file(&name)?.clone();
            let bytes = file.fetch(&self.engine.client, &updates::catalog_url()).await.ok()?;
            ReadyVectors::parse(&bytes, model_digest)
        };
        published.await.or(bundled)
    }

    /// Changes of the installed sets since their installation
    fn pack_changes(&self, index: &[PackIndexEntry], stats: &LibraryStats) -> HashMap<String, PackChanges> {
        let installed = index.iter().filter(|p| stats.installed_packs.contains_key(&p.pack_id));
        let changes = installed.filter_map(|p| {
            let listed = self.pack(&p.pack_id).ok()?;
            let present = self.db.pack_documents(&p.pack_id).ok()?;
            let known = self.db.get_setting(&known_articles_key(&p.pack_id));
            Some((p.pack_id.clone(), changes_of(&listed, &present, known.as_deref())))
        });
        changes.filter(|(_, c)| *c != PackChanges::default()).collect()
    }
}

fn known_articles_key(pack_id: &str) -> String {
    format!("known_articles:{pack_id}")
}

/// `known` names the articles the set had when it was last installed. One that is known but absent
/// failed to download or was deleted by the user: that is no news.
fn changes_of(listed: &PackFullFile, present: &[String], known: Option<&str>) -> PackChanges {
    let known: Option<Vec<&str>> = known.map(|k| k.split(' ').collect());
    let is_news = |id: &str| known.as_ref().is_some_and(|k| !k.contains(&id)) && !present.iter().any(|p| p == id);
    PackChanges {
        added: listed.documents.iter().filter(|d| is_news(&d.pmcid)).count(),
        removed: present.iter().filter(|id| !listed.documents.iter().any(|d| d.pmcid == **id)).count(),
    }
}

fn current_gen_model(db: &LibraryDb) -> String {
    db.get_setting("active_gen_model")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_GEN_MODEL.to_string())
}

fn current_custom_models_dir(db: &LibraryDb) -> Option<PathBuf> {
    db.get_setting("models_dir")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

#[cfg(any(target_os = "macos", test))]
fn parse_apple_languages(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim().trim_end_matches(',').trim();
        if trimmed.is_empty() || trimmed == "(" || trimmed == ")" {
            continue;
        }
        let cleaned = trimmed.trim_matches('"').trim();
        if !cleaned.is_empty() {
            out.push(cleaned.to_string());
        }
    }
    out
}

fn detect_system_langs() -> Vec<String> {
    let mut langs: Vec<String> = Vec::new();

    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
        {
            if output.status.success() {
                if let Ok(text) = String::from_utf8(output.stdout) {
                    langs.extend(parse_apple_languages(&text));
                }
            }
        }
    }

    for var in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            for part in val.split(':') {
                let cleaned = part.split('.').next().unwrap_or("").split('@').next().unwrap_or("").trim();
                if !cleaned.is_empty() && cleaned != "C" && cleaned != "POSIX" {
                    let bcp47 = cleaned.replace('_', "-");
                    if !langs.iter().any(|x| x.eq_ignore_ascii_case(&bcp47)) {
                        langs.push(bcp47);
                    }
                }
            }
        }
    }

    langs
}

#[tauri::command]
async fn get_overview(app: AppHandle, state: State<'_, AppState>) -> Result<AppOverview, String> {
    // Read before the status: a start that ends in between is announced by "engine-ready"
    let engine_starting = state.engine_starting.load(Ordering::SeqCst);
    let hardware = detect_hardware();
    let gen_model = current_gen_model(&state.db);
    let engine = state.engine.status(&gen_model).await;
    let stats = state.db.stats()?;
    let hai_def_accepted = state.db.get_setting("hai_def_accepted").as_deref() == Some("true");
    let onboarding_completed = state.db.get_setting("onboarding_completed").as_deref() == Some("true");
    let ui_lang = state
        .db
        .get_setting("ui_lang")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let system_langs = detect_system_langs();
    let packs = state.pack_index().unwrap_or_default();
    let pack_changes = state.pack_changes(&packs, &stats);
    Ok(AppOverview {
        hardware,
        engine,
        engine_starting,
        nvidia_installed: engine_package::nvidia_installed(&state.app_data_dir.join("engine")),
        engine_bundled: engine_package::bundled_binary(state.resource_dir.as_deref()).is_some(),
        stats,
        hai_def_accepted,
        onboarding_completed,
        ui_lang,
        system_langs,
        packs,
        pack_changes,
        version: app.package_info().version.to_string(),
        updates_auto: updates::automatic(&state),
    })
}

#[tauri::command]
async fn accept_hai_def(state: State<'_, AppState>) -> Result<bool, String> {
    state.db.set_setting("hai_def_accepted", "true")?;
    Ok(true)
}

#[tauri::command]
async fn complete_onboarding(state: State<'_, AppState>) -> Result<bool, String> {
    state.db.set_setting("onboarding_completed", "true")?;
    Ok(true)
}

#[tauri::command]
async fn set_ui_lang(state: State<'_, AppState>, lang: String) -> Result<String, String> {
    state.db.set_setting("ui_lang", &lang)?;
    Ok(lang)
}

#[tauri::command]
async fn set_gen_model(state: State<'_, AppState>, model_name: String) -> Result<EngineStatus, String> {
    let clean = model_name.trim().to_string();
    if clean.is_empty() {
        return Err("Model name cannot be empty.".to_string());
    }
    state.db.set_setting("active_gen_model", &clean)?;
    Ok(state.engine.status(&clean).await)
}

#[tauri::command]
async fn set_models_dir(state: State<'_, AppState>, path: String) -> Result<EngineStatus, String> {
    let clean = path.trim().to_string();
    if clean.is_empty() {
        return Err("Folder path cannot be empty.".to_string());
    }
    let dir = PathBuf::from(&clean);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Cannot create or access folder '{}': {}", clean, e))?;
    state.db.set_setting("models_dir", &clean)?;
    let gen_model = current_gen_model(&state.db);
    Ok(state
        .engine
        .restart_embedded(
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            Some(&dir),
            &gen_model,
        )
        .await)
}

#[tauri::command]
async fn reset_models_dir(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    state.db.set_setting("models_dir", "")?;
    let gen_model = current_gen_model(&state.db);
    Ok(state
        .engine
        .restart_embedded(
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            None,
            &gen_model,
        )
        .await)
}

#[tauri::command]
async fn start_engine(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let gen_model = current_gen_model(&state.db);
    let custom_dir = current_custom_models_dir(&state.db);
    Ok(state
        .engine
        .ensure_started(
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            custom_dir.as_deref(),
            &gen_model,
        )
        .await)
}

#[tauri::command]
async fn install_engine(app: AppHandle, state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let gen_model = current_gen_model(&state.db);
    let custom_dir = current_custom_models_dir(&state.db);
    state
        .engine
        .install_embedded_engine(
            &app,
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            custom_dir.as_deref(),
            &gen_model,
        )
        .await
}

#[tauri::command]
async fn install_nvidia_addon(app: AppHandle, state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let gen_model = current_gen_model(&state.db);
    let custom_dir = current_custom_models_dir(&state.db);
    state
        .engine
        .install_nvidia_addon(
            &app,
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            custom_dir.as_deref(),
            &gen_model,
        )
        .await
}

#[tauri::command]
async fn pull_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_name: String,
) -> Result<EngineStatus, String> {
    if state.db.get_setting("hai_def_accepted").as_deref() != Some("true") {
        return Err("Please review and accept Google HAI-DEF terms first.".to_string());
    }
    let gen_model = current_gen_model(&state.db);
    let custom_dir = current_custom_models_dir(&state.db);
    state
        .engine
        .pull_model(
            &app,
            &state.app_data_dir,
            state.resource_dir.as_deref(),
            custom_dir.as_deref(),
            &model_name,
            &gen_model,
        )
        .await
}

#[tauri::command]
async fn delete_model(
    state: State<'_, AppState>,
    model_name: String,
) -> Result<EngineStatus, String> {
    let gen_model = current_gen_model(&state.db);
    state.engine.delete_model(&model_name, &gen_model).await
}

#[tauri::command]
async fn get_pack_details(
    state: State<'_, AppState>,
    pack_id: String,
) -> Result<PackFullFile, String> {
    state.pack(&pack_id)
}

#[tauri::command]
async fn install_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: String,
    skip_existing: Option<bool>,
) -> Result<InstallPackResult, String> {
    let _guard = state.pack_install_lock.try_lock().map_err(|_| {
        "Another preset download is already running. Please wait until it finishes.".to_string()
    })?;

    let gen_model = current_gen_model(&state.db);
    let eng = state.engine.status(&gen_model).await;
    if !eng.engine_running || !eng.biomed_available {
        return Err(UiText::new("guard_missing_search").into());
    }

    // The files with ready vectors change together with the list that has their checksums
    updates::refresh_catalog(&app, &state).await.ok();
    let ready_vectors = state.ready_vectors(&pack_id, eng.model_digest(BIOMED_MODEL)).await;
    let pack = state.pack(&pack_id)?;
    let listed: Vec<&str> = pack.documents.iter().map(|d| d.pmcid.as_str()).collect();
    state.db.set_setting(&known_articles_key(&pack_id), &listed.join(" "))?;
    let total = pack.documents.len();
    let skip_existing = skip_existing.unwrap_or(true);
    let mut errors = Vec::new();
    let mut installed_now: usize = 0;
    let mut already_present: usize = 0;

    for (idx, doc) in pack.documents.iter().enumerate() {
        let current = idx + 1;
        let report = |share: f64, status: UiText| {
            let _ = app.emit(
                "pack-install-progress",
                PackInstallProgress {
                    pack_id: pack_id.clone(),
                    current,
                    total,
                    percent: pack_percent(current, total, share),
                    doc_short: doc.short.clone(),
                    status,
                    done: false,
                },
            );
        };
        if skip_existing && state.db.has_document(&doc.pmcid) {
            let _ = state.db.link_document_to_pack(&doc.pmcid, &pack_id);
            already_present += 1;
            report(1.0, UiText::new("step_present"));
            continue;
        }

        report(0.0, UiText::new("step_fetching"));

        match fetch_and_parse_pmc(
            &state.engine.client,
            &doc.pmcid,
            &doc.xml_api_url,
            &doc.title,
            &doc.short,
            &doc.license,
            &doc.source_url,
        )
        .await
        {
            Ok(parsed) => {
                let texts: Vec<String> = parsed.chunks.iter().map(|c| c.text.clone()).collect();
                let on_progress = |ready: usize| {
                    let share = ready as f64 / texts.len().max(1) as f64;
                    report(share, indexing_status(ready, texts.len()));
                };
                let vectors = state
                    .engine
                    .embed_missing(&texts, BIOMED_MODEL, ready_vectors.as_ref(), on_progress)
                    .await;
                match vectors {
                    Ok(vecs) => {
                        let new_chunks: Vec<NewChunk> = parsed
                            .chunks
                            .into_iter()
                            .zip(vecs.into_iter())
                            .map(|(c, emb)| NewChunk {
                                section: c.section,
                                page_num: c.page_num,
                                text: c.text,
                                embedding: emb,
                            })
                            .collect();

                        let new_doc = NewDocument {
                            doc_id: doc.pmcid.clone(),
                            pack_id: Some(pack_id.clone()),
                            source_type: "preset".to_string(),
                            short: doc.short.clone(),
                            title: doc.title.clone(),
                            year: doc.year,
                            condition: doc.condition.clone(),
                            journal: doc.journal.clone(),
                            license: doc.license.clone(),
                            license_url: doc.license_url.clone(),
                            source_url: doc.source_url.clone(),
                            local_path: None,
                            full_html: parsed.full_html,
                        };
                        match state.db.upsert_document(&new_doc, &new_chunks) {
                            Ok(()) => installed_now += 1,
                            Err(e) => errors.push(format!("{}: {}", doc.short, e)),
                        }
                    }
                    Err(e) => errors.push(format!("{}: {}", doc.short, e)),
                }
            }
            Err(e) => errors.push(format!("{}: {}", doc.short, e)),
        }

        // Polite pause to respect NCBI E-utilities (3 req/sec without API key)
        tokio::time::sleep(std::time::Duration::from_millis(380)).await;
    }

    // Withdrawn and replaced articles go last, when their replacements are ready
    if errors.is_empty() {
        state.db.keep_only_in_pack(&pack_id, &listed)?;
    }

    let final_status = if errors.is_empty() {
        UiText::new("step_ready")
    } else {
        UiText::new("pack_partial").arg("n", errors.len())
    };

    let _ = app.emit(
        "pack-install-progress",
        PackInstallProgress {
            pack_id: pack_id.clone(),
            current: total,
            total,
            percent: 100.0,
            doc_short: "".to_string(),
            status: final_status,
            done: true,
        },
    );

    let stats = state.db.stats()?;
    Ok(InstallPackResult {
        stats,
        installed_now,
        already_present,
        failed: errors.len(),
        errors,
    })
}

#[tauri::command]
async fn remove_pack(state: State<'_, AppState>, pack_id: String) -> Result<LibraryStats, String> {
    state.db.delete_pack(&pack_id)?;
    state.db.stats()
}

#[tauri::command]
async fn import_local_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<ImportFileResult>, String> {
    let gen_model = current_gen_model(&state.db);
    let eng = state.engine.status(&gen_model).await;
    if !eng.engine_running || !eng.biomed_available {
        return Err(UiText::new("guard_missing_search").into());
    }

    let mut results = Vec::new();
    let total = paths.len();

    for (idx, p_str) in paths.iter().enumerate() {
        let p = PathBuf::from(p_str);
        let file_name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(p_str)
            .to_string();

        let report = |status: UiText| {
            let _ = app.emit(
                "pdf-import-progress",
                serde_json::json!({
                    "current": idx + 1,
                    "total": total,
                    "file_name": p.file_name().and_then(|s| s.to_str()).unwrap_or(p_str),
                    "status": status
                }),
            );
        };
        report(UiText::new("step_reading"));

        let parsed = match parse_local_file(&p) {
            Ok(x) => x,
            Err(e) => {
                results.push(ImportFileResult {
                    file_name,
                    ok: false,
                    doc_id: None,
                    chunks: 0,
                    warning: None,
                    error: Some(e),
                });
                continue;
            }
        };

        let texts: Vec<String> = parsed.chunks.iter().map(|c| c.text.clone()).collect();
        let on_progress = |ready: usize| report(indexing_status(ready, texts.len()));
        on_progress(0);
        match state.engine.embed_texts(&texts, BIOMED_MODEL, on_progress).await {
            Ok(vecs) => {
                let doc_id = format!("USER-{}", &uuid::Uuid::new_v4().to_string()[..8].to_uppercase());
                let n_chunks = parsed.chunks.len();
                let new_chunks: Vec<NewChunk> = parsed
                    .chunks
                    .into_iter()
                    .zip(vecs.into_iter())
                    .map(|(c, emb)| NewChunk {
                        section: c.section,
                        page_num: c.page_num,
                        text: c.text,
                        embedding: emb,
                    })
                    .collect();

                let new_doc = NewDocument {
                    doc_id: doc_id.clone(),
                    pack_id: None,
                    source_type: parsed.source_type,
                    short: parsed.short,
                    title: parsed.title,
                    year: None,
                    condition: String::new(),
                    journal: String::new(),
                    license: String::new(),
                    license_url: String::new(),
                    source_url: String::new(),
                    local_path: Some(p_str.clone()),
                    full_html: parsed.full_html,
                };

                match state.db.upsert_document(&new_doc, &new_chunks) {
                    Ok(()) => results.push(ImportFileResult {
                        file_name,
                        ok: true,
                        doc_id: Some(doc_id),
                        chunks: n_chunks,
                        warning: if parsed.is_likely_scan {
                            Some(UiText::new("scan_warning"))
                        } else {
                            None
                        },
                        error: None,
                    }),
                    Err(e) => results.push(ImportFileResult {
                        file_name,
                        ok: false,
                        doc_id: None,
                        chunks: 0,
                        warning: None,
                        error: Some(e),
                    }),
                }
            }
            Err(e) => results.push(ImportFileResult {
                file_name,
                ok: false,
                doc_id: None,
                chunks: 0,
                warning: None,
                error: Some(e),
            }),
        }
    }

    Ok(results)
}

#[tauri::command]
async fn list_documents(state: State<'_, AppState>) -> Result<Vec<DocSummary>, String> {
    state.db.list_documents()
}

#[tauri::command]
async fn get_document(state: State<'_, AppState>, doc_id: String) -> Result<DocDetail, String> {
    state.db.get_document(&doc_id)
}

/// Asks where to save the document. Returns the path, or nothing if the user cancelled.
#[tauri::command]
async fn save_document(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let doc = state.db.get_document(&doc_id)?;
    let Some(target) = app
        .dialog()
        .file()
        .set_file_name(export::file_name(&doc.summary))
        .add_filter("HTML", &["html"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = target.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, export::document_page(&doc)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn delete_document(state: State<'_, AppState>, doc_id: String) -> Result<LibraryStats, String> {
    state.db.delete_document(&doc_id)?;
    state.db.stats()
}

#[tauri::command]
async fn extract_case_file(path: String) -> Result<EphemeralCaseDoc, String> {
    extract_ephemeral_case_file(&PathBuf::from(path))
}

#[tauri::command]
async fn search_library(
    state: State<'_, AppState>,
    query: String,
    prefix_key: Option<String>,
    mrl_dim: Option<usize>,
    top_k: Option<usize>,
    selected_sources: Option<Vec<String>>,
    case_context: Option<String>,
) -> Result<SearchResponse, String> {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return Err("Empty query.".to_string());
    }
    let t0 = std::time::Instant::now();
    let prefix = query_prefix(prefix_key.as_deref().unwrap_or("clinical_guideline"));
    let embed_input = match case_context.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(ctx) => {
            let snippet: String = ctx.chars().take(1800).collect();
            format!("{}{}\nContext: {}", prefix, q_trimmed, snippet)
        }
        None => format!("{}{}", prefix, q_trimmed),
    };

    let vecs = state
        .engine
        .embed_texts(&[embed_input], BIOMED_MODEL, |_| {})
        .await?;
    let q_vec = vecs
        .first()
        .ok_or_else(|| "The model returned no query vector.".to_string())?;

    // A dose must belong to the drug that was asked about
    let names = is_dose_query(q_trimmed).then(|| NameMatcher::new(q_trimmed));
    let hits = state.db.search(
        q_vec,
        mrl_dim.unwrap_or(768),
        top_k.unwrap_or(8),
        selected_sources.as_deref(),
        names.as_ref(),
    )?;

    Ok(SearchResponse {
        query: q_trimmed.to_string(),
        elapsed_ms: t0.elapsed().as_millis(),
        hits,
    })
}

/// "And in children?" -> the complete question. The interface shows it, then asks it as usual.
#[tauri::command]
async fn complete_question(
    state: State<'_, AppState>,
    turns: Vec<followup::Turn>,
    followup: String,
) -> Result<String, String> {
    if followup.trim().is_empty() {
        return Err("Empty query.".to_string());
    }
    let gen_model = current_gen_model(&state.db);
    if !state.engine.status(&gen_model).await.active_gen_available {
        return Err(format!("MODEL_MISSING:{}", gen_model));
    }
    state.engine.complete_question(&turns, &followup, &gen_model).await
}

#[tauri::command]
async fn synthesize_rag(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    prefix_key: Option<String>,
    mrl_dim: Option<usize>,
    top_k: Option<usize>,
    selected_sources: Option<Vec<String>>,
    case_context: Option<String>,
    lang: Option<String>,
) -> Result<RagResponse, String> {
    let dose_only = is_dose_query(&query);
    let gen_model = current_gen_model(&state.db);
    let eng = state.engine.status(&gen_model).await;
    if !dose_only && !eng.active_gen_available {
        return Err(format!("MODEL_MISSING:{}", gen_model));
    }

    let t0 = std::time::Instant::now();
    let search_res = search_library(
        state.clone(),
        query.clone(),
        prefix_key,
        mrl_dim,
        Some(top_k.unwrap_or(6)),
        selected_sources,
        case_context.clone(),
    )
    .await?;

    if search_res.hits.is_empty() {
        return Err(UiText::new("err_no_hits").into());
    }

    if dose_only {
        return Ok(RagResponse {
            query,
            answer: String::new(),
            dose_only: true,
            masked_doses: 0,
            sources_answer: true,
            elapsed_ms: t0.elapsed().as_millis(),
            hits: search_res.hits,
        });
    }

    // The answer can take minutes without a graphics card, the quotes are ready now
    let _ = app.emit("answer-quotes", &search_res);

    let mut ctx = String::new();
    for (i, h) in search_res.hits.iter().enumerate() {
        let loc = match h.page_num {
            Some(p) => format!("p. {}", p),
            None => h.section.clone(),
        };
        ctx.push_str(&format!(
            "[{}] {} ({}) — {} [cos={:.3}]:\n{}\n\n",
            i + 1,
            h.short,
            h.year.map(|y| y.to_string()).unwrap_or_else(|| "local".to_string()),
            loc,
            h.score,
            h.text
        ));
    }

    let lang_name = lang_code_to_name(lang.as_deref().unwrap_or("en"));
    let sources_answer = state
        .engine
        .excerpts_answer_question(&query, &ctx, &gen_model)
        .await?;
    let answer = state
        .engine
        .chat_rag(&query, &ctx, sources_answer, case_context.as_deref(), &gen_model, lang_name)
        .await?;

    let (answer, masked_doses) = mask_doses(&plain_math(&answer));

    Ok(RagResponse {
        query,
        answer,
        dose_only: false,
        masked_doses,
        sources_answer,
        elapsed_ms: t0.elapsed().as_millis(),
        hits: search_res.hits,
    })
}

#[tauri::command]
async fn chat_direct(
    state: State<'_, AppState>,
    query: String,
    case_context: Option<String>,
    lang: Option<String>,
) -> Result<DirectChatResponse, String> {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return Err("Empty query.".to_string());
    }
    if is_dose_query(q_trimmed) {
        return Ok(DirectChatResponse {
            query: q_trimmed.to_string(),
            answer: String::new(),
            dose_only: true,
            masked_doses: 0,
            elapsed_ms: 0,
        });
    }
    let gen_model = current_gen_model(&state.db);
    let eng = state.engine.status(&gen_model).await;
    if !eng.engine_running || !eng.active_gen_available {
        return Err(format!("MODEL_MISSING:{}", gen_model));
    }
    let t0 = std::time::Instant::now();
    let lang_name = lang_code_to_name(lang.as_deref().unwrap_or("en"));
    let answer = state
        .engine
        .chat_direct(q_trimmed, case_context.as_deref(), &gen_model, lang_name)
        .await?;
    let (answer, masked_doses) = mask_doses(&plain_math(&answer));
    Ok(DirectChatResponse {
        query: q_trimmed.to_string(),
        answer,
        dose_only: false,
        masked_doses,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = Arc::new(EngineManager::new(PathBuf::from(".likardesk_data/models")));
    let engine_for_exit = Arc::clone(&engine);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from(".likardesk_data"));
            let resource_dir = app.path().resource_dir().ok();
            let db_path = app_data_dir.join("likardesk.sqlite3");
            let db = Arc::new(LibraryDb::open(&db_path)?);
            let gen_model = current_gen_model(&db);
            let custom_dir = current_custom_models_dir(&db);

            let eng_bg = Arc::clone(&engine);
            let data_bg = app_data_dir.clone();
            let res_bg = resource_dir.clone();
            let engine_starting = Arc::new(AtomicBool::new(true));
            let starting_bg = Arc::clone(&engine_starting);
            let app_bg = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = eng_bg
                    .ensure_started(&data_bg, res_bg.as_deref(), custom_dir.as_deref(), &gen_model)
                    .await;
                starting_bg.store(false, Ordering::SeqCst);
                let _ = app_bg.emit("engine-ready", ());
            });

            let catalog = Catalog::load(&app_data_dir, &updates::public_key(app.handle()));
            app.manage(AppState {
                db,
                engine,
                engine_starting,
                app_data_dir,
                resource_dir,
                pack_install_lock: Arc::new(tokio::sync::Mutex::new(())),
                catalog: std::sync::RwLock::new(catalog),
                app_update: tokio::sync::Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            accept_hai_def,
            complete_onboarding,
            set_ui_lang,
            set_gen_model,
            set_models_dir,
            reset_models_dir,
            start_engine,
            install_engine,
            install_nvidia_addon,
            pull_model,
            delete_model,
            get_pack_details,
            install_pack,
            remove_pack,
            import_local_files,
            list_documents,
            get_document,
            save_document,
            complete_question,
            delete_document,
            extract_case_file,
            search_library,
            synthesize_rag,
            chat_direct,
            updates::check_updates,
            updates::install_app_update,
            updates::set_auto_updates
        ])
        .build(tauri::generate_context!())
        .expect("error while building LikarDesk");

    app.run(move |_app_handle, event| {
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            engine_for_exit.shutdown();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_set_tells_what_an_update_would_change() {
        let mut pack = bundled_pack(None, "cardiology").unwrap();
        pack.documents.truncate(3);
        for (d, id) in pack.documents.iter_mut().zip(["A", "B", "C"]) {
            d.pmcid = id.to_string();
        }
        let present = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let changes = |added, removed| PackChanges { added, removed };
        assert_eq!(changes_of(&pack, &present(&["A", "B", "C"]), Some("A B C")), changes(0, 0));
        assert_eq!(changes_of(&pack, &present(&["A", "B", "Old"]), Some("A B Old")), changes(1, 1));
        // C failed to download the last time: the set is incomplete, not outdated
        assert_eq!(changes_of(&pack, &present(&["A", "B"]), Some("A B C")), changes(0, 0));
        assert_eq!(changes_of(&pack, &present(&["A"]), None), changes(0, 0));
    }

    #[test]
    fn parses_macos_apple_languages_output() {
        let raw = "(\n    \"uk-UA\",\n    \"en-UA\",\n    \"pl-UA\"\n)\n";
        assert_eq!(
            parse_apple_languages(raw),
            vec!["uk-UA".to_string(), "en-UA".to_string(), "pl-UA".to_string()]
        );
    }

    #[test]
    fn a_long_article_moves_the_progress_bar() {
        assert_eq!(pack_percent(1, 30, 0.0), 0.0);
        assert_eq!(pack_percent(16, 30, 0.0), 50.0);
        assert!(pack_percent(16, 30, 0.5) > pack_percent(16, 30, 0.25));
        assert_eq!(pack_percent(30, 30, 1.0), 100.0);
        assert_eq!(pack_percent(1, 0, 1.0), 100.0);
        assert_eq!(indexing_status(64, 512).args["n"], "64 / 512");
    }
}
