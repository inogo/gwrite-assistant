use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc::{self, TryRecvError},
    time::Duration,
};

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::{
    config::AppConfig,
    error::AppError,
    i18n::i18n,
    llm::{CancelToken, LlmClient, RewriteService},
    model::REWRITE_STYLES,
    services::clipboard,
};

#[derive(Clone)]
struct ActiveRequest {
    id: u64,
    cancel: CancelToken,
}

#[derive(Clone)]
struct RewriteController {
    app: adw::Application,
    window: adw::ApplicationWindow,
    style_dropdown: gtk::DropDown,
    source_view: gtk::TextView,
    result_view: gtk::TextView,
    status_label: gtk::Label,
    toast_overlay: adw::ToastOverlay,
    copy_button: gtk::Button,
    rewrite_button: gtk::Button,
    shared_config: Rc<RefCell<AppConfig>>,
    current_result: Rc<RefCell<Option<String>>>,
    active_request: Rc<RefCell<Option<ActiveRequest>>>,
    next_request_id: Rc<Cell<u64>>,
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
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(18)
        .margin_end(18)
        .build();

    let header = adw::HeaderBar::new();

    let settings_button = gtk::Button::builder()
        .icon_name("preferences-system-symbolic")
        .tooltip_text(i18n("Settings"))
        .build();
    settings_button.add_css_class("flat");
    header.pack_end(&settings_button);

    let status_label = gtk::Label::new(Some(&i18n("Starting…")));
    status_label.set_wrap(true);
    status_label.set_xalign(0.0);

    let style_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();

    let style_label = gtk::Label::new(Some(&i18n("Style")));
    style_label.set_xalign(0.0);

    let style_dropdown = gtk::DropDown::from_strings(REWRITE_STYLES);
    let default_idx = REWRITE_STYLES
        .iter()
        .position(|s| *s == default_style)
        .unwrap_or(0);
    style_dropdown.set_selected(default_idx as u32);
    style_dropdown.set_hexpand(true);

    style_row.append(&style_label);
    style_row.append(&style_dropdown);

    let source_heading = gtk::Label::new(Some(&i18n("Your text")));
    source_heading.set_xalign(0.0);
    source_heading.add_css_class("heading");
    source_heading.set_margin_bottom(6);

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
    result_heading.set_margin_bottom(6);

    let result_scroller = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .min_content_height(120)
        .build();
    result_scroller.add_css_class("card");

