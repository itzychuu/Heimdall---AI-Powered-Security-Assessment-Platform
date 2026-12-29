use super::cloud_llm::CloudLlmClient;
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
            let model = if ollama_model.trim().is_empty() {
                "qwen3:4b-instruct"
            } else {
                ollama_model.trim()
            };
            Ok(Self::new(url, model))
        }
    }

    pub async fn reason(&self, prompt: &str) -> Result<String, String> {
        match &self.backend {
            LlmBackend::Ollama(client) => client.generate(&self.model, prompt).await,
            LlmBackend::Cloud(client) => client.generate(&self.model, prompt).await,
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
        let local = AgentRuntime::from_config("local", "", "", "", "", "").unwrap();
        assert_eq!(local.model(), "qwen3:4b-instruct");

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
