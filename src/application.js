import { activationToken } from './activationToken.js';
import GObject from 'gi://GObject';
import Adw from 'gi://Adw?version=1';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';

function forwardActivationToken(builder) {
    const token = activationToken
        ?? GLib.getenv('XDG_ACTIVATION_TOKEN')
        ?? GLib.getenv('DESKTOP_STARTUP_ID');
    if (!token)
        return;

    for (const key of ['activation-token', 'desktop-startup-id']) {
        const safeToken = token.replace(/'/g, '');
        const entry = GLib.Variant.parse(
            null,
            '{\'' + key + '\': <\'' + safeToken + '\'>}',
            null,
            null,
        );
        for (let i = 0; i < entry.n_children(); i++)
            builder.add_value(entry.get_child_value(i));
    }
}

/** Adw.Application subclass that forwards Wayland activation tokens to the primary instance. */
export const GwriteApplication = GObject.registerClass(
    class GwriteApplication extends Adw.Application {
        vfunc_add_platform_data(builder) {
            super.vfunc_add_platform_data(builder);
            forwardActivationToken(builder);
        }
    },
);

export const APPLICATION_FLAGS = Gio.ApplicationFlags.HANDLES_COMMAND_LINE
    | Gio.ApplicationFlags.SEND_ENVIRONMENT;
