import GLib from 'gi://GLib';

// Capture before GTK/Adw init — they read and unset XDG_ACTIVATION_TOKEN on startup.
export const activationToken = GLib.getenv('XDG_ACTIVATION_TOKEN')
    ?? GLib.getenv('DESKTOP_STARTUP_ID')
    ?? null;
