/// Application identity — must match the GApplication ID registered with the desktop.
pub const APP_ID: &str = "io.github.inogo.GwriteAssistant";
pub const APP_QUALIFIER: &str = "io.github";
pub const APP_ORGANIZATION: &str = "inogo";
pub const APP_NAME: &str = "GwriteAssistant";

/// Default provider key. Must match a `Provider` variant key in `model.rs`.
pub const DEFAULT_PROVIDER: &str = "ollama";

/// Default values written to a new config file and shown in the settings UI.
/// `DEFAULT_ENDPOINT` is the Ollama default; `OPENAI_DEFAULT_ENDPOINT` is the base
/// URL used when the OpenAI-compatible provider is selected.
pub const DEFAULT_ENDPOINT: &str = "http://localhost:11434";
pub const OPENAI_DEFAULT_ENDPOINT: &str = "https://api.openai.com/v1";
pub const DEFAULT_MODEL: &str = "mistral:latest";
pub const DEFAULT_REWRITE_MODE: &str = "clarity";

/// Inference temperature. Lower values produce more deterministic rewrites.
/// Valid range: 0.0–2.0 (enforced by AppConfig::validate).
pub const DEFAULT_TEMPERATURE: f64 = 0.2;

/// Nucleus sampling cutoff. Keeps only the tokens whose cumulative probability
/// reaches this threshold, limiting vocabulary to the most likely choices.
pub const SAMPLING_TOP_P: f64 = 0.9;

/// HTTP timeouts in seconds. Without these, a stalled or unreachable server would make a
/// request hang indefinitely (e.g. the connection test never finishing).
pub const HTTP_CONNECT_TIMEOUT_SECS: u64 = 10;
/// Whole-request budget for the connection test. Short, since it only lists models.
pub const CONNECTION_TEST_TIMEOUT_SECS: u64 = 20;
/// Whole-request budget for a rewrite. Generous, because generation can be slow.
pub const REWRITE_TIMEOUT_SECS: u64 = 120;

/// Token budget for the rewrite output (lower and upper clamp for num_predict).
/// The actual value is computed per-request from input length; these are the
/// absolute floor and ceiling.
///
/// The minimum is intentionally generous: reasoning models (e.g. o4-mini) consume
/// tokens for an internal chain-of-thought before producing output. A floor of 128
/// was too small — all budget could be spent on reasoning with nothing left for the
/// actual rewrite. 512 gives a reasonable budget for both reasoning and output on
/// short inputs.
pub const NUM_PREDICT_MIN: u32 = 512;
pub const NUM_PREDICT_MAX: u32 = 2048;
