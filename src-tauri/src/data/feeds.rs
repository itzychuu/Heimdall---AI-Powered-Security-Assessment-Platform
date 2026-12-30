use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde_json::Value;

use std::time::Duration;

use super::nvd_sync;

pub const SYNC_SOURCE_KEV: &str = "kev";
pub const SYNC_SOURCE_MITRE_CTI: &str = "mitre_cti";
const SYNC_SOURCE_MITRE_MITIGATIONS: &str = "mitre_mitigations";
pub const DAILY_REFRESH_SECS: i64 = 24 * 60 * 60;
const KEV_FEED_URL: &str =
    "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";

/// Returns true if `source` has never synced, has an unparseable timestamp,
/// or is at least `max_age_secs` older than `now_secs`.
pub fn is_source_stale(conn: &Connection, source: &str, max_age_secs: i64, now_secs: i64) -> bool {
    match nvd_sync::get_last_synced(conn, source) {
        Ok(Some(ts)) => match nvd_sync::parse_iso8601_utc_secs(&ts) {
            Some(last_secs) => now_secs.saturating_sub(last_secs) >= max_age_secs,
            None => true,
        },
        _ => true,
    }
}

fn table_row_count(conn: &Connection, table: &str) -> Result<i64, String> {
    let sql = match table {
        "kev" => "SELECT COUNT(*) FROM kev",
        "attack_techniques" => "SELECT COUNT(*) FROM attack_techniques",
        "mitigations" => "SELECT COUNT(*) FROM mitigations",
        _ => return Err(format!("Unsupported table '{}' for row count.", table)),
    };

    conn.query_row(sql, [], |row| row.get(0))
        .map_err(|error| format!("Failed to count rows in '{}': {}", table, error))
}

pub fn seed_static_feeds(
    conn: &Connection,
    data_dir: &Path,
) -> (Option<usize>, Option<(usize, usize)>, Option<(usize, usize)>) {
    let now_secs = nvd_sync::current_unix_secs();
    let now = nvd_sync::format_unix_utc(now_secs);

    // KEV refreshes when empty OR stale (>24h), unlike MITRE CTI which seeds once ever.
    let kev_stale = is_source_stale(conn, SYNC_SOURCE_KEV, DAILY_REFRESH_SECS, now_secs)
        || matches!(table_row_count(conn, "kev"), Ok(0));
    let kev_loaded = if kev_stale {
        let kev_path = data_dir.join("kev.json");
        match load_kev(conn, &kev_path) {
            Ok(written) => {
                if let Err(err) = nvd_sync::set_last_synced(conn, SYNC_SOURCE_KEV, &now) {
                    eprintln!("seed_static_feeds: failed to record kev sync_state: {}", err);
                }
                eprintln!("seed_static_feeds: loaded {} KEV record(s)", written);
                Some(written)
            }
            Err(err) => {
                eprintln!("seed_static_feeds: failed to load KEV feed: {}", err);
                None
            }
        }
    } else {
        None
    };

    let mitre_loaded = match (
        nvd_sync::get_last_synced(conn, SYNC_SOURCE_MITRE_CTI),
        table_row_count(conn, "attack_techniques"),
    ) {
        (Ok(None), Ok(0)) => {
            let cti_dir = data_dir.join("cti-master");
            match load_mitre_cti(conn, &cti_dir) {
                Ok((techniques, capec)) => {
                    if let Err(err) = nvd_sync::set_last_synced(conn, SYNC_SOURCE_MITRE_CTI, &now) {
                        eprintln!("seed_static_feeds: failed to record mitre_cti sync_state: {}", err);
                    }
                    eprintln!(
                        "seed_static_feeds: loaded {} ATT&CK technique(s) and {} CAPEC entr(ies)",
                        techniques, capec
                    );
                    Some((techniques, capec))
                }
                Err(err) => {
                    eprintln!("seed_static_feeds: failed to load MITRE CTI feed: {}", err);
                    None
                }
            }
        }
        (Ok(Some(_)), _) | (_, Ok(_)) => None,
        (Err(err), _) | (_, Err(err)) => {
            eprintln!("seed_static_feeds: failed checking MITRE CTI state: {}", err);
            None
        }
    };

    let mitigations_loaded = match (
        nvd_sync::get_last_synced(conn, SYNC_SOURCE_MITRE_MITIGATIONS),
        table_row_count(conn, "mitigations"),
    ) {
        (Ok(None), Ok(0)) => {
            let cti_dir = data_dir.join("cti-master");
            match load_mitre_mitigations(conn, &cti_dir) {
                Ok((mitigations, links)) => {
                    if let Err(err) =
                        nvd_sync::set_last_synced(conn, SYNC_SOURCE_MITRE_MITIGATIONS, &now)
                    {
                        eprintln!(
                            "seed_static_feeds: failed to record mitre_mitigations sync_state: {}",
                            err
                        );
                    }
                    eprintln!(
                        "seed_static_feeds: loaded {} mitigation(s) and {} technique mitigation link(s)",
                        mitigations, links
                    );
                    Some((mitigations, links))
                }
                Err(err) => {
                    eprintln!("seed_static_feeds: failed to load MITRE mitigations: {}", err);
                    None
                }
            }
        }
        (Ok(Some(_)), _) | (_, Ok(_)) => None,
        (Err(err), _) | (_, Err(err)) => {
            eprintln!("seed_static_feeds: failed checking MITRE mitigations state: {}", err);
            None
        }
    };

    (kev_loaded, mitre_loaded, mitigations_loaded)
}

