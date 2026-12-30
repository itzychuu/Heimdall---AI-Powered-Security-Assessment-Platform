use std::io::{Cursor, Read};
use std::time::Duration;

use rusqlite::{params, Connection};
use serde_json::Value;
use zip::ZipArchive;

use super::nvd_sync;

pub const SYNC_SOURCE_OSV: &str = "osv";

/// Only ecosystems corresponding to supported dependency manifests in Part 2.
pub const TARGET_ECOSYSTEMS: &[&str] = &[
    "npm",
    "PyPI",
    "crates.io",
    "Go",
    "Packagist",
    "RubyGems",
    "Maven",
];

const OSV_BUCKET_BASE: &str = "https://storage.googleapis.com/osv-vulnerabilities";

fn is_target_ecosystem(eco: &str) -> bool {
    TARGET_ECOSYSTEMS
        .iter()
        .any(|target| target.eq_ignore_ascii_case(eco))
}

fn extract_severity(value: &Value) -> String {
    if let Some(arr) = value.get("severity").and_then(Value::as_array) {
        if let Some(score) = arr
            .iter()
            .find_map(|entry| entry.get("score").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return score.to_string();
        }
    }
    value
        .get("database_specific")
        .and_then(|db| db.get("severity"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn extract_cve_aliases(value: &Value) -> String {
    let Some(aliases) = value.get("aliases").and_then(Value::as_array) else {
        return String::new();
    };
    let mut cves: Vec<String> = aliases
        .iter()
        .filter_map(Value::as_str)
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.starts_with("CVE-"))
        .collect();
    cves.sort();
    cves.dedup();
    cves.join(",")
}

/// Parses a single OSV JSON record and upserts it into `osv_vulnerabilities`
/// and `osv_affected_ranges` if it affects at least one target ecosystem.
/// Returns `(inserted_vuln, range_rows_written)`.
pub fn parse_and_upsert_osv_record(
    conn: &Connection,
    value: &Value,
) -> Result<(bool, usize), String> {
    let Some(osv_id) = value
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err("OSV record missing 'id'".to_string());
    };

    let Some(affected) = value.get("affected").and_then(Value::as_array) else {
        return Ok((false, 0));
    };

    let mut range_rows: Vec<(String, String, String, Option<String>)> = Vec::new();
    for entry in affected {
        let Some(pkg) = entry.get("package") else {
            continue;
        };
        let Some(ecosystem) = pkg
            .get("ecosystem")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|e| is_target_ecosystem(e))
        else {
            continue;
        };
        let Some(package_name) = pkg
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        let Some(ranges) = entry.get("ranges").and_then(Value::as_array) else {
            continue;
        };

        for range in ranges {
            let Some(events) = range.get("events").and_then(Value::as_array) else {
                continue;
            };
            let mut current_intro: Option<String> = None;
            for ev in events {
                if let Some(intro) = ev.get("introduced").and_then(Value::as_str) {
                    if let Some(prev) = current_intro.take() {
                        range_rows.push((
                            ecosystem.to_string(),
                            package_name.to_string(),
                            prev,
                            None,
                        ));
                    }
                    let trimmed = intro.trim();
                    current_intro = Some(if trimmed.is_empty() {
                        "0".to_string()
                    } else {
                        trimmed.to_string()
                    });
                } else if let Some(fixed) = ev.get("fixed").and_then(Value::as_str) {
                    let intro = current_intro.take().unwrap_or_else(|| "0".to_string());
                    let fixed_trimmed = fixed.trim();
                    let fixed_opt = if fixed_trimmed.is_empty() {
                        None
                    } else {
                        Some(fixed_trimmed.to_string())
                    };
                    range_rows.push((
                        ecosystem.to_string(),
                        package_name.to_string(),
                        intro,
                        fixed_opt,
                    ));
                }
            }
            if let Some(open_intro) = current_intro {
                range_rows.push((
                    ecosystem.to_string(),
                    package_name.to_string(),
                    open_intro,
                    None,
                ));
            }
        }
    }

    if range_rows.is_empty() {
        return Ok((false, 0));
    }

    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| value.get("details").and_then(Value::as_str))
        .unwrap_or("")
        .chars()
        .take(500)
        .collect::<String>();
    let severity = extract_severity(value);
    let published = value
        .get("published")
        .and_then(Value::as_str)
        .unwrap_or("");
    let modified = value
        .get("modified")
        .and_then(Value::as_str)
        .unwrap_or("");
    let related_cve_ids = extract_cve_aliases(value);

    conn.execute(
        "INSERT INTO osv_vulnerabilities (osv_id, summary, severity, published, modified, related_cve_ids)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(osv_id) DO UPDATE SET
             summary = excluded.summary,
             severity = excluded.severity,
             published = excluded.published,
             modified = excluded.modified,
             related_cve_ids = excluded.related_cve_ids",
        params![osv_id, summary, severity, published, modified, related_cve_ids],
    )
    .map_err(|e| format!("Failed to upsert OSV vulnerability '{}': {}", osv_id, e))?;

    let mut written = 0usize;
    for (eco, pkg_name, intro, fixed) in range_rows {
        conn.execute(
            "INSERT INTO osv_affected_ranges (osv_id, ecosystem, package_name, introduced_version, fixed_version)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(osv_id, ecosystem, package_name, introduced_version) DO UPDATE SET
                 fixed_version = excluded.fixed_version",
            params![osv_id, eco, pkg_name, intro, fixed],
        )
        .map_err(|e| format!("Failed to upsert OSV range for '{}': {}", osv_id, e))?;
        written += 1;
    }

    Ok((true, written))
}

