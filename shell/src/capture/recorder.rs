//! Recording the screen with wf-recorder. Its state is the app's `recording`
//! action, which the panel follows (`src/recording.rs`): the state is when
//! the recording started, 0 without one, and activating it stops it.

use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::RECORDING_ACTION;

use crate::shot::Target;

const SIGINT: i32 = 2;
/// How long wf-recorder may take to finish the file.
const PATIENCE: Duration = Duration::from_secs(15);

pub struct Recorder {
    action: gio::SimpleAction,
    process: RefCell<Option<gio::Subprocess>>,
    stopping: Cell<bool>,
}

impl Recorder {
    pub fn new(app: &adw::Application) -> Rc<Recorder> {
        let action = gio::SimpleAction::new_stateful(RECORDING_ACTION, None, &0i64.to_variant());
        let recorder = Rc::new(Recorder {
            action: action.clone(),
            process: RefCell::default(),
            stopping: Cell::new(false),
        });
        let weak = Rc::downgrade(&recorder);
        action.connect_activate(move |_, _| {
            if let Some(recorder) = weak.upgrade() {
                recorder.stop();
            }
        });
        app.add_action(&action);
        recorder
    }

    pub fn is_recording(&self) -> bool {
        self.process.borrow().is_some()
    }

    /// Record until it's stopped. An error when it ended by itself, even if
    /// there is something in the file.
    pub async fn record(
        self: &Rc<Self>,
        target: &Target,
        device: Option<&str>,
        rate: i32,
        file: &Path,
    ) -> Result<(), String> {
        let args = arguments(target, device, rate, file);
        let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
        let process = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE)
            .map_err(|err| format!("wf-recorder: {err}"))?;
        self.stopping.set(false);
        self.process.replace(Some(process.clone()));
        self.action.set_state(&glib::monotonic_time().to_variant());

        let result = process.wait_check_future().await;
        self.process.replace(None);
        self.action.set_state(&0i64.to_variant());
        match result {
            Ok(()) if self.stopping.get() => Ok(()),
            Ok(()) => Err("wf-recorder ended by itself".into()),
            Err(err) => Err(format!("wf-recorder: {err}")),
        }
    }

    pub fn stop(self: &Rc<Self>) {
        let Some(process) = self.process.borrow().clone() else {
            return;
        };
        if self.stopping.replace(true) {
            return;
        }
        process.send_signal(SIGINT);
        // Never recording for ever because it hangs.
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(PATIENCE, move || {
            let current = weak
                .upgrade()
                .and_then(|this| this.process.borrow().clone());
            if current.as_ref() == Some(&process) {
                process.force_exit();
            }
        });
    }
}

/// setpriv has the kernel stop the recording, file and all, should this
/// program die: nothing would be left to stop it with.
fn arguments(target: &Target, device: Option<&str>, rate: i32, file: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["setpriv", "--pdeathsig", "INT", "wf-recorder"]
        .map(OsString::from)
        .into();
    let (output, area) = match target {
        Target::Screen { output } => (output, None),
        Target::Area { output, area } | Target::Window { output, area, .. } => (output, Some(area)),
    };
    args.extend(["-o".into(), output.into()]);
    // It marks its video as full range but writes limited range, which players
    // show washed out. This has it write what it says (0.6.0).
    args.extend(["-F", "scale=out_range=full"].map(OsString::from));
    // Frames all the time (-D), not only when something moves: it stops at
    // the next frame, which on a still screen might never come.
    args.extend(["-D".into(), "-r".into(), rate.to_string().into()]);
    if let Some(area) = area {
        args.extend(["-g".into(), area.geometry().into()]);
    }
    if let Some(device) = device {
        // By PipeWire's names, not PulseAudio's.
        args.push("--audio-backend=pipewire".into());
        args.push(format!("--audio={device}").into());
    }
    args.extend(["-f".into(), PathBuf::from(file).into()]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::Area;

    #[test]
    fn builds_the_command() {
        let target = Target::Area {
            output: "WL-1".into(),
            area: Area {
                x: 1,
                y: 2,
                width: 30,
                height: 40,
            },
        };
        let args = arguments(&target, Some("mic"), 30, Path::new("/a b.webm"));
        let expected = "setpriv --pdeathsig INT wf-recorder -o WL-1 -F scale=out_range=full \
                        -D -r 30 -g 1,2 30x40 --audio-backend=pipewire --audio=mic -f /a b.webm";
        assert_eq!(args.join(OsStr::new(" ")), expected);
    }
}
