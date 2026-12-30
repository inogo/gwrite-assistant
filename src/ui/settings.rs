use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;

use crate::{
    config::AppConfig,
    defaults,
    i18n::i18n,
    llm::openai::OpenAiClient,
    model::{Provider, REWRITE_STYLES},
};

pub fn present(app: &adw::Application, shared_config: Rc<RefCell<AppConfig>>) {
    let current = shared_config.borrow().clone();
    let current_provider = current.provider();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n("Settings"))
        .default_width(580)
        .default_height(520)
        .build();

    let toast_overlay = adw::ToastOverlay::new();
    let toolbar_view = adw::ToolbarView::new();

    let header = adw::HeaderBar::new();
    // Version is a number from Cargo.toml, so it stays out of i18n.
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &i18n("Settings"),
        defaults::VERSION,
    )));

    let warning_banner = adw::Banner::new("");
    if let Some(text) = current.endpoint_warning() {
        warning_banner.set_title(&text);
        warning_banner.set_revealed(true);
    }

    let provider_labels: Vec<String> = Provider::all().iter().map(|p| p.label()).collect();
    let provider_label_refs: Vec<&str> = provider_labels.iter().map(String::as_str).collect();
    let provider_model = gtk::StringList::new(&provider_label_refs);
    let provider_combo_row = adw::ComboRow::builder()
        .title(i18n("AI provider"))
        .model(&provider_model)
        .build();
    let provider_idx = Provider::all()
        .iter()
        .position(|p| *p == current_provider)
        .unwrap_or(0);
    provider_combo_row.set_selected(provider_idx as u32);

    let endpoint_row = adw::EntryRow::builder()
        .title(i18n("Server address"))
        .text(&current.endpoint)
        .build();

    let api_key_row = adw::PasswordEntryRow::builder()
        .title(i18n("API key"))
        .build();
    api_key_row.set_text(&current.api_key);

    let model_row = adw::EntryRow::builder()
        .title(i18n("Model"))
        .text(&current.model)
        .build();

    // Server-backed model picker. The field above stays editable (works offline or for
    // unlisted models); this dropdown lists models fetched from the server and fills the
    // field when one is picked. Fetched ids are cached so the row indices line up with
    // the list shown to the user.
    let models: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    let model_list_box = gtk::ListBox::new();
    model_list_box.set_selection_mode(gtk::SelectionMode::None);
    model_list_box.add_css_class("boxed-list");

    let models_scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .max_content_height(240)
        .propagate_natural_height(true)
        .child(&model_list_box)
        .build();

    let model_popover_status = gtk::Label::new(None);
    model_popover_status.set_xalign(0.0);
    model_popover_status.set_wrap(true);

    let refresh_button = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh_button.add_css_class("flat");
    refresh_button.set_tooltip_text(Some(i18n("Refresh").as_str()));

    let popover_header_label = gtk::Label::new(Some(i18n("Available models").as_str()));
    popover_header_label.set_xalign(0.0);
    popover_header_label.set_hexpand(true);
    popover_header_label.add_css_class("heading");

    let popover_header = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .build();
    popover_header.append(&popover_header_label);
    popover_header.append(&refresh_button);

    let popover_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .width_request(260)
        .build();
    popover_box.append(&popover_header);
    popover_box.append(&model_popover_status);
    popover_box.append(&models_scrolled);

    let model_popover = gtk::Popover::builder().child(&popover_box).build();

    let model_menu_button = gtk::MenuButton::builder()
        .icon_name("pan-down-symbolic")
        .popover(&model_popover)
        .build();
    model_menu_button.add_css_class("flat");
    model_menu_button.set_tooltip_text(Some(i18n("Choose a model from the server").as_str()));
    model_row.add_suffix(&model_menu_button);

    let style_model = gtk::StringList::new(REWRITE_STYLES);
    let style_combo_row = adw::ComboRow::builder()
        .title(i18n("Default style"))
        .model(&style_model)
        .build();
    let default_idx = REWRITE_STYLES
        .iter()
        .position(|s| *s == current.default_rewrite_mode)
        .unwrap_or(0);
    style_combo_row.set_selected(default_idx as u32);

    let connection_group = adw::PreferencesGroup::builder()
        .description(i18n(
            "Connect to an AI model and choose how your text gets rewritten. Using a local server keeps your text on your computer.",
        ))
        .build();
    connection_group.add(&provider_combo_row);
    connection_group.add(&endpoint_row);
    connection_group.add(&api_key_row);

    // The plain-text storage note sits directly below the API key field. Both the row and
    // the note are shown only for providers that need a key.
    let api_key_notice = gtk::Label::new(Some(&i18n(
        "Your API key is stored in plain text on this computer.",
    )));
    api_key_notice.set_xalign(0.0);
    api_key_notice.set_wrap(true);
    api_key_notice.add_css_class("dim-label");
    api_key_notice.add_css_class("caption");
    api_key_notice.set_margin_start(12);
    api_key_notice.set_margin_end(12);

    let needs_api_key = current_provider.requires_api_key();
    api_key_row.set_visible(needs_api_key);
    api_key_notice.set_visible(needs_api_key);

    let model_group = adw::PreferencesGroup::new();
    model_group.add(&model_row);
    model_group.add(&style_combo_row);

    let status_label = gtk::Label::new(Some(""));
    status_label.set_xalign(0.0);
    status_label.set_wrap(true);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(18)
        .margin_bottom(12)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&connection_group);
    content.append(&api_key_notice);
    content.append(&model_group);
    content.append(&status_label);

    let clamp = adw::Clamp::builder()
        .maximum_size(600)
        .child(&content)
        .build();

    // Let the content scroll instead of growing past the window and overlapping the
    // bottom action bar when a provider needs extra rows (e.g. the API key field).
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    let save_button = gtk::Button::with_label(&i18n("Save"));
    save_button.add_css_class("suggested-action");
    let test_button = gtk::Button::with_label(&i18n("Check connection"));

    let action_bar = gtk::ActionBar::new();
    action_bar.pack_start(&save_button);
    action_bar.pack_end(&test_button);

    toolbar_view.add_top_bar(&header);
    toolbar_view.add_top_bar(&warning_banner);
    toolbar_view.set_content(Some(&scrolled));
    toolbar_view.add_bottom_bar(&action_bar);
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

    // Picking a model fills the editable field. Rows line up with the cached id list.
    model_list_box.connect_row_activated({
        let models = models.clone();
        let model_row = model_row.clone();
        let model_popover = model_popover.clone();
        move |_, row| {
            let idx = row.index();
            if idx >= 0
                && let Some(id) = models.borrow().get(idx as usize)
            {
                model_row.set_text(id);
            }
            model_popover.popdown();
        }
    });

    // Fetch the model list in the background and refresh the popover. Errors stay inside
    // the popover so they never disturb the main connection-test status.
    let fetch_models: Rc<dyn Fn()> = {
        let provider_combo_row = provider_combo_row.clone();
        let endpoint_row = endpoint_row.clone();
        let api_key_row = api_key_row.clone();
        let model_list_box = model_list_box.clone();
        let model_popover_status = model_popover_status.clone();
        let models = models.clone();
        Rc::new(move || {
            let config = connection_config(&provider_combo_row, &endpoint_row, &api_key_row);
            set_model_status(&model_popover_status, &i18n("Loading models…"), false);
            rebuild_model_rows(&model_list_box, &[]);

            let model_list_box = model_list_box.clone();
            let model_popover_status = model_popover_status.clone();
            let models = models.clone();
            glib::MainContext::default().spawn_local(async move {
                let result = gio::spawn_blocking(move || OpenAiClient::list_models(&config)).await;
                match result {
                    Ok(Ok(ids)) => {
                        rebuild_model_rows(&model_list_box, &ids);
                        if ids.is_empty() {
                            set_model_status(
                                &model_popover_status,
                                &i18n("No models found on the server."),
                                false,
                            );
                        } else {
                            set_model_status(&model_popover_status, "", false);
                        }
                        *models.borrow_mut() = ids;
                    }
                    Ok(Err(_)) | Err(_) => {
                        rebuild_model_rows(&model_list_box, &[]);
                        models.borrow_mut().clear();
                        set_model_status(
                            &model_popover_status,
                            &i18n(
                                "Couldn't load models. Check your connection settings, or type the model name above.",
                            ),
                            true,
                        );
                    }
                }
            });
        })
    };

    refresh_button.connect_clicked({
        let fetch_models = fetch_models.clone();
        move |_| fetch_models()
    });

    model_popover.connect_visible_notify({
        let fetch_models = fetch_models.clone();
        move |popover| {
            if popover.is_visible() {
                fetch_models();
            }
        }
    });

    endpoint_row.connect_changed({
        let endpoint_row = endpoint_row.clone();
        let warning_banner = warning_banner.clone();
        move |_| {
            let draft = AppConfig {
                endpoint: endpoint_row.text().to_string(),
                ..AppConfig::default()
            };
            set_endpoint_warning(
                &warning_banner,
                draft.endpoint_warning().as_deref().unwrap_or(""),
            );
        }
    });

    provider_combo_row.connect_selected_notify({
        let endpoint_row = endpoint_row.clone();
        let api_key_row = api_key_row.clone();
        let api_key_notice = api_key_notice.clone();
        let fetch_models = fetch_models.clone();
        move |combo| {
            let provider = selected_provider(combo);
            let needs_key = provider.requires_api_key();
            api_key_row.set_visible(needs_key);
            api_key_notice.set_visible(needs_key);

            // Only prefill the endpoint when it is empty or still holds a known
            // provider default — never clobber a custom address the user typed.
            let text = endpoint_row.text().to_string();
            let is_known_default = Provider::all().iter().any(|p| p.default_endpoint() == text);
            if text.trim().is_empty() || is_known_default {
                endpoint_row.set_text(provider.default_endpoint());
            }

            fetch_models();
        }
    });

    save_button.connect_clicked({
        let provider_combo_row = provider_combo_row.clone();
        let endpoint_row = endpoint_row.clone();
        let api_key_row = api_key_row.clone();
        let model_row = model_row.clone();
        let style_combo_row = style_combo_row.clone();
        let shared_config = shared_config.clone();
        let status_label = status_label.clone();
        let toast_overlay = toast_overlay.clone();
        let warning_banner = warning_banner.clone();
        move |_| {
            let config = build_config(
                &provider_combo_row,
                &endpoint_row,
                &api_key_row,
                &model_row,
                &style_combo_row,
            );
            match config.save() {
                Ok(()) => {
                    set_endpoint_warning(
                        &warning_banner,
                        config.endpoint_warning().as_deref().unwrap_or(""),
                    );
                    set_status(&status_label, "", false);
                    *shared_config.borrow_mut() = config;
                    toast_overlay.add_toast(adw::Toast::new(&i18n("Saved!")));
                }
                Err(err) => {
                    toast_overlay.add_toast(adw::Toast::new(&err.user_message()));
                }
            }
        }
    });

    test_button.connect_clicked({
        let provider_combo_row = provider_combo_row.clone();
        let endpoint_row = endpoint_row.clone();
        let api_key_row = api_key_row.clone();
        let model_row = model_row.clone();
        let style_combo_row = style_combo_row.clone();
        let status_label = status_label.clone();
        let toast_overlay = toast_overlay.clone();
        let test_button = test_button.clone();
        move |_| {
            let config = build_config(
                &provider_combo_row,
                &endpoint_row,
                &api_key_row,
                &model_row,
                &style_combo_row,
            );
            if let Err(err) = config.validate() {
                toast_overlay.add_toast(adw::Toast::new(&err.user_message()));
                return;
            }

            test_button.set_sensitive(false);
            set_status(&status_label, &i18n("Checking connection…"), false);
            let status_label_for_task = status_label.clone();
            let toast_overlay_for_task = toast_overlay.clone();
            let test_button_for_task = test_button.clone();
            glib::MainContext::default().spawn_local(async move {
                let result =
                    gio::spawn_blocking(move || OpenAiClient::check_endpoint(&config)).await;

                set_status(&status_label_for_task, "", false);
                test_button_for_task.set_sensitive(true);

                let msg = match result {
                    Ok(Ok(count)) => i18n("Connected! Found {count} model(s).")
                        .replace("{count}", &count.to_string()),
                    Ok(Err(err)) => err.user_message(),
                    Err(_) => i18n("Something went wrong. Please try again."),
                };
                toast_overlay_for_task.add_toast(adw::Toast::new(&msg));
            });
        }
    });

    // Populate the dropdown up front so the list is ready when the user opens it.
    fetch_models();

    window.present();
}

