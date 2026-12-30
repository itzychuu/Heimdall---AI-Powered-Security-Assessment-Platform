use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::data;
use crate::scans;

const SETTINGS_FILE: &str = "settings.json";

fn default_llm_provider() -> String {
    "local".to_string()
}

fn default_ollama_url() -> String {
    "http://127.0.0.1:11434".to_string()
}

fn default_ollama_model() -> String {
    String::new()
}

fn default_cloud_api_url() -> String {
    "https://api.openai.com/v1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub nvd_api_key: String,
    #[serde(default = "default_llm_provider")]
    pub llm_provider: String,
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    #[serde(default = "default_cloud_api_url")]
    pub cloud_api_url: String,
    #[serde(default)]
    pub cloud_api_key: String,
    #[serde(default)]
    pub cloud_model: String,
    #[serde(default)]
    pub workspace_dir: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            nvd_api_key: String::new(),
            llm_provider: default_llm_provider(),
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
            cloud_api_url: default_cloud_api_url(),
            cloud_api_key: String::new(),
            cloud_model: String::new(),
            workspace_dir: String::new(),
        }
    }
}

pub fn effective_workspace_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let settings = load_settings(app).unwrap_or_default();
    let dir = if settings.workspace_dir.trim().is_empty() {
        app.path()
            .app_data_dir()
            .map_err(|e| format!("Failed to resolve app data dir: {}", e))?
    } else {
        PathBuf::from(settings.workspace_dir.trim())
    };
    fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Failed to create workspace directory '{}': {}",
            dir.display(),
            e
        )
    })?;
    Ok(dir)
}

