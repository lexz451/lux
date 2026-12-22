//! The default audio output, through WirePlumber's `wpctl`: read and set its
//! volume and mute. Used by the command center's slider and the OSD.

pub mod outputs;

use gtk::{gio, glib};

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

/// How much a volume key changes the volume.
pub const STEP: f64 = 0.05;

/// Volume (0 to 1) and whether it's muted, or None when `wpctl` can't be run.
pub async fn get() -> Option<(f64, bool)> {
    parse(&run(&["wpctl", "get-volume", SINK]).await.ok()?)
}

/// Set the volume, from 0 to 1; never past 100%.
pub async fn set(volume: f64) -> Result<(), glib::Error> {
    let volume = format!("{:.2}", volume.clamp(0.0, 1.0));
    // -l 1.0: no boost past 100%.
    run(&["wpctl", "set-volume", "-l", "1.0", SINK, &volume])
        .await
        .map(|_| ())
}

/// Raise or lower the volume by `delta`, unmuting, as volume keys do.
pub async fn step(delta: f64) -> Result<(), glib::Error> {
    let (volume, _) = get()
        .await
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "wpctl get-volume failed"))?;
    // Above 100% (boosted by another app), up leaves it be rather than
    // dropping it to 100%.
    if !(volume > 1.0 && delta > 0.0) {
        set(stepped(volume, delta)).await?;
    }
    run(&["wpctl", "set-mute", SINK, "0"]).await.map(|_| ())
}

pub async fn toggle_mute() -> Result<(), glib::Error> {
    run(&["wpctl", "set-mute", SINK, "toggle"])
        .await
        .map(|_| ())
}

/// The volume after a step, rounded to whole steps so that repeated presses
/// land on 0%, 5%, 10%, ... even from a slider value in between.
fn stepped(volume: f64, delta: f64) -> f64 {
    let steps = ((volume + delta) / STEP).round();
    (steps * STEP).clamp(0.0, 1.0)
}

/// `wpctl get-volume` prints e.g. "Volume: 0.40" or "Volume: 0.40 [MUTED]".
fn parse(output: &str) -> Option<(f64, bool)> {
    let rest = output.trim().strip_prefix("Volume:")?.trim();
    let volume = rest.split_whitespace().next()?.parse().ok()?;
    Some((volume, rest.contains("[MUTED]")))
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
    use super::{icon, parse, stepped};

    #[test]
    fn parses_wpctl_output() {
        assert_eq!(parse("Volume: 0.40\n"), Some((0.40, false)));
        assert_eq!(parse("Volume: 0.00 [MUTED]\n"), Some((0.0, true)));
        assert_eq!(parse("error"), None);
    }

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
