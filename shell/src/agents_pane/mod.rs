//! Coding agents in the panel: a face that says what they do, there while a session is
//! open, and the pane it opens, with a row for each. A click on one goes to its terminal.
//! All of it is what lux-agents knows (agents/).

mod face;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use lux_shell::agents::{self, Agents, Doing, Session};
use lux_shell::ini;
use lux_shell::panel_config::{self, Item};
use lux_shell::shared::Shared;
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::PADDING;

use face::{Face, Mood};

const WIDTH: i32 = 352;
/// How long the face is happy, and how many seconds of work are worth it.
const HAPPY_FOR: Duration = Duration::from_secs(6);
const WORTH_IT: i64 = 10;
/// How often the times in the open pane are written anew.
const TICK: Duration = Duration::from_secs(20);

/// What the bar shows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    agents: Agents,
    happy: bool,
}

/// One for all screens.
pub struct AgentsPane {
    pub pane: Rc<SidePane>,
    shown: Rc<Shared<Shown>>,
    /// Whether the bar has it.
    pub there: Rc<Shared<bool>>,
}

/// A session's row in the pane.
struct Row {
    pid: u32,
    button: gtk::Button,
    face: Face,
    name: gtk::Label,
    about: gtk::Label,
}

impl AgentsPane {
    pub fn new(app: &adw::Application) -> Rc<AgentsPane> {
        let shown = Shared::new(Shown::default());
        let there = Shared::new(false);
        let known = agents::follow();
        let update = {
            let (known, shown, there) = (Rc::clone(&known), Rc::clone(&shown), Rc::clone(&there));
            let turn = Rc::new(Cell::new(0_u32));
            Rc::new(move || {
                let agents = if panel_config::shows(Item::Agents) {
                    known.get()
                } else {
                    Agents::default()
                };
                let before = shown.get();
                let done = agents.finished_since(&before.agents, WORTH_IT);
                there.set(!agents.sessions.is_empty());
                shown.set(Shown {
                    agents,
                    happy: before.happy || done,
                });
                if !done {
                    return;
                }
                turn.set(turn.get().wrapping_add(1));
                let (this, turn, shown) = (turn.get(), Rc::clone(&turn), Rc::clone(&shown));
                glib::timeout_add_local_once(HAPPY_FOR, move || {
                    // Another one got done meanwhile.
                    if turn.get() == this {
                        shown.set(Shown {
                            happy: false,
                            ..shown.get()
                        });
                    }
                });
            })
        };

        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_accessible_role(gtk::AccessibleRole::List);
        list.update_property(&[gtk::accessible::Property::Label("Agents")]);
        list.add_css_class("lux-agents-list");
        for set in [
            gtk::Box::set_margin_top,
            gtk::Box::set_margin_bottom,
            gtk::Box::set_margin_start,
            gtk::Box::set_margin_end,
        ] {
            set(&list, PADDING);
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&list));
        let pane = SidePane::new(app, "lux-agents-pane", "Agents", WIDTH, &scroll);

        // For as long as the panel is there, as the other services.
        let changed = Rc::clone(&update);
        known.show_on(&list, move |_, _| changed());
        std::mem::forget(ini::watch(&panel_config::path(), move || update()));

        let rows = Rc::new(RefCell::new(Vec::new()));
        let (weak, filled) = (Rc::downgrade(&pane), Rc::clone(&rows));
        shown.show_on(&list, move |list, now| {
            let Some(pane) = weak.upgrade() else { return };
            if now.agents.sessions.is_empty() {
                pane.close();
            }
            // An open one keeps its order, so that no row moves away from the pointer.
            fill(list, &filled, &now.agents, &pane, pane.is_open());
        });
        follow_time(&pane, &list, &rows, &shown);
        pane.prepare();
        Rc::new(AgentsPane { pane, shown, there })
    }

    /// The button in the panel of the screen with this name. Gone without a session.
    pub fn button(&self, screen: &str) -> gtk::ToggleButton {
        let face = Face::new(Mood::Resting);
        // Always as wide, so that it doesn't move what's beside it.
        let count = gtk::Label::new(None);
        count.set_width_chars(1);
        count.set_xalign(0.0);
        count.add_css_class("numeric");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        content.append(&face.area);
        content.append(&count);
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&content));
        button.set_has_frame(false);
        button.add_css_class("lux-agents");
        self.shown.show_on(&button, move |button, now| {
            button.set_visible(!now.agents.sessions.is_empty());
            let mood = mood(now);
            face.set(mood);
            if mood == Mood::Asking {
                button.add_css_class("asking");
            } else {
                button.remove_css_class("asking");
            }
            count.set_label(&match number(&now.agents) {
                0 => String::new(),
                number => number.to_string(),
            });
            let summary = summary(&now.agents);
            button.set_tooltip_text(Some(&summary));
            let spoken = format!("Agents: {summary}");
            button.update_property(&[gtk::accessible::Property::Label(&spoken)]);
        });
        self.pane.follow(&button, screen, true);
        button
    }
}

