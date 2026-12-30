use std::io::Read;
use std::time::Duration;

use flate2::read::GzDecoder;
use rusqlite::{params, Connection};

use super::nvd_sync;

pub const SYNC_SOURCE_EPSS: &str = "epss";

/// FIRST.org EPSS daily snapshot (redirects to current gzipped CSV).
const EPSS_FEED_URL: &str = "https://epss.empiricalsecurity.com/epss_scores-current.csv.gz";

fn extract_score_date(comment_line: &str) -> Option<String> {
    comment_line
        .trim()
        .split(',')
        .find_map(|part| part.trim().strip_prefix("score_date:"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Replaces the `epss_scores` table contents atomically inside a single transaction
/// using the full daily CSV snapshot published by FIRST.org.
pub fn parse_and_upsert_csv(conn: &Connection, csv_text: &str) -> Result<usize, String> {
    let mut lines = csv_text.lines();
    let mut score_date = nvd_sync::format_unix_utc(nvd_sync::current_unix_secs())
        .chars()
        .take(10)
        .collect::<String>();

    let mut rows_to_insert: Vec<(String, f64, f64)> = Vec::new();
    let mut skipped = 0usize;

    for raw in lines.by_ref() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            if let Some(d) = extract_score_date(line) {
                score_date = d;
            }
            continue;
        }
        if line.to_ascii_lowercase().starts_with("cve,") {
            continue;
        }
        let mut parts = line.split(',');
        let (Some(cve_raw), Some(score_raw), Some(pct_raw)) =
            (parts.next(), parts.next(), parts.next())
        else {
            skipped += 1;
            continue;
        };
        let cve_id = cve_raw.trim().to_ascii_uppercase();
        if !cve_id.starts_with("CVE-") {
            skipped += 1;
            continue;
        }
        let (Ok(score), Ok(percentile)) = (score_raw.trim().parse::<f64>(), pct_raw.trim().parse::<f64>()) else {
            skipped += 1;
            continue;
        };
        rows_to_insert.push((cve_id, score, percentile));
    }

    if rows_to_insert.is_empty() {
        return Err("EPSS CSV contained zero valid score rows.".to_string());
    }

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start EPSS transaction: {}", e))?;

    tx.execute("DELETE FROM epss_scores", [])
        .map_err(|e| format!("Failed to clear stale EPSS scores: {}", e))?;

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO epss_scores (cve_id, score, percentile, score_date)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(cve_id) DO UPDATE SET
                     score = excluded.score,
                     percentile = excluded.percentile,
                     score_date = excluded.score_date",
            )
            .map_err(|e| format!("Failed to prepare EPSS insert: {}", e))?;

        for (cve_id, score, percentile) in &rows_to_insert {
            stmt.execute(params![cve_id, score, percentile, &score_date])
                .map_err(|e| format!("Failed to upsert EPSS row '{}': {}", cve_id, e))?;
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit EPSS transaction: {}", e))?;

    if skipped > 0 {
        eprintln!("epss_sync: skipped {} malformed row(s)", skipped);
    }

    Ok(rows_to_insert.len())
}

pub async fn full_sync(conn: &Connection) -> Result<usize, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(120))
        .user_agent("Heimdall-Security-Platform/0.1")
        .build()
        .map_err(|e| format!("Failed to build EPSS HTTP client: {}", e))?;

    let resp = client
        .get(EPSS_FEED_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to download EPSS feed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("EPSS feed returned HTTP status {}.", resp.status()));
    }

    let gz_bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read EPSS response body: {}", e))?;

    let mut decoder = GzDecoder::new(gz_bytes.as_ref());
    let mut csv_text = String::new();
    decoder
        .read_to_string(&mut csv_text)
        .map_err(|e| format!("Failed to decompress EPSS gzip CSV: {}", e))?;

    let written = parse_and_upsert_csv(conn, &csv_text)?;
    let now = nvd_sync::format_unix_utc(nvd_sync::current_unix_secs());
    nvd_sync::set_last_synced(conn, SYNC_SOURCE_EPSS, &now)?;

    eprintln!("epss_sync: loaded {} EPSS score(s)", written);
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;

    #[test]
    fn test_parse_and_upsert_epss_csv() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        let sample = "#model_version:v2023.03.01,score_date:2026-12-30T00:00:00+0000\n\
                      cve,epss,percentile\n\
                      CVE-2021-44228,0.97565,0.99991\n\
                      bad-row\n";

        let written = parse_and_upsert_csv(&conn, sample).unwrap();
        assert_eq!(written, 1);

        let (score, pct, date): (f64, f64, String) = conn
            .query_row(
                "SELECT score, percentile, score_date FROM epss_scores WHERE cve_id = 'CVE-2021-44228'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!((score - 0.97565).abs() < 1e-6);
        assert!((pct - 0.99991).abs() < 1e-6);
        assert!(date.starts_with("2026-12-30"));
    }
}
