use serde::{Deserialize, Serialize};

pub const REWRITE_STYLES: &[&str] = &["clarity", "formal", "friendly", "shorter", "grammar"];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct RewriteResult {
    pub text: String,
}
