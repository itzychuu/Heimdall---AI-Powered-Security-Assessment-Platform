use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub mime_type: String,
    pub base64_data: String,
}

#[derive(Debug, Clone)]
pub struct CloudLlmClient {
    base_url: String,
    api_key: String,
}

pub fn build_openai_messages(prompt: &str, images: &[ImageAttachment]) -> Value {
    if images.is_empty() {
        return json!([{ "role": "user", "content": prompt }]);
    }
    let mut parts = vec![json!({ "type": "text", "text": prompt })];
    for img in images {
        let data_url = format!("data:{};base64,{}", img.mime_type, img.base64_data);
        parts.push(json!({
            "type": "image_url",
            "image_url": { "url": data_url }
        }));
    }
    json!([{ "role": "user", "content": parts }])
}

pub fn build_anthropic_messages(prompt: &str, images: &[ImageAttachment]) -> Value {
    if images.is_empty() {
        return json!([{ "role": "user", "content": prompt }]);
    }
    let mut parts: Vec<Value> = images
        .iter()
        .map(|img| {
            json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": img.mime_type,
                    "data": img.base64_data
                }
            })
        })
        .collect();
    parts.push(json!({ "type": "text", "text": prompt }));
    json!([{ "role": "user", "content": parts }])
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

pub fn parse_anthropic_content(body: &Value) -> Result<String, String> {
    let content = body
        .get("content")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find_map(|item| {
                if item.get("type").and_then(Value::as_str) == Some("text") {
                    item.get("text").and_then(Value::as_str).map(str::trim)
                } else {
                    None
                }
            })
        })
        .filter(|s| !s.is_empty());

    content
        .map(str::to_string)
        .ok_or_else(|| "Anthropic response did not contain text content.".to_string())
}

impl CloudLlmClient {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
        }
    }

    pub async fn generate_with_images(
        &self,
        model: &str,
        prompt: &str,
        images: &[ImageAttachment],
    ) -> Result<String, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| format!("Failed to initialize cloud LLM HTTP client: {}", e))?;

        let base = self.base_url.trim_end_matches('/');
        let is_anthropic = base.to_ascii_lowercase().contains("api.anthropic.com");

        let response = if is_anthropic {
            let url = format!("{}/messages", base);
            let payload = json!({
                "model": model,
                "max_tokens": 2048,
                "messages": build_anthropic_messages(prompt, images)
            });
            client
                .post(url)
                .header("x-api-key", self.api_key.trim())
                .header("anthropic-version", "2023-06-01")
                .json(&payload)
                .send()
                .await
                .map_err(|error| format!("Failed to connect to Anthropic endpoint: {}", error))?
        } else {
            let url = format!("{}/chat/completions", base);
            let payload = json!({
                "model": model,
                "messages": build_openai_messages(prompt, images),
                "temperature": 0.2
            });
            client
                .post(url)
                .bearer_auth(self.api_key.trim())
                .json(&payload)
                .send()
                .await
                .map_err(|error| format!("Failed to connect to cloud LLM endpoint: {}", error))?
        };

        let status = response.status();
        if !status.is_success() {
            return Err(format!("Cloud LLM returned HTTP status {}.", status));
        }

        let body = response
            .json::<Value>()
            .await
            .map_err(|error| format!("Failed to parse cloud LLM JSON response: {}", error))?;

        if is_anthropic {
            parse_anthropic_content(&body)
        } else {
            parse_chat_completion_content(&body)
        }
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

    #[test]
    fn test_parse_anthropic_content() {
        let ok_body = json!({
            "content": [
                { "type": "text", "text": "OK" }
            ]
        });
        assert_eq!(parse_anthropic_content(&ok_body).unwrap(), "OK");
        assert!(parse_anthropic_content(&json!({ "content": [] })).is_err());
    }

    #[test]
    fn test_multimodal_payloads() {
        let img = ImageAttachment {
            mime_type: "image/png".to_string(),
            base64_data: "AAAA".to_string(),
        };
        let oa = build_openai_messages("inspect", &[img.clone()]);
        assert_eq!(oa[0]["content"][1]["type"], "image_url");
        assert_eq!(oa[0]["content"][1]["image_url"]["url"], "data:image/png;base64,AAAA");

        let ant = build_anthropic_messages("inspect", &[img]);
        assert_eq!(ant[0]["content"][0]["type"], "image");
        assert_eq!(ant[0]["content"][0]["source"]["data"], "AAAA");
    }
}
