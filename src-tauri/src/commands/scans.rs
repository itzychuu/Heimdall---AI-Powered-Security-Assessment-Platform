use serde::Serialize;
use tauri::AppHandle;

use crate::scans::models::{ScanConfig, ScanResult};
use crate::scans::runner;
use crate::scans::store;

#[derive(Debug, Serialize)]
pub struct ScanExecutionResult {
    pub scan: ScanResult,
}

#[tauri::command]
pub async fn start_scan(
    app: AppHandle,
    config: ScanConfig,
) -> Result<ScanExecutionResult, String> {
    let custom_tool = if crate::tools::registry::get_tool(&config.tool_id).is_none() {
        let conn = crate::data::get_connection(&app)?;
        crate::data::workspace::get_custom_tool(&conn, &config.tool_id)?
    } else {
        None
    };

    let result = tauri::async_runtime::spawn_blocking(move || match custom_tool {
        Some(custom) => {
            let flag = if custom.target_strategy == "flag" && !custom.target_flag.is_empty() {
                Some(custom.target_flag.as_str())
            } else {
                None
            };
            runner::run_with_command(&config, &custom.name, &custom.command, flag)
        }
        None => runner::run(&config),
    })
    .await
    .map_err(|error| {
        format!(
            "Scan execution task failed: {}",
            error
        )
    })??;

    store::save_scan(&app, &result)?;

    Ok(ScanExecutionResult {
        scan: result,
    })
}

#[tauri::command]
pub async fn get_scan(
    app: AppHandle,
    scan_id: String,
) -> Result<Option<ScanResult>, String> {
    store::get_scan(&app, &scan_id)
}

#[tauri::command]
pub async fn list_scans(
    app: AppHandle,
) -> Result<Vec<ScanResult>, String> {
    store::list_scans(&app)
}

#[tauri::command]
pub async fn delete_scan(
    app: AppHandle,
    scan_id: String,
) -> Result<bool, String> {
    store::delete_scan(&app, &scan_id)
}