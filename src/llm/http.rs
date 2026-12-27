use std::time::Duration;

use crate::{defaults, error::AppError};

/// Build an HTTP agent with connect and whole-request timeouts so a stalled or
/// unreachable server can never block the UI forever.
///
/// `http_status_as_error` is disabled so 4xx/5xx responses come back as a normal
/// `Response` whose body we can read and log before reporting the error to the user.
pub fn build_agent(request_timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(
            defaults::HTTP_CONNECT_TIMEOUT_SECS,
        )))
        .timeout_global(Some(request_timeout))
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

/// Describe the API key for logs without ever revealing it.
pub fn api_key_state(api_key: &str) -> &'static str {
    if api_key.is_empty() { "none" } else { "set" }
}

/// Log a 4xx/5xx body snippet and return `AppError::Http`.
pub fn http_status_error(target: &str, status: ureq::http::StatusCode, body: &str) -> AppError {
    let snippet = body.chars().take(512).collect::<String>();
    log::error!(target: target, "HTTP {status} — server response: {snippet}");
    AppError::Http(format!("http status: {status}"))
}

/// Read a response body as text. Used for error payloads and non-streaming replies.
pub fn read_body_string(response: &mut ureq::http::Response<ureq::Body>) -> String {
    response.body_mut().read_to_string().unwrap_or_default()
}
