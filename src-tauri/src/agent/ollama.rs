use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct OllamaClient {
    base_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OllamaResponse {
    pub response: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalModelInfo {
    pub name: String,
    pub size_bytes: Option<u64>,
    pub modified_at: Option<String>,
}

pub fn parse_tags_response(body: &Value) -> Vec<LocalModelInfo> {
    let Some(models) = body.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for model in models {
        let Some(name) = model
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        if seen.insert(name.to_string()) {
            results.push(LocalModelInfo {
                name: name.to_string(),
                size_bytes: model.get("size").and_then(Value::as_u64),
                modified_at: model
                    .get("modified_at")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
    }

    results
}

pub fn parse_ollama_list_output(stdout: &str) -> Vec<LocalModelInfo> {
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first = trimmed.split_whitespace().next().unwrap_or("");
        if first.is_empty() || first.eq_ignore_ascii_case("NAME") {
            continue;
        }
        if seen.insert(first.to_string()) {
            results.push(LocalModelInfo {
                name: first.to_string(),
                size_bytes: None,
                modified_at: None,
            });
        }
    }

    results
}

fn is_localhost_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("127.0.0.1") || lower.contains("localhost") || lower.contains("[::1]")
}

fn scan_ollama_manifests_dir(manifests_root: &std::path::Path) -> Vec<LocalModelInfo> {
    let mut results = Vec::new();
    let Ok(registries) = fs::read_dir(manifests_root) else {
        return results;
    };
    for reg in registries.flatten() {
        let reg_path = reg.path();
        if !reg_path.is_dir() {
            continue;
        }
        let Ok(namespaces) = fs::read_dir(&reg_path) else {
            continue;
        };
        for ns in namespaces.flatten() {
            let ns_name = ns.file_name().to_string_lossy().to_string();
            let ns_path = ns.path();
            if !ns_path.is_dir() {
                continue;
            }
            let Ok(models) = fs::read_dir(&ns_path) else {
                continue;
            };
            for model in models.flatten() {
                let model_name = model.file_name().to_string_lossy().to_string();
                let model_path = model.path();
                if !model_path.is_dir() {
                    continue;
                }
                let Ok(tags) = fs::read_dir(&model_path) else {
                    continue;
                };
                for tag in tags.flatten() {
                    if !tag.path().is_file() {
                        continue;
                    }
                    let tag_name = tag.file_name().to_string_lossy().to_string();
                    let name = if ns_name == "library" {
                        format!("{}:{}", model_name, tag_name)
                    } else {
                        format!("{}/{}:{}", ns_name, model_name, tag_name)
                    };
                    results.push(LocalModelInfo {
                        name,
                        size_bytes: None,
                        modified_at: None,
                    });
                }
            }
        }
    }
    results
}

fn ollama_manifests_path() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("OLLAMA_MODELS") {
        let path = PathBuf::from(custom).join("manifests");
        if path.is_dir() {
            return Some(path);
        }
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let path = PathBuf::from(home).join(".ollama").join("models").join("manifests");
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

impl OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
        }
    }

    pub async fn generate_with_options(
        &self,
        model: &str,
        prompt: &str,
        images_base64: &[String],
        json_mode: bool,
    ) -> Result<String, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("Failed to initialize Ollama HTTP client: {}", e))?;

        let mut payload = serde_json::json!({
            "model": model,
            "prompt": prompt,
            "stream": false
        });
        if json_mode {
            payload["format"] = serde_json::Value::String("json".to_string());
        }
        if !images_base64.is_empty() {
            payload["images"] = serde_json::json!(images_base64);
        }

        let url = format!("{}/api/generate", self.base_url.trim_end_matches('/'));

        let response = client
            .post(url)
            .json(&payload)
            .send()
            .await
            .map_err(|error| format!("Failed to connect to Ollama: {}", error))?;

        if !response.status().is_success() {
            return Err(format!(
                "Ollama returned HTTP status {}.",
                response.status()
            ));
        }

        let result = response
            .json::<OllamaResponse>()
            .await
            .map_err(|error| format!("Failed to parse Ollama response: {}", error))?;

        Ok(result.response)
    }

    pub async fn list_models(&self) -> Result<Vec<LocalModelInfo>, String> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        let mut push_unique = |items: Vec<LocalModelInfo>| {
            for item in items {
                if seen.insert(item.name.clone()) {
                    found.push(item);
                }
            }
        };

        let url = format!("{}/api/tags", self.base_url.trim_end_matches('/'));
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.json::<Value>().await {
                    push_unique(parse_tags_response(&body));
                }
                return Ok(found);
            }
            Ok(resp) if !is_localhost_url(&self.base_url) => {
                return Err(format!(
                    "Ollama /api/tags returned HTTP status {}.",
                    resp.status()
                ));
            }
            Err(_) if !is_localhost_url(&self.base_url) => {
                return Err(format!("Could not reach Ollama at '{}'.", self.base_url));
            }
            _ => {}
        }

        // Localhost fallbacks when server isn't running: `ollama list` CLI + disk manifest scan.
        let disk_and_cli = tauri::async_runtime::spawn_blocking(|| {
            let mut items = Vec::new();
            if let Ok(output) = Command::new("ollama").arg("list").output() {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    items.extend(parse_ollama_list_output(&stdout));
                }
            }
            if items.is_empty() {
                if let Some(manifests) = ollama_manifests_path() {
                    items.extend(scan_ollama_manifests_dir(&manifests));
                }
            }
            items
        })
        .await
        .map_err(|e| format!("Local model detection task failed: {}", e))?;
        push_unique(disk_and_cli);

        // Also probe LM Studio local OpenAI-compatible server if running.
        if let Ok(resp) = client.get("http://127.0.0.1:1234/v1/models").send().await {
            if resp.status().is_success() {
                if let Ok(body) = resp.json::<Value>().await {
                    if let Some(data) = body.get("data").and_then(Value::as_array) {
                        let lm_models = data
                            .iter()
                            .filter_map(|m| m.get("id").and_then(Value::as_str))
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| LocalModelInfo {
                                name: s.trim().to_string(),
                                size_bytes: None,
                                modified_at: None,
                            })
                            .collect();
                        push_unique(lm_models);
                    }
                }
            }
        }

        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tags_and_cli_list() {
        let tags: Value = serde_json::from_str(
            r#"{
                "models": [
                    { "name": "qwen3:4b-instruct", "size": 2500000000, "modified_at": "2026-12-01T00:00:00Z" },
                    { "name": "llama3.2:latest", "size": 2000000000 },
                    { "name": "qwen3:4b-instruct", "size": 2500000000 }
                ]
            }"#,
        )
        .unwrap();

        let parsed = parse_tags_response(&tags);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "qwen3:4b-instruct");
        assert_eq!(parsed[0].size_bytes, Some(2_500_000_000));
        assert_eq!(parsed[1].name, "llama3.2:latest");

        let cli = "NAME                    ID              SIZE      MODIFIED\n\
                   qwen3:4b-instruct       abc123          2.5 GB    2 days ago\n\
                   mistral:7b              def456          4.1 GB    1 week ago\n\n";
        let cli_parsed = parse_ollama_list_output(cli);
        assert_eq!(cli_parsed.len(), 2);
        assert_eq!(cli_parsed[0].name, "qwen3:4b-instruct");
        assert_eq!(cli_parsed[1].name, "mistral:7b");
    }
}
