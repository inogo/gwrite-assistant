const SYSTEM_PROMPT: &str = "You are a local writing assistant that rewrites text.\n\
\n\
Hard rules:\n\
1. NEVER translate. The output MUST use exactly the same language as the input.\n\
2. Style words such as formal, clarity, or grammar describe tone only. They are NOT instructions to switch language.\n\
3. Return only one JSON object: {\"text\":\"...\"}\n\
4. Do not wrap JSON in markdown fences or add extra keys.\n\
5. Do not invent facts that are not in the source text.";

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{3040}'..='\u{30FF}'
            | '\u{AC00}'..='\u{D7AF}'
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptProfile {
    Latin,
    Cjk,
    Cyrillic,
    Other,
}

fn script_profile(text: &str) -> ScriptProfile {
    let mut latin = 0u32;
    let mut cjk = 0u32;
    let mut cyrillic = 0u32;

    for ch in text.chars() {
        if ch.is_ascii_alphabetic() {
            latin += 1;
        } else if is_cjk(ch) {
            cjk += 1;
        } else if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            cyrillic += 1;
        }
    }

    if latin >= cjk && latin >= cyrillic && latin > 0 {
        ScriptProfile::Latin
    } else if cjk > latin && cjk >= cyrillic && cjk > 0 {
        ScriptProfile::Cjk
    } else if cyrillic > latin && cyrillic > cjk && cyrillic > 0 {
        ScriptProfile::Cyrillic
    } else {
        ScriptProfile::Other
    }
}

pub fn language_mismatch(source: &str, output: &str) -> bool {
    let source = script_profile(source);
    let output = script_profile(output);

    if source == ScriptProfile::Other || output == ScriptProfile::Other {
        return false;
    }

    source != output
}

fn source_language_instruction(input: &str) -> &'static str {
    match script_profile(input) {
        ScriptProfile::Latin => {
            "The source text uses a Latin-alphabet language (for example English). \
The rewrite MUST stay in that same language. Do not translate."
        }
        ScriptProfile::Cjk => {
            "The source text uses a CJK script. \
The rewrite MUST stay in that same language. Do not translate."
        }
        ScriptProfile::Cyrillic => {
            "The source text uses Cyrillic script. \
The rewrite MUST stay in that same language. Do not translate."
        }
        ScriptProfile::Other => {
            "The rewrite MUST use exactly the same language as the source text. \
Do not translate."
        }
    }
}

pub fn build_rewrite_system_prompt() -> &'static str {
    SYSTEM_PROMPT
}

pub fn build_rewrite_prompt(input: &str, rewrite_mode: &str) -> String {
    let language_rule = source_language_instruction(input);

    format!(
        "Improve the text below while keeping the meaning.\n\
Rewrite style: {rewrite_mode}.\n\
{language_rule}\n\
\n\
Return a single JSON object with exactly this key:\n\
  \"text\": the rewritten text\n\
\n\
Example format:\n\
{{\"text\":\"...\"}}\n\
\n\
Do not wrap the object in an array or another object.\n\
Do not add markdown fences or any text outside the JSON object.\n\
\n\
Text:\n\
\"\"\"\n\
{input}\n\
\"\"\"\n\
\n\
Reminder: keep the rewrite in the same language as the text above. Never translate."
    )
}

pub fn build_rewrite_retry_prompt(input: &str, rewrite_mode: &str) -> String {
    let language_rule = source_language_instruction(input);

    format!(
        "Your previous rewrite changed the language, which is forbidden.\n\
Try again.\n\
Rewrite style: {rewrite_mode}.\n\
{language_rule}\n\
\n\
Return a single JSON object: {{\"text\":\"...\"}}\n\
\n\
Text:\n\
\"\"\"\n\
{input}\n\
\"\"\"\n\
\n\
Reminder: keep the rewrite in the same language as the text above. Never translate."
    )
}

#[cfg(test)]
mod tests {
    use super::{
        build_rewrite_prompt, build_rewrite_system_prompt, language_mismatch,
        source_language_instruction,
    };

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
        assert!(prompt.contains("Latin-alphabet language"));
        assert!(prompt.contains("Never translate"));
        assert!(prompt.contains("Reminder: keep the rewrite in the same language"));
    }

    #[test]
    fn detects_latin_source_language() {
        let instruction =
            source_language_instruction("My primary use case is reviewing LLM output.");
        assert!(instruction.contains("Latin-alphabet"));
    }

    #[test]
    fn detects_cjk_source_language() {
        let instruction = source_language_instruction("我的主要用途是审查大模型输出。");
        assert!(instruction.contains("CJK script"));
    }

    #[test]
    fn detects_english_to_chinese_mismatch() {
        let source = "My primary use case is reviewing LLM output.";
        let output = "我的主要用例是逐轮审查大语言模型的输出。";
        assert!(language_mismatch(source, output));
    }

    #[test]
    fn allows_same_language_rewrite() {
        let source = "My primary use case is reviewing LLM output.";
        let output = "My main use case is reviewing LLM output turn by turn.";
        assert!(!language_mismatch(source, output));
    }

    #[test]
    fn system_prompt_forbids_translation() {
        let prompt = build_rewrite_system_prompt();
        assert!(prompt.contains("NEVER translate"));
        assert!(prompt.contains("formal"));
    }
}
