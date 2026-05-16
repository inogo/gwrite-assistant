use std::{fs, path::PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::error::AppError;

const APP_QUALIFIER: &str = "com";
const APP_ORGANIZATION: &str = "isoshin";
const APP_NAME: &str = "gwrite-assistant";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct AppConfig {
    pub endpoint: String,
    pub model: String,
    pub variant_count: u8,
    pub default_rewrite_mode: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            endpoint: "http://localhost:11434".to_string(),
            model: "mistral:latest".to_string(),
            variant_count: 4,
            default_rewrite_mode: "clarity".to_string(),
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

        if !(1..=5).contains(&self.variant_count) {
            return Err(AppError::Validation(
                "Variant count must be between 1 and 5.".to_string(),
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
            Some(
                "Heads up: this server is not on your computer. Your text will be sent over the network."
                    .to_string(),
            )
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
    fn rejects_invalid_variant_count() {
        let config = AppConfig {
            variant_count: 6,
            ..AppConfig::default()
        };

        assert!(config.validate().is_err());
    }
}
