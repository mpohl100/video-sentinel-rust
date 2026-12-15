use std::env;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use chat_mistralrs::{MistralRsBuilder, MistralRsClient};
use chat_rs::{
    CompletionProvider,
    types::messages::{self, content, file::File},
};

use crate::model::{LlmConfigInput, LlmConfigStatus, LlmProvider};

pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const LLM_API_KEY_ENV: &str = "VIDEO_SENTINEL_STUDIO_LLM_API_KEY";

struct RuntimeConfig {
    provider: LlmProvider,
    model: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
}

pub(crate) struct ConfiguredLlm {
    config: RuntimeConfig,
    mistral_rs: Option<Arc<MistralRsClient>>,
}

impl ConfiguredLlm {
    pub(crate) async fn new(input: LlmConfigInput) -> Result<Self, String> {
        let config = RuntimeConfig::new(input)?;
        let mistral_rs = if config.provider == LlmProvider::MistralRs {
            let model = config
                .model
                .as_deref()
                .ok_or_else(|| "model is required for MistralRS".to_owned())?;
            Some(Arc::new(
                MistralRsBuilder::new()
                    .with_model(model)
                    .with_multimodal()
                    .build()
                    .await
                    .map_err(|failure| {
                        format!("failed to initialize MistralRS: {}", failure.err)
                    })?,
            ))
        } else {
            None
        };
        Ok(Self { config, mistral_rs })
    }

    pub(crate) fn status(&self) -> LlmConfigStatus {
        LlmConfigStatus {
            configured: true,
            provider: Some(self.config.provider),
            model: self.config.model.clone(),
        }
    }

    pub(crate) async fn complete_png(
        &self,
        prompt: String,
        png: Vec<u8>,
    ) -> Result<String, String> {
        with_timeout(
            async {
                let mut provider = self.create_provider()?;
                send_png(&mut *provider, &prompt, png).await
            },
            REQUEST_TIMEOUT,
        )
        .await
    }

    fn create_provider(&self) -> Result<Box<dyn CompletionProvider>, String> {
        let model = || {
            self.config
                .model
                .as_deref()
                .ok_or_else(|| "LLM model is not configured".to_owned())
        };
        let api_key = || self.config.api_key.as_deref();

        match self.config.provider {
            LlmProvider::OpenAi => {
                let mut builder = chat_rs::openai::OpenAIBuilder::new().with_model(model()?);
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key.to_owned());
                }
                Ok(Box::new(builder.build()))
            }
            LlmProvider::Anthropic => {
                let mut builder = chat_rs::claude::ClaudeBuilder::new().with_model(model()?);
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key.to_owned());
                }
                Ok(Box::new(builder.build()))
            }
            LlmProvider::Gemini => {
                let mut builder = chat_rs::gemini::GeminiBuilder::new().with_model(model()?);
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key.to_owned());
                }
                Ok(Box::new(builder.build()))
            }
            LlmProvider::DeepSeek => {
                let mut builder = chat_rs::deepseek::DeepSeekBuilder::new();
                if let Some(url) = &self.config.base_url {
                    builder = builder.with_base_url(url);
                }
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.with_model(model()?).build()))
            }
            LlmProvider::Cerebras => {
                let mut builder = chat_rs::cerebras::CerebrasBuilder::new();
                if let Some(url) = &self.config.base_url {
                    builder = builder.with_base_url(url);
                }
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.with_model(model()?).build()))
            }
            LlmProvider::HuggingFace => {
                let mut builder = chat_rs::huggingface::HuggingFaceBuilder::new();
                if let Some(url) = &self.config.base_url {
                    builder = builder.with_base_url(url);
                }
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.with_model(model()?).build()))
            }
            LlmProvider::OpenRouter => {
                let mut builder = chat_rs::openrouter::OpenRouterBuilder::new();
                if let Some(url) = &self.config.base_url {
                    builder = builder.with_base_url(url);
                }
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.with_model(model()?).build()))
            }
            LlmProvider::Ollama => {
                let mut builder = if let Some(url) = &self.config.base_url {
                    chat_rs::ollama::OllamaBuilder::with_host(url)
                } else {
                    chat_rs::ollama::OllamaBuilder::new()
                };
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.with_model(model()?).build()))
            }
            LlmProvider::MistralRs => self
                .mistral_rs
                .as_ref()
                .map(|client| Box::new(client.as_ref().clone()) as Box<dyn CompletionProvider>)
                .ok_or_else(|| "MistralRS model is not initialized".to_owned()),
            LlmProvider::AppleFoundationModels => chat_rs::applefm::AppleFMBuilder::new()
                .build()
                .map(|client| Box::new(client) as Box<dyn CompletionProvider>)
                .map_err(|failure| {
                    format!(
                        "failed to initialize Apple Foundation Models: {}",
                        failure.err
                    )
                }),
            LlmProvider::OpenAiCompatible => {
                let mut builder = chat_rs::completions::CompletionsBuilder::new()
                    .with_base_url(self.config.base_url.as_deref().unwrap_or_default())
                    .with_model(model()?);
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.build()))
            }
            LlmProvider::ResponsesApi => {
                let mut builder = chat_rs::responses::ResponsesBuilder::new()
                    .with_base_url(self.config.base_url.as_deref().unwrap_or_default())
                    .with_model(model()?);
                if let Some(key) = api_key() {
                    builder = builder.with_api_key(key);
                }
                Ok(Box::new(builder.without_previous_response_id().build()))
            }
        }
    }
}

