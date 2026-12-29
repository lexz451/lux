//! The panel's height on a MacBook with a notch. Its screen can use the strips next to
//! the notch (`apple_dcp.show_notch=1`, or on by default as in some kernels), and the
//! panel can be as high as those, if the user wants it (`panel_config.rs`). Without a
//! notch it has its usual height.

use std::path::{Path, PathBuf};

use gtk::gdk;
use gtk::prelude::*;

use crate::panel_config::{match_notch, notch};
use crate::{PANEL_HEIGHT, monitors};

/// How high the panel is on this screen.
pub fn panel_height(monitor: &gdk::Monitor) -> i32 {
    let matched = match_notch().then(|| notch_height(monitor)).flatten();
    matched.unwrap_or(PANEL_HEIGHT)
}

/// How much of the screen's width the notch takes, with some air: 12% on a MacBook.
pub const WIDTH: f64 = 0.15;

/// Whether the panel is beside a notch on this screen, whichever height it has.
pub fn beside(monitor: &gdk::Monitor) -> bool {
    notch_height(monitor).is_some()
}

/// How high the strip beside the notch is, if the screen uses that.
fn notch_height(monitor: &gdk::Monitor) -> Option<i32> {
    let connector = monitor.connector().filter(|name| name.starts_with("eDP"))?;
    let geometry = monitor.geometry();
    let notch = notch()?;
    let size = (geometry.width(), geometry.height());
    height(notch, panel_pixels(&connector)?, size)
}

/// The highest panel of all screens, for a window whose screen isn't known yet.
pub fn highest_panel() -> i32 {
    let screens = monitors::every();
    let heights = screens.iter().map(panel_height);
    heights.max().unwrap_or(PANEL_HEIGHT)
}

/// How many pixels the screen has: its first mode, whichever is on.
fn panel_pixels(connector: &str) -> Option<(i32, i32)> {
    let end = format!("-{connector}");
    let screen = entries(Path::new("/sys/class/drm"))
        .into_iter()
        .find(|path| path.to_string_lossy().ends_with(&end))?;
    let modes = std::fs::read_to_string(screen.join("modes")).ok()?;
    let (width, height) = modes.lines().next()?.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

/// `notch` of the screen's `pixels`, on a screen that is now `size` large. None in a
/// mode of another shape, which leaves out the strip, and when the panel would be
/// lower than usual or unlikely high.
fn height(notch: i32, pixels: (i32, i32), size: (i32, i32)) -> Option<i32> {
    let shape = |(width, height): (i32, i32)| f64::from(width) / f64::from(height.max(1));
    if (shape(pixels) / shape(size) - 1.0).abs() > 0.01 {
        return None;
    }
    let height = f64::from(notch) * f64::from(size.1) / f64::from(pixels.1);
    let height = height.ceil() as i32;
    (PANEL_HEIGHT..=2 * PANEL_HEIGHT)
        .contains(&height)
        .then_some(height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: (i32, i32) = (2560, 1664);

    #[test]
    fn as_high_as_the_notch() {
        assert_eq!(height(64, AIR, (1280, 832)), Some(32));
        // 2944x1912 at 200%.
        assert_eq!(height(64, AIR, (1472, 956)), Some(37));
    }

    #[test]
    fn usual_height_without_the_strip_or_when_too_low() {
        assert_eq!(height(64, (2560, 1600), (1472, 956)), None);
        assert_eq!(height(64, AIR, (1280, 800)), None);
        assert_eq!(height(64, AIR, (1024, 666)), None);
        assert_eq!(height(64, AIR, (2560, 1664)), None);
    }
}
