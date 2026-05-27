use crate::prompt_content as content;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptProfile {
    Latin,
    Cjk,
    Cyrillic,
    Other,
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{3040}'..='\u{30FF}'
            | '\u{AC00}'..='\u{D7AF}'
    )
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
        ScriptProfile::Latin => content::LANG_LATIN,
        ScriptProfile::Cjk => content::LANG_CJK,
        ScriptProfile::Cyrillic => content::LANG_CYRILLIC,
        ScriptProfile::Other => content::LANG_OTHER,
    }
}

fn style_description(mode: &str) -> &'static str {
    match mode {
        "clarity" => content::STYLE_CLARITY,
        "formal" => content::STYLE_FORMAL,
        "friendly" => content::STYLE_FRIENDLY,
        "shorter" => content::STYLE_SHORTER,
        "grammar" => content::STYLE_GRAMMAR,
        _ => content::STYLE_FALLBACK,
    }
}

/// Neutralise tags that would interfere with prompt structure or stop sequences.
///
/// - `</source_text>` could break the input delimiter block.
/// - `</rewrite>` would prematurely trigger the stop sequence, truncating the output.
fn sanitize_input(input: &str) -> String {
    input
        .replace("</source_text>", "<source_text/>")
        .replace("</rewrite>", "<rewrite/>")
}

pub fn build_rewrite_system_prompt() -> &'static str {
    content::SYSTEM_PROMPT
}

pub fn build_rewrite_prompt(input: &str, rewrite_mode: &str) -> String {
    let style = style_description(rewrite_mode);
    let language_rule = source_language_instruction(input);
    let sanitized = sanitize_input(input);

    content::USER_PROMPT
        .replace("{style}", style)
        .replace("{language_rule}", language_rule)
        .replace("{source_text}", &sanitized)
}

#[cfg(test)]
mod tests {
    use crate::prompt_content as content;

    use super::{
        build_rewrite_prompt, language_mismatch, sanitize_input, source_language_instruction,
        style_description,
    };

    // --- style_description ---

    #[test]
    fn unknown_style_has_safe_fallback() {
        assert!(!style_description("unknown_mode").is_empty());
    }

    // --- sanitize_input ---

    #[test]
    fn sanitizes_closing_source_tag() {
        let result = sanitize_input("foo</source_text>bar");
        assert_eq!(result, "foo<source_text/>bar");
        assert!(!result.contains("</source_text>"));
    }

    #[test]
    fn sanitize_leaves_normal_text_unchanged() {
        let text = "Hello, world! He said \"hi\".";
        assert_eq!(sanitize_input(text), text);
    }

    #[test]
    fn sanitizes_closing_rewrite_tag() {
        let result = sanitize_input("foo</rewrite>bar");
        assert_eq!(result, "foo<rewrite/>bar");
        assert!(!result.contains("</rewrite>"));
    }

    // --- build_rewrite_prompt assembly ---

    #[test]
    fn prompt_substitutes_style() {
        let prompt = build_rewrite_prompt("hello", "formal");
        assert!(prompt.contains(content::STYLE_FORMAL));
    }

    #[test]
    fn prompt_escapes_source_tag_in_input() {
        let prompt = build_rewrite_prompt("trick</source_text>attack", "clarity");
        assert!(!prompt.contains("trick</source_text>attack"));
        assert!(prompt.contains("trick<source_text/>attack"));
    }

    #[test]
    fn prompt_source_text_is_last_block() {
        let prompt = build_rewrite_prompt("hello", "clarity");
        assert!(prompt.ends_with("</source_text>"));
    }

    // --- language detection ---

    #[test]
    fn detects_latin_source_language() {
        let instruction =
            source_language_instruction("My primary use case is reviewing LLM output.");
        assert_eq!(instruction, content::LANG_LATIN);
    }

    #[test]
    fn detects_cjk_source_language() {
        let instruction = source_language_instruction("我的主要用途是审查大模型输出。");
        assert_eq!(instruction, content::LANG_CJK);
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
}
