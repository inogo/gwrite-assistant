import Gdk from 'gi://Gdk';
import GLib from 'gi://GLib';

import { AppError } from '../error.js';
import { i18n } from '../i18n.js';
import { log } from '../log.js';

// Errors that mean "no usable plain text here" rather than a hard failure.
// On Wayland the primary selection often exists but only as HTML or another
// non-text MIME type — GDK then reports "No compatible transfer format found".
// Treat these as empty so we can fall back to the regular clipboard.
export function isRecoverableClipboardError(message) {
    const lower = message.toLowerCase();
    return lower.includes('empty clipboard')
        || lower.includes('no compatible transfer format')
        || lower.includes('no suitable transfer format');
}

function readClipboardTextAsync(clipboard) {
    return new Promise((resolve, reject) => {
        clipboard.read_text_async(null, (_clip, res) => {
            try {
                const text = clipboard.read_text_finish(res);
                resolve(text);
            } catch (e) {
                reject(e);
            }
        });
    });
}

async function readClipboardText(clipboard) {
    try {
        const maybeText = await readClipboardTextAsync(clipboard);
        if (maybeText === null || maybeText.length === 0)
            return null;
        return maybeText;
    } catch (e) {
        const message = e.message ?? String(e);
        if (isRecoverableClipboardError(message)) {
            log.debug(`No plain-text available (${message}), treating as empty`);
            return null;
        }

        log.warn(`Clipboard read failed: ${message}`);
        throw AppError.clipboard(message);
    }
}

export async function readSelectedText() {
    const display = Gdk.Display.get_default();
    if (!display)
        throw AppError.clipboard('No display is available.');

    log.debug('Trying primary selection');
    const primaryText = await readClipboardText(display.get_primary_clipboard());
    if (primaryText !== null) {
        log.info(`Got text from primary selection (${primaryText.length} chars)`);
        return primaryText;
    }

    log.debug('Primary selection empty, trying clipboard');
    const clipboardText = await readClipboardText(display.get_clipboard());
    if (clipboardText !== null) {
        log.info(`Got text from clipboard (${clipboardText.length} chars)`);
        return clipboardText;
    }

    log.warn('Both primary selection and clipboard were empty');
    throw AppError.clipboard(
        i18n('No text found. Select some text or copy it first, then try again.'),
    );
}

export function writeText(text) {
    const display = Gdk.Display.get_default();
    if (!display)
        throw AppError.clipboard('No display is available.');

    const clipboard = display.get_clipboard();
    const bytes = new GLib.Bytes(text);
    const content = Gdk.ContentProvider.new_for_bytes('text/plain;charset=utf-8', bytes);
    clipboard.set_content(content);
}
