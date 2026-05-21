pub fn build_rewrite_prompt(input: &str, rewrite_mode: &str) -> String {
    format!(
        "You are a local writing assistant.\n\
Improve the text below while keeping the meaning.\n\
Rewrite style: {rewrite_mode}.\n\
Keep the rewritten text in the same language as the source text.\n\
Never translate or switch languages.\n\
\n\
Return a single JSON object with exactly this key:\n\
  \"text\": the rewritten text\n\
\n\
Example format:\n\
{{\"text\":\"...\"}}\n\
\n\
Do not wrap the object in an array or another object.\n\
Do not add markdown fences or any text outside the JSON object.\n\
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
    fn asks_for_single_json_object() {
        let prompt = build_rewrite_prompt("hello", "clarity");
        assert!(prompt.contains("Return a single JSON object"));
        assert!(prompt.contains("{\"text\":\"...\"}"));
    }

    #[test]
    fn includes_rewrite_mode() {
        let prompt = build_rewrite_prompt("hello", "formal");
        assert!(prompt.contains("Rewrite style: formal."));
    }

    #[test]
    fn preserves_source_language() {
        let prompt = build_rewrite_prompt("hello", "clarity");
        assert!(prompt.contains("same language as the source text"));
        assert!(prompt.contains("Never translate or switch languages."));
    }
}
