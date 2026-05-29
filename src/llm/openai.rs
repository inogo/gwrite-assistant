use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

use crate::{
    config::AppConfig,
    defaults,
    error::AppError,
    i18n::i18n,
    llm::RewriteService,
    model::RewriteResult,
    prompt::{build_rewrite_prompt, build_rewrite_system_prompt, language_mismatch},
};

const TARGET: &str = "gwrite_assistant::llm::openai";

const REWRITE_OPEN: &str = "<rewrite>";
const REWRITE_CLOSE: &str = "</rewrite>";

/// Client for any OpenAI-API-compatible server, including Ollama's built-in
/// `/v1` endpoints. The configured provider only changes UI defaults; every
/// request goes through the chat completions API here.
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
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    #[serde(default)]
    id: String,
}

/// Estimate a safe token budget for the rewrite output.
///
/// Rule of thumb: chars/4 ≈ tokens; allow 2× the input token count plus a small
/// buffer for the wrapping tag. Clamped to [NUM_PREDICT_MIN, NUM_PREDICT_MAX].
fn compute_num_predict(input_len: usize) -> u32 {
    let tokens = input_len / 4;
    (tokens * 2 + 64).clamp(
        defaults::NUM_PREDICT_MIN as usize,
        defaults::NUM_PREDICT_MAX as usize,
    ) as u32
}

/// Build an HTTP agent with connect and whole-request timeouts so a stalled or
/// unreachable server can never block the UI forever.
///
/// `http_status_as_error` is disabled so 4xx/5xx responses come back as a normal
/// `Response` whose body we can read and log before reporting the error to the user.
fn build_agent(request_timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(
            defaults::HTTP_CONNECT_TIMEOUT_SECS,
        )))
        .timeout_global(Some(request_timeout))
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

/// Read the response body and return it. If the HTTP status indicates an error
/// (4xx / 5xx), read up to 512 bytes of the body, log it for debugging, and
/// return an `AppError::Http` so the caller gets the status plus any context the
/// server sent (e.g. a rate-limit or auth error message).
fn read_response(mut response: ureq::http::Response<ureq::Body>) -> Result<String, AppError> {
    let status = response.status();
    let is_error = status.as_u16() >= 400;

    let body = response.body_mut().read_to_string().unwrap_or_default();

    if is_error {
        // Truncate to avoid flooding the log with a large HTML error page.
        let snippet = body.chars().take(512).collect::<String>();
        log::error!(
            target: TARGET,
            "HTTP {status} — server response: {snippet}",
        );
        return Err(AppError::Http(format!("http status: {status}")));
    }

    Ok(body)
}

/// Describe the API key for logs without ever revealing it.
fn api_key_state(api_key: &str) -> &'static str {
    if api_key.is_empty() { "none" } else { "set" }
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

    fn generate(config: &AppConfig, prompt: String, input_len: usize) -> Result<String, AppError> {
        let url = Self::endpoint_url(&config.endpoint, "chat/completions")?;
        let system = build_rewrite_system_prompt();
        let payload = ChatCompletionRequest {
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
            max_tokens: compute_num_predict(input_len),
            stop: vec![REWRITE_CLOSE],
            stream: false,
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
        let mut request = agent.post(url.as_str());
        if !config.api_key.is_empty() {
            request = request.header("Authorization", &format!("Bearer {}", config.api_key));
        }

        let response = request.send_json(json!(payload)).map_err(|err| {
            log::error!(target: TARGET, "HTTP request failed: {err}");
            AppError::Http(err.to_string())
        })?;

        log::debug!(target: TARGET, "Rewrite HTTP status: {}", response.status());

        let body = read_response(response)?;

        log::trace!(target: TARGET, "Raw API response body:\n{body}");

        let content = Self::extract_content(&body).map_err(|err| {
            // Log the raw body at error level so parse failures can be diagnosed
            // without needing to set RUST_LOG=trace.
            log::error!(
                target: TARGET,
                "Failed to parse chat completions response: {err}\nRaw body: {body}",
            );
            err
        })?;

        log::debug!(
            target: TARGET,
            "Response received — response_chars={}",
            content.len(),
        );

        Ok(content)
    }
}

impl RewriteService for OpenAiClient {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
    ) -> Result<RewriteResult, AppError> {
        log::debug!(
            target: TARGET,
            "Rewrite request — provider={} model={} style={} input_chars={}",
            config.provider,
            config.model,
            rewrite_mode,
            input.len(),
        );

        let prompt = build_rewrite_prompt(input, rewrite_mode);
        let response = Self::generate(config, prompt, input.len())?;
        let result = Self::parse_rewrite(&response);

        match &result {
            Ok(rewrite) => {
                if language_mismatch(input, &rewrite.text) {
                    log::warn!(
                        target: TARGET,
                        "Rewrite changed the source language — check your model and prompt"
                    );
                } else {
                    log::info!(target: TARGET, "Parsed rewrite successfully");
                }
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
    use super::OpenAiClient;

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
    fn compute_num_predict_clamps_short_input() {
        use crate::defaults::NUM_PREDICT_MIN;
        // Short and empty inputs both clamp to the floor.
        assert_eq!(super::compute_num_predict(0), NUM_PREDICT_MIN);
        assert_eq!(super::compute_num_predict(100), NUM_PREDICT_MIN);
    }

    #[test]
    fn compute_num_predict_scales_with_input() {
        use crate::defaults::{NUM_PREDICT_MAX, NUM_PREDICT_MIN};
        let mid = super::compute_num_predict(1000);
        assert!(
            mid > NUM_PREDICT_MIN && mid < NUM_PREDICT_MAX,
            "expected mid-range value, got {mid}"
        );
    }

    #[test]
    fn compute_num_predict_clamps_long_input() {
        use crate::defaults::NUM_PREDICT_MAX;
        assert_eq!(super::compute_num_predict(10_000), NUM_PREDICT_MAX);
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
    fn extracts_message_content_from_chat_response() {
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
}
