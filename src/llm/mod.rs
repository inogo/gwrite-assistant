pub mod http;
pub mod ollama;
pub mod openai;
pub mod stream;

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use crate::{
    config::AppConfig,
    error::AppError,
    model::{Provider, RewriteResult},
    prompt::language_mismatch,
};

pub use stream::{CancelToken, StreamTagFilter};

/// Wire protocol used for a rewrite request. Distinct from [`Provider`], which is
/// the user-facing backend choice in settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    NativeOllama,
    OpenAiCompat,
}

fn transport_cache() -> &'static Mutex<HashMap<String, Transport>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Transport>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Normalize an endpoint so `http://localhost:11434/` and `http://localhost:11434`
/// share one cache entry.
pub fn transport_cache_key(endpoint: &str) -> String {
    endpoint.trim().trim_end_matches('/').to_string()
}

pub fn cached_transport(endpoint: &str) -> Option<Transport> {
    transport_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.get(&transport_cache_key(endpoint)).copied())
}

pub fn remember_transport(endpoint: &str, transport: Transport) {
    if let Ok(mut guard) = transport_cache().lock() {
        guard.insert(transport_cache_key(endpoint), transport);
    }
}

/// True when a native `/api/chat` response means the path is missing, not that
/// Ollama rejected the model. Ollama reports a missing model as HTTP 404 with a
/// JSON `{"error":"..."}` body; a generic server typically returns HTML or empty.
pub fn native_api_missing(status: u16, body: &str) -> bool {
    match status {
        405 => true,
        404 => {
            let trimmed = body.trim_start();
            !(trimmed.starts_with('{') && trimmed.contains("\"error\""))
        }
        _ => false,
    }
}

pub trait RewriteService {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
        cancel: &CancelToken,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<RewriteResult, AppError>;
}

/// Picks the native Ollama transport or the OpenAI-compatible transport from
/// the configured [`Provider`].
#[derive(Default)]
pub struct LlmClient;

impl RewriteService for LlmClient {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
        cancel: &CancelToken,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<RewriteResult, AppError> {
        match config.provider() {
            Provider::Ollama => {
                ollama::rewrite_ollama(input, rewrite_mode, config, cancel, on_chunk)
            }
            Provider::OpenAiCompatible => {
                openai::OpenAiClient.rewrite(input, rewrite_mode, config, cancel, on_chunk)
            }
        }
    }
}

/// Shared post-processing after a transport has accumulated the full model text.
pub fn finish_rewrite(
    target: &str,
    input: &str,
    response: &str,
) -> Result<RewriteResult, AppError> {
    let result = openai::OpenAiClient::parse_rewrite(response);
    match &result {
        Ok(rewrite) => {
            if language_mismatch(input, &rewrite.text) {
                log::warn!(
                    target: target,
                    "Rewrite changed the source language — check your model and prompt"
                );
            } else {
                log::info!(target: target, "Parsed rewrite successfully");
            }
        }
        Err(e) => {
            log::warn!(target: target, "Rewrite parsing failed: {e}");
            log::debug!(target: target, "Failing response body:\n{response}");
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{native_api_missing, transport_cache_key};

    #[test]
    fn cache_key_strips_trailing_slash() {
        assert_eq!(
            transport_cache_key("http://localhost:11434/"),
            "http://localhost:11434"
        );
    }

    #[test]
    fn fallback_on_405_or_non_ollama_404() {
        assert!(native_api_missing(405, ""));
        assert!(native_api_missing(404, "404 page not found"));
        assert!(native_api_missing(404, ""));
    }

    #[test]
    fn does_not_fallback_on_ollama_model_missing_or_other_errors() {
        assert!(!native_api_missing(
            404,
            r#"{"error":"model 'missing:latest' not found"}"#
        ));
        assert!(!native_api_missing(401, "unauthorized"));
        assert!(!native_api_missing(500, "boom"));
    }
}
