import Adw from 'gi://Adw?version=1';
import Gtk from 'gi://Gtk?version=4.0';

import { AppConfig } from '../config.js';
import { DEFAULT_REWRITE_MODE } from '../defaults.js';
import { OpenAiClient } from '../llm/openai.js';
import {
    providerAll,
    providerAsKey,
    providerDefaultEndpoint,
    providerLabel,
    providerRequiresApiKey,
    providerFromKey,
    REWRITE_STYLES,
} from '../model.js';
import { i18n } from '../i18n.js';
import { log } from '../log.js';

function setEndpointWarning(banner, text) {
    if (text.length === 0)
        banner.set_revealed(false);
    else {
        banner.set_title(text);
        banner.set_revealed(true);
    }
}

function setStatus(label, text, dim) {
    label.set_label(text);
    if (dim)
        label.add_css_class('dim-label');
    else
        label.remove_css_class('dim-label');
}

function selectedProvider(combo) {
    return providerAll()[combo.get_selected()] ?? providerFromKey('ollama');
}

function connectionConfig(providerComboRow, endpointRow, apiKeyRow) {
    return new AppConfig({
        provider: providerAsKey(selectedProvider(providerComboRow)),
        endpoint: endpointRow.get_text(),
        apiKey: apiKeyRow.get_text(),
        model: '',
        defaultRewriteMode: DEFAULT_REWRITE_MODE,
    });
}

function setModelStatus(label, text, isError) {
    label.set_label(text);
    label.set_visible(text.length > 0);
    if (isError)
        label.remove_css_class('dim-label');
    else
        label.add_css_class('dim-label');
}

function rebuildModelRows(listBox, ids) {
    let child = listBox.get_first_child();
    while (child) {
        const next = child.get_next_sibling();
        listBox.remove(child);
        child = next;
    }

    for (const id of ids) {
        const label = new Gtk.Label({ label: id, xalign: 0 });
        label.set_margin_top(6);
        label.set_margin_bottom(6);
        label.set_margin_start(6);
        label.set_margin_end(6);
        const row = new Gtk.ListBoxRow({ child: label });
        listBox.append(row);
    }
}

function buildConfig(providerComboRow, endpointRow, apiKeyRow, modelRow, styleComboRow) {
    const idx = styleComboRow.get_selected();
    return new AppConfig({
        provider: providerAsKey(selectedProvider(providerComboRow)),
        endpoint: endpointRow.get_text(),
        apiKey: apiKeyRow.get_text(),
        model: modelRow.get_text(),
        defaultRewriteMode: REWRITE_STYLES[idx] ?? DEFAULT_REWRITE_MODE,
    });
}

