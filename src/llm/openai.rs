use std::{
    io::{BufRead, BufReader},
    time::Duration,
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
        CancelToken, RewriteService, StreamTagFilter, finish_rewrite,
        http::{api_key_state, build_agent, http_status_error, read_body_string},
    },
    model::RewriteResult,
    prompt::{build_rewrite_prompt, build_rewrite_system_prompt},
};

const TARGET: &str = "gwrite_assistant::llm::openai";

const REWRITE_OPEN: &str = "<rewrite>";
const REWRITE_CLOSE: &str = "</rewrite>";

/// Client for any OpenAI-API-compatible server, including Ollama's built-in
/// `/v1` endpoints. Used directly for the OpenAI-compatible provider, and as
/// the fallback when native Ollama `/api/chat` is not available.
#[derive(Default)]
pub struct OpenAiClient;

#[derive(Debug, Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    temperature: f64,
    top_p: f64,
    /// Caps response length. Computed from input size to prevent runaway generation.
    max_tokens: u32,
    stop: Vec<&'static str>,
    stream: bool,
    /// Disables chain-of-thought reasoning on thinking-capable models (e.g. Qwen 3.5,
    /// Gemma 4 on Ollama) so rewrites stay fast and don't exhaust `max_tokens`.
    /// Omitted on retry if a server or non-thinking model rejects the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    /// Why the model stopped generating. Common values: "stop", "length",
    /// "content_filter". Some providers (e.g. OpenRouter) send JSON null when unknown.
    finish_reason: Option<String>,
    message: ChatResponseMessage,
}

#[derive(Debug, Deserialize)]
struct ChatResponseMessage {
    /// Null when the model produced only reasoning tokens and no visible output
    /// (e.g. finish_reason "length" on a reasoning model that exhausted its budget).
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
}

#[derive(Debug, Deserialize)]
struct StreamChoice {
    finish_reason: Option<String>,
    #[serde(default)]
    delta: Option<StreamDelta>,
    /// Some servers echo a full `message` even on stream chunks.
    #[serde(default)]
    message: Option<ChatResponseMessage>,
}

#[derive(Debug, Deserialize)]
struct StreamDelta {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    #[serde(default)]
    id: String,
}

/// Returns true when a server rejected `reasoning_effort` with HTTP 400 — for
/// example Ollama returning `"<model> does not support thinking"` for a
/// non-thinking model, or OpenAI rejecting the field on `gpt-4o`.
fn is_reasoning_effort_rejected(status: u16, body: &str) -> bool {
    if status != 400 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("reasoning") || lower.contains("thinking")
}

/// Read a models-list response and return the body, or `AppError::Http` on 4xx/5xx.
fn read_response(mut response: ureq::http::Response<ureq::Body>) -> Result<String, AppError> {
    let status = response.status();
    let body = read_body_string(&mut response);
    if status.as_u16() >= 400 {
        return Err(http_status_error(TARGET, status, &body));
    }
    Ok(body)
}

