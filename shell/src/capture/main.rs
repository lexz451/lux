//! lux-capture: screenshots and screen recordings, a front end for grim,
//! wf-recorder, wl-copy and Satty (the editor).
//!
//!   lux-capture          the toolbar; again to close it
//!   lux-capture area     drag over an area for a screenshot
//!   lux-capture screen   a screenshot of the screen in use
//!   lux-capture stop     stop the recording
//!   lux-capture source   ask what to share, for the portal (source.rs)
//!
//! Wayfire binds keys to these (session/wayfire.ini). It runs only while it
//! has something to do: the first one started stays until its thumbnail,
//! editor or recording is done, and later ones hand it their command over
//! D-Bus. The panel shows and stops recordings through its `recording` action.

mod config;
mod picker;
mod recorder;
mod shade;
mod shot;
mod sound;
mod source;
mod stream;
mod style;
mod thumbnail;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::{CAPTURE_ID, ini, wayfire};

use crate::config::Config;
use crate::picker::{Kind, Options, Picker};
use crate::recorder::Recorder;
use crate::shot::Target;
use crate::thumbnail::{Item, Thumbnail};

const USAGE: &str = "usage: lux-capture [area | screen | stop | source]";

/// From closing the picker to the capture: until the screen is drawn without
/// it, and the window that gets the focus back shows it.
const SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Toolbar,
    Area,
    Screen,
    Stop,
}

impl Command {
    fn parse(args: &[impl AsRef<OsStr>]) -> Option<Command> {
        let args: Vec<_> = args.iter().map(|arg| arg.as_ref().to_str()).collect();
        match args.as_slice() {
            [] => Some(Command::Toolbar),
            [Some("area")] => Some(Command::Area),
            [Some("screen")] => Some(Command::Screen),
            [Some("stop")] => Some(Command::Stop),
            _ => None,
        }
    }
}

fn main() -> glib::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["source"] {
        // On its own: the answer goes to who asked.
        return match source::choose() {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("lux-capture: what to share: {err}");
                glib::ExitCode::FAILURE
            }
        };
    }
    let Some(command) = Command::parse(&args) else {
        eprintln!("{USAGE}");
        return glib::ExitCode::from(2);
    };
    let app = adw::Application::builder()
        .application_id(CAPTURE_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    if let Err(err) = app.register(gio::Cancellable::NONE) {
        eprintln!("lux-capture: could not register: {err}");
        return glib::ExitCode::FAILURE;
    }
    if !app.is_remote() {
        if command == Command::Stop {
            eprintln!("lux-capture: nothing is being recorded");
            return glib::ExitCode::SUCCESS;
        }
        if !gtk4_layer_shell::is_supported() {
            eprintln!("lux-capture: this compositor has no layer-shell support");
            return glib::ExitCode::FAILURE;
        }
        style::load();
        let capture = Rc::new(Capture {
            recorder: Recorder::new(&app),
            app: app.clone(),
            picker: RefCell::default(),
            thumbnail: RefCell::default(),
        });
        app.connect_command_line(move |_, line| {
            if let Some(command) = Command::parse(&line.arguments()[1..]) {
                capture.run(command);
            }
            glib::ExitCode::SUCCESS
        });
    }
    app.run()
}

struct Capture {
    app: adw::Application,
    recorder: Rc<Recorder>,
    picker: RefCell<Option<Rc<Picker>>>,
    thumbnail: RefCell<Option<Rc<Thumbnail>>>,
}

impl Capture {
    fn run(self: &Rc<Self>, command: Command) {
        let was_open = self.close_picker();
        match command {
            Command::Toolbar if was_open => {}
            Command::Toolbar => self.open_picker(true),
            Command::Area => self.open_picker(false),
            Command::Screen => match wayfire::focused_output() {
                Ok(output) => self.capture(Target::Screen { output }, Kind::Screenshot, was_open),
                Err(err) => self.failed("Screenshot failed", &format!("Wayfire: {err}")),
            },
            Command::Stop => self.recorder.stop(),
        }
    }

