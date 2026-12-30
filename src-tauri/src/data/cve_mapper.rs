use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::analysis::dependencies::DetectedDependency;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OsvMatch {
    pub dependency: DetectedDependency,
    pub osv_id: String,
    pub summary: String,
    pub severity: String,
    pub related_cve_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MappedMitigation {
    pub mitigation_id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MappedTechnique {
    pub technique_id: String,
    pub name: String,
    pub tactic: String,
    pub description: String,
    pub mitigations: Vec<MappedMitigation>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MappedCapec {
    pub capec_id: String,
    pub name: String,
    pub description: String,
    pub matched_cwes: Vec<String>,
    pub attack_technique_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct KevInfo {
    pub vendor_project: String,
    pub product: String,
    pub date_added: String,
    pub known_ransomware: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CveMappingResult {
    pub cve_id: String,
    pub description: String,
    pub cvss_score: Option<f64>,
    pub published: String,
    pub last_modified: String,
    pub cwe_ids: Vec<String>,
    pub kev: Option<KevInfo>,
    pub epss_score: Option<f64>,
    pub epss_percentile: Option<f64>,
    pub epss_date: Option<String>,
    pub capec_entries: Vec<MappedCapec>,
    pub techniques: Vec<MappedTechnique>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ScanAnalysisResult {
    pub extracted_cve_ids: Vec<String>,
    pub extracted_cwe_ids: Vec<String>,
    pub mapped_cves: Vec<CveMappingResult>,
    pub unmapped_cve_ids: Vec<String>,
    pub kev_matches: Vec<String>,
}

fn is_word_boundary(ch: Option<char>) -> bool {
    match ch {
        None => true,
        Some(c) => !c.is_ascii_alphanumeric(),
    }
}

pub fn extract_cve_ids(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    let mut i = 0;

    while i + 9 <= bytes.len() {
        let prev = if i == 0 {
            None
        } else {
            text[..i].chars().next_back()
        };
        if is_word_boundary(prev) && bytes[i..i + 4].eq_ignore_ascii_case(b"CVE-") {
            let year_start = i + 4;
            if year_start + 5 <= bytes.len()
                && bytes[year_start..year_start + 4]
                    .iter()
                    .all(|b| b.is_ascii_digit())
                && bytes[year_start + 4] == b'-'
            {
                let mut seq_end = year_start + 5;
                while seq_end < bytes.len() && bytes[seq_end].is_ascii_digit() {
                    seq_end += 1;
                }
                let seq_len = seq_end - (year_start + 5);
                let next = text[seq_end..].chars().next();
                if seq_len >= 4 && is_word_boundary(next) {
                    let id = text[i..seq_end].to_ascii_uppercase();
                    if seen.insert(id.clone()) {
                        results.push(id);
                    }
                    i = seq_end;
                    continue;
                }
            }
        }
        i += 1;
    }

    results
}

pub fn extract_cwe_ids(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    let mut i = 0;

    while i + 5 <= bytes.len() {
        let prev = if i == 0 {
            None
        } else {
            text[..i].chars().next_back()
        };
        if is_word_boundary(prev) && bytes[i..i + 4].eq_ignore_ascii_case(b"CWE-") {
            let mut seq_end = i + 4;
            while seq_end < bytes.len() && bytes[seq_end].is_ascii_digit() {
                seq_end += 1;
            }
            let seq_len = seq_end - (i + 4);
            let next = text[seq_end..].chars().next();
            if seq_len >= 1 && is_word_boundary(next) {
                let id = text[i..seq_end].to_ascii_uppercase();
                if seen.insert(id.clone()) {
                    results.push(id);
                }
                i = seq_end;
                continue;
            }
        }
        i += 1;
    }

    results
}

fn build_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|tok| format!("\"{}\"", tok.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}
fn split_csv_ids(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase())
        .collect()
}

fn load_kev_info(conn: &Connection, cve_id: &str) -> Result<Option<KevInfo>, String> {
    conn.query_row(
        "SELECT vendor_project, product, date_added, known_ransomware
         FROM kev
         WHERE cve_id = ?1",
        [cve_id],
        |row| {
            Ok(KevInfo {
                vendor_project: row.get(0)?,
                product: row.get(1)?,
                date_added: row.get(2)?,
                known_ransomware: row.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query KEV for '{}': {}", cve_id, e))
}

fn load_mitigations_for_technique(
    conn: &Connection,
    technique_id: &str,
) -> Result<Vec<MappedMitigation>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT m.mitigation_id, m.name,
                    CASE WHEN tm.description != '' THEN tm.description ELSE m.description END
             FROM technique_mitigations tm
             INNER JOIN mitigations m ON m.mitigation_id = tm.mitigation_id
             WHERE tm.technique_id = ?1
             ORDER BY m.mitigation_id ASC",
        )
        .map_err(|e| format!("Failed to prepare mitigation lookup: {}", e))?;

    let rows = stmt
        .query_map([technique_id], |row| {
            Ok(MappedMitigation {
                mitigation_id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
            })
        })
        .map_err(|e| format!("Failed to query mitigations for '{}': {}", technique_id, e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read mitigation row: {}", e))
}

pub fn map_cwes_to_techniques(
    conn: &Connection,
    cwe_ids: &[String],
) -> Result<(Vec<MappedCapec>, Vec<MappedTechnique>), String> {
    let target_cwes: HashSet<String> = cwe_ids
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    if target_cwes.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let mut capec_stmt = conn
        .prepare(
            "SELECT capec_id, name, description, cwe_ids, attack_technique_ids
             FROM capec_entries
             ORDER BY capec_id ASC",
        )
        .map_err(|e| format!("Failed to prepare capec_entries query: {}", e))?;

    let capec_rows = capec_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| format!("Failed to query capec_entries: {}", e))?;

    let mut matched_capecs = Vec::new();
    let mut technique_ids = Vec::new();
    let mut seen_techniques = HashSet::new();

    for row in capec_rows {
        let (capec_id, name, description, raw_cwes, raw_techs) =
            row.map_err(|e| format!("Failed to read capec row: {}", e))?;

        let capec_cwes = split_csv_ids(&raw_cwes);
        let matched_cwes: Vec<String> = capec_cwes
            .into_iter()
            .filter(|cwe| target_cwes.contains(cwe))
            .collect();

        if matched_cwes.is_empty() {
            continue;
        }

        let attack_technique_ids = split_csv_ids(&raw_techs);
        for tid in &attack_technique_ids {
            if seen_techniques.insert(tid.clone()) {
                technique_ids.push(tid.clone());
            }
        }

        matched_capecs.push(MappedCapec {
            capec_id,
            name,
            description,
            matched_cwes,
            attack_technique_ids,
        });
    }

    let mut techniques = Vec::new();
    let mut tech_map: HashMap<String, (String, String, String)> = HashMap::new();

    for tid in &technique_ids {
        let found: Option<(String, String, String)> = conn
            .query_row(
                "SELECT name, tactic, description
                 FROM attack_techniques
                 WHERE technique_id = ?1",
                [tid],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|e| format!("Failed to query technique '{}': {}", tid, e))?;

        if let Some(tuple) = found {
            tech_map.insert(tid.clone(), tuple);
        }
    }

    for tid in technique_ids {
        if let Some((name, tactic, description)) = tech_map.remove(&tid) {
            let mitigations = load_mitigations_for_technique(conn, &tid)?;
            techniques.push(MappedTechnique {
                technique_id: tid,
                name,
                tactic,
                description,
                mitigations,
            });
        }
    }

    Ok((matched_capecs, techniques))
}

pub fn map_cve(conn: &Connection, cve_id: &str) -> Result<Option<CveMappingResult>, String> {
    let normalized = cve_id.trim().to_ascii_uppercase();
    if normalized.is_empty() {
        return Ok(None);
    }

    let cve_row: Option<(String, Option<f64>, String, String, String)> = conn
        .query_row(
            "SELECT description, cvss_score, published, last_modified, cwe_ids
             FROM cves
             WHERE cve_id = ?1",
            [&normalized],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("Failed to query CVE '{}': {}", normalized, e))?;

    let kev = load_kev_info(conn, &normalized)?;

    let (description, cvss_score, published, last_modified, cwe_ids) = match cve_row {
        Some((desc, score, pub_date, mod_date, raw_cwes)) => {
            (desc, score, pub_date, mod_date, split_csv_ids(&raw_cwes))
        }
        None => {
            if let Some(ref kev_entry) = kev {
                (
                    format!(
                        "Known exploited vulnerability affecting {} {}. Sync NVD for full CVSS/CWE details.",
                        kev_entry.vendor_project, kev_entry.product
                    ),
                    None,
                    kev_entry.date_added.clone(),
                    String::new(),
                    Vec::new(),
                )
            } else {
                return Ok(None);
            }
        }
    };

    let (capec_entries, techniques) = map_cwes_to_techniques(conn, &cwe_ids)?;

    let epss_row: Option<(f64, f64, String)> = conn
        .query_row(
            "SELECT score, percentile, score_date FROM epss_scores WHERE cve_id = ?1",
            [&normalized],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to query EPSS for '{}': {}", normalized, e))?;
    let (epss_score, epss_percentile, epss_date) = match epss_row {
        Some((s, p, d)) => (Some(s), Some(p), Some(d)),
        None => (None, None, None),
    };

    Ok(Some(CveMappingResult {
        cve_id: normalized,
        description,
        cvss_score,
        published,
        last_modified,
        cwe_ids,
        kev,
        epss_score,
        epss_percentile,
        epss_date,
        capec_entries,
        techniques,
    }))
}

pub fn search_cves(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<CveMappingResult>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let capped = limit.clamp(1, 25) as i64;
    let upper = trimmed.to_ascii_uppercase();
    let mut cve_ids: Vec<String> = Vec::new();
    let mut seen = HashSet::new();

    if upper.starts_with("CVE-") {
        if let Some(exact) = map_cve(conn, &upper)? {
            return Ok(vec![exact]);
        }
        let pattern = format!("{}%", upper);
        let mut stmt = conn
            .prepare(
                "SELECT cve_id FROM cves
                 WHERE cve_id LIKE ?1
                 ORDER BY COALESCE(cvss_score, 0) DESC, last_modified DESC
                 LIMIT ?2",
            )
            .map_err(|e| format!("Failed to prepare CVE prefix search: {}", e))?;
        let rows = stmt
            .query_map(params![pattern, capped], |r| r.get::<_, String>(0))
            .map_err(|e| format!("Failed to execute CVE prefix search: {}", e))?;
        for r in rows {
            let id = r.map_err(|e| format!("Failed to read CVE id: {}", e))?;
            if seen.insert(id.clone()) {
                cve_ids.push(id);
            }
        }
    } else if upper.starts_with("CWE-") {
        let fts_query = build_fts_query(&upper);
        let mut stmt = conn
            .prepare(
                "SELECT c.cve_id, c.cwe_ids
                 FROM cves_fts f
                 INNER JOIN cves c ON c.rowid = f.rowid
                 WHERE cves_fts MATCH ?1
                 ORDER BY COALESCE(c.cvss_score, 0) DESC, c.last_modified DESC
                 LIMIT 200",
            )
            .map_err(|e| format!("Failed to prepare FTS5 CWE search: {}", e))?;
        let rows = stmt
            .query_map([fts_query], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| format!("Failed to execute FTS5 CWE search: {}", e))?;
        for r in rows {
            let (id, raw_cwes) = r.map_err(|e| format!("Failed to read CWE row: {}", e))?;
            if split_csv_ids(&raw_cwes).iter().any(|c| c == &upper) && seen.insert(id.clone()) {
                cve_ids.push(id);
                if cve_ids.len() as i64 >= capped {
                    break;
                }
            }
        }
    } else {
        let fts_query = build_fts_query(trimmed);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = conn
            .prepare(
                "SELECT c.cve_id
                 FROM cves_fts f
                 INNER JOIN cves c ON c.rowid = f.rowid
                 LEFT JOIN kev k ON k.cve_id = c.cve_id
                 WHERE cves_fts MATCH ?1
                 ORDER BY (k.cve_id IS NOT NULL) DESC, COALESCE(c.cvss_score, 0) DESC, c.last_modified DESC
                 LIMIT ?2",
            )
            .map_err(|e| format!("Failed to prepare FTS5 CVE search: {}", e))?;
        let rows = stmt
            .query_map(params![fts_query, capped], |r| r.get::<_, String>(0))
            .map_err(|e| format!("Failed to execute FTS5 CVE search: {}", e))?;
        for r in rows {
            let id = r.map_err(|e| format!("Failed to read CVE id: {}", e))?;
            if seen.insert(id.clone()) {
                cve_ids.push(id);
            }
        }
    }

    let mut results = Vec::new();
    for id in cve_ids {
        if let Some(mapped) = map_cve(conn, &id)? {
            results.push(mapped);
        }
    }
    Ok(results)
}

/// Best-effort numeric component version comparison (not a full semver implementation;
/// pre-release/build suffixes after `-`/`+` are stripped before comparing dot-separated numbers).
fn compare_versions_best_effort(a: &str, b: &str) -> std::cmp::Ordering {
    let parse_parts = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let pa = parse_parts(a);
    let pb = parse_parts(b);
    let max_len = pa.len().max(pb.len());
    for i in 0..max_len {
        let va = pa.get(i).copied().unwrap_or(0);
        let vb = pb.get(i).copied().unwrap_or(0);
        match va.cmp(&vb) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    std::cmp::Ordering::Equal
}

fn version_in_range(version: &str, introduced: &str, fixed: Option<&str>) -> bool {
    let intro = if introduced.trim().is_empty() {
        "0"
    } else {
        introduced.trim()
    };
    if compare_versions_best_effort(version, intro) == std::cmp::Ordering::Less {
        return false;
    }
    if let Some(fix) = fixed.map(str::trim).filter(|s| !s.is_empty()) {
        if compare_versions_best_effort(version, fix) != std::cmp::Ordering::Less {
            return false;
        }
    }
    true
}

pub fn match_dependencies_against_osv(
    conn: &Connection,
    deps: &[DetectedDependency],
) -> Result<Vec<OsvMatch>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT r.osv_id, r.introduced_version, r.fixed_version,
                    v.summary, v.severity, v.related_cve_ids
             FROM osv_affected_ranges r
             INNER JOIN osv_vulnerabilities v ON v.osv_id = r.osv_id
             WHERE r.ecosystem = ?1 AND r.package_name = ?2",
        )
        .map_err(|e| format!("Failed to prepare OSV dependency lookup: {}", e))?;

    let mut matches = Vec::new();
    let mut seen = HashSet::new();

    for dep in deps {
        let rows = stmt
            .query_map(params![dep.ecosystem, dep.name], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| format!("Failed to query OSV ranges for '{}': {}", dep.name, e))?;

        for row in rows {
            let (osv_id, intro, fixed, summary, severity, raw_cves) =
                row.map_err(|e| format!("Failed to read OSV range row: {}", e))?;
            if version_in_range(&dep.version, &intro, fixed.as_deref())
                && seen.insert((dep.ecosystem.clone(), dep.name.clone(), dep.version.clone(), osv_id.clone()))
            {
                matches.push(OsvMatch {
                    dependency: dep.clone(),
                    osv_id,
                    summary,
                    severity,
                    related_cve_ids: split_csv_ids(&raw_cves),
                });
            }
        }
    }

    Ok(matches)
}

pub fn analyze_scan_output(
    conn: &Connection,
    stdout: &str,
    stderr: &str,
) -> Result<ScanAnalysisResult, String> {
    let combined = format!("{}\n{}", stdout, stderr);
    let extracted_cve_ids = extract_cve_ids(&combined);
    let extracted_cwe_ids = extract_cwe_ids(&combined);

    let mut mapped_cves = Vec::new();
    let mut unmapped_cve_ids = Vec::new();
    let mut kev_matches = Vec::new();

    for cve_id in &extracted_cve_ids {
        match map_cve(conn, cve_id)? {
            Some(mapped) => {
                if mapped.kev.is_some() {
                    kev_matches.push(mapped.cve_id.clone());
                }
                mapped_cves.push(mapped);
            }
            None => unmapped_cve_ids.push(cve_id.clone()),
        }
    }

    Ok(ScanAnalysisResult {
        extracted_cve_ids,
        extracted_cwe_ids,
        mapped_cves,
        unmapped_cve_ids,
        kev_matches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;

    #[test]
    fn test_extract_cve_and_cwe_ids() {
        let text = "Found [cve-2024-1234] and CVE-2021-44228, duplicate CVE-2024-1234, \
                    invalid CVE-2024-123, prefix XCVE-2024-9999, CWE-79, cwe-89, CWE-798.";
        assert_eq!(
            extract_cve_ids(text),
            vec!["CVE-2024-1234", "CVE-2021-44228"]
        );
        assert_eq!(extract_cwe_ids(text), vec!["CWE-79", "CWE-89", "CWE-798"]);
    }

    #[test]
    fn test_map_cve_full_chain_and_boundary_safety() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        conn.execute(
            "INSERT INTO cves (cve_id, description, cvss_score, published, last_modified, cwe_ids)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                "CVE-2024-1000",
                "Reflected XSS in search parameter.",
                7.5,
                "2024-01-01",
                "2024-01-02",
                "CWE-79"
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO kev (cve_id, vendor_project, product, date_added, known_ransomware)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["CVE-2024-1000", "Acme", "Portal", "2024-02-01", "Known"],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO capec_entries (capec_id, name, description, cwe_ids, attack_technique_ids)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                "CAPEC-63",
                "Cross-Site Scripting (XSS)",
                "Inject script into web page.",
                "CWE-79",
                "T1189"
            ],
        )
        .unwrap();
        // Decoy entry with CWE-798 must NOT match CWE-79
        conn.execute(
            "INSERT INTO capec_entries (capec_id, name, description, cwe_ids, attack_technique_ids)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                "CAPEC-191",
                "Hardcoded Credentials",
                "Should not match CWE-79.",
                "CWE-798",
                "T1078"
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO attack_techniques (technique_id, name, tactic, description)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                "T1189",
                "Drive-by Compromise",
                "initial-access",
                "Compromise via browser."
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO mitigations (mitigation_id, name, description)
             VALUES (?1, ?2, ?3)",
            params!["M1050", "Exploit Protection", "Use browser mitigations."],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO technique_mitigations (technique_id, mitigation_id, description)
             VALUES (?1, ?2, ?3)",
            params!["T1189", "M1050", "Enable CSP and input sanitization."],
        )
        .unwrap();

        let result = map_cve(&conn, "cve-2024-1000")
            .expect("map_cve ok")
            .expect("cve found");

        assert_eq!(result.cve_id, "CVE-2024-1000");
        assert_eq!(result.cvss_score, Some(7.5));
        assert!(result.epss_score.is_none());
        assert!(result.kev.is_some());
        assert_eq!(result.kev.unwrap().known_ransomware, "Known");
        assert_eq!(result.capec_entries.len(), 1);
        assert_eq!(result.capec_entries[0].capec_id, "CAPEC-63");
        assert_eq!(result.techniques.len(), 1);
        assert_eq!(result.techniques[0].technique_id, "T1189");
        assert_eq!(result.techniques[0].mitigations.len(), 1);
        assert_eq!(result.techniques[0].mitigations[0].mitigation_id, "M1050");
        assert_eq!(
            result.techniques[0].mitigations[0].description,
            "Enable CSP and input sanitization."
        );
    }

    #[test]
    fn test_analyze_scan_output_reports_mapped_and_unmapped() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");
        conn.execute(
            "INSERT INTO kev (cve_id, vendor_project, product, date_added, known_ransomware)
             VALUES ('CVE-2024-5555', 'Vendor', 'App', '2024-03-01', 'Unknown')",
            [],
        )
        .unwrap();

        let analysis = analyze_scan_output(
            &conn,
            "[nuclei] matched CVE-2024-5555 (CWE-89)",
            "note: check CVE-2099-9999 manually",
        )
        .expect("analyze_scan_output");

        assert_eq!(analysis.extracted_cve_ids, vec!["CVE-2024-5555", "CVE-2099-9999"]);
        assert_eq!(analysis.extracted_cwe_ids, vec!["CWE-89"]);
        assert_eq!(analysis.mapped_cves.len(), 1);
        assert_eq!(analysis.kev_matches, vec!["CVE-2024-5555"]);
        assert_eq!(analysis.unmapped_cve_ids, vec!["CVE-2099-9999"]);
    }

    #[test]
    fn test_match_dependencies_against_osv_range_bounds() {
        use crate::analysis::dependencies::parse_package_json;
        use crate::data::osv_sync::parse_and_upsert_osv_record;

        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        let osv_record: serde_json::Value = serde_json::from_str(
            r#"{
                "id": "GHSA-29mw-wpgm-hmr9",
                "summary": "Prototype Pollution in lodash",
                "severity": [{ "type": "CVSS_V3", "score": "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:L/A:H" }],
                "aliases": ["CVE-2020-8203"],
                "affected": [{
                    "package": { "ecosystem": "npm", "name": "lodash" },
                    "ranges": [{ "type": "SEMVER", "events": [{ "introduced": "0" }, { "fixed": "4.17.19" }] }]
                }]
            }"#,
        )
        .unwrap();
        parse_and_upsert_osv_record(&conn, &osv_record).unwrap();

        let vuln_deps = parse_package_json(r#"{"dependencies":{"lodash":"^4.17.15"}}"#);
        let hits = match_dependencies_against_osv(&conn, &vuln_deps).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].osv_id, "GHSA-29mw-wpgm-hmr9");
        assert_eq!(hits[0].related_cve_ids, vec!["CVE-2020-8203"]);

        let safe_deps = parse_package_json(r#"{"dependencies":{"lodash":"^4.17.21"}}"#);
        let misses = match_dependencies_against_osv(&conn, &safe_deps).unwrap();
        assert!(misses.is_empty());
    }

    #[test]
    fn test_fts5_search_cves_single_and_multi_word() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        for (id, desc, score) in [
            ("CVE-2021-44228", "Apache Log4j2 JNDI remote code execution vulnerability", 10.0),
            ("CVE-2023-38408", "OpenSSH ssh-agent remote code execution via PKCS#11", 9.8),
            ("CVE-2024-0001", "Buffer overflow in Acme PDF viewer", 6.5),
        ] {
            conn.execute(
                "INSERT INTO cves (cve_id, description, cvss_score, published, last_modified, cwe_ids)
                 VALUES (?1, ?2, ?3, '2024-01-01', '2024-01-02', 'CWE-78')",
                params![id, desc, score],
            )
            .unwrap();
        }

        let log4j = search_cves(&conn, "Log4j2 JNDI", 10).unwrap();
        assert_eq!(log4j.len(), 1);
        assert_eq!(log4j[0].cve_id, "CVE-2021-44228");

        let rce = search_cves(&conn, "remote execution", 10).unwrap();
        assert_eq!(rce.len(), 2);
        assert_eq!(rce[0].cve_id, "CVE-2021-44228");

        let ssh = search_cves(&conn, "ssh-agent", 10).unwrap();
        assert_eq!(ssh.len(), 1);
        assert_eq!(ssh[0].cve_id, "CVE-2023-38408");
    }
}
