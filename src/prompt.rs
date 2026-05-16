pub fn build_rewrite_prompt(input: &str, rewrite_mode: &str, variant_count: u8) -> String {
    format!(
        "You are a local writing assistant.\n\
Improve the text below while keeping the meaning.\n\
Preferred rewrite mode: {rewrite_mode}.\n\
\n\
Return a JSON array of exactly {variant_count} objects.\n\
The output must start with [ and end with ].\n\
Each object must have exactly these keys:\n\
  \"style\": one-word style descriptor\n\
  \"text\":  the rewritten text\n\
\n\
Example format (2 items shown):\n\
[{{\"style\":\"clarity\",\"text\":\"...\"}},\n\
 {{\"style\":\"concise\",\"text\":\"...\"}}]\n\
\n\
Do not wrap the array in an object.\n\
Do not add markdown fences or any text outside the array.\n\
Do not add facts that are not already in the text.\n\
\n\
Text:\n\
\"\"\"\n\
{input}\n\
\"\"\""
    )
}

#[cfg(test)]
mod tests {
    use super::build_rewrite_prompt;

    #[test]
    fn includes_requested_variant_count() {
        let prompt = build_rewrite_prompt("hello", "clarity", 4);
        assert!(prompt.contains("JSON array of exactly 4 objects"));
    }

    #[test]
    fn includes_rewrite_mode() {
        let prompt = build_rewrite_prompt("hello", "formal", 3);
        assert!(prompt.contains("Preferred rewrite mode: formal."));
    }
}