impl OpenAiClient {
    /// Build a full API URL from a configured base endpoint and an API suffix
    /// such as `chat/completions` or `models`.
    ///
    /// The base may or may not already include the `/v1` segment, so both
    /// `http://localhost:11434` (Ollama) and `https://api.openai.com/v1` (OpenAI)
    /// resolve to the same well-formed URL.
    pub fn endpoint_url(base_url: &str, suffix: &str) -> Result<Url, AppError> {
        let trimmed = base_url.trim_end_matches('/');
        let with_v1 = if trimmed.ends_with("/v1") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/v1")
        };
        let full = format!("{with_v1}/{suffix}");
        Ok(Url::parse(&full)?)
    }

    /// Validate connection settings by listing the models the server exposes.
    /// Returns the number of available models.
    pub fn check_endpoint(config: &AppConfig) -> Result<usize, AppError> {
        Ok(Self::list_models(config)?.len())
    }

    /// Fetch the list of model ids the server exposes via `GET /v1/models`.
    pub fn list_models(config: &AppConfig) -> Result<Vec<String>, AppError> {
        let url = Self::endpoint_url(&config.endpoint, "models")?;

        log::info!(
            target: TARGET,
            "Listing models — provider={} url={} api_key={}",
            config.provider,
            url,
            api_key_state(&config.api_key),
        );

        let agent = build_agent(Duration::from_secs(defaults::CONNECTION_TEST_TIMEOUT_SECS));
        let mut request = agent.get(url.as_str());
        if !config.api_key.is_empty() {
            request = request.header("Authorization", &format!("Bearer {}", config.api_key));
        }

        let response = request.call().map_err(|err| {
            log::error!(target: TARGET, "Models request failed: {err}");
            AppError::Http(err.to_string())
        })?;

        log::debug!(target: TARGET, "Models HTTP status: {}", response.status());

        let body = read_response(response)?;

        let ids = Self::extract_model_ids(&body).map_err(|err| {
            log::error!(
                target: TARGET,
                "Failed to parse models response: {err}\nRaw body: {body}",
            );
            err
        })?;

        log::info!(target: TARGET, "Listed {} model(s)", ids.len());

        Ok(ids)
    }

    /// Extract the model ids from a `/v1/models` response body, skipping any entry
    /// without an id.
    pub fn extract_model_ids(body: &str) -> Result<Vec<String>, AppError> {
        let parsed: ModelsResponse = serde_json::from_str(body)?;
        Ok(parsed
            .data
            .into_iter()
            .map(|entry| entry.id)
            .filter(|id| !id.is_empty())
            .collect())
    }

    /// Extract the assistant message text from a chat completions response body.
    pub fn extract_content(body: &str) -> Result<String, AppError> {
        let parsed: ChatCompletionResponse = serde_json::from_str(body)?;

        let choice = parsed.choices.into_iter().next().ok_or_else(|| {
            AppError::Validation(i18n(
                "The AI returned an incomplete response. Please try again.",
            ))
        })?;

        // "length" means the model ran out of tokens before finishing. Surface a
        // clear message rather than silently treating null content as a parse error.
        if choice.finish_reason.as_deref() == Some("length") {
            return Err(AppError::Validation(i18n(
                "The model reached its token limit before finishing. Try shorter text or a model with a larger context window.",
            )));
        }

        choice
            .message
            .content
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                AppError::Validation(i18n(
                    "The AI returned an incomplete response. Please try again.",
                ))
            })
    }

    /// Extract the rewritten text from a model response.
    ///
    /// Four extraction strategies are tried in order:
    ///
    /// 1. **Normal**: content between `<rewrite>` and `</rewrite>`. Uses `rfind` for the
    ///    closing tag so any stray `</rewrite>` inside the content resolves correctly.
    ///
    /// 2. **Open-tag-only**: only `<rewrite>` is present — the stop sequence consumed
    ///    `</rewrite>` before the model emitted it. This is the expected path when stop
    ///    sequences are active. Content after the opening tag is returned directly.
    ///
    /// 3. **Inverted**: the model wrote the text first and appended the tags afterwards
    ///    (e.g. `text</rewrite><rewrite>`). Extract everything before the first `</rewrite>`.
    ///
    /// 4. **Raw fallback**: no tags at all — use the entire trimmed response.
    pub fn parse_rewrite(response: &str) -> Result<RewriteResult, AppError> {
        let open_pos = response.find(REWRITE_OPEN);
        let close_pos = response.rfind(REWRITE_CLOSE);

        // Normal case: <rewrite>…</rewrite>
        if let (Some(s), Some(e)) = (open_pos, close_pos)
            && s + REWRITE_OPEN.len() <= e
        {
            let text = response[s + REWRITE_OPEN.len()..e].trim().to_string();
            if text.is_empty() {
                return Err(AppError::Validation(i18n(
                    "The AI returned an incomplete response. Please try again.",
                )));
            }
            return Ok(RewriteResult { text });
        }

        // Open-tag-only case: the stop sequence consumed </rewrite> so it is absent.
        // This is the normal path when stop sequences are active.
        if let Some(s) = open_pos {
            let text = response[s + REWRITE_OPEN.len()..].trim().to_string();
            if !text.is_empty() {
                return Ok(RewriteResult { text });
            }
        }

        // Inverted case: text</rewrite><rewrite>
        // The closing tag appears before (or without) an opening tag — extract
        // everything that comes before the first </rewrite>.
        if let Some(e) = response.find(REWRITE_CLOSE) {
            let text = response[..e].trim().to_string();
            if !text.is_empty() {
                log::warn!(
                    target: TARGET,
                    "Model placed tags after the text instead of wrapping it; \
                extracting content before </rewrite>"
                );
                return Ok(RewriteResult { text });
            }
        }

        // Raw fallback: no usable tags at all.
        let text = response.trim().to_string();
        if text.is_empty() {
            return Err(AppError::Validation(i18n(
                "The AI returned an incomplete response. Please try again.",
            )));
        }

        log::warn!(
            target: TARGET,
            "Model response had no <rewrite> tags; using raw response as fallback"
        );
        Ok(RewriteResult { text })
    }

    fn generate(
        config: &AppConfig,
        prompt: String,
        input_len: usize,
        cancel: &CancelToken,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<String, AppError> {
        let url = Self::endpoint_url(&config.endpoint, "chat/completions")?;
        let system = build_rewrite_system_prompt();
        let mut thinking_disabled = true;
        let mut payload = ChatCompletionRequest {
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
            temperature: defaults::DEFAULT_TEMPERATURE,
            top_p: defaults::SAMPLING_TOP_P,
            max_tokens: defaults::compute_num_predict(input_len, thinking_disabled),
            stop: vec![REWRITE_CLOSE],
            stream: true,
            reasoning_effort: Some("none"),
        };

        log::debug!(
            target: TARGET,
            "POST {} — model={} api_key={} prompt_chars={}",
            url,
            payload.model,
            api_key_state(&config.api_key),
            prompt.len(),
        );
        log::trace!(target: TARGET, "Full prompt:\n{prompt}");

        let agent = build_agent(Duration::from_secs(defaults::REWRITE_TIMEOUT_SECS));

        loop {
            if cancel.is_cancelled() {
                return Err(AppError::Cancelled);
            }

            let mut request = agent.post(url.as_str());
            if !config.api_key.is_empty() {
                request = request.header("Authorization", &format!("Bearer {}", config.api_key));
            }

            let mut response = request.send_json(json!(&payload)).map_err(|err| {
                log::error!(target: TARGET, "HTTP request failed: {err}");
                AppError::Http(err.to_string())
            })?;

            let status = response.status();
            if status.as_u16() >= 400 {
                let body = read_body_string(&mut response);
                if payload.reasoning_effort.is_some()
                    && is_reasoning_effort_rejected(status.as_u16(), &body)
                {
                    log::debug!(
                        target: TARGET,
                        "Server rejected reasoning_effort for model={}; retrying without it",
                        payload.model,
                    );
                    payload.reasoning_effort = None;
                    thinking_disabled = false;
                    payload.max_tokens =
                        defaults::compute_num_predict(input_len, thinking_disabled);
                    continue;
                }
                return Err(http_status_error(TARGET, status, &body));
            }

            log::debug!(target: TARGET, "Rewrite HTTP status: {status}");

            let content_type = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();

            let content = if content_type.contains("text/event-stream")
                || content_type.contains("ndjson")
                || content_type.is_empty()
            {
                consume_sse(response, cancel, on_chunk)?
            } else {
                // Some servers ignore `stream: true` and return a single JSON body.
                let body = read_body_string(&mut response);
                log::trace!(target: TARGET, "Raw API response body:\n{body}");
                Self::extract_content(&body).map_err(|err| {
                    log::error!(
                        target: TARGET,
                        "Failed to parse chat completions response: {err}\nRaw body: {body}",
                    );
                    err
                })?
            };

            log::debug!(
                target: TARGET,
                "Response received — response_chars={}",
                content.len(),
            );

            return Ok(content);
        }
    }
}