/// Replaces the entire `kev` table contents atomically inside one transaction
/// so removed upstream entries do not linger and failures leave prior rows intact.
pub fn replace_kev_from_json(conn: &Connection, contents: &str) -> Result<usize, String> {
    if contents.trim().is_empty() {
        return Err("KEV JSON content is empty.".to_string());
    }
    let root: Value = serde_json::from_str(contents)
        .map_err(|error| format!("Failed to parse KEV JSON: {}", error))?;
    let vulnerabilities = root
        .get("vulnerabilities")
        .and_then(Value::as_array)
        .ok_or_else(|| "KEV JSON is missing a top-level 'vulnerabilities' array.".to_string())?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start KEV replace transaction: {}", error))?;

    tx.execute("DELETE FROM kev", [])
        .map_err(|error| format!("Failed to clear stale KEV rows: {}", error))?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO kev (cve_id, vendor_project, product, date_added, known_ransomware)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(cve_id) DO UPDATE SET
                     vendor_project = excluded.vendor_project,
                     product = excluded.product,
                     date_added = excluded.date_added,
                     known_ransomware = excluded.known_ransomware",
            )
            .map_err(|error| format!("Failed to prepare KEV insert statement: {}", error))?;

        for item in vulnerabilities {
            let Some(cve_id) = item
                .get("cveID")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                skipped += 1;
                continue;
            };
            let vendor_project = item.get("vendorProject").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let product = item.get("product").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let date_added = item.get("dateAdded").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let known_ransomware = item
                .get("knownRansomwareCampaignUse")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            stmt.execute(params![cve_id, vendor_project, product, date_added, known_ransomware])
                .map_err(|error| format!("Failed to insert KEV entry '{}': {}", cve_id, error))?;
            written += 1;
        }
    }

    tx.commit()
        .map_err(|error| format!("Failed to commit KEV replace transaction: {}", error))?;

    if skipped > 0 {
        eprintln!("replace_kev_from_json: skipped {} invalid KEV record(s)", skipped);
    }

    Ok(written)
}

