use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::ProjectContext;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetectedDependency {
    pub ecosystem: String,
    pub name: String,
    pub version: String,
}

/// Strips common range prefixes (`^`, `~`, `>=`, `<=`, `==`, `!=`, `=`, `>`, `<`, `v`)
/// and trailing markers down to a bare version string.
pub fn normalize_version(raw: &str) -> Option<String> {
    let mut s = raw.trim().trim_matches(|c| matches!(c, '"' | '\''));
    if s.is_empty() || s == "*" || s.eq_ignore_ascii_case("latest") {
        return None;
    }
    // For compound ranges like ">=1.0.0 <2.0.0" or "1.0.0, <2.0.0", take the first bound.
    if let Some(first) = s.split([',', ' ']).next() {
        s = first.trim();
    }
    loop {
        let stripped = s
            .strip_prefix(">=")
            .or_else(|| s.strip_prefix("<="))
            .or_else(|| s.strip_prefix("=="))
            .or_else(|| s.strip_prefix("!="))
            .or_else(|| s.strip_prefix("~="))
            .or_else(|| s.strip_prefix('^'))
            .or_else(|| s.strip_prefix('~'))
            .or_else(|| s.strip_prefix('>'))
            .or_else(|| s.strip_prefix('<'))
            .or_else(|| s.strip_prefix('='))
            .or_else(|| s.strip_prefix('v'));
        match stripped {
            Some(next) => s = next.trim(),
            None => break,
        }
    }
    if s.is_empty() || !s.chars().next()?.is_ascii_digit() {
        return None;
    }
    Some(s.to_string())
}

pub fn parse_package_json(content: &str) -> Vec<DetectedDependency> {
    let Ok(val) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in ["dependencies", "devDependencies"] {
        let Some(obj) = val.get(section).and_then(Value::as_object) else {
            continue;
        };
        for (name, ver) in obj {
            let Some(ver_str) = ver.as_str() else {
                continue;
            };
            if let Some(clean) = normalize_version(ver_str) {
                out.push(DetectedDependency {
                    ecosystem: "npm".to_string(),
                    name: name.trim().to_string(),
                    version: clean,
                });
            }
        }
    }
    out
}

pub fn parse_cargo_toml(content: &str) -> Vec<DetectedDependency> {
    let mut out = Vec::new();
    let mut in_deps = false;
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line.trim_matches(|c| matches!(c, '[' | ']')).trim();
            in_deps = section == "dependencies" || section == "dev-dependencies";
            continue;
        }
        if !in_deps {
            continue;
        }
        let Some((name_raw, rhs_raw)) = line.split_once('=') else {
            continue;
        };
        let name = name_raw.trim().trim_matches(|c| matches!(c, '"' | '\''));
        let rhs = rhs_raw.trim();
        if name.is_empty() {
            continue;
        }
        let version_raw = if rhs.starts_with('{') {
            rhs.trim_matches(|c| matches!(c, '{' | '}'))
                .split(',')
                .find_map(|pair| {
                    let (k, v) = pair.split_once('=')?;
                    if k.trim() == "version" {
                        Some(v.trim())
                    } else {
                        None
                    }
                })
        } else if rhs.starts_with('"') || rhs.starts_with('\'') {
            Some(rhs)
        } else {
            None
        };
        if let Some(clean) = version_raw.and_then(normalize_version) {
            out.push(DetectedDependency {
                ecosystem: "crates.io".to_string(),
                name: name.to_string(),
                version: clean,
            });
        }
    }
    out
}

pub fn parse_requirements_txt(content: &str) -> Vec<DetectedDependency> {
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        let pair = line
            .split_once("==")
            .or_else(|| line.split_once(">="))
            .or_else(|| line.split_once("~="));
        let Some((name_raw, ver_raw)) = pair else {
            continue;
        };
        let name = name_raw
            .split('[')
            .next()
            .unwrap_or("")
            .trim();
        if name.is_empty() {
            continue;
        }
        if let Some(clean) = normalize_version(ver_raw) {
            out.push(DetectedDependency {
                ecosystem: "PyPI".to_string(),
                name: name.to_string(),
                version: clean,
            });
        }
    }
    out
}