    fn open_picker(self: &Rc<Self>, toolbar: bool) {
        let options = Options {
            toolbar,
            can_record: !self.recorder.is_recording(),
            sound: Config::load().sound,
        };
        let (done, closed) = (Rc::downgrade(self), Rc::downgrade(self));
        let picker = Picker::open(
            &self.app,
            &options,
            move |target, kind| {
                if let Some(this) = done.upgrade() {
                    this.close_picker();
                    this.capture(target, kind, true);
                }
            },
            move || {
                if let Some(this) = closed.upgrade() {
                    this.close_picker();
                }
            },
        );
        self.picker.replace(picker);
    }

    /// Whether it was open.
    fn close_picker(&self) -> bool {
        let picker = self.picker.take();
        if let Some(picker) = &picker {
            picker.close();
        }
        picker.is_some()
    }

    fn close_thumbnail(&self) -> bool {
        let thumbnail = self.thumbnail.take();
        if let Some(thumbnail) = &thumbnail {
            thumbnail.close();
        }
        thumbnail.is_some()
    }

    /// `covered`: the picker was on the screen until now.
    fn capture(self: &Rc<Self>, target: Target, kind: Kind, covered: bool) {
        let this = Rc::clone(self);
        let running = self.app.hold();
        glib::spawn_future_local(async move {
            let _running = running;
            if this.close_thumbnail() || covered {
                if let Some(display) = gdk::Display::default() {
                    display.sync();
                }
                glib::timeout_future(SETTLE).await;
            }
            match kind {
                Kind::Screenshot => this.screenshot(&target).await,
                Kind::Recording(sound) => this.recording(&target, sound).await,
            }
        });
    }

    async fn screenshot(self: &Rc<Self>, target: &Target) {
        match shot::take(target, &Config::load()).await {
            Ok(file) => self.show_screenshot(file),
            Err(err) => self.failed("Screenshot failed", &err),
        }
    }

    fn show_screenshot(self: &Rc<Self>, file: PathBuf) {
        let (this, edited) = (Rc::downgrade(self), file.clone());
        let item = Item {
            picture: &file,
            file: &file,
            video: false,
        };
        self.show(&item, move || {
            if let Some(this) = this.upgrade() {
                this.edit(edited.clone());
            }
        });
    }

    fn show(&self, item: &Item, clicked: impl Fn() + 'static) {
        self.close_thumbnail();
        let stay = Config::load().thumbnail;
        if stay.is_zero() {
            return;
        }
        match Thumbnail::show(&self.app, item, stay, clicked) {
            Ok(thumbnail) => {
                self.thumbnail.replace(Some(thumbnail));
            }
            Err(err) => eprintln!("lux-capture: thumbnail: {err}"),
        }
    }

