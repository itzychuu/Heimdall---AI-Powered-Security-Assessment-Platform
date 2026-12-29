use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::nvd_sync;

fn default_app_type() -> String {
    "web_app".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRecord {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_active")]
    pub status: String,
    #[serde(default = "default_app_type")]
    pub app_type: String,
    #[serde(default)]
    pub source_value: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRecord {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub target_type: String,
    #[serde(default = "default_project")]
    pub project: String,
    #[serde(default = "default_active")]
    pub status: String,
    #[serde(default = "default_never")]
    pub last_scanned: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindingRecord {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub severity: String,
    #[serde(default = "default_open")]
    pub status: String,
    #[serde(default)]
    pub target: String,
    #[serde(default = "default_project")]
    pub project: String,
    #[serde(default)]
    pub scan_id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub evidence: String,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub remediation: String,
    #[serde(default)]
    pub discovered_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub cve_ids: String,
    #[serde(default)]
    pub cwe_ids: String,
}

fn default_active() -> String {
    "Active".to_string()
}

fn default_project() -> String {
    "Default".to_string()
}

fn default_never() -> String {
    "Never".to_string()
}

fn default_open() -> String {
    "Open".to_string()
}

fn now_utc() -> String {
    nvd_sync::format_unix_utc(nvd_sync::current_unix_secs())
}

fn generate_id(prefix: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("{}-{}", prefix, millis)
}

fn map_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectRecord> {
    Ok(ProjectRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        status: row.get(3)?,
        app_type: row.get(4)?,
        source_value: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_target(row: &rusqlite::Row<'_>) -> rusqlite::Result<TargetRecord> {
    Ok(TargetRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        target_type: row.get(2)?,
        project: row.get(3)?,
        status: row.get(4)?,
        last_scanned: row.get(5)?,
        created_at: row.get(6)?,
    })
}

fn map_finding(row: &rusqlite::Row<'_>) -> rusqlite::Result<FindingRecord> {
    Ok(FindingRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        severity: row.get(2)?,
        status: row.get(3)?,
        target: row.get(4)?,
        project: row.get(5)?,
        scan_id: row.get(6)?,
        description: row.get(7)?,
        evidence: row.get(8)?,
        impact: row.get(9)?,
        remediation: row.get(10)?,
        discovered_at: row.get(11)?,
        updated_at: row.get(12)?,
        cve_ids: row.get(13)?,
        cwe_ids: row.get(14)?,
    })
}

// --- Projects ---

pub fn list_projects(conn: &Connection) -> Result<Vec<ProjectRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, description, status, app_type, source_value, created_at, updated_at
             FROM projects
             ORDER BY updated_at DESC, id DESC",
        )
        .map_err(|e| format!("Failed to prepare list_projects query: {}", e))?;

    let rows = stmt
        .query_map([], map_project)
        .map_err(|e| format!("Failed to query projects: {}", e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read project row: {}", e))
}

pub fn get_project(conn: &Connection, id: i64) -> Result<Option<ProjectRecord>, String> {
    conn.query_row(
        "SELECT id, name, description, status, app_type, source_value, created_at, updated_at
         FROM projects
         WHERE id = ?1",
        [id],
        map_project,
    )
    .optional()
    .map_err(|e| format!("Failed to load project {}: {}", id, e))
}

pub fn save_project(conn: &Connection, input: &ProjectRecord) -> Result<ProjectRecord, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Project name cannot be empty.".to_string());
    }

    let description = input.description.trim();
    let status = match input.status.trim() {
        s @ ("Active" | "Paused" | "Completed") => s,
        _ => "Active",
    };
    let app_type = match input.app_type.trim() {
        t @ ("web_app" | "github_repo" | "local_path") => t,
        _ => "web_app",
    };
    let source_value = input.source_value.trim();
    let now = now_utc();

    let id = if input.id > 0 {
        let updated = conn
            .execute(
                "UPDATE projects
                 SET name = ?1, description = ?2, status = ?3, app_type = ?4, source_value = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![name, description, status, app_type, source_value, now, input.id],
            )
            .map_err(|e| format!("Failed to update project: {}", e))?;
        if updated == 0 {
            return Err(format!("Project {} not found.", input.id));
        }
        input.id
    } else {
        conn.execute(
            "INSERT INTO projects (name, description, status, app_type, source_value, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![name, description, status, app_type, source_value, now, now],
        )
        .map_err(|e| format!("Failed to create project: {}", e))?;
        conn.last_insert_rowid()
    };

    get_project(conn, id)?.ok_or_else(|| "Saved project could not be loaded.".to_string())
}

pub fn delete_project(conn: &Connection, id: i64) -> Result<bool, String> {
    let deleted = conn
        .execute("DELETE FROM projects WHERE id = ?1", [id])
        .map_err(|e| format!("Failed to delete project {}: {}", id, e))?;
    Ok(deleted > 0)
}

// --- Targets ---

pub fn list_targets(conn: &Connection) -> Result<Vec<TargetRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, target_type, project, status, last_scanned, created_at
             FROM targets
             ORDER BY created_at DESC, id DESC",
        )
        .map_err(|e| format!("Failed to prepare list_targets query: {}", e))?;

    let rows = stmt
        .query_map([], map_target)
        .map_err(|e| format!("Failed to query targets: {}", e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read target row: {}", e))
}

pub fn get_target(conn: &Connection, id: &str) -> Result<Option<TargetRecord>, String> {
    conn.query_row(
        "SELECT id, name, target_type, project, status, last_scanned, created_at
         FROM targets
         WHERE id = ?1",
        [id],
        map_target,
    )
    .optional()
    .map_err(|e| format!("Failed to load target '{}': {}", id, e))
}

pub fn save_target(conn: &Connection, input: &TargetRecord) -> Result<TargetRecord, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Target address cannot be empty.".to_string());
    }

    let id = if input.id.trim().is_empty() {
        generate_id("target")
    } else {
        input.id.trim().to_string()
    };
    let target_type = match input.target_type.trim() {
        t @ ("Web Application" | "API" | "Network" | "Host") => t,
        _ => "Web Application",
    };
    let project = if input.project.trim().is_empty() {
        "Default"
    } else {
        input.project.trim()
    };
    let status = match input.status.trim() {
        s @ ("Active" | "Paused" | "Inactive") => s,
        _ => "Active",
    };
    let last_scanned = if input.last_scanned.trim().is_empty() {
        "Never"
    } else {
        input.last_scanned.trim()
    };
    let created_at = if input.created_at.trim().is_empty() {
        now_utc()
    } else {
        input.created_at.trim().to_string()
    };

    conn.execute(
        "INSERT INTO targets (id, name, target_type, project, status, last_scanned, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
             name = excluded.name,
             target_type = excluded.target_type,
             project = excluded.project,
             status = excluded.status,
             last_scanned = excluded.last_scanned",
        params![id, name, target_type, project, status, last_scanned, created_at],
    )
    .map_err(|e| format!("Failed to save target '{}': {}", name, e))?;

    get_target(conn, &id)?.ok_or_else(|| "Saved target could not be loaded.".to_string())
}

