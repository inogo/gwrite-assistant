import Adw from 'gi://Adw?version=1';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk?version=4.0';

import { OpenAiClient } from '../llm/openai.js';
import { REWRITE_STYLES } from '../model.js';
import { i18n } from '../i18n.js';
import { log } from '../log.js';
import * as clipboard from '../services/clipboard.js';
import * as settings from './settings.js';

let rewriteWindow = null;
let rewriteController = null;

function tokenFromEnvironVariant(environVariant) {
    if (!environVariant)
        return null;

    let variant = environVariant;
    if (variant.get_type_string() === 'v')
        variant = variant.get_variant();

    const type = variant.get_type_string();
    let entries;
    if (type === 'as')
        entries = variant.get_strv();
    else if (type === 'aay')
        entries = variant.get_bytestring_array();
    else
        entries = variant.recursiveUnpack?.() ?? [];

    if (!Array.isArray(entries))
        return null;

    for (const entry of entries) {
        if (typeof entry !== 'string')
            continue;
        for (const prefix of ['XDG_ACTIVATION_TOKEN=', 'DESKTOP_STARTUP_ID=']) {
            if (entry.startsWith(prefix))
                return entry.slice(prefix.length);
        }
    }

    return null;
}

function startupIdFromCommandLine(commandLine) {
    if (!commandLine)
        return null;

    const platformData = commandLine.get_platform_data();
    if (platformData != null) {
        for (const key of ['activation-token', 'desktop-startup-id']) {
            const variant = platformData.lookup_value(key, null);
            if (variant != null) {
                const value = variant.unpack();
                if (typeof value === 'string' && value.length > 0)
                    return value;
            }
        }

        const fromEnviron = tokenFromEnvironVariant(
            platformData.lookup_value('environ', null),
        );
        if (fromEnviron)
            return fromEnviron;
    }

    for (const key of ['XDG_ACTIVATION_TOKEN', 'DESKTOP_STARTUP_ID']) {
        const value = commandLine.getenv(key);
        if (value)
            return value;
    }

    return null;
}

function presentWithActivation(window, commandLine, onPresented = null) {
    const startupId = startupIdFromCommandLine(commandLine);
    const remote = commandLine?.get_is_remote() ?? false;
    if (startupId) {
        log.debug(`Window activation: token=yes, remote=${remote}`);
    } else {
        const platformData = commandLine?.get_platform_data?.();
        const keys = platformData
            ? Object.keys(platformData.recursiveUnpack()).join(', ')
            : '(null)';
        const environVar = platformData?.lookup_value('environ', null);
        log.debug(
            `Window activation: token=no, remote=${remote}, platform_data keys=${keys}, `
            + `environ_type=${environVar?.get_type_string?.() ?? 'missing'}`,
        );
    }

    if (startupId)
        window.set_startup_id(startupId);
    window.present();
    onPresented?.();
}

function textViewContent(view) {
    const buffer = view.get_buffer();
    const [start, end] = [buffer.get_start_iter(), buffer.get_end_iter()];
    return buffer.get_text(start, end, false);
}

function setTextViewContent(view, text) {
    view.get_buffer().set_text(text, -1);
}

function setStatus(label, text, dim) {
    label.set_label(text);
    if (dim)
        label.add_css_class('dim-label');
    else
        label.remove_css_class('dim-label');
}

function updateButtonEmphasis(controller) {
    if (controller.currentResult !== null) {
        controller.rewriteButton.remove_css_class('suggested-action');
        controller.copyButton.add_css_class('suggested-action');
    } else {
        controller.rewriteButton.add_css_class('suggested-action');
        controller.copyButton.remove_css_class('suggested-action');
    }
}

function clearResultView(controller) {
    controller.currentResult = null;
    setTextViewContent(controller.resultView, '');
    controller.copyButton.set_sensitive(false);
    updateButtonEmphasis(controller);
}

function activeStyle(controller) {
    const idx = controller.styleDropdown.get_selected();
    return REWRITE_STYLES[idx] ?? controller.sharedConfig.value.defaultRewriteMode;
}

function setBusy(controller, busy) {
    controller.rewriting = busy;
    controller.rewriteButton.set_sensitive(!busy);
    controller.styleDropdown.set_sensitive(!busy);
    controller.sourceView.set_sensitive(!busy);
    controller.copyButton.set_sensitive(!busy && controller.currentResult !== null);
}

