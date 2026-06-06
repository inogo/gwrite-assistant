import { NUM_PREDICT_MAX, NUM_PREDICT_MIN } from '../src/defaults.js';
import { OpenAiClient, computeNumPredict } from '../src/llm/openai.js';

describe('openai', () => {
    it('parses rewrite tags', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>Hello there</rewrite>');
        expect(result.text).toBe('Hello there');
    });

    it('trims whitespace around content', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>\n  Hello there\n</rewrite>');
        expect(result.text).toBe('Hello there');
    });

    it('tolerates preamble before tags', () => {
        const result = OpenAiClient.parseRewrite('Here is the rewritten text: <rewrite>Hello there</rewrite>');
        expect(result.text).toBe('Hello there');
    });

    it('preserves double quotes in content', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>He said "hello"</rewrite>');
        expect(result.text).toBe('He said "hello"');
    });

    it('preserves backslashes in content', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>path\\to\\file</rewrite>');
        expect(result.text).toBe('path\\to\\file');
    });

    it('preserves newlines in content', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>line one\nline two</rewrite>');
        expect(result.text).toBe('line one\nline two');
    });

    it('uses last closing tag for content with stray close', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>explain </rewrite> syntax</rewrite>');
        expect(result.text).toBe('explain </rewrite> syntax');
    });

    it('rejects empty rewrite content', () => {
        expect(() => OpenAiClient.parseRewrite('<rewrite>   </rewrite>')).toThrowError(/incomplete response/);
    });

    it('handles inverted tags appended after text', () => {
        const result = OpenAiClient.parseRewrite(
            'The app warns when the configured endpoint is not localhost.</rewrite><rewrite>',
        );
        expect(result.text).toBe('The app warns when the configured endpoint is not localhost.');
    });

    it('handles close tag only', () => {
        const result = OpenAiClient.parseRewrite('Rewritten text here.</rewrite>');
        expect(result.text).toBe('Rewritten text here.');
    });

    it('falls back to raw response when no tags', () => {
        const result = OpenAiClient.parseRewrite(
            'One thing to note is that AI is a fantastic tool for work.',
        );
        expect(result.text).toBe('One thing to note is that AI is a fantastic tool for work.');
    });

    it('rejects empty raw response', () => {
        expect(() => OpenAiClient.parseRewrite('   ')).toThrowError(/incomplete response/);
    });

    it('extracts content when only open tag present', () => {
        const result = OpenAiClient.parseRewrite('<rewrite>no closing tag');
        expect(result.text).toBe('no closing tag');
    });

    it('compute num predict clamps short input', () => {
        expect(computeNumPredict(0)).toBe(NUM_PREDICT_MIN);
        expect(computeNumPredict(100)).toBe(NUM_PREDICT_MIN);
    });

    it('compute num predict scales with input', () => {
        const mid = computeNumPredict(1000);
        expect(mid).toBeGreaterThan(NUM_PREDICT_MIN);
        expect(mid).toBeLessThan(NUM_PREDICT_MAX);
    });

    it('compute num predict clamps long input', () => {
        expect(computeNumPredict(10000)).toBe(NUM_PREDICT_MAX);
    });

    it('builds chat url for ollama base without v1', () => {
        const url = OpenAiClient.endpointUrl('http://localhost:11434', 'chat/completions');
        expect(url).toBe('http://localhost:11434/v1/chat/completions');
    });

    it('builds chat url for openai base with v1', () => {
        const url = OpenAiClient.endpointUrl('https://api.openai.com/v1', 'chat/completions');
        expect(url).toBe('https://api.openai.com/v1/chat/completions');
    });

    it('builds models url tolerating trailing slash', () => {
        const url = OpenAiClient.endpointUrl('http://localhost:11434/', 'models');
        expect(url).toBe('http://localhost:11434/v1/models');
    });

    it('extracts message content from chat response', () => {
        const body = `{
            "choices": [
                { "finish_reason": "stop", "message": { "role": "assistant", "content": "<rewrite>Hi there" } }
            ]
        }`;
        const content = OpenAiClient.extractContent(body);
        expect(content).toBe('<rewrite>Hi there');
    });

    it('rejects chat response without choices', () => {
        const body = '{ "choices": [] }';
        expect(() => OpenAiClient.extractContent(body)).toThrowError(/incomplete response/);
    });

    it('rejects null content with finish reason length', () => {
        const body = `{
            "choices": [
                { "finish_reason": "length", "message": { "content": null } }
            ]
        }`;
        expect(() => OpenAiClient.extractContent(body)).toThrowError(/token limit/);
    });

    it('handles null content without length finish reason', () => {
        const body = `{
            "choices": [
                { "finish_reason": "stop", "message": { "content": null } }
            ]
        }`;
        expect(() => OpenAiClient.extractContent(body)).toThrowError(/incomplete response/);
    });

    it('handles missing finish reason', () => {
        const body = `{
            "choices": [
                { "message": { "content": "<rewrite>Hello" } }
            ]
        }`;
        const content = OpenAiClient.extractContent(body);
        expect(content).toBe('<rewrite>Hello');
    });

    it('handles null finish reason from openrouter', () => {
        const body = `{
            "choices": [{
                "finish_reason": null,
                "message": {
                    "content": "<rewrite>Developer docs cover authentication."
                }
            }]
        }`;
        const content = OpenAiClient.extractContent(body);
        expect(content).toBe('<rewrite>Developer docs cover authentication.');
    });

    it('extracts model ids from models response', () => {
        const body = `{
            "object": "list",
            "data": [
                { "id": "mistral:latest", "object": "model" },
                { "id": "llama3:8b", "object": "model" }
            ]
        }`;
        const ids = OpenAiClient.extractModelIds(body);
        expect(ids).toEqual(['mistral:latest', 'llama3:8b']);
    });

    it('returns empty list for no models', () => {
        const ids = OpenAiClient.extractModelIds('{ "data": [] }');
        expect(ids).toEqual([]);
    });

    it('skips model entries without id', () => {
        const body = `{
            "data": [
                { "id": "kept" },
                { "object": "model" },
                { "id": "" }
            ]
        }`;
        const ids = OpenAiClient.extractModelIds(body);
        expect(ids).toEqual(['kept']);
    });
});
