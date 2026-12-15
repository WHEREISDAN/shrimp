use std::sync::Arc;

use serde_json::Value;
use tauri::State;

use super::CommandError;
use crate::app::window::PreviousApp;
use crate::settings::{
    HistoryStorage, KnownApp, Settings, SettingsError, SettingsStore, app_formats,
};
use crate::storage::{Database, stats};

#[tauri::command]
pub fn get_settings(settings: State<'_, Arc<SettingsStore>>) -> Settings {
    settings.get()
}

/// Applies a JSON merge patch, e.g. `{"ai": {"cleanup": "medium"}}`, and
/// returns the saved settings. Also emitted as `settings://changed`.
#[tauri::command]
pub fn update_settings(
    patch: Value,
    settings: State<'_, Arc<SettingsStore>>,
) -> Result<Settings, CommandError> {
    // The webview may turn saving off. Only the native picker can enable it.
    if !patch["privacy"]["originalRecordingsFolder"].is_null() {
        return Err(CommandError::new(
            "invalid",
            crate::t!("notice.history.originalFolderFailed"),
        ));
    }
    settings.update(&patch).map_err(settings_error)
}

#[tauri::command]
pub async fn choose_original_recordings_folder(
    window: tauri::WebviewWindow,
    settings: State<'_, Arc<SettingsStore>>,
) -> Result<Settings, CommandError> {
    let before = settings.get();
    if before.privacy.history == HistoryStorage::Never {
        return Ok(before);
    }
    // AppKit needs the parent window and the sheet created on the main thread.
    let (send, receive) = tokio::sync::oneshot::channel();
    let failed = || CommandError::new("platform", crate::t!("notice.history.originalFolderFailed"));
    window
        .clone()
        .run_on_main_thread(move || {
            let mut dialog = rfd::AsyncFileDialog::new()
                .set_parent(&window)
                .set_can_create_directories(true);
            if let Some(folder) = before.privacy.original_recordings_folder {
                dialog = dialog.set_directory(folder);
            }
            let _ = send.send(dialog.pick_folder());
        })
        .map_err(|_| failed())?;
    let Some(folder) = receive.await.map_err(|_| failed())?.await else {
        return Ok(settings.get());
    };
    settings
        .choose_original_folder(before.revision, folder.path())
        .map_err(settings_error)
}

fn settings_error(error: SettingsError) -> CommandError {
    match error {
        SettingsError::Invalid(message) => CommandError::new("invalid", message),
        SettingsError::Io(error) => CommandError::new("io", error),
    }
}

/// The apps Style › Formatting per app offers (FMT-15): the app in front
/// before Shrimp's window opened, then the apps dictated into.
#[tauri::command]
pub async fn get_format_apps(
    database: State<'_, Arc<Database>>,
    previous: State<'_, PreviousApp>,
) -> Result<Vec<KnownApp>, CommandError> {
    let database = Arc::clone(&database);
    let dictated =
        tauri::async_runtime::spawn_blocking(move || database.with(|db| stats::apps(db)))
            .await
            .map_err(|err| CommandError::new("storage", err))?
            .map_err(|err| CommandError::new("storage", err))?;
    Ok(app_formats::candidates(
        previous.get(),
        dictated.into_iter().map(|app| (app.app_id, app.name)),
        previous.own_ids(),
    ))
}