fn sync_findings_snapshot(app: &AppHandle, conn: &rusqlite::Connection) {
    let Ok(settings) = load_settings(app) else {
        return;
    };
    if settings.workspace_dir.trim().is_empty() {
        return;
    }
    let Ok(dir) = effective_workspace_dir(app) else {
        return;
    };
    if let Ok(findings) = data::workspace::list_findings(conn) {
        if let Ok(json) = serde_json::to_string_pretty(&findings) {
            let _ = fs::write(dir.join("findings.json"), json);
        }
    }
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

fn load_settings_from_dir(data_dir: &std::path::Path) -> Result<AppSettings, String> {
    let path = data_dir.join(SETTINGS_FILE);
    let mut settings = if path.exists() {
        let contents = fs::read_to_string(&path)
            .map_err(|error| format!("Failed to read settings store: {}", error))?;
        if contents.trim().is_empty() {
            AppSettings::default()
        } else {
            serde_json::from_str::<AppSettings>(&contents)
                .map_err(|error| format!("Failed to parse settings store: {}", error))?
        }
    } else {
        AppSettings::default()
    };

    // One-time migration: move legacy plaintext API keys out of settings.json into Stronghold.
    let mut migrated = false;
    if !settings.nvd_api_key.trim().is_empty() {
        data::secrets::set_secret(data_dir, "nvd_api_key", settings.nvd_api_key.trim())?;
        settings.nvd_api_key.clear();
        migrated = true;
    }
    if !settings.cloud_api_key.trim().is_empty() {
        data::secrets::set_secret(data_dir, "cloud_api_key", settings.cloud_api_key.trim())?;
        settings.cloud_api_key.clear();
        migrated = true;
    }
    if migrated {
        eprintln!("settings: migrated plaintext API keys from settings.json into OS-native secret store");
        let sanitized_json = serde_json::to_string_pretty(&settings)
            .map_err(|error| format!("Failed to serialize migrated settings: {}", error))?;
        fs::write(&path, sanitized_json)
            .map_err(|error| format!("Failed to rewrite sanitized settings.json: {}", error))?;
    }

    settings.nvd_api_key = data::secrets::get_secret(data_dir, "nvd_api_key")?;
    settings.cloud_api_key = data::secrets::get_secret(data_dir, "cloud_api_key")?;
    Ok(settings)
}

fn save_settings_to_dir(
    data_dir: &std::path::Path,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    fs::create_dir_all(data_dir)
        .map_err(|error| format!("Failed to create settings directory: {}", error))?;
    let path = data_dir.join(SETTINGS_FILE);
    let llm_provider = if settings.llm_provider.trim().eq_ignore_ascii_case("cloud") {
        "cloud".to_string()
    } else {
        "local".to_string()
    };
    let nvd_key = settings.nvd_api_key.trim().to_string();
    let cloud_key = settings.cloud_api_key.trim().to_string();

    data::secrets::set_secret(data_dir, "nvd_api_key", &nvd_key)?;
    data::secrets::set_secret(data_dir, "cloud_api_key", &cloud_key)?;

    // Keep secrets blank in settings.json on disk; return full AppSettings to the UI.
    let on_disk = AppSettings {
        nvd_api_key: String::new(),
        llm_provider: llm_provider.clone(),
        ollama_url: if settings.ollama_url.trim().is_empty() {
            default_ollama_url()
        } else {
            settings.ollama_url.trim().to_string()
        },
        ollama_model: settings.ollama_model.trim().to_string(),
        cloud_api_url: if settings.cloud_api_url.trim().is_empty() {
            default_cloud_api_url()
        } else {
            settings.cloud_api_url.trim().to_string()
        },
        cloud_api_key: String::new(),
        cloud_model: settings.cloud_model.trim().to_string(),
        workspace_dir: settings.workspace_dir.trim().to_string(),
    };

    let contents = serde_json::to_string_pretty(&on_disk)
        .map_err(|error| format!("Failed to serialize settings store: {}", error))?;
    fs::write(&path, contents)
        .map_err(|error| format!("Failed to write settings store: {}", error))?;

    Ok(AppSettings {
        nvd_api_key: nvd_key,
        cloud_api_key: cloud_key,
        ..on_disk
    })
}

pub fn load_settings(app: &AppHandle) -> Result<AppSettings, String> {
    let dir = settings_path(app)?
        .parent()
        .ok_or_else(|| "Invalid settings path".to_string())?
        .to_path_buf();
    load_settings_from_dir(&dir)
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    load_settings(&app)
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let dir = settings_path(&app)?
        .parent()
        .ok_or_else(|| "Invalid settings path".to_string())?
        .to_path_buf();
    save_settings_to_dir(&dir, settings)
}

#[cfg(test)]
mod settings_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_settings_migrates_plaintext_keys_to_stronghold_and_strips_json() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("heimdall-settings-mig-{}", nanos));
        fs::create_dir_all(&dir).unwrap();

        let legacy_json = serde_json::json!({
            "nvd_api_key": "legacy-nvd-secret",
            "cloud_api_key": "legacy-cloud-secret",
            "llm_provider": "cloud",
            "cloud_model": "gpt-4o-mini"
        });
        fs::write(dir.join(SETTINGS_FILE), legacy_json.to_string()).unwrap();

        let loaded = load_settings_from_dir(&dir).unwrap();
        assert_eq!(loaded.nvd_api_key, "legacy-nvd-secret");
        assert_eq!(loaded.cloud_api_key, "legacy-cloud-secret");
        assert_eq!(loaded.cloud_model, "gpt-4o-mini");

        let disk_after = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!disk_after.contains("legacy-nvd-secret"));
        assert!(!disk_after.contains("legacy-cloud-secret"));

        let mut updated = loaded.clone();
        updated.nvd_api_key = "new-nvd-secret".to_string();
        let saved = save_settings_to_dir(&dir, updated).unwrap();
        assert_eq!(saved.nvd_api_key, "new-nvd-secret");
        let disk_after_save = fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(!disk_after_save.contains("new-nvd-secret"));
        assert_eq!(load_settings_from_dir(&dir).unwrap().nvd_api_key, "new-nvd-secret");

        let _ = fs::remove_dir_all(&dir);
    }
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
        let conn = data::get_threat_intel_connection(&app)?;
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

// --- Projects ---

#[tauri::command]
pub async fn list_projects(
    app: AppHandle,
) -> Result<Vec<data::workspace::ProjectRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::list_projects(&conn)
}

#[tauri::command]
pub async fn get_project(
    app: AppHandle,
    id: i64,
) -> Result<Option<data::workspace::ProjectRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::get_project(&conn, id)
}

