import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Soup from 'gi://Soup?version=3.0';

import {
    CONNECTION_TEST_TIMEOUT_SECS,
    DEFAULT_TEMPERATURE,
    NUM_PREDICT_MAX,
    NUM_PREDICT_MIN,
    REWRITE_TIMEOUT_SECS,
    SAMPLING_TOP_P,
} from '../defaults.js';
import { AppError } from '../error.js';
import { i18n } from '../i18n.js';
import { log } from '../log.js';
import {
    buildRewritePrompt,
    buildRewriteSystemPrompt,
    languageMismatch,
} from '../prompt.js';

Gio._promisify(Soup.Session.prototype, 'send_and_read_async', 'send_and_read_finish');

const REWRITE_OPEN = '<rewrite>';
const REWRITE_CLOSE = '</rewrite>';

// Client for any OpenAI-API-compatible server, including Ollama's built-in
// `/v1` endpoints. The configured provider only changes UI defaults; every
// request goes through the chat completions API here.

// Estimate a safe token budget for the rewrite output.
// Rule of thumb: chars/4 ≈ tokens; allow 2× the input token count plus a small
// buffer for the wrapping tag. Clamped to [NUM_PREDICT_MIN, NUM_PREDICT_MAX].
export function computeNumPredict(inputLen) {
    const tokens = Math.floor(inputLen / 4);
    const value = tokens * 2 + 64;
    return Math.max(NUM_PREDICT_MIN, Math.min(NUM_PREDICT_MAX, value));
}

// Build a full API URL from a configured base endpoint and an API suffix
// such as `chat/completions` or `models`. The base may or may not already
// include the `/v1` segment, so both `http://localhost:11434` (Ollama) and
// `https://api.openai.com/v1` (OpenAI) resolve to the same well-formed URL.
export function endpointUrl(baseUrl, suffix) {
    const trimmed = baseUrl.replace(/\/+$/, '');
    const withV1 = trimmed.endsWith('/v1') ? trimmed : `${trimmed}/v1`;
    const full = `${withV1}/${suffix}`;

    try {
        GLib.Uri.parse(full, GLib.UriFlags.NONE);
        return full;
    } catch (e) {
        throw AppError.validation(`Invalid address: ${e.message}`);
    }
}

export function extractModelIds(body) {
    let parsed;
    try {
        parsed = JSON.parse(body);
    } catch (e) {
        throw AppError.json(e.message);
    }

    const data = parsed.data ?? [];
    return data
        .map(entry => entry.id ?? '')
        .filter(id => id.length > 0);
}

export function extractContent(body) {
    let parsed;
    try {
        parsed = JSON.parse(body);
    } catch (e) {
        throw AppError.json(e.message);
    }

    const choices = parsed.choices ?? [];
    const choice = choices[0];
    if (!choice)
        throw AppError.validation(i18n('The AI returned an incomplete response. Please try again.'));

    // "length" means the model ran out of tokens before finishing. Surface a
    // clear message rather than silently treating null content as a parse error.
    if (choice.finish_reason === 'length') {
        throw AppError.validation(
            i18n('The model reached its token limit before finishing. Try shorter text or a model with a larger context window.'),
        );
    }

    const content = choice.message?.content;
    if (typeof content !== 'string' || content.trim().length === 0) {
        throw AppError.validation(
            i18n('The AI returned an incomplete response. Please try again.'),
        );
    }

    return content;
}

// Extract the rewritten text from a model response.
//
// Four extraction strategies are tried in order:
//
// 1. Normal: content between `<rewrite>` and `</rewrite>`. Uses lastIndexOf for
//    the closing tag so any stray `</rewrite>` inside the content resolves correctly.
// 2. Open-tag-only: only `<rewrite>` is present — the stop sequence consumed
//    `</rewrite>` before the model emitted it.
// 3. Inverted: the model wrote the text first and appended the tags afterwards.
// 4. Raw fallback: no tags at all — use the entire trimmed response.
export function parseRewrite(response) {
    const openPos = response.indexOf(REWRITE_OPEN);
    const closePos = response.lastIndexOf(REWRITE_CLOSE);

    // Normal case: <rewrite>…</rewrite>
    if (openPos !== -1 && closePos !== -1 && openPos + REWRITE_OPEN.length <= closePos) {
        const text = response.slice(openPos + REWRITE_OPEN.length, closePos).trim();
        if (text.length === 0) {
            throw AppError.validation(
                i18n('The AI returned an incomplete response. Please try again.'),
            );
        }
        return { text };
    }

    // Open-tag-only case: the stop sequence consumed </rewrite> so it is absent.
    if (openPos !== -1) {
        const text = response.slice(openPos + REWRITE_OPEN.length).trim();
        if (text.length > 0)
            return { text };
    }

    // Inverted case: text</rewrite><rewrite>
    const firstClose = response.indexOf(REWRITE_CLOSE);
    if (firstClose !== -1) {
        const text = response.slice(0, firstClose).trim();
        if (text.length > 0) {
            log.warn(
                'Model placed tags after the text instead of wrapping it; '
                + 'extracting content before </rewrite>',
            );
            return { text };
        }
    }

    // Raw fallback: no usable tags at all.
    const text = response.trim();
    if (text.length === 0) {
        throw AppError.validation(
            i18n('The AI returned an incomplete response. Please try again.'),
        );
    }

    log.warn('Model response had no <rewrite> tags; using raw response as fallback');
    return { text };
}

