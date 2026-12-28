//! The login screen on one screen. It looks like the lock screen: the widgets
//! have the names they have in `session/lock/lock.ui`, and the same generated
//! CSS. Every screen shows all of it, with the same text in the field, so
//! there's a place to type whichever screens come and go.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::account_view;
use lux_shell::layouts;
use lux_shell::logind::{self, ACTIONS, Can};

use crate::login::{Field, Login, Who};

/// What only the login screen has. What stands on the picture itself has white text
/// and dark fills, as the picture is darkened.
pub const CSS: &str = "
.lux-face,
.lux-plain,
.lux-corner > button,
.lux-corner > dropdown > button {
  --fill: rgb(23 23 23 / 40%);
  --fill-active: rgb(23 23 23 / 60%);
  background: none;
  box-shadow: none;
  color: #ffffff;
}
.lux-plain {
  background: var(--fill);
}
.lux-face:hover,
.lux-corner > button:hover,
.lux-corner > dropdown > button:hover {
  background: var(--fill);
}
.lux-plain:hover,
.lux-face:active,
.lux-corner > button:active,
.lux-corner > dropdown > button:active {
  background: var(--fill-active);
}
.lux-plain:active {
  background: rgb(23 23 23 / 80%);
}
.lux-face:focus:focus-visible,
.lux-plain:focus:focus-visible,
.lux-corner > button:focus:focus-visible,
.lux-corner > dropdown > button:focus:focus-visible {
  outline: 2px solid #ffffff;
  outline-offset: -2px;
}
/* Whoever isn't chosen, of several. Not the names' color: they stay readable. */
.lux-face:not(.lux-chosen) #user-label {
  font-weight: 500;
}
.lux-face:not(.lux-chosen):not(:hover) #avatar {
  opacity: 0.45;
}
.lux-plain,
.lux-corner > button,
.lux-corner > dropdown > button {
  font-size: 0.955rem;
  font-weight: 600;
  text-shadow: 0 0 2px rgb(0 0 0 / 35%), 0 1px 5px rgb(0 0 0 / 65%);
  -gtk-icon-shadow: 0 0 2px rgb(0 0 0 / 35%), 0 1px 5px rgb(0 0 0 / 65%);
}
.lux-plain {
  min-height: 30px;
  margin-top: 32px;
  padding: 0 14px;
  border-radius: 9px;
}
.lux-corner {
  margin: 16px;
}
.lux-corner > button,
.lux-corner > dropdown > button {
  min-width: 36px;
  min-height: 36px;
  padding: 0;
  border-radius: 12px;
}
.lux-corner > button.text-button,
.lux-corner > dropdown > button {
  padding: 0 12px;
}
";

pub fn open(app: &adw::Application, monitor: &gdk::Monitor, login: &Rc<Login>) -> gtk::Window {
    let window = gtk::Window::new();
    window.set_application(Some(app));
    window.init_layer_shell();
    window.set_namespace(Some("lux-greeter"));
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Overlay);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    // No user's choice yet, so it's the system's default format.
    let time = account_view::time();
    let (body, entry) = body(login);
    let overlay = account_view::screen(&login.backdrop, &time, &body);
    overlay.add_overlay(&choices(login));
    overlay.add_overlay(&power(login));
    window.set_child(Some(&overlay));

    // Super+Shift+Space changes the layout, as on the lock screen.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        login,
        move |_, key, _, held| {
            let wanted = gdk::ModifierType::SUPER_MASK | gdk::ModifierType::SHIFT_MASK;
            if key == gdk::Key::space && held.contains(wanted) {
                login.next_layout();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    window.add_controller(keys);
    // What was typed on another screen is in the field already: go on after it,
    // instead of replacing it with the next key.
    entry.grab_focus_without_selecting();
    entry.set_position(-1);
    window.present();
    window
}

/// Take everything away but the picture.
pub fn leave_picture(window: &gtk::Window) {
    let overlay = window.child().and_downcast::<gtk::Overlay>();
    let Some(overlay) = overlay else { return };
    let picture = overlay.child();
    let mut child = overlay.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        widget.set_visible(Some(&widget) == picture.as_ref());
    }
}

