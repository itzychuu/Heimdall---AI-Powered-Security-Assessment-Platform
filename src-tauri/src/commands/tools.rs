use serde::Serialize;
use tauri::AppHandle;

use crate::data;
use crate::process::executor;
use crate::tools::detector;
use crate::tools::registry;

#[derive(Debug, Serialize)]
pub struct ToolDetectionResult {
    pub tool_id: String,
    pub installed: bool,
    pub executable: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ToolExecutionResult {
    pub tool_id: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

fn resolve_tool_command(app: &AppHandle, tool_id: &str) -> Result<(String, String), String> {
    if let Some(tool) = registry::get_tool(tool_id) {
        return Ok((tool.name.to_string(), tool.command.to_string()));
    }
    let conn = data::get_workspace_connection(app)?;
    if let Some(custom) = data::workspace::get_custom_tool(&conn, tool_id)? {
        return Ok((custom.name, custom.command));
    }
    Err(format!("Tool '{}' is not registered with Heimdall.", tool_id))
}

#[tauri::command]
pub async fn detect_tools(app: AppHandle) -> Vec<ToolDetectionResult> {
    let mut results: Vec<ToolDetectionResult> = registry::TOOLS
        .iter()
        .map(|tool| {
            let detected = detector::detect(tool);
            ToolDetectionResult {
                tool_id: tool.id.to_string(),
                installed: detected.installed,
                executable: detected.executable,
                version: detected.version,
            }
        })
        .collect();

    if let Ok(conn) = data::get_workspace_connection(&app) {
        if let Ok(custom_tools) = data::workspace::list_custom_tools(&conn) {
            for tool in custom_tools {
                let detected = detector::detect_command(&tool.command);
                results.push(ToolDetectionResult {
                    tool_id: tool.id,
                    installed: detected.installed,
                    executable: detected.executable,
                    version: detected.version,
                });
            }
        }
    }

    results
}

#[tauri::command]
pub async fn discover_tool(
    app: AppHandle,
    tool_id: String,
) -> Result<crate::tools::intelligence::ToolIntelligence, String> {
    let (tool_name, tool_command) = resolve_tool_command(&app, &tool_id)?;
    let detected = detector::detect_command(&tool_command);

    if !detected.installed {
        return Err(format!(
            "Tool '{}' is not installed or could not be detected.",
            tool_name
        ));
    }

    let executable = detected.executable.ok_or_else(|| {
        format!("Executable for '{}' could not be resolved.", tool_name)
    })?;

    let tool_id_for_task = tool_id.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let discovery = crate::tools::discovery::discover(&executable)?;
        Ok::<crate::tools::intelligence::ToolIntelligence, String>(
            crate::tools::intelligence::build(&tool_id_for_task, &tool_name, discovery),
        )
    })
    .await
    .map_err(|error| format!("Tool intelligence task failed: {}", error))?
}

#[derive(Debug, Serialize)]
pub struct ToolInstallationResult {
    pub tool_id: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

#[tauri::command]
pub async fn install_tool(tool_id: String) -> Result<ToolInstallationResult, String> {
    let tool = registry::get_tool(&tool_id)
        .ok_or_else(|| format!("Tool '{}' is not registered with Heimdall.", tool_id))?;

    let result = tauri::async_runtime::spawn_blocking(move || crate::tools::installer::install(tool))
        .await
        .map_err(|error| format!("Tool installation task failed: {}", error))??;

    Ok(ToolInstallationResult {
        tool_id,
        stdout: result.stdout,
        stderr: result.stderr,
        exit_code: result.exit_code,
    })
}

#[tauri::command]
pub async fn run_security_tool(
    app: AppHandle,
    tool_id: String,
    args: Vec<String>,
) -> Result<ToolExecutionResult, String> {
    let (tool_name, tool_command) = resolve_tool_command(&app, &tool_id)?;
    let detected = detector::detect_command(&tool_command);

    if !detected.installed {
        return Err(format!(
            "Tool '{}' is not installed or could not be detected.",
            tool_name
        ));
    }

    let executable = detected.executable.ok_or_else(|| {
        format!("Executable for '{}' could not be resolved.", tool_name)
    })?;

    let result = tauri::async_runtime::spawn_blocking(move || executor::execute(&executable, &args))
        .await
        .map_err(|error| format!("Tool execution task failed: {}", error))??;

    Ok(ToolExecutionResult {
        tool_id,
        stdout: result.stdout,
        stderr: result.stderr,
        exit_code: result.exit_code,
    })
}
