import * as content from './promptContent.js';

const ScriptProfile = {
    Latin: 'Latin',
    Cjk: 'Cjk',
    Cyrillic: 'Cyrillic',
    Other: 'Other',
};

function isCjk(ch) {
    const code = ch.codePointAt(0);
    return (
        (code >= 0x4E00 && code <= 0x9FFF)
        || (code >= 0x3400 && code <= 0x4DBF)
        || (code >= 0x3040 && code <= 0x30FF)
        || (code >= 0xAC00 && code <= 0xD7AF)
    );
}

function scriptProfile(text) {
    let latin = 0;
    let cjk = 0;
    let cyrillic = 0;

    for (const ch of text) {
        if (/[A-Za-z]/.test(ch)) {
            latin += 1;
        } else if (isCjk(ch)) {
            cjk += 1;
        } else if (ch >= '\u0400' && ch <= '\u04FF') {
            cyrillic += 1;
        }
    }

    if (latin >= cjk && latin >= cyrillic && latin > 0)
        return ScriptProfile.Latin;
    if (cjk > latin && cjk >= cyrillic && cjk > 0)
        return ScriptProfile.Cjk;
    if (cyrillic > latin && cyrillic > cjk && cyrillic > 0)
        return ScriptProfile.Cyrillic;
    return ScriptProfile.Other;
}

export function languageMismatch(source, output) {
    const sourceProfile = scriptProfile(source);
    const outputProfile = scriptProfile(output);

    if (sourceProfile === ScriptProfile.Other || outputProfile === ScriptProfile.Other)
        return false;

    return sourceProfile !== outputProfile;
}

export function sourceLanguageInstruction(input) {
    switch (scriptProfile(input)) {
    case ScriptProfile.Latin:
        return content.LANG_LATIN;
    case ScriptProfile.Cjk:
        return content.LANG_CJK;
    case ScriptProfile.Cyrillic:
        return content.LANG_CYRILLIC;
    default:
        return content.LANG_OTHER;
    }
}

export function styleDescription(mode) {
    switch (mode) {
    case 'clarity':
        return content.STYLE_CLARITY;
    case 'formal':
        return content.STYLE_FORMAL;
    case 'friendly':
        return content.STYLE_FRIENDLY;
    case 'shorter':
        return content.STYLE_SHORTER;
    case 'grammar':
        return content.STYLE_GRAMMAR;
    default:
        return content.STYLE_FALLBACK;
    }
}

export function sanitizeInput(input) {
    return input
        .replaceAll('</source_text>', '<source_text/>')
        .replaceAll('</rewrite>', '<rewrite/>');
}

export function buildRewriteSystemPrompt() {
    return content.SYSTEM_PROMPT;
}

export function buildRewritePrompt(input, rewriteMode) {
    const style = styleDescription(rewriteMode);
    const languageRule = sourceLanguageInstruction(input);
    const sanitized = sanitizeInput(input);

    return content.USER_PROMPT
        .replace('{style}', style)
        .replace('{language_rule}', languageRule)
        .replace('{source_text}', sanitized);
}
