use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader},
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

use crate::{
    config::AppConfig,
    defaults,
    error::AppError,
    i18n::i18n,
    llm::{
        CancelToken, RewriteService, StreamTagFilter, Transport, cached_transport, finish_rewrite,
        http::{api_key_state, build_agent, http_status_error, read_body_string},
        native_api_missing,
        openai::OpenAiClient,
        remember_transport, transport_cache_key,
    },
    model::RewriteResult,
    prompt::{build_rewrite_prompt, build_rewrite_system_prompt},
};

const TARGET: &str = "gwrite_assistant::llm::ollama";
const REWRITE_CLOSE: &str = "</rewrite>";

#[derive(Debug, Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug, Serialize)]
struct NativeChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    think: Option<bool>,
    options: NativeChatOptions,
}

#[derive(Debug, Serialize)]
struct NativeChatOptions {
    temperature: f64,
    top_p: f64,
    num_predict: u32,
    num_ctx: u32,
    stop: Vec<&'static str>,
}

#[derive(Debug, Deserialize)]
struct NativeChatChunk {
    #[serde(default)]
    message: Option<NativeChatMessage>,
    #[serde(default)]
    done: bool,
    done_reason: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NativeChatMessage {
    content: Option<String>,
}

/// Build a native Ollama API URL from a configured base endpoint.
///
/// Strips a trailing `/v1` so both `http://localhost:11434` and
/// `http://localhost:11434/v1` resolve to native paths such as `/api/chat`.
pub fn native_url(base_url: &str, path: &str) -> Result<Url, AppError> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let without_v1 = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let path = path.trim_start_matches('/');
    Ok(Url::parse(&format!("{without_v1}/{path}"))?)
}

/// Build the native `/api/chat` URL from a configured base endpoint.
pub fn chat_url(base_url: &str) -> Result<Url, AppError> {
    native_url(base_url, "api/chat")
}

#[derive(Debug, Deserialize)]
struct RunningModelsResponse {
    #[serde(default)]
    models: Vec<RunningModel>,
}

#[derive(Debug, Deserialize)]
struct RunningModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
}

#[derive(Debug, Serialize)]
struct UnloadRequest<'a> {
    model: &'a str,
    messages: [ChatMessage<'a>; 0],
    keep_alive: u8,
    stream: bool,
}

/// True when a loaded Ollama model name refers to the model the app is about to use.
pub fn same_ollama_model(requested: &str, loaded: &str) -> bool {
    let requested = requested.trim();
    let loaded = loaded.trim();
    if requested.is_empty() || loaded.is_empty() {
        return false;
    }
    requested == loaded
        || loaded.strip_suffix(":latest") == Some(requested)
        || requested.strip_suffix(":latest") == Some(loaded)
}

fn used_models() -> &'static Mutex<HashMap<String, HashSet<String>>> {
    static USED: OnceLock<Mutex<HashMap<String, HashSet<String>>>> = OnceLock::new();
    USED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remember that this app used `model` on `endpoint` during the current session.
fn remember_used_model(endpoint: &str, model: &str) {
    let model = model.trim();
    if model.is_empty() {
        return;
    }
    if let Ok(mut guard) = used_models().lock() {
        guard
            .entry(transport_cache_key(endpoint))
            .or_default()
            .insert(model.to_string());
    }
}

fn previously_used_models(endpoint: &str) -> Vec<String> {
    used_models()
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .get(&transport_cache_key(endpoint))
                .map(|models| models.iter().cloned().collect())
        })
        .unwrap_or_default()
}

fn forget_used_model(endpoint: &str, loaded_name: &str) {
    if let Ok(mut guard) = used_models().lock()
        && let Some(models) = guard.get_mut(&transport_cache_key(endpoint))
    {
        models.retain(|used| !same_ollama_model(used, loaded_name));
    }
}

/// True when a resident model was loaded by this app earlier and is not the
/// model the current rewrite will use.
pub fn should_unload_model(requested: &str, loaded: &str, previously_used: &[String]) -> bool {
    if loaded.trim().is_empty() || same_ollama_model(requested, loaded) {
        return false;
    }
    previously_used
        .iter()
        .any(|used| same_ollama_model(used, loaded))
}

