//! The login screen on one screen. It looks like the lock screen: the widgets
//! have the names they have in `session/lock/lock.ui`, and the same generated
//! CSS. Every screen shows all of it, with the same text in the field, so
//! there's a place to type whichever screens come and go.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::clock_format::{self, twelve_hours};
use lux_shell::layouts;
use lux_shell::logind::{self, ACTIONS, Can};

use crate::backdrop;
use crate::login::{Field, Login, Who};
use crate::people::Person;

/// What the lock screen's CSS doesn't have. What stands on the picture itself has
/// white text and dark fills, as the picture is darkened.
pub const CSS: &str = "
.lux-veil {
  background: #000000;
}
.lux-face:not(.lux-card),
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
.lux-face:not(.lux-card):hover,
.lux-corner > button:hover,
.lux-corner > dropdown > button:hover {
  background: var(--fill);
}
.lux-plain:hover,
.lux-face:not(.lux-card):active,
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
.lux-face.lux-card:focus:focus-visible {
  outline-color: var(--accent-color);
}
#half-label {
  font-size: 36px;
  font-weight: 600;
  color: #ffffff;
  text-shadow: 0 0 2px rgb(0 0 0 / 35%), 0 1px 5px rgb(0 0 0 / 65%);
}
#avatar {
  -gtk-icon-size: 32px;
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
#input-field > text > placeholder {
  color: inherit;
  opacity: 0.75;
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

    let (time, (body, entry)) = (time(monitor), body(login));
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&backdrop::view(login)));
    overlay.add_overlay(&time);
    overlay.add_overlay(&body);
    // The time at the top, and who and the password 11/18 down, as in
    // session/lock/lock.ui, or higher where they wouldn't fit.
    let body_place = body.clone();
    overlay.connect_get_child_position(move |overlay, child| {
        let down = if *child == body_place {
            overlay.height() * 11 / 18
        } else if *child == time {
            0
        } else {
            return None;
        };
        let wide = child.preferred_size().1.width().min(overlay.width());
        let high = child.measure(gtk::Orientation::Vertical, wide).1;
        let x = (overlay.width() - wide) / 2;
        let y = down.min(overlay.height() - high - 16).max(0);
        Some(gdk::Rectangle::new(x, y, wide, high))
    });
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

/// Screens less wide have no room for AM or PM after the time.
const ROOM_FOR_HALF: i32 = 400;

/// The date and time, as on the lock screen, with AM or PM smaller after it. No
/// user's choice yet, so it's the system's default format.
fn time(monitor: &gdk::Monitor) -> gtk::Box {
    let twelve_hours = twelve_hours(&gio::Settings::new(clock_format::SCHEMA));
    let label = |name: &str| {
        let label = gtk::Label::new(None);
        label.set_widget_name(name);
        label
    };
    let (date, clock, half) = (
        label("date-label"),
        label("clock-label"),
        label("half-label"),
    );
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.set_halign(gtk::Align::Center);
    for label in [&clock, &half] {
        label.set_valign(gtk::Align::BaselineFill);
        line.append(label);
    }
    let info = gtk::Box::new(gtk::Orientation::Vertical, 0);
    info.set_widget_name("info-box");
    info.append(&date);
    info.append(&line);

    let labels = [&date, &clock, &half].map(|label| label.downgrade());
    let monitor = monitor.clone();
    let update = move || {
        let Ok(now) = glib::DateTime::now_local() else {
            return true;
        };
        let [date, clock, half] = formats(twelve_hours);
        let half = half.filter(|_| monitor.geometry().width() >= ROOM_FOR_HALF);
        for (label, format) in labels.iter().zip([date, clock, half]) {
            let Some(label) = label.upgrade() else {
                return false;
            };
            // Without a text it takes no room, nor the space before it.
            let text = format.and_then(|format| now.format(format).ok());
            let text = text.unwrap_or_default();
            label.set_visible(!text.is_empty());
            if label.label() != text {
                label.set_label(&text);
            }
        }
        true
    };
    update();
    glib::timeout_add_seconds_local(1, move || match update() {
        true => glib::ControlFlow::Continue,
        false => glib::ControlFlow::Break,
    });
    info
}

/// Of the date, the time, and AM or PM.
fn formats(twelve_hours: bool) -> [Option<&'static str>; 3] {
    let (clock, half) = match twelve_hours {
        true => ("%-I:%M", Some("%p")),
        false => ("%H:%M", None),
    };
    [Some("%A, %B %-d"), Some(clock), half]
}