/// Who, the text field and what there is to say, and the text field alone.
fn body(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_widget_name("body");
    body.append(&people(login));

    // Someone who isn't in the list.
    let other = account_view::face("", None);
    other.add_css_class("lux-account");
    other.set_halign(gtk::Align::Center);
    login.state.show_on(&other, |other, state| {
        let name = match &state.who {
            Who::Listed(_) => return other.set_visible(false),
            Who::Typed(name) => name,
            Who::Unknown => "Log In",
        };
        other.set_visible(true);
        if let Some(label) = other.last_child().and_downcast::<gtk::Label>() {
            label.set_label(name);
        }
    });
    body.append(&other);

    let (field, entry) = field(login);
    body.append(&field);

    let notice = account_view::notice();
    login.state.show_on(&notice, |notice, state| {
        account_view::tell(notice, &state.notice)
    });
    // How a finger does it, for who has one enrolled.
    let hint = gtk::Label::new(Some("Or press Enter to use your fingerprint"));
    hint.set_widget_name("warning-label");
    login.state.show_on(&hint, |hint, state| {
        let empty = state.field == Field::Password && state.notice.is_empty();
        hint.set_visible(state.finger && empty);
    });
    // Room for both, so that the field stays where it is when they show.
    let said = gtk::Box::new(gtk::Orientation::Vertical, 0);
    said.set_widget_name("said");
    said.append(&notice);
    said.append(&hint);
    said.append(&account_view::caps_lock(&entry));
    body.append(&said);

    if !login.people.is_empty() {
        let switch = gtk::Button::new();
        switch.add_css_class("lux-plain");
        switch.set_halign(gtk::Align::Center);
        login.state.show_on(&switch, |switch, state| {
            let listed = matches!(state.who, Who::Listed(_));
            switch.set_label(if listed { "Other User…" } else { "Back" });
        });
        let login = Rc::clone(login);
        switch.connect_clicked(move |_| {
            let listed = matches!(login.state.get().who, Who::Listed(_));
            login.choose(if listed { Who::Unknown } else { Who::Listed(0) });
        });
        body.append(&switch);
    }
    (body, entry)
}

/// The listed people side by side, to click or to go through with the arrow
/// keys.
fn people(login: &Rc<Login>) -> gtk::ScrolledWindow {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.set_halign(gtk::Align::Center);
    for (index, person) in login.people.iter().enumerate() {
        let face = account_view::face(&person.name, person.picture.as_ref());
        if login.people.len() == 1 {
            face.add_css_class("lux-account");
            row.append(&face);
            continue;
        }
        let button = gtk::Button::new();
        button.add_css_class("lux-face");
        button.add_css_class("lux-account");
        button.set_child(Some(&face));
        button.update_property(&[gtk::accessible::Property::Label(&person.name)]);
        login.state.show_on(&button, move |button, state| {
            if state.who == Who::Listed(index) {
                button.add_css_class("lux-chosen");
                show_in_row(button);
            } else {
                button.remove_css_class("lux-chosen");
            }
        });
        let login = Rc::clone(login);
        button.connect_clicked(move |_| login.choose(Who::Listed(index)));
        row.append(&button);
    }
    let scrolled = gtk::ScrolledWindow::new();
    // It scrolls, without a scrollbar over the names.
    scrolled.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
    scrolled.set_focusable(false);
    scrolled.set_propagate_natural_width(true);
    scrolled.set_max_content_width(900);
    scrolled.set_child(Some(&row));
    login.state.show_on(&scrolled, |scrolled, state| {
        scrolled.set_visible(matches!(state.who, Who::Listed(_)));
    });
    scrolled
}