fn set_endpoint_warning(banner: &adw::Banner, text: &str) {
    if text.is_empty() {
        banner.set_revealed(false);
    } else {
        banner.set_title(text);
        banner.set_revealed(true);
    }
}

fn set_status(label: &gtk::Label, text: &str, dim: bool) {
    label.set_label(text);
    if dim {
        label.add_css_class("dim-label");
    } else {
        label.remove_css_class("dim-label");
    }
}

fn selected_provider(combo: &adw::ComboRow) -> Provider {
    Provider::all()
        .get(combo.selected() as usize)
        .copied()
        .unwrap_or_default()
}

/// Build a config carrying only what `list_models` needs (provider, endpoint, API key).
/// The model and style fields are placeholders the model query ignores.
fn connection_config(
    provider_combo_row: &adw::ComboRow,
    endpoint_row: &adw::EntryRow,
    api_key_row: &adw::PasswordEntryRow,
) -> AppConfig {
    AppConfig {
        provider: selected_provider(provider_combo_row).as_key().to_string(),
        endpoint: endpoint_row.text().to_string(),
        api_key: api_key_row.text().to_string(),
        model: String::new(),
        default_rewrite_mode: defaults::DEFAULT_REWRITE_MODE.to_string(),
    }
}

/// Show popover status text. Hidden when empty. Error text is never dimmed.
fn set_model_status(label: &gtk::Label, text: &str, is_error: bool) {
    label.set_label(text);
    label.set_visible(!text.is_empty());
    if is_error {
        label.remove_css_class("dim-label");
    } else {
        label.add_css_class("dim-label");
    }
}

/// Replace the model list rows with one row per id.
fn rebuild_model_rows(list_box: &gtk::ListBox, ids: &[String]) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }
    for id in ids {
        let label = gtk::Label::new(Some(id));
        label.set_xalign(0.0);
        label.set_margin_top(6);
        label.set_margin_bottom(6);
        label.set_margin_start(6);
        label.set_margin_end(6);
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&label));
        list_box.append(&row);
    }
}

fn build_config(
    provider_combo_row: &adw::ComboRow,
    endpoint_row: &adw::EntryRow,
    api_key_row: &adw::PasswordEntryRow,
    model_row: &adw::EntryRow,
    style_combo_row: &adw::ComboRow,
) -> AppConfig {
    let idx = style_combo_row.selected() as usize;
    AppConfig {
        provider: selected_provider(provider_combo_row).as_key().to_string(),
        endpoint: endpoint_row.text().to_string(),
        api_key: api_key_row.text().to_string(),
        model: model_row.text().to_string(),
        default_rewrite_mode: REWRITE_STYLES
            .get(idx)
            .map(|s| s.to_string())
            .unwrap_or_else(|| defaults::DEFAULT_REWRITE_MODE.to_string()),
    }
}