fn consume_sse(
    response: ureq::http::Response<ureq::Body>,
    cancel: &CancelToken,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<String, AppError> {
    let reader = BufReader::new(response.into_body().into_reader());
    let mut filter = StreamTagFilter::new();
    let mut finish_reason_length = false;
    let mut saw_sse = false;
    let mut leftover_json = String::new();

    for line in reader.lines() {
        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }

        let line = line.map_err(|err| {
            log::error!(target: TARGET, "Failed to read SSE stream: {err}");
            AppError::Http(err.to_string())
        })?;

        match parse_sse_line(&line)? {
            SseEvent::Ignore => {
                // A server that ignored streaming may send one JSON object with no `data:` prefix.
                let trimmed = line.trim();
                if !saw_sse && trimmed.starts_with('{') {
                    leftover_json.push_str(trimmed);
                }
            }
            SseEvent::Done => {
                saw_sse = true;
                break;
            }
            SseEvent::Chunk {
                content,
                finish_reason,
            } => {
                saw_sse = true;
                if let Some(text) = content.filter(|s| !s.is_empty())
                    && let Some(display) = filter.push(&text)
                {
                    on_chunk(&display);
                }
                if finish_reason.as_deref() == Some("length") {
                    finish_reason_length = true;
                }
            }
        }
    }

    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    if !saw_sse && !leftover_json.is_empty() {
        return OpenAiClient::extract_content(&leftover_json);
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
pub enum SseEvent {
    Ignore,
    Done,
    Chunk {
        content: Option<String>,
        finish_reason: Option<String>,
    },
}

/// Parse one Server-Sent Events line from `/v1/chat/completions`.
pub fn parse_sse_line(line: &str) -> Result<SseEvent, AppError> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return Ok(SseEvent::Ignore);
    }
    let Some(data) = trimmed.strip_prefix("data:") else {
        return Ok(SseEvent::Ignore);
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Ok(SseEvent::Done);
    }

    let chunk: StreamChunk = serde_json::from_str(data)?;
    let Some(choice) = chunk.choices.into_iter().next() else {
        return Ok(SseEvent::Ignore);
    };
    let content = choice
        .delta
        .and_then(|d| d.content)
        .or_else(|| choice.message.and_then(|m| m.content));
    Ok(SseEvent::Chunk {
        content,
        finish_reason: choice.finish_reason,
    })
}

