use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct RewriteVariant {
    pub style: String,
    pub text: String,
}

impl RewriteVariant {
    pub fn preview(&self) -> String {
        const LIMIT: usize = 180;

        if self.text.chars().count() <= LIMIT {
            return self.text.clone();
        }

        let mut preview = self.text.chars().take(LIMIT).collect::<String>();
        preview.push_str("...");
        preview
    }
}