pub fn delete_target(conn: &Connection, id: &str) -> Result<bool, String> {
    let deleted = conn
        .execute("DELETE FROM targets WHERE id = ?1", [id])
        .map_err(|e| format!("Failed to delete target '{}': {}", id, e))?;
    Ok(deleted > 0)
}

// --- Findings ---

pub fn list_findings(conn: &Connection) -> Result<Vec<FindingRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, title, severity, status, target, project, scan_id,
                    description, evidence, impact, remediation, discovered_at, updated_at,
                    cve_ids, cwe_ids
             FROM findings
             ORDER BY updated_at DESC, id DESC",
        )
        .map_err(|e| format!("Failed to prepare list_findings query: {}", e))?;

    let rows = stmt
        .query_map([], map_finding)
        .map_err(|e| format!("Failed to query findings: {}", e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read finding row: {}", e))
}

pub fn get_finding(conn: &Connection, id: &str) -> Result<Option<FindingRecord>, String> {
    conn.query_row(
        "SELECT id, title, severity, status, target, project, scan_id,
                description, evidence, impact, remediation, discovered_at, updated_at,
                cve_ids, cwe_ids
         FROM findings
         WHERE id = ?1",
        [id],
        map_finding,
    )
    .optional()
    .map_err(|e| format!("Failed to load finding '{}': {}", id, e))
}

pub fn save_finding(conn: &Connection, input: &FindingRecord) -> Result<FindingRecord, String> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err("Finding title cannot be empty.".to_string());
    }

    let id = if input.id.trim().is_empty() {
        generate_id("finding")
    } else {
        input.id.trim().to_string()
    };
    let severity = match input.severity.trim() {
        s @ ("Critical" | "High" | "Medium" | "Low" | "Info") => s,
        _ => "Medium",
    };
    let status = match input.status.trim() {
        s @ ("Open" | "In Progress" | "Resolved" | "Accepted" | "False Positive") => s,
        _ => "Open",
    };
    let project = if input.project.trim().is_empty() {
        "Default"
    } else {
        input.project.trim()
    };
    let now = now_utc();
    let discovered_at = if input.discovered_at.trim().is_empty() {
        now.clone()
    } else {
        input.discovered_at.trim().to_string()
    };

    conn.execute(
        "INSERT INTO findings (
             id, title, severity, status, target, project, scan_id,
             description, evidence, impact, remediation, discovered_at, updated_at,
             cve_ids, cwe_ids
         )
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT(id) DO UPDATE SET
             title = excluded.title,
             severity = excluded.severity,
             status = excluded.status,
             target = excluded.target,
             project = excluded.project,
             scan_id = excluded.scan_id,
             description = excluded.description,
             evidence = excluded.evidence,
             impact = excluded.impact,
             remediation = excluded.remediation,
             updated_at = excluded.updated_at,
             cve_ids = excluded.cve_ids,
             cwe_ids = excluded.cwe_ids",
        params![
            id,
            title,
            severity,
            status,
            input.target.trim(),
            project,
            input.scan_id.trim(),
            input.description.trim(),
            input.evidence.trim(),
            input.impact.trim(),
            input.remediation.trim(),
            discovered_at,
            now,
            input.cve_ids.trim(),
            input.cwe_ids.trim(),
        ],
    )
    .map_err(|e| format!("Failed to save finding '{}': {}", title, e))?;

    get_finding(conn, &id)?.ok_or_else(|| "Saved finding could not be loaded.".to_string())
}

