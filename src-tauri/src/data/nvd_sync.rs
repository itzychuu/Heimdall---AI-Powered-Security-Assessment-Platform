use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

const NVD_ENDPOINT: &str = "https://services.nvd.nist.gov/rest/json/cves/2.0";
const RESULTS_PER_PAGE: usize = 2000;
const RATE_LIMIT_DELAY: Duration = Duration::from_millis(600);
const MAX_FETCH_ATTEMPTS: usize = 4;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "Heimdall-Security-Assessment-Platform/0.1";
const SYNC_SOURCE_NVD: &str = "nvd";
const SYNC_SOURCE_RESUME_INDEX: &str = "nvd_full_resume_index";
const SYNC_SOURCE_FULL_STARTED: &str = "nvd_full_started_at";
// Stay strictly inside NVD's 120-day maximum lastModStartDate..lastModEndDate range.
const MAX_INCREMENTAL_WINDOW_SECS: i64 = 119 * 86_400;

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedCve {
    pub cve_id: String,
    pub description: String,
    pub cvss_score: Option<f64>,
    pub published: String,
    pub last_modified: String,
    pub cwe_ids: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedNvdPage {
    pub total_results: usize,
    pub cves: Vec<ParsedCve>,
    pub skipped: usize,
}

pub fn parse_nvd_page(body: &Value) -> Result<ParsedNvdPage, String> {
    let total_results = body
        .get("totalResults")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;

    let vulnerabilities = body
        .get("vulnerabilities")
        .and_then(Value::as_array)
        .ok_or_else(|| "NVD response is missing a 'vulnerabilities' array.".to_string())?;

    let mut cves = Vec::with_capacity(vulnerabilities.len());
    let mut skipped = 0usize;

    for entry in vulnerabilities {
        let Some(cve) = entry.get("cve") else {
            skipped += 1;
            continue;
        };

        let Some(cve_id) = cve
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            skipped += 1;
            continue;
        };

        let description = cve
            .get("descriptions")
            .and_then(Value::as_array)
            .and_then(|descs| {
                descs.iter().find_map(|d| {
                    if d.get("lang").and_then(Value::as_str) == Some("en") {
                        d.get("value").and_then(Value::as_str).map(str::trim)
                    } else {
                        None
                    }
                })
            })
            .unwrap_or("")
            .to_string();

        let cvss_score = extract_cvss_score(cve.get("metrics"));

        let published = cve
            .get("published")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        let last_modified = cve
            .get("lastModified")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        let cwe_ids = extract_cwe_ids(cve.get("weaknesses"));

        cves.push(ParsedCve {
            cve_id: cve_id.to_string(),
            description,
            cvss_score,
            published,
            last_modified,
            cwe_ids,
        });
    }

    Ok(ParsedNvdPage {
        total_results,
        cves,
        skipped,
    })
}

fn extract_cvss_score(metrics: Option<&Value>) -> Option<f64> {
    let metrics = metrics?;

    for key in ["cvssMetricV31", "cvssMetricV30", "cvssMetricV2"] {
        let Some(entries) = metrics.get(key).and_then(Value::as_array) else {
            continue;
        };

        let primary = entries
            .iter()
            .find(|item| item.get("type").and_then(Value::as_str) == Some("Primary"));
        let chosen = primary.or_else(|| entries.first());

        if let Some(score) = chosen
            .and_then(|item| item.get("cvssData"))
            .and_then(|data| data.get("baseScore"))
            .and_then(Value::as_f64)
        {
            return Some(score);
        }
    }

    None
}

