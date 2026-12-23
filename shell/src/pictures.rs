//! Small copies of pictures that other programs name: checked before they're
//! read, and never from the internet.

use std::path::Path;

use gtk::gdk_pixbuf::{Pixbuf, PixbufLoader};
use gtk::prelude::*;

/// Largest picture read, per side, and the largest file.
pub const MAX_SIDE: i32 = 4096;
const MAX_FILE: u64 = 20 << 20;

/// A copy of the picture in a file, `keep` pixels at its longer side at most.
/// Waits for the disk.
pub fn from_file(path: &Path, keep: i32) -> Option<Pixbuf> {
    // A pipe or a device could block forever.
    let file = std::fs::metadata(path).ok()?;
    if !file.is_file() || file.len() > MAX_FILE {
        return None;
    }
    let (_, width, height) = Pixbuf::file_info(path)?;
    if width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    Pixbuf::from_file_at_scale(path, keep, keep, true).ok()
}

/// The same for a picture in memory.
pub fn from_bytes(bytes: &[u8], keep: i32) -> Option<Pixbuf> {
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    let loader = PixbufLoader::new();
    loader.connect_size_prepared(move |loader, width, height| {
        // Too large: as good as nothing.
        let (width, height) = if width > MAX_SIDE || height > MAX_SIDE {
            (1, 1)
        } else {
            fit(width, height, keep)
        };
        loader.set_size(width, height);
    });
    let written = loader.write(bytes);
    // Also after an error, or it complains.
    let closed = loader.close();
    written.and(closed).ok()?;
    loader.pixbuf()
}

/// This shape, `keep` at its longer side at most.
pub fn fit(width: i32, height: i32, keep: i32) -> (i32, i32) {
    let scale = (f64::from(keep) / f64::from(width.max(height))).min(1.0);
    let side = |side: i32| ((f64::from(side) * scale).round() as i32).max(1);
    (side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_and_keeps_the_shape() {
        assert_eq!(fit(48, 24, 96), (48, 24));
        assert_eq!(fit(960, 480, 96), (96, 48));
        assert_eq!(fit(4096, 1, 96), (96, 1));
    }

    #[test]
    fn reads_only_pictures() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpaper.jpg");
        let small = from_file(&file, 96).unwrap();
        assert_eq!(small.width().max(small.height()), 96);
        let small = from_bytes(&std::fs::read(file).unwrap(), 96).unwrap();
        assert_eq!(small.width().max(small.height()), 96);
        assert!(from_file(Path::new("/dev/zero"), 96).is_none());
        assert!(from_file(Path::new("/etc/passwd"), 96).is_none());
        assert!(from_bytes(b"not a picture", 96).is_none());
        assert!(from_bytes(b"", 96).is_none());
    }
}
