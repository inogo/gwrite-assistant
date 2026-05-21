pub mod ollama;

use crate::{config::AppConfig, error::AppError, model::RewriteResult};

pub trait RewriteService {
    fn rewrite(
        &self,
        input: &str,
        rewrite_mode: &str,
        config: &AppConfig,
    ) -> Result<RewriteResult, AppError>;
}
