use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("Configuration problem: {0}")]
    Config(String),
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Clipboard(String),
    #[error("Could not reach the server: {0}")]
    Http(String),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Config file error: {0}")]
    TomlDecode(#[from] toml::de::Error),
    #[error("Config file error: {0}")]
    TomlEncode(#[from] toml::ser::Error),
    #[error("Invalid address: {0}")]
    Url(#[from] url::ParseError),
    #[error("Unexpected response format: {0}")]
    Json(#[from] serde_json::Error),
}

impl AppError {
    pub fn user_message(&self) -> String {
        self.to_string()
    }
}
