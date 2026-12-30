use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::cve_mapper::{self, CveMappingResult};
use super::nvd_sync;
use super::workspace::FindingRecord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRecord {
    pub id: String,
    pub name: String,
    pub project: String,
    pub format: String,
    pub file_path: String,
    pub findings_count: usize,
    pub critical_count: usize,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ReportFindingBundle {
    pub finding: FindingRecord,
    pub mappings: Vec<CveMappingResult>,
}

pub fn new_report_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("report-{}", millis)
}

pub fn now_utc() -> String {
    nvd_sync::format_unix_utc(nvd_sync::current_unix_secs())
}

pub fn severity_rank(severity: &str) -> u8 {
    match severity {
        "Critical" => 0,
        "High" => 1,
        "Medium" => 2,
        "Low" => 3,
        "Info" => 4,
        _ => 5,
    }
}

pub fn resolve_finding_mappings(
    conn: &Connection,
    finding: &FindingRecord,
) -> Result<Vec<CveMappingResult>, String> {
    let text = format!(
        "{}\n{}\n{}\n{}",
        finding.cve_ids, finding.title, finding.description, finding.evidence
    );
    let cve_ids = cve_mapper::extract_cve_ids(&text);

    let mut mapped = Vec::new();
    for id in cve_ids {
        if let Some(result) = cve_mapper::map_cve(conn, &id)? {
            mapped.push(result);
        }
    }

    if mapped.is_empty() {
        let cwe_text = format!(
            "{}\n{}\n{}",
            finding.cwe_ids, finding.title, finding.description
        );
        let cwe_ids = cve_mapper::extract_cwe_ids(&cwe_text);
        if !cwe_ids.is_empty() {
            let (capec_entries, techniques) = cve_mapper::map_cwes_to_techniques(conn, &cwe_ids)?;
            if !capec_entries.is_empty() || !techniques.is_empty() {
                mapped.push(CveMappingResult {
                    cve_id: String::new(),
                    description: String::new(),
                    cvss_score: None,
                    published: String::new(),
                    last_modified: String::new(),
                    cwe_ids,
                    kev: None,
                    epss_score: None,
                    epss_percentile: None,
                    epss_date: None,
                    capec_entries,
                    techniques,
                });
            }
        }
    }

    Ok(mapped)
}

pub fn build_report_bundles(
    conn: &Connection,
    findings: &[FindingRecord],
) -> Result<Vec<ReportFindingBundle>, String> {
    let mut sorted = findings.to_vec();
    sorted.sort_by(|a, b| {
        severity_rank(&a.severity)
            .cmp(&severity_rank(&b.severity))
            .then_with(|| a.title.cmp(&b.title))
    });

    let mut bundles = Vec::with_capacity(sorted.len());
    for finding in sorted {
        let mappings = resolve_finding_mappings(conn, &finding)?;
        bundles.push(ReportFindingBundle { finding, mappings });
    }
    Ok(bundles)
}

