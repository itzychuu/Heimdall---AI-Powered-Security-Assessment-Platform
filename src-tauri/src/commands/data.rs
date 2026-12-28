use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::data;

const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub nvd_api_key: String,
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| {
            format!(
                "Failed to resolve Heimdall application data directory: {}",
                error
            )
        })?;

    fs::create_dir_all(&app_data_dir).map_err(|error| {
        format!(
            "Failed to create Heimdall application data directory: {}",
            error
        )
    })?;

    Ok(app_data_dir.join(SETTINGS_FILE))
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    let path = settings_path(&app)?;
    if !path.exists() {
        return Ok(AppSettings::default());
    }

    let contents = fs::read_to_string(&path).map_err(|error| {
        format!("Failed to read settings store: {}", error)
    })?;

    if contents.trim().is_empty() {
        return Ok(AppSettings::default());
    }

    serde_json::from_str(&contents).map_err(|error| {
        format!("Failed to parse settings store: {}", error)
    })
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let path = settings_path(&app)?;
    let sanitized = AppSettings {
        nvd_api_key: settings.nvd_api_key.trim().to_string(),
    };

    let contents = serde_json::to_string_pretty(&sanitized).map_err(|error| {
        format!("Failed to serialize settings store: {}", error)
    })?;

    fs::write(&path, contents).map_err(|error| {
        format!("Failed to write settings store: {}", error)
    })?;

    Ok(sanitized)
}

#[tauri::command]
pub async fn sync_nvd_data(
    app: AppHandle,
    api_key: String,
) -> Result<usize, String> {
    let trimmed_key = api_key.trim().to_string();
    if trimmed_key.is_empty() {
        return Err("NVD API key cannot be empty.".to_string());
    }

    // Run on a dedicated thread so rusqlite::Connection (!Sync) does not cross
    // a Send async boundary and block_on executes outside Tokio's worker pool.
    let worker = std::thread::spawn(move || {
        let conn = data::get_connection(&app)?;
        tauri::async_runtime::block_on(
            data::nvd_sync::incremental_sync(&trimmed_key, &conn),
        )
    });

    tauri::async_runtime::spawn_blocking(move || {
        worker
            .join()
            .map_err(|_| "NVD sync worker thread panicked.".to_string())?
    })
    .await
    .map_err(|error| format!("NVD sync task failed: {}", error))?
}
