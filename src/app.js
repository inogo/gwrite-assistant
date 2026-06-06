import Adw from 'gi://Adw?version=1';
import GLib from 'gi://GLib';

import { parseEnv, StartupMode } from './cli.js';
import { AppConfig } from './config.js';
import { APP_ID } from './defaults.js';
import { log } from './log.js';
import * as popup from './ui/popup.js';
import * as settings from './ui/settings.js';

export function run() {
    let startupMode;
    try {
        startupMode = parseEnv();
    } catch (err) {
        log.error(err.userMessage());
        return 1;
    }

    let config;
    try {
        config = AppConfig.load();
    } catch (err) {
        log.error(`Could not load config, falling back to defaults: ${err.userMessage()}`);
        config = AppConfig.default();
    }

    const app = new Adw.Application({
        application_id: APP_ID,
    });

    const sharedConfig = { value: config };

    app.connect('activate', () => {
        if (startupMode === StartupMode.RewriteSelection)
            popup.present(app, sharedConfig);
        else
            settings.present(app, sharedConfig);
    });

    return app.runAsync([]).then(() => 0).catch(() => 1);
}
