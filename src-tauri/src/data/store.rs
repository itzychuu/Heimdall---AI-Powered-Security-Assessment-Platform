use rusqlite::Connection;

const SCHEMA_SQL: &str = r#"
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

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA_SQL).map_err(|error| {
        format!("Failed to initialize Heimdall database schema: {}", error)
    })?;

    ensure_column(conn, "findings", "cve_ids", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "findings", "cwe_ids", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "projects", "app_type", "TEXT NOT NULL DEFAULT 'web_app'")?;
    ensure_column(conn, "projects", "source_value", "TEXT NOT NULL DEFAULT ''")?;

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

        for idx in ["idx_cves_modified", "idx_tech_mit_technique"] {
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

        init_schema(&conn).expect("migrate legacy db");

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
