use serde::{Deserialize, Serialize};

use crate::{defaults, i18n::i18n};

pub const REWRITE_STYLES: &[&str] = &["clarity", "formal", "friendly", "shorter", "grammar"];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct RewriteResult {
    pub text: String,
}

/// A backend the app can talk to for rewrite requests.
///
/// The variant changes user-facing defaults (endpoint, whether an API key is
/// needed) and which rewrite transport is preferred. Ollama tries native
/// `/api/chat` first; the OpenAI-compatible provider uses `/v1/chat/completions`.
/// A future `llama.cpp` backend would be added as another variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    /// Local Ollama server. No API key. Native `/api/chat` is preferred for rewrites.
    Ollama,
    /// Any other OpenAI-API-compatible server (OpenAI, OpenRouter, vLLM, …).
    OpenAiCompatible,
}

impl Provider {
    /// All providers, in the order they appear in the settings dropdown.
    pub fn all() -> &'static [Provider] {
        &[Provider::Ollama, Provider::OpenAiCompatible]
    }

    /// Stable string written to the config file. Never translate this.
    pub fn as_key(self) -> &'static str {
        match self {
            Provider::Ollama => "ollama",
            Provider::OpenAiCompatible => "openai",
        }
    }

    /// Parse a config key back into a provider, falling back to the default.
    pub fn from_key(key: &str) -> Provider {
        Provider::all()
            .iter()
            .copied()
            .find(|p| p.as_key() == key)
            .unwrap_or(Provider::Ollama)
    }

    /// Localized name shown in the provider dropdown.
    pub fn label(self) -> String {
        match self {
            Provider::Ollama => i18n("Ollama (local)"),
            Provider::OpenAiCompatible => i18n("OpenAI-compatible"),
        }
    }

    /// Endpoint prefilled when this provider is first selected.
    pub fn default_endpoint(self) -> &'static str {
        match self {
            Provider::Ollama => defaults::DEFAULT_ENDPOINT,
            Provider::OpenAiCompatible => defaults::OPENAI_DEFAULT_ENDPOINT,
        }
    }

    /// Whether the settings UI should show an API key field for this provider.
    pub fn requires_api_key(self) -> bool {
        match self {
            Provider::Ollama => false,
            Provider::OpenAiCompatible => true,
        }
    }
}

impl Default for Provider {
    fn default() -> Self {
        Provider::from_key(defaults::DEFAULT_PROVIDER)
    }
}
