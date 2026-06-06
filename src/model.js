import {
    DEFAULT_ENDPOINT,
    DEFAULT_PROVIDER,
    OPENAI_DEFAULT_ENDPOINT,
} from './defaults.js';
import { i18n } from './i18n.js';

export const REWRITE_STYLES = ['clarity', 'formal', 'friendly', 'shorter', 'grammar'];

export const Provider = {
    Ollama: 'Ollama',
    OpenAiCompatible: 'OpenAiCompatible',
};

export function providerAll() {
    return [Provider.Ollama, Provider.OpenAiCompatible];
}

export function providerAsKey(provider) {
    switch (provider) {
    case Provider.Ollama:
        return 'ollama';
    case Provider.OpenAiCompatible:
        return 'openai';
    default:
        return 'ollama';
    }
}

export function providerFromKey(key) {
    const found = providerAll().find(p => providerAsKey(p) === key);
    return found ?? Provider.Ollama;
}

export function providerLabel(provider) {
    switch (provider) {
    case Provider.Ollama:
        return i18n('Ollama (local)');
    case Provider.OpenAiCompatible:
        return i18n('OpenAI-compatible');
    default:
        return i18n('Ollama (local)');
    }
}

export function providerDefaultEndpoint(provider) {
    switch (provider) {
    case Provider.Ollama:
        return DEFAULT_ENDPOINT;
    case Provider.OpenAiCompatible:
        return OPENAI_DEFAULT_ENDPOINT;
    default:
        return DEFAULT_ENDPOINT;
    }
}

export function providerRequiresApiKey(provider) {
    return provider === Provider.OpenAiCompatible;
}

export function defaultProvider() {
    return providerFromKey(DEFAULT_PROVIDER);
}
