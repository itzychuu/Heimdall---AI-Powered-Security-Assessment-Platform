use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::data;
use crate::scans::batch::{self, BatchScanSummary, BatchToolResult, BatchToolSpec};
use crate::scans::models::{ScanConfig, ScanResult, ScanStatus, ScanType};
use crate::scans::runner;
use crate::scans::store;
use crate::tools::{detector, registry};

#[derive(Debug, Serialize)]
pub struct ScanExecutionResult {
    pub scan: ScanResult,
}

#[derive(Debug, Deserialize)]
pub struct ParallelScanRequest {
    pub target: String,
    pub project: String,
    pub tool_ids: Vec<String>,
    pub max_concurrency: Option<usize>,
}

#[tauri::command]
pub async fn run_parallel_scan(
    app: AppHandle,
    request: ParallelScanRequest,
) -> Result<BatchScanSummary, String> {
    let target = request.target.trim().to_string();
    if target.is_empty() {
        return Err("Target cannot be empty.".to_string());
    }
    let project = request.project.trim().to_string();
    if project.is_empty() {
        return Err("Project cannot be empty.".to_string());
    }
    if request.tool_ids.is_empty() {
        return Err("Select at least one tool to run.".to_string());
    }

    let custom_tools = {
        let conn = data::get_workspace_connection(&app)?;
        data::workspace::list_custom_tools(&conn).unwrap_or_default()
    };

    let mut specs = Vec::new();
    let mut seen = HashSet::new();
    for raw_id in request.tool_ids {
        let id = raw_id.trim().to_string();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        if let Some(def) = registry::get_tool(&id) {
            let detected = detector::detect(def);
            specs.push(BatchToolSpec {
                tool_id: id,
                display_name: def.name.to_string(),
                custom_command: None,
                custom_target_flag: None,
                installed: detected.installed,
            });
        } else if let Some(custom) = custom_tools.iter().find(|c| c.id == id) {
            let detected = detector::detect_command(&custom.command);
            let flag = if custom.target_strategy == "flag" && !custom.target_flag.is_empty() {
                Some(custom.target_flag.clone())
            } else {
                None
            };
            specs.push(BatchToolSpec {
                tool_id: id,
                display_name: custom.name.clone(),
                custom_command: Some(custom.command.clone()),
                custom_target_flag: flag,
                installed: detected.installed,
            });
        } else {
            specs.push(BatchToolSpec {
                tool_id: id.clone(),
                display_name: id,
                custom_command: None,
                custom_target_flag: None,
                installed: false,
            });
        }
    }

    let target_type = if target.starts_with("http://") || target.starts_with("https://") {
        ScanType::WebApplication
    } else {
        ScanType::Network
    };

    let app_for_events = app.clone();
    let target_for_batch = target.clone();
    let project_for_batch = project.clone();
    let max_concurrency = request.max_concurrency.unwrap_or(3);
    let outputs = tauri::async_runtime::spawn_blocking(move || {
        batch::execute_batch(
            &target_for_batch,
            &project_for_batch,
            target_type,
            specs,
            max_concurrency,
            move |progress| {
                let _ = app_for_events.emit("batch-scan-progress", progress);
            },
        )
    })
    .await
    .map_err(|error| format!("Parallel scan task failed: {}", error))?;

    let conn = data::get_threat_intel_connection(&app)?;
    let mut results = Vec::with_capacity(outputs.len());
    let mut all_cves = HashSet::new();
    let mut all_kevs = HashSet::new();

    for out in outputs {
        if out.skipped {
            results.push(BatchToolResult {
                tool_id: out.tool_id,
                scan_id: None,
                status: "Skipped".to_string(),
                exit_code: None,
                error: out.error,
                cve_ids: Vec::new(),
                kev_matches: Vec::new(),
            });
            continue;
        }
        match out.scan {
            Some(scan) => {
                let _ = store::save_scan(&app, &scan);
                let analysis =
                    data::cve_mapper::analyze_scan_output(&conn, &scan.stdout, &scan.stderr).ok();
                let (cve_ids, kev_matches) = match analysis {
                    Some(a) => (a.extracted_cve_ids, a.kev_matches),
                    None => (Vec::new(), Vec::new()),
                };
                for c in &cve_ids {
                    all_cves.insert(c.clone());
                }
                for k in &kev_matches {
                    all_kevs.insert(k.clone());
                }
                results.push(BatchToolResult {
                    tool_id: out.tool_id,
                    scan_id: Some(scan.scan_id),
                    status: if matches!(scan.status, ScanStatus::Completed) {
                        "Completed".to_string()
                    } else {
                        "Failed".to_string()
                    },
                    exit_code: scan.exit_code,
                    error: out.error,
                    cve_ids,
                    kev_matches,
                });
            }
            None => {
                results.push(BatchToolResult {
                    tool_id: out.tool_id,
                    scan_id: None,
                    status: "Failed".to_string(),
                    exit_code: None,
                    error: out.error,
                    cve_ids: Vec::new(),
                    kev_matches: Vec::new(),
                });
            }
        }
    }

    let mut extracted_cve_ids: Vec<String> = all_cves.into_iter().collect();
    extracted_cve_ids.sort();
    let mut kev_matches: Vec<String> = all_kevs.into_iter().collect();
    kev_matches.sort();

    Ok(BatchScanSummary {
        target,
        project,
        results,
        extracted_cve_ids,
        kev_matches,
    })
}

#[tauri::command]
pub async fn start_scan(
    app: AppHandle,
    config: ScanConfig,
) -> Result<ScanExecutionResult, String> {
    let custom_tool = if crate::tools::registry::get_tool(&config.tool_id).is_none() {
        let conn = crate::data::get_workspace_connection(&app)?;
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