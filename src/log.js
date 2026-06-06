import GLib from 'gi://GLib';

const LEVELS = {
    error: 0,
    warn: 1,
    info: 2,
    debug: 3,
};

let maxLevel = LEVELS.info;

function parseLevel(raw) {
    const value = raw.trim().toLowerCase();
    if (!value)
        return LEVELS.info;

    // Accept values like "debug", "info", "warn", or "error".
    if (value.includes('debug') || value.includes('trace'))
        return LEVELS.debug;
    if (value.includes('info'))
        return LEVELS.info;
    if (value.includes('warn'))
        return LEVELS.warn;
    if (value.includes('error'))
        return LEVELS.error;

    return LEVELS.info;
}

/** Initialize logging. Call once at startup (see main.js). */
export function initLogging() {
    const env = GLib.getenv('GWRITE_LOG') ?? 'info';
    maxLevel = parseLevel(env);
}

function shouldLog(level) {
    return LEVELS[level] <= maxLevel;
}

export const log = {
    error(...args) {
        console.error(...args);
    },

    warn(...args) {
        if (shouldLog('warn'))
            console.warn(...args);
    },

    info(...args) {
        if (shouldLog('info'))
            console.log(...args);
    },

    debug(...args) {
        if (shouldLog('debug'))
            console.log(...args);
    },
};