fn extract_cwe_ids(weaknesses: Option<&Value>) -> String {
    let Some(weaknesses) = weaknesses.and_then(Value::as_array) else {
        return String::new();
    };

    let mut seen = HashSet::new();
    let mut ids = Vec::new();

    for weakness in weaknesses {
        let Some(descriptions) = weakness.get("description").and_then(Value::as_array) else {
            continue;
        };

        for desc in descriptions {
            let is_english = desc
                .get("lang")
                .and_then(Value::as_str)
                .map(|lang| lang == "en")
                .unwrap_or(true);
            if !is_english {
                continue;
            }
            if let Some(value) = desc
                .get("value")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| v.starts_with("CWE-"))
            {
                if seen.insert(value) {
                    ids.push(value);
                }
            }
        }
    }

    ids.join(",")
}

fn upsert_cves(conn: &Connection, cves: &[ParsedCve]) -> Result<usize, String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start CVE upsert transaction: {}", error))?;

    let mut written = 0usize;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO cves (cve_id, description, cvss_score, published, last_modified, cwe_ids)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(cve_id) DO UPDATE SET
                     description = excluded.description,
                     cvss_score = excluded.cvss_score,
                     published = excluded.published,
                     last_modified = excluded.last_modified,
                     cwe_ids = excluded.cwe_ids",
            )
            .map_err(|error| format!("Failed to prepare CVE upsert statement: {}", error))?;

        for cve in cves {
            stmt.execute(params![
                cve.cve_id,
                cve.description,
                cve.cvss_score,
                cve.published,
                cve.last_modified,
                cve.cwe_ids,
            ])
            .map_err(|error| format!("Failed to upsert CVE '{}': {}", cve.cve_id, error))?;
            written += 1;
        }
    }

    tx.commit()
        .map_err(|error| format!("Failed to commit CVE upsert transaction: {}", error))?;

    Ok(written)
}

pub(crate) fn get_last_synced(conn: &Connection, source: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT last_synced FROM sync_state WHERE source = ?1",
        [source],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| format!("Failed to read sync_state for '{}': {}", source, error))
}

pub(crate) fn set_last_synced(conn: &Connection, source: &str, timestamp: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO sync_state (source, last_synced)
         VALUES (?1, ?2)
         ON CONFLICT(source) DO UPDATE SET last_synced = excluded.last_synced",
        params![source, timestamp],
    )
    .map_err(|error| format!("Failed to update sync_state for '{}': {}", source, error))?;
    Ok(())
}

fn delete_sync_state(conn: &Connection, source: &str) -> Result<(), String> {
    conn.execute("DELETE FROM sync_state WHERE source = ?1", [source])
        .map_err(|error| format!("Failed to clear sync_state for '{}': {}", source, error))?;
    Ok(())
}

async fn sleep_duration(duration: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(duration);
    })
    .await;
}

async fn sleep_rate_limit() {
    sleep_duration(RATE_LIMIT_DELAY).await;
}

fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| format!("Failed to initialize HTTP client: {}", error))
}

fn is_retryable_status(status: reqwest::StatusCode) -> bool {
    matches!(
        status.as_u16(),
        429 | 500 | 502 | 503 | 504
    )
}

fn format_error_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut current = error.source();
    while let Some(source) = current {
        parts.push(source.to_string());
        current = source.source();
    }
    parts.join(" -> ")
}

async fn fetch_nvd_page_once(
    client: &Client,
    api_key: &str,
    query: &[(String, String)],
) -> Result<Value, (String, bool)> {
    let mut request = client.get(NVD_ENDPOINT).query(query);
    let trimmed_key = api_key.trim();
    if !trimmed_key.is_empty() {
        request = request.header("apiKey", trimmed_key);
    }

    let response = request.send().await.map_err(|error| {
        (
            format!("NVD API request failed: {}", format_error_chain(&error)),
            true,
        )
    })?;

    let status = response.status();
    if !status.is_success() {
        let retryable = is_retryable_status(status);
        let body = response.text().await.unwrap_or_default();
        return Err((
            format!(
                "NVD API returned HTTP {}: {}",
                status,
                body.chars().take(300).collect::<String>()
            ),
            retryable,
        ));
    }

    let body = response.text().await.map_err(|error| {
        (
            format!(
                "Failed to read NVD API response body: {}",
                format_error_chain(&error)
            ),
            true,
        )
    })?;

    serde_json::from_str::<Value>(&body).map_err(|error| {
        (
            format!("Failed to parse NVD API JSON response: {}", error),
            true,
        )
    })
}

