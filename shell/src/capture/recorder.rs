//! Recording: wf-recorder for a screen or a part of it, GStreamer for a window
//! (`stream.rs`), which it follows wherever it goes. The state is the app's `recording`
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

use crate::config::Sound;
use crate::shot::Target;
use crate::stream::{self, Stream};

const SIGINT: i32 = 2;
/// How long the recorder may take to finish the file.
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

    /// Record until it's stopped, or the window closes. An error when it ended
    /// by itself, even if there is something in the file.
    pub async fn record(
        self: &Rc<Self>,
        target: &Target,
        sound: Option<(Sound, &str)>,
        rate: i32,
        file: &Path,
    ) -> Result<(), String> {
        if let Target::Window { id, .. } = *target {
            match window_stream(id, sound.is_some()).await {
                Ok(stream) => return self.record_window(stream, sound, rate, file).await,
                Err(err) => eprintln!("lux-capture: recording the window's place instead: {err}"),
            }
        }
        let device = sound.map(|(_, device)| device);
        let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        self.run(launcher, &arguments(target, device, rate, file))
            .await
    }

    async fn record_window(
        self: &Rc<Self>,
        stream: Stream,
        sound: Option<(Sound, &str)>,
        rate: i32,
        file: &Path,
    ) -> Result<(), String> {
        let args = window_arguments((stream.width, stream.height), sound, rate, file);
        let (input, output) = std::io::pipe().map_err(|err| err.to_string())?;
        let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        launcher.take_stdin_fd(Some(input.into()));
        launcher.set_cwd(file.parent().unwrap_or(file));
        let pictures = gio::spawn_blocking(move || stream.write(rate.unsigned_abs(), output));
        let weak = Rc::downgrade(self);
        let ended = glib::spawn_future_local(async move {
            if let Ok(Err(err)) = pictures.await {
                eprintln!("lux-capture: the window's pictures: {err}");
            }
            // The window has closed, or the recording is over already.
            if let Some(this) = weak.upgrade() {
                this.stop();
            }
        });
        let result = self.run(launcher, &args).await;
        // Not to stop the next recording.
        let _ = ended.await;
        result
    }

    async fn run(
        self: &Rc<Self>,
        launcher: gio::SubprocessLauncher,
        args: &[OsString],
    ) -> Result<(), String> {
        let name = args[RECORDER].to_string_lossy().into_owned();
        let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
        let process = launcher
            .spawn(&args)
            .map_err(|err| format!("{name}: {err}"))?;
        // With its end of the pipe, or the pictures would go on without a reader.
        drop(launcher);
        self.stopping.set(false);
        self.process.replace(Some(process.clone()));
        self.action.set_state(&glib::monotonic_time().to_variant());

        let result = process.wait_check_future().await;
        self.process.replace(None);
        self.action.set_state(&0i64.to_variant());
        match result {
            Ok(()) if self.stopping.get() => Ok(()),
            Ok(()) => Err(format!("{name} ended by itself")),
            Err(err) => Err(format!("{name}: {err}")),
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
const SETPRIV: [&str; 3] = ["setpriv", "--pdeathsig", "INT"];
/// Where the program itself is, after those.
const RECORDER: usize = SETPRIV.len();

fn arguments(target: &Target, device: Option<&str>, rate: i32, file: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = SETPRIV.map(OsString::from).into();
    args.push("wf-recorder".into());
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

/// The window as it is now, if GStreamer has what it takes to record it.
async fn window_stream(id: i64, sound: bool) -> Result<Stream, String> {
    let mut needed = vec!["vp9enc", "webmmux"];
    if sound {
        needed.extend(["pipewiresrc", "opusenc"]);
    }
    for plugin in needed {
        let args = ["gst-inspect-1.0", "--exists", plugin].map(OsStr::new);
        let process = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE)
            .map_err(|err| err.to_string())?;
        if process.wait_check_future().await.is_err() {
            return Err(format!("GStreamer has no {plugin}"));
        }
    }
    // Its own limit is for the pictures: this one is for a connection that isn't
    // answered at all.
    let stream = gio::spawn_blocking(move || Stream::open(id));
    let stream = glib::future_with_timeout(stream::PATIENCE * 2, stream).await;
    stream
        .map_err(|_| "Wayfire doesn't answer".to_string())?
        .map_err(|_| "it crashed".to_string())?
        .map_err(|err| err.to_string())
}

/// The pictures come over stdin, raw. Their times are those they arrive at, and
/// `videorate` fills in for those the encoder was too slow for.
fn window_arguments(
    (width, height): (u32, u32),
    sound: Option<(Sound, &str)>,
    rate: i32,
    file: &Path,
) -> Vec<OsString> {
    // In its folder (`cwd`), so only the name `new_file` made is in here:
    // gst-launch-1.0 stumbles over quotes.
    let mut file_sink = OsString::from("location=");
    file_sink.push(file.file_name().unwrap_or_default());
    let mut args: Vec<OsString> = SETPRIV.map(OsString::from).into();
    args.push("gst-launch-1.0".into());
    args.extend(["-q", "-e", "webmmux", "name=file", "!", "filesink"].map(OsString::from));
    args.extend(["async=false".into(), file_sink]);
    let picture = u64::from(width) * u64::from(height) * 4;
    // The encoder's fast way, on four threads: 4K at 60 a second just fits.
    let video = format!(
        "fdsrc fd=0 do-timestamp=true blocksize=1048576 \
         ! queue max-size-buffers=0 max-size-time=0 max-size-bytes={} \
         ! rawvideoparse format=bgra width={width} height={height} framerate={rate}/1 \
         ! videorate ! video/x-raw,framerate={rate}/1 \
         ! videoconvert n-threads=4 ! video/x-raw,format=I420,colorimetry=bt709 \
         ! vp9enc deadline=1 cpu-used=8 threads=4 row-mt=true tile-columns=2 lag-in-frames=0 \
         end-usage=cq cq-level=32 target-bitrate=40000000 keyframe-max-dist=128 \
         ! queue ! file.",
        picture * 2
    );
    args.extend(video.split_whitespace().map(OsString::from));
    if let Some((sound, device)) = sound {
        args.extend([
            "pipewiresrc".into(),
            format!("target-object={device}").into(),
        ]);
        if sound == Sound::Computer {
            // What the speaker plays, not a microphone.
            args.push("stream-properties=props,stream.capture.sink=true".into());
        }
        let audio = "do-timestamp=true ! audio/x-raw,rate=48000,channels=2 \
                     ! queue ! audioconvert ! audioresample ! opusenc ! file.";
        args.extend(audio.split_whitespace().map(OsString::from));
    }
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

    #[test]
    fn records_a_window() {
        let file = Path::new("/it's/a b.webm");
        let args = window_arguments((30, 41), None, 60, file);
        assert_eq!(args[RECORDER], "gst-launch-1.0");
        assert!(args.contains(&"location=a b.webm".into()));
        assert!(args.contains(&"width=30".into()) && args.contains(&"height=41".into()));
        assert!(!args.contains(&"pipewiresrc".into()));

        let sound = Some((Sound::Computer, "alsa_output.x"));
        let args = window_arguments((30, 41), sound, 60, file);
        assert!(args.contains(&"target-object=alsa_output.x".into()));
        assert!(args.contains(&"stream-properties=props,stream.capture.sink=true".into()));
    }
}