impl RuntimeConfig {
    fn new(input: LlmConfigInput) -> Result<Self, String> {
        let model = input.model.map(|model| model.trim().to_owned());
        let model = model.filter(|model| !model.is_empty());
        if input.provider != LlmProvider::AppleFoundationModels && model.is_none() {
            return Err("model is required for the selected LLM provider".to_owned());
        }
        if input.provider == LlmProvider::AppleFoundationModels && model.is_some() {
            return Err(
                "Apple Foundation Models uses the OS-provided model; omit model".to_owned(),
            );
        }

        let requires_base_url = matches!(
            input.provider,
            LlmProvider::OpenAiCompatible | LlmProvider::ResponsesApi
        );
        let supports_base_url = matches!(
            input.provider,
            LlmProvider::DeepSeek
                | LlmProvider::Cerebras
                | LlmProvider::HuggingFace
                | LlmProvider::OpenRouter
                | LlmProvider::Ollama
                | LlmProvider::OpenAiCompatible
                | LlmProvider::ResponsesApi
        );
        let base_url = input
            .base_url
            .map(|url| url.trim().to_owned())
            .filter(|url| !url.is_empty());
        if requires_base_url && base_url.is_none() {
            return Err("baseUrl is required for the selected LLM provider".to_owned());
        }
        if base_url.is_some() && !supports_base_url {
            return Err("baseUrl is not supported by the selected LLM provider".to_owned());
        }
        if let Some(url) = &base_url {
            validate_base_url(url)?;
        }

        let api_key = resolve_api_key(input.api_key, input.provider, |variable| {
            env::var(variable).ok()
        });
        if input.provider.requires_api_key() && api_key.is_none() {
            let sources = match input.provider.api_key_env() {
                Some(variable) => format!("apiKey, {variable}, or {LLM_API_KEY_ENV}"),
                None => format!("apiKey or {LLM_API_KEY_ENV}"),
            };
            return Err(format!("provide {sources} for the selected LLM provider"));
        }

        Ok(Self {
            provider: input.provider,
            model,
            base_url,
            api_key,
        })
    }
}

