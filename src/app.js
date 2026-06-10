import Gio from 'gi://Gio';

import { APPLICATION_FLAGS, GwriteApplication } from './application.js';
import { parseArgs, StartupMode } from './cli.js';
import { AppConfig } from './config.js';
import { APP_ID } from './defaults.js';
import { log } from './log.js';
import * as popup from './ui/popup.js';
import * as settings from './ui/settings.js';

export function run() {
    let config;
    try {
        config = AppConfig.load();
    } catch (err) {
        log.error(`Could not load config, falling back to defaults: ${err.userMessage()}`);
        config = AppConfig.default();
    }

    const app = new GwriteApplication({
        application_id: APP_ID,
        flags: APPLICATION_FLAGS,
    });

    const sharedConfig = { value: config };

    app.connect('command-line', (_app, commandLine) => {
        let mode;
        try {
            mode = parseArgs(commandLine.get_arguments().slice(1));
        } catch (err) {
            commandLine.print_literal(`${err.userMessage()}\n`);
            commandLine.set_exit_status(1);
            return 1;
        }

        if (mode === StartupMode.RewriteSelection)
            popup.presentOrReload(app, sharedConfig, commandLine);
        else
            settings.present(app, sharedConfig);

        commandLine.set_exit_status(0);
        return 0;
    });

    return app.runAsync(ARGV).then(() => 0).catch(() => 1);
}
