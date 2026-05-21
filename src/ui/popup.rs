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
    model::REWRITE_STYLES,
    services::clipboard,
};

#[derive(Clone)]
struct RewriteController {
    app: adw::Application,
    window: adw::ApplicationWindow,
    style_combo: gtk::ComboBoxText,
    source_view: gtk::TextView,
    result_view: gtk::TextView,
    status_label: gtk::Label,
    warning_label: gtk::Label,
    toast_overlay: adw::ToastOverlay,
    copy_button: gtk::Button,
    rewrite_button: gtk::Button,
    shared_config: Rc<RefCell<AppConfig>>,
    current_result: Rc<RefCell<Option<String>>>,
    rewriting: Rc<Cell<bool>>,
}

pub fn present(app: &adw::Application, shared_config: Rc<RefCell<AppConfig>>) {
    let default_style = shared_config.borrow().default_rewrite_mode.clone();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(i18n("Rewrite Selection"))
        .default_width(620)
        .default_height(520)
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

    let warning_label = gtk::Label::new(shared_config.borrow().endpoint_warning().as_deref());
    warning_label.set_wrap(true);
    warning_label.set_xalign(0.0);
    warning_label.add_css_class("warning");

    let style_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();

    let style_label = gtk::Label::new(Some(&i18n("Style")));
    style_label.set_xalign(0.0);

    let style_combo = gtk::ComboBoxText::new();
    for mode in REWRITE_STYLES {
        style_combo.append(Some(mode), mode);
    }
    style_combo.set_active_id(Some(&default_style));
    style_combo.set_hexpand(true);

    style_row.append(&style_label);
    style_row.append(&style_combo);

    let source_heading = gtk::Label::new(Some(&i18n("Your text")));
    source_heading.set_xalign(0.0);
    source_heading.add_css_class("heading");

    let source_scroller = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .min_content_height(120)
        .build();

    let source_view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(8)
        .right_margin(8)
        .top_margin(8)
        .bottom_margin(8)
        .build();
    source_scroller.set_child(Some(&source_view));

    let result_heading = gtk::Label::new(Some(&i18n("Result")));
    result_heading.set_xalign(0.0);
    result_heading.add_css_class("heading");

    let result_scroller = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .min_content_height(120)
        .build();

    let result_view = gtk::TextView::builder()
        .editable(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(8)
        .right_margin(8)
        .top_margin(8)
        .bottom_margin(8)
        .build();
    result_scroller.set_child(Some(&result_view));

    let button_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();

    let rewrite_button = gtk::Button::with_label(&i18n("Rewrite"));
    rewrite_button.add_css_class("suggested-action");

    let copy_button = gtk::Button::with_label(&i18n("Copy"));
    copy_button.set_sensitive(false);

    let settings_button = gtk::Button::with_label(&i18n("Settings"));
    let close_button = gtk::Button::with_label(&i18n("Close"));

    button_box.append(&rewrite_button);
    button_box.append(&copy_button);
    button_box.append(&settings_button);
    button_box.append(&close_button);

    content.append(&status_label);
    content.append(&warning_label);
    content.append(&style_row);
    content.append(&source_heading);
    content.append(&source_scroller);
    content.append(&result_heading);
    content.append(&result_scroller);
    content.append(&button_box);
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&content));
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

    let controller_state = RewriteController {
        app: app.clone(),
        window: window.clone(),
        style_combo: style_combo.clone(),
        source_view: source_view.clone(),
        result_view: result_view.clone(),
        status_label: status_label.clone(),
        warning_label: warning_label.clone(),
        toast_overlay: toast_overlay.clone(),
        copy_button: copy_button.clone(),
        rewrite_button: rewrite_button.clone(),
        shared_config: shared_config.clone(),
        current_result: Rc::new(RefCell::new(None)),
        rewriting: Rc::new(Cell::new(false)),
    };

    {
        let controller_state = controller_state.clone();
        copy_button.connect_clicked(move |_| {
            if let Some(text) = controller_state.current_result.borrow().clone() {
                accept_result(
                    &controller_state.app,
                    &controller_state.toast_overlay,
                    &controller_state.window,
                    &text,
                );
            }
        });
    }

    {
        let window_for_keys = window.clone();
        let controller = gtk::EventControllerKey::new();
        controller.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                window_for_keys.close();
                return glib::Propagation::Stop;
            }

            glib::Propagation::Proceed
        });
        window.add_controller(controller);
    }

    {
        let controller_state = controller_state.clone();
        let key_controller = gtk::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        key_controller.connect_key_pressed(move |_, key, _, state| {
            if state.contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            {
                run_rewrite(&controller_state);
                return glib::Propagation::Stop;
            }

            glib::Propagation::Proceed
        });
        source_view.add_controller(key_controller);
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
        rewrite_button.connect_clicked(move |_| {
            run_rewrite(&controller_state);
        });
    }

    {
        let controller_state = controller_state.clone();
        style_combo.connect_changed(move |_| {
            if !text_view_content(&controller_state.source_view)
                .trim()
                .is_empty()
            {
                run_rewrite(&controller_state);
            }
        });
    }

    close_button.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });

    {
        let controller_state = controller_state.clone();
        let fired = Rc::new(Cell::new(false));
        window.connect_is_active_notify(move |_| {
            if !fired.get() {
                fired.set(true);
                start_initial_load(&controller_state);
            }
        });
    }

    window.present();
}

