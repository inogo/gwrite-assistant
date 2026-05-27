use std::{fs, path::PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::{error::AppError, i18n::i18n};

const APP_QUALIFIER: &str = "com";
const APP_ORGANIZATION: &str = "isoshin";
const APP_NAME: &str = "gwrite-assistant";

fn default_temperature() -> f64 {
    0.2
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AppConfig {
    pub endpoint: String,
    pub model: String,
    pub default_rewrite_mode: String,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            endpoint: "http://localhost:11434".to_string(),
            model: "mistral:latest".to_string(),
            default_rewrite_mode: "clarity".to_string(),
            temperature: default_temperature(),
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

    pub fn validate(&self) -> Result<(), AppError> {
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

        if !(0.0..=2.0).contains(&self.temperature) {
            return Err(AppError::Validation(
                "Temperature must be between 0.0 and 2.0.".to_string(),
            ));
        }

        Ok(())
    }

    pub fn endpoint_warning(&self) -> Option<String> {
        if is_local_endpoint(&self.endpoint) {
            None
        } else {
            Some(i18n(
                "Heads up: this server is not on your computer. Your text will be sent over the network.",
            ))
        }
    }

    pub fn path() -> Result<PathBuf, AppError> {
        let dirs =
            ProjectDirs::from(APP_QUALIFIER, APP_ORGANIZATION, APP_NAME).ok_or_else(|| {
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
    fn accepts_valid_temperature() {
        let config = AppConfig {
            temperature: 0.2,
            ..AppConfig::default()
        };
        assert!(config.validate().is_ok());
    }

    #[test]
    fn rejects_temperature_out_of_range() {
        let config = AppConfig {
            temperature: 2.5,
            ..AppConfig::default()
        };
        assert!(config.validate().is_err());
    }
}