#[tauri::command]
pub async fn save_project(
    app: AppHandle,
    project: data::workspace::ProjectRecord,
) -> Result<data::workspace::ProjectRecord, String> {
    let is_new = project.id == 0;
    let conn = data::get_workspace_connection(&app)?;
    let saved = data::workspace::save_project(&conn, &project)?;

    if is_new && !saved.source_value.is_empty() {
        let target_type = if saved.app_type == "web_app" {
            "Web Application"
        } else {
            "Host"
        };
        let _ = data::workspace::save_target(
            &conn,
            &data::workspace::TargetRecord {
                id: String::new(),
                name: saved.source_value.clone(),
                target_type: target_type.to_string(),
                project: saved.name.clone(),
                status: "Active".to_string(),
                last_scanned: "Never".to_string(),
                created_at: String::new(),
            },
        );
    }

    Ok(saved)
}

#[tauri::command]
pub async fn delete_project(app: AppHandle, id: i64) -> Result<bool, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::delete_project(&conn, id)
}

// --- Targets ---

#[tauri::command]
pub async fn list_targets(
    app: AppHandle,
) -> Result<Vec<data::workspace::TargetRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::list_targets(&conn)
}

#[tauri::command]
pub async fn get_target(
    app: AppHandle,
    id: String,
) -> Result<Option<data::workspace::TargetRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::get_target(&conn, &id)
}

#[tauri::command]
pub async fn save_target(
    app: AppHandle,
    target: data::workspace::TargetRecord,
) -> Result<data::workspace::TargetRecord, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::save_target(&conn, &target)
}

#[tauri::command]
pub async fn delete_target(app: AppHandle, id: String) -> Result<bool, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::delete_target(&conn, &id)
}

// --- Findings ---

#[tauri::command]
pub async fn list_findings(
    app: AppHandle,
) -> Result<Vec<data::workspace::FindingRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::list_findings(&conn)
}

#[tauri::command]
pub async fn get_finding(
    app: AppHandle,
    id: String,
) -> Result<Option<data::workspace::FindingRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::get_finding(&conn, &id)
}

#[tauri::command]
pub async fn save_finding(
    app: AppHandle,
    finding: data::workspace::FindingRecord,
) -> Result<data::workspace::FindingRecord, String> {
    let conn = data::get_workspace_connection(&app)?;
    let saved = data::workspace::save_finding(&conn, &finding)?;
    sync_findings_snapshot(&app, &conn);
    Ok(saved)
}

#[tauri::command]
pub async fn delete_finding(app: AppHandle, id: String) -> Result<bool, String> {
    let conn = data::get_workspace_connection(&app)?;
    let deleted = data::workspace::delete_finding(&conn, &id)?;
    if deleted {
        sync_findings_snapshot(&app, &conn);
    }
    Ok(deleted)
}

// --- Phase 3: CVE Finding & MITRE Mapping ---

#[tauri::command]
pub async fn analyze_scan_cves(
    app: AppHandle,
    scan_id: String,
) -> Result<data::cve_mapper::ScanAnalysisResult, String> {
    let scan = crate::scans::store::get_scan(&app, &scan_id)?
        .ok_or_else(|| format!("Scan '{}' not found.", scan_id))?;
    let conn = data::get_threat_intel_connection(&app)?;
    data::cve_mapper::analyze_scan_output(&conn, &scan.stdout, &scan.stderr)
}

#[tauri::command]
pub async fn map_cve_details(
    app: AppHandle,
    cve_id: String,
) -> Result<Option<data::cve_mapper::CveMappingResult>, String> {
    let conn = data::get_threat_intel_connection(&app)?;
    data::cve_mapper::map_cve(&conn, &cve_id)
}

#[tauri::command]
pub async fn map_finding_intelligence(
    app: AppHandle,
    finding_id: String,
) -> Result<Vec<data::cve_mapper::CveMappingResult>, String> {
    let ws_conn = data::get_workspace_connection(&app)?;
    let Some(finding) = data::workspace::get_finding(&ws_conn, &finding_id)? else {
        return Ok(Vec::new());
    };
    let ti_conn = data::get_threat_intel_connection(&app)?;
    data::reports::resolve_finding_mappings(&ti_conn, &finding)
}

