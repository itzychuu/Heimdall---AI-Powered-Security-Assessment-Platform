use std::time::Duration;

use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct CloudLlmClient {
    base_url: String,
    api_key: String,
}

pub fn parse_chat_completion_content(body: &Value) -> Result<String, String> {
    let content = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    content
        .map(str::to_string)
        .ok_or_else(|| "Cloud LLM response did not contain choices[0].message.content.".to_string())
}

impl CloudLlmClient {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
        }
    }

    pub async fn generate(&self, model: &str, prompt: &str) -> Result<String, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| format!("Failed to initialize cloud LLM HTTP client: {}", e))?;

        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let payload = json!({
            "model": model,
            "messages": [
                { "role": "user", "content": prompt }
            ],
            "temperature": 0.2
        });

        let response = client
            .post(url)
            .bearer_auth(self.api_key.trim())
            .json(&payload)
            .send()
            .await
            .map_err(|error| format!("Failed to connect to cloud LLM endpoint: {}", error))?;

        let status = response.status();
        if !status.is_success() {
            return Err(format!("Cloud LLM returned HTTP status {}.", status));
        }

        let body = response
            .json::<Value>()
            .await
            .map_err(|error| format!("Failed to parse cloud LLM JSON response: {}", error))?;

        parse_chat_completion_content(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_chat_completion_content() {
        let ok_body = json!({
            "choices": [
                { "message": { "role": "assistant", "content": "OK" } }
            ]
        });
        assert_eq!(parse_chat_completion_content(&ok_body).unwrap(), "OK");

        let empty_body = json!({ "choices": [] });
        assert!(parse_chat_completion_content(&empty_body).is_err());

        let blank_body = json!({
            "choices": [{ "message": { "content": "   " } }]
        });
        assert!(parse_chat_completion_content(&blank_body).is_err());
    }
}