fn text_view_content(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    let start = buffer.start_iter();
    let end = buffer.end_iter();
    buffer.text(&start, &end, false).to_string()
}

fn set_text_view_content(view: &gtk::TextView, text: &str) {
    let buffer = view.buffer();
    buffer.set_text(text);
}

fn clear_result_view(controller: &RewriteController) {
    controller.current_result.borrow_mut().take();
    set_text_view_content(&controller.result_view, "");
    controller.copy_button.set_sensitive(false);
}

fn start_initial_load(controller: &RewriteController) {
    clear_result_view(controller);
    set_text_view_content(&controller.source_view, "");
    controller.rewrite_button.set_sensitive(false);
    controller.style_combo.set_sensitive(false);
    controller.source_view.set_sensitive(false);
    controller.warning_label.set_label(
        controller
            .shared_config
            .borrow()
            .endpoint_warning()
            .as_deref()
            .unwrap_or(""),
    );
    controller
        .status_label
        .set_label(&i18n("Reading your text…"));

    let controller = controller.clone();

    glib::MainContext::default().spawn_local(async move {
        match clipboard::read_selected_text().await {
            Ok(input) => {
                if !input.trim().is_empty() {
                    set_text_view_content(&controller.source_view, &input);
                    controller.rewrite_button.set_sensitive(true);
                    controller.style_combo.set_sensitive(true);
                    controller.source_view.set_sensitive(true);
                    run_rewrite(&controller);
                    return;
                }
                controller.status_label.set_label(&i18n(
                    "Edit your text, choose a style, then click Rewrite or press Ctrl+Enter.",
                ));
            }
            Err(err) => {
                controller.status_label.set_label(&i18n(
                    "Type or paste your text, choose a style, then click Rewrite or press Ctrl+Enter.",
                ));
                controller
                    .toast_overlay
                    .add_toast(adw::Toast::new(&err.user_message()));
                controller.warning_label.set_label(
                    controller
                        .shared_config
                        .borrow()
                        .endpoint_warning()
                        .as_deref()
                        .unwrap_or(""),
                );
            }
        }

        controller.rewrite_button.set_sensitive(true);
        controller.style_combo.set_sensitive(true);
        controller.source_view.set_sensitive(true);
    });
}

fn active_style(controller: &RewriteController) -> String {
    controller
        .style_combo
        .active_id()
        .map(|mode| mode.to_string())
        .unwrap_or_else(|| {
            controller
                .shared_config
                .borrow()
                .default_rewrite_mode
                .clone()
        })
}

fn set_busy(controller: &RewriteController, busy: bool) {
    controller.rewriting.set(busy);
    controller.rewrite_button.set_sensitive(!busy);
    controller.style_combo.set_sensitive(!busy);
    controller.source_view.set_sensitive(!busy);
    controller
        .copy_button
        .set_sensitive(!busy && controller.current_result.borrow().is_some());
}

fn run_rewrite(controller: &RewriteController) {
    if controller.rewriting.get() {
        return;
    }

    let input = text_view_content(&controller.source_view);
    if input.trim().is_empty() {
        controller
            .status_label
            .set_label(&i18n("Enter some text to rewrite first."));
        return;
    }

    set_busy(controller, true);
    clear_result_view(controller);
    controller.status_label.set_label(&i18n("Rewriting…"));

    let rewrite_mode = active_style(controller);
    let config = controller.shared_config.borrow().clone();
    let controller = controller.clone();

    glib::MainContext::default().spawn_local(async move {
        let config_for_request = config.clone();
        let result = gio::spawn_blocking(move || {
            let client = OllamaClient;
            client.rewrite(&input, &rewrite_mode, &config_for_request)
        });

        match result.await {
            Ok(Ok(rewrite)) => {
                set_text_view_content(&controller.result_view, &rewrite.text);
                *controller.current_result.borrow_mut() = Some(rewrite.text);
                controller
                    .status_label
                    .set_label(&i18n("Ready — copy the result or try another style."));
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
        set_busy(&controller, false);
    });
}

fn accept_result(
    app: &adw::Application,
    toast_overlay: &adw::ToastOverlay,
    window: &adw::ApplicationWindow,
    text: &str,
) {
    match clipboard::write_text(text) {
        Ok(()) => {
            let notification = gio::Notification::new(&i18n("Copied!"));
            notification.set_body(Some(&i18n("Your rewritten text is ready to paste.")));
            app.send_notification(None, &notification);
            toast_overlay.add_toast(adw::Toast::new(&i18n("Copied!")));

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
