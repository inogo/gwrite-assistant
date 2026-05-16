use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::{
    config::AppConfig,
    i18n::i18n,
    llm::{RewriteService, ollama::OllamaClient},
    model::RewriteVariant,
    services::clipboard,
};

#[derive(Clone)]
struct RewriteController {
    app: adw::Application,
    window: adw::ApplicationWindow,
    list_box: gtk::ListBox,
    status_label: gtk::Label,
    source_label: gtk::Label,
    warning_label: gtk::Label,
    toast_overlay: adw::ToastOverlay,
    regenerate_button: gtk::Button,
    shared_config: Rc<RefCell<AppConfig>>,
    variants: Rc<RefCell<Vec<RewriteVariant>>>,
}

pub fn present(app: &adw::Application, shared_config: Rc<RefCell<AppConfig>>) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n("Rewrite Selection"))
        .default_width(620)
        .default_height(460)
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
        .build();

    let header = adw::HeaderBar::new();

    let status_label = gtk::Label::new(Some(&i18n("Starting…")));
    status_label.set_wrap(true);
    status_label.set_xalign(0.0);

    let source_label = gtk::Label::new(None);
    source_label.set_xalign(0.0);
    source_label.set_wrap(true);
    source_label.set_lines(2);
    source_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    source_label.add_css_class("dim-label");

    let warning_label = gtk::Label::new(shared_config.borrow().endpoint_warning().as_deref());
    warning_label.set_wrap(true);
    warning_label.set_xalign(0.0);
    warning_label.add_css_class("warning");

    let scroller = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .min_content_height(220)
        .build();

    let list_box = gtk::ListBox::new();
    list_box.set_selection_mode(gtk::SelectionMode::Single);
    list_box.add_css_class("boxed-list");
    scroller.set_child(Some(&list_box));

    let button_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();

    let regenerate_button = gtk::Button::with_label(&i18n("Try again"));
    let settings_button = gtk::Button::with_label(&i18n("Settings"));
    let close_button = gtk::Button::with_label(&i18n("Close"));

    button_box.append(&regenerate_button);
    button_box.append(&settings_button);
    button_box.append(&close_button);

    content.append(&status_label);
    content.append(&source_label);
    content.append(&warning_label);
    content.append(&scroller);
    content.append(&button_box);
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&content));
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

    let variants = Rc::new(RefCell::new(Vec::<RewriteVariant>::new()));
    let controller_state = RewriteController {
        app: app.clone(),
        window: window.clone(),
        list_box: list_box.clone(),
        status_label: status_label.clone(),
        source_label: source_label.clone(),
        warning_label: warning_label.clone(),
        toast_overlay: toast_overlay.clone(),
        regenerate_button: regenerate_button.clone(),
        shared_config: shared_config.clone(),
        variants: variants.clone(),
    };

    {
        let app = app.clone();
        let toast_overlay = toast_overlay.clone();
        let variants = variants.clone();
        let window = window.clone();
        list_box.connect_row_activated(move |_, row| {
            let index = row.index() as usize;
            if let Some(variant) = variants.borrow().get(index).cloned() {
                accept_variant(&app, &toast_overlay, &window, &variant);
            }
        });
    }

    {
        let app = app.clone();
        let list_box = list_box.clone();
        let toast_overlay = toast_overlay.clone();
        let variants = variants.clone();
        let window = window.clone();
        let controller = gtk::EventControllerKey::new();
        let window_for_keys = window.clone();
        let window_for_accept = window.clone();
        controller.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => {
                    window_for_keys.close();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if let Some(row) = list_box.selected_row() {
                        let index = row.index() as usize;
                        if let Some(variant) = variants.borrow().get(index).cloned() {
                            accept_variant(&app, &toast_overlay, &window_for_accept, &variant);
                            return glib::Propagation::Stop;
                        }
                    }
                }
                _ => {}
            }

            if let Some(digit) = key.to_unicode().and_then(|ch| ch.to_digit(10))
                && digit > 0
            {
                let index = digit as usize - 1;
                if let Some(row) = list_box.row_at_index(index as i32) {
                    list_box.select_row(Some(&row));
                    if let Some(variant) = variants.borrow().get(index).cloned() {
                        accept_variant(&app, &toast_overlay, &window_for_accept, &variant);
                        return glib::Propagation::Stop;
                    }
                }
            }

            glib::Propagation::Proceed
        });
        window.add_controller(controller);
    }

    {
        let app = app.clone();
        let shared_config = shared_config.clone();
        settings_button.connect_clicked(move |_| {
            super::settings::present(&app, shared_config.clone());
        });
    }

    {
        let controller_state = controller_state.clone();
        regenerate_button.clone().connect_clicked(move |_| {
            start_rewrite(&controller_state);
        });
    }

    close_button.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });

    // Trigger the first rewrite once the window has actually gained focus.
    // On Wayland the compositor only exposes clipboard data to a focused
    // surface, so we wait for the real focus event rather than guessing a
    // fixed timeout.
    {
        let controller_state = controller_state.clone();
        let fired = Rc::new(Cell::new(false));
        window.connect_is_active_notify(move |_| {
            if !fired.get() {
                fired.set(true);
                start_rewrite(&controller_state);
            }
        });
    }

    window.present();
}