#[tauri::command]
pub async fn search_cve_database(
    app: AppHandle,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<data::cve_mapper::CveMappingResult>, String> {
    let conn = data::get_threat_intel_connection(&app)?;
    data::cve_mapper::search_cves(&conn, &query, limit.unwrap_or(15))
}

// --- Phase 4: Live Dashboard & Reports ---

#[derive(Debug, Clone, Serialize)]
pub struct SeverityCount {
    pub severity: String,
    pub findings: usize,
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardActionItem {
    pub id: String,
    pub kind: String, // "critical" | "high" | "scan"
    pub title: String,
    pub description: String,
    pub route: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardSummary {
    pub projects_count: usize,
    pub targets_count: usize,
    pub active_scans_count: usize,
    pub findings_count: usize,
    pub critical_count: usize,
    pub cve_db_count: i64,
    pub attack_techniques_count: i64,
    pub severity_counts: Vec<SeverityCount>,
    pub action_items: Vec<DashboardActionItem>,
    pub active_scans: Vec<scans::models::ScanResult>,
}

fn count_table(conn: &rusqlite::Connection, table: &str) -> i64 {
    let sql = match table {
        "cves" => "SELECT COUNT(*) FROM cves",
        "kev" => "SELECT COUNT(*) FROM kev",
        "attack_techniques" => "SELECT COUNT(*) FROM attack_techniques",
        "osv_vulnerabilities" => "SELECT COUNT(*) FROM osv_vulnerabilities",
        "epss_scores" => "SELECT COUNT(*) FROM epss_scores",
        _ => return 0,
    };
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

#[tauri::command]
pub async fn get_dashboard_summary(app: AppHandle) -> Result<DashboardSummary, String> {
    let ws_conn = data::get_workspace_connection(&app)?;
    let ti_conn = data::get_threat_intel_connection(&app)?;
    let projects = data::workspace::list_projects(&ws_conn)?;
    let targets = data::workspace::list_targets(&ws_conn)?;
    let findings = data::workspace::list_findings(&ws_conn)?;
    let all_scans = scans::store::list_scans(&app)?;

    let mut counts = [0usize; 5];
    for f in &findings {
        let rank = data::reports::severity_rank(&f.severity) as usize;
        if rank < 5 {
            counts[rank] += 1;
        }
    }

    let severity_counts = vec![
        SeverityCount {
            severity: "Critical".to_string(),
            findings: counts[0],
            color: "#C95C5C".to_string(),
        },
        SeverityCount {
            severity: "High".to_string(),
            findings: counts[1],
            color: "#C98A5C".to_string(),
        },
        SeverityCount {
            severity: "Medium".to_string(),
            findings: counts[2],
            color: "#C9A45C".to_string(),
        },
        SeverityCount {
            severity: "Low".to_string(),
            findings: counts[3],
            color: "#8F887C".to_string(),
        },
        SeverityCount {
            severity: "Info".to_string(),
            findings: counts[4],
            color: "#6F777D".to_string(),
        },
    ];

    let active_scans: Vec<_> = all_scans
        .iter()
        .filter(|s| matches!(s.status, scans::models::ScanStatus::Running))
        .cloned()
        .collect();

    let mut action_items = Vec::new();
    for f in findings
        .iter()
        .filter(|f| {
            matches!(f.severity.as_str(), "Critical" | "High")
                && matches!(f.status.as_str(), "Open" | "In Progress")
        })
        .take(5)
    {
        action_items.push(DashboardActionItem {
            id: f.id.clone(),
            kind: if f.severity == "Critical" {
                "critical".to_string()
            } else {
                "high".to_string()
            },
            title: f.title.clone(),
            description: if f.target.is_empty() {
                f.project.clone()
            } else {
                f.target.clone()
            },
            route: format!("/findings/{}", f.id),
        });
    }
    for s in all_scans
        .iter()
        .filter(|s| {
            matches!(
                s.status,
                scans::models::ScanStatus::Running | scans::models::ScanStatus::Failed
            )
        })
        .take(3)
    {
        action_items.push(DashboardActionItem {
            id: s.scan_id.clone(),
            kind: "scan".to_string(),
            title: s.name.clone(),
            description: format!("{} ({:?})", s.target, s.status),
            route: format!("/scans/{}", s.scan_id),
        });
    }

    Ok(DashboardSummary {
        projects_count: projects.len(),
        targets_count: targets.len(),
        active_scans_count: active_scans.len(),
        findings_count: findings.len(),
        critical_count: counts[0],
        cve_db_count: count_table(&ti_conn, "cves"),
        attack_techniques_count: count_table(&ti_conn, "attack_techniques"),
        severity_counts,
        action_items,
        active_scans,
    })
}

fn reports_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = effective_workspace_dir(app)?.join("reports");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create reports dir: {}", e))?;
    Ok(dir)
}

#[tauri::command]
pub async fn list_reports(app: AppHandle) -> Result<Vec<data::reports::ReportRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::reports::list_reports(&conn)
}

#[tauri::command]
pub async fn generate_report(
    app: AppHandle,
    name: String,
    project: Option<String>,
    format: String,
) -> Result<data::reports::ReportRecord, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("Report name cannot be empty.".to_string());
    }
    let fmt = match format.trim().to_ascii_lowercase().as_str() {
        "md" | "markdown" => "md",
        "tex" | "latex" => "tex",
        _ => "html",
    };
    let scope_project = project
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "All Projects");

    let ws_conn = data::get_workspace_connection(&app)?;
    let ti_conn = data::get_threat_intel_connection(&app)?;
    let all_targets = data::workspace::list_targets(&ws_conn)?;
    let all_findings = data::workspace::list_findings(&ws_conn)?;
    let all_scans = scans::store::list_scans(&app)?;

    let targets_count = match scope_project {
        Some(p) => all_targets.iter().filter(|t| t.project == p).count(),
        None => all_targets.len(),
    };
    let scans_count = match scope_project {
        Some(p) => all_scans.iter().filter(|s| s.project == p).count(),
        None => all_scans.len(),
    };
    let findings: Vec<_> = match scope_project {
        Some(p) => all_findings
            .into_iter()
            .filter(|f| f.project == p)
            .collect(),
        None => all_findings,
    };
    let critical_count = findings.iter().filter(|f| f.severity == "Critical").count();
    let scope_label = scope_project.unwrap_or("All Projects").to_string();
    let bundles = data::reports::build_report_bundles(&ti_conn, &findings)?;
    let created_at = data::reports::now_utc();
    let id = data::reports::new_report_id();

    let content = match fmt {
        "md" => data::reports::render_markdown(
            trimmed_name,
            &scope_label,
            &created_at,
            targets_count,
            scans_count,
            &bundles,
        ),
        "tex" => data::reports::render_latex(
            trimmed_name,
            &scope_label,
            &created_at,
            targets_count,
            scans_count,
            &bundles,
        ),
        _ => data::reports::render_html(
            trimmed_name,
            &scope_label,
            &created_at,
            targets_count,
            scans_count,
            &bundles,
        ),
    };

    let file_path = reports_dir(&app)?.join(format!("{}.{}", id, fmt));
    fs::write(&file_path, content).map_err(|e| format!("Failed to write report file: {}", e))?;

    let record = data::reports::ReportRecord {
        id,
        name: trimmed_name.to_string(),
        project: scope_label,
        format: fmt.to_string(),
        file_path: file_path.to_string_lossy().to_string(),
        findings_count: findings.len(),
        critical_count,
        status: "Ready".to_string(),
        created_at,
    };

    data::reports::insert_report(&ws_conn, &record)
}

