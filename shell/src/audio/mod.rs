//! The default audio output: its volume and mute (`mixer`), for the command
//! center's slider and the OSD, and the outputs to choose from (`outputs`).

pub mod mixer;
pub mod outputs;

use gtk::{gio, glib};

pub use mixer::get;

/// How much a volume key changes the volume.
pub const STEP: f64 = 0.05;

/// Set the volume, from 0 to 1; never past 100%.
pub fn set(volume: f64) {
    mixer::set(Some(volume.clamp(0.0, 1.0)), None);
}

/// Raise or lower the volume by `delta`, unmuting, as volume keys do.
pub fn step(delta: f64) {
    let Some((volume, _)) = get() else { return };
    // Above 100% (boosted by another app), up leaves it be rather than
    // dropping it to 100%.
    let keep = volume > 1.0 && delta > 0.0;
    mixer::set((!keep).then(|| stepped(volume, delta)), Some(false));
}

pub fn toggle_mute() {
    if let Some((_, muted)) = get() {
        mixer::set(None, Some(!muted));
    }
}

/// The volume after a step, rounded to whole steps so that repeated presses
/// land on 0%, 5%, 10%, ... even from a slider value in between.
pub fn stepped(volume: f64, delta: f64) -> f64 {
    let steps = ((volume + delta) / STEP).round();
    (steps * STEP).clamp(0.0, 1.0)
}

pub fn icon(volume: f64, muted: bool) -> &'static str {
    if muted || volume <= 0.0 {
        "audio-volume-muted-symbolic"
    } else if volume < 0.34 {
        "audio-volume-low-symbolic"
    } else if volume < 0.67 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

/// Run a command and return its standard output.
async fn run(argv: &[&str]) -> Result<String, glib::Error> {
    let argv: Vec<&std::ffi::OsStr> = argv.iter().map(std::ffi::OsStr::new).collect();
    let process = gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDOUT_PIPE)?;
    let (stdout, _) = process.communicate_utf8_future(None).await?;
    if !process.is_successful() {
        return Err(glib::Error::new(
            gio::IOErrorEnum::Failed,
            &format!("{} failed", argv[0].to_string_lossy()),
        ));
    }
    Ok(stdout.map(|s| s.to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::{icon, stepped};

    #[test]
    fn steps_land_on_whole_steps_within_range() {
        assert!((stepped(0.40, 0.05) - 0.45).abs() < 1e-9);
        assert!((stepped(0.42, 0.05) - 0.45).abs() < 1e-9);
        assert_eq!(stepped(0.98, 0.05), 1.0);
        assert_eq!(stepped(0.02, -0.05), 0.0);
    }

    #[test]
    fn icon_follows_level_and_mute() {
        assert_eq!(icon(0.5, true), "audio-volume-muted-symbolic");
        assert_eq!(icon(0.0, false), "audio-volume-muted-symbolic");
        assert_eq!(icon(0.2, false), "audio-volume-low-symbolic");
        assert_eq!(icon(0.5, false), "audio-volume-medium-symbolic");
        assert_eq!(icon(0.9, false), "audio-volume-high-symbolic");
    }
}