pub async fn refresh_kev_live(conn: &Connection) -> Result<usize, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .user_agent("Heimdall-Security-Platform/0.1")
        .build()
        .map_err(|e| format!("Failed to build KEV HTTP client: {}", e))?;

    let resp = client
        .get(KEV_FEED_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch live KEV feed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("KEV feed returned HTTP status {}.", resp.status()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read KEV response body: {}", e))?;

    let written = replace_kev_from_json(conn, &body)?;
    let now = nvd_sync::format_unix_utc(nvd_sync::current_unix_secs());
    nvd_sync::set_last_synced(conn, SYNC_SOURCE_KEV, &now)?;
    eprintln!("refresh_kev_live: refreshed {} KEV record(s)", written);
    Ok(written)
}

pub fn load_kev(conn: &Connection, path: &Path) -> Result<usize, String> {
    let contents = fs::read_to_string(path).map_err(|error| {
        format!(
            "Failed to read KEV file '{}': {}",
            path.display(),
            error
        )
    })?;

    if contents.trim().is_empty() {
        return Err(format!("KEV file '{}' is empty.", path.display()));
    }

    let root: Value = serde_json::from_str(&contents).map_err(|error| {
        format!(
            "Failed to parse KEV JSON '{}': {}",
            path.display(),
            error
        )
    })?;

    let vulnerabilities = root
        .get("vulnerabilities")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!(
                "KEV JSON '{}' is missing a top-level 'vulnerabilities' array.",
                path.display()
            )
        })?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start KEV transaction: {}", error))?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut skip_reasons = Vec::new();

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO kev (cve_id, vendor_project, product, date_added, known_ransomware)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(cve_id) DO UPDATE SET
                     vendor_project = excluded.vendor_project,
                     product = excluded.product,
                     date_added = excluded.date_added,
                     known_ransomware = excluded.known_ransomware",
            )
            .map_err(|error| format!("Failed to prepare KEV upsert statement: {}", error))?;

        for (idx, item) in vulnerabilities.iter().enumerate() {
            let cve_id = item
                .get("cveID")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let Some(cve_id) = cve_id else {
                skipped += 1;
                if skip_reasons.len() < 10 {
                    skip_reasons.push(format!("index {}: missing or empty cveID", idx));
                }
                continue;
            };

            let vendor_project = item
                .get("vendorProject")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let product = item
                .get("product")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let date_added = item
                .get("dateAdded")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let known_ransomware = item
                .get("knownRansomwareCampaignUse")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            stmt.execute(params![cve_id, vendor_project, product, date_added, known_ransomware])
                .map_err(|error| {
                    format!("Failed to upsert KEV entry '{}': {}", cve_id, error)
                })?;
            written += 1;
        }
    }

    tx.commit()
        .map_err(|error| format!("Failed to commit KEV transaction: {}", error))?;

    if skipped > 0 {
        eprintln!(
            "load_kev: skipped {} record(s) from '{}' (sample reasons: {})",
            skipped,
            path.display(),
            skip_reasons.join("; ")
        );
    }

    Ok(written)
}

pub fn load_mitre_cti(conn: &Connection, cti_dir: &Path) -> Result<(usize, usize), String> {
    if !cti_dir.is_dir() {
        return Err(format!(
            "MITRE CTI directory '{}' does not exist or is not a directory.",
            cti_dir.display()
        ));
    }

    let attack_bundles = discover_attack_bundles(cti_dir);
    let capec_bundle = discover_capec_bundle(cti_dir);

    let mut techniques_written = 0usize;
    let mut capec_written = 0usize;

    for bundle_path in &attack_bundles {
        techniques_written += load_attack_bundle(conn, bundle_path)?;
    }

    if let Some(capec_path) = capec_bundle {
        capec_written += load_capec_bundle(conn, &capec_path)?;
    }

    Ok((techniques_written, capec_written))
}

