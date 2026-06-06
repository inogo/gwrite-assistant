import { AppConfig, createTestSettings, isLocalEndpoint } from '../src/config.js';
import { DEFAULT_PROVIDER } from '../src/defaults.js';

describe('config', () => {
    it('accepts localhost endpoint', () => {
        expect(isLocalEndpoint('http://localhost:11434')).toBe(true);
        expect(isLocalEndpoint('http://127.0.0.1:11434')).toBe(true);
        expect(isLocalEndpoint('http://[::1]:11434')).toBe(true);
    });

    it('warns for non-localhost endpoint', () => {
        const config = new AppConfig({ endpoint: 'https://example.com' });
        expect(config.endpointWarning()).not.toBeNull();
    });

    it('rejects empty rewrite mode', () => {
        const config = new AppConfig({ defaultRewriteMode: '   ' });
        expect(() => config.validate()).toThrow();
    });

    it('default config uses ollama provider', () => {
        const config = AppConfig.default();
        expect(config.provider).toBe(DEFAULT_PROVIDER);
        expect(config.apiKey).toBe('');
    });

    it('loads settings with schema defaults', () => {
        const settings = createTestSettings();
        const config = AppConfig.load(settings);
        expect(config.provider).toBe('ollama');
        expect(config.apiKey).toBe('');
        expect(() => config.validate()).not.toThrow();
    });

    it('rejects unknown provider', () => {
        const config = new AppConfig({ provider: 'definitely-not-a-provider' });
        expect(() => config.validate()).toThrow();
    });

    it('accepts openai provider with api key', () => {
        const config = new AppConfig({
            provider: 'openai',
            endpoint: 'https://api.openai.com/v1',
            apiKey: 'sk-test',
        });
        expect(() => config.validate()).not.toThrow();
    });
});
