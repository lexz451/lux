//! Pictures in notifications: raw pixels (`image-data`), files and icon
//! names. All of them come from any app, so sizes are checked before use, and
//! only a small copy is kept.

use std::path::PathBuf;

use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk::prelude::*;
use gtk::{gio, glib};

/// Longest side of the copy kept: sharp at 2x where it's drawn (card.rs).
const KEEP: i32 = 96;
/// Largest picture read, per side, and the largest file.
const MAX_SIDE: i32 = 4096;
const MAX_FILE: u64 = 20 << 20;

#[derive(Clone, Debug)]
pub enum Picture {
    Icon(gio::Icon),
    Pixels(Pixbuf),
}

impl Picture {
    /// An icon name, a path or a `file://` address. None when it's empty or
    /// the file isn't a picture.
    pub fn from_name(name: &str) -> Option<Picture> {
        if name.is_empty() || name.len() > 4096 {
            return None;
        }
        let path = if name.starts_with("file://") {
            gio::File::for_uri(name).path()?
        } else if name.starts_with('/') {
            PathBuf::from(name)
        } else {
            return Some(Picture::Icon(gio::ThemedIcon::new(name).upcast()));
        };
        from_file(&path).map(Picture::Pixels)
    }

    /// The `image-data` hint: (width, height, bytes per row, has alpha, bits
    /// per sample, channels, pixels).
    pub fn from_data(value: &glib::Variant) -> Option<Picture> {
        if value.type_().as_str() != "(iiibiiay)" {
            return None;
        }
        let int = |index| value.child_value(index).get::<i32>();
        let (width, height, stride) = (int(0)?, int(1)?, int(2)?);
        let alpha = value.child_value(3).get::<bool>()?;
        let pixels = value.child_value(6);
        if int(4)? != 8 || int(5)? != if alpha { 4 } else { 3 } {
            return None;
        }
        if pixels.n_children() < needed(width, height, stride, alpha)? {
            return None;
        }
        let pixbuf = Pixbuf::from_bytes(
            &pixels.data_as_bytes(),
            Colorspace::Rgb,
            alpha,
            8,
            width,
            height,
            stride,
        );
        shrink(&pixbuf).map(Picture::Pixels)
    }
}

/// Bytes a picture of this shape takes, or None for one that can't be.
fn needed(width: i32, height: i32, stride: i32, alpha: bool) -> Option<usize> {
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return None;
    }
    let row = width * if alpha { 4 } else { 3 };
    // The last row needn't be padded.
    (stride >= row).then_some(())?;
    (stride as usize)
        .checked_mul(height as usize - 1)?
        .checked_add(row as usize)
}

/// A small copy that owns its pixels.
fn shrink(pixbuf: &Pixbuf) -> Option<Pixbuf> {
    let (width, height) = fit(pixbuf.width(), pixbuf.height());
    pixbuf.scale_simple(width, height, InterpType::Bilinear)
}

fn fit(width: i32, height: i32) -> (i32, i32) {
    let scale = (f64::from(KEEP) / f64::from(width.max(height))).min(1.0);
    let side = |side: i32| ((f64::from(side) * scale).round() as i32).max(1);
    (side(width), side(height))
}

fn from_file(path: &std::path::Path) -> Option<Pixbuf> {
    // A pipe or a device could block forever.
    let file = std::fs::metadata(path).ok()?;
    if !file.is_file() || file.len() > MAX_FILE {
        return None;
    }
    let (_, width, height) = Pixbuf::file_info(path)?;
    if width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    Pixbuf::from_file_at_scale(path, KEEP, KEEP, true).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(width: i32, height: i32, stride: i32, alpha: bool, channels: i32, len: usize) -> bool {
        let value = (width, height, stride, alpha, 8i32, channels, vec![0u8; len]).to_variant();
        Picture::from_data(&value).is_some()
    }

    #[test]
    fn reads_pixels() {
        assert!(data(2, 2, 8, true, 4, 16));
        assert!(data(2, 2, 8, false, 3, 14));
        assert!(data(300, 200, 900, false, 3, 180_000));
    }

    #[test]
    fn refuses_pixels_that_dont_add_up() {
        assert!(!data(2, 2, 8, true, 4, 15));
        assert!(!data(2, 2, 4, true, 4, 16));
        assert!(!data(2, 2, 8, true, 3, 16));
        assert!(!data(0, 2, 8, true, 4, 16));
        assert!(!data(-1, -1, -4, true, 4, 16));
        assert!(!data(i32::MAX, i32::MAX, i32::MAX, true, 4, 16));
        assert!(!data(1, 4096, i32::MAX, true, 4, 16));
        assert!(Picture::from_data(&"pixels".to_variant()).is_none());
    }

    #[test]
    fn shrinks_and_keeps_the_shape() {
        assert_eq!(fit(48, 24), (48, 24));
        assert_eq!(fit(960, 480), (96, 48));
        assert_eq!(fit(4096, 1), (96, 1));
    }

    #[test]
    fn files_that_arent_pictures() {
        assert!(Picture::from_name("").is_none());
        assert!(Picture::from_name("/dev/zero").is_none());
        assert!(Picture::from_name("/nonexistent.png").is_none());
        assert!(Picture::from_name("file:///etc/passwd").is_none());
        assert!(matches!(
            Picture::from_name("mail-unread"),
            Some(Picture::Icon(_))
        ));
    }
}
