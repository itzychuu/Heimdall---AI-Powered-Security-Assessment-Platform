use std::collections::HashSet;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct OllamaClient {
    base_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OllamaRequest {
    pub model: String,
    pub prompt: String,
    pub stream: bool,
    pub format: String,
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

impl OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
        }
    }

    pub async fn generate(
        &self,
        model: &str,
        prompt: &str,
    ) -> Result<String, String> {
        let client = reqwest::Client::new();

        let request = OllamaRequest {
            model: model.to_string(),
            prompt: prompt.to_string(),
            stream: false,
            format: "json".to_string(),
        };

        let url = format!("{}/api/generate", self.base_url.trim_end_matches('/'));

        let response = client
            .post(url)
            .json(&request)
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
        let url = format!("{}/api/tags", self.base_url.trim_end_matches('/'));
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let body = resp
                    .json::<Value>()
                    .await
                    .map_err(|e| format!("Failed to parse Ollama /api/tags: {}", e))?;
                return Ok(parse_tags_response(&body));
            }
            Ok(resp) => {
                if !is_localhost_url(&self.base_url) {
                    return Err(format!(
                        "Ollama /api/tags returned HTTP status {}.",
                        resp.status()
                    ));
                }
            }
            Err(_) => {
                if !is_localhost_url(&self.base_url) {
                    return Err(format!(
                        "Could not reach Ollama at '{}'.",
                        self.base_url
                    ));
                }
            }
        }

        // Localhost fallback: check `ollama list` CLI if server isn't responding.
        tauri::async_runtime::spawn_blocking(|| {
            let output = Command::new("ollama")
                .arg("list")
                .output()
                .map_err(|e| format!("Ollama is not running and 'ollama list' failed: {}", e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("'ollama list' failed: {}", stderr.trim()));
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            Ok(parse_ollama_list_output(&stdout))
        })
        .await
        .map_err(|e| format!("Local model detection task failed: {}", e))?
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
