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
"#;

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA_SQL).map_err(|error| {
        format!("Failed to initialize Heimdall database schema: {}", error)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_init_schema_creates_all_tables_and_is_idempotent() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("first init_schema");
        init_schema(&conn).expect("second init_schema should be idempotent");

        for table in ["cves", "kev", "attack_techniques", "capec_entries", "sync_state"] {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .expect("query sqlite_master");
            assert_eq!(exists, 1, "expected table '{}' to exist", table);
        }

        let idx_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_cves_modified'",
                [],
                |row| row.get(0),
            )
            .expect("query index");
        assert_eq!(idx_exists, 1);
    }
}