export function present(app, sharedConfig) {
    const current = sharedConfig.value;
    const currentProvider = current.getProvider();

    const window = new Adw.ApplicationWindow({
        application: app,
        title: i18n('Settings'),
        default_width: 580,
        default_height: 520,
    });

    const toastOverlay = new Adw.ToastOverlay();
    const toolbarView = new Adw.ToolbarView();
    const header = new Adw.HeaderBar();

    const warningBanner = new Adw.Banner({ title: '' });
    const warning = current.endpointWarning();
    if (warning !== null) {
        warningBanner.set_title(warning);
        warningBanner.set_revealed(true);
    }

    const providerLabels = providerAll().map(p => providerLabel(p));
    const providerModel = Gtk.StringList.new(providerLabels);
    const providerComboRow = new Adw.ComboRow({
        title: i18n('AI provider'),
        model: providerModel,
    });
    const providerIdx = Math.max(0, providerAll().indexOf(currentProvider));
    providerComboRow.set_selected(providerIdx);

    const endpointRow = new Adw.EntryRow({
        title: i18n('Server address'),
        text: current.endpoint,
    });

    const apiKeyRow = new Adw.PasswordEntryRow({
        title: i18n('API key'),
    });
    apiKeyRow.set_text(current.apiKey);

    const modelRow = new Adw.EntryRow({
        title: i18n('Model'),
        text: current.model,
    });

    const models = [];

    // Server-backed model picker. The field above stays editable (works offline or for
    // unlisted models); this dropdown lists models fetched from the server and fills the
    // field when one is picked. Fetched ids are cached so row indices line up with
    // the list shown to the user.
    const modelListBox = new Gtk.ListBox({ selection_mode: Gtk.SelectionMode.NONE });
    modelListBox.add_css_class('boxed-list');

    const modelsScrolled = new Gtk.ScrolledWindow({
        hscrollbar_policy: Gtk.PolicyType.NEVER,
        max_content_height: 240,
        propagate_natural_height: true,
        child: modelListBox,
    });

    const modelPopoverStatus = new Gtk.Label({ xalign: 0, wrap: true });

    const refreshButton = Gtk.Button.new_from_icon_name('view-refresh-symbolic');
    refreshButton.add_css_class('flat');
    refreshButton.set_tooltip_text(i18n('Refresh'));

    const popoverHeaderLabel = new Gtk.Label({
        label: i18n('Available models'),
        xalign: 0,
        hexpand: true,
    });
    popoverHeaderLabel.add_css_class('heading');

    const popoverHeader = new Gtk.Box({
        orientation: Gtk.Orientation.HORIZONTAL,
        spacing: 6,
    });
    popoverHeader.append(popoverHeaderLabel);
    popoverHeader.append(refreshButton);

    const popoverBox = new Gtk.Box({
        orientation: Gtk.Orientation.VERTICAL,
        spacing: 6,
        width_request: 260,
    });
    popoverBox.append(popoverHeader);
    popoverBox.append(modelPopoverStatus);
    popoverBox.append(modelsScrolled);

    const modelPopover = new Gtk.Popover({ child: popoverBox });

    const modelMenuButton = new Gtk.MenuButton({
        icon_name: 'pan-down-symbolic',
        popover: modelPopover,
    });
    modelMenuButton.add_css_class('flat');
    modelMenuButton.set_tooltip_text(i18n('Choose a model from the server'));
    modelRow.add_suffix(modelMenuButton);

    const styleModel = Gtk.StringList.new(REWRITE_STYLES);
    const styleComboRow = new Adw.ComboRow({
        title: i18n('Default style'),
        model: styleModel,
    });
    const defaultIdx = Math.max(0, REWRITE_STYLES.indexOf(current.defaultRewriteMode));
    styleComboRow.set_selected(defaultIdx);

    const connectionGroup = new Adw.PreferencesGroup({
        description: i18n(
            'Connect to an AI model and choose how your text gets rewritten. Using a local server keeps your text on your computer.',
        ),
    });
    connectionGroup.add(providerComboRow);
    connectionGroup.add(endpointRow);
    connectionGroup.add(apiKeyRow);

    // The plain-text storage note sits directly below the API key field. Both the row and
    // the notice are shown only for providers that need a key.
    const apiKeyNotice = new Gtk.Label({
        label: i18n('Your API key is stored in plain text on this computer.'),
        xalign: 0,
        wrap: true,
    });
    apiKeyNotice.add_css_class('dim-label');
    apiKeyNotice.add_css_class('caption');
    apiKeyNotice.set_margin_start(12);
    apiKeyNotice.set_margin_end(12);

    const needsApiKey = providerRequiresApiKey(currentProvider);
    apiKeyRow.set_visible(needsApiKey);
    apiKeyNotice.set_visible(needsApiKey);

    const modelGroup = new Adw.PreferencesGroup();
    modelGroup.add(modelRow);
    modelGroup.add(styleComboRow);

    const statusLabel = new Gtk.Label({ xalign: 0, wrap: true });

    const content = new Gtk.Box({
        orientation: Gtk.Orientation.VERTICAL,
        spacing: 12,
        margin_top: 18,
        margin_bottom: 12,
        margin_start: 18,
        margin_end: 18,
    });
    content.append(connectionGroup);
    content.append(apiKeyNotice);
    content.append(modelGroup);
    content.append(statusLabel);

    const clamp = new Adw.Clamp({ maximum_size: 600, child: content });

    // Let the content scroll instead of growing past the window and overlapping the
    // bottom action bar when a provider needs extra rows (e.g. the API key field).
    const scrolled = new Gtk.ScrolledWindow({
        hscrollbar_policy: Gtk.PolicyType.NEVER,
        vexpand: true,
        child: clamp,
    });

    const saveButton = new Gtk.Button({ label: i18n('Save') });
    saveButton.add_css_class('suggested-action');
    const testButton = new Gtk.Button({ label: i18n('Check connection') });

    const actionBar = new Gtk.ActionBar();
    actionBar.pack_start(saveButton);
    actionBar.pack_end(testButton);

    toolbarView.add_top_bar(header);
    toolbarView.add_top_bar(warningBanner);
    toolbarView.set_content(scrolled);
    toolbarView.add_bottom_bar(actionBar);
    toastOverlay.set_child(toolbarView);
    window.set_content(toastOverlay);

    modelListBox.connect('row-activated', (_box, row) => {
        // Picking a model fills the editable field. Rows line up with the cached id list.
        const idx = row.get_index();
        if (idx >= 0 && idx < models.length)
            modelRow.set_text(models[idx]);
        modelPopover.popdown();
    });

    const fetchModels = () => {
        // Fetch the model list in the background and refresh the popover. Errors stay
        // inside the popover so they never disturb the main connection-test status.
        const config = connectionConfig(providerComboRow, endpointRow, apiKeyRow);
        setModelStatus(modelPopoverStatus, i18n('Loading models…'), false);
        rebuildModelRows(modelListBox, []);

        OpenAiClient.listModels(config)
            .then(ids => {
                models.length = 0;
                models.push(...ids);
                rebuildModelRows(modelListBox, ids);
                if (ids.length === 0) {
                    setModelStatus(
                        modelPopoverStatus,
                        i18n('No models found on the server.'),
                        false,
                    );
                } else {
                    setModelStatus(modelPopoverStatus, '', false);
                }
            })
            .catch(err => {
                log.error(`Failed to load models: ${err.message ?? err}`);
                models.length = 0;
                rebuildModelRows(modelListBox, []);
                setModelStatus(
                    modelPopoverStatus,
                    i18n("Couldn't load models. Check your connection settings, or type the model name above."),
                    true,
                );
            });
    };

    refreshButton.connect('clicked', fetchModels);

    modelPopover.connect('notify::visible', () => {
        if (modelPopover.get_visible())
            fetchModels();
    });

    endpointRow.connect('changed', () => {
        const draft = new AppConfig({ endpoint: endpointRow.get_text() });
        setEndpointWarning(warningBanner, draft.endpointWarning() ?? '');
    });

    providerComboRow.connect('notify::selected', () => {
        const provider = selectedProvider(providerComboRow);
        const needsKey = providerRequiresApiKey(provider);
        apiKeyRow.set_visible(needsKey);
        apiKeyNotice.set_visible(needsKey);

        const text = endpointRow.get_text();
        // Only prefill the endpoint when it is empty or still holds a known
        // provider default — never clobber a custom address the user typed.
        const isKnownDefault = providerAll().some(p => providerDefaultEndpoint(p) === text);
        if (text.trim().length === 0 || isKnownDefault)
            endpointRow.set_text(providerDefaultEndpoint(provider));

        fetchModels();
    });

    saveButton.connect('clicked', () => {
        const config = buildConfig(
            providerComboRow,
            endpointRow,
            apiKeyRow,
            modelRow,
            styleComboRow,
        );

        try {
            config.save();
            setEndpointWarning(warningBanner, config.endpointWarning() ?? '');
            setStatus(statusLabel, '', false);
            sharedConfig.value = config;
            toastOverlay.add_toast(new Adw.Toast({ title: i18n('Saved!') }));
        } catch (err) {
            log.error(`Save failed: ${err.message ?? err}`);
            const message = err.userMessage?.() ?? err.message ?? String(err);
            toastOverlay.add_toast(new Adw.Toast({ title: message }));
        }
    });

    testButton.connect('clicked', () => {
        const config = buildConfig(
            providerComboRow,
            endpointRow,
            apiKeyRow,
            modelRow,
            styleComboRow,
        );

        try {
            config.validate();
        } catch (err) {
            const message = err.userMessage?.() ?? err.message ?? String(err);
            toastOverlay.add_toast(new Adw.Toast({ title: message }));
            return;
        }

        testButton.set_sensitive(false);
        setStatus(statusLabel, i18n('Checking connection…'), false);

        OpenAiClient.checkEndpoint(config)
            .then(count => {
                setStatus(statusLabel, '', false);
                testButton.set_sensitive(true);
                const msg = i18n('Connected! Found {count} model(s).')
                    .replace('{count}', String(count));
                toastOverlay.add_toast(new Adw.Toast({ title: msg }));
            })
            .catch(err => {
                log.error(`Connection check failed: ${err.message ?? err}`);
                setStatus(statusLabel, '', false);
                testButton.set_sensitive(true);
                const message = err.userMessage?.()
                    ?? i18n('Something went wrong. Please try again.');
                toastOverlay.add_toast(new Adw.Toast({ title: message }));
            });
    });

    // Populate the dropdown up front so the list is ready when the user opens it.
    fetchModels();
    window.present();
}
