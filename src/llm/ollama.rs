use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

use crate::{
    config::AppConfig, error::AppError, llm::RewriteService, model::RewriteVariant,
    prompt::build_rewrite_prompt,
};

const TARGET: &str = "gwrite_assistant::llm::ollama";

/// Strip markdown code fences that some models emit around JSON even when
/// not asked to (e.g. ```json\n[...]\n```).
fn strip_code_fences(s: &str) -> &str {
    let s = s.trim();
    let s = s.strip_prefix("```json").unwrap_or(s);
    let s = s.strip_prefix("```").unwrap_or(s);
    let s = s.strip_suffix("```").unwrap_or(s);
    s.trim()
}

/// Parse `response` as a JSON array of variants, tolerating several common
/// model formatting mistakes:
///
/// - Markdown code fences wrapping the JSON.
/// - The array wrapped in an outer object, e.g. `{"variants":[...]}`.
/// - A single bare object when only one variant was expected,
///   e.g. `{"style":"clarity","text":"..."}`.
fn extract_array(response: &str) -> Result<serde_json::Value, AppError> {
    let cleaned = strip_code_fences(response);
    let value: serde_json::Value = serde_json::from_str(cleaned)?;

    if value.is_array() {
        return Ok(value);
    }

    if let Some(obj) = value.as_object() {
        // Wrapped array: {"variants": [...]}
        for (key, field) in obj {
            if field.is_array() {
                log::warn!(
                    target: TARGET,
                    "Model wrapped the array in an object under key \"{key}\"; unwrapping automatically."
                );
                return Ok(field.clone());
            }
        }

        // Single bare object: {"style":"clarity","text":"..."} — wrap it.
        if obj.contains_key("style") && obj.contains_key("text") {
            log::warn!(
                target: TARGET,
                "Model returned a single object instead of an array; wrapping it automatically."
            );
            return Ok(serde_json::Value::Array(vec![value]));
        }
    }

    Err(AppError::Validation(
        "The AI response was in an unexpected format. Please try again.".to_string(),
    ))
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

    pub fn parse_variants(response: &str) -> Result<Vec<RewriteVariant>, AppError> {
        let raw = extract_array(response)?;
        let variants = serde_json::from_value::<Vec<RewriteVariant>>(raw)?;

        if variants.is_empty() {
            return Err(AppError::Validation(
                "The AI didn't return any suggestions. Please try again.".to_string(),
            ));
        }

        if variants
            .iter()
            .any(|variant| variant.text.trim().is_empty())
        {
            return Err(AppError::Validation(
                "The AI returned an incomplete response. Please try again.".to_string(),
            ));
        }

        Ok(variants)
    }
}

impl RewriteService for OllamaClient {
    fn rewrite(&self, input: &str, config: &AppConfig) -> Result<Vec<RewriteVariant>, AppError> {
        let prompt =
            build_rewrite_prompt(input, &config.default_rewrite_mode, config.variant_count);
        let url = Self::endpoint_url(&config.endpoint, "/api/generate")?;
        let payload = OllamaGenerateRequest {
            model: &config.model,
            prompt,
            stream: false,
        };

        log::debug!(
            target: TARGET,
            "POST {} — model={} mode={} variants={} prompt_chars={}",
            url,
            payload.model,
            config.default_rewrite_mode,
            config.variant_count,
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

        let variants = Self::parse_variants(&ollama_response.response);
        match &variants {
            Ok(v) => log::info!(target: TARGET, "Parsed {} variant(s) successfully", v.len()),
            Err(e) => {
                log::warn!(target: TARGET, "Variant parsing failed: {e}");
                log::debug!(target: TARGET, "Failing response body:\n{}", ollama_response.response);
            }
        }
        variants
    }
}

#[cfg(test)]
mod tests {
    use super::OllamaClient;

    #[test]
    fn parses_valid_variants() {
        let variants =
            OllamaClient::parse_variants(r#"[{"style":"clarity","text":"Hello there"}]"#).unwrap();

        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].style, "clarity");
    }

    #[test]
    fn unwraps_object_wrapped_array() {
        let variants = OllamaClient::parse_variants(
            r#"{"variants":[{"style":"clarity","text":"Hello there"}]}"#,
        )
        .unwrap();

        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].style, "clarity");
    }

    #[test]
    fn wraps_single_bare_object() {
        let variants =
            OllamaClient::parse_variants(r#"{"style":"clarity","text":"Hello there"}"#).unwrap();

        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].style, "clarity");
    }

    #[test]
    fn strips_markdown_code_fences() {
        let variants = OllamaClient::parse_variants(
            "```json\n[{\"style\":\"clarity\",\"text\":\"Hello there\"}]\n```",
        )
        .unwrap();

        assert_eq!(variants.len(), 1);
    }

    #[test]
    fn rejects_object_with_no_array_field() {
        let err = OllamaClient::parse_variants(r#"{"unrelated":"value"}"#).unwrap_err();
        assert!(err.to_string().contains("unexpected format"));
    }

    #[test]
    fn rejects_empty_variant_list() {
        let err = OllamaClient::parse_variants("[]").unwrap_err();
        assert!(err.to_string().contains("didn't return any suggestions"));
    }

    #[test]
    fn rejects_malformed_json() {
        let err = OllamaClient::parse_variants("not-json").unwrap_err();
        assert!(err.to_string().contains("Unexpected response format"));
    }

    #[test]
    fn builds_generate_endpoint_url() {
        let url = OllamaClient::endpoint_url("http://localhost:11434", "/api/generate").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/generate");
    }
}