/// Who, the text field and what there is to say, and the text field alone.
fn body(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_widget_name("body");
    body.append(&people(login));

    // Someone who isn't in the list.
    let other = face(None);
    other.add_css_class("lux-account");
    other.add_css_class("lux-card");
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

    let notice = gtk::Label::new(None);
    notice.set_widget_name("error-label");
    notice.set_wrap(true);
    notice.set_wrap_mode(pango::WrapMode::WordChar);
    notice.set_justify(gtk::Justification::Center);
    notice.set_max_width_chars(48);
    notice.set_lines(6);
    notice.set_ellipsize(pango::EllipsizeMode::End);
    login.state.show_on(&notice, |notice, state| {
        notice.set_visible(!state.notice.is_empty());
        if notice.label() != state.notice {
            notice.set_label(&state.notice);
            if !state.notice.is_empty() {
                notice.announce(&state.notice, gtk::AccessibleAnnouncementPriority::Medium);
            }
        }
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
    said.append(&caps_lock(&entry));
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
        let face = face(Some(person));
        if login.people.len() == 1 {
            face.add_css_class("lux-account");
            face.add_css_class("lux-card");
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
                button.add_css_class("lux-card");
                show_in_row(button);
            } else {
                button.remove_css_class("lux-card");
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

/// A picture over a name.
fn face(person: Option<&Person>) -> gtk::Box {
    let face = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let avatar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    avatar.set_widget_name("avatar");
    avatar.set_halign(gtk::Align::Center);
    avatar.set_overflow(gtk::Overflow::Hidden);
    if let Some(picture) = person.and_then(|person| person.picture.as_ref()) {
        let picture = gtk::Picture::for_paintable(picture);
        picture.set_content_fit(gtk::ContentFit::Cover);
        // No larger than the avatar, whatever the picture's own size.
        picture.set_size_request(56, 56);
        let clip = gtk::ScrolledWindow::new();
        clip.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
        clip.set_size_request(56, 56);
        clip.set_can_target(false);
        clip.set_focusable(false);
        picture.set_can_shrink(true);
        clip.set_child(Some(&picture));
        avatar.append(&clip);
    } else {
        let icon = gtk::Image::from_icon_name("avatar-default-symbolic");
        icon.set_vexpand(true);
        avatar.append(&icon);
    }
    face.append(&avatar);
    let label = gtk::Label::new(person.map(|person| person.name.as_str()));
    label.set_widget_name("user-label");
    label.set_ellipsize(pango::EllipsizeMode::End);
    // As wide as the account, whatever the name.
    label.set_max_width_chars(1);
    face.append(&label);
    face
}

fn field(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pill.set_widget_name("password");
    pill.set_halign(gtk::Align::Center);

    let entry = gtk::Entry::with_buffer(&login.typed);
    entry.set_widget_name("input-field");
    entry.set_hexpand(true);
    entry.set_width_chars(1);
    // greetd takes about 10 KB at once.
    entry.set_max_length(1000);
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

    let button = gtk::Button::from_icon_name("go-next-symbolic");
    button.set_widget_name("unlock-button");
    button.set_valign(gtk::Align::Center);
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
        entry.set_visibility(shown);
        entry.set_input_purpose(if shown {
            gtk::InputPurpose::FreeForm
        } else {
            gtk::InputPurpose::Password
        });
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
    pill.append(&entry);
    pill.append(&button);
    (pill, entry)
}

/// A warning while Caps Lock is on.
fn caps_lock(entry: &gtk::Entry) -> gtk::Label {
    let label = gtk::Label::new(Some("Caps Lock is on"));
    label.set_widget_name("warning-label");
    let update = glib::clone!(
        #[weak]
        label,
        move || {
            let seat = gdk::Display::default().and_then(|display| display.default_seat());
            let keyboard = seat.and_then(|seat| seat.keyboard());
            let on = keyboard.is_some_and(|keyboard| keyboard.is_caps_locked());
            label.set_visible(on);
        }
    );
    update();
    // The compositor tells the new state after the key itself, and when a
    // window gets the focus.
    let later = move || {
        update();
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), update.clone());
    };
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_released(glib::clone!(
        #[strong]
        later,
        move |_, _, _, _| later()
    ));
    entry.add_controller(keys);
    entry.connect_has_focus_notify(move |_| later());
    label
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_time() {
        let at = |hour, twelve_hours| {
            let time = glib::DateTime::from_utc(2026, 12, 26, hour, 5, 0.0).unwrap();
            let [_, clock, half] = formats(twelve_hours)
                .map(|format| format.map(|format| time.format(format).unwrap().to_string()));
            (clock.unwrap(), half)
        };
        let half = |text: &str| Some(text.to_owned());
        assert_eq!(at(0, true), ("12:05".into(), half("AM")));
        assert_eq!(at(9, true), ("9:05".into(), half("AM")));
        assert_eq!(at(12, true), ("12:05".into(), half("PM")));
        assert_eq!(at(0, false), ("00:05".into(), None));
        assert_eq!(at(15, false), ("15:05".into(), None));
    }
}