#[tauri::command]
pub async fn read_report_content(app: AppHandle, id: String) -> Result<String, String> {
    let conn = data::get_workspace_connection(&app)?;
    let record = data::reports::get_report(&conn, &id)?
        .ok_or_else(|| format!("Report '{}' not found.", id))?;
    fs::read_to_string(&record.file_path)
        .map_err(|e| format!("Failed to read report file: {}", e))
}

#[tauri::command]
pub async fn open_report_file(app: AppHandle, id: String) -> Result<(), String> {
    let conn = data::get_workspace_connection(&app)?;
    let record = data::reports::get_report(&conn, &id)?
        .ok_or_else(|| format!("Report '{}' not found.", id))?;
    app.opener()
        .open_path(record.file_path, None::<&str>)
        .map_err(|e| format!("Failed to open report file: {}", e))
}

#[tauri::command]
pub async fn delete_report(app: AppHandle, id: String) -> Result<bool, String> {
    let conn = data::get_workspace_connection(&app)?;
    let Some(file_path) = data::reports::delete_report(&conn, &id)? else {
        return Ok(false);
    };
    if let Err(err) = fs::remove_file(&file_path) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("Failed to remove report file '{}': {}", file_path, err);
        }
    }
    Ok(true)
}

// --- Phase 5: Custom Tools & Local/Cloud LLM ---