function runRewrite(controller) {
    if (controller.rewriting)
        return;

    const input = textViewContent(controller.sourceView);
    if (input.trim().length === 0) {
        setStatus(controller.statusLabel, i18n('Enter some text to rewrite first.'), false);
        return;
    }

    setBusy(controller, true);
    clearResultView(controller);
    setStatus(controller.statusLabel, i18n('Rewriting…'), false);

    const rewriteMode = activeStyle(controller);
    const config = controller.sharedConfig.value;
    const generation = controller.loadGeneration;

    OpenAiClient.rewrite(input, rewriteMode, config)
        .then(rewrite => {
            if (generation !== controller.loadGeneration)
                return;
            setTextViewContent(controller.resultView, rewrite.text);
            controller.currentResult = rewrite.text;
            updateButtonEmphasis(controller);
            setStatus(
                controller.statusLabel,
                i18n('Ready — copy the result or try another style.'),
                true,
            );
        })
        .catch(err => {
            if (generation !== controller.loadGeneration)
                return;
            log.error(`Rewrite failed: ${err.message ?? err}`);
            const statusMessage = err.userMessage?.()
                ?? i18n('Something went wrong. Please try again.');
            setStatus(controller.statusLabel, statusMessage, false);
            controller.toastOverlay.add_toast(new Adw.Toast({ title: i18n('Something went wrong.') }));
        })
        .finally(() => {
            if (generation !== controller.loadGeneration)
                return;
            setBusy(controller, false);
        });
}

function acceptResult(app, toastOverlay, window, text) {
    try {
        clipboard.writeText(text);
        const notification = Gio.Notification.new(i18n('Copied!'));
        notification.set_body(i18n('Your rewritten text is ready to paste.'));
        app.send_notification(null, notification);
        toastOverlay.add_toast(new Adw.Toast({ title: i18n('Copied!') }));

        // Keep the app alive briefly after closing so the desktop notification
        // can be delivered before the process exits.
        app.hold();
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 500, () => {
            app.release();
            return GLib.SOURCE_REMOVE;
        });
        window.close();
    } catch (err) {
        log.error(`Copy to clipboard failed: ${err.message ?? err}`);
        const message = err.userMessage?.() ?? err.message ?? String(err);
        toastOverlay.add_toast(new Adw.Toast({ title: message }));
    }
}

function reloadFromSelection(controller) {
    controller.loadGeneration = (controller.loadGeneration ?? 0) + 1;
    const generation = controller.loadGeneration;

    clearResultView(controller);
    setTextViewContent(controller.sourceView, '');
    controller.rewriteButton.set_sensitive(false);
    controller.styleDropdown.set_sensitive(false);
    controller.sourceView.set_sensitive(false);
    setStatus(controller.statusLabel, i18n('Reading your text…'), false);

    clipboard.readSelectedText()
        .then(input => {
            if (generation !== controller.loadGeneration)
                return;

            if (input.trim().length > 0) {
                setTextViewContent(controller.sourceView, input);
                runRewrite(controller);
                return;
            }

            setStatus(
                controller.statusLabel,
                i18n('Edit your text, choose a style, then click Rewrite or press Ctrl+Enter.'),
                false,
            );
            setBusy(controller, false);
        })
        .catch(err => {
            if (generation !== controller.loadGeneration)
                return;

            log.error(`Initial clipboard read failed: ${err.message ?? err}`);
            setStatus(
                controller.statusLabel,
                i18n('Type or paste your text, choose a style, then click Rewrite or press Ctrl+Enter.'),
                false,
            );
            const message = err.userMessage?.() ?? err.message ?? String(err);
            controller.toastOverlay.add_toast(new Adw.Toast({ title: message }));
            setBusy(controller, false);
        });
}

export function presentOrReload(app, sharedConfig, commandLine = null) {
    if (rewriteWindow && rewriteController) {
        const reloadAfterPresent = () => {
            if (rewriteWindow.is_active) {
                reloadFromSelection(rewriteController);
                return;
            }

            const activationId = rewriteWindow.connect('notify::is-active', () => {
                if (!rewriteWindow.is_active)
                    return;
                rewriteWindow.disconnect(activationId);
                reloadFromSelection(rewriteController);
            });
        };
        presentWithActivation(rewriteWindow, commandLine, reloadAfterPresent);
        return;
    }

    createRewriteWindow(app, sharedConfig, commandLine);
}

export function present(app, sharedConfig, commandLine = null) {
    presentOrReload(app, sharedConfig, commandLine);
}