    /// Open a screenshot in Satty. Whichever way it's saved there, it's also
    /// copied again: Satty's own Save button doesn't.
    fn edit(self: &Rc<Self>, file: PathBuf) {
        let this = Rc::clone(self);
        let running = self.app.hold();
        glib::spawn_future_local(async move {
            let _running = running;
            let before = modified(&file);
            // It fills in the date where the name has a %.
            let output = file.to_string_lossy().replace('%', "%%");
            let args = [
                "satty".as_ref(),
                "--filename".as_ref(),
                file.as_os_str(),
                "--output-filename".as_ref(),
                output.as_ref(),
                "--copy-command".as_ref(),
                "wl-copy".as_ref(),
                "--save-after-copy".as_ref(),
                "--early-exit".as_ref(),
                "all".as_ref(),
                "--title".as_ref(),
                "Edit Screenshot".as_ref(),
                "--disable-notifications".as_ref(),
            ];
            match gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) {
                Ok(process) => {
                    if let Err(err) = process.wait_check_future().await {
                        eprintln!("lux-capture: satty: {err}");
                    }
                }
                Err(err) => {
                    // Not installed: at least show it.
                    eprintln!("lux-capture: satty: {err}");
                    this.open(&file);
                    return;
                }
            }
            if modified(&file) == before {
                return;
            }
            match shot::copy(&file).await {
                Ok(()) => this.show_screenshot(file),
                Err(err) => this.failed("Copying the screenshot failed", &err),
            }
        });
    }

    async fn recording(self: &Rc<Self>, target: &Target, sound: config::Sound) {
        const FAILED: &str = "Recording failed";
        if self.recorder.is_recording() {
            return;
        }
        let config = Config::load();
        let file = match shot::new_file(&config.recordings(), "Screencast", "webm") {
            Ok(file) => file,
            Err(err) => return self.failed(FAILED, &err),
        };
        // Its first picture, for the thumbnail.
        let first = format!("lux-capture-{}.png", std::process::id());
        let first = glib::user_runtime_dir().join(first);
        if let Err(err) = shot::first_picture(target, &first).await {
            eprintln!("lux-capture: {err}");
        }
        let device = sound::device(sound).await;
        let result = self
            .recorder
            .record(
                target,
                device.as_deref().map(|device| (sound, device)),
                config.frame_rate,
                &file,
            )
            .await;

        let saved = std::fs::metadata(&file).is_ok_and(|data| data.len() > 0);
        if saved {
            let (this, video) = (Rc::downgrade(self), file.clone());
            let item = Item {
                picture: &first,
                file: &file,
                video: true,
            };
            self.show(&item, move || {
                if let Some(this) = this.upgrade() {
                    this.open(&video);
                }
            });
        } else {
            let _ = std::fs::remove_file(&file);
        }
        let _ = std::fs::remove_file(&first);
        match result {
            Err(err) if saved => {
                self.failed(
                    "Recording ended early",
                    &format!("{err}\n{}", file.display()),
                );
            }
            Err(err) => self.failed(FAILED, &err),
            Ok(()) if !saved => self.failed(FAILED, "Nothing was recorded"),
            Ok(()) => {}
        }
    }

    /// Open a file in the app the user has for it, or the folder it's in.
    fn open(&self, file: &Path) {
        let open = |path: &Path| {
            let uri = gio::File::for_path(path).uri();
            gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE)
        };
        let result = open(file).or_else(|_| open(file.parent().unwrap_or(file)));
        if let Err(err) = result {
            self.failed(
                "No app can open this",
                &format!("{}\n{err}", file.display()),
            );
        }
    }

    /// Say so in a notification, since there's no window to say it in.
    fn failed(&self, title: &str, why: &str) {
        eprintln!("lux-capture: {title}: {why}");
        let Some(bus) = self.app.dbus_connection() else {
            return;
        };
        let hints: HashMap<String, glib::Variant> = HashMap::new();
        let body = glib::markup_escape_text(why);
        let actions: [&str; 0] = [];
        let icon = "applets-screenshooter-symbolic";
        let message = (
            "Capture",
            0u32,
            icon,
            title,
            body.as_str(),
            &actions[..],
            hints,
            -1i32,
        );
        let running = self.app.hold();
        bus.call(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify",
            Some(&message.to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
            move |result| {
                let _running = running;
                if let Err(err) = result {
                    eprintln!("lux-capture: notification: {err}");
                }
            },
        );
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file)
        .and_then(|data| data.modified())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::Command;

    #[test]
    fn parses_commands() {
        assert_eq!(Command::parse(&[] as &[&str]), Some(Command::Toolbar));
        assert_eq!(Command::parse(&["area"]), Some(Command::Area));
        assert_eq!(Command::parse(&["screen"]), Some(Command::Screen));
        assert_eq!(Command::parse(&["stop"]), Some(Command::Stop));
        assert_eq!(Command::parse(&["window"]), None);
        assert_eq!(Command::parse(&["area", "now"]), None);
    }
}