#[tauri::command]
pub async fn list_custom_tools(
    app: AppHandle,
) -> Result<Vec<data::workspace::CustomToolRecord>, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::list_custom_tools(&conn)
}

#[tauri::command]
pub async fn save_custom_tool(
    app: AppHandle,
    tool: data::workspace::CustomToolRecord,
) -> Result<data::workspace::CustomToolRecord, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::save_custom_tool(&conn, &tool)
}

#[tauri::command]
pub async fn delete_custom_tool(app: AppHandle, id: String) -> Result<bool, String> {
    let conn = data::get_workspace_connection(&app)?;
    data::workspace::delete_custom_tool(&conn, &id)
}

#[tauri::command]
pub async fn list_local_models(
    ollama_url: Option<String>,
) -> Result<Vec<crate::agent::ollama::LocalModelInfo>, String> {
    let url = ollama_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:11434");
    let client = crate::agent::ollama::OllamaClient::new(url);
    client.list_models().await
}

#[tauri::command]
pub async fn test_llm_connection(settings: AppSettings) -> Result<String, String> {
    let runtime = crate::agent::runtime::AgentRuntime::from_config(
        &settings.llm_provider,
        &settings.ollama_url,
        &settings.ollama_model,
        &settings.cloud_api_url,
        &settings.cloud_api_key,
        &settings.cloud_model,
    )?;

    let start = std::time::Instant::now();
    let _reply = runtime.reason("Reply with OK").await?;
    let elapsed_ms = start.elapsed().as_millis();
    Ok(format!("Connected to '{}' ({} ms).", runtime.model(), elapsed_ms))
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceSyncStatus {
    pub source: String,
    pub label: String,
    pub last_synced: Option<String>,
    pub row_count: i64,
}

#[tauri::command]
pub async fn get_sync_status(app: AppHandle) -> Result<Vec<SourceSyncStatus>, String> {
    let conn = data::get_threat_intel_connection(&app)?;
    let sources = [
        ("nvd", "NVD (CVEs)", "cves"),
        ("kev", "CISA KEV", "kev"),
        ("mitre_cti", "MITRE ATT&CK / CAPEC", "attack_techniques"),
        ("osv", "OSV.dev (Packages)", "osv_vulnerabilities"),
        ("epss", "FIRST.org EPSS", "epss_scores"),
    ];
    let mut out = Vec::with_capacity(sources.len());
    for (src, label, table) in sources {
        let last_synced = data::nvd_sync::get_last_synced(&conn, src).ok().flatten();
        let row_count = count_table(&conn, table);
        out.push(SourceSyncStatus {
            source: src.to_string(),
            label: label.to_string(),
            last_synced,
            row_count,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn get_default_workspace_dir(app: AppHandle) -> Result<String, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {}", e))?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn open_workspace_dir(app: AppHandle) -> Result<(), String> {
    let dir = effective_workspace_dir(&app)?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Failed to open workspace directory: {}", e))
}

#[tauri::command]
pub async fn pick_workspace_folder() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let selected = tauri::async_runtime::spawn_blocking(|| {
            let script = "Add-Type -AssemblyName System.Windows.Forms; \
                          $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
                          $d.Description = 'Select Heimdall Workspace Folder (Reports & Findings)'; \
                          if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
            let output = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", script])
                .output()
                .map_err(|e| format!("Failed to open folder picker: {}", e))?;
            if !output.status.success() {
                return Err("Folder picker returned an error.".to_string());
            }
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        })
        .await
        .map_err(|e| format!("Folder picker task failed: {}", e))??;
        Ok(selected)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Native folder picker is only supported on Windows; enter the path manually.".to_string())
    }
}
