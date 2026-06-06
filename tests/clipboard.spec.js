import { isRecoverableClipboardError } from '../src/services/clipboard.js';

describe('clipboard', () => {
    it('detects empty clipboard error message', () => {
        expect(isRecoverableClipboardError('Cannot read from empty clipboard')).toBe(true);
    });

    it('detects no compatible transfer format', () => {
        expect(isRecoverableClipboardError('No compatible transfer format found')).toBe(true);
    });

    it('detects no suitable transfer format', () => {
        expect(isRecoverableClipboardError('No suitable transfer format found on clipboard')).toBe(true);
    });

    it('ignores other clipboard errors', () => {
        expect(isRecoverableClipboardError('Clipboard access denied')).toBe(false);
    });
});
