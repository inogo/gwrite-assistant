import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {
    DEFAULT_ENDPOINT,
    DEFAULT_MODEL,
    DEFAULT_PROVIDER,
    DEFAULT_REWRITE_MODE,
    APP_ID,
} from './defaults.js';
import { AppError } from './error.js';
import { i18n } from './i18n.js';
import { providerAll, providerAsKey, providerFromKey } from './model.js';

export function isLocalEndpoint(endpoint) {
    let url;
    try {
        url = GLib.Uri.parse(endpoint, GLib.UriFlags.NONE);
    } catch {
        return false;
    }

    const host = url.get_host();
    if (!host)
        return false;

    if (host === 'localhost')
        return true;

    if (host === '127.0.0.1' || host === '::1')
        return true;

    return false;
}

export class AppConfig {
    constructor({
        provider = DEFAULT_PROVIDER,
        endpoint = DEFAULT_ENDPOINT,
        apiKey = '',
        model = DEFAULT_MODEL,
        defaultRewriteMode = DEFAULT_REWRITE_MODE,
    } = {}) {
        this.provider = provider;
        this.endpoint = endpoint;
        this.apiKey = apiKey;
        this.model = model;
        this.defaultRewriteMode = defaultRewriteMode;
    }

    static default() {
        return new AppConfig();
    }

    static fromSettings(settings) {
        return new AppConfig({
            provider: settings.get_string('provider'),
            endpoint: settings.get_string('endpoint'),
            apiKey: settings.get_string('api-key'),
            model: settings.get_string('model'),
            defaultRewriteMode: settings.get_string('default-rewrite-mode'),
        });
    }

    applyToSettings(settings) {
        settings.set_string('provider', this.provider);
        settings.set_string('endpoint', this.endpoint);
        settings.set_string('api-key', this.apiKey);
        settings.set_string('model', this.model);
        settings.set_string('default-rewrite-mode', this.defaultRewriteMode);
    }

    static load(settings = null) {
        const gsettings = settings ?? new Gio.Settings({ schema_id: APP_ID });
        const config = AppConfig.fromSettings(gsettings);
        config.validate();
        return config;
    }

    save(settings = null) {
        this.validate();
        const gsettings = settings ?? new Gio.Settings({ schema_id: APP_ID });
        this.applyToSettings(gsettings);
        Gio.Settings.sync();
    }

    getProvider() {
        return providerFromKey(this.provider);
    }

    validate() {
        if (!providerAll().some(p => providerAsKey(p) === this.provider))
            throw AppError.validation(i18n('Unknown AI provider selected.'));

        let url;
        try {
            url = GLib.Uri.parse(this.endpoint, GLib.UriFlags.NONE);
        } catch (e) {
            throw AppError.validation(`Invalid address: ${e.message}`);
        }

        const scheme = url.get_scheme();
        if (scheme !== 'http' && scheme !== 'https')
            throw AppError.validation('Endpoint must use http or https.');

        if (this.model.trim().length === 0)
            throw AppError.validation('Model name cannot be empty.');

        if (this.defaultRewriteMode.trim().length === 0)
            throw AppError.validation('Default rewrite mode cannot be empty.');

        return true;
    }

    endpointWarning() {
        if (isLocalEndpoint(this.endpoint))
            return null;

        return i18n(
            'Heads up: your text will be sent to a remote server. Only use servers you trust.',
        );
    }
}

function settingsSchemaSource() {
    const schemaDir = GLib.getenv('GSETTINGS_SCHEMA_DIR');
    if (schemaDir) {
        return Gio.SettingsSchemaSource.new_from_directory(
            schemaDir,
            Gio.SettingsSchemaSource.get_default(),
            false,
        );
    }
    return Gio.SettingsSchemaSource.get_default();
}

/** Create an in-memory GSettings backend for tests. */
export function createTestSettings(values = {}) {
    const schema = settingsSchemaSource().lookup(APP_ID, true);
    if (!schema)
        throw new Error(`Schema ${APP_ID} not found. Run meson compile first.`);

    const backend = Gio.memory_settings_backend_new();
    const settings = new Gio.Settings({ backend, schema_id: APP_ID });

    const defaults = AppConfig.default();
    const merged = {
        provider: values.provider ?? defaults.provider,
        endpoint: values.endpoint ?? defaults.endpoint,
        'api-key': values.apiKey ?? defaults.apiKey,
        model: values.model ?? defaults.model,
        'default-rewrite-mode': values.defaultRewriteMode ?? defaults.defaultRewriteMode,
    };

    for (const [key, value] of Object.entries(merged))
        settings.set_string(key, value);

    return settings;
}