/// Unload models this app used earlier, except the one this rewrite will use.
///
/// Leaves models loaded by other clients alone. Best-effort: a failure is logged
/// and the rewrite still proceeds. Uses native `GET /api/ps` and `POST /api/chat`
/// with `keep_alive: 0`. Skips quietly when those endpoints are missing.
fn unload_unused_models(config: &AppConfig, cancel: &CancelToken) {
    if cancel.is_cancelled() {
        return;
    }

    let Ok(ps_url) = native_url(&config.endpoint, "api/ps") else {
        return;
    };
    let Ok(chat_url) = chat_url(&config.endpoint) else {
        return;
    };

    let agent = build_agent(std::time::Duration::from_secs(
        defaults::CONNECTION_TEST_TIMEOUT_SECS,
    ));
    let mut request = agent.get(ps_url.as_str());
    if !config.api_key.is_empty() {
        request = request.header("Authorization", &format!("Bearer {}", config.api_key));
    }

    let mut response = match request.call() {
        Ok(response) => response,
        Err(err) => {
            log::debug!(target: TARGET, "Could not list running Ollama models: {err}");
            return;
        }
    };

    let status = response.status();
    let body = read_body_string(&mut response);
    if status.as_u16() >= 400 {
        log::debug!(
            target: TARGET,
            "Skipping unused-model unload — /api/ps HTTP {status}"
        );
        return;
    }

    let running: RunningModelsResponse = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::debug!(target: TARGET, "Could not parse /api/ps response: {err}");
            return;
        }
    };

    let previously_used = previously_used_models(&config.endpoint);

    for loaded in running.models {
        if cancel.is_cancelled() {
            return;
        }
        let loaded_name = if !loaded.name.is_empty() {
            loaded.name
        } else {
            loaded.model
        };
        if !should_unload_model(&config.model, &loaded_name, &previously_used) {
            continue;
        }

        log::info!(
            target: TARGET,
            "Unloading previously used Ollama model {loaded_name} before rewriting with {}",
            config.model,
        );

        let payload = UnloadRequest {
            model: &loaded_name,
            messages: [],
            keep_alive: 0,
            stream: false,
        };
        let mut unload = agent.post(chat_url.as_str());
        if !config.api_key.is_empty() {
            unload = unload.header("Authorization", &format!("Bearer {}", config.api_key));
        }
        match unload.send_json(json!(payload)) {
            Ok(mut response) => {
                let status = response.status();
                if status.as_u16() >= 400 {
                    let body = read_body_string(&mut response);
                    log::warn!(
                        target: TARGET,
                        "Failed to unload {loaded_name}: HTTP {status} {body}"
                    );
                } else {
                    forget_used_model(&config.endpoint, &loaded_name);
                }
            }
            Err(err) => {
                log::warn!(target: TARGET, "Failed to unload {loaded_name}: {err}");
            }
        }
    }
}