impl RewriteService for OpenAiClient {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
        cancel: &CancelToken,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<RewriteResult, AppError> {
        log::debug!(
            target: TARGET,
            "Rewrite request — provider={} model={} style={} input_chars={}",
            config.provider,
            config.model,
            rewrite_mode,
            input.len(),
        );

        if cancel.is_cancelled() {
            return Err(AppError::Cancelled);
        }

        let prompt = build_rewrite_prompt(input, rewrite_mode);
        let response = Self::generate(config, prompt, input.len(), cancel, on_chunk)?;
        finish_rewrite(TARGET, input, &response)
    }
}

#[cfg(test)]
mod tests {
    use super::{OpenAiClient, SseEvent, parse_sse_line};

    #[test]
    fn parses_rewrite_tags() {
        let result = OpenAiClient::parse_rewrite("<rewrite>Hello there</rewrite>").unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn trims_whitespace_around_content() {
        let result = OpenAiClient::parse_rewrite("<rewrite>\n  Hello there\n</rewrite>").unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn tolerates_preamble_before_tags() {
        let result = OpenAiClient::parse_rewrite(
            "Here is the rewritten text: <rewrite>Hello there</rewrite>",
        )
        .unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn preserves_double_quotes_in_content() {
        let result = OpenAiClient::parse_rewrite(r#"<rewrite>He said "hello"</rewrite>"#).unwrap();
        assert_eq!(result.text, r#"He said "hello""#);
    }

    #[test]
    fn preserves_backslashes_in_content() {
        let result = OpenAiClient::parse_rewrite("<rewrite>path\\to\\file</rewrite>").unwrap();
        assert_eq!(result.text, "path\\to\\file");
    }

    #[test]
    fn preserves_newlines_in_content() {
        let result = OpenAiClient::parse_rewrite("<rewrite>line one\nline two</rewrite>").unwrap();
        assert_eq!(result.text, "line one\nline two");
    }

    #[test]
    fn uses_last_closing_tag_for_content_with_stray_close() {
        // Content that contains </rewrite> — rfind picks the real outer boundary.
        let result =
            OpenAiClient::parse_rewrite("<rewrite>explain </rewrite> syntax</rewrite>").unwrap();
        assert_eq!(result.text, "explain </rewrite> syntax");
    }

    #[test]
    fn rejects_empty_rewrite_content() {
        let err = OpenAiClient::parse_rewrite("<rewrite>   </rewrite>").unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn handles_inverted_tags_appended_after_text() {
        // Model wrote text first, then appended </rewrite><rewrite> at the end.
        let result = OpenAiClient::parse_rewrite(
            "The app warns when the configured endpoint is not localhost.</rewrite><rewrite>",
        )
        .unwrap();
        assert_eq!(
            result.text,
            "The app warns when the configured endpoint is not localhost."
        );
    }

    #[test]
    fn handles_close_tag_only() {
        // Model emitted text followed by just a closing tag.
        let result = OpenAiClient::parse_rewrite("Rewritten text here.</rewrite>").unwrap();
        assert_eq!(result.text, "Rewritten text here.");
    }

    #[test]
    fn falls_back_to_raw_response_when_no_tags() {
        let result = OpenAiClient::parse_rewrite(
            "One thing to note is that AI is a fantastic tool for work.",
        )
        .unwrap();
        assert_eq!(
            result.text,
            "One thing to note is that AI is a fantastic tool for work."
        );
    }

    #[test]
    fn rejects_empty_raw_response() {
        let err = OpenAiClient::parse_rewrite("   ").unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn extracts_content_when_only_open_tag_present() {
        // No closing tag — normal outcome when the stop sequence consumed </rewrite>.
        let result = OpenAiClient::parse_rewrite("<rewrite>no closing tag").unwrap();
        assert_eq!(result.text, "no closing tag");
    }

    #[test]
    fn builds_chat_url_for_ollama_base_without_v1() {
        let url = OpenAiClient::endpoint_url("http://localhost:11434", "chat/completions").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/v1/chat/completions");
    }

    #[test]
    fn builds_chat_url_for_openai_base_with_v1() {
        let url =
            OpenAiClient::endpoint_url("https://api.openai.com/v1", "chat/completions").unwrap();
        assert_eq!(url.as_str(), "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn builds_models_url_tolerating_trailing_slash() {
        let url = OpenAiClient::endpoint_url("http://localhost:11434/", "models").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/v1/models");
    }

    #[test]
    fn extracts_content_from_chat_response() {
        let body = r#"{
            "choices": [
                { "finish_reason": "stop", "message": { "role": "assistant", "content": "<rewrite>Hi there" } }
            ]
        }"#;
        let content = OpenAiClient::extract_content(body).unwrap();
        assert_eq!(content, "<rewrite>Hi there");
    }

    #[test]
    fn rejects_chat_response_without_choices() {
        let body = r#"{ "choices": [] }"#;
        let err = OpenAiClient::extract_content(body).unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn rejects_null_content_with_finish_reason_length() {
        // Reasoning models (e.g. o4-mini) return null content when the token
        // budget runs out before generating visible output.
        let body = r#"{
            "choices": [
                { "finish_reason": "length", "message": { "content": null } }
            ]
        }"#;
        let err = OpenAiClient::extract_content(body).unwrap_err();
        assert!(err.to_string().contains("token limit"));
    }

    #[test]
    fn handles_null_content_without_length_finish_reason() {
        let body = r#"{
            "choices": [
                { "finish_reason": "stop", "message": { "content": null } }
            ]
        }"#;
        let err = OpenAiClient::extract_content(body).unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn handles_missing_finish_reason() {
        // Some providers omit finish_reason; should not be treated as "length".
        let body = r#"{
            "choices": [
                { "message": { "content": "<rewrite>Hello" } }
            ]
        }"#;
        let content = OpenAiClient::extract_content(body).unwrap();
        assert_eq!(content, "<rewrite>Hello");
    }

    #[test]
    fn handles_null_finish_reason_from_openrouter() {
        // OpenRouter / some backends send finish_reason: null with valid content.
        let body = r#"{
            "choices": [{
                "finish_reason": null,
                "message": {
                    "content": "<rewrite>Developer docs cover authentication."
                }
            }]
        }"#;
        let content = OpenAiClient::extract_content(body).unwrap();
        assert_eq!(content, "<rewrite>Developer docs cover authentication.");
    }

    #[test]
    fn extracts_model_ids_from_models_response() {
        let body = r#"{
            "object": "list",
            "data": [
                { "id": "mistral:latest", "object": "model" },
                { "id": "llama3:8b", "object": "model" }
            ]
        }"#;
        let ids = OpenAiClient::extract_model_ids(body).unwrap();
        assert_eq!(ids, vec!["mistral:latest", "llama3:8b"]);
    }

    #[test]
    fn returns_empty_list_for_no_models() {
        let ids = OpenAiClient::extract_model_ids(r#"{ "data": [] }"#).unwrap();
        assert!(ids.is_empty());
    }

    #[test]
    fn skips_model_entries_without_id() {
        let body = r#"{
            "data": [
                { "id": "kept" },
                { "object": "model" },
                { "id": "" }
            ]
        }"#;
        let ids = OpenAiClient::extract_model_ids(body).unwrap();
        assert_eq!(ids, vec!["kept"]);
    }

    #[test]
    fn serializes_reasoning_effort_when_present_and_omits_when_none() {
        use serde_json::json;

        let mut payload = super::ChatCompletionRequest {
            model: "qwen3.5:4b",
            messages: vec![super::ChatMessage {
                role: "user",
                content: "hi",
            }],
            temperature: 0.2,
            top_p: 0.9,
            max_tokens: 256,
            stop: vec!["</rewrite>"],
            stream: true,
            reasoning_effort: Some("none"),
        };

        let with_effort = json!(payload);
        assert_eq!(with_effort["reasoning_effort"], "none");
        assert_eq!(with_effort["stream"], true);

        payload.reasoning_effort = None;
        let without_effort = json!(payload);
        assert!(without_effort.get("reasoning_effort").is_none());
    }

    #[test]
    fn detects_ollama_and_openai_reasoning_effort_rejections() {
        assert!(super::is_reasoning_effort_rejected(
            400,
            r#"{"error":{"message":"\"qwen2.5:3b\" does not support thinking"}}"#,
        ));
        assert!(super::is_reasoning_effort_rejected(
            400,
            r#"{"error":{"message":"Unrecognized request argument supplied: reasoning_effort"}}"#,
        ));
        assert!(super::is_reasoning_effort_rejected(
            400,
            r#"{"error":{"message":"Unsupported value: 'reasoning_effort' does not support 'none'"}}"#,
        ));
    }

    #[test]
    fn does_not_treat_unrelated_errors_as_reasoning_rejection() {
        assert!(!super::is_reasoning_effort_rejected(
            400,
            r#"{"error":{"message":"model 'missing:latest' not found"}}"#,
        ));
        assert!(!super::is_reasoning_effort_rejected(
            401,
            r#"{"error":{"message":"reasoning_effort"}}"#,
        ));
        assert!(!super::is_reasoning_effort_rejected(
            500,
            r#"{"error":{"message":"thinking failed"}}"#,
        ));
    }

    #[test]
    fn parses_sse_content_delta() {
        let event = parse_sse_line(
            r#"data: {"choices":[{"delta":{"content":"<rewrite>Hi"},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(
            event,
            SseEvent::Chunk {
                content: Some("<rewrite>Hi".to_string()),
                finish_reason: None,
            }
        );
    }

    #[test]
    fn parses_sse_done_and_ignores_comments() {
        assert_eq!(parse_sse_line("data: [DONE]").unwrap(), SseEvent::Done);
        assert_eq!(parse_sse_line(": keep-alive").unwrap(), SseEvent::Ignore);
        assert_eq!(parse_sse_line("").unwrap(), SseEvent::Ignore);
    }

    #[test]
    fn parses_sse_length_finish_reason() {
        let event = parse_sse_line(
            r#"data: {"choices":[{"delta":{"content":""},"finish_reason":"length"}]}"#,
        )
        .unwrap();
        assert_eq!(
            event,
            SseEvent::Chunk {
                content: Some(String::new()),
                finish_reason: Some("length".to_string()),
            }
        );
    }
}
