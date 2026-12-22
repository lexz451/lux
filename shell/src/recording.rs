//! The panel's side of lux-capture: while the screen is recorded, a button
//! with the time so far that stops it. It follows that process's `recording`
//! action, and goes with the process, however it ends.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{CAPTURE_ID, RECORDING_ACTION};

pub fn button() -> gtk::Button {
    let time = gtk::Label::new(None);
    time.add_css_class("numeric");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    content.append(&gtk::Image::from_icon_name("media-record-symbolic"));
    content.append(&time);
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("lux-recording");
    button.set_child(Some(&content));
    button.set_tooltip_text(Some("Stop Recording"));
    button.set_visible(false);

    let started = Rc::new(Cell::new(0i64));
    let tick = {
        let started = Rc::clone(&started);
        move || time.set_label(&elapsed(glib::monotonic_time() - started.get()))
    };
    // While there's a recording; looked at often enough to skip no second.
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let set = Rc::new(glib::clone!(
        #[weak]
        button,
        move |start: i64| {
            started.set(start);
            button.set_visible(start != 0);
            if let Some(timer) = timer.take() {
                timer.remove();
            }
            if start != 0 {
                tick();
                let tick = tick.clone();
                let every = std::time::Duration::from_millis(500);
                timer.replace(Some(glib::timeout_add_local(every, move || {
                    tick();
                    glib::ControlFlow::Continue
                })));
            }
        }
    ));

    let actions: Rc<RefCell<Option<gio::DBusActionGroup>>> = Rc::default();
    let current = Rc::clone(&actions);
    button.connect_clicked(move |_| {
        if let Some(actions) = &*current.borrow() {
            actions.activate_action(RECORDING_ACTION, None);
        }
    });

    // As in notifications.rs: a new group for each run of the process.
    let path = format!("/{}", CAPTURE_ID.replace('.', "/"));
    let (gone, vanished) = (Rc::clone(&actions), Rc::clone(&set));
    gio::bus_watch_name(
        gio::BusType::Session,
        CAPTURE_ID,
        gio::BusNameWatcherFlags::NONE,
        move |connection, _, owner| {
            let group = gio::DBusActionGroup::get(&connection, Some(owner), &path);
            let read = |state: Option<glib::Variant>| state.and_then(|s| s.get()).unwrap_or(0);
            let show = Rc::clone(&set);
            group.connect_action_added(Some(RECORDING_ACTION), move |group, name| {
                show(read(group.action_state(name)));
            });
            let show = Rc::clone(&set);
            group.connect_action_state_changed(Some(RECORDING_ACTION), move |_, _, state| {
                show(read(Some(state.clone())));
            });
            group.list_actions();
            actions.replace(Some(group));
        },
        move |_, _| {
            gone.replace(None);
            vanished(0);
        },
    );
    button
}

/// Microseconds as "0:07", "12:34" or "1:02:03".
fn elapsed(time: i64) -> String {
    let seconds = time.max(0) / 1_000_000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::elapsed;

    #[test]
    fn formats_time() {
        assert_eq!(elapsed(-5), "0:00");
        assert_eq!(elapsed(7_900_000), "0:07");
        assert_eq!(elapsed(754_000_000), "12:34");
        assert_eq!(elapsed(3_723_000_000), "1:02:03");
    }
}
