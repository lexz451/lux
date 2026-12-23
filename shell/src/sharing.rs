//! The sign that something captures the screen or a window: a button in the
//! panel, red like the recording's. Wayfire tells who does
//! (compositor/plugins/lux-capture), so nothing is missed, whether it goes
//! through the portal or not.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::recording::Recording;
use crate::shared::Shared;
use lux_shell::wayfire::{self, Capturer};

pub struct Sharing {
    /// All that Wayfire tells, Lux's own too.
    programs: Rc<Shared<Vec<Capturer>>>,
    recording: Rc<Recording>,
}

impl Sharing {
    pub fn new(recording: &Rc<Recording>) -> Rc<Sharing> {
        let programs = Shared::new(Vec::new());
        let shown = Rc::clone(&programs);
        glib::spawn_future_local(async move {
            loop {
                // What was shown stays until it's known again.
                if let Err(err) = wayfire::watch_captures(|all| shown.set(all)).await {
                    eprintln!("lux-shell: who captures the screen: {err}");
                }
                glib::timeout_future(Duration::from_secs(5)).await;
            }
        });
        Rc::new(Sharing {
            programs,
            recording: Rc::clone(recording),
        })
    }

    /// Those to show.
    fn others(&self) -> Vec<Capturer> {
        let recording = self.recording.is_on();
        let mut programs = self.programs.get();
        programs.retain(|program| !is_ours(program, recording));
        programs
    }

    pub fn button(self: &Rc<Self>) -> gtk::Button {
        let label = gtk::Label::new(None);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        content.append(&gtk::Image::from_icon_name("screen-shared-symbolic"));
        content.append(&label);
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.add_css_class("lux-recording");
        button.set_child(Some(&content));
        let this = Rc::clone(self);
        let show = Rc::new(move |button: &gtk::Button| {
            let programs = this.others();
            button.set_visible(!programs.is_empty());
            label.set_label(&title(&programs));
            button.set_tooltip_text(Some(&hint(&programs)));
        });
        let again = Rc::clone(&show);
        self.programs
            .show_on(&button, move |button, _| show(button));
        // Lux's own recorder counts as such only while the recording is shown.
        self.recording.follow(&button, move |button| again(button));
        let this = Rc::clone(self);
        button.connect_clicked(move |_| {
            for program in this.others().iter().filter(|program| program.can_end) {
                if let Err(err) = wayfire::end_capture(program.id) {
                    eprintln!("lux-shell: ending a capture: {err}");
                }
            }
        });
        button
    }
}

/// The one rule for what the sign leaves out: Lux's own programs, known by
/// their file next to this one, not by a name anyone can take.
/// - lux-dock, for its previews of windows, which stay on the desktop. Not if
///   it ever captured a screen.
/// - lux-capture and the recorder it starts, while the panel shows its
///   recording button.
fn is_ours(program: &Capturer, recording: bool) -> bool {
    let is = |pid: i64, name: &str| {
        let own = std::env::current_exe().map(|exe| exe.with_file_name(name));
        matches!((file(pid), own), (Some(file), Ok(own)) if file == own)
    };
    (!program.screen && is(program.pid, "lux-dock"))
        || (recording
            && (is(program.pid, "lux-capture")
                || parent(program.pid).is_some_and(|pid| is(pid, "lux-capture"))))
}

fn file(pid: i64) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

fn parent(pid: i64) -> Option<i64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("PPid:"))?;
    line.trim().parse().ok()
}

/// The kernel cuts names at 15 letters.
fn is_portal(program: &Capturer) -> bool {
    program.name.starts_with("xdg-desktop-por")
}

fn title(programs: &[Capturer]) -> String {
    match programs {
        [program] if !is_portal(program) => program.name.clone(),
        _ if programs.iter().any(|program| program.screen) => "Sharing Screen".into(),
        _ => "Sharing Window".into(),
    }
}

/// What a click does, and what stops the programs it can't stop.
fn hint(programs: &[Capturer]) -> String {
    let stop = programs.iter().any(|program| program.can_end);
    let stop = stop.then(|| "Stop Sharing".to_string());
    let others = programs.iter().filter(|program| !program.can_end);
    let others = others.map(|program| format!("Quit {} to stop it capturing", program.name));
    stop.into_iter()
        .chain(others)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, screen: bool, can_end: bool) -> Capturer {
        Capturer {
            id: 1,
            pid: std::process::id().into(),
            name: name.into(),
            screen,
            can_end,
        }
    }

    #[test]
    fn says_what_is_shared() {
        let portal = program("xdg-desktop-por", false, true);
        let recorder = program("wf-recorder", true, false);
        assert_eq!(title(std::slice::from_ref(&portal)), "Sharing Window");
        assert_eq!(hint(std::slice::from_ref(&portal)), "Stop Sharing");
        assert_eq!(title(std::slice::from_ref(&recorder)), "wf-recorder");
        let both = [portal, recorder];
        assert_eq!(title(&both), "Sharing Screen");
        assert_eq!(
            hint(&both),
            "Stop Sharing\nQuit wf-recorder to stop it capturing"
        );
    }

    #[test]
    fn a_name_is_not_enough() {
        assert!(!is_ours(&program("lux-dock", false, true), true));
        assert!(!is_ours(&program("lux-capture", true, true), true));
    }
}