/// Rewrite via Ollama, preferring native `/api/chat` and falling back to
/// `/v1/chat/completions` when that path is missing.
pub fn rewrite_ollama(
    input: &str,
    rewrite_mode: &str,
    config: &AppConfig,
    cancel: &CancelToken,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<RewriteResult, AppError> {
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    // Free RAM from models this app loaded earlier. Leave models used by other
    // clients alone. Ollama otherwise keeps recently used models resident until
    // its keep-alive timer expires.
    unload_unused_models(config, cancel);
    remember_used_model(&config.endpoint, &config.model);

    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    match cached_transport(&config.endpoint) {
        Some(Transport::OpenAiCompat) => {
            OpenAiClient.rewrite(input, rewrite_mode, config, cancel, on_chunk)
        }
        Some(Transport::NativeOllama) | None => {
            match generate_native(config, input, rewrite_mode, cancel, on_chunk) {
                Ok(response) => {
                    remember_transport(&config.endpoint, Transport::NativeOllama);
                    finish_rewrite(TARGET, input, &response)
                }
                Err(NativeError::MissingApi) => {
                    log::info!(
                        target: TARGET,
                        "Native /api/chat is not available at {}; falling back to /v1/chat/completions",
                        config.endpoint,
                    );
                    remember_transport(&config.endpoint, Transport::OpenAiCompat);
                    OpenAiClient.rewrite(input, rewrite_mode, config, cancel, on_chunk)
                }
                Err(NativeError::App(err)) => Err(err),
            }
        }
    }
}

enum NativeError {
    MissingApi,
    App(AppError),
}

impl From<AppError> for NativeError {
    fn from(err: AppError) -> Self {
        NativeError::App(err)
    }
}

fn generate_native(
    config: &AppConfig,
    input: &str,
    rewrite_mode: &str,
    cancel: &CancelToken,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<String, NativeError> {
    let url = chat_url(&config.endpoint)?;
    let prompt = build_rewrite_prompt(input, rewrite_mode);
    let system = build_rewrite_system_prompt();
    let prompt_chars = system.len() + prompt.len();

    log::debug!(
        target: TARGET,
        "Rewrite request — provider={} model={} style={} input_chars={}",
        config.provider,
        config.model,
        rewrite_mode,
        input.len(),
    );

    let mut think = Some(false);
    let mut thinking_disabled = true;
    let mut num_predict = defaults::compute_num_predict(input.len(), thinking_disabled);
    let num_ctx = defaults::compute_num_ctx(prompt_chars, num_predict);

    let agent = build_agent(std::time::Duration::from_secs(
        defaults::REWRITE_TIMEOUT_SECS,
    ));

    loop {
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled.into());
        }

        let payload = NativeChatRequest {
            model: &config.model,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system,
                },
                ChatMessage {
                    role: "user",
                    content: &prompt,
                },
            ],
            stream: true,
            think,
            options: NativeChatOptions {
                temperature: defaults::DEFAULT_TEMPERATURE,
                top_p: defaults::SAMPLING_TOP_P,
                num_predict,
                num_ctx,
                stop: vec![REWRITE_CLOSE],
            },
        };

        log::debug!(
            target: TARGET,
            "POST {} — model={} api_key={} prompt_chars={} num_ctx={} think={:?}",
            url,
            payload.model,
            api_key_state(&config.api_key),
            prompt.len(),
            num_ctx,
            think,
        );
        log::trace!(target: TARGET, "Full prompt:\n{prompt}");

        let mut request = agent.post(url.as_str());
        if !config.api_key.is_empty() {
            request = request.header("Authorization", &format!("Bearer {}", config.api_key));
        }

        let mut response = request.send_json(json!(payload)).map_err(|err| {
            log::error!(target: TARGET, "HTTP request failed: {err}");
            NativeError::App(AppError::Http(err.to_string()))
        })?;

        let status = response.status();
        if status.as_u16() >= 400 {
            let body = read_body_string(&mut response);
            if native_api_missing(status.as_u16(), &body) {
                return Err(NativeError::MissingApi);
            }
            if think.is_some() && is_thinking_rejected(status.as_u16(), &body) {
                log::debug!(
                    target: TARGET,
                    "Server rejected think for model={}; retrying without it",
                    config.model,
                );
                think = None;
                thinking_disabled = false;
                num_predict = defaults::compute_num_predict(input.len(), thinking_disabled);
                continue;
            }
            return Err(http_status_error(TARGET, status, &body).into());
        }

        let text = consume_ndjson(response, cancel, on_chunk)?;
        log::debug!(
            target: TARGET,
            "Response received — response_chars={}",
            text.len(),
        );
        return Ok(text);
    }
}

fn is_thinking_rejected(status: u16, body: &str) -> bool {
    if status != 400 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("thinking") || lower.contains("think")
}

fn consume_ndjson(
    response: ureq::http::Response<ureq::Body>,
    cancel: &CancelToken,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<String, AppError> {
    let reader = BufReader::new(response.into_body().into_reader());
    let mut filter = StreamTagFilter::new();
    let mut finish_reason_length = false;

    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }

        let line = line.map_err(|err| {
            log::error!(target: TARGET, "Failed to read NDJSON stream: {err}");
            AppError::Http(err.to_string())
        })?;
        if line.trim().is_empty() {
            continue;
        }

        match parse_ndjson_line(&line)? {
            NdjsonEvent::Ignore => {}
            NdjsonEvent::Error(message) => {
                log::error!(target: TARGET, "Ollama stream error: {message}");
                return Err(AppError::Http(message));
            }
            NdjsonEvent::Chunk {
                content,
                done,
                done_reason,
            } => {
                if let Some(text) = content.filter(|s| !s.is_empty())
                    && let Some(display) = filter.push(&text)
                {
                    on_chunk(&display);
                }
                if done_reason.as_deref() == Some("length") {
                    finish_reason_length = true;
                }
                if done {
                    break;
                }
            }
        }
    }

    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    if finish_reason_length {
        return Err(AppError::Validation(i18n(
            "The model reached its token limit before finishing. Try shorter text or a model with a larger context window.",
        )));
    }

    let raw = filter.raw().to_string();
    if raw.trim().is_empty() {
        return Err(AppError::Validation(i18n(
            "The AI returned an incomplete response. Please try again.",
        )));
    }
    Ok(raw)
}