pub fn parse_go_mod(content: &str) -> Vec<DetectedDependency> {
    let mut out = Vec::new();
    let mut in_require = false;
    for raw_line in content.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line == "require (" {
            in_require = true;
            continue;
        }
        if in_require && line == ")" {
            in_require = false;
            continue;
        }
        let entry = if in_require {
            line
        } else if let Some(rest) = line.strip_prefix("require ") {
            rest.trim()
        } else {
            continue;
        };
        let mut parts = entry.split_whitespace();
        let (Some(name), Some(ver)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let Some(clean) = normalize_version(ver) {
            out.push(DetectedDependency {
                ecosystem: "Go".to_string(),
                name: name.to_string(),
                version: clean,
            });
        }
    }
    out
}

pub fn parse_composer_json(content: &str) -> Vec<DetectedDependency> {
    let Ok(val) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let Some(obj) = val.get("require").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, ver) in obj {
        let lower = name.to_ascii_lowercase();
        if lower == "php" || lower.starts_with("ext-") || lower.starts_with("lib-") {
            continue;
        }
        let Some(ver_str) = ver.as_str() else {
            continue;
        };
        if let Some(clean) = normalize_version(ver_str) {
            out.push(DetectedDependency {
                ecosystem: "Packagist".to_string(),
                name: name.trim().to_string(),
                version: clean,
            });
        }
    }
    out
}

pub fn parse_manifests(context: &ProjectContext) -> Vec<DetectedDependency> {
    let root = Path::new(&context.root);
    let mut deps = Vec::new();
    for rel in &context.manifests {
        let filename = Path::new(rel)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase())
            .unwrap_or_default();

        let parser: fn(&str) -> Vec<DetectedDependency> = match filename.as_str() {
            "package.json" => parse_package_json,
            "cargo.toml" => parse_cargo_toml,
            "requirements.txt" => parse_requirements_txt,
            "go.mod" => parse_go_mod,
            "composer.json" => parse_composer_json,
            _ => continue,
        };

        let full_path = root.join(rel);
        let Ok(content) = fs::read_to_string(&full_path) else {
            continue;
        };
        deps.extend(parser(&content));
    }
    deps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_package_json_and_others() {
        let pkg = r#"{
            "dependencies": { "lodash": "^4.17.15", "express": "~4.18.0" },
            "devDependencies": { "vitest": "^1.2.3" }
        }"#;
        let deps = parse_package_json(pkg);
        assert_eq!(deps.len(), 3);
        assert!(deps.iter().any(|d| d.ecosystem == "npm" && d.name == "lodash" && d.version == "4.17.15"));

        let cargo = "[dependencies]\nserde = \"1.0.200\"\nreqwest = { version = \"^0.12.4\", features = [\"json\"] }\n";
        let cdeps = parse_cargo_toml(cargo);
        assert_eq!(cdeps.len(), 2);
        assert!(cdeps.iter().any(|d| d.ecosystem == "crates.io" && d.name == "reqwest" && d.version == "0.12.4"));

        let reqs = "-e .\nrequests==2.31.0\nflask>=2.2.0\nunpinned\n";
        let pdeps = parse_requirements_txt(reqs);
        assert_eq!(pdeps.len(), 2);
        assert_eq!(pdeps[0].name, "requests");
        assert_eq!(pdeps[0].version, "2.31.0");

        let gomod = "module example.com/app\nrequire (\n\tgolang.org/x/net v0.17.0\n)\n";
        let gdeps = parse_go_mod(gomod);
        assert_eq!(gdeps.len(), 1);
        assert_eq!(gdeps[0].version, "0.17.0");

        let comp = r#"{"require": {"php": "^8.1", "symfony/http-foundation": "^6.2.0"}}"#;
        let phdeps = parse_composer_json(comp);
        assert_eq!(phdeps.len(), 1);
        assert_eq!(phdeps[0].name, "symfony/http-foundation");
    }
}