fn resolve_api_key(
    explicit: Option<String>,
    provider: LlmProvider,
    mut read_env: impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    let explicit = explicit.filter(|key| !key.trim().is_empty());
    if explicit.is_some() {
        return explicit;
    }

    if let Some(variable) = provider.api_key_env() {
        let provider_key = read_env(variable).filter(|key| !key.trim().is_empty());
        if provider_key.is_some() {
            return provider_key;
        }
    }

    read_env(LLM_API_KEY_ENV).filter(|key| !key.trim().is_empty())
}

pub(crate) fn validate_input(input: &LlmConfigInput) -> Result<(), String> {
    RuntimeConfig::new(input.clone()).map(|_| ())
}

impl LlmProvider {
    fn api_key_env(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::Anthropic => Some("CLAUDE_API_KEY"),
            Self::Gemini => Some("GEMINI_API_KEY"),
            Self::DeepSeek => Some("DEEPSEEK_API_KEY"),
            Self::Cerebras => Some("CEREBRAS_API_KEY"),
            Self::HuggingFace => Some("HF_TOKEN"),
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
            Self::ResponsesApi
            | Self::Ollama
            | Self::MistralRs
            | Self::AppleFoundationModels
            | Self::OpenAiCompatible => None,
        }
    }

    fn requires_api_key(self) -> bool {
        matches!(
            self,
            Self::OpenAi
                | Self::Anthropic
                | Self::Gemini
                | Self::DeepSeek
                | Self::Cerebras
                | Self::HuggingFace
                | Self::OpenRouter
                | Self::ResponsesApi
        )
    }
}

fn validate_base_url(value: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(value).map_err(|error| format!("baseUrl is invalid: {error}"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "baseUrl must be an http(s) URL without credentials, query, or fragment".into(),
        );
    }
    Ok(())
}

async fn send_png(
    provider: &mut dyn CompletionProvider,
    prompt: &str,
    png: Vec<u8>,
) -> Result<String, String> {
    let mut messages = request_messages(prompt, png);
    let response = provider
        .complete(&mut messages, None, None, None)
        .await
        .map_err(|failure| failure.err.to_string())?;
    let text = response
        .content
        .parts
        .text_parts()
        .map(chat_rs::types::messages::text::Text::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        return Err("LLM returned no text response".to_owned());
    }
    Ok(text)
}

fn request_messages(prompt: &str, png: Vec<u8>) -> messages::Messages {
    let image = File::from_bytes_with_mime(png, "image/png");
    let mut messages = messages::Messages::default();
    messages.push(content::from_user(chat_rs::parts![prompt, image]));
    messages
}

