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

const TARGET: &str = "gwrite_assistant::llm::ollama";

const REWRITE_OPEN: &str = "<rewrite>";
const REWRITE_CLOSE: &str = "</rewrite>";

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
struct OllamaOptions {
    temperature: f64,
    top_p: f64,
    top_k: u32,
    /// Caps response length. Computed from input size to prevent runaway generation.
    num_predict: u32,
    stop: Vec<&'static str>,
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

#[derive(Debug, Serialize)]
struct OllamaGenerateRequest<'a> {
    model: &'a str,
    system: &'static str,
    prompt: String,
    stream: bool,
    options: OllamaOptions,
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
        let url = Self::endpoint_url(&config.endpoint, "/api/generate")?;
        let payload = OllamaGenerateRequest {
            model: &config.model,
            system: build_rewrite_system_prompt(),
            prompt,
            stream: false,
            options: OllamaOptions {
                temperature: defaults::DEFAULT_TEMPERATURE,
                top_p: defaults::SAMPLING_TOP_P,
                top_k: defaults::SAMPLING_TOP_K,
                num_predict: compute_num_predict(input_len),
                stop: vec![REWRITE_CLOSE],
            },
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
    use super::OllamaClient;

    #[test]
    fn parses_rewrite_tags() {
        let result = OllamaClient::parse_rewrite("<rewrite>Hello there</rewrite>").unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn trims_whitespace_around_content() {
        let result = OllamaClient::parse_rewrite("<rewrite>\n  Hello there\n</rewrite>").unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn tolerates_preamble_before_tags() {
        let result = OllamaClient::parse_rewrite(
            "Here is the rewritten text: <rewrite>Hello there</rewrite>",
        )
        .unwrap();
        assert_eq!(result.text, "Hello there");
    }

    #[test]
    fn preserves_double_quotes_in_content() {
        let result = OllamaClient::parse_rewrite(r#"<rewrite>He said "hello"</rewrite>"#).unwrap();
        assert_eq!(result.text, r#"He said "hello""#);
    }

    #[test]
    fn preserves_backslashes_in_content() {
        let result = OllamaClient::parse_rewrite("<rewrite>path\\to\\file</rewrite>").unwrap();
        assert_eq!(result.text, "path\\to\\file");
    }

    #[test]
    fn preserves_newlines_in_content() {
        let result = OllamaClient::parse_rewrite("<rewrite>line one\nline two</rewrite>").unwrap();
        assert_eq!(result.text, "line one\nline two");
    }

    #[test]
    fn uses_last_closing_tag_for_content_with_stray_close() {
        // Content that contains </rewrite> — rfind picks the real outer boundary.
        let result =
            OllamaClient::parse_rewrite("<rewrite>explain </rewrite> syntax</rewrite>").unwrap();
        assert_eq!(result.text, "explain </rewrite> syntax");
    }

    #[test]
    fn rejects_empty_rewrite_content() {
        let err = OllamaClient::parse_rewrite("<rewrite>   </rewrite>").unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn handles_inverted_tags_appended_after_text() {
        // Model wrote text first, then appended </rewrite><rewrite> at the end.
        let result = OllamaClient::parse_rewrite(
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
        let result = OllamaClient::parse_rewrite("Rewritten text here.</rewrite>").unwrap();
        assert_eq!(result.text, "Rewritten text here.");
    }

    #[test]
    fn falls_back_to_raw_response_when_no_tags() {
        let result = OllamaClient::parse_rewrite(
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
        let err = OllamaClient::parse_rewrite("   ").unwrap_err();
        assert!(err.to_string().contains("incomplete response"));
    }

    #[test]
    fn extracts_content_when_only_open_tag_present() {
        // No closing tag — normal outcome when the stop sequence consumed </rewrite>.
        let result = OllamaClient::parse_rewrite("<rewrite>no closing tag").unwrap();
        assert_eq!(result.text, "no closing tag");
    }

    #[test]
    fn compute_num_predict_clamps_short_input() {
        use crate::defaults::{NUM_PREDICT_MAX, NUM_PREDICT_MIN};
        assert_eq!(super::compute_num_predict(0), NUM_PREDICT_MIN);
        assert_eq!(super::compute_num_predict(100), NUM_PREDICT_MIN);
        let _ = NUM_PREDICT_MAX;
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
    fn builds_generate_endpoint_url() {
        let url = OllamaClient::endpoint_url("http://localhost:11434", "/api/generate").unwrap();
        assert_eq!(url.as_str(), "http://localhost:11434/api/generate");
    }
}
