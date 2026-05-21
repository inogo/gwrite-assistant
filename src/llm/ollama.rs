use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

use crate::{
    config::AppConfig,
    error::AppError,
    i18n::i18n,
    llm::RewriteService,
    model::RewriteResult,
    prompt::{
        build_rewrite_prompt, build_rewrite_retry_prompt, build_rewrite_system_prompt,
        language_mismatch,
    },
};

const TARGET: &str = "gwrite_assistant::llm::ollama";

/// Strip markdown code fences that some models emit around JSON even when
/// not asked to (e.g. ```json\n{...}\n```).
fn strip_code_fences(s: &str) -> &str {
    let s = s.trim();
    let s = s.strip_prefix("```json").unwrap_or(s);
    let s = s.strip_prefix("```").unwrap_or(s);
    let s = s.strip_suffix("```").unwrap_or(s);
    s.trim()
}

fn text_from_object(obj: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    obj.get("text")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

/// Normalize common model formatting mistakes into a single rewrite object.
fn extract_rewrite_object(response: &str) -> Result<serde_json::Value, AppError> {
    let cleaned = strip_code_fences(response);
    let value: serde_json::Value = serde_json::from_str(cleaned)?;

    if let Some(obj) = value.as_object() {
        if text_from_object(obj).is_some() {
            return Ok(value);
        }

        for (key, field) in obj {
            if let Some(array) = field.as_array()
                && let Some(first) = array.first()
            {
                log::warn!(
                    target: TARGET,
                    "Model wrapped the rewrite in an array under key \"{key}\"; using the first item."
                );
                return Ok(first.clone());
            }
        }
    }

    if let Some(array) = value.as_array()
        && let Some(first) = array.first()
    {
        log::warn!(
            target: TARGET,
            "Model returned an array instead of a single object; using the first item."
        );
        return Ok(first.clone());
    }

    Err(AppError::Validation(i18n(
        "The AI response was in an unexpected format. Please try again.",
    )))
}

#[derive(Default)]
pub struct OllamaClient;

#[derive(Debug, Deserialize)]
struct OllamaGenerateResponse {
    response: String,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    models: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct OllamaGenerateRequest<'a> {
    model: &'a str,
    system: &'static str,
    prompt: String,
    stream: bool,
}

impl OllamaClient {
    pub fn endpoint_url(base_url: &str, path: &str) -> Result<Url, AppError> {
        let base = Url::parse(base_url)?;
        Ok(base.join(path)?)
    }

    pub fn check_endpoint(base_url: &str) -> Result<usize, AppError> {
        let url = Self::endpoint_url(base_url, "/api/tags")?;
        let mut response = ureq::get(url.as_ref())
            .call()
            .map_err(|err| AppError::Http(err.to_string()))?;

        let tags = response
            .body_mut()
            .read_json::<OllamaTagsResponse>()
            .map_err(|err| AppError::Http(err.to_string()))?;

        Ok(tags.models.len())
    }

    pub fn parse_rewrite(response: &str) -> Result<RewriteResult, AppError> {
        let raw = extract_rewrite_object(response)?;
        let result = serde_json::from_value::<RewriteResult>(raw)?;

        if result.text.trim().is_empty() {
            return Err(AppError::Validation(i18n(
                "The AI returned an incomplete response. Please try again.",
            )));
        }

        Ok(result)
    }

    fn generate(config: &AppConfig, prompt: String) -> Result<String, AppError> {
        let url = Self::endpoint_url(&config.endpoint, "/api/generate")?;
        let payload = OllamaGenerateRequest {
            model: &config.model,
            system: build_rewrite_system_prompt(),
            prompt,
            stream: false,
        };

        log::debug!(
            target: TARGET,
            "POST {} — model={} prompt_chars={}",
            url,
            payload.model,
            payload.prompt.len(),
        );
        log::trace!(target: TARGET, "Full prompt:\n{}", payload.prompt);

        let mut response = ureq::post(url.as_ref())
            .send_json(json!(payload))
            .map_err(|err| {
                log::error!(target: TARGET, "HTTP request failed: {err}");
                AppError::Http(err.to_string())
            })?;

        let ollama_response = response
            .body_mut()
            .read_json::<OllamaGenerateResponse>()
            .map_err(|err| {
                log::error!(target: TARGET, "Failed to decode Ollama response: {err}");
                AppError::Http(err.to_string())
            })?;

        log::debug!(
            target: TARGET,
            "Response received — response_chars={}",
            ollama_response.response.len(),
        );
        log::trace!(target: TARGET, "Raw response:\n{}", ollama_response.response);

        Ok(ollama_response.response)
    }
}

impl RewriteService for OllamaClient {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
    ) -> Result<RewriteResult, AppError> {
        log::debug!(
            target: TARGET,
            "Rewrite request — model={} style={} input_chars={}",
            config.model,
            rewrite_mode,
            input.len(),
        );

        let prompt = build_rewrite_prompt(input, rewrite_mode);
        let response = Self::generate(config, prompt)?;
        let result = Self::parse_rewrite(&response);

        match &result {
            Ok(rewrite) if language_mismatch(input, &rewrite.text) => {
                log::warn!(
                    target: TARGET,
                    "Rewrite changed the source language; retrying once with stricter prompt"
                );
                let retry_prompt = build_rewrite_retry_prompt(input, rewrite_mode);
                match Self::generate(config, retry_prompt)
                    .and_then(|retry_response| Self::parse_rewrite(&retry_response))
                {
                    Ok(retry) => {
                        if language_mismatch(input, &retry.text) {
                            log::warn!(
                                target: TARGET,
                                "Retry still changed the source language; returning retry result"
                            );
                        } else {
                            log::info!(target: TARGET, "Retry preserved source language");
                        }
                        Ok(retry)
                    }
                    Err(err) => {
                        log::warn!(
                            target: TARGET,
                            "Language-mismatch retry failed: {err}; returning first rewrite"
                        );
                        result
                    }
                }
            }
            Ok(_) => {
                log::info!(target: TARGET, "Parsed rewrite successfully");
                result
            }
            Err(e) => {
                log::warn!(target: TARGET, "Rewrite parsing failed: {e}");
                log::debug!(target: TARGET, "Failing response body:\n{response}");
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OllamaClient;

    #[test]
    fn parses_text_only_object() {
        let result = OllamaClient::parse_rewrite(r#"{"text":"Hello there"}"#).unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn parses_style_and_text_object() {
        let result =
            OllamaClient::parse_rewrite(r#"{"style":"clarity","text":"Hello there"}"#).unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn unwraps_object_wrapped_array() {
        let result = OllamaClient::parse_rewrite(
            r#"{"variants":[{"style":"clarity","text":"Hello there"}]}"#,
        )
        .unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn uses_first_item_from_top_level_array() {
        let result =
            OllamaClient::parse_rewrite(r#"[{"text":"Hello there"},{"text":"Other"}]"#).unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn strips_markdown_code_fences() {
        let result =
            OllamaClient::parse_rewrite("```json\n{\"text\":\"Hello there\"}\n```").unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn rejects_object_with_no_text_field() {
        let err = OllamaClient::parse_rewrite(r#"{"unrelated":"value"}"#).unwrap_err();
        assert!(err.to_string().contains("unexpected format"));
    }

    #[test]
    fn rejects_empty_text() {
        let err = OllamaClient::parse_rewrite(r#"{"text":"   "}"#).unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn rejects_malformed_json() {
        let err = OllamaClient::parse_rewrite("not-json").unwrap_err();
        assert!(err.to_string().contains("Unexpected response format"));
    }

    #[test]
    fn builds_generate_endpoint_url() {
        let url = OllamaClient::endpoint_url("http://localhost:11434", "/api/generate").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/generate");
    }
}
