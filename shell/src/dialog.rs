//! A small dialog of the shell's own, over everything: a question with a
//! list of reasons, and a button that goes ahead. Escape is Cancel, which
//! also has the focus at first.

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use lux_shell::logind::Blocker;

/// The button that goes ahead: its label, and what it does.
pub type GoAhead<'a> = (&'a str, Box<dyn Fn()>);

/// Most reasons listed.
const MAX: usize = 4;

/// Show the dialog. Without `go_ahead` there's only a button to close it.
pub fn show(
    title: &str,
    text: &str,
    reasons: &[Blocker],
    go_ahead: Option<GoAhead>,
) -> gtk::Window {
    let (window, content) = window(title);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    content.append(&label(text, "lux-body", 6));
    for reason in reasons.iter().take(MAX) {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 1);
        row.add_css_class("lux-fill");
        row.append(&label(&reason.who, "heading", 1));
        if !reason.why.is_empty() {
            row.append(&label(&reason.why, "lux-dim", 3));
        }
        content.append(&row);
    }
    if reasons.len() > MAX {
        let more = format!("and {} more", reasons.len() - MAX);
        content.append(&label(&more, "lux-dim", 1));
    }

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    buttons.set_homogeneous(true);
    buttons.set_margin_top(6);
    let cancel = button(if go_ahead.is_some() {
        "Cancel"
    } else {
        "Close"
    });
    cancel.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.destroy()
    ));
    buttons.append(&cancel);
    if let Some((name, act)) = go_ahead {
        let go = button(name);
        go.add_css_class("destructive-action");
        go.connect_clicked(glib::clone!(
            #[weak]
            window,
            move |_| {
                // First: a password window has to come up over nothing.
                window.destroy();
                act();
            }
        ));
        buttons.append(&go);
    }
    content.append(&buttons);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        window,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                window.destroy();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    window.add_controller(keys);
    window.present();
    cancel.grab_focus();
    window
}

/// A window over everything that has the title, and the box for the rest. It takes
/// no keyboard yet.
pub fn window(title: &str) -> (gtk::Window, gtk::Box) {
    let window = gtk::Window::new();
    if let Some(app) = gio::Application::default().and_downcast::<gtk::Application>() {
        window.set_application(Some(&app));
    }
    window.set_title(Some(title));
    window.init_layer_shell();
    window.set_namespace(Some("lux-dialog"));
    window.add_css_class("lux-pane");
    window.set_layer(Layer::Overlay);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.add_css_class("lux-surface");
    content.add_css_class("lux-dialog");
    content.append(&label(title, "title-4", 2));
    window.set_child(Some(&content));
    (window, content)
}

pub fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("lux-button");
    button
}

/// At most `lines` long: some of the text comes from other programs.
pub fn label(text: &str, class: &str, lines: i32) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
    label.set_width_chars(1);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label.set_lines(lines);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}
