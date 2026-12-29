pub use super::cloud_llm::{CloudLlmClient, ImageAttachment};
use super::ollama::OllamaClient;

#[derive(Debug, Clone)]
enum LlmBackend {
    Ollama(OllamaClient),
    Cloud(CloudLlmClient),
}

#[derive(Debug, Clone)]
pub struct AgentRuntime {
    backend: LlmBackend,
    model: String,
}

impl AgentRuntime {
    pub fn new(ollama_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            backend: LlmBackend::Ollama(OllamaClient::new(ollama_url)),
            model: model.into(),
        }
    }

    pub fn cloud(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            backend: LlmBackend::Cloud(CloudLlmClient::new(base_url, api_key)),
            model: model.into(),
        }
    }

    pub fn from_config(
        provider: &str,
        ollama_url: &str,
        ollama_model: &str,
        cloud_api_url: &str,
        cloud_api_key: &str,
        cloud_model: &str,
    ) -> Result<Self, String> {
        if provider.trim().eq_ignore_ascii_case("cloud") {
            let url = cloud_api_url.trim();
            let key = cloud_api_key.trim();
            let model = cloud_model.trim();
            if url.is_empty() {
                return Err("Cloud LLM base URL cannot be empty.".to_string());
            }
            if key.is_empty() {
                return Err("Cloud LLM API key cannot be empty.".to_string());
            }
            if model.is_empty() {
                return Err("Cloud LLM model cannot be empty.".to_string());
            }
            Ok(Self::cloud(url, key, model))
        } else {
            let url = if ollama_url.trim().is_empty() {
                "http://127.0.0.1:11434"
            } else {
                ollama_url.trim()
            };
            let model = ollama_model.trim();
            if model.is_empty() {
                return Err(
                    "No local model selected. Detect and choose a model in Settings → AI Assistant."
                        .to_string(),
                );
            }
            Ok(Self::new(url, model))
        }
    }

    pub async fn reason(&self, prompt: &str) -> Result<String, String> {
        self.reason_with_images(prompt, &[], true).await
    }

    pub async fn reason_with_images(
        &self,
        prompt: &str,
        images: &[ImageAttachment],
        json_mode: bool,
    ) -> Result<String, String> {
        match &self.backend {
            LlmBackend::Ollama(client) => {
                let raw_images: Vec<String> = images
                    .iter()
                    .map(|img| img.base64_data.clone())
                    .collect();
                client
                    .generate_with_options(&self.model, prompt, &raw_images, json_mode)
                    .await
            }
            LlmBackend::Cloud(client) => client.generate_with_images(&self.model, prompt, images).await,
        }
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runtime_from_config_validation() {
        let missing_local_model = AgentRuntime::from_config("local", "", "", "", "", "");
        assert!(missing_local_model.is_err());

        let custom_local =
            AgentRuntime::from_config("local", "http://localhost:11434", "llama3.2", "", "", "")
                .unwrap();
        assert_eq!(custom_local.model(), "llama3.2");

        let missing_key =
            AgentRuntime::from_config("cloud", "", "", "https://api.openai.com/v1", "", "gpt-4o");
        assert!(missing_key.is_err());

        let missing_model =
            AgentRuntime::from_config("cloud", "", "", "https://api.openai.com/v1", "sk-test", "");
        assert!(missing_model.is_err());

        let cloud = AgentRuntime::from_config(
            "cloud",
            "",
            "",
            "https://api.openai.com/v1",
            "sk-test",
            "gpt-4o-mini",
        )
        .unwrap();
        assert_eq!(cloud.model(), "gpt-4o-mini");
    }
}