#[derive(Debug, PartialEq, Eq)]
pub enum NdjsonEvent {
    Ignore,
    Error(String),
    Chunk {
        content: Option<String>,
        done: bool,
        done_reason: Option<String>,
    },
}

/// Parse one NDJSON line from Ollama's `/api/chat` stream.
pub fn parse_ndjson_line(line: &str) -> Result<NdjsonEvent, AppError> {
    let chunk: NativeChatChunk = serde_json::from_str(line)?;
    if let Some(error) = chunk.error.filter(|s| !s.is_empty()) {
        return Ok(NdjsonEvent::Error(error));
    }
    let content = chunk.message.and_then(|m| m.content);
    if content.is_none() && !chunk.done && chunk.done_reason.is_none() {
        return Ok(NdjsonEvent::Ignore);
    }
    Ok(NdjsonEvent::Chunk {
        content,
        done: chunk.done,
        done_reason: chunk.done_reason,
    })
}

#[cfg(test)]
mod tests {
    use super::{NdjsonEvent, chat_url, parse_ndjson_line};

    #[test]
    fn builds_native_chat_url_from_ollama_base() {
        let url = chat_url("http://localhost:11434").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/chat");
    }

    #[test]
    fn builds_native_chat_url_stripping_v1_and_slash() {
        let url = chat_url("http://localhost:11434/v1/").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/chat");
    }

    #[test]
    fn builds_native_ps_url() {
        let url = super::native_url("http://localhost:11434/v1", "api/ps").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/ps");
    }

    #[test]
    fn matches_ollama_model_names_with_optional_latest_tag() {
        assert!(super::same_ollama_model("qwen3.5:4b", "qwen3.5:4b"));
        assert!(super::same_ollama_model("mistral", "mistral:latest"));
        assert!(super::same_ollama_model("mistral:latest", "mistral"));
        assert!(!super::same_ollama_model("qwen3.5:4b", "qwen2.5:3b"));
        assert!(!super::same_ollama_model("", "qwen3.5:4b"));
    }

    #[test]
    fn unloads_only_models_this_app_used_before() {
        let previously_used = vec!["qwen2.5:3b-instruct-q5_K_M".to_string()];
        assert!(super::should_unload_model(
            "qwen3.5:4b",
            "qwen2.5:3b-instruct-q5_K_M",
            &previously_used,
        ));
        assert!(!super::should_unload_model(
            "qwen3.5:4b",
            "qwen3.5:4b",
            &previously_used,
        ));
        assert!(!super::should_unload_model(
            "qwen3.5:4b",
            "gemma4:e4b",
            &previously_used,
        ));
    }

    #[test]
    fn parses_content_chunk() {
        let event = parse_ndjson_line(
            r#"{"message":{"role":"assistant","content":"<rewrite>Hi"},"done":false}"#,
        )
        .unwrap();
        assert_eq!(
            event,
            NdjsonEvent::Chunk {
                content: Some("<rewrite>Hi".to_string()),
                done: false,
                done_reason: None,
            }
        );
    }

    #[test]
    fn parses_done_length_chunk() {
        let event = parse_ndjson_line(
            r#"{"message":{"role":"assistant","content":""},"done":true,"done_reason":"length"}"#,
        )
        .unwrap();
        assert_eq!(
            event,
            NdjsonEvent::Chunk {
                content: Some(String::new()),
                done: true,
                done_reason: Some("length".to_string()),
            }
        );
    }

    #[test]
    fn parses_stream_error_field() {
        let event = parse_ndjson_line(r#"{"error":"model runner crashed"}"#).unwrap();
        assert_eq!(
            event,
            NdjsonEvent::Error("model runner crashed".to_string())
        );
    }
}