    let result_view = gtk::TextView::builder()
        .editable(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(8)
        .right_margin(8)
        .top_margin(8)
        .bottom_margin(8)
        .build();
    result_scroller.set_child(Some(&result_view));

    let rewrite_button = gtk::Button::with_label(&i18n("Rewrite"));
    rewrite_button.add_css_class("suggested-action");

    let copy_button = gtk::Button::with_label(&i18n("Copy"));
    copy_button.set_sensitive(false);

    let action_bar = gtk::ActionBar::new();
    action_bar.pack_start(&rewrite_button);
    action_bar.pack_end(&copy_button);

    content.append(&status_label);
    content.append(&style_row);
    content.append(&source_heading);
    content.append(&source_scroller);
    content.append(&result_heading);
    content.append(&result_scroller);
    let clamp = adw::Clamp::builder()
        .maximum_size(600)
        .child(&content)
        .build();

    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&clamp));
    toolbar_view.add_bottom_bar(&action_bar);
    toast_overlay.set_child(Some(&toolbar_view));
    window.set_content(Some(&toast_overlay));

    let controller_state = RewriteController {
        app: app.clone(),
        window: window.clone(),
        style_dropdown: style_dropdown.clone(),
        source_view: source_view.clone(),
        result_view: result_view.clone(),
        status_label: status_label.clone(),
        toast_overlay: toast_overlay.clone(),
        copy_button: copy_button.clone(),
        rewrite_button: rewrite_button.clone(),
        shared_config: shared_config.clone(),
        current_result: Rc::new(RefCell::new(None)),
        active_request: Rc::new(RefCell::new(None)),
        next_request_id: Rc::new(Cell::new(0)),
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
        window.connect_close_request(move |_| {
            cancel_active_request(&controller_state);
            glib::Propagation::Proceed
        });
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
            if controller_state.active_request.borrow().is_some() {
                cancel_rewrite(&controller_state);
            } else {
                run_rewrite(&controller_state);
            }
        });
    }

    {
        let controller_state = controller_state.clone();
        style_dropdown.connect_selected_notify(move |_| {
            if !text_view_content(&controller_state.source_view)
                .trim()
                .is_empty()
            {
                run_rewrite(&controller_state);
            }
        });
    }

    {
        let controller_state = controller_state.clone();
        let fired = Rc::new(Cell::new(false));
        // Use is_active_notify rather than connect_map so the clipboard read
        // happens after the Wayland compositor transfers focus.  connect_map
        // fires while the window is still being drawn, before focus arrives,
        // and primary-selection reads fail at that point.  The fired flag
        // makes this a one-shot; is_active() skips the focus-loss firing.
        window.connect_is_active_notify(move |win| {
            if win.is_active() && !fired.get() {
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

fn set_status(label: &gtk::Label, text: &str, dim: bool) {
    label.set_label(text);
    if dim {
        label.add_css_class("dim-label");
    } else {
        label.remove_css_class("dim-label");
    }
}

fn update_button_emphasis(controller: &RewriteController) {
    let has_result = controller.current_result.borrow().is_some();
    if has_result {
        controller
            .rewrite_button
            .remove_css_class("suggested-action");
        controller.copy_button.add_css_class("suggested-action");
    } else {
        controller.rewrite_button.add_css_class("suggested-action");
        controller.copy_button.remove_css_class("suggested-action");
    }
}

fn clear_result_view(controller: &RewriteController) {
    controller.current_result.borrow_mut().take();
    set_text_view_content(&controller.result_view, "");
    controller.copy_button.set_sensitive(false);
    update_button_emphasis(controller);
}

fn start_initial_load(controller: &RewriteController) {
    clear_result_view(controller);
    set_text_view_content(&controller.source_view, "");
    controller.rewrite_button.set_sensitive(false);
    controller.style_dropdown.set_sensitive(false);
    controller.source_view.set_sensitive(false);
    set_status(&controller.status_label, &i18n("Reading your text…"), false);

    let controller = controller.clone();

    glib::MainContext::default().spawn_local(async move {
        match clipboard::read_selected_text().await {
            Ok(input) => {
                if !input.trim().is_empty() {
                    set_text_view_content(&controller.source_view, &input);
                    controller.rewrite_button.set_sensitive(true);
                    controller.style_dropdown.set_sensitive(true);
                    controller.source_view.set_sensitive(true);
                    run_rewrite(&controller);
                    return;
                }
                set_status(
                    &controller.status_label,
                    &i18n("Edit your text, choose a style, then click Rewrite or press Ctrl+Enter."),
                    false,
                );
            }
            Err(err) => {
                set_status(
                    &controller.status_label,
                    &i18n("Type or paste your text, choose a style, then click Rewrite or press Ctrl+Enter."),
                    false,
                );
                controller
                    .toast_overlay
                    .add_toast(adw::Toast::new(&err.user_message()));
            }
        }

        controller.rewrite_button.set_sensitive(true);
        controller.style_dropdown.set_sensitive(true);
        controller.source_view.set_sensitive(true);
    });
}

fn active_style(controller: &RewriteController) -> String {
    let idx = controller.style_dropdown.selected() as usize;
    REWRITE_STYLES
        .get(idx)
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            controller
                .shared_config
                .borrow()
                .default_rewrite_mode
                .clone()
        })
}

fn is_active_request(controller: &RewriteController, id: u64) -> bool {
    controller
        .active_request
        .borrow()
        .as_ref()
        .is_some_and(|active| active.id == id)
}

fn cancel_active_request(controller: &RewriteController) {
    if let Some(active) = controller.active_request.borrow_mut().take() {
        active.cancel.cancel();
    }
}

fn set_busy(controller: &RewriteController, busy: bool) {
    if busy {
        controller.rewrite_button.set_label(&i18n("Cancel"));
        controller
            .rewrite_button
            .remove_css_class("suggested-action");
        controller.rewrite_button.set_sensitive(true);
    } else {
        controller.rewrite_button.set_label(&i18n("Rewrite"));
        update_button_emphasis(controller);
    }
    // Style stays enabled while rewriting so picking another style can supersede.
    controller.style_dropdown.set_sensitive(true);
    controller.source_view.set_sensitive(!busy);
    controller
        .copy_button
        .set_sensitive(!busy && controller.current_result.borrow().is_some());
}

fn cancel_rewrite(controller: &RewriteController) {
    cancel_active_request(controller);
    clear_result_view(controller);
    set_busy(controller, false);
    set_status(
        &controller.status_label,
        &i18n("Cancelled — edit your text or click Rewrite."),
        true,
    );
}

fn run_rewrite(controller: &RewriteController) {
    let input = text_view_content(&controller.source_view);
    if input.trim().is_empty() {
        set_status(
            &controller.status_label,
            &i18n("Enter some text to rewrite first."),
            false,
        );
        return;
    }

    // A new rewrite supersedes any in-flight request.
    cancel_active_request(controller);

    let request_id = controller.next_request_id.get().wrapping_add(1);
    controller.next_request_id.set(request_id);
    let cancel = CancelToken::new();
    *controller.active_request.borrow_mut() = Some(ActiveRequest {
        id: request_id,
        cancel: cancel.clone(),
    });

    set_busy(controller, true);
    clear_result_view(controller);
    set_status(&controller.status_label, &i18n("Rewriting…"), false);

    let rewrite_mode = active_style(controller);
    let config = controller.shared_config.borrow().clone();
    let controller = controller.clone();
    let (tx, rx) = mpsc::channel::<String>();

    glib::MainContext::default().spawn_local(async move {
        let config_for_request = config.clone();
        let cancel_for_worker = cancel.clone();
        let result = gio::spawn_blocking(move || {
            let client = LlmClient;
            client.rewrite(
                &input,
                &rewrite_mode,
                &config_for_request,
                &cancel_for_worker,
                &mut |chunk| {
                    let _ = tx.send(chunk.to_string());
                },
            )
        });

        loop {
            match rx.try_recv() {
                Ok(text) => {
                    if is_active_request(&controller, request_id) {
                        set_text_view_content(&controller.result_view, &text);
                    }
                }
                Err(TryRecvError::Empty) => {
                    glib::timeout_future(Duration::from_millis(40)).await;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        }

        if !is_active_request(&controller, request_id) {
            return;
        }

        match result.await {
            Ok(Ok(rewrite)) => {
                set_text_view_content(&controller.result_view, &rewrite.text);
                *controller.current_result.borrow_mut() = Some(rewrite.text);
                *controller.active_request.borrow_mut() = None;
                update_button_emphasis(&controller);
                set_status(
                    &controller.status_label,
                    &i18n("Ready — copy the result or try another style."),
                    true,
                );
                set_busy(&controller, false);
            }
            Ok(Err(AppError::Cancelled)) => {
                // Cancel, supersede, or window close normally resets the UI first.
                // If this request is still marked active, clear the partial result.
                if is_active_request(&controller, request_id) {
                    *controller.active_request.borrow_mut() = None;
                    clear_result_view(&controller);
                    set_busy(&controller, false);
                }
            }
            Ok(Err(err)) => {
                *controller.active_request.borrow_mut() = None;
                clear_result_view(&controller);
                set_status(&controller.status_label, &err.user_message(), false);
                controller
                    .toast_overlay
                    .add_toast(adw::Toast::new(&i18n("Something went wrong.")));
                set_busy(&controller, false);
            }
            Err(_) => {
                *controller.active_request.borrow_mut() = None;
                clear_result_view(&controller);
                set_status(
                    &controller.status_label,
                    &i18n("Something went wrong. Please try again."),
                    false,
                );
                controller
                    .toast_overlay
                    .add_toast(adw::Toast::new(&i18n("Something went wrong.")));
                set_busy(&controller, false);
            }
        }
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
