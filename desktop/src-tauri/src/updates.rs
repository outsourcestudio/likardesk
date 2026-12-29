//! New versions of the application and new articles of the specialty sets. Both are looked for on
//! GitHub, at most once a day, and nothing is installed until the user asks for it.

use crate::catalog::{Catalog, CATALOG_URL};
use crate::{AppState, UiText};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Update, UpdaterExt};
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Default, Serialize)]
pub struct UpdateNews {
    /// The new version of the application
    pub version: Option<String>,
    /// The list of sets has changed
    pub packs_changed: bool,
}

/// The public half of the key the updates are signed with. Without it the application has no updates.
pub fn public_key(app: &AppHandle) -> String {
    let updater = app.config().plugins.0.get("updater");
    updater.and_then(|u| u["pubkey"].as_str()).unwrap_or_default().to_string()
}

/// Where the list of sets is; a development build can be pointed at a test server
pub fn catalog_url() -> String {
    let test = if cfg!(debug_assertions) { std::env::var("LIKARDESK_PACKS_URL").ok() } else { None };
    test.unwrap_or(CATALOG_URL.to_string())
}

pub fn automatic(state: &AppState) -> bool {
    state.db.get_setting("updates_auto").as_deref() != Some("false")
}

/// A version that was found is asked about at every start, otherwise a day must pass.
/// A clock that was set back must not stop the checks.
fn is_due(now: i64, last: Option<i64>, found: bool) -> bool {
    found || last.is_none_or(|last| now - last >= DAY || now < last)
}

/// The Microsoft Store updates its copy by itself, and that folder is read-only
fn from_store() -> bool {
    cfg!(windows) && std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("\\WindowsApps\\"))
}

/// macOS runs an application opened from a disk image or from Downloads out of a read-only place
fn must_be_moved(executable: &str) -> bool {
    executable.starts_with("/Volumes/") || executable.contains("/AppTranslocation/")
}

async fn newer_version(app: &AppHandle) -> Result<Option<Update>, String> {
    if from_store() {
        return Ok(None);
    }
    let engine = app_engine(app);
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(30))
        // On Windows the application ends here, without the usual exit events
        .on_before_exit({
            let app = app.clone();
            move || {
                engine.shutdown();
                app.cleanup_before_exit();
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    let mut update = updater.check().await.map_err(|e| e.to_string())?;
    if let Some(update) = &mut update {
        update.timeout = None; // the limit was for the check, the download takes longer
    }
    Ok(update)
}

fn app_engine(app: &AppHandle) -> std::sync::Arc<crate::EngineManager> {
    use tauri::Manager;
    app.state::<AppState>().engine.clone()
}

/// Downloads the list of sets if it has changed. True when it has.
pub async fn refresh_catalog(app: &AppHandle, state: &AppState) -> Result<bool, String> {
    let key = public_key(app);
    if key.is_empty() {
        return Ok(false);
    }
    let known = state.catalog.read().unwrap().as_ref().map(|c| c.revision);
    let client = &state.engine.client;
    let new = Catalog::fetch(client, &catalog_url(), &state.app_data_dir, &key, known).await?;
    let changed = new.is_some();
    if changed {
        *state.catalog.write().unwrap() = new;
    }
    Ok(changed)
}

/// `asked`: the user pressed the button, so the check is made in any case and errors are reported
#[tauri::command]
pub async fn check_updates(app: AppHandle, state: State<'_, AppState>, asked: bool) -> Result<UpdateNews, String> {
    let now = chrono::Utc::now().timestamp();
    let last = state.db.get_setting("updates_checked_at").and_then(|s| s.parse().ok());
    let found = state.db.get_setting("updates_found").as_deref() == Some("true");
    if public_key(&app).is_empty() || !asked && !(automatic(&state) && is_due(now, last, found)) {
        return if asked { Err(UiText::new("updates_failed").into()) } else { Ok(UpdateNews::default()) };
    }
    let (update, packs) = tokio::join!(newer_version(&app), refresh_catalog(&app, &state));
    if asked && (update.is_err() || packs.is_err()) {
        return Err(UiText::new("updates_failed").into());
    }
    if let Ok(update) = &update {
        state.db.set_setting("updates_checked_at", &now.to_string())?;
        state.db.set_setting("updates_found", &update.is_some().to_string())?;
    }
    let update = update.ok().flatten();
    let version = update.as_ref().map(|u| u.version.clone());
    *state.app_update.lock().await = update;
    Ok(UpdateNews { version, packs_changed: packs.unwrap_or(false) })
}

/// Downloads the version found by `check_updates`, installs it and starts it.
#[tauri::command]
pub async fn install_app_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    if must_be_moved(&executable.to_string_lossy()) {
        return Err(UiText::new("update_move_app").into());
    }
    // A restart would cut off the installation of a set
    let _no_pack = state.pack_install_lock.try_lock().map_err(|_| UiText::new("update_busy"))?;
    let update = state.app_update.lock().await;
    let update = update.as_ref().ok_or(UiText::new("updates_failed"))?;

    let mut ready = 0;
    let bytes = update
        .download(
            |part, all| {
                ready += part;
                let percent = all.map(|all| ready as f64 / all.max(1) as f64 * 100.0);
                let _ = app.emit("app-update-progress", percent);
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    update.install(bytes).map_err(|e| e.to_string())?;
    state.engine.shutdown();
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub async fn set_auto_updates(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    state.db.set_setting("updates_auto", if on { "true" } else { "false" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_is_asked_once_a_day() {
        assert!(is_due(1_000_000, None, false));
        assert!(!is_due(1_000_000, Some(1_000_000 - DAY + 1), false));
        assert!(is_due(1_000_000, Some(1_000_000 - DAY), false));
        assert!(is_due(1_000_000, Some(1_000_000 - 5), true), "a found version is offered again");
        assert!(is_due(1_000_000, Some(2_000_000), false), "the clock was set back");
    }

    #[test]
    fn an_app_opened_from_the_disk_image_cannot_replace_itself() {
        assert!(must_be_moved("/Volumes/LikarDesk/LikarDesk.app/Contents/MacOS/likardesk"));
        assert!(must_be_moved("/private/var/folders/x/AppTranslocation/1/d/LikarDesk.app/Contents/MacOS/likardesk"));
        assert!(!must_be_moved("/Applications/LikarDesk.app/Contents/MacOS/likardesk"));
    }
}