fn mood(now: &Shown) -> Mood {
    if now.agents.count(Doing::Waiting) > 0 {
        Mood::Asking
    } else if now.happy {
        Mood::Happy
    } else if now.agents.count(Doing::Working) > 0 {
        Mood::Working
    } else {
        Mood::Resting
    }
}

/// Beside the face: of those that need the user, or else those at work.
fn number(agents: &Agents) -> usize {
    match agents.count(Doing::Waiting) {
        0 => agents.count(Doing::Working),
        waiting => waiting,
    }
}

/// "1 needs you, 2 working, 3 idle", without those that are none.
fn summary(agents: &Agents) -> String {
    let count = |doing| agents.count(doing);
    let waiting = match count(Doing::Waiting) {
        1 => "1 needs you".into(),
        many => format!("{many} need you"),
    };
    let parts = [
        (count(Doing::Waiting), waiting),
        (
            count(Doing::Working),
            format!("{} working", count(Doing::Working)),
        ),
        (count(Doing::Idle), format!("{} idle", count(Doing::Idle))),
    ];
    let there = parts.into_iter().filter(|(number, _)| *number > 0);
    there.map(|(_, text)| text).collect::<Vec<_>>().join(", ")
}

fn fill(
    list: &gtk::Box,
    rows: &RefCell<Vec<Row>>,
    agents: &Agents,
    pane: &Rc<SidePane>,
    keep_order: bool,
) {
    let mut rows = rows.borrow_mut();
    let here = |pid| agents.sessions.iter().any(|session| session.pid == pid);
    rows.retain(|row| {
        let stays = here(row.pid);
        if !stays {
            list.remove(&row.button);
        }
        stays
    });
    for session in &agents.sessions {
        if !rows.iter().any(|row| row.pid == session.pid) {
            let row = Row::new(session, pane);
            list.append(&row.button);
            rows.push(row);
        }
    }
    if !keep_order {
        let place = |pid| agents.sessions.iter().position(|s| s.pid == pid);
        rows.sort_by_key(|row| place(row.pid));
        let mut before: Option<&gtk::Button> = None;
        for row in rows.iter() {
            list.reorder_child_after(&row.button, before);
            before = Some(&row.button);
        }
    }
    let now = glib::real_time() / 1_000_000;
    for row in rows.iter() {
        if let Some(session) = agents.sessions.iter().find(|s| s.pid == row.pid) {
            row.show(session, now);
        }
    }
}

impl Row {
    fn new(session: &Session, pane: &Rc<SidePane>) -> Row {
        let line = |class: &str| {
            let label = gtk::Label::new(None);
            label.add_css_class(class);
            label.set_xalign(0.0);
            label.set_ellipsize(pango::EllipsizeMode::End);
            label
        };
        let (name, about) = (line("title"), line("lux-dim"));
        let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        text.append(&name);
        text.append(&about);
        let face = Face::new(mood_of(session.doing()));
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.append(&face.area);
        content.append(&text);
        let button = gtk::Button::new();
        button.set_child(Some(&content));
        button.add_css_class("lux-row");
        let (weak, pid) = (Rc::downgrade(pane), session.pid);
        button.connect_clicked(move |_| {
            let Some(pane) = weak.upgrade() else { return };
            // The pane has the keyboard until it's gone.
            pane.close_then(move || agents::show(pid));
        });
        Row {
            pid,
            button,
            face,
            name,
            about,
        }
    }

    fn show(&self, session: &Session, now: i64) {
        self.face.set(mood_of(session.doing()));
        self.name.set_label(&session.name);
        let state = state(session.doing(), now - session.since);
        let about = match session.project.as_str() {
            "" => state,
            project => format!("{project} · {state}"),
        };
        self.about.set_label(&about);
        let spoken = format!("{}, {about}", session.name);
        let label = gtk::accessible::Property::Label(&spoken);
        self.button.update_property(&[label]);
        if session.doing() == Doing::Waiting {
            self.button.add_css_class("asking");
        } else {
            self.button.remove_css_class("asking");
        }
    }
}