function createRewriteWindow(app, sharedConfig, commandLine = null) {
    const defaultStyle = sharedConfig.value.defaultRewriteMode;

    const window = new Adw.ApplicationWindow({
        application: app,
        title: i18n('Rewrite Selection'),
        default_width: 620,
        default_height: 520,
    });

    const toastOverlay = new Adw.ToastOverlay();
    const toolbarView = new Adw.ToolbarView();

    const content = new Gtk.Box({
        orientation: Gtk.Orientation.VERTICAL,
        spacing: 12,
        margin_top: 12,
        margin_bottom: 12,
        margin_start: 18,
        margin_end: 18,
    });

    const header = new Adw.HeaderBar();

    const settingsButton = new Gtk.Button({
        icon_name: 'preferences-system-symbolic',
        tooltip_text: i18n('Settings'),
    });
    settingsButton.add_css_class('flat');
    header.pack_end(settingsButton);

    const statusLabel = new Gtk.Label({
        label: i18n('Starting…'),
        wrap: true,
        xalign: 0,
    });

    const styleRow = new Gtk.Box({
        orientation: Gtk.Orientation.HORIZONTAL,
        spacing: 12,
    });

    const styleLabel = new Gtk.Label({ label: i18n('Style'), xalign: 0 });
    const styleStrings = Gtk.StringList.new(REWRITE_STYLES);
    const styleDropdown = new Gtk.DropDown({ model: styleStrings, hexpand: true });
    const defaultIdx = Math.max(0, REWRITE_STYLES.indexOf(defaultStyle));
    styleDropdown.set_selected(defaultIdx);

    styleRow.append(styleLabel);
    styleRow.append(styleDropdown);

    const sourceHeading = new Gtk.Label({ label: i18n('Your text'), xalign: 0 });
    sourceHeading.add_css_class('heading');
    sourceHeading.set_margin_bottom(6);

    const sourceScroller = new Gtk.ScrolledWindow({
        hexpand: true,
        vexpand: true,
        min_content_height: 120,
    });

    const sourceView = new Gtk.TextView({
        wrap_mode: Gtk.WrapMode.WORD_CHAR,
        left_margin: 8,
        right_margin: 8,
        top_margin: 8,
        bottom_margin: 8,
    });
    sourceScroller.set_child(sourceView);

    const resultHeading = new Gtk.Label({ label: i18n('Result'), xalign: 0 });
    resultHeading.add_css_class('heading');
    resultHeading.set_margin_bottom(6);

    const resultScroller = new Gtk.ScrolledWindow({
        hexpand: true,
        vexpand: true,
        min_content_height: 120,
    });
    resultScroller.add_css_class('card');

    const resultView = new Gtk.TextView({
        editable: false,
        wrap_mode: Gtk.WrapMode.WORD_CHAR,
        left_margin: 8,
        right_margin: 8,
        top_margin: 8,
        bottom_margin: 8,
    });
    resultScroller.set_child(resultView);

    const rewriteButton = new Gtk.Button({ label: i18n('Rewrite') });
    rewriteButton.add_css_class('suggested-action');

    const copyButton = new Gtk.Button({ label: i18n('Copy') });
    copyButton.set_sensitive(false);

    const actionBar = new Gtk.ActionBar();
    actionBar.pack_start(rewriteButton);
    actionBar.pack_end(copyButton);

    content.append(statusLabel);
    content.append(styleRow);
    content.append(sourceHeading);
    content.append(sourceScroller);
    content.append(resultHeading);
    content.append(resultScroller);

    const clamp = new Adw.Clamp({
        maximum_size: 600,
        child: content,
    });

    toolbarView.add_top_bar(header);
    toolbarView.set_content(clamp);
    toolbarView.add_bottom_bar(actionBar);
    toastOverlay.set_child(toolbarView);
    window.set_content(toastOverlay);

    const controller = {
        app,
        window,
        styleDropdown,
        sourceView,
        resultView,
        statusLabel,
        toastOverlay,
        copyButton,
        rewriteButton,
        sharedConfig,
        currentResult: null,
        rewriting: false,
        loadGeneration: 0,
    };

    rewriteWindow = window;
    rewriteController = controller;

    window.connect('destroy', () => {
        rewriteWindow = null;
        rewriteController = null;
    });

    copyButton.connect('clicked', () => {
        if (controller.currentResult !== null)
            acceptResult(app, toastOverlay, window, controller.currentResult);
    });

    const windowKeyController = new Gtk.EventControllerKey();
    windowKeyController.connect('key-pressed', (_c, keyval) => {
        if (keyval === Gdk.KEY_Escape) {
            window.close();
            return Gdk.EVENT_STOP;
        }
        return Gdk.EVENT_PROPAGATE;
    });
    window.add_controller(windowKeyController);

    const sourceKeyController = new Gtk.EventControllerKey();
    sourceKeyController.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    sourceKeyController.connect('key-pressed', (_c, keyval, _keycode, state) => {
        if ((state & Gdk.ModifierType.CONTROL_MASK) !== 0
            && (keyval === Gdk.KEY_Return || keyval === Gdk.KEY_KP_Enter)) {
            runRewrite(controller);
            return Gdk.EVENT_STOP;
        }
        return Gdk.EVENT_PROPAGATE;
    });
    sourceView.add_controller(sourceKeyController);

    settingsButton.connect('clicked', () => {
        settings.present(app, sharedConfig);
    });

    rewriteButton.connect('clicked', () => {
        runRewrite(controller);
    });

    styleDropdown.connect('notify::selected', () => {
        if (textViewContent(sourceView).trim().length > 0)
            runRewrite(controller);
    });

    let fired = false;
    // Use is_active rather than map so the clipboard read happens after the
    // Wayland compositor transfers focus. map fires while the window is still
    // being drawn, before focus arrives, and primary-selection reads fail then.
    // The fired flag makes this a one-shot; is_active skips the focus-loss firing.
    window.connect('notify::is-active', () => {
        if (window.is_active && !fired) {
            fired = true;
            reloadFromSelection(controller);
        }
    });

    presentWithActivation(window, commandLine);
}
