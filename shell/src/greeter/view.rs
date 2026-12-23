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

use crate::login::{Field, Login, Who};
use crate::people::Person;

/// What the lock screen's CSS doesn't have.
pub const CSS: &str = "
.lux-face {
  background: none;
  box-shadow: none;
  padding: 10px 14px 0;
  border-radius: 16px;
  color: #ffffff;
}
.lux-face:hover {
  background: rgb(0 0 0 / 16%);
}
.lux-face.chosen {
  background: rgb(0 0 0 / 34%);
}
.lux-people {
  margin-bottom: 10px;
}
.lux-said {
  min-height: 56px;
}
#avatar {
  -gtk-icon-size: 32px;
}
.lux-corner {
  margin: 20px;
}
/* On the wallpaper, as the text around them. */
.lux-plain,
.lux-corner > button,
.lux-corner > dropdown > button {
  background: rgb(0 0 0 / 28%);
  color: #ffffff;
  border-radius: 999px;
  box-shadow: none;
  font-weight: normal;
  font-size: 13px;
}
.lux-plain:hover,
.lux-corner > button:hover,
.lux-corner > dropdown > button:hover {
  background: rgb(0 0 0 / 42%);
}
.lux-corner > button.image-button {
  min-width: 36px;
  min-height: 36px;
  padding: 0;
}
.lux-corner > button.text-button,
.lux-corner > dropdown > button,
.lux-plain {
  min-height: 28px;
  padding: 2px 14px;
}
.lux-plain {
  margin-top: 6px;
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

    let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main.set_widget_name("window-box");
    main.set_halign(gtk::Align::Center);
    main.append(&time());
    let (body, entry) = body(login);
    main.append(&body);

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&main));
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

/// The date and time, as gtklock's: without AM or PM. No user's choice yet, so
/// it's the system's default format.
fn time() -> gtk::Box {
    let info = gtk::Box::new(gtk::Orientation::Vertical, 0);
    info.set_widget_name("info-box");
    let clock = match twelve_hours(&gio::Settings::new(clock_format::SCHEMA)) {
        true => "%-I:%M",
        false => "%H:%M",
    };
    for (name, format) in [("date-label", "%A, %B %-d"), ("clock-label", clock)] {
        let label = gtk::Label::new(None);
        label.set_widget_name(name);
        let update = move |label: &gtk::Label| {
            let now = glib::DateTime::now_local().and_then(|now| now.format(format));
            if let Ok(text) = now
                && label.label() != text
            {
                label.set_label(&text);
            }
        };
        update(&label);
        let weak = label.downgrade();
        glib::timeout_add_seconds_local(1, move || {
            let Some(label) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            update(&label);
            glib::ControlFlow::Continue
        });
        info.append(&label);
    }
    info
}

/// Who, the text field and what there is to say, and the text field alone.
fn body(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_widget_name("body");
    body.set_vexpand(true);
    body.set_valign(gtk::Align::End);
    body.append(&people(login));

    // Someone who isn't in the list.
    let other = face(None);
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
    // Room for both, so that the field stays where it is when they show.
    let said = gtk::Box::new(gtk::Orientation::Vertical, 0);
    said.add_css_class("lux-said");
    said.append(&notice);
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
            row.append(&face);
            continue;
        }
        let button = gtk::Button::new();
        button.add_css_class("lux-face");
        button.set_child(Some(&face));
        button.update_property(&[gtk::accessible::Property::Label(&person.name)]);
        login.state.show_on(&button, move |button, state| {
            if state.who == Who::Listed(index) {
                button.add_css_class("chosen");
            } else {
                button.remove_css_class("chosen");
            }
        });
        let login = Rc::clone(login);
        button.connect_clicked(move |_| login.choose(Who::Listed(index)));
        row.append(&button);
    }
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_vscrollbar_policy(gtk::PolicyType::Never);
    scrolled.set_propagate_natural_width(true);
    scrolled.set_max_content_width(900);
    scrolled.set_child(Some(&row));
    if login.people.len() > 1 {
        scrolled.add_css_class("lux-people");
    }
    login.state.show_on(&scrolled, |scrolled, state| {
        scrolled.set_visible(matches!(state.who, Who::Listed(_)));
    });
    scrolled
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
    label.set_max_width_chars(24);
    face.append(&label);
    face
}

fn field(login: &Rc<Login>) -> (gtk::Box, gtk::Entry) {
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pill.set_widget_name("password");
    pill.set_halign(gtk::Align::Center);

    let entry = gtk::Entry::with_buffer(&login.typed);
    entry.set_widget_name("input-field");
    entry.set_width_chars(18);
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
            Field::Password => ("Enter Password", false),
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