async fn fetch_nvd_page(
    client: &Client,
    api_key: &str,
    query: &[(String, String)],
) -> Result<Value, String> {
    let mut last_error = String::new();

    for attempt in 1..=MAX_FETCH_ATTEMPTS {
        match fetch_nvd_page_once(client, api_key, query).await {
            Ok(value) => return Ok(value),
            Err((message, retryable)) => {
                last_error = message;
                if !retryable || attempt == MAX_FETCH_ATTEMPTS {
                    return Err(format!(
                        "{} (attempt {}/{})",
                        last_error, attempt, MAX_FETCH_ATTEMPTS
                    ));
                }
                let backoff = Duration::from_secs(1u64 << (attempt - 1));
                eprintln!(
                    "nvd_sync: transient error (attempt {}/{}), retrying in {}s: {}",
                    attempt,
                    MAX_FETCH_ATTEMPTS,
                    backoff.as_secs(),
                    last_error
                );
                sleep_duration(backoff).await;
            }
        }
    }

    Err(last_error)
}

async fn sync_query_pages(
    client: &Client,
    api_key: &str,
    conn: &Connection,
    extra_params: &[(String, String)],
    initial_start_index: usize,
    checkpoint_full_sync: bool,
) -> Result<usize, String> {
    let mut start_index = initial_start_index;
    let mut total_written = 0usize;

    loop {
        if start_index > initial_start_index {
            sleep_rate_limit().await;
        }

        let mut query = Vec::with_capacity(extra_params.len() + 2);
        query.push(("resultsPerPage".to_string(), RESULTS_PER_PAGE.to_string()));
        query.push(("startIndex".to_string(), start_index.to_string()));
        query.extend(extra_params.iter().cloned());

        let body = fetch_nvd_page(client, api_key, &query).await?;
        let page = parse_nvd_page(&body)?;
        let fetched_count = page.cves.len() + page.skipped;

        if page.skipped > 0 {
            eprintln!(
                "nvd_sync: skipped {} malformed vulnerability record(s) at startIndex={}",
                page.skipped, start_index
            );
        }

        total_written += upsert_cves(conn, &page.cves)?;
        start_index += fetched_count;

        if checkpoint_full_sync {
            set_last_synced(conn, SYNC_SOURCE_RESUME_INDEX, &start_index.to_string())?;
        }

        if fetched_count == 0 || start_index >= page.total_results {
            break;
        }
    }

    Ok(total_written)
}

pub async fn full_sync(api_key: &str, conn: &Connection) -> Result<usize, String> {
    let resume_index = get_last_synced(conn, SYNC_SOURCE_RESUME_INDEX)?
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0);

    let sync_started_at = if resume_index > 0 {
        get_last_synced(conn, SYNC_SOURCE_FULL_STARTED)?
            .unwrap_or_else(|| format_unix_utc(current_unix_secs()))
    } else {
        let now = format_unix_utc(current_unix_secs());
        set_last_synced(conn, SYNC_SOURCE_FULL_STARTED, &now)?;
        now
    };

    let client = build_http_client()?;
    let total = sync_query_pages(&client, api_key, conn, &[], resume_index, true).await?;

    set_last_synced(conn, SYNC_SOURCE_NVD, &sync_started_at)?;
    delete_sync_state(conn, SYNC_SOURCE_RESUME_INDEX)?;
    delete_sync_state(conn, SYNC_SOURCE_FULL_STARTED)?;
    Ok(total)
}