/// Scroll the row of accounts, where they don't all fit, to one of them.
fn show_in_row(button: &gtk::Button) {
    // Once they have their places.
    let button = button.clone();
    glib::idle_add_local_once(move || {
        let view = button.ancestor(gtk::ScrolledWindow::static_type());
        let view = view.and_downcast::<gtk::ScrolledWindow>();
        let bounds = button.parent().and_then(|row| button.compute_bounds(&row));
        if let (Some(view), Some(bounds)) = (view, bounds) {
            let (start, wide) = (f64::from(bounds.x()), f64::from(bounds.width()));
            view.hadjustment().clamp_page(start, start + wide);
        }
    });
}

fn field(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let (pill, entry, button) = account_view::field(&login.typed);
    entry.connect_activate(glib::clone!(
        #[strong]
        login,
        move |_| login.submit()
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        login,
        move |_, key, _, _| {
            match key {
                gdk::Key::Up => login.step(-1),
                gdk::Key::Down => login.step(1),
                gdk::Key::Escape => login.back(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    entry.add_controller(keys);

    button.connect_clicked(glib::clone!(
        #[strong]
        login,
        move |_| login.submit()
    ));

    login.state.show_on(&entry, |entry, state| {
        let (label, shown) = match &state.field {
            Field::Name => ("User Name", true),
            Field::Password => ("Enter password", false),
            Field::Question { secret, text } => (text.trim().trim_end_matches(':'), !secret),
            Field::Busy => ("Logging In…", true),
        };
        entry.set_placeholder_text(Some(label));
        entry.update_property(&[gtk::accessible::Property::Label(label)]);
        account_view::show_typed(entry, shown);
        // Not insensitive, which would lose the focus.
        entry.set_editable(state.field != Field::Busy);
        entry.grab_focus_without_selecting();
    });
    login.state.show_on(&button, |button, state| {
        button.set_sensitive(state.field != Field::Busy);
        let label = match state.field {
            Field::Password => "Log In",
            _ => "Continue",
        };
        button.set_tooltip_text(Some(label));
    });
    (pill, entry)
}

/// The desktop and the keyboard layout, each only where there are several.
fn choices(login: &Rc<Login>) -> gtk::Box {
    let corner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    corner.add_css_class("lux-corner");
    corner.set_halign(gtk::Align::Start);
    corner.set_valign(gtk::Align::End);
    if login.sessions.len() > 1 {
        let names: Vec<_> = login.sessions.iter().map(|it| it.name.as_str()).collect();
        let menu = gtk::DropDown::from_strings(&names);
        menu.set_tooltip_text(Some("Desktop"));
        login.state.show_on(&menu, |menu, state| {
            menu.set_selected(state.session as u32);
        });
        let login = Rc::clone(login);
        menu.connect_selected_notify(move |menu| login.choose_session(menu.selected() as usize));
        corner.append(&menu);
    }
    if login.layouts.len() > 1 {
        let button = gtk::Button::with_label("");
        let all = login.layouts.clone();
        login.layout.show_on(&button, move |button, active| {
            button.set_label(&layouts::short(&all, *active));
            let name = layouts::full(&all[*active]);
            button.set_tooltip_text(Some(&format!("Keyboard: {name}")));
        });
        let login = Rc::clone(login);
        button.connect_clicked(move |_| login.next_layout());
        corner.append(&button);
    }
    corner
}

fn power(login: &Rc<Login>) -> gtk::Box {
    let corner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    corner.add_css_class("lux-corner");
    corner.set_halign(gtk::Align::End);
    corner.set_valign(gtk::Align::End);
    for action in &ACTIONS {
        let button = gtk::Button::from_icon_name(action.icon);
        button.set_tooltip_text(Some(action.label));
        button.update_property(&[gtk::accessible::Property::Label(action.label)]);
        let login = Rc::clone(login);
        button.connect_clicked(move |_| login.power(action));
        corner.append(&button);
        // Not where the computer can't, as many can't suspend.
        glib::spawn_future_local(async move {
            if let Ok(Can::Missing) = logind::can(action).await {
                button.set_visible(false);
            }
        });
    }
    corner
}