function apiKeyState(apiKey) {
    return apiKey.length === 0 ? 'none' : 'set';
}

// Read the response body. On 4xx/5xx, log up to 512 bytes of the body for
// debugging, then throw so the caller can show a generic user-facing error.
function decodeResponse(message, bytes) {
    const status = message.get_status();
    log.debug(`HTTP status: ${status}`);
    const body = new TextDecoder().decode(bytes.get_data());

    if (status >= 400) {
        // Truncate to avoid flooding the log with a large HTML error page.
        const snippet = [...body].slice(0, 512).join('');
        log.error(`HTTP ${status} — server response: ${snippet}`);
        throw AppError.http(`http status: ${status}`);
    }

    return body;
}

async function httpRequest(method, url, requestTimeoutSecs, {
    jsonBody = null,
    apiKey = '',
} = {}) {
    const session = new Soup.Session({
        timeout: requestTimeoutSecs,
    });

    const uri = GLib.Uri.parse(url, GLib.UriFlags.NONE);
    const message = Soup.Message.new_from_uri(method, uri);

    if (jsonBody !== null) {
        const bodyBytes = new GLib.Bytes(JSON.stringify(jsonBody));
        message.set_request_body_from_bytes('application/json', bodyBytes);
    }

    if (apiKey.length > 0)
        message.get_request_headers().append('Authorization', `Bearer ${apiKey}`);

    try {
        const bytes = await session.send_and_read_async(
            message,
            GLib.PRIORITY_DEFAULT,
            null,
        );
        return decodeResponse(message, bytes);
    } catch (e) {
        const detail = e.message ?? String(e);
        log.error(`HTTP request failed: ${detail}`);
        throw AppError.http(detail);
    }
}

export async function listModels(config) {
    const url = endpointUrl(config.endpoint, 'models');

    log.info(
        `Listing models — provider=${config.provider} url=${url} api_key=${apiKeyState(config.apiKey)}`,
    );

    let body;
    try {
        body = await httpRequest('GET', url, CONNECTION_TEST_TIMEOUT_SECS, {
            apiKey: config.apiKey,
        });
    } catch (e) {
        log.error(`Models request failed: ${e.message ?? e}`);
        throw e;
    }

    let ids;
    try {
        ids = extractModelIds(body);
    } catch (e) {
        log.error(`Failed to parse models response: ${e.message ?? e}\nRaw body: ${body}`);
        throw e;
    }

    log.info(`Listed ${ids.length} model(s)`);
    return ids;
}

export async function checkEndpoint(config) {
    const ids = await listModels(config);
    return ids.length;
}

async function generate(config, prompt, inputLen) {
    const url = endpointUrl(config.endpoint, 'chat/completions');
    const system = buildRewriteSystemPrompt();
    const payload = {
        model: config.model,
        messages: [
            { role: 'system', content: system },
            { role: 'user', content: prompt },
        ],
        temperature: DEFAULT_TEMPERATURE,
        top_p: SAMPLING_TOP_P,
        max_tokens: computeNumPredict(inputLen),
        stop: [REWRITE_CLOSE],
        stream: false,
    };

    log.debug(
        `POST ${url} — model=${config.model} api_key=${apiKeyState(config.apiKey)} prompt_chars=${prompt.length}`,
    );

    const body = await httpRequest('POST', url, REWRITE_TIMEOUT_SECS, {
        jsonBody: payload,
        apiKey: config.apiKey,
    });

    let content;
    try {
        content = extractContent(body);
    } catch (e) {
        log.error(
            `Failed to parse chat completions response: ${e.message ?? e}\nRaw body: ${body}`,
        );
        throw e;
    }

    log.debug(`Response received — response_chars=${content.length}`);
    return content;
}

export async function rewrite(input, rewriteMode, config) {
    log.debug(
        `Rewrite request — provider=${config.provider} model=${config.model} style=${rewriteMode} input_chars=${input.length}`,
    );

    const prompt = buildRewritePrompt(input, rewriteMode);
    const response = await generate(config, prompt, input.length);

    let result;
    try {
        result = parseRewrite(response);
    } catch (e) {
        log.warn(`Rewrite parsing failed: ${e.message ?? e}`);
        log.debug(`Failing response body:\n${response}`);
        throw e;
    }

    if (languageMismatch(input, result.text)) {
        log.warn('Rewrite changed the source language — check your model and prompt');
    } else {
        log.info('Parsed rewrite successfully');
    }

    return result;
}

export const OpenAiClient = {
    endpointUrl,
    computeNumPredict,
    extractModelIds,
    extractContent,
    parseRewrite,
    listModels,
    checkEndpoint,
    rewrite,
};