fn start_rewrite(controller: &RewriteController) {
    clear_list_box(&controller.list_box);
    controller.variants.borrow_mut().clear();
    controller.source_label.set_label("");
    controller.regenerate_button.set_sensitive(false);
    controller.warning_label.set_label(
        controller
            .shared_config
            .borrow()
            .endpoint_warning()
            .as_deref()
            .unwrap_or(""),
    );
    controller.status_label.set_label(&i18n("Reading your text…"));

    let controller = controller.clone();

    glib::MainContext::default().spawn_local(async move {
        match clipboard::read_selected_text().await {
            Ok(input) => {
                if input.trim().is_empty() {
                    controller.status_label.set_label(
                        &i18n("The copied text is blank. Select or copy some actual content first."),
                    );
                    controller.regenerate_button.set_sensitive(true);
                    return;
                }

                controller.source_label.set_label(&input);
                controller.status_label.set_label(&i18n("Writing suggestions…"));
                let config = controller.shared_config.borrow().clone();
                let config_for_request = config.clone();
                let result = gio::spawn_blocking(move || {
                    let client = OllamaClient;
                    client.rewrite(&input, &config_for_request)
                });

                match result.await {
                    Ok(Ok(new_variants)) => {
                        populate_variants(&controller.list_box, &new_variants);
                        if let Some(row) = controller.list_box.row_at_index(0) {
                            controller.list_box.select_row(Some(&row));
                        }
                        controller.status_label.set_label(
                            &i18n("Pick a suggestion — click it, press Enter, or use keys 1–5."),
                        );
                        *controller.variants.borrow_mut() = new_variants;
                    }
                    Ok(Err(err)) => {
                        controller.status_label.set_label(&err.user_message());
                        controller
                            .toast_overlay
                            .add_toast(adw::Toast::new(&i18n("Something went wrong.")));
                    }
                    Err(_) => {
                        controller
                            .status_label
                            .set_label(&i18n("Something went wrong. Please try again."));
                        controller
                            .toast_overlay
                            .add_toast(adw::Toast::new(&i18n("Something went wrong.")));
                    }
                }

                controller
                    .warning_label
                    .set_label(config.endpoint_warning().as_deref().unwrap_or(""));
                controller.regenerate_button.set_sensitive(true);
            }
            Err(err) => {
                controller.status_label.set_label(&err.user_message());
                controller.warning_label.set_label(
                    controller
                        .shared_config
                        .borrow()
                        .endpoint_warning()
                        .as_deref()
                        .unwrap_or(""),
                );
                controller.regenerate_button.set_sensitive(true);
                let _ = (&controller.app, &controller.window);
            }
        }
    });
}

fn populate_variants(list_box: &gtk::ListBox, variants: &[RewriteVariant]) {
    clear_list_box(list_box);

    for (index, variant) in variants.iter().enumerate() {
        let row = gtk::ListBoxRow::new();
        row.set_activatable(true);
        row.set_selectable(true);

        let outer = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(10)
            .margin_end(10)
            .build();

        let title = gtk::Label::new(Some(&format!("{}. {}", index + 1, variant.style)));
        title.set_xalign(0.0);
        title.add_css_class("title-4");

        let body = gtk::Label::new(Some(&variant.preview()));
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_selectable(true);

        outer.append(&title);
        outer.append(&body);
        row.set_child(Some(&outer));
        list_box.append(&row);
    }
}

fn clear_list_box(list_box: &gtk::ListBox) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }
}

fn accept_variant(
    app: &adw::Application,
    toast_overlay: &adw::ToastOverlay,
    window: &adw::ApplicationWindow,
    variant: &RewriteVariant,
) {
    match clipboard::write_text(&variant.text) {
        Ok(()) => {
            let notification = gio::Notification::new(&i18n("Copied!"));
            notification.set_body(Some(&i18n("Your rewritten text is ready to paste.")));
            app.send_notification(None, &notification);
            toast_overlay.add_toast(adw::Toast::new(&i18n("Copied!")));

            // On Wayland the clipboard data is owned by the app process.
            // Hold the app alive briefly after the window closes so the
            // compositor's clipboard manager has time to claim ownership
            // before the process exits.
            let hold_guard = app.hold();
            glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                drop(hold_guard);
            });

            window.close();
        }
        Err(err) => {
            toast_overlay.add_toast(adw::Toast::new(&err.user_message()));
        }
    }
}
