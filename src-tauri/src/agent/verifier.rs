use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::models::AssessmentScope;
use crate::agent::planner;
use crate::agent::runtime::AgentRuntime;
use crate::analysis::static_scan::StaticFindingCandidate;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CandidateJustification {
    pub is_likely_valid: bool,
    pub reasoning: String,
    pub quoted_evidence: String,
}

pub fn parse_candidate_justification(raw: &str) -> Result<CandidateJustification, String> {
    let json_str = planner::extract_json(raw)?;
    let parsed: CandidateJustification = serde_json::from_str(json_str)
        .map_err(|e| format!("Malformed AI justification response: {}", e))?;
    if parsed.reasoning.trim().is_empty() || parsed.quoted_evidence.trim().is_empty() {
        return Err("AI justification response is missing reasoning or quoted_evidence.".to_string());
    }
    Ok(parsed)
}

pub async fn justify_candidate(
    runtime: &AgentRuntime,
    candidate: &StaticFindingCandidate,
    surrounding_context: &str,
) -> Result<CandidateJustification, String> {
    let context = if surrounding_context.trim().is_empty() {
        candidate.snippet.as_str()
    } else {
        surrounding_context
    };
    let prompt = format!(
        "You are Heimdall's static-analysis triage verifier.\n\
         Evaluate whether the flagged line represents a real security issue or a likely false positive.\n\
         Return ONLY valid JSON matching this exact schema (no extra text):\n\
         {{\n  \"is_likely_valid\": true or false,\n  \"reasoning\": \"one concise sentence\",\n  \"quoted_evidence\": \"exact line in question\"\n}}\n\n\
         Rule: {} ({}, {})\n\
         File: {}:{}\n\
         Flagged snippet: {}\n\
         Surrounding context:\n{}\n",
        candidate.title,
        candidate.rule_id,
        candidate.cwe_id,
        candidate.file,
        candidate.line,
        candidate.snippet,
        context
    );
    let raw = runtime.reason_with_images(&prompt, &[], true).await?;
    parse_candidate_justification(&raw)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationProposal {
    pub proposal_id: String,
    pub tool_id: String,
    pub title: String,
    pub rationale: String,
    pub target: String,
    pub args: Vec<String>,
    pub non_destructive: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationOutcome {
    pub proposal_id: String,
    pub tool_id: String,
    pub args: Vec<String>,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExploitRef {
    pub edb_id: String,
    pub title: String,
    pub path: String,
    pub exploit_type: String,
}

pub fn build_verification_proposals(
    target: &str,
    cve_ids: &[String],
    cwe_ids: &[String],
    is_installed: impl Fn(&str) -> bool,
) -> Vec<VerificationProposal> {
    let trimmed_target = target.trim();
    let is_url = trimmed_target.starts_with("http://") || trimmed_target.starts_with("https://");
    let mut proposals = Vec::new();
    let mut idx = 1usize;

    for cve in cve_ids {
        let cve_upper = cve.trim().to_ascii_uppercase();
        if cve_upper.is_empty() {
            continue;
        }

        // Offline local Exploit-DB lookup (no traffic sent to target)
        proposals.push(VerificationProposal {
            proposal_id: format!("verify-{}", idx),
            tool_id: "searchsploit".to_string(),
            title: format!("SearchSploit Lookup: {}", cve_upper),
            rationale: "Checks local Exploit-DB references offline without touching the target."
                .to_string(),
            target: String::new(),
            args: vec!["-j".to_string(), "--cve".to_string(), cve_upper.clone()],
            non_destructive: true,
            installed: is_installed("searchsploit"),
        });
        idx += 1;

        if is_url {
            proposals.push(VerificationProposal {
                proposal_id: format!("verify-{}", idx),
                tool_id: "nuclei".to_string(),
                title: format!("Nuclei Template Check: {}", cve_upper),
                rationale: "Runs the targeted CVE detection template against the authorized URL."
                    .to_string(),
                target: trimmed_target.to_string(),
                args: vec![
                    "-u".to_string(),
                    trimmed_target.to_string(),
                    "-id".to_string(),
                    cve_upper.to_ascii_lowercase(),
                    "-silent".to_string(),
                ],
                non_destructive: true,
                installed: is_installed("nuclei"),
            });
            idx += 1;
        }
    }

    if is_url {
        proposals.push(VerificationProposal {
            proposal_id: format!("verify-{}", idx),
            tool_id: "whatweb".to_string(),
            title: "WhatWeb Technology Fingerprint".to_string(),
            rationale: "Confirms server/framework version against the finding context.".to_string(),
            target: trimmed_target.to_string(),
            args: vec![trimmed_target.to_string()],
            non_destructive: true,
            installed: is_installed("whatweb"),
        });
    } else if !trimmed_target.is_empty() {
        let rationale = if cwe_ids.is_empty() {
            "Confirms exposed services and versions on the authorized target.".to_string()
        } else {
            format!(
                "Confirms exposed services and versions relevant to {}.",
                cwe_ids.join(", ")
            )
        };
        proposals.push(VerificationProposal {
            proposal_id: format!("verify-{}", idx),
            tool_id: "nmap".to_string(),
            title: "Nmap Service Version Detection".to_string(),
            rationale,
            target: trimmed_target.to_string(),
            args: vec![
                "-sV".to_string(),
                "--top-ports".to_string(),
                "100".to_string(),
                trimmed_target.to_string(),
            ],
            non_destructive: true,
            installed: is_installed("nmap"),
        });
    }

    proposals
}

pub fn validate_proposal_scope(
    authorized_target: &str,
    tool_id: &str,
    proposal_target: &str,
) -> Result<(), String> {
    // Offline Exploit-DB lookup never sends packets to any target.
    if tool_id == "searchsploit" {
        return Ok(());
    }

    let auth = authorized_target.trim();
    if auth.is_empty() {
        return Err("Finding has no authorized target for verification.".to_string());
    }

    let scope = AssessmentScope::new(auth);
    if !scope.is_target_allowed(proposal_target) {
        return Err(format!(
            "Verification target '{}' is outside authorized scope '{}'.",
            proposal_target, auth
        ));
    }

    Ok(())
}

pub fn parse_searchsploit_json(stdout: &str) -> Vec<ExploitRef> {
    let Ok(root) = serde_json::from_str::<Value>(stdout) else {
        return Vec::new();
    };
    let Some(entries) = root.get("RESULTS_EXPLOIT").and_then(Value::as_array) else {
        return Vec::new();
    };

    entries
        .iter()
        .filter_map(|item| {
            let title = item.get("Title").and_then(Value::as_str)?.trim();
            if title.is_empty() {
                return None;
            }
            Some(ExploitRef {
                edb_id: item
                    .get("EDB-ID")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                title: title.to_string(),
                path: item
                    .get("Path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                exploit_type: item
                    .get("Type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

pub fn format_verification_evidence(outcome: &VerificationOutcome, timestamp: &str) -> String {
    let raw = if !outcome.stdout.trim().is_empty() {
        outcome.stdout.trim()
    } else if !outcome.stderr.trim().is_empty() {
        outcome.stderr.trim()
    } else {
        "(no output)"
    };
    let snippet: String = raw.chars().take(4096).collect();
    format!(
        "[Verification {}] {} {} (exit {:?})\n{}",
        timestamp,
        outcome.tool_id,
        outcome.args.join(" "),
        outcome.exit_code,
        snippet
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_proposals_and_scope_validation() {
        let proposals = build_verification_proposals(
            "https://example.com",
            &["CVE-2024-1000".to_string()],
            &["CWE-79".to_string()],
            |id| id == "searchsploit" || id == "whatweb",
        );
        assert_eq!(proposals.len(), 3);
        assert_eq!(proposals[0].tool_id, "searchsploit");
        assert!(proposals[0].installed);
        assert_eq!(proposals[1].tool_id, "nuclei");
        assert!(!proposals[1].installed);
        assert_eq!(proposals[2].tool_id, "whatweb");

        // Offline searchsploit bypasses target scope
        assert!(validate_proposal_scope("", "searchsploit", "").is_ok());
        // Valid URL passes scope
        assert!(validate_proposal_scope("https://example.com", "nuclei", "https://example.com/a").is_ok());
        // Suffix bypass rejected by Phase 1 scope fix
        assert!(
            validate_proposal_scope("https://example.com", "nuclei", "https://example.com.evil.net")
                .is_err()
        );
    }

    #[test]
    fn test_parse_searchsploit_json() {
        let sample = r#"{
            "RESULTS_EXPLOIT": [
                { "EDB-ID": "50001", "Title": "Demo RCE", "Path": "/exploits/50001.py", "Type": "remote" }
            ]
        }"#;
        let refs = parse_searchsploit_json(sample);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].edb_id, "50001");
        assert_eq!(refs[0].title, "Demo RCE");

        assert!(parse_searchsploit_json("not json").is_empty());
    }

    #[test]
    fn test_parse_candidate_justification_valid_and_malformed() {
        let valid = r#"```json
        {
            "is_likely_valid": false,
            "reasoning": "The line reads an environment variable rather than hardcoding a secret.",
            "quoted_evidence": "api_key = os.getenv(\"API_KEY\")"
        }
        ```"#;
        let parsed = parse_candidate_justification(valid).unwrap();
        assert!(!parsed.is_likely_valid);
        assert!(parsed.reasoning.contains("environment variable"));
        assert!(parsed.quoted_evidence.contains("os.getenv"));

        assert!(parse_candidate_justification("not valid json at all").is_err());
        assert!(parse_candidate_justification(r#"{"is_likely_valid":true,"reasoning":"","quoted_evidence":"x"}"#).is_err());
    }
}