pub fn load_mitre_mitigations(conn: &Connection, cti_dir: &Path) -> Result<(usize, usize), String> {
    if !cti_dir.is_dir() {
        return Err(format!(
            "MITRE CTI directory '{}' does not exist or is not a directory.",
            cti_dir.display()
        ));
    }

    let bundles = discover_attack_bundles(cti_dir);
    let mut mitigations_written = 0usize;
    let mut links_written = 0usize;
    let mut skipped_links = 0usize;

    for bundle_path in &bundles {
        let objects = read_stix_objects(bundle_path)?;
        let mut coa_stix_to_id: HashMap<String, String> = HashMap::new();
        let mut tech_stix_to_id: HashMap<String, String> = HashMap::new();

        let tx = conn
            .unchecked_transaction()
            .map_err(|error| format!("Failed to start mitigations transaction: {}", error))?;

        {
            let mut mit_stmt = tx
                .prepare(
                    "INSERT INTO mitigations (mitigation_id, name, description)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(mitigation_id) DO UPDATE SET
                         name = excluded.name,
                         description = excluded.description",
                )
                .map_err(|error| format!("Failed to prepare mitigations upsert: {}", error))?;

            let mut link_stmt = tx
                .prepare(
                    "INSERT INTO technique_mitigations (technique_id, mitigation_id, description)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(technique_id, mitigation_id) DO UPDATE SET
                         description = excluded.description",
                )
                .map_err(|error| {
                    format!("Failed to prepare technique_mitigations upsert: {}", error)
                })?;

            // First pass: active course-of-action and attack-pattern STIX ID maps
            for obj in &objects {
                let deprecated = obj
                    .get("x_mitre_deprecated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let revoked = obj.get("revoked").and_then(Value::as_bool).unwrap_or(false);
                if deprecated || revoked {
                    continue;
                }

                let obj_type = obj.get("type").and_then(Value::as_str);
                let stix_id = match obj.get("id").and_then(Value::as_str) {
                    Some(id) => id,
                    None => continue,
                };
                let ext_id = obj
                    .get("external_references")
                    .and_then(Value::as_array)
                    .and_then(|refs| {
                        refs.iter().find_map(|r| {
                            let source = r.get("source_name").and_then(Value::as_str)?;
                            if is_attack_source(source) {
                                r.get("external_id")
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                            } else {
                                None
                            }
                        })
                    });

                let Some(ext_id) = ext_id else {
                    continue;
                };

                match obj_type {
                    Some("course-of-action") => {
                        let name = obj
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or("");
                        let description = obj
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or("");
                        mit_stmt
                            .execute(params![ext_id, name, description])
                            .map_err(|error| {
                                format!("Failed to upsert mitigation '{}': {}", ext_id, error)
                            })?;
                        coa_stix_to_id.insert(stix_id.to_string(), ext_id.to_string());
                        mitigations_written += 1;
                    }
                    Some("attack-pattern") => {
                        tech_stix_to_id.insert(stix_id.to_string(), ext_id.to_string());
                    }
                    _ => {}
                }
            }

            // Second pass: active 'mitigates' relationships
            for obj in &objects {
                if obj.get("type").and_then(Value::as_str) != Some("relationship") {
                    continue;
                }
                if obj.get("relationship_type").and_then(Value::as_str) != Some("mitigates") {
                    continue;
                }
                let deprecated = obj
                    .get("x_mitre_deprecated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let revoked = obj.get("revoked").and_then(Value::as_bool).unwrap_or(false);
                if deprecated || revoked {
                    continue;
                }

                let source_ref = obj.get("source_ref").and_then(Value::as_str);
                let target_ref = obj.get("target_ref").and_then(Value::as_str);
                match (
                    source_ref.and_then(|s| coa_stix_to_id.get(s)),
                    target_ref.and_then(|t| tech_stix_to_id.get(t)),
                ) {
                    (Some(mitigation_id), Some(technique_id)) => {
                        let description = obj
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or("");
                        link_stmt
                            .execute(params![technique_id, mitigation_id, description])
                            .map_err(|error| {
                                format!(
                                    "Failed to upsert mitigation link '{}' -> '{}': {}",
                                    mitigation_id, technique_id, error
                                )
                            })?;
                        links_written += 1;
                    }
                    _ => {
                        skipped_links += 1;
                    }
                }
            }
        }

        tx.commit()
            .map_err(|error| format!("Failed to commit mitigations transaction: {}", error))?;
    }

    if skipped_links > 0 {
        eprintln!(
            "load_mitre_mitigations: skipped {} unresolved mitigates relationship(s)",
            skipped_links
        );
    }

    Ok((mitigations_written, links_written))
}

fn discover_attack_bundles(cti_dir: &Path) -> Vec<PathBuf> {
    let candidates = [
        ("enterprise-attack", "enterprise-attack.json"),
        ("ics-attack", "ics-attack.json"),
        ("mobile-attack", "mobile-attack.json"),
        ("pre-attack", "pre-attack.json"),
    ];

    let mut bundles = Vec::new();
    for (subdir, filename) in candidates {
        let path = cti_dir.join(subdir).join(filename);
        if path.is_file() {
            bundles.push(path);
        }
    }

    bundles
}

fn discover_capec_bundle(cti_dir: &Path) -> Option<PathBuf> {
    let capec_dir = cti_dir.join("capec");
    if !capec_dir.is_dir() {
        return None;
    }

    let direct = capec_dir.join("stix-capec.json");
    if direct.is_file() {
        return Some(direct);
    }

    let mut versioned: Vec<(Vec<u32>, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&capec_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let candidate = path.join("stix-capec.json");
            if candidate.is_file() {
                let version_key = entry
                    .file_name()
                    .to_string_lossy()
                    .split('.')
                    .map(|part| part.parse::<u32>().unwrap_or(0))
                    .collect::<Vec<_>>();
                versioned.push((version_key, candidate));
            }
        }
    }

    versioned.sort_by(|a, b| a.0.cmp(&b.0));
    versioned.pop().map(|(_, path)| path)
}

fn read_stix_objects(path: &Path) -> Result<Vec<Value>, String> {
    let contents = fs::read_to_string(path).map_err(|error| {
        format!(
            "Failed to read STIX bundle '{}': {}",
            path.display(),
            error
        )
    })?;

    let bundle: Value = serde_json::from_str(&contents).map_err(|error| {
        format!(
            "Failed to parse STIX bundle '{}': {}",
            path.display(),
            error
        )
    })?;

    let objects = bundle
        .get("objects")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!(
                "STIX bundle '{}' is missing a top-level 'objects' array.",
                path.display()
            )
        })?;

    Ok(objects.clone())
}