pub fn delete_finding(conn: &Connection, id: &str) -> Result<bool, String> {
    let deleted = conn
        .execute("DELETE FROM findings WHERE id = ?1", [id])
        .map_err(|e| format!("Failed to delete finding '{}': {}", id, e))?;
    Ok(deleted > 0)
}

// --- Custom Tools ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomToolRecord {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_utility")]
    pub category: String,
    pub command: String,
    #[serde(default = "default_append")]
    pub target_strategy: String,
    #[serde(default)]
    pub target_flag: String,
    #[serde(default)]
    pub created_at: String,
}

fn default_utility() -> String {
    "Utility".to_string()
}

fn default_append() -> String {
    "append".to_string()
}

fn slugify_tool_id(value: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in value.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            last_dash = false;
        } else if (ch == '-' || ch.is_whitespace()) && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn is_valid_tool_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn map_custom_tool(row: &rusqlite::Row<'_>) -> rusqlite::Result<CustomToolRecord> {
    Ok(CustomToolRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        category: row.get(3)?,
        command: row.get(4)?,
        target_strategy: row.get(5)?,
        target_flag: row.get(6)?,
        created_at: row.get(7)?,
    })
}

pub fn list_custom_tools(conn: &Connection) -> Result<Vec<CustomToolRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, description, category, command, target_strategy, target_flag, created_at
             FROM custom_tools
             ORDER BY created_at DESC, id ASC",
        )
        .map_err(|e| format!("Failed to prepare list_custom_tools query: {}", e))?;

    let rows = stmt
        .query_map([], map_custom_tool)
        .map_err(|e| format!("Failed to query custom tools: {}", e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read custom tool row: {}", e))
}

pub fn get_custom_tool(conn: &Connection, id: &str) -> Result<Option<CustomToolRecord>, String> {
    conn.query_row(
        "SELECT id, name, description, category, command, target_strategy, target_flag, created_at
         FROM custom_tools
         WHERE id = ?1",
        [id],
        map_custom_tool,
    )
    .optional()
    .map_err(|e| format!("Failed to load custom tool '{}': {}", id, e))
}

pub fn save_custom_tool(
    conn: &Connection,
    input: &CustomToolRecord,
) -> Result<CustomToolRecord, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Tool name cannot be empty.".to_string());
    }

    let command = input.command.trim();
    if command.is_empty() || command.contains('\0') {
        return Err("Tool command/path must be non-empty and cannot contain null bytes.".to_string());
    }

    let id = if input.id.trim().is_empty() {
        slugify_tool_id(name)
    } else {
        input.id.trim().to_ascii_lowercase()
    };

    if !is_valid_tool_id(&id) {
        return Err("Tool ID must contain only lowercase letters, digits, '-' or '_'.".to_string());
    }

    if crate::tools::registry::get_tool(&id).is_some() {
        return Err(format!(
            "Tool ID '{}' is reserved by a built-in Heimdall tool.",
            id
        ));
    }

    let strategy = match input.target_strategy.trim().to_ascii_lowercase().as_str() {
        "flag" => "flag",
        "append" | "" => "append",
        other => return Err(format!("Unsupported target strategy '{}'.", other)),
    };

    let target_flag = input.target_flag.trim();
    if strategy == "flag" && target_flag.is_empty() {
        return Err("Target flag is required when target strategy is 'flag'.".to_string());
    }

    let category = if input.category.trim().is_empty() {
        "Utility"
    } else {
        input.category.trim()
    };

    let created_at = if input.created_at.trim().is_empty() {
        now_utc()
    } else {
        input.created_at.trim().to_string()
    };

    conn.execute(
        "INSERT INTO custom_tools (id, name, description, category, command, target_strategy, target_flag, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
             name = excluded.name,
             description = excluded.description,
             category = excluded.category,
             command = excluded.command,
             target_strategy = excluded.target_strategy,
             target_flag = excluded.target_flag",
        params![
            id,
            name,
            input.description.trim(),
            category,
            command,
            strategy,
            if strategy == "flag" { target_flag } else { "" },
            created_at
        ],
    )
    .map_err(|e| format!("Failed to save custom tool '{}': {}", id, e))?;

    get_custom_tool(conn, &id)?.ok_or_else(|| "Saved custom tool could not be loaded.".to_string())
}