pub async fn incremental_sync(api_key: &str, conn: &Connection) -> Result<usize, String> {
    let Some(last_synced) = get_last_synced(conn, SYNC_SOURCE_NVD)? else {
        return full_sync(api_key, conn).await;
    };

    let Some(start_secs) = parse_iso8601_utc_secs(&last_synced) else {
        eprintln!(
            "nvd_sync: could not parse last_synced timestamp '{}', falling back to full_sync",
            last_synced
        );
        return full_sync(api_key, conn).await;
    };

    let now_secs = current_unix_secs();
    if start_secs >= now_secs {
        return Ok(0);
    }

    let windows = build_time_windows(start_secs, now_secs, MAX_INCREMENTAL_WINDOW_SECS);
    let client = build_http_client()?;
    let mut total_written = 0usize;

    for (idx, (window_start, window_end)) in windows.into_iter().enumerate() {
        if idx > 0 {
            sleep_rate_limit().await;
        }
        let params = vec![
            ("lastModStartDate".to_string(), format_unix_utc(window_start)),
            ("lastModEndDate".to_string(), format_unix_utc(window_end)),
        ];
        total_written += sync_query_pages(&client, api_key, conn, &params, 0, false).await?;
    }

    set_last_synced(conn, SYNC_SOURCE_NVD, &format_unix_utc(now_secs))?;
    Ok(total_written)
}

fn build_time_windows(start_secs: i64, end_secs: i64, max_window_secs: i64) -> Vec<(i64, i64)> {
    let mut windows = Vec::new();
    let mut cursor = start_secs;
    while cursor < end_secs {
        let next = (cursor + max_window_secs).min(end_secs);
        windows.push((cursor, next));
        cursor = next;
    }
    windows
}

pub(crate) fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

