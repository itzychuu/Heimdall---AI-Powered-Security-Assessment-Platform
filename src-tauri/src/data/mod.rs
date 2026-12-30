pub mod cve_mapper;
pub mod epss_sync;
pub mod feeds;
pub mod nvd_sync;
pub mod osv_sync;
pub mod reports;
pub mod secrets;
pub mod store;
pub mod workspace;

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use tauri::{AppHandle, Manager};

const LEGACY_DB_FILE: &str = "heimdall.db";
const THREAT_INTEL_DB_FILE: &str = "threat_intel.db";
const WORKSPACE_DB_FILE: &str = "workspace.db";

const THREAT_INTEL_TABLES: &[&str] = &[
    "cves",
    "kev",
    "attack_techniques",
    "capec_entries",
    "sync_state",
    "mitigations",
    "technique_mitigations",
    "osv_vulnerabilities",
    "osv_affected_ranges",
    "epss_scores",
];

const WORKSPACE_TABLES: &[&str] = &[
    "projects",
    "targets",
    "findings",
    "reports",
    "custom_tools",
];

fn app_data_root(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| format!("Failed to resolve Heimdall application data directory: {}", error))?;
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Failed to create Heimdall application data directory: {}", error))?;
    Ok(dir)
}

fn copy_table_rows(
    dest: &Connection,
    src_alias: &str,
    table: &str,
) -> Result<(), String> {
    let exists: i64 = dest
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM {}.sqlite_master WHERE type = 'table' AND name = ?1",
                src_alias
            ),
            [table],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists == 0 {
        return Ok(());
    }
    let pragma = format!("PRAGMA {}.table_info({})", src_alias, table);
    let mut stmt = dest
        .prepare(&pragma)
        .map_err(|e| format!("Failed to inspect legacy table '{}': {}", table, e))?;
    let src_cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| format!("Failed to read legacy columns for '{}': {}", table, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to collect legacy columns for '{}': {}", table, e))?;

    let mut dst_stmt = dest
        .prepare(&format!("PRAGMA main.table_info({})", table))
        .map_err(|e| format!("Failed to inspect target table '{}': {}", table, e))?;
    let dst_cols: Vec<String> = dst_stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| format!("Failed to read target columns for '{}': {}", table, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to collect target columns for '{}': {}", table, e))?;

    let shared: Vec<&str> = src_cols
        .iter()
        .filter(|c| dst_cols.contains(*c))
        .map(String::as_str)
        .collect();
    if shared.is_empty() {
        return Ok(());
    }
    let col_list = shared.join(", ");
    let sql = format!(
        "INSERT OR IGNORE INTO main.{} ({}) SELECT {} FROM {}.{}",
        table, col_list, col_list, src_alias, table
    );
    dest.execute(&sql, [])
        .map_err(|e| format!("Failed to migrate table '{}': {}", table, e))?;
    Ok(())
}

/// One-time migration from legacy single `heimdall.db` into `threat_intel.db` and `workspace.db`.
pub fn migrate_legacy_db_if_needed(data_dir: &Path) -> Result<bool, String> {
    let legacy = data_dir.join(LEGACY_DB_FILE);
    let ti_path = data_dir.join(THREAT_INTEL_DB_FILE);
    let ws_path = data_dir.join(WORKSPACE_DB_FILE);

    if !legacy.exists() || (ti_path.exists() && ws_path.exists()) {
        return Ok(false);
    }

    let legacy_str = legacy.to_string_lossy().replace('\'', "''");

    if !ti_path.exists() {
        let ti_conn = Connection::open(&ti_path)
            .map_err(|e| format!("Failed to create '{}': {}", ti_path.display(), e))?;
        store::init_threat_intel_schema(&ti_conn)?;
        ti_conn
            .execute_batch(&format!("ATTACH DATABASE '{}' AS legacy;", legacy_str))
            .map_err(|e| format!("Failed to attach legacy DB for threat_intel migration: {}", e))?;
        for table in THREAT_INTEL_TABLES {
            copy_table_rows(&ti_conn, "legacy", table)?;
        }
        let _ = ti_conn.execute("INSERT INTO cves_fts(cves_fts) VALUES('rebuild')", []);
        let _ = ti_conn.execute_batch("DETACH DATABASE legacy;");
        eprintln!("data::migrate: migrated threat-intel tables into {}", ti_path.display());
    }

    if !ws_path.exists() {
        let ws_conn = Connection::open(&ws_path)
            .map_err(|e| format!("Failed to create '{}': {}", ws_path.display(), e))?;
        store::init_workspace_schema(&ws_conn)?;
        ws_conn
            .execute_batch(&format!("ATTACH DATABASE '{}' AS legacy;", legacy_str))
            .map_err(|e| format!("Failed to attach legacy DB for workspace migration: {}", e))?;
        for table in WORKSPACE_TABLES {
            copy_table_rows(&ws_conn, "legacy", table)?;
        }
        let _ = ws_conn.execute_batch("DETACH DATABASE legacy;");
        eprintln!("data::migrate: migrated workspace tables into {}", ws_path.display());
    }

    Ok(true)
}

pub fn get_threat_intel_connection(app_handle: &AppHandle) -> Result<Connection, String> {
    let dir = app_data_root(app_handle)?;
    if let Err(err) = migrate_legacy_db_if_needed(&dir) {
        eprintln!("data::migrate warning (continuing fresh): {}", err);
    }
    let path = dir.join(THREAT_INTEL_DB_FILE);
    let conn = Connection::open(&path)
        .map_err(|e| format!("Failed to open threat_intel DB '{}': {}", path.display(), e))?;
    store::init_threat_intel_schema(&conn)?;
    Ok(conn)
}

pub fn get_workspace_connection(app_handle: &AppHandle) -> Result<Connection, String> {
    let dir = app_data_root(app_handle)?;
    if let Err(err) = migrate_legacy_db_if_needed(&dir) {
        eprintln!("data::migrate warning (continuing fresh): {}", err);
    }
    let path = dir.join(WORKSPACE_DB_FILE);
    let conn = Connection::open(&path)
        .map_err(|e| format!("Failed to open workspace DB '{}': {}", path.display(), e))?;
    store::init_workspace_schema(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_migrate_legacy_db_splits_tables_and_preserves_cross_schema_lookup() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("heimdall-split-test-{}", nanos));
        fs::create_dir_all(&dir).unwrap();

        let legacy_path = dir.join(LEGACY_DB_FILE);
        {
            let conn = Connection::open(&legacy_path).unwrap();
            store::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO cves (cve_id, description, cvss_score, published, last_modified, cwe_ids)
                 VALUES ('CVE-2024-7777', 'Cross schema sample', 9.1, '2024-01-01', '2024-01-02', 'CWE-79')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO findings (id, title, severity, status, target, project, scan_id, description, evidence, impact, remediation, discovered_at, updated_at, cve_ids, cwe_ids)
                 VALUES ('f-1', 'Test Finding', 'Critical', 'Open', 'https://x.local', 'Demo', '', '', '', '', '', '2024-01-01', '2024-01-01', 'CVE-2024-7777', 'CWE-79')",
                params![],
            )
            .unwrap();
        }

        assert!(migrate_legacy_db_if_needed(&dir).unwrap());
        assert!(!migrate_legacy_db_if_needed(&dir).unwrap());

        let ti_conn = Connection::open(dir.join(THREAT_INTEL_DB_FILE)).unwrap();
        let ws_conn = Connection::open(dir.join(WORKSPACE_DB_FILE)).unwrap();

        // Real cross-schema workflow: load finding from workspace.db, enrich from threat_intel.db
        let finding = workspace::get_finding(&ws_conn, "f-1").unwrap().unwrap();
        let mapped = reports::resolve_finding_mappings(&ti_conn, &finding).unwrap();
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].cve_id, "CVE-2024-7777");

        let _ = fs::remove_dir_all(&dir);
    }
}