fn mood_of(doing: Doing) -> Mood {
    match doing {
        Doing::Waiting => Mood::Asking,
        Doing::Working => Mood::Working,
        Doing::Idle => Mood::Resting,
    }
}

/// "Working for 4 min".
fn state(doing: Doing, seconds: i64) -> String {
    let (word, short) = match doing {
        Doing::Waiting => ("Needs you", "Needs you"),
        Doing::Working => ("Working", "Working"),
        Doing::Idle => ("Idle", "Just finished"),
    };
    let time = match seconds {
        ..60 => return short.into(),
        60..3600 => format!("{} min", seconds / 60),
        3600..86400 => format!("{} h", seconds / 3600),
        _ if seconds < 2 * 86400 => "1 day".into(),
        _ => format!("{} days", seconds / 86400),
    };
    match doing {
        Doing::Waiting => format!("{word}, for {time}"),
        _ => format!("{word} for {time}"),
    }
}

/// The order when it opens, and the times while it's open.
fn follow_time(
    pane: &Rc<SidePane>,
    list: &gtk::Box,
    rows: &Rc<RefCell<Vec<Row>>>,
    shown: &Rc<Shared<Shown>>,
) {
    let tick = Rc::new(RefCell::new(None::<glib::SourceId>));
    let (weak, list, rows) = (Rc::downgrade(pane), list.downgrade(), Rc::clone(rows));
    let shown = Rc::clone(shown);
    let write = Rc::new(move |keep_order| {
        if let (Some(pane), Some(list)) = (weak.upgrade(), list.upgrade()) {
            fill(&list, &rows, &shown.get().agents, &pane, keep_order);
        }
    });
    pane.connect_changed(move |change| match change {
        Change::Opening => {
            write(false);
            let write = Rc::clone(&write);
            let source = glib::timeout_add_local(TICK, move || {
                write(true);
                glib::ControlFlow::Continue
            });
            if let Some(old) = tick.replace(Some(source)) {
                old.remove();
            }
        }
        Change::Closed => {
            if let Some(source) = tick.take() {
                source.remove();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agents(all: &[Doing]) -> Agents {
        let session = |(at, doing): (usize, &Doing)| {
            Session::new(at as u32, "Name".into(), "lux".into(), *doing, 0)
        };
        Agents {
            sessions: all.iter().enumerate().map(session).collect(),
        }
    }

    #[test]
    fn says_how_many() {
        use Doing::{Idle, Waiting, Working};
        assert_eq!(summary(&agents(&[Idle])), "1 idle");
        let all = agents(&[Waiting, Working, Working, Idle]);
        assert_eq!(summary(&all), "1 needs you, 2 working, 1 idle");
        assert_eq!(summary(&agents(&[Waiting, Waiting])), "2 need you");
        assert_eq!(number(&all), 1);
        assert_eq!(number(&agents(&[Working, Working, Idle])), 2);
        assert_eq!(number(&agents(&[Idle])), 0);
    }

    #[test]
    fn who_needs_the_user_comes_first() {
        use Doing::{Idle, Waiting, Working};
        let mood = |all: &[Doing], happy| {
            mood(&Shown {
                agents: agents(all),
                happy,
            })
        };
        assert_eq!(mood(&[Waiting, Working], true), Mood::Asking);
        assert_eq!(mood(&[Working, Idle], true), Mood::Happy);
        assert_eq!(mood(&[Working, Idle], false), Mood::Working);
        assert_eq!(mood(&[Idle], false), Mood::Resting);
    }

    #[test]
    fn writes_the_time() {
        assert_eq!(state(Doing::Working, 5), "Working");
        assert_eq!(state(Doing::Working, 250), "Working for 4 min");
        assert_eq!(state(Doing::Idle, 0), "Just finished");
        assert_eq!(state(Doing::Idle, 7300), "Idle for 2 h");
        assert_eq!(state(Doing::Idle, 90000), "Idle for 1 day");
        assert_eq!(state(Doing::Idle, 200000), "Idle for 2 days");
        // The clock was set back.
        assert_eq!(state(Doing::Working, -50), "Working");
    }
}
