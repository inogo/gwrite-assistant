/// Application identity — must match the GApplication ID registered with the desktop.
pub const APP_ID: &str = "io.github.inogo.GwriteAssistant";
pub const APP_QUALIFIER: &str = "io.github";
pub const APP_ORGANIZATION: &str = "inogo";
pub const APP_NAME: &str = "GwriteAssistant";

/// Default values written to a new config file and shown in the settings UI.
pub const DEFAULT_ENDPOINT: &str = "http://localhost:11434";
pub const DEFAULT_MODEL: &str = "mistral:latest";
pub const DEFAULT_REWRITE_MODE: &str = "clarity";

/// Inference temperature. Lower values produce more deterministic rewrites.
/// Valid range: 0.0–2.0 (enforced by AppConfig::validate).
pub const DEFAULT_TEMPERATURE: f64 = 0.2;

/// Nucleus sampling cutoff. Keeps only the tokens whose cumulative probability
/// reaches this threshold, limiting vocabulary to the most likely choices.
pub const SAMPLING_TOP_P: f64 = 0.9;

/// Top-k sampling cutoff. Candidates beyond the k most likely tokens are discarded
/// before nucleus sampling is applied.
pub const SAMPLING_TOP_K: u32 = 40;

/// Token budget for the rewrite output (lower and upper clamp for num_predict).
/// The actual value is computed per-request from input length; these are the
/// absolute floor and ceiling.
pub const NUM_PREDICT_MIN: u32 = 128;
pub const NUM_PREDICT_MAX: u32 = 1024;
