use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::models::ProjectContext;

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_CANDIDATES: usize = 100;
const MIN_SECRET_LEN: usize = 8;
const SECRET_ENTROPY_THRESHOLD: f64 = 3.0;

const PLACEHOLDER_PREFIXES: &[&str] = &[
    "changeme",
    "your-api-key-here",
    "your_api_key",
    "xxx",
    "yyy",
    "test",
    "example",
    "placeholder",
    "insert",
    "todo",
    "tbd",
    "<",
    "[",
];

const INTERPOLATION_PREFIXES: &[&str] = &["${", "{{", "$", "%"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StaticFindingCandidate {
    pub rule_id: String,
    pub title: String,
    pub severity: String,
    pub cwe_id: String,
    pub file: String,
    pub line: usize,
    pub snippet: String,
}

struct PatternRule {
    rule_id: &'static str,
    title: &'static str,
    severity: &'static str,
    cwe_id: &'static str,
    needle: &'static str,
    redact_value: bool,
}

const RULES: &[PatternRule] = &[
    PatternRule {
        rule_id: "hardcoded-aws-key",
        title: "Possible Hardcoded AWS Access Key",
        severity: "Critical",
        cwe_id: "CWE-798",
        needle: "AKIA",
        redact_value: true,
    },
    PatternRule {
        rule_id: "private-key-material",
        title: "Embedded Private Key Material",
        severity: "Critical",
        cwe_id: "CWE-798",
        needle: "BEGIN PRIVATE KEY",
        redact_value: true,
    },
    PatternRule {
        rule_id: "hardcoded-api-key",
        title: "Possible Hardcoded API Key",
        severity: "High",
        cwe_id: "CWE-798",
        needle: "api_key =",
        redact_value: true,
    },
    PatternRule {
        rule_id: "hardcoded-password",
        title: "Possible Hardcoded Password",
        severity: "High",
        cwe_id: "CWE-798",
        needle: "password =",
        redact_value: true,
    },
    PatternRule {
        rule_id: "dynamic-eval",
        title: "Dynamic Code Evaluation (eval)",
        severity: "High",
        cwe_id: "CWE-94",
        needle: "eval(",
        redact_value: false,
    },
    PatternRule {
        rule_id: "shell-exec-node",
        title: "Command Execution Sink (child_process.exec)",
        severity: "High",
        cwe_id: "CWE-78",
        needle: "child_process.exec(",
        redact_value: false,
    },
    PatternRule {
        rule_id: "shell-exec-python",
        title: "OS Command Execution (os.system)",
        severity: "High",
        cwe_id: "CWE-78",
        needle: "os.system(",
        redact_value: false,
    },
    PatternRule {
        rule_id: "python-shell-true",
        title: "Subprocess Invoked with shell=True",
        severity: "High",
        cwe_id: "CWE-78",
        needle: "shell=True",
        redact_value: false,
    },
    PatternRule {
        rule_id: "react-raw-html",
        title: "Raw HTML Injection Sink (dangerouslySetInnerHTML)",
        severity: "Medium",
        cwe_id: "CWE-79",
        needle: "dangerouslySetInnerHTML",
        redact_value: false,
    },
    PatternRule {
        rule_id: "dom-inner-html",
        title: "DOM HTML Assignment (innerHTML)",
        severity: "Medium",
        cwe_id: "CWE-79",
        needle: "innerHTML =",
        redact_value: false,
    },
];

fn is_scannable_extension(ext: Option<&str>) -> bool {
    matches!(
        ext,
        Some(
            "rs" | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "mjs"
                | "cjs"
                | "py"
                | "go"
                | "java"
                | "php"
                | "rb"
                | "env"
                | "yaml"
                | "yml"
                | "toml"
                | "json"
                | "sh"
                | "ps1"
        )
    )
}

fn redact_line(line: &str) -> String {
    if let Some(eq) = line.find('=') {
        format!("{} = [REDACTED]", line[..eq].trim())
    } else if let Some(pos) = line.find("AKIA") {
        format!("{}AKIA[REDACTED]", &line[..pos])
    } else {
        "[REDACTED SENSITIVE LINE]".to_string()
    }
}

fn is_loose_mode(relative_path: &str) -> bool {
    let path = Path::new(relative_path);
    // Rust returns None for extension() on bare dotfiles like ".env".
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(".env"))
    {
        return true;
    }
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("env" | "yaml" | "yml" | "sh" | "ps1")
    )
}

