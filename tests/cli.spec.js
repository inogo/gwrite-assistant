import { parseArgs, StartupMode } from '../src/cli.js';

describe('cli', () => {
    it('parses default settings mode', () => {
        expect(parseArgs([])).toBe(StartupMode.Settings);
    });

    it('parses rewrite flag', () => {
        expect(parseArgs(['--rewrite-selection'])).toBe(StartupMode.RewriteSelection);
    });

    it('rejects unknown flags', () => {
        expect(() => parseArgs(['--wat'])).toThrowError(/Unknown argument/);
    });
});