pub fn ingest_zip_bytes(conn: &Connection, bytes: &[u8]) -> Result<(usize, usize), String> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| format!("Failed to open OSV zip archive: {}", e))?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start OSV ingest transaction: {}", e))?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut buf = Vec::new();

    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if entry.is_dir() || !entry.name().ends_with(".json") {
            continue;
        }
        buf.clear();
        if entry.read_to_end(&mut buf).is_err() {
            skipped += 1;
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(&buf) else {
            skipped += 1;
            continue;
        };
        match parse_and_upsert_osv_record(&tx, &value) {
            Ok((true, _)) => written += 1,
            Ok((false, _)) => skipped += 1,
            Err(_) => skipped += 1,
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit OSV ingest transaction: {}", e))?;

    Ok((written, skipped))
}

/// Downloads per-ecosystem bulk `all.zip` exports from OSV.dev's GCS bucket:
/// https://storage.googleapis.com/osv-vulnerabilities/<ECOSYSTEM>/all.zip
pub async fn full_sync(conn: &Connection) -> Result<usize, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .user_agent("Heimdall-Security-Platform/0.1")
        .build()
        .map_err(|e| format!("Failed to build OSV HTTP client: {}", e))?;

    let mut total_written = 0usize;
    let mut total_skipped = 0usize;

    for eco in TARGET_ECOSYSTEMS {
        let url = format!("{}/{}/all.zip", OSV_BUCKET_BASE, eco);
        let resp = match client.get(&url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                eprintln!("osv_sync: {} returned HTTP {}, skipping ecosystem", eco, r.status());
                continue;
            }
            Err(err) => {
                eprintln!("osv_sync: failed to fetch {}: {}", url, err);
                continue;
            }
        };
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(err) => {
                eprintln!("osv_sync: failed reading {} body: {}", eco, err);
                continue;
            }
        };
        match ingest_zip_bytes(conn, &bytes) {
            Ok((w, s)) => {
                total_written += w;
                total_skipped += s;
                eprintln!("osv_sync: {}: loaded {} record(s), skipped {}", eco, w, s);
            }
            Err(err) => {
                eprintln!("osv_sync: failed ingesting {} archive: {}", eco, err);
            }
        }
    }

    if total_written > 0 {
        let now = nvd_sync::format_unix_utc(nvd_sync::current_unix_secs());
        nvd_sync::set_last_synced(conn, SYNC_SOURCE_OSV, &now)?;
    }

    eprintln!(
        "osv_sync: total loaded {} record(s), skipped {}",
        total_written, total_skipped
    );

    Ok(total_written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;

    #[test]
    fn test_parse_and_upsert_osv_record_and_ecosystem_filter() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        let npm_record: Value = serde_json::from_str(
            r#"{
                "id": "GHSA-29mw-wpgm-hmr9",
                "summary": "Prototype Pollution in lodash",
                "severity": [{ "type": "CVSS_V3", "score": "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:L/A:H" }],
                "published": "2020-07-15T19:00:00Z",
                "modified": "2023-11-09T05:00:00Z",
                "aliases": ["CVE-2020-8203", "SNYK-JS-LODASH-567746"],
                "affected": [
                    {
                        "package": { "ecosystem": "npm", "name": "lodash" },
                        "ranges": [
                            {
                                "type": "SEMVER",
                                "events": [
                                    { "introduced": "0" },
                                    { "fixed": "4.17.19" }
                                ]
                            }
                        ]
                    }
                ]
            }"#,
        )
        .unwrap();

        let (inserted, ranges) = parse_and_upsert_osv_record(&conn, &npm_record).unwrap();
        assert!(inserted);
        assert_eq!(ranges, 1);

        let (summary, cves): (String, String) = conn
            .query_row(
                "SELECT summary, related_cve_ids FROM osv_vulnerabilities WHERE osv_id = 'GHSA-29mw-wpgm-hmr9'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(summary, "Prototype Pollution in lodash");
        assert_eq!(cves, "CVE-2020-8203");

        let (eco, pkg, intro, fixed): (String, String, String, Option<String>) = conn
            .query_row(
                "SELECT ecosystem, package_name, introduced_version, fixed_version
                 FROM osv_affected_ranges
                 WHERE osv_id = 'GHSA-29mw-wpgm-hmr9'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(eco, "npm");
        assert_eq!(pkg, "lodash");
        assert_eq!(intro, "0");
        assert_eq!(fixed.as_deref(), Some("4.17.19"));

        let debian_record: Value = serde_json::from_str(
            r#"{
                "id": "DEBIAN-CVE-2023-0001",
                "summary": "Should be skipped",
                "affected": [
                    {
                        "package": { "ecosystem": "Debian", "name": "openssl" },
                        "ranges": [{ "type": "ECOSYSTEM", "events": [{ "introduced": "0" }] }]
                    }
                ]
            }"#,
        )
        .unwrap();
        let (deb_ins, deb_ranges) = parse_and_upsert_osv_record(&conn, &debian_record).unwrap();
        assert!(!deb_ins);
        assert_eq!(deb_ranges, 0);
    }
}
