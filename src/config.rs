use std::{fs, path::PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::{defaults, error::AppError, i18n::i18n, model::Provider};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct AppConfig {
    /// Provider key (see `Provider::as_key`). Defaults to Ollama for older config
    /// files written before provider support existed.
    #[serde(default = "default_provider")]
    pub provider: String,
    pub endpoint: String,
    /// API key for OpenAI-compatible providers. Empty for Ollama. Stored in plain text.
    #[serde(default)]
    pub api_key: String,
    pub model: String,
    pub default_rewrite_mode: String,
}

fn default_provider() -> String {
    defaults::DEFAULT_PROVIDER.to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider: defaults::DEFAULT_PROVIDER.to_string(),
            endpoint: defaults::DEFAULT_ENDPOINT.to_string(),
            api_key: String::new(),
            model: defaults::DEFAULT_MODEL.to_string(),
            default_rewrite_mode: defaults::DEFAULT_REWRITE_MODE.to_string(),
        }
    }
}

impl AppConfig {
    pub fn load() -> Result<Self, AppError> {
        let path = Self::path()?;

        if !path.exists() {
            return Ok(Self::default());
        }

        let contents = fs::read_to_string(path)?;
        let config = toml::from_str::<Self>(&contents)?;
        config.validate()?;
        Ok(config)
    }

    pub fn save(&self) -> Result<(), AppError> {
        self.validate()?;

        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let contents = toml::to_string_pretty(self)?;
        fs::write(path, contents)?;
        Ok(())
    }

    /// Resolve the configured provider key into a `Provider`, falling back to the
    /// default if the stored key is unknown.
    pub fn provider(&self) -> Provider {
        Provider::from_key(&self.provider)
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if Provider::all().iter().all(|p| p.as_key() != self.provider) {
            return Err(AppError::Validation(i18n("Unknown AI provider selected.")));
        }

        let url = Url::parse(&self.endpoint)?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(AppError::Validation(
                "Endpoint must use http or https.".to_string(),
            ));
        }

        if self.model.trim().is_empty() {
            return Err(AppError::Validation(
                "Model name cannot be empty.".to_string(),
            ));
        }

        if self.default_rewrite_mode.trim().is_empty() {
            return Err(AppError::Validation(
                "Default rewrite mode cannot be empty.".to_string(),
            ));
        }

        Ok(())
    }

    pub fn endpoint_warning(&self) -> Option<String> {
        if is_local_endpoint(&self.endpoint) {
            None
        } else {
            Some(i18n(
                "Heads up: your text will be sent to a remote server. Only use servers you trust.",
            ))
        }
    }

    pub fn path() -> Result<PathBuf, AppError> {
        let dirs = ProjectDirs::from(
            defaults::APP_QUALIFIER,
            defaults::APP_ORGANIZATION,
            defaults::APP_NAME,
        )
        .ok_or_else(|| {
            AppError::Config("Could not determine a configuration directory.".to_string())
        })?;

        Ok(dirs.config_dir().join("config.toml"))
    }
}

pub fn is_local_endpoint(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };

    match url.host() {
        Some(Host::Domain("localhost")) => true,
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, is_local_endpoint};

    #[test]
    fn accepts_localhost_endpoint() {
        assert!(is_local_endpoint("http://localhost:11434"));
        assert!(is_local_endpoint("http://127.0.0.1:11434"));
        assert!(is_local_endpoint("http://[::1]:11434"));
    }

    #[test]
    fn warns_for_non_localhost_endpoint() {
        let config = AppConfig {
            endpoint: "https://example.com".to_string(),
            ..AppConfig::default()
        };

        assert!(config.endpoint_warning().is_some());
    }

    #[test]
    fn rejects_empty_rewrite_mode() {
        let config = AppConfig {
            default_rewrite_mode: "   ".to_string(),
            ..AppConfig::default()
        };

        assert!(config.validate().is_err());
    }

    #[test]
    fn default_config_uses_ollama_provider() {
        assert_eq!(AppConfig::default().provider, "ollama");
        assert!(AppConfig::default().api_key.is_empty());
    }

    #[test]
    fn loads_legacy_config_without_provider_or_api_key() {
        // Config files written before provider support omit the new keys.
        let toml = r#"
endpoint = "http://localhost:11434"
model = "mistral:latest"
default_rewrite_mode = "clarity"
"#;
        let config: AppConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.provider, "ollama");
        assert!(config.api_key.is_empty());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn rejects_unknown_provider() {
        let config = AppConfig {
            provider: "definitely-not-a-provider".to_string(),
            ..AppConfig::default()
        };

        assert!(config.validate().is_err());
    }

    #[test]
    fn accepts_openai_provider_with_api_key() {
        let config = AppConfig {
            provider: "openai".to_string(),
            endpoint: "https://api.openai.com/v1".to_string(),
            api_key: "sk-test".to_string(),
            ..AppConfig::default()
        };

        assert!(config.validate().is_ok());
    }
}