async fn with_timeout<F>(request: F, timeout: Duration) -> Result<String, String>
where
    F: Future<Output = Result<String, String>>,
{
    tokio::time::timeout(timeout, request)
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "LLM request timed out after {} ms",
                timeout.as_millis()
            ))
        })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chat_rs::types::messages::{file::FileSource, parts::PartEnum};

    use super::{
        ConfiguredLlm, LLM_API_KEY_ENV, RuntimeConfig, request_messages, resolve_api_key,
        validate_base_url, with_timeout,
    };
    use crate::model::{LlmConfigInput, LlmProvider};

    fn config(
        provider: LlmProvider,
        model: Option<&str>,
        base_url: Option<&str>,
        api_key: Option<&str>,
    ) -> LlmConfigInput {
        LlmConfigInput {
            provider,
            model: model.map(str::to_owned),
            base_url: base_url.map(str::to_owned),
            api_key: api_key.map(str::to_owned),
        }
    }

    #[test]
    fn provider_configuration_validates_model_endpoint_and_credentials() {
        assert!(RuntimeConfig::new(config(LlmProvider::OpenAi, None, None, None)).is_err());
        assert!(
            RuntimeConfig::new(config(
                LlmProvider::OpenAi,
                Some("vision-model"),
                None,
                None
            ))
            .is_err()
        );
        assert!(
            RuntimeConfig::new(config(
                LlmProvider::OpenAiCompatible,
                Some("vision-model"),
                None,
                None
            ))
            .is_err()
        );
        assert!(
            RuntimeConfig::new(config(
                LlmProvider::OpenAiCompatible,
                Some("vision-model"),
                Some("http://localhost:8000/v1"),
                None
            ))
            .is_ok()
        );
    }

    #[test]
    fn provider_configuration_rejects_embedded_url_credentials_and_unsupported_endpoints() {
        assert!(validate_base_url("https://user:secret@example.com/v1").is_err());
        assert!(validate_base_url("https://example.com/v1?token=secret").is_err());
        assert!(
            RuntimeConfig::new(config(
                LlmProvider::Gemini,
                Some("vision-model"),
                Some("https://example.com"),
                Some("test-key")
            ))
            .is_err()
        );
    }

    #[test]
    fn api_key_resolution_prefers_explicit_provider_and_shared_values_in_order() {
        let explicit =
            resolve_api_key(Some("explicit-key".to_owned()), LlmProvider::OpenAi, |_| {
                Some("environment-key".to_owned())
            });
        assert_eq!(explicit.as_deref(), Some("explicit-key"));

        let provider_specific =
            resolve_api_key(None, LlmProvider::OpenAi, |variable| match variable {
                "OPENAI_API_KEY" => Some("provider-key".to_owned()),
                LLM_API_KEY_ENV => Some("shared-key".to_owned()),
                _ => None,
            });
        assert_eq!(provider_specific.as_deref(), Some("provider-key"));

        let shared = resolve_api_key(None, LlmProvider::ResponsesApi, |variable| {
            (variable == LLM_API_KEY_ENV).then(|| "shared-key".to_owned())
        });
        assert_eq!(shared.as_deref(), Some("shared-key"));
    }

    #[test]
    fn blank_api_key_values_fall_through_to_the_next_source() {
        let key =
            resolve_api_key(
                Some("  ".to_owned()),
                LlmProvider::OpenAi,
                |variable| match variable {
                    "OPENAI_API_KEY" => Some(String::new()),
                    LLM_API_KEY_ENV => Some("shared-key".to_owned()),
                    _ => None,
                },
            );
        assert_eq!(key.as_deref(), Some("shared-key"));
    }

    #[test]
    fn status_does_not_include_api_key() {
        let config = RuntimeConfig::new(config(
            LlmProvider::OpenAiCompatible,
            Some("vision-model"),
            Some("http://localhost:8000/v1"),
            Some("sensitive-test-key"),
        ))
        .unwrap();
        assert_eq!(config.api_key.as_deref(), Some("sensitive-test-key"));
        let status = ConfiguredLlm {
            config,
            mistral_rs: None,
        }
        .status();
        assert!(status.configured);
        assert_eq!(status.provider, Some(LlmProvider::OpenAiCompatible));
        assert_eq!(status.model.as_deref(), Some("vision-model"));
    }

    #[test]
    fn chat_rs_file_parts_preserve_png_bytes_and_mime_type() {
        let png = vec![0x89, b'P', b'N', b'G'];
        let messages = request_messages("describe this", png.clone());
        let content = &messages.0[0];
        assert_eq!(
            content
                .parts
                .text_parts()
                .next()
                .map(chat_rs::types::messages::text::Text::as_str),
            Some("describe this")
        );
        let file = content.parts.0.iter().find_map(|part| match part {
            PartEnum::File(file) => Some(file),
            _ => None,
        });
        let file = file.expect("the request should include its PNG image");
        assert_eq!(file.mime.as_str(), "image/png");
        assert!(matches!(&file.source, FileSource::Bytes(bytes) if bytes == &png));
    }

    #[tokio::test]
    async fn request_timeout_cancels_slow_provider_work() {
        let result = with_timeout(
            async {
                tokio::time::sleep(Duration::from_secs(30)).await;
                Ok("late response".to_owned())
            },
            Duration::from_millis(1),
        )
        .await;
        assert!(result.unwrap_err().contains("timed out"));
    }
}