pub fn delete_custom_tool(conn: &Connection, id: &str) -> Result<bool, String> {
    let deleted = conn
        .execute("DELETE FROM custom_tools WHERE id = ?1", [id])
        .map_err(|e| format!("Failed to delete custom tool '{}': {}", id, e))?;
    Ok(deleted > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;

    #[test]
    fn test_workspace_crud_lifecycle() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        // Project CRUD
        let created = save_project(
            &conn,
            &ProjectRecord {
                id: 0,
                name: "Alpha".to_string(),
                description: "Desc".to_string(),
                status: "Active".to_string(),
                app_type: "github_repo".to_string(),
                source_value: "https://github.com/org/alpha.git".to_string(),
                created_at: String::new(),
                updated_at: String::new(),
            },
        )
        .expect("create project");
        assert!(created.id > 0);
        assert_eq!(created.app_type, "github_repo");
        assert_eq!(created.source_value, "https://github.com/org/alpha.git");
        assert_eq!(list_projects(&conn).unwrap().len(), 1);

        let mut edited = created.clone();
        edited.status = "Paused".to_string();
        let saved = save_project(&conn, &edited).expect("update project");
        assert_eq!(saved.status, "Paused");
        assert!(delete_project(&conn, created.id).unwrap());
        assert!(get_project(&conn, created.id).unwrap().is_none());

        // Target CRUD
        let target = save_target(
            &conn,
            &TargetRecord {
                id: String::new(),
                name: "127.0.0.1".to_string(),
                target_type: "Host".to_string(),
                project: "Alpha".to_string(),
                status: "Active".to_string(),
                last_scanned: String::new(),
                created_at: String::new(),
            },
        )
        .expect("create target");
        assert_eq!(list_targets(&conn).unwrap().len(), 1);
        assert!(delete_target(&conn, &target.id).unwrap());
        assert!(get_target(&conn, &target.id).unwrap().is_none());

        // Finding CRUD
        let finding = save_finding(
            &conn,
            &FindingRecord {
                id: String::new(),
                title: "Open Admin Panel".to_string(),
                severity: "High".to_string(),
                status: "Open".to_string(),
                target: "127.0.0.1".to_string(),
                project: "Alpha".to_string(),
                scan_id: "scan-1".to_string(),
                description: "Exposed".to_string(),
                evidence: "HTTP 200".to_string(),
                impact: "Access".to_string(),
                remediation: "Restrict".to_string(),
                discovered_at: String::new(),
                updated_at: String::new(),
                cve_ids: "CVE-2024-1234".to_string(),
                cwe_ids: "CWE-284".to_string(),
            },
        )
        .expect("create finding");
        assert_eq!(finding.cve_ids, "CVE-2024-1234");
        assert_eq!(finding.cwe_ids, "CWE-284");
        assert_eq!(list_findings(&conn).unwrap().len(), 1);
        assert!(delete_finding(&conn, &finding.id).unwrap());
        assert!(get_finding(&conn, &finding.id).unwrap().is_none());
    }

    #[test]
    fn test_custom_tools_crud_and_validation() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        // Reject built-in collision
        let collision = save_custom_tool(
            &conn,
            &CustomToolRecord {
                id: "nmap".to_string(),
                name: "Fake Nmap".to_string(),
                description: String::new(),
                category: "Network".to_string(),
                command: "echo".to_string(),
                target_strategy: "append".to_string(),
                target_flag: String::new(),
                created_at: String::new(),
            },
        );
        assert!(collision.is_err());

        // Reject flag strategy without flag
        let bad_flag = save_custom_tool(
            &conn,
            &CustomToolRecord {
                id: "my-tool".to_string(),
                name: "My Tool".to_string(),
                description: String::new(),
                category: "Web".to_string(),
                command: "python".to_string(),
                target_strategy: "flag".to_string(),
                target_flag: String::new(),
                created_at: String::new(),
            },
        );
        assert!(bad_flag.is_err());

        // Reject invalid slug
        let bad_slug = save_custom_tool(
            &conn,
            &CustomToolRecord {
                id: "bad id!".to_string(),
                name: "Bad".to_string(),
                description: String::new(),
                category: "Utility".to_string(),
                command: "python".to_string(),
                target_strategy: "append".to_string(),
                target_flag: String::new(),
                created_at: String::new(),
            },
        );
        assert!(bad_slug.is_err());

        // Valid create (auto-slug), list, delete
        let created = save_custom_tool(
            &conn,
            &CustomToolRecord {
                id: String::new(),
                name: "My Custom Scanner".to_string(),
                description: "Custom script".to_string(),
                category: "Web".to_string(),
                command: "python".to_string(),
                target_strategy: "flag".to_string(),
                target_flag: "-u".to_string(),
                created_at: String::new(),
            },
        )
        .expect("create custom tool");
        assert_eq!(created.id, "my-custom-scanner");
        assert_eq!(list_custom_tools(&conn).unwrap().len(), 1);
        assert!(delete_custom_tool(&conn, &created.id).unwrap());
        assert!(get_custom_tool(&conn, &created.id).unwrap().is_none());
    }
}