// Howard Hinnant's civil-from-days algorithm (UTC, zero external dependencies).
pub(crate) fn format_unix_utc(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
        year, m, d, hour, minute, second
    )
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn parse_iso8601_utc_secs(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }

    let year: i64 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let minute: i64 = s[14..16].parse().ok()?;
    let second: i64 = s[17..19].parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::store::init_schema;

    #[test]
    fn test_parse_nvd_page_cvss_v31_and_v2_fallback() {
        let sample: Value = serde_json::from_str(
            r#"{
                "resultsPerPage": 2000,
                "startIndex": 0,
                "totalResults": 2,
                "vulnerabilities": [
                    {
                        "cve": {
                            "id": "CVE-2024-1111",
                            "published": "2024-02-01T10:00:00.000",
                            "lastModified": "2024-02-02T12:30:00.000",
                            "descriptions": [
                                { "lang": "es", "value": "Descripcion en espanol" },
                                { "lang": "en", "value": "Remote code execution via SQL injection." }
                            ],
                            "metrics": {
                                "cvssMetricV31": [
                                    { "type": "Secondary", "cvssData": { "baseScore": 8.0 } },
                                    { "type": "Primary", "cvssData": { "baseScore": 9.8 } }
                                ],
                                "cvssMetricV30": [
                                    { "type": "Primary", "cvssData": { "baseScore": 7.5 } }
                                ],
                                "cvssMetricV2": [
                                    { "type": "Primary", "cvssData": { "baseScore": 6.8 } }
                                ]
                            },
                            "weaknesses": [
                                {
                                    "description": [
                                        { "lang": "en", "value": "CWE-89" },
                                        { "lang": "en", "value": "CWE-89" },
                                        { "lang": "en", "value": "NVD-CWE-noinfo" }
                                    ]
                                },
                                {
                                    "description": [
                                        { "lang": "en", "value": "CWE-78" }
                                    ]
                                }
                            ]
                        }
                    },
                    {
                        "cve": {
                            "id": "CVE-2015-2222",
                            "published": "2015-03-10T08:00:00.000",
                            "lastModified": "2015-03-12T09:15:00.000",
                            "descriptions": [
                                { "lang": "en", "value": "Legacy buffer overflow issue." }
                            ],
                            "metrics": {
                                "cvssMetricV2": [
                                    { "type": "Primary", "cvssData": { "baseScore": 7.2 } }
                                ]
                            },
                            "weaknesses": [
                                {
                                    "description": [
                                        { "lang": "en", "value": "CWE-119" }
                                    ]
                                }
                            ]
                        }
                    }
                ]
            }"#,
        )
        .expect("parse fixture JSON");

        let page = parse_nvd_page(&sample).expect("parse_nvd_page should succeed");
        assert_eq!(page.total_results, 2);
        assert_eq!(page.skipped, 0);
        assert_eq!(page.cves.len(), 2);

        let first = &page.cves[0];
        assert_eq!(first.cve_id, "CVE-2024-1111");
        assert_eq!(first.description, "Remote code execution via SQL injection.");
        assert_eq!(first.cvss_score, Some(9.8));
        assert_eq!(first.published, "2024-02-01T10:00:00.000");
        assert_eq!(first.last_modified, "2024-02-02T12:30:00.000");
        assert_eq!(first.cwe_ids, "CWE-89,CWE-78");

        let second = &page.cves[1];
        assert_eq!(second.cve_id, "CVE-2015-2222");
        assert_eq!(second.description, "Legacy buffer overflow issue.");
        assert_eq!(second.cvss_score, Some(7.2));
        assert_eq!(second.cwe_ids, "CWE-119");

        // Verify upsert writes both cleanly into SQLite
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");
        let written = upsert_cves(&conn, &page.cves).expect("upsert_cves");
        assert_eq!(written, 2);

        let stored_score: f64 = conn
            .query_row(
                "SELECT cvss_score FROM cves WHERE cve_id = ?1",
                ["CVE-2015-2222"],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_score, 7.2);
    }

    #[test]
    fn test_time_window_chunking_and_iso8601_roundtrip() {
        let ts = "2024-01-01T00:00:00.000Z";
        let secs = parse_iso8601_utc_secs(ts).expect("parse timestamp");
        assert_eq!(format_unix_utc(secs), ts);

        // 300 days must split into 3 windows each <= 119 days
        let end = secs + 300 * 86_400;
        let windows = build_time_windows(secs, end, MAX_INCREMENTAL_WINDOW_SECS);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].0, secs);
        assert_eq!(windows.last().unwrap().1, end);
        for (start, stop) in windows {
            assert!(stop - start <= MAX_INCREMENTAL_WINDOW_SECS);
        }
    }

    #[test]
    fn test_retryable_status_classification() {
        assert!(is_retryable_status(reqwest::StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(reqwest::StatusCode::BAD_GATEWAY));
        assert!(is_retryable_status(reqwest::StatusCode::SERVICE_UNAVAILABLE));
        assert!(is_retryable_status(reqwest::StatusCode::GATEWAY_TIMEOUT));
        assert!(is_retryable_status(reqwest::StatusCode::INTERNAL_SERVER_ERROR));

        assert!(!is_retryable_status(reqwest::StatusCode::BAD_REQUEST));
        assert!(!is_retryable_status(reqwest::StatusCode::UNAUTHORIZED));
        assert!(!is_retryable_status(reqwest::StatusCode::FORBIDDEN));
        assert!(!is_retryable_status(reqwest::StatusCode::NOT_FOUND));
    }

    #[test]
    fn test_sync_state_checkpoint_lifecycle() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_schema(&conn).expect("init schema");

        assert_eq!(get_last_synced(&conn, SYNC_SOURCE_RESUME_INDEX).unwrap(), None);
        set_last_synced(&conn, SYNC_SOURCE_RESUME_INDEX, "270000").unwrap();
        assert_eq!(
            get_last_synced(&conn, SYNC_SOURCE_RESUME_INDEX).unwrap(),
            Some("270000".to_string())
        );
        delete_sync_state(&conn, SYNC_SOURCE_RESUME_INDEX).unwrap();
        assert_eq!(get_last_synced(&conn, SYNC_SOURCE_RESUME_INDEX).unwrap(), None);
    }
}
