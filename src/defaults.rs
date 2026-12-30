/// Application identity — must match the GApplication ID registered with the desktop.
pub const APP_ID: &str = "io.github.inogo.GwriteAssistant";
pub const APP_QUALIFIER: &str = "io.github";
pub const APP_ORGANIZATION: &str = "inogo";
pub const APP_NAME: &str = "GwriteAssistant";

/// Package version from `Cargo.toml`. Shown in the settings header and `--version`.
/// Bump it with `make bump NEW_VERSION=x.y.z`; do not hardcode the number elsewhere.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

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
/// short inputs when thinking could not be disabled.
pub const NUM_PREDICT_MIN: u32 = 512;
/// Lower floor used when thinking is explicitly disabled (`think: false` or
/// `reasoning_effort: "none"`). Caps worst-case wait time on a laptop if a
/// small model forgets `</rewrite>` and rambles.
pub const NUM_PREDICT_MIN_NO_THINK: u32 = 256;
pub const NUM_PREDICT_MAX: u32 = 2048;

/// Default context window requested on Ollama's native `/api/chat` endpoint.
/// Caps KV-cache memory on laptops; raised only when the prompt plus output
/// budget would not fit.
pub const OLLAMA_NUM_CTX_MIN: u32 = 4096;
/// Extra tokens reserved in `num_ctx` beyond the estimated prompt and output.
pub const OLLAMA_NUM_CTX_HEADROOM: u32 = 256;
/// `num_ctx` is raised in steps of this size once the 4096 floor is exceeded.
pub const OLLAMA_NUM_CTX_STEP: u32 = 1024;

/// Estimate a safe token budget for the rewrite output.
///
/// Rule of thumb: chars/4 ≈ tokens; allow 2× the input token count plus a small
/// buffer for the wrapping tag. Clamped to `[floor, NUM_PREDICT_MAX]`.
pub fn compute_num_predict(input_len: usize, thinking_disabled: bool) -> u32 {
    let floor = if thinking_disabled {
        NUM_PREDICT_MIN_NO_THINK
    } else {
        NUM_PREDICT_MIN
    };
    let tokens = input_len / 4;
    (tokens * 2 + 64).clamp(floor as usize, NUM_PREDICT_MAX as usize) as u32
}

/// Choose `num_ctx` for a native Ollama rewrite request.
///
/// Stays at [`OLLAMA_NUM_CTX_MIN`] for normal paragraphs. If the estimated
/// prompt tokens plus `num_predict` plus headroom exceed that floor, round up
/// to the next [`OLLAMA_NUM_CTX_STEP`].
pub fn compute_num_ctx(prompt_chars: usize, num_predict: u32) -> u32 {
    let prompt_tokens = (prompt_chars / 4) as u32;
    let needed = prompt_tokens
        .saturating_add(num_predict)
        .saturating_add(OLLAMA_NUM_CTX_HEADROOM);
    if needed <= OLLAMA_NUM_CTX_MIN {
        return OLLAMA_NUM_CTX_MIN;
    }
    needed.div_ceil(OLLAMA_NUM_CTX_STEP) * OLLAMA_NUM_CTX_STEP
}

#[cfg(test)]
mod tests {
    use super::{
        NUM_PREDICT_MAX, NUM_PREDICT_MIN, NUM_PREDICT_MIN_NO_THINK, OLLAMA_NUM_CTX_MIN,
        compute_num_ctx, compute_num_predict,
    };

    #[test]
    fn compute_num_predict_uses_no_think_floor_for_short_input() {
        assert_eq!(compute_num_predict(0, true), NUM_PREDICT_MIN_NO_THINK);
        assert_eq!(compute_num_predict(100, true), NUM_PREDICT_MIN_NO_THINK);
    }

    #[test]
    fn compute_num_predict_uses_think_floor_when_thinking_may_run() {
        assert_eq!(compute_num_predict(0, false), NUM_PREDICT_MIN);
        assert_eq!(compute_num_predict(100, false), NUM_PREDICT_MIN);
    }

    #[test]
    fn compute_num_predict_scales_with_input() {
        let mid = compute_num_predict(1000, true);
        assert!(
            mid > NUM_PREDICT_MIN_NO_THINK && mid < NUM_PREDICT_MAX,
            "expected mid-range value, got {mid}"
        );
    }

    #[test]
    fn compute_num_predict_clamps_long_input() {
        assert_eq!(compute_num_predict(10_000, true), NUM_PREDICT_MAX);
        assert_eq!(compute_num_predict(10_000, false), NUM_PREDICT_MAX);
    }

    #[test]
    fn compute_num_ctx_stays_at_floor_for_short_prompts() {
        assert_eq!(
            compute_num_ctx(200, NUM_PREDICT_MIN_NO_THINK),
            OLLAMA_NUM_CTX_MIN
        );
        assert_eq!(compute_num_ctx(2000, 512), OLLAMA_NUM_CTX_MIN);
    }

    #[test]
    fn version_comes_from_cargo_package() {
        assert_eq!(super::VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!super::VERSION.is_empty());
    }

    #[test]
    fn compute_num_ctx_scales_up_in_1024_steps() {
        // 20_000 chars ≈ 5000 tokens + 2048 predict + 256 headroom = 7304 → 8192
        let ctx = compute_num_ctx(20_000, NUM_PREDICT_MAX);
        assert_eq!(ctx, 8192);
        assert!(ctx > OLLAMA_NUM_CTX_MIN);
    }
}
