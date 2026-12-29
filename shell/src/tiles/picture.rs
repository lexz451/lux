//! An icon as its file has it, SVG or PNG, drawn at any size. The file may be anything: any
//! package can bring an icon. So this is only for a process of its own, with limits
//! (`limits`): what reads and draws is written in safe Rust, and what still goes wrong
//! takes only that process with it.

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg;

/// The side of the square everything is measured and drawn in. 256 and 64 fit into it.
pub const SIDE: u32 = 512;
/// Larger files aren't read.
pub const MOST_BYTES: u64 = 8 << 20;
/// Neither side of a PNG may have more pixels. There are icons of 1024.
const LARGEST: u32 = 4096;
/// Smaller ones would be a blur on a tile.
const SMALLEST: u32 = 32;

pub enum Source {
    Svg(Box<usvg::Tree>),
    Png(Pixmap),
}

impl Source {
    pub fn read(data: &[u8]) -> Result<Source, String> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            // Its size before any memory is taken for it.
            let side = |at: usize| {
                let bytes = data.get(at..at + 4)?;
                Some(u32::from_be_bytes(bytes.try_into().ok()?))
            };
            match (side(16), side(20)) {
                (Some(w), Some(h)) if w.max(h) <= LARGEST && w.min(h) > 0 => {}
                size => return Err(format!("a PNG of the size {size:?}")),
            }
            let picture = Pixmap::decode_png(data).map_err(|err| err.to_string())?;
            return Ok(Source::Png(picture));
        }
        let error = |err: usvg::Error| err.to_string();
        // Not compressed: icon themes have no such files.
        let text = std::str::from_utf8(data).map_err(|err| err.to_string())?;
        // Older drawing programs write a line for it. What it may define is limited.
        let options = usvg::roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let document = usvg::roxmltree::Document::parse_with_options(text, options)
            .map_err(|err| err.to_string())?;
        // Text needs fonts, which aren't read here. Better no tile than one without its letters.
        if document.descendants().any(|part| is_seen_text(&part)) {
            return Err("an SVG with text".into());
        }
        // Pictures inside the file, but no other files.
        let mut resolvers = usvg::Resolvers::default();
        resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
        let options = usvg::Options::default();
        let tree = usvg::Tree::from_xmltree(&document, &options, &resolvers).map_err(error)?;
        Ok(Source::Svg(Box::new(tree)))
    }

    fn size(&self) -> (f32, f32) {
        match self {
            Source::Svg(tree) => (tree.size().width(), tree.size().height()),
            Source::Png(picture) => (picture.width() as f32, picture.height() as f32),
        }
    }

    pub fn too_small(&self) -> bool {
        matches!(self, Source::Png(picture) if picture.width().max(picture.height()) < SMALLEST)
    }

    /// Drawn into the square, whole and centered, and then moved and scaled by `place`.
    pub fn draw(&self, place: Transform) -> Option<Pixmap> {
        let (w, h) = self.size();
        let side = SIDE as f32;
        let scale = side / w.max(h);
        let fit = Transform::from_row(
            scale,
            0.0,
            0.0,
            scale,
            (side - w * scale) / 2.0,
            (side - h * scale) / 2.0,
        );
        let all = fit.post_concat(place);
        let mut picture = Pixmap::new(SIDE, SIDE)?;
        match self {
            Source::Svg(tree) => resvg::render(tree, all, &mut picture.as_mut()),
            Source::Png(png) => {
                let paint = PixmapPaint {
                    quality: FilterQuality::Bicubic,
                    ..Default::default()
                };
                picture.draw_pixmap(0, 0, png.as_ref(), &paint, all, None);
            }
        }
        Some(picture)
    }
}

/// Text in the picture. Drawing programs leave notes beside it, or hidden.
fn is_seen_text(part: &usvg::roxmltree::Node) -> bool {
    let hidden = |part: usvg::roxmltree::Node| {
        let style = part.attribute("style").unwrap_or_default();
        part.attribute("display") == Some("none")
            || style.replace(' ', "").contains("display:none")
            || part.tag_name().name() == "defs"
    };
    let page = part.document().root_element();
    let number = |text: Option<&str>| text?.trim_end_matches("px").parse::<f32>().ok();
    let height = page.attribute("viewBox").map_or_else(
        || number(page.attribute("height")),
        |view| number(view.split([' ', ',']).next_back()),
    );
    let below = number(part.attribute("y")) > height.map(|height| height * 1.2);
    part.tag_name().name() == "text"
        && !(below && height.is_some())
        && !part.ancestors().any(hidden)
}

/// Smaller by a whole number, each pixel the mean of those in its place.
pub fn shrink(picture: &Pixmap, side: u32) -> Option<Pixmap> {
    let by = (SIDE / side) as usize;
    let mut small = Pixmap::new(side, side)?;
    let (from, row) = (picture.data(), SIDE as usize * 4);
    for (at, value) in small.data_mut().iter_mut().enumerate() {
        let (pixel, part) = (at / 4, at % 4);
        let (x, y) = (pixel % side as usize * by, pixel / side as usize * by);
        let line = |line: usize| {
            let start = (y + line) * row + x * 4 + part;
            let values = from[start..].iter().step_by(4).take(by);
            values.map(|value| usize::from(*value)).sum::<usize>()
        };
        let sum: usize = (0..by).map(line).sum();
        *value = ((sum + by * by / 2) / (by * by)) as u8;
    }
    Some(small)
}

/// What this process may use from now on: enough for any icon there is.
pub fn limits() {
    let limit = |what, most: u64| {
        let most = libc::rlimit {
            rlim_cur: most,
            rlim_max: most,
        };
        // SAFETY: setrlimit only reads the struct.
        unsafe { libc::setrlimit(what, &most) }
    };
    limit(libc::RLIMIT_AS, 1 << 30);
    limit(libc::RLIMIT_CPU, 5);
    limit(libc::RLIMIT_CORE, 0);
    // No files: its input and output are open already.
    limit(libc::RLIMIT_NOFILE, 3);
    limit(libc::RLIMIT_FSIZE, 0);
    // SAFETY: both only change this process. A network of its own has no connections. Where
    // the system doesn't allow it, the unit's settings still keep the network away.
    unsafe {
        libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET);
        // Ends the process when it takes longer than this without using the processor.
        libc::alarm(10);
    }
}
