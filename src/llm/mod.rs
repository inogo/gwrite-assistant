pub mod ollama;

use crate::{config::AppConfig, error::AppError, model::RewriteVariant};

pub trait RewriteService {
    fn rewrite(&self, input: &str, config: &AppConfig) -> Result<Vec<RewriteVariant>, AppError>;
}
