//! What lux-agents (agents/) tells the panel: the sessions of coding agents that are open,
//! as the state of its GApplication action `agents`. While it isn't running there are none.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus;
use crate::shared::Shared;

pub const AGENTS_ID: &str = "io.github.lexz451.Lux.Agents";
pub const AGENTS_ACTION: &str = "agents";
/// Activated with a session's process ID, it goes to the terminal that is in.
pub const SHOW_ACTION: &str = "show";

#[derive(Clone, Debug, Default, PartialEq, glib::Variant)]
pub struct Agents {
    /// Those that need the user first, then those at work, then the others; the latest
    /// change first among each.
    pub sessions: Vec<Session>,
}

#[derive(Clone, Debug, PartialEq, glib::Variant)]
pub struct Session {
    pub pid: u32,
    pub name: String,
    /// The name of the folder it works in.
    pub project: String,
    /// `Doing`, as a number.
    doing: u8,
    /// Since when, in Unix time.
    pub since: i64,
}

/// In the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doing {
    Waiting,
    Working,
    Idle,
}

impl Session {
    pub fn new(pid: u32, name: String, project: String, doing: Doing, since: i64) -> Session {
        Session {
            pid,
            name,
            project,
            doing: doing as u8,
            since,
        }
    }

    pub fn doing(&self) -> Doing {
        match self.doing {
            0 => Doing::Waiting,
            1 => Doing::Working,
            _ => Doing::Idle,
        }
    }
}

impl Agents {
    pub fn count(&self, doing: Doing) -> usize {
        let same = |session: &&Session| session.doing() == doing;
        self.sessions.iter().filter(same).count()
    }

    /// Whether a session ended work since `before` that took this many seconds or more.
    pub fn finished_since(&self, before: &Agents, seconds: i64) -> bool {
        self.sessions.iter().any(|now| {
            now.doing() == Doing::Idle
                && before.sessions.iter().any(|old| {
                    old.pid == now.pid
                        && old.doing() == Doing::Working
                        && now.since - old.since >= seconds
                })
        })
    }
}

/// The sessions, kept up to date for as long as the program runs.
pub fn follow() -> Rc<Shared<Agents>> {
    dbus::follow_state(AGENTS_ID, AGENTS_ACTION)
}

/// Go to a session's terminal.
pub fn show(pid: u32) {
    glib::spawn_future_local(async move {
        let asked = async {
            let bus = gio::bus_get_future(gio::BusType::Session).await?;
            let platform = glib::VariantDict::new(None).end();
            let arguments = (SHOW_ACTION, vec![pid.to_variant()], platform);
            bus.call_future(
                Some(AGENTS_ID),
                &format!("/{}", AGENTS_ID.replace('.', "/")),
                "org.gtk.Actions",
                "Activate",
                Some(&glib::Variant::tuple_from_iter([
                    arguments.0.to_variant(),
                    arguments.1.to_variant(),
                    arguments.2,
                ])),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                5000,
            )
            .await
        };
        if let Err(err) = asked.await {
            eprintln!("lux-shell: going to an agent: {err}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agents(sessions: &[(u32, Doing, i64)]) -> Agents {
        let session =
            |&(pid, doing, since): &_| Session::new(pid, "Name".into(), "lux".into(), doing, since);
        Agents {
            sessions: sessions.iter().map(session).collect(),
        }
    }

    #[test]
    fn goes_through_dbus() {
        assert_eq!(Agents::static_variant_type().as_str(), "(a(ussyx))");
        let all = agents(&[
            (3, Doing::Waiting, 5),
            (4, Doing::Working, 6),
            (5, Doing::Idle, 7),
        ]);
        assert_eq!(all.to_variant().get(), Some(all.clone()));
        let doing: Vec<Doing> = all.sessions.iter().map(Session::doing).collect();
        assert_eq!(doing, [Doing::Waiting, Doing::Working, Doing::Idle]);
        let name = AGENTS_ID.strip_prefix(crate::APP_ID);
        assert_eq!(name, Some(".Agents"));
    }

    #[test]
    fn tells_what_got_done() {
        let before = agents(&[(1, Doing::Working, 100), (2, Doing::Idle, 50)]);
        let done = |now: &[_]| agents(now).finished_since(&before, 10);
        assert!(done(&[(1, Doing::Idle, 110)]));
        // Too short to be worth it, still at it, gone, new, and one that did nothing.
        assert!(!done(&[(1, Doing::Idle, 105)]));
        assert!(!done(&[(1, Doing::Working, 100)]));
        assert!(!done(&[]));
        assert!(!done(&[(7, Doing::Idle, 200)]));
        assert!(!done(&[(2, Doing::Idle, 200)]));
    }
}
