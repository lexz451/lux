//! The picture of what's playing, read from where the player says it is.

use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::pictures;

/// How much is read of a picture: for the pane's on scaled screens, and for wide
/// ones, which are cut to a square.
const KEEP: i32 = 4 * super::pane::COVER;
/// The bar's, on a screen at 200%.
const SMALL: i32 = 2 * super::item::COVER;
/// The longest address read: a `data:` one is the picture itself.
const MAX_ADDRESS: usize = 16 << 20;

/// A square one, in two sizes: scaled down from the large one, the bar's would be
/// jagged.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub large: gdk::Texture,
    pub small: gdk::Texture,
}

/// The picture at a `file:` or `data:` address. Nothing else: Lux gets nothing
/// from the internet by itself.
pub fn read(address: &str) -> Option<Cover> {
    if address.len() > MAX_ADDRESS {
        return None;
    }
    let pixels = if address.starts_with("file:///") {
        pictures::from_file(&gio::File::for_uri(address).path()?, KEEP)?
    } else {
        pictures::from_bytes(&data(address)?, KEEP)?
    };
    let (width, height) = (pixels.width(), pixels.height());
    let side = width.min(height);
    let pixels = pixels.new_subpixbuf((width - side) / 2, (height - side) / 2, side, side);
    let small = pixels.scale_simple(SMALL, SMALL, InterpType::Bilinear)?;
    Some(Cover {
        large: texture(&pixels),
        small: texture(&small),
    })
}

fn texture(pixels: &Pixbuf) -> gdk::Texture {
    let format = if pixels.has_alpha() {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    let texture = gdk::MemoryTexture::new(
        pixels.width(),
        pixels.height(),
        format,
        &pixels.read_pixel_bytes(),
        pixels.rowstride() as usize,
    );
    texture.upcast()
}

/// What's in a `data:image/png;base64,...` address.
fn data(address: &str) -> Option<Vec<u8>> {
    let (kind, data) = address.strip_prefix("data:")?.split_once(',')?;
    (kind.starts_with("image/") && kind.ends_with(";base64")).then(|| glib::base64_decode(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_only_from_here() {
        assert!(read("https://example.com/a.png").is_none());
        assert!(read("file://example.com/a.png").is_none());
        assert!(read("file:///etc/passwd").is_none());
        assert!(read("").is_none());
        assert!(data("data:text/html;base64,AAAA").is_none());
        assert!(data("data:image/png,AAAA").is_none());
        // One pixel.
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        assert_eq!(read(png).unwrap().large.width(), 1);
    }
}
