//! How much the picture behind the lock and login screens has to be darkened
//! for the white text on it.
//!
//! The lock screen's picture is measured when its copy is made, not when the
//! screen locks. Which screens there will be then nobody knows, and how a
//! picture is cropped depends on their shape: so it's measured for the usual
//! ones, and the darkest value counts. Without a value the lock screen takes one
//! that does for any picture (`VEIL` in theme/generate.py). The login screen
//! measures the user's picture the same way when it shows it.

use crate::luminance::{Area, Picture, measure};

/// 16:9 in several sizes, 16:10, 3:2, 4:3, 5:4, ultrawide, and upright, in
/// logical pixels.
const SCREENS: [(usize, usize); 11] = [
    (960, 540),
    (1366, 768),
    (1920, 1080),
    (2560, 1440),
    (1280, 800),
    (1504, 1003),
    (1024, 768),
    (1280, 1024),
    (3440, 1440),
    (1080, 1920),
    (800, 1280),
];
/// White text has a contrast of 4.5 on this gray, of 0 to 1.
const READABLE: f32 = 0.465;
/// Always this much, so that the text stands out.
const LEAST: f32 = 0.2;

/// How far down who and the password start, on a screen this high: after 11 of 18
/// rows. The pixels left over go to the first rows, as GTK 3's grid does it in
/// session/lock/lock.ui, so that both screens agree to the pixel.
pub fn account(height: usize) -> usize {
    height / 18 * 11 + (height % 18).min(11)
}

/// Where there's text without a surface of its own, on a screen of this size,
/// as session/lock/lock.ui and greeter/view.rs place it. Each is measured by
/// itself: a bright spot behind the message mustn't get lost in a dark sky.
fn text((width, height): (usize, usize)) -> [Area; 6] {
    let middle = |y, wide: usize, height| {
        let wide = wide.min(width);
        Area {
            x: (width - wide) / 2,
            y,
            width: wide,
            height,
        }
    };
    let account = account(height);
    let corner = |x| Area {
        x,
        y: height - 52,
        width: 340,
        height: 36,
    };
    [
        // The date and the time.
        middle(66, 440, 150),
        // What PAM says on the lock screen.
        middle(account.saturating_sub(116), 900, 100),
        // The names.
        middle(account + 70, 620, 30),
        // The message, and "Other User…".
        middle(account + 160, 460, 82),
        corner(16),
        corner(width - 356),
    ]
}

/// By how many percent to darken the picture. None if it can't be measured.
pub fn percent(picture: &Picture) -> Option<u32> {
    let mut brightest: f32 = 0.0;
    for screen in SCREENS {
        for area in text(screen) {
            brightest = brightest.max(measure(picture, screen, &[area])?.percentile(0.98));
        }
    }
    let gray = match brightest {
        value if value <= 0.003_130_8 => value * 12.92,
        value => 1.055 * value.powf(1.0 / 2.4) - 0.055,
    };
    let veil = (1.0 - READABLE / gray).max(LEAST);
    Some((veil * 100.0).ceil() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::luminance::contrast;
    use gtk::gdk_pixbuf::Pixbuf;

    fn gray(value: u8) -> Option<u32> {
        let picture = Picture {
            width: 1,
            height: 1,
            stride: 3,
            alpha: false,
            bytes: &[value; 3],
        };
        percent(&picture)
    }

    /// `VEIL` in theme/generate.py: for Lux's own picture and unmeasured ones.
    fn fixed() -> u32 {
        let generator = include_str!("../../theme/generate.py");
        let line = generator.lines().find(|line| line.starts_with("VEIL = "));
        let veil: f32 = line.unwrap()[7..].parse().unwrap();
        (veil * 100.0).round() as u32
    }

    #[test]
    fn places_the_account() {
        assert_eq!(account(800), 492);
        assert_eq!(account(1080), 660);
    }

    #[test]
    fn darkens_as_much_as_needed() {
        assert_eq!(gray(0), Some(20));
        assert_eq!(gray(119), Some(20));
        assert_eq!(gray(200), Some(41));
        // What the veil leaves of white.
        let left = ((1.0 - gray(255).unwrap() as f32 / 100.0 + 0.055) / 1.055).powf(2.4);
        assert!(contrast(1.0, left) >= 4.5);
    }

    #[test]
    fn the_fixed_value_does_for_every_picture() {
        assert_eq!(gray(255), Some(fixed()));
        // Of two digits, as session/lux-lock takes them.
        assert!((20..60).contains(&fixed()));
    }

    #[test]
    fn finds_a_bright_spot_on_any_screen() {
        // White only behind the message, on a screen as wide as the picture.
        let (width, height) = (1280, 800);
        let bytes: Vec<u8> = (0..width * height)
            .flat_map(|at| {
                let (x, y) = (at % width, at / width);
                let spot = (500..780).contains(&x) && (645..700).contains(&y);
                [if spot { 255 } else { 0 }; 3]
            })
            .collect();
        let picture = Picture {
            width,
            height,
            stride: width * 3,
            alpha: false,
            bytes: &bytes,
        };
        assert_eq!(percent(&picture), Some(fixed()));
    }

    #[test]
    fn measures_luxs_own() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/wallpaper.jpg");
        let picture = Pixbuf::from_file(file).unwrap();
        let bytes = picture.read_pixel_bytes();
        let needed = percent(&Picture {
            width: picture.width() as usize,
            height: picture.height() as usize,
            stride: picture.rowstride() as usize,
            alpha: picture.has_alpha(),
            bytes: &bytes,
        });
        eprintln!("Lux's own needs {needed:?}");
        assert!(needed.unwrap() <= fixed());
    }
}
