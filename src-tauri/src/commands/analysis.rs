use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::AppHandle;

use crate::analysis::dependencies;
use crate::analysis::models::ProjectContext;
use crate::analysis::static_scan::{self, StaticFindingCandidate};
use crate::analysis::{git, project};
use crate::data::cve_mapper::{self, OsvMatch};

#[derive(Debug, Clone, Serialize)]
pub struct CodeAnalysisReport {
    pub source: String,
    pub context: ProjectContext,
    pub candidates: Vec<StaticFindingCandidate>,
    pub dependency_matches: Vec<OsvMatch>,
}

#[tauri::command]
pub async fn analyze_project(path: String) -> Result<ProjectContext, String> {
    tauri::async_runtime::spawn_blocking(move || project::analyze(&path))
        .await
        .map_err(|error| format!("Project analysis task failed: {}", error))?
}

#[tauri::command]
pub async fn analyze_codebase(
    app: AppHandle,
    path: String,
) -> Result<CodeAnalysisReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let context = project::analyze(&path)?;
        let candidates = static_scan::scan_project(&context);
        let deps = dependencies::parse_manifests(&context);
        let dependency_matches = if deps.is_empty() {
            Vec::new()
        } else {
            let conn = crate::data::get_threat_intel_connection(&app)?;
            cve_mapper::match_dependencies_against_osv(&conn, &deps)?
        };
        Ok(CodeAnalysisReport {
            source: path,
            context,
            candidates,
            dependency_matches,
        })
    })
    .await
    .map_err(|error| format!("Codebase analysis task failed: {}", error))?
}

#[tauri::command]
pub async fn analyze_git_repo(
    app: AppHandle,
    url: String,
) -> Result<CodeAnalysisReport, String> {
    let validated_url = git::validate_git_url(&url)?;
    let workspaces_dir = crate::commands::data::effective_workspace_dir(&app)?.join("workspaces");
    fs::create_dir_all(&workspaces_dir)
        .map_err(|e| format!("Failed to create workspaces dir: {}", e))?;

    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let clone_dir = workspaces_dir.join(format!("repo-{}", millis));

    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| {
            git::clone_shallow(&validated_url, &clone_dir)?;
            let context = project::analyze(&clone_dir.to_string_lossy())?;
            let candidates = static_scan::scan_project(&context);
            let deps = dependencies::parse_manifests(&context);
            let dependency_matches = if deps.is_empty() {
                Vec::new()
            } else {
                let conn = crate::data::get_threat_intel_connection(&app)?;
                cve_mapper::match_dependencies_against_osv(&conn, &deps)?
            };
            Ok(CodeAnalysisReport {
                source: validated_url,
                context,
                candidates,
                dependency_matches,
            })
        })();

        // Always remove the temporary shallow clone to keep disk usage clean.
        let _ = fs::remove_dir_all(&clone_dir);
        result
    })
    .await
    .map_err(|error| format!("Git repository analysis task failed: {}", error))?
}