fn is_attack_source(source_name: &str) -> bool {
    matches!(
        source_name,
        "mitre-attack" | "mitre-ics-attack" | "mitre-mobile-attack" | "mitre-pre-attack"
    )
}

fn load_attack_bundle(conn: &Connection, path: &Path) -> Result<usize, String> {
    let objects = read_stix_objects(path)?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start ATT&CK transaction: {}", error))?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut skip_reasons = Vec::new();

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO attack_techniques (technique_id, name, tactic, description)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(technique_id) DO UPDATE SET
                     name = excluded.name,
                     tactic = excluded.tactic,
                     description = excluded.description",
            )
            .map_err(|error| format!("Failed to prepare ATT&CK upsert statement: {}", error))?;

        for obj in &objects {
            if obj.get("type").and_then(Value::as_str) != Some("attack-pattern") {
                continue;
            }

            let ext_refs = match obj.get("external_references").and_then(Value::as_array) {
                Some(refs) => refs,
                None => {
                    skipped += 1;
                    if skip_reasons.len() < 10 {
                        let id = obj.get("id").and_then(Value::as_str).unwrap_or("unknown");
                        skip_reasons.push(format!("{}: missing external_references", id));
                    }
                    continue;
                }
            };

            let technique_id = ext_refs.iter().find_map(|r| {
                let source = r.get("source_name").and_then(Value::as_str)?;
                if is_attack_source(source) {
                    r.get("external_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                } else {
                    None
                }
            });

            let Some(technique_id) = technique_id else {
                skipped += 1;
                if skip_reasons.len() < 10 {
                    let id = obj.get("id").and_then(Value::as_str).unwrap_or("unknown");
                    skip_reasons.push(format!(
                        "{}: missing mitre-attack external_id",
                        id
                    ));
                }
                continue;
            };

            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let description = obj
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            let tactic = obj
                .get("kill_chain_phases")
                .and_then(Value::as_array)
                .map(|phases| {
                    let mut seen = HashSet::new();
                    phases
                        .iter()
                        .filter_map(|phase| {
                            phase
                                .get("phase_name")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty() && seen.insert(*s))
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();

            stmt.execute(params![technique_id, name, tactic, description])
                .map_err(|error| {
                    format!("Failed to upsert ATT&CK technique '{}': {}", technique_id, error)
                })?;
            written += 1;
        }
    }

    tx.commit()
        .map_err(|error| format!("Failed to commit ATT&CK transaction: {}", error))?;

    if skipped > 0 {
        eprintln!(
            "load_mitre_cti (ATT&CK): skipped {} attack-pattern record(s) from '{}' (sample reasons: {})",
            skipped,
            path.display(),
            skip_reasons.join("; ")
        );
    }

    Ok(written)
}

fn load_capec_bundle(conn: &Connection, path: &Path) -> Result<usize, String> {
    let objects = read_stix_objects(path)?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start CAPEC transaction: {}", error))?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut skip_reasons = Vec::new();

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO capec_entries (capec_id, name, description, cwe_ids, attack_technique_ids)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(capec_id) DO UPDATE SET
                     name = excluded.name,
                     description = excluded.description,
                     cwe_ids = excluded.cwe_ids,
                     attack_technique_ids = excluded.attack_technique_ids",
            )
            .map_err(|error| format!("Failed to prepare CAPEC upsert statement: {}", error))?;

        for obj in &objects {
            if obj.get("type").and_then(Value::as_str) != Some("attack-pattern") {
                continue;
            }

            let ext_refs = match obj.get("external_references").and_then(Value::as_array) {
                Some(refs) => refs,
                None => {
                    skipped += 1;
                    if skip_reasons.len() < 10 {
                        let id = obj.get("id").and_then(Value::as_str).unwrap_or("unknown");
                        skip_reasons.push(format!("{}: missing external_references", id));
                    }
                    continue;
                }
            };

            let mut capec_id: Option<&str> = None;
            let mut cwe_ids = Vec::new();
            let mut cwe_seen = HashSet::new();
            let mut attack_ids = Vec::new();
            let mut attack_seen = HashSet::new();

            for r in ext_refs {
                let source = match r.get("source_name").and_then(Value::as_str) {
                    Some(s) => s,
                    None => continue,
                };
                let ext_id = match r
                    .get("external_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(id) => id,
                    None => continue,
                };

                if source.eq_ignore_ascii_case("capec") && capec_id.is_none() {
                    capec_id = Some(ext_id);
                } else if source.eq_ignore_ascii_case("cwe") {
                    if cwe_seen.insert(ext_id) {
                        cwe_ids.push(ext_id);
                    }
                } else if source.eq_ignore_ascii_case("attack")
                    || source.eq_ignore_ascii_case("mitre-attack")
                {
                    if attack_seen.insert(ext_id) {
                        attack_ids.push(ext_id);
                    }
                }
            }

            let Some(capec_id) = capec_id else {
                skipped += 1;
                if skip_reasons.len() < 10 {
                    let id = obj.get("id").and_then(Value::as_str).unwrap_or("unknown");
                    skip_reasons.push(format!("{}: missing capec external_id", id));
                }
                continue;
            };

            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let description = obj
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            stmt.execute(params![
                capec_id,
                name,
                description,
                cwe_ids.join(","),
                attack_ids.join(",")
            ])
            .map_err(|error| {
                format!("Failed to upsert CAPEC entry '{}': {}", capec_id, error)
            })?;
            written += 1;
        }
    }

    tx.commit()
        .map_err(|error| format!("Failed to commit CAPEC transaction: {}", error))?;

    if skipped > 0 {
        eprintln!(
            "load_mitre_cti (CAPEC): skipped {} attack-pattern record(s) from '{}' (sample reasons: {})",
            skipped,
            path.display(),
            skip_reasons.join("; ")
        );
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("heimdall-test-{}-{}", label, nanos));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn test_load_kev_parses_and_skips_invalid_records() {
        let dir = temp_dir("kev");
        let path = dir.join("kev.json");
        let sample = r#"{
            "vulnerabilities": [
                {
                    "cveID": "CVE-2024-0001",
                    "vendorProject": "Acme",
                    "product": "Widget",
                    "dateAdded": "2024-05-01",
                    "knownRansomwareCampaignUse": "Known"
                },
                {
                    "vendorProject": "MissingIdCorp",
                    "product": "Broken"
                }
            ]
        }"#;
        fs::write(&path, sample).expect("write sample kev.json");

        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");

        let written = load_kev(&conn, &path).expect("load_kev should succeed");
        assert_eq!(written, 1);

        let (vendor, product, date_added, ransomware): (String, String, String, String) = conn
            .query_row(
                "SELECT vendor_project, product, date_added, known_ransomware FROM kev WHERE cve_id = ?1",
                ["CVE-2024-0001"],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("query inserted kev row");
        assert_eq!(vendor, "Acme");
        assert_eq!(product, "Widget");
        assert_eq!(date_added, "2024-05-01");
        assert_eq!(ransomware, "Known");

        // Re-running should upsert cleanly without duplicating rows
        let rewritten = load_kev(&conn, &path).expect("second load_kev");
        assert_eq!(rewritten, 1);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM kev", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_mitre_cti_fixture() {
        let dir = temp_dir("cti");
        fs::create_dir_all(dir.join("enterprise-attack")).unwrap();
        fs::create_dir_all(dir.join("capec/2.1")).unwrap();

        let attack_bundle = r#"{
            "type": "bundle",
            "objects": [
                {
                    "type": "attack-pattern",
                    "id": "attack-pattern--1",
                    "name": "Process Injection",
                    "description": "Inject code into processes.",
                    "external_references": [
                        { "source_name": "mitre-attack", "external_id": "T1055" }
                    ],
                    "kill_chain_phases": [
                        { "kill_chain_name": "mitre-attack", "phase_name": "defense-evasion" },
                        { "kill_chain_name": "mitre-attack", "phase_name": "privilege-escalation" }
                    ]
                },
                {
                    "type": "malware",
                    "id": "malware--1",
                    "name": "Ignored"
                },
                {
                    "type": "attack-pattern",
                    "id": "attack-pattern--bad",
                    "name": "Missing ref"
                }
            ]
        }"#;
        fs::write(dir.join("enterprise-attack/enterprise-attack.json"), attack_bundle).unwrap();

        let capec_bundle = r#"{
            "type": "bundle",
            "objects": [
                {
                    "type": "attack-pattern",
                    "id": "attack-pattern--cap1",
                    "name": "Accessing Functionality Not Properly Constrained by ACLs",
                    "description": "ACL bypass pattern.",
                    "external_references": [
                        { "source_name": "capec", "external_id": "CAPEC-1" },
                        { "source_name": "cwe", "external_id": "CWE-276" },
                        { "source_name": "cwe", "external_id": "CWE-285" },
                        { "source_name": "ATTACK", "external_id": "T1574.010" }
                    ]
                }
            ]
        }"#;
        fs::write(dir.join("capec/2.1/stix-capec.json"), capec_bundle).unwrap();

        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");

        let (techniques, capec) = load_mitre_cti(&conn, &dir).expect("load_mitre_cti");
        assert_eq!(techniques, 1);
        assert_eq!(capec, 1);

        let (t_name, tactic): (String, String) = conn
            .query_row(
                "SELECT name, tactic FROM attack_techniques WHERE technique_id = ?1",
                ["T1055"],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(t_name, "Process Injection");
        assert_eq!(tactic, "defense-evasion,privilege-escalation");

        let (cwe_ids, attack_ids): (String, String) = conn
            .query_row(
                "SELECT cwe_ids, attack_technique_ids FROM capec_entries WHERE capec_id = ?1",
                ["CAPEC-1"],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cwe_ids, "CWE-276,CWE-285");
        assert_eq!(attack_ids, "T1574.010");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_mitre_cti_real_data_if_present() {
        let cti_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/cti-master");
        if !cti_dir.is_dir() {
            return;
        }

        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");

        let (techniques, capec) =
            load_mitre_cti(&conn, &cti_dir).expect("load real MITRE CTI bundles");
        eprintln!(
            "REAL MITRE CTI counts: techniques={}, capec_entries={}",
            techniques, capec
        );
        assert!(techniques > 0, "expected ATT&CK techniques to be loaded");
        assert!(capec > 0, "expected CAPEC entries to be loaded");
    }

    #[test]
    fn test_seed_static_feeds_real_data_runs_once() {
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        if !data_dir.join("kev.json").is_file() || !data_dir.join("cti-master").is_dir() {
            return;
        }

        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");

        let (kev_first, mitre_first, mit_first) = seed_static_feeds(&conn, &data_dir);
        let kev_written = kev_first.expect("first run should load kev.json");
        let (tech_written, capec_written) = mitre_first.expect("first run should load cti-master");
        let (mit_written, link_written) = mit_first.expect("first run should load mitigations");
        assert!(kev_written > 0);
        assert!(tech_written > 0);
        assert!(capec_written > 0);
        assert!(mit_written > 0);
        assert!(link_written > 0);

        let kev_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM kev", [], |r| r.get(0))
            .unwrap();
        let tech_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM attack_techniques", [], |r| r.get(0))
            .unwrap();
        let capec_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM capec_entries", [], |r| r.get(0))
            .unwrap();
        let mit_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM mitigations", [], |r| r.get(0))
            .unwrap();
        let link_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM technique_mitigations", [], |r| r.get(0))
            .unwrap();
        eprintln!(
            "REAL SEED counts: kev={}, attack_techniques={}, capec_entries={}, mitigations={}, technique_mitigations={}",
            kev_count, tech_count, capec_count, mit_count, link_count
        );

        assert!(nvd_sync::get_last_synced(&conn, SYNC_SOURCE_KEV).unwrap().is_some());
        assert!(nvd_sync::get_last_synced(&conn, SYNC_SOURCE_MITRE_CTI).unwrap().is_some());
        assert!(nvd_sync::get_last_synced(&conn, SYNC_SOURCE_MITRE_MITIGATIONS).unwrap().is_some());

        let (kev_second, mitre_second, mit_second) = seed_static_feeds(&conn, &data_dir);
        assert_eq!(kev_second, None, "second run must skip KEV reload");
        assert_eq!(mitre_second, None, "second run must skip MITRE CTI reload");
        assert_eq!(mit_second, None, "second run must skip mitigations reload");

        let kev_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM kev", [], |r| r.get(0))
            .unwrap();
        let tech_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM attack_techniques", [], |r| r.get(0))
            .unwrap();
        let capec_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM capec_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kev_count_after, kev_count);
        assert_eq!(tech_count_after, tech_count);
        assert_eq!(capec_count_after, capec_count);
    }

    #[test]
    fn test_kev_staleness_gate_and_replace() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        let now = nvd_sync::current_unix_secs();
        assert!(is_source_stale(&conn, SYNC_SOURCE_KEV, DAILY_REFRESH_SECS, now));

        let fresh_ts = nvd_sync::format_unix_utc(now - 3600);
        nvd_sync::set_last_synced(&conn, SYNC_SOURCE_KEV, &fresh_ts).unwrap();
        assert!(!is_source_stale(&conn, SYNC_SOURCE_KEV, DAILY_REFRESH_SECS, now));

        let stale_ts = nvd_sync::format_unix_utc(now - DAILY_REFRESH_SECS - 60);
        nvd_sync::set_last_synced(&conn, SYNC_SOURCE_KEV, &stale_ts).unwrap();
        assert!(is_source_stale(&conn, SYNC_SOURCE_KEV, DAILY_REFRESH_SECS, now));

        // Verify full replace removes stale rows atomically.
        let v1 = r#"{"vulnerabilities":[
            {"cveID":"CVE-2024-0001","vendorProject":"V1","product":"P1","dateAdded":"2024-01-01","knownRansomwareCampaignUse":"Unknown"},
            {"cveID":"CVE-2024-0002","vendorProject":"V2","product":"P2","dateAdded":"2024-01-02","knownRansomwareCampaignUse":"Known"}
        ]}"#;
        assert_eq!(replace_kev_from_json(&conn, v1).unwrap(), 2);

        let v2 = r#"{"vulnerabilities":[
            {"cveID":"CVE-2024-0002","vendorProject":"V2","product":"P2","dateAdded":"2024-01-02","knownRansomwareCampaignUse":"Known"}
        ]}"#;
        assert_eq!(replace_kev_from_json(&conn, v2).unwrap(), 1);
        let remaining: i64 = conn.query_row("SELECT COUNT(*) FROM kev", [], |r| r.get(0)).unwrap();
        assert_eq!(remaining, 1);
    }
}
