use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;

use crate::{
    config::AppConfig, defaults, i18n::i18n, llm::ollama::OllamaClient, model::REWRITE_STYLES,
};

pub fn present(app: &adw::Application, shared_config: Rc<RefCell<AppConfig>>) {
    let current = shared_config.borrow().clone();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n("Settings"))
        .default_width(580)
        .default_height(380)
        .build();

    let toast_overlay = adw::ToastOverlay::new();
    let toolbar_view = adw::ToolbarView::new();

    let header = adw::HeaderBar::new();

    let warning_banner = adw::Banner::new("");
    warning_banner.set_button_label(Some(&i18n("Revert to localhost")));
    if let Some(text) = current.endpoint_warning() {
        warning_banner.set_title(&text);
        warning_banner.set_revealed(true);
    }

    let endpoint_row = adw::EntryRow::builder()
        .title(i18n("Server address"))
        .text(&current.endpoint)
        .build();

    let model_row = adw::EntryRow::builder()
        .title(i18n("Model"))
        .text(&current.model)
        .build();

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

    let prefs_group = adw::PreferencesGroup::builder()
        .description(i18n(
            "Connect to an AI model and choose how your text gets rewritten. Using a local server keeps your text on your computer.",
        ))
        .build();
    prefs_group.add(&endpoint_row);
    prefs_group.add(&model_row);
    prefs_group.add(&style_combo_row);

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
    content.append(&prefs_group);
    content.append(&status_label);

    let clamp = adw::Clamp::builder()
        .maximum_size(600)
        .child(&content)
        .build();

    let save_button = gtk::Button::with_label(&i18n("Save"));
    save_button.add_css_class("suggested-action");
    let test_button = gtk::Button::with_label(&i18n("Check connection"));

    let action_bar = gtk::ActionBar::new();
    action_bar.pack_start(&save_button);
    action_bar.pack_end(&test_button);

    toolbar_view.add_top_bar(&header);
    toolbar_view.add_top_bar(&warning_banner);
    toolbar_view.set_content(Some(&clamp));
    toolbar_view.add_bottom_bar(&action_bar);
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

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

    warning_banner.connect_button_clicked({
        let endpoint_row = endpoint_row.clone();
        move |_| {
            endpoint_row.set_text("http://localhost:11434");
        }
    });

    save_button.connect_clicked({
        let endpoint_row = endpoint_row.clone();
        let model_row = model_row.clone();
        let style_combo_row = style_combo_row.clone();
        let shared_config = shared_config.clone();
        let status_label = status_label.clone();
        let toast_overlay = toast_overlay.clone();
        let warning_banner = warning_banner.clone();
        move |_| {
            let config = build_config(&endpoint_row, &model_row, &style_combo_row);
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
                    set_status(&status_label, &err.user_message(), false);
                }
            }
        }
    });

    test_button.connect_clicked({
        let endpoint_row = endpoint_row.clone();
        let model_row = model_row.clone();
        let style_combo_row = style_combo_row.clone();
        let status_label = status_label.clone();
        move |_| {
            let config = build_config(&endpoint_row, &model_row, &style_combo_row);
            if let Err(err) = config.validate() {
                set_status(&status_label, &err.user_message(), false);
                return;
            }

            set_status(&status_label, &i18n("Checking connection…"), false);
            let endpoint = config.endpoint;
            let status_label_for_task = status_label.clone();
            glib::MainContext::default().spawn_local(async move {
                let result =
                    gio::spawn_blocking(move || OllamaClient::check_endpoint(&endpoint)).await;

                match result {
                    Ok(Ok(count)) => {
                        let msg = i18n("Connected! Found {count} model(s) installed.")
                            .replace("{count}", &count.to_string());
                        set_status(&status_label_for_task, &msg, true);
                    }
                    Ok(Err(err)) => {
                        set_status(&status_label_for_task, &err.user_message(), false);
                    }
                    Err(_) => {
                        set_status(
                            &status_label_for_task,
                            &i18n("Something went wrong. Please try again."),
                            false,
                        );
                    }
                }
            });
        }
    });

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

fn build_config(
    endpoint_row: &adw::EntryRow,
    model_row: &adw::EntryRow,
    style_combo_row: &adw::ComboRow,
) -> AppConfig {
    let idx = style_combo_row.selected() as usize;
    AppConfig {
        endpoint: endpoint_row.text().to_string(),
        model: model_row.text().to_string(),
        default_rewrite_mode: REWRITE_STYLES
            .get(idx)
            .map(|s| s.to_string())
            .unwrap_or_else(|| defaults::DEFAULT_REWRITE_MODE.to_string()),
    }
}
