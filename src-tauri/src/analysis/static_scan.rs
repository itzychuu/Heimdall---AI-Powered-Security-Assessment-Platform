use std::fs;
use std::path::Path;

use serde::Serialize;

use super::models::ProjectContext;

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_CANDIDATES: usize = 100;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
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

pub fn scan_text(relative_path: &str, content: &str, out: &mut Vec<StaticFindingCandidate>) {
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
            } else if !trimmed.contains(rule.needle) {
                continue;
            }

            // Skip obvious empty/placeholder assignments on password/api_key rules
            let tail = trimmed.trim_end_matches(|c| matches!(c, ';' | ','));
            if (rule.rule_id == "hardcoded-password" || rule.rule_id == "hardcoded-api-key")
                && (tail.ends_with("\"\"")
                    || tail.ends_with("''")
                    || trimmed.contains("process.env")
                    || trimmed.contains("os.getenv"))
            {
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
}
