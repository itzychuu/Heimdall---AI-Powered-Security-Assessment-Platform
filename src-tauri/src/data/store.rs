use rusqlite::Connection;

const THREAT_INTEL_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS cves (
    cve_id TEXT PRIMARY KEY,
    description TEXT,
    cvss_score REAL,
    published TEXT,
    last_modified TEXT,
    cwe_ids TEXT
);
CREATE INDEX IF NOT EXISTS idx_cves_modified ON cves(last_modified);

CREATE TABLE IF NOT EXISTS kev (
    cve_id TEXT PRIMARY KEY,
    vendor_project TEXT,
    product TEXT,
    date_added TEXT,
    known_ransomware TEXT
);

CREATE TABLE IF NOT EXISTS attack_techniques (
    technique_id TEXT PRIMARY KEY,
    name TEXT,
    tactic TEXT,
    description TEXT
);

CREATE TABLE IF NOT EXISTS capec_entries (
    capec_id TEXT PRIMARY KEY,
    name TEXT,
    description TEXT,
    cwe_ids TEXT,
    attack_technique_ids TEXT
);

CREATE TABLE IF NOT EXISTS sync_state (
    source TEXT PRIMARY KEY,
    last_synced TEXT
);

CREATE TABLE IF NOT EXISTS mitigations (
    mitigation_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS technique_mitigations (
    technique_id TEXT NOT NULL,
    mitigation_id TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (technique_id, mitigation_id)
);
CREATE INDEX IF NOT EXISTS idx_tech_mit_technique ON technique_mitigations(technique_id);

CREATE TABLE IF NOT EXISTS osv_vulnerabilities (
    osv_id TEXT PRIMARY KEY,
    summary TEXT,
    severity TEXT,
    published TEXT,
    modified TEXT,
    related_cve_ids TEXT
);

CREATE TABLE IF NOT EXISTS osv_affected_ranges (
    osv_id TEXT NOT NULL,
    ecosystem TEXT NOT NULL,
    package_name TEXT NOT NULL,
    introduced_version TEXT NOT NULL DEFAULT '0',
    fixed_version TEXT,
    PRIMARY KEY (osv_id, ecosystem, package_name, introduced_version)
);
CREATE INDEX IF NOT EXISTS idx_osv_ranges_package ON osv_affected_ranges(ecosystem, package_name);

CREATE TABLE IF NOT EXISTS epss_scores (
    cve_id TEXT PRIMARY KEY,
    score REAL NOT NULL,
    percentile REAL NOT NULL,
    score_date TEXT NOT NULL
);

-- External-content FTS5 index synced to cves (implicit rowid, not WITHOUT ROWID).
CREATE VIRTUAL TABLE IF NOT EXISTS cves_fts USING fts5(
    cve_id UNINDEXED,
    description,
    cwe_ids,
    content='cves',
    content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS cves_ai AFTER INSERT ON cves BEGIN
    INSERT INTO cves_fts(rowid, cve_id, description, cwe_ids) VALUES (new.rowid, new.cve_id, new.description, new.cwe_ids);
END;

CREATE TRIGGER IF NOT EXISTS cves_ad AFTER DELETE ON cves BEGIN
    INSERT INTO cves_fts(cves_fts, rowid, cve_id, description, cwe_ids) VALUES('delete', old.rowid, old.cve_id, old.description, old.cwe_ids);
END;

CREATE TRIGGER IF NOT EXISTS cves_au AFTER UPDATE ON cves BEGIN
    INSERT INTO cves_fts(cves_fts, rowid, cve_id, description, cwe_ids) VALUES('delete', old.rowid, old.cve_id, old.description, old.cwe_ids);
    INSERT INTO cves_fts(rowid, cve_id, description, cwe_ids) VALUES (new.rowid, new.cve_id, new.description, new.cwe_ids);
END;
"#;

const WORKSPACE_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'Active',
    app_type TEXT NOT NULL DEFAULT 'web_app',
    source_value TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS targets (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    target_type TEXT NOT NULL,
    project TEXT NOT NULL DEFAULT 'Default',
    status TEXT NOT NULL DEFAULT 'Active',
    last_scanned TEXT NOT NULL DEFAULT 'Never',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS findings (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    severity TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'Open',
    target TEXT NOT NULL DEFAULT '',
    project TEXT NOT NULL DEFAULT 'Default',
    scan_id TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    evidence TEXT NOT NULL DEFAULT '',
    impact TEXT NOT NULL DEFAULT '',
    remediation TEXT NOT NULL DEFAULT '',
    discovered_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    cve_ids TEXT NOT NULL DEFAULT '',
    cwe_ids TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS reports (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    project TEXT NOT NULL DEFAULT 'All Projects',
    format TEXT NOT NULL DEFAULT 'html',
    file_path TEXT NOT NULL,
    findings_count INTEGER NOT NULL DEFAULT 0,
    critical_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'Ready',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS custom_tools (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    category TEXT NOT NULL DEFAULT 'Utility',
    command TEXT NOT NULL,
    target_strategy TEXT NOT NULL DEFAULT 'append',
    target_flag TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
"#;

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    column_def: &str,
) -> Result<(), String> {
    let pragma = format!("PRAGMA table_info({})", table);
    let mut stmt = conn
        .prepare(&pragma)
        .map_err(|error| format!("Failed to inspect table '{}': {}", table, error))?;
    let existing = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| format!("Failed to read columns of '{}': {}", table, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Failed to collect columns of '{}': {}", table, error))?;

    if !existing.iter().any(|name| name == column) {
        let alter = format!("ALTER TABLE {} ADD COLUMN {} {}", table, column, column_def);
        conn.execute(&alter, []).map_err(|error| {
            format!(
                "Failed to add column '{}.{}': {}",
                table, column, error
            )
        })?;
    }

    Ok(())
}

pub fn init_threat_intel_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(THREAT_INTEL_SCHEMA_SQL).map_err(|error| {
        format!("Failed to initialize threat_intel database schema: {}", error)
    })?;

    // Upgrade older cves_fts virtual tables that lacked the `cwe_ids` column.
    let fts_has_cwe = conn
        .prepare("PRAGMA table_info(cves_fts)")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map(|cols| cols.iter().any(|c| c == "cwe_ids"))
        .unwrap_or(true);

    if !fts_has_cwe {
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS cves_ai;
             DROP TRIGGER IF EXISTS cves_ad;
             DROP TRIGGER IF EXISTS cves_au;
             DROP TABLE IF EXISTS cves_fts;
             CREATE VIRTUAL TABLE cves_fts USING fts5(
                 cve_id UNINDEXED,
                 description,
                 cwe_ids,
                 content='cves',
                 content_rowid='rowid'
             );
             CREATE TRIGGER cves_ai AFTER INSERT ON cves BEGIN
                 INSERT INTO cves_fts(rowid, cve_id, description, cwe_ids) VALUES (new.rowid, new.cve_id, new.description, new.cwe_ids);
             END;
             CREATE TRIGGER cves_ad AFTER DELETE ON cves BEGIN
                 INSERT INTO cves_fts(cves_fts, rowid, cve_id, description, cwe_ids) VALUES('delete', old.rowid, old.cve_id, old.description, old.cwe_ids);
             END;
             CREATE TRIGGER cves_au AFTER UPDATE ON cves BEGIN
                 INSERT INTO cves_fts(cves_fts, rowid, cve_id, description, cwe_ids) VALUES('delete', old.rowid, old.cve_id, old.description, old.cwe_ids);
                 INSERT INTO cves_fts(rowid, cve_id, description, cwe_ids) VALUES (new.rowid, new.cve_id, new.description, new.cwe_ids);
             END;",
        )
        .map_err(|e| format!("Failed to upgrade cves_fts schema: {}", e))?;
    }

    let cve_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM cves", [], |r| r.get(0))
        .unwrap_or(0);
    if cve_count > 0 {
        let fts_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM cves_fts", [], |r| r.get(0))
            .unwrap_or(0);
        if fts_count == 0 {
            conn.execute("INSERT INTO cves_fts(cves_fts) VALUES('rebuild')", [])
                .map_err(|e| format!("Failed to rebuild cves_fts index: {}", e))?;
        }
    }

    Ok(())
}

pub fn init_workspace_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(WORKSPACE_SCHEMA_SQL).map_err(|error| {
        format!("Failed to initialize workspace database schema: {}", error)
    })?;

    ensure_column(conn, "findings", "cve_ids", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "findings", "cwe_ids", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "projects", "app_type", "TEXT NOT NULL DEFAULT 'web_app'")?;
    ensure_column(conn, "projects", "source_value", "TEXT NOT NULL DEFAULT ''")?;

    Ok(())
}

/// Initializes both schemas on a single connection (used by legacy migration/tests).
#[cfg(test)]
pub fn init_schema(conn: &Connection) -> Result<(), String> {
    init_threat_intel_schema(conn)?;
    init_workspace_schema(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_init_schema_creates_all_tables_and_is_idempotent() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("first init_schema");
        init_schema(&conn).expect("second init_schema should be idempotent");

        for table in [
            "cves",
            "kev",
            "attack_techniques",
            "capec_entries",
            "sync_state",
            "projects",
            "targets",
            "findings",
            "mitigations",
            "technique_mitigations",
            "reports",
            "custom_tools",
            "osv_vulnerabilities",
            "osv_affected_ranges",
            "epss_scores",
        ] {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .expect("query sqlite_master");
            assert_eq!(exists, 1, "expected table '{}' to exist", table);
        }

        for idx in ["idx_cves_modified", "idx_tech_mit_technique", "idx_osv_ranges_package"] {
            let idx_exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
                    [idx],
                    |row| row.get(0),
                )
                .expect("query index");
            assert_eq!(idx_exists, 1, "expected index '{}' to exist", idx);
        }
    }

    #[test]
    fn test_split_schemas_only_create_their_own_tables() {
        let ti = Connection::open_in_memory().unwrap();
        init_threat_intel_schema(&ti).unwrap();
        let has_cves: i64 = ti
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='cves'", [], |r| r.get(0))
            .unwrap();
        let has_projects: i64 = ti
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='projects'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(has_cves, 1);
        assert_eq!(has_projects, 0);

        let ws = Connection::open_in_memory().unwrap();
        init_workspace_schema(&ws).unwrap();
        let ws_projects: i64 = ws
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='projects'", [], |r| r.get(0))
            .unwrap();
        let ws_cves: i64 = ws
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='cves'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ws_projects, 1);
        assert_eq!(ws_cves, 0);
    }

    #[test]
    fn test_init_schema_migrates_legacy_findings_table() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(
            "CREATE TABLE findings (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                severity TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'Open',
                target TEXT NOT NULL DEFAULT '',
                project TEXT NOT NULL DEFAULT 'Default',
                scan_id TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                evidence TEXT NOT NULL DEFAULT '',
                impact TEXT NOT NULL DEFAULT '',
                remediation TEXT NOT NULL DEFAULT '',
                discovered_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            INSERT INTO findings (id, title, severity, discovered_at, updated_at)
            VALUES ('f-old', 'Legacy Finding', 'High', '2026-01-01', '2026-01-01');",
        )
        .expect("seed legacy schema");

        init_workspace_schema(&conn).expect("migrate legacy db");

        let (title, cve_ids, cwe_ids): (String, String, String) = conn
            .query_row(
                "SELECT title, cve_ids, cwe_ids FROM findings WHERE id = 'f-old'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("query migrated row");
        assert_eq!(title, "Legacy Finding");
        assert_eq!(cve_ids, "");
        assert_eq!(cwe_ids, "");
    }
}
