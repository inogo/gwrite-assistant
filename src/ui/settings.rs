use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;

use crate::{config::AppConfig, i18n::i18n, llm::ollama::OllamaClient};

pub fn present(app: &adw::Application, shared_config: Rc<RefCell<AppConfig>>) {
    let current = shared_config.borrow().clone();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n("Settings"))
        .default_width(580)
        .build();

    let toast_overlay = adw::ToastOverlay::new();
    let toolbar_view = adw::ToolbarView::new();

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .vexpand(true)
        .build();

    let header = adw::HeaderBar::new();

    let intro = gtk::Label::new(Some(
        &i18n("Connect to a local AI model and choose how your text gets rewritten. Everything stays on your computer."),
    ));
    intro.set_wrap(true);
    intro.set_xalign(0.0);

    let form = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(12)
        .hexpand(true)
        .build();

    let endpoint_label = gtk::Label::new(Some(&i18n("Server address")));
    endpoint_label.set_xalign(0.0);
    let endpoint_entry = gtk::Entry::builder()
        .hexpand(true)
        .text(&current.endpoint)
        .build();

    let model_label = gtk::Label::new(Some(&i18n("Model")));
    model_label.set_xalign(0.0);
    let model_entry = gtk::Entry::builder()
        .hexpand(true)
        .text(&current.model)
        .build();

    let variants_label = gtk::Label::new(Some(&i18n("Suggestions")));
    variants_label.set_xalign(0.0);
    let variants_spin = gtk::SpinButton::with_range(1.0, 5.0, 1.0);
    variants_spin.set_value(f64::from(current.variant_count));

    let rewrite_mode_label = gtk::Label::new(Some(&i18n("Style")));
    rewrite_mode_label.set_xalign(0.0);
    let rewrite_mode_combo = gtk::ComboBoxText::new();
    for mode in ["clarity", "formal", "friendly", "shorter", "grammar"] {
        rewrite_mode_combo.append(Some(mode), mode);
    }
    rewrite_mode_combo.set_active_id(Some(&current.default_rewrite_mode));

    form.attach(&endpoint_label, 0, 0, 1, 1);
    form.attach(&endpoint_entry, 1, 0, 1, 1);
    form.attach(&model_label, 0, 1, 1, 1);
    form.attach(&model_entry, 1, 1, 1, 1);
    form.attach(&variants_label, 0, 2, 1, 1);
    form.attach(&variants_spin, 1, 2, 1, 1);
    form.attach(&rewrite_mode_label, 0, 3, 1, 1);
    form.attach(&rewrite_mode_combo, 1, 3, 1, 1);

    let warning_label = gtk::Label::new(current.endpoint_warning().as_deref());
    warning_label.set_xalign(0.0);
    warning_label.set_wrap(true);
    warning_label.add_css_class("warning");

    let status_label = gtk::Label::new(Some(""));
    status_label.set_xalign(0.0);
    status_label.set_wrap(true);

    let button_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();

    let save_button = gtk::Button::with_label(&i18n("Save"));
    let test_button = gtk::Button::with_label(&i18n("Check connection"));
    let close_button = gtk::Button::with_label(&i18n("Close"));

    button_box.append(&save_button);
    button_box.append(&test_button);
    button_box.append(&close_button);

    let spacer = gtk::Box::builder().vexpand(true).build();

    content.append(&intro);
    content.append(&form);
    content.append(&warning_label);
    content.append(&spacer);
    content.append(&status_label);
    content.append(&button_box);
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&content));
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

    endpoint_entry.connect_changed({
        let endpoint_entry = endpoint_entry.clone();
        let model_entry = model_entry.clone();
        let warning_label = warning_label.clone();
        let rewrite_mode_combo = rewrite_mode_combo.clone();
        let variants_spin = variants_spin.clone();
        move |_| {
            let draft = build_config(
                &endpoint_entry,
                &model_entry,
                &variants_spin,
                &rewrite_mode_combo,
            );
            warning_label.set_label(draft.endpoint_warning().as_deref().unwrap_or(""));
        }
    });

    save_button.connect_clicked({
        let endpoint_entry = endpoint_entry.clone();
        let model_entry = model_entry.clone();
        let rewrite_mode_combo = rewrite_mode_combo.clone();
        let shared_config = shared_config.clone();
        let status_label = status_label.clone();
        let toast_overlay = toast_overlay.clone();
        let variants_spin = variants_spin.clone();
        let warning_label = warning_label.clone();
        move |_| {
            let config = build_config(
                &endpoint_entry,
                &model_entry,
                &variants_spin,
                &rewrite_mode_combo,
            );

            match config.save() {
                Ok(()) => {
                    warning_label.set_label(config.endpoint_warning().as_deref().unwrap_or(""));
                    status_label.set_label(&i18n("Saved!"));
                    *shared_config.borrow_mut() = config;
                    toast_overlay.add_toast(adw::Toast::new(&i18n("Saved!")));
                }
                Err(err) => {
                    status_label.set_label(&err.user_message());
                }
            }
        }
    });

    test_button.connect_clicked({
        let endpoint_entry = endpoint_entry.clone();
        let model_entry = model_entry.clone();
        let rewrite_mode_combo = rewrite_mode_combo.clone();
        let status_label = status_label.clone();
        let variants_spin = variants_spin.clone();
        move |_| {
            let config = build_config(
                &endpoint_entry,
                &model_entry,
                &variants_spin,
                &rewrite_mode_combo,
            );

            if let Err(err) = config.validate() {
                status_label.set_label(&err.user_message());
                return;
            }

            status_label.set_label(&i18n("Checking connection…"));
            let endpoint = config.endpoint;
            let status_label_for_task = status_label.clone();
            glib::MainContext::default().spawn_local(async move {
                let message =
                    match gio::spawn_blocking(move || {
                        match OllamaClient::check_endpoint(&endpoint) {
                            Ok(count) => {
                                i18n("Connected! Found {count} model(s) installed.")
                                    .replace("{count}", &count.to_string())
                            }
                            Err(err) => err.user_message(),
                        }
                    })
                    .await
                    {
                        Ok(message) => message,
                        Err(_) => i18n("Something went wrong. Please try again."),
                    };

                status_label_for_task.set_label(&message);
            });
        }
    });

    close_button.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });

    window.present();
}

fn build_config(
    endpoint_entry: &gtk::Entry,
    model_entry: &gtk::Entry,
    variants_spin: &gtk::SpinButton,
    rewrite_mode_combo: &gtk::ComboBoxText,
) -> AppConfig {
    AppConfig {
        endpoint: endpoint_entry.text().to_string(),
        model: model_entry.text().to_string(),
        variant_count: variants_spin.value_as_int() as u8,
        default_rewrite_mode: rewrite_mode_combo
            .active_id()
            .map(|mode| mode.to_string())
            .unwrap_or_else(|| "clarity".to_string()),
    }
}