pub fn escape_latex(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str(r"\textbackslash{}"),
            '&' => out.push_str(r"\&"),
            '%' => out.push_str(r"\%"),
            '$' => out.push_str(r"\$"),
            '#' => out.push_str(r"\#"),
            '_' => out.push_str(r"\_"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

pub fn render_latex(
    title: &str,
    project: &str,
    generated_at: &str,
    targets_count: usize,
    scans_count: usize,
    bundles: &[ReportFindingBundle],
) -> String {
    let (sev, kev_count) = count_severities(bundles);
    let mut tex = String::new();

    tex.push_str(
        "\\documentclass[11pt,a4paper]{article}\n\
         \\usepackage[margin=1in]{geometry}\n\
         \\usepackage[T1]{fontenc}\n\
         \\usepackage[utf8]{inputenc}\n\
         \\usepackage{booktabs}\n\
         \\usepackage{listings}\n\
         \\usepackage{hyperref}\n\
         \\lstset{basicstyle=\\ttfamily\\small,breaklines=true,frame=single}\n\
         \\begin{document}\n",
    );
    let _ = writeln!(tex, "\\title{{{}}}", escape_latex(title));
    let _ = writeln!(tex, "\\author{{Heimdall Security Assessment Platform}}");
    let _ = writeln!(tex, "\\date{{{}}}", escape_latex(generated_at));
    tex.push_str("\\maketitle\n\n");

    tex.push_str("\\section*{Executive Summary}\n");
    tex.push_str("\\begin{tabular}{ll}\n\\toprule\n");
    let _ = writeln!(tex, "Scope & {} \\\\", escape_latex(project));
    let _ = writeln!(tex, "Targets & {} \\\\", targets_count);
    let _ = writeln!(tex, "Scans & {} \\\\", scans_count);
    let _ = writeln!(tex, "Total Findings & {} \\\\", bundles.len());
    let _ = writeln!(tex, "Critical / High / Medium / Low / Info & {} / {} / {} / {} / {} \\\\", sev[0], sev[1], sev[2], sev[3], sev[4]);
    let _ = writeln!(tex, "CISA KEV Matches & {} \\\\", kev_count);
    tex.push_str("\\bottomrule\n\\end{tabular}\n\n");

    tex.push_str("\\section{Findings}\n");
    if bundles.is_empty() {
        tex.push_str("No findings were recorded for this scope.\n");
    } else {
        for bundle in bundles {
            let f = &bundle.finding;
            let _ = writeln!(tex, "\\subsection{{{} [{}]}}", escape_latex(&f.title), escape_latex(&f.severity));
            tex.push_str("\\begin{itemize}\n");
            let _ = writeln!(tex, "\\item \\textbf{{Status:}} {}", escape_latex(&f.status));
            if !f.target.is_empty() {
                let _ = writeln!(tex, "\\item \\textbf{{Target:}} \\texttt{{{}}}", escape_latex(&f.target));
            }
            if !f.cve_ids.is_empty() {
                let _ = writeln!(tex, "\\item \\textbf{{CVEs:}} {}", escape_latex(&f.cve_ids));
            }
            if !f.cwe_ids.is_empty() {
                let _ = writeln!(tex, "\\item \\textbf{{CWEs:}} {}", escape_latex(&f.cwe_ids));
            }
            tex.push_str("\\end{itemize}\n");

            if !f.description.is_empty() {
                let _ = writeln!(tex, "\\textbf{{Description:}} {}\n", escape_latex(&f.description));
            }
            if !f.evidence.is_empty() {
                // Keep lstlisting safe if evidence itself contains \end{lstlisting}.
                let safe_ev = f.evidence.replace("\\end{lstlisting}", "\\end {lstlisting}");
                tex.push_str("\\textbf{Evidence:}\n\\begin{lstlisting}\n");
                tex.push_str(&safe_ev);
                tex.push_str("\n\\end{lstlisting}\n");
            }
            if !f.impact.is_empty() {
                let _ = writeln!(tex, "\\textbf{{Impact:}} {}\n", escape_latex(&f.impact));
            }
            if !f.remediation.is_empty() {
                let _ = writeln!(tex, "\\textbf{{Remediation:}} {}\n", escape_latex(&f.remediation));
            }

            for m in &bundle.mappings {
                if !m.cve_id.is_empty() {
                    let score = m.cvss_score.map(|s| format!("{:.1}", s)).unwrap_or_else(|| "N/A".to_string());
                    let kev_tag = if m.kev.is_some() { " (CISA KEV)" } else { "" };
                    let _ = writeln!(
                        tex,
                        "\\paragraph{{Threat Intel: {} (CVSS {}){}}}\n",
                        escape_latex(&m.cve_id),
                        score,
                        kev_tag
                    );
                }
                if !m.techniques.is_empty() {
                    tex.push_str("\\begin{itemize}\n");
                    for tech in &m.techniques {
                        let _ = writeln!(
                            tex,
                            "\\item \\textbf{{{} — {}}} ({})",
                            escape_latex(&tech.technique_id),
                            escape_latex(&tech.name),
                            escape_latex(&tech.tactic)
                        );
                        for mit in &tech.mitigations {
                            let _ = writeln!(
                                tex,
                                " --- \\textit{{Mitigation {} ({}):}} {}",
                                escape_latex(&mit.mitigation_id),
                                escape_latex(&mit.name),
                                escape_latex(&mit.description)
                            );
                        }
                    }
                    tex.push_str("\\end{itemize}\n");
                }
            }
        }
    }

    tex.push_str("\\end{document}\n");
    tex
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn count_severities(bundles: &[ReportFindingBundle]) -> ([usize; 5], usize) {
    let mut counts = [0usize; 5];
    let mut kev_count = 0usize;
    for b in bundles {
        let rank = severity_rank(&b.finding.severity) as usize;
        if rank < 5 {
            counts[rank] += 1;
        }
        if b.mappings.iter().any(|m| m.kev.is_some()) {
            kev_count += 1;
        }
    }
    (counts, kev_count)
}

pub fn render_markdown(
    title: &str,
    project: &str,
    generated_at: &str,
    targets_count: usize,
    scans_count: usize,
    bundles: &[ReportFindingBundle],
) -> String {
    let (sev, kev_count) = count_severities(bundles);
    let mut md = String::new();

    let _ = writeln!(md, "# {}", title);
    let _ = writeln!(md);
    let _ = writeln!(md, "- **Scope:** {}", project);
    let _ = writeln!(md, "- **Generated:** {}", generated_at);
    let _ = writeln!(md, "- **Targets:** {}", targets_count);
    let _ = writeln!(md, "- **Scans:** {}", scans_count);
    let _ = writeln!(md, "- **Findings:** {} (KEV-linked: {})", bundles.len(), kev_count);
    let _ = writeln!(md);
    let _ = writeln!(md, "## Executive Summary");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Critical | High | Medium | Low | Info |");
    let _ = writeln!(md, "| ---: | ---: | ---: | ---: | ---: |");
    let _ = writeln!(md, "| {} | {} | {} | {} | {} |", sev[0], sev[1], sev[2], sev[3], sev[4]);
    let _ = writeln!(md);
    let _ = writeln!(md, "## Findings");
    let _ = writeln!(md);

    if bundles.is_empty() {
        let _ = writeln!(md, "No findings recorded for this scope.");
        return md;
    }

    for (idx, bundle) in bundles.iter().enumerate() {
        let f = &bundle.finding;
        let _ = writeln!(md, "### {}. {} ({})", idx + 1, f.title, f.severity);
        let _ = writeln!(md, "- **Status:** {}", f.status);
        if !f.target.is_empty() {
            let _ = writeln!(md, "- **Target:** `{}`", f.target);
        }
        let _ = writeln!(md, "- **Project:** {}", f.project);
        if !f.cve_ids.is_empty() {
            let _ = writeln!(md, "- **CVEs:** {}", f.cve_ids);
        }
        if !f.cwe_ids.is_empty() {
            let _ = writeln!(md, "- **CWEs:** {}", f.cwe_ids);
        }
        if !f.description.is_empty() {
            let _ = writeln!(md, "\n**Description:** {}\n", f.description);
        }
        if !f.evidence.is_empty() {
            let _ = writeln!(md, "**Evidence:**\n```\n{}\n```\n", f.evidence);
        }
        if !f.impact.is_empty() {
            let _ = writeln!(md, "**Impact:** {}\n", f.impact);
        }
        if !f.remediation.is_empty() {
            let _ = writeln!(md, "**Remediation:** {}\n", f.remediation);
        }

        for m in &bundle.mappings {
            if !m.cve_id.is_empty() {
                let cvss = m
                    .cvss_score
                    .map(|s| format!("CVSS {:.1}", s))
                    .unwrap_or_else(|| "CVSS N/A".to_string());
                let kev = if let Some(ref k) = m.kev {
                    format!(
                        " — **CISA KEV** ({} {}, ransomware: {})",
                        k.vendor_project, k.product, k.known_ransomware
                    )
                } else {
                    String::new()
                };
                let _ = writeln!(md, "- **{}** ({}){}", m.cve_id, cvss, kev);
            }
            if !m.capec_entries.is_empty() {
                let names: Vec<String> = m
                    .capec_entries
                    .iter()
                    .map(|c| format!("{}: {}", c.capec_id, c.name))
                    .collect();
                let _ = writeln!(md, "  - CAPEC: {}", names.join("; "));
            }
            for tech in &m.techniques {
                let _ = writeln!(
                    md,
                    "  - ATT&CK **{}** — {} ({})",
                    tech.technique_id, tech.name, tech.tactic
                );
                for mit in &tech.mitigations {
                    let _ = writeln!(
                        md,
                        "    - Mitigation **{} ({})**: {}",
                        mit.mitigation_id, mit.name, mit.description
                    );
                }
            }
        }
        let _ = writeln!(md);
    }

    md
}

pub fn render_html(
    title: &str,
    project: &str,
    generated_at: &str,
    targets_count: usize,
    scans_count: usize,
    bundles: &[ReportFindingBundle],
) -> String {
    let (sev, kev_count) = count_severities(bundles);
    let mut html = String::new();

    let _ = writeln!(
        html,
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{}</title>
<style>
  body {{ font-family: system-ui, -apple-system, Segoe UI, sans-serif; background: #0a0a09; color: #f1ede4; margin: 0; padding: 32px; line-height: 1.5; }}
  .wrap {{ max-width: 980px; margin: 0 auto; }}
  h1 {{ margin: 0 0 6px; color: #e0c27a; }}
  h2 {{ margin: 28px 0 12px; border-bottom: 1px solid #2b2925; padding-bottom: 6px; font-size: 18px; }}
  .meta {{ color: #b8b1a5; font-size: 13px; margin-bottom: 20px; }}
  .grid {{ display: grid; grid-template-columns: repeat(6, 1fr); gap: 10px; }}
  .stat {{ background: #141412; border: 1px solid #2b2925; border-radius: 8px; padding: 12px; text-align: center; }}
  .stat span {{ display: block; font-size: 11px; color: #8f887c; text-transform: uppercase; }}
  .stat strong {{ display: block; font-size: 22px; margin-top: 4px; }}
  .finding {{ background: #11110f; border: 1px solid #2b2925; border-radius: 8px; padding: 18px; margin-bottom: 14px; page-break-inside: avoid; }}
  .finding-head {{ display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }}
  .finding-head h3 {{ margin: 0; font-size: 16px; }}
  .badge {{ font-size: 11px; font-weight: 700; padding: 2px 8px; border-radius: 999px; border: 1px solid #35322c; color: #b8b1a5; }}
  .sev-critical {{ border-color: #ef4444; color: #fca5a5; }}
  .sev-high {{ border-color: #c98a5c; color: #fdba74; }}
  .sev-medium {{ border-color: #c9a45c; color: #fde68a; }}
  .sev-low {{ border-color: #60a5fa; color: #93c5fd; }}
  .label {{ color: #8f887c; font-size: 11px; text-transform: uppercase; letter-spacing: 0.05em; margin: 12px 0 4px; }}
  pre {{ background: #0a0a09; border: 1px solid #24221e; padding: 10px; border-radius: 6px; overflow-x: auto; font-size: 12px; white-space: pre-wrap; }}
  ul {{ margin: 4px 0 0 18px; padding: 0; font-size: 13px; }}
  @media print {{
    body {{ background: #ffffff; color: #111111; padding: 16px; }}
    .stat, .finding, pre {{ background: #ffffff; border-color: #cccccc; color: #111111; }}
    h1 {{ color: #111111; }}
    .meta, .label, .stat span {{ color: #555555; }}
  }}
</style>
</head>
<body>
<div class="wrap">
<h1>{}</h1>
<div class="meta">Scope: <strong>{}</strong> &middot; Generated: {} &middot; Targets: {} &middot; Scans: {}</div>
<div class="grid">
  <div class="stat"><span>Critical</span><strong>{}</strong></div>
  <div class="stat"><span>High</span><strong>{}</strong></div>
  <div class="stat"><span>Medium</span><strong>{}</strong></div>
  <div class="stat"><span>Low</span><strong>{}</strong></div>
  <div class="stat"><span>Info</span><strong>{}</strong></div>
  <div class="stat"><span>KEV</span><strong>{}</strong></div>
</div>
<h2>Findings ({})</h2>"#,
        escape_html(title),
        escape_html(title),
        escape_html(project),
        escape_html(generated_at),
        targets_count,
        scans_count,
        sev[0],
        sev[1],
        sev[2],
        sev[3],
        sev[4],
        kev_count,
        bundles.len()
    );

    if bundles.is_empty() {
        let _ = writeln!(html, "<p class=\"meta\">No findings recorded for this scope.</p>");
    } else {
        for bundle in bundles {
            let f = &bundle.finding;
            let sev_class = f.severity.to_ascii_lowercase();
            let _ = writeln!(
                html,
                "<section class=\"finding\"><div class=\"finding-head\"><h3>{}</h3><span class=\"badge sev-{}\">{}</span><span class=\"badge\">{}</span></div>",
                escape_html(&f.title),
                escape_html(&sev_class),
                escape_html(&f.severity),
                escape_html(&f.status)
            );
            let target_display = if f.target.is_empty() {
                "—".to_string()
            } else {
                escape_html(&f.target)
            };
            let _ = writeln!(
                html,
                "<div class=\"meta\">Target: {} &middot; Project: {}{}{}</div>",
                target_display,
                escape_html(&f.project),
                if !f.cve_ids.is_empty() {
                    format!(" &middot; CVEs: {}", escape_html(&f.cve_ids))
                } else {
                    String::new()
                },
                if !f.cwe_ids.is_empty() {
                    format!(" &middot; CWEs: {}", escape_html(&f.cwe_ids))
                } else {
                    String::new()
                }
            );
            if !f.description.is_empty() {
                let _ = writeln!(
                    html,
                    "<div class=\"label\">Description</div><p>{}</p>",
                    escape_html(&f.description)
                );
            }
            if !f.evidence.is_empty() {
                let _ = writeln!(
                    html,
                    "<div class=\"label\">Evidence</div><pre>{}</pre>",
                    escape_html(&f.evidence)
                );
            }
            if !f.impact.is_empty() {
                let _ = writeln!(
                    html,
                    "<div class=\"label\">Impact</div><p>{}</p>",
                    escape_html(&f.impact)
                );
            }
            if !f.remediation.is_empty() {
                let _ = writeln!(
                    html,
                    "<div class=\"label\">Remediation</div><p>{}</p>",
                    escape_html(&f.remediation)
                );
            }
            for m in &bundle.mappings {
                if !m.cve_id.is_empty() {
                    let cvss = m
                        .cvss_score
                        .map(|s| format!("CVSS {:.1}", s))
                        .unwrap_or_else(|| "CVSS N/A".to_string());
                    let kev = if let Some(ref k) = m.kev {
                        format!(
                            " <span class=\"badge sev-critical\">CISA KEV · {} {}</span>",
                            escape_html(&k.vendor_project),
                            escape_html(&k.product)
                        )
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        html,
                        "<div class=\"label\">{} ({}){}</div>",
                        escape_html(&m.cve_id),
                        cvss,
                        kev
                    );
                }
                if !m.techniques.is_empty() {
                    let _ = writeln!(html, "<ul>");
                    for tech in &m.techniques {
                        let _ = writeln!(
                            html,
                            "<li><strong>{}</strong> — {} ({})",
                            escape_html(&tech.technique_id),
                            escape_html(&tech.name),
                            escape_html(&tech.tactic)
                        );
                        if !tech.mitigations.is_empty() {
                            let _ = writeln!(html, "<ul>");
                            for mit in &tech.mitigations {
                                let _ = writeln!(
                                    html,
                                    "<li><strong>{} ({}):</strong> {}</li>",
                                    escape_html(&mit.mitigation_id),
                                    escape_html(&mit.name),
                                    escape_html(&mit.description)
                                );
                            }
                            let _ = writeln!(html, "</ul>");
                        }
                        let _ = writeln!(html, "</li>");
                    }
                    let _ = writeln!(html, "</ul>");
                }
            }
            let _ = writeln!(html, "</section>");
        }
    }

    let _ = writeln!(html, "</div>\n</body>\n</html>");
    html
}

fn map_report(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReportRecord> {
    Ok(ReportRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        project: row.get(2)?,
        format: row.get(3)?,
        file_path: row.get(4)?,
        findings_count: row.get::<_, i64>(5)? as usize,
        critical_count: row.get::<_, i64>(6)? as usize,
        status: row.get(7)?,
        created_at: row.get(8)?,
    })
}

pub fn list_reports(conn: &Connection) -> Result<Vec<ReportRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, project, format, file_path, findings_count, critical_count, status, created_at
             FROM reports
             ORDER BY created_at DESC, id DESC",
        )
        .map_err(|e| format!("Failed to prepare list_reports query: {}", e))?;

    let rows = stmt
        .query_map([], map_report)
        .map_err(|e| format!("Failed to query reports: {}", e))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read report row: {}", e))
}

pub fn get_report(conn: &Connection, id: &str) -> Result<Option<ReportRecord>, String> {
    conn.query_row(
        "SELECT id, name, project, format, file_path, findings_count, critical_count, status, created_at
         FROM reports
         WHERE id = ?1",
        [id],
        map_report,
    )
    .optional()
    .map_err(|e| format!("Failed to load report '{}': {}", id, e))
}

pub fn insert_report(conn: &Connection, record: &ReportRecord) -> Result<ReportRecord, String> {
    conn.execute(
        "INSERT INTO reports (id, name, project, format, file_path, findings_count, critical_count, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            record.id,
            record.name,
            record.project,
            record.format,
            record.file_path,
            record.findings_count as i64,
            record.critical_count as i64,
            record.status,
            record.created_at,
        ],
    )
    .map_err(|e| format!("Failed to save report metadata: {}", e))?;

    get_report(conn, &record.id)?.ok_or_else(|| "Saved report could not be loaded.".to_string())
}

pub fn delete_report(conn: &Connection, id: &str) -> Result<Option<String>, String> {
    let Some(existing) = get_report(conn, id)? else {
        return Ok(None);
    };
    conn.execute("DELETE FROM reports WHERE id = ?1", [id])
        .map_err(|e| format!("Failed to delete report '{}': {}", id, e))?;
    Ok(Some(existing.file_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::cve_mapper::{KevInfo, MappedMitigation, MappedTechnique};
    use crate::data::store::init_schema;

    fn sample_bundle() -> ReportFindingBundle {
        ReportFindingBundle {
            finding: FindingRecord {
                id: "f-1".to_string(),
                title: "XSS in Search".to_string(),
                severity: "Critical".to_string(),
                status: "Open".to_string(),
                target: "https://example.local".to_string(),
                project: "Demo".to_string(),
                scan_id: "scan-1".to_string(),
                description: "Reflected script".to_string(),
                evidence: "<script>alert('x')</script>".to_string(),
                impact: "Session hijack".to_string(),
                remediation: "Encode output".to_string(),
                discovered_at: "2026-12-29T00:00:00.000Z".to_string(),
                updated_at: "2026-12-29T00:00:00.000Z".to_string(),
                cve_ids: "CVE-2024-1000".to_string(),
                cwe_ids: "CWE-79".to_string(),
            },
            mappings: vec![CveMappingResult {
                cve_id: "CVE-2024-1000".to_string(),
                description: "Sample CVE".to_string(),
                cvss_score: Some(9.8),
                published: "2024-01-01".to_string(),
                last_modified: "2024-01-02".to_string(),
                cwe_ids: vec!["CWE-79".to_string()],
                kev: Some(KevInfo {
                    vendor_project: "Acme".to_string(),
                    product: "Portal".to_string(),
                    date_added: "2024-02-01".to_string(),
                    known_ransomware: "Known".to_string(),
                }),
                epss_score: None,
                epss_percentile: None,
                epss_date: None,
                capec_entries: Vec::new(),
                techniques: vec![MappedTechnique {
                    technique_id: "T1189".to_string(),
                    name: "Drive-by Compromise".to_string(),
                    tactic: "initial-access".to_string(),
                    description: "".to_string(),
                    mitigations: vec![MappedMitigation {
                        mitigation_id: "M1050".to_string(),
                        name: "Exploit Protection".to_string(),
                        description: "Enable CSP".to_string(),
                    }],
                }],
            }],
        }
    }

    #[test]
    fn test_escape_html_prevents_injection() {
        assert_eq!(
            escape_html(r#"<script>alert("x" & 'y')</script>"#),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
    }

    #[test]
    fn test_render_markdown_and_html_include_cve_kev_and_mitigation() {
        let bundles = vec![sample_bundle()];
        let md = render_markdown("Test Report", "Demo", "2026-12-29", 1, 1, &bundles);
        assert!(md.contains("CVE-2024-1000"));
        assert!(md.contains("CISA KEV"));
        assert!(md.contains("T1189"));
        assert!(md.contains("M1050"));

        let html = render_html("Test Report", "Demo", "2026-12-29", 1, 1, &bundles);
        assert!(html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"));
        assert!(!html.contains("<script>alert('x')</script>"));
        assert!(html.contains("CVE-2024-1000"));
        assert!(html.contains("CISA KEV"));
        assert!(html.contains("M1050"));
    }

    #[test]
    fn test_escape_latex_and_render_latex() {
        assert_eq!(escape_latex(r"a&b%c$d#e_f{g}h~i^j\k"), r"a\&b\%c\$d\#e\_f\{g\}h\textasciitilde{}i\textasciicircum{}j\textbackslash{}k");
        let bundles = vec![sample_bundle()];
        let tex = render_latex("Report_1 & More", "Demo", "2026-12-29", 1, 2, &bundles);
        assert!(tex.contains("\\documentclass"));
        assert!(tex.contains(r"Report\_1 \& More"));
        assert!(tex.contains("CVE-2024-1000"));
        assert!(tex.contains("CISA KEV"));
        assert!(tex.contains("T1189"));
        assert!(tex.contains("M1050"));
        assert!(tex.contains("\\end{document}"));
    }

    #[test]
    fn test_reports_crud_lifecycle() {
        let conn = Connection::open_in_memory().expect("open db");
        init_schema(&conn).expect("init schema");

        let rec = ReportRecord {
            id: "report-1".to_string(),
            name: "Demo Report".to_string(),
            project: "Demo".to_string(),
            format: "html".to_string(),
            file_path: "/tmp/report-1.html".to_string(),
            findings_count: 1,
            critical_count: 1,
            status: "Ready".to_string(),
            created_at: "2026-12-29T00:00:00.000Z".to_string(),
        };
        insert_report(&conn, &rec).expect("insert report");
        assert_eq!(list_reports(&conn).unwrap().len(), 1);
        assert_eq!(get_report(&conn, "report-1").unwrap().unwrap().name, "Demo Report");
        assert_eq!(
            delete_report(&conn, "report-1").unwrap(),
            Some("/tmp/report-1.html".to_string())
        );
        assert!(get_report(&conn, "report-1").unwrap().is_none());
    }
}
