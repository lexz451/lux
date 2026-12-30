//! lux-agents: which sessions of coding agents are open and what they do, for the panel,
//! in a process of its own, since what it reads is another program's and may change.
//! Claude Code only, for now. It reads and never writes.
//!
//! On D-Bus: the GApplication action `agents`, whose state is what there is to show
//! (`src/agents.rs`), and `show`, which goes to a session's terminal (`terminal.rs`).

mod claude;
mod process;
mod terminal;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::agents::{AGENTS_ACTION, AGENTS_ID, Agents, SHOW_ACTION};

use claude::Entry;

/// A state is written in several steps, and often several at a time.
const REST: Duration = Duration::from_millis(120);

struct Service {
    action: gio::SimpleAction,
    /// What is watched, and for what.
    watched: RefCell<HashMap<PathBuf, gio::FileMonitor>>,
    /// By file, those whose process runs.
    entries: RefCell<HashMap<PathBuf, (Entry, process::Watch)>>,
    waiting: RefCell<Option<glib::SourceId>>,
}

fn main() -> glib::ExitCode {
    let app = gio::Application::builder()
        .application_id(AGENTS_ID)
        .build();
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-agents: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    if app.is_remote() {
        eprintln!("lux-agents: already running on this D-Bus session bus");
        return glib::ExitCode::SUCCESS;
    }

    let state = Agents::default().to_variant();
    let service = Rc::new(Service {
        action: gio::SimpleAction::new_stateful(AGENTS_ACTION, None, &state),
        watched: RefCell::default(),
        entries: RefCell::default(),
        waiting: RefCell::default(),
    });
    // Its state is ours alone to change.
    service.action.connect_change_state(|_, _| {});
    app.add_action(&service.action);
    let show = gio::SimpleAction::new(SHOW_ACTION, Some(glib::VariantTy::UINT32));
    let this = Rc::clone(&service);
    show.connect_activate(move |_, pid| {
        if let Some(pid) = pid.and_then(|pid| pid.get::<u32>()) {
            this.go_to(pid);
        }
    });
    app.add_action(&show);
    service.read();

    app.connect_activate(|_| {});
    let _running = app.hold();
    app.run()
}

impl Service {
    fn read(self: &Rc<Self>) {
        let folders = claude::folders();
        self.watch(&folders);
        let files: Vec<PathBuf> = folders.iter().flat_map(|f| claude::files(f)).collect();
        let mut entries = self.entries.borrow_mut();
        entries.retain(|file, (entry, _)| files.contains(file) && entry.runs());
        for file in files {
            // One that is being written counts as it was.
            let Some(entry) = claude::read(&file) else {
                continue;
            };
            if let Some((known, _)) = entries.get_mut(&file)
                && known.is_of_process(&entry)
            {
                *known = entry;
                continue;
            }
            // First hold on to the process, then see that it's the one meant.
            let weak = Rc::downgrade(self);
            let watch = process::Watch::new(entry.pid(), move || {
                if let Some(this) = weak.upgrade() {
                    this.read_soon();
                }
            });
            match watch {
                Some(watch) if entry.runs() => entries.insert(file, (entry, watch)),
                _ => entries.remove(&file),
            };
        }
        let mut sessions: Vec<_> = entries.values().map(|(e, _)| e.session.clone()).collect();
        drop(entries);
        sessions.sort_by_key(|session| (session.doing(), -session.since, session.pid));
        let state = Agents { sessions }.to_variant();
        if self.action.state().as_ref() != Some(&state) {
            self.action.set_state(&state);
        }
    }

    fn read_soon(self: &Rc<Self>) {
        if self.waiting.borrow().is_some() {
            return;
        }
        let this = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(REST, move || {
            if let Some(this) = this.upgrade() {
                this.waiting.take();
                this.read();
            }
        });
        self.waiting.replace(Some(source));
    }

    /// Follow each folder, or what is there of the way to it.
    fn watch(self: &Rc<Self>, folders: &[PathBuf]) {
        let wanted: Vec<PathBuf> = folders
            .iter()
            .chain(&claude::parents())
            .filter_map(|folder| folder.ancestors().find(|f| f.is_dir()))
            .map(PathBuf::from)
            .collect();
        let targets: Rc<Vec<PathBuf>> = Rc::new([folders, &claude::parents()].concat());
        let mut watched = self.watched.borrow_mut();
        watched.retain(|folder, monitor| {
            let keep = wanted.contains(folder);
            if !keep {
                monitor.cancel();
            }
            keep
        });
        for folder in wanted {
            if watched.contains_key(&folder) {
                continue;
            }
            let monitor = gio::File::for_path(&folder)
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
            let monitor = match monitor {
                Ok(monitor) => monitor,
                Err(err) => {
                    eprintln!("lux-agents: watching {}: {err}", folder.display());
                    continue;
                }
            };
            let (weak, targets) = (Rc::downgrade(self), Rc::clone(&targets));
            monitor.connect_changed(move |_, file, _, _| {
                // Other files change there all the time.
                let ours = file.path().is_some_and(|path| {
                    let is_session = path.extension().is_some_and(|end| end == "json")
                        && path.parent().is_some_and(|p| p.ends_with(claude::SESSIONS));
                    is_session
                        || targets.iter().any(|t| t.starts_with(&path))
                        || path
                            .parent()
                            .is_some_and(|p| claude::parents().contains(&p.into()))
                });
                if let Some(this) = weak.upgrade().filter(|_| ours) {
                    this.read_soon();
                }
            });
            watched.insert(folder, monitor);
        }
    }

    fn go_to(&self, pid: u32) {
        let entries = self.entries.borrow();
        // Only to one that is in the list.
        let entry = entries.values().map(|(entry, _)| entry);
        let Some(entry) = entry.into_iter().find(|entry| entry.pid() == pid) else {
            return;
        };
        if let Err(err) = terminal::show(pid, &entry.session.name) {
            eprintln!("lux-agents: going to a session: {err}");
        }
    }
}