fn secret_regex(rule_id: &str, loose: bool) -> &'static Regex {
    static API_STRICT: OnceLock<Regex> = OnceLock::new();
    static API_LOOSE: OnceLock<Regex> = OnceLock::new();
    static PWD_STRICT: OnceLock<Regex> = OnceLock::new();
    static PWD_LOOSE: OnceLock<Regex> = OnceLock::new();

    match (rule_id, loose) {
        ("hardcoded-api-key", false) => API_STRICT.get_or_init(|| {
            Regex::new(r#"(?i)["']?(?:api_key|api-key|apikey)["']?\s*[:=]\s*["']([^"']{8,})["']"#)
                .expect("valid api-key strict regex")
        }),
        ("hardcoded-api-key", true) => API_LOOSE.get_or_init(|| {
            Regex::new(r#"(?i)["']?(?:api_key|api-key|apikey)["']?\s*[:=]\s*(.+)$"#)
                .expect("valid api-key loose regex")
        }),
        (_, false) => PWD_STRICT.get_or_init(|| {
            Regex::new(r#"(?i)["']?(?:password|passwd|pwd)["']?\s*[:=]\s*["']([^"']{8,})["']"#)
                .expect("valid password strict regex")
        }),
        (_, true) => PWD_LOOSE.get_or_init(|| {
            Regex::new(r#"(?i)["']?(?:password|passwd|pwd)["']?\s*[:=]\s*(.+)$"#)
                .expect("valid password loose regex")
        }),
    }
}

fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    let mut total = 0usize;
    for ch in s.chars() {
        *counts.entry(ch).or_insert(0) += 1;
        total += 1;
    }
    let len = total as f64;
    counts.values().fold(0.0, |acc, &count| {
        let p = count as f64 / len;
        acc - p * p.log2()
    })
}

fn extract_secret_value(raw: &str, loose: bool) -> Option<String> {
    let trimmed = raw.trim();
    let value = if !loose {
        trimmed
    } else if let Some(quote) = trimmed.chars().next().filter(|&c| c == '"' || c == '\'') {
        let rest = &trimmed[1..];
        let end = rest.find(quote)?;
        rest[..end].trim()
    } else {
        let before_comment = trimmed
            .find('#')
            .map(|i| &trimmed[..i])
            .unwrap_or(trimmed);
        let before_semi = before_comment
            .find(';')
            .map(|i| &before_comment[..i])
            .unwrap_or(before_comment);
        before_semi.trim().trim_end_matches(|c| matches!(c, ',' | ';')).trim()
    };

    if value.chars().count() < MIN_SECRET_LEN {
        return None;
    }
    if INTERPOLATION_PREFIXES.iter().any(|p| value.starts_with(p)) {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if PLACEHOLDER_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return None;
    }
    if shannon_entropy(value) < SECRET_ENTROPY_THRESHOLD {
        return None;
    }
    Some(value.to_string())
}

pub fn scan_text(relative_path: &str, content: &str, out: &mut Vec<StaticFindingCandidate>) {
    let loose = is_loose_mode(relative_path);
    for (idx, line) in content.lines().enumerate() {
        if out.len() >= MAX_CANDIDATES {
            return;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        for rule in RULES {
            if rule.rule_id == "hardcoded-aws-key" {
                let Some(pos) = trimmed.find("AKIA") else {
                    continue;
                };
                let rest = &trimmed[pos..];
                if rest.len() < 20
                    || !rest[..20]
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                {
                    continue;
                }
            } else if rule.rule_id == "hardcoded-api-key" || rule.rule_id == "hardcoded-password" {
                let Some(caps) = secret_regex(rule.rule_id, loose).captures(trimmed) else {
                    continue;
                };
                let Some(raw) = caps.get(1).map(|m| m.as_str()) else {
                    continue;
                };
                if extract_secret_value(raw, loose).is_none() {
                    continue;
                }
            } else if !trimmed.contains(rule.needle) {
                continue;
            }

            let snippet = if rule.redact_value {
                redact_line(trimmed)
            } else {
                trimmed.chars().take(160).collect()
            };

            out.push(StaticFindingCandidate {
                rule_id: rule.rule_id.to_string(),
                title: rule.title.to_string(),
                severity: rule.severity.to_string(),
                cwe_id: rule.cwe_id.to_string(),
                file: relative_path.to_string(),
                line: idx + 1,
                snippet,
            });
            break;
        }
    }
}

pub fn scan_project(context: &ProjectContext) -> Vec<StaticFindingCandidate> {
    let mut findings = Vec::new();
    for file in &context.files {
        if findings.len() >= MAX_CANDIDATES {
            break;
        }
        if file.size > MAX_FILE_BYTES || !is_scannable_extension(file.extension.as_deref()) {
            continue;
        }
        let path = Path::new(&file.path);
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        if content.contains('\0') {
            continue;
        }
        scan_text(&file.relative_path, &content, &mut findings);
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_patterns_and_redacts_secrets() {
        let sample = concat!(
            "const aws = \"AKIAIOSFODNN7EXAMPLE\";\n",
            "const result = eval(userInput);\n",
            "<div dangerouslySetInnerHTML={{ __html: x }} />\n",
            "const empty = \"\"; password = \"\";\n",
        );

        let mut results = Vec::new();
        scan_text("src/app.tsx", sample, &mut results);

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].rule_id, "hardcoded-aws-key");
        assert!(!results[0].snippet.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(results[0].snippet.contains("REDACTED"));
        assert_eq!(results[1].rule_id, "dynamic-eval");
        assert_eq!(results[1].cwe_id, "CWE-94");
        assert_eq!(results[2].rule_id, "react-raw-html");
        assert_eq!(results[2].cwe_id, "CWE-79");
    }

    #[test]
    fn test_strict_mode_secret_detection() {
        let should_flag = [
            r#"api_key = "AbC123xYz789_RandomLookingSecretValue""#,
            r#"API_KEY = "AbC123xYz789_RandomLookingSecretValue""#,
            r#"password="RealSecretValue123XyzAbc""#,
        ];
        for line in should_flag {
            let mut out = Vec::new();
            scan_text("src/client.py", line, &mut out);
            assert_eq!(out.len(), 1, "expected STRICT flag for: {line}");
            assert!(out[0].snippet.contains("REDACTED"));
        }

        let should_not_flag = [
            r#"api_key = get_token()"#,
            r#"api_key = os.getenv("API_KEY")"#,
            r#"api_key = self.config.api_key"#,
            r#"headers = {"api_key": api_key}"#,
            r#"response = requests.get(url, headers={"api_key": api_key})"#,
            r#"api_key = "your-api-key-here""#,
            r#"password = "abc""#,
        ];
        for line in should_not_flag {
            let mut out = Vec::new();
            scan_text("src/client.py", line, &mut out);
            assert!(out.is_empty(), "expected NO STRICT flag for: {line}, got: {out:?}");
        }
    }

    #[test]
    fn test_loose_mode_secret_detection() {
        let env_flag = "API_KEY=sk-AbC123xYz789RandomLookingSecretValue";
        let mut out = Vec::new();
        scan_text(".env", env_flag, &mut out);
        assert_eq!(out.len(), 1, "expected LOOSE .env flag");
        assert_eq!(out[0].rule_id, "hardcoded-api-key");
        assert!(out[0].snippet.contains("REDACTED"));

        let yaml_flag = r#"api_key: "AbC123xYz789RandomLookingSecretValue""#;
        let mut out = Vec::new();
        scan_text("config/app.yaml", yaml_flag, &mut out);
        assert_eq!(out.len(), 1, "expected LOOSE yaml flag");
        assert_eq!(out[0].rule_id, "hardcoded-api-key");

        let loose_ignored = [
            (".env", "API_KEY=${OTHER_VAR}"),
            (".env", "API_KEY=$DATABASE_URL"),
            ("config/app.yaml", "api_key: changeme"),
            (".env", "PASSWORD=test"),
        ];
        for (path, line) in loose_ignored {
            let mut out = Vec::new();
            scan_text(path, line, &mut out);
            assert!(out.is_empty(), "expected NO LOOSE flag for {path}: {line}, got: {out:?}");
        }
    }

    #[test]
    fn test_extension_mode_categorization() {
        let line = "API_KEY=sk-AbC123xYz789RandomLookingSecretValue";

        let mut py_out = Vec::new();
        scan_text("app.py", line, &mut py_out);
        assert!(py_out.is_empty(), "STRICT .py must not flag unquoted value");

        let mut env_out = Vec::new();
        scan_text(".env", line, &mut env_out);
        assert_eq!(env_out.len(), 1, "LOOSE .env must flag unquoted value");
    }
}
