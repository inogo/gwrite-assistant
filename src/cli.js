import { AppError } from './error.js';

export const StartupMode = {
    Settings: 'Settings',
    RewriteSelection: 'RewriteSelection',
};

export function parseArgs(args) {
    let mode = StartupMode.Settings;

    for (const arg of args) {
        switch (arg) {
        case '--rewrite-selection':
            mode = StartupMode.RewriteSelection;
            break;
        case '--help':
        case '-h':
            throw AppError.message('Usage: gwrite-assistant [--rewrite-selection]');
        default:
            throw AppError.message(`Unknown argument: ${arg}`);
        }
    }

    return mode;
}

export function parseEnv(argv = null) {
    const args = argv ?? ARGV.slice(1);
    return parseArgs(args);
}
