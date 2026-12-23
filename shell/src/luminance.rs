//! How bright a picture is behind something drawn on it, for text that has to
//! be readable there.

use std::sync::LazyLock;

/// Pixels as GdkPixbuf has them: 8 bits each of red, green, blue and, with
/// `alpha`, opacity.
pub struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub alpha: bool,
    pub bytes: &'a [u8],
}

/// A part of the screen, in its logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// WCAG's relative luminance, 0 to 1, of every pixel measured, sorted.
pub struct Luminances(Vec<f32>);

impl Luminances {
    pub fn mean(&self) -> f32 {
        self.0.iter().sum::<f32>() / self.0.len() as f32
    }

    /// `part` of the pixels, 0 to 1, are darker than this.
    pub fn percentile(&self, part: f32) -> f32 {
        let at = (part * self.0.len() as f32) as usize;
        self.0[at.min(self.0.len() - 1)]
    }
}

/// WCAG's contrast between two luminances, 1 to 21.
pub fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Measure a picture that covers a screen of this size, centered and cropped
/// as `gtk::ContentFit::Cover` does. None when there's nothing to measure, or
/// something else shows through the picture there.
pub fn measure(picture: &Picture, screen: (usize, usize), areas: &[Area]) -> Option<Luminances> {
    static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|value| match value as f32 / 255.0 {
            value if value <= 0.04045 => value / 12.92,
            value => ((value + 0.055) / 1.055).powf(2.4),
        })
    });
    let size = (picture.width as f64, picture.height as f64);
    let screen = (screen.0 as f64, screen.1 as f64);
    // Of the picture's pixels, for one of the screen's.
    let step = (size.0 / screen.0).min(size.1 / screen.1);
    let start = (
        (size.0 - screen.0 * step) / 2.0,
        (size.1 - screen.1 * step) / 2.0,
    );
    // The picture's pixels under the screen's pixel `at`, one at least.
    let under = |at: usize, start: f64, size: usize| {
        let first = ((start + at as f64 * step) as usize).min(size.saturating_sub(1));
        let end = (start + (at + 1) as f64 * step) as usize;
        first..end.min(size).max(first + 1)
    };
    let channels = if picture.alpha { 4 } else { 3 };
    let mut found = Vec::new();
    for area in areas {
        for y in area.y..area.y + area.height {
            let rows = under(y, start.1, picture.height);
            for x in area.x..area.x + area.width {
                let columns = under(x, start.0, picture.width);
                let (mut sum, mut count) = (0.0, 0.0);
                for row in rows.clone() {
                    let row = row * picture.stride;
                    let bytes = row + columns.start * channels..row + columns.end * channels;
                    for pixel in picture.bytes.get(bytes)?.chunks_exact(channels) {
                        if pixel.get(3).is_some_and(|alpha| *alpha < 255) {
                            return None;
                        }
                        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(|c| LINEAR[c as usize]);
                        sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        count += 1.0;
                    }
                }
                found.push(sum / count);
            }
        }
    }
    found.sort_by(f32::total_cmp);
    (!found.is_empty()).then_some(Luminances(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture from a function of the place, with rows padded as GdkPixbuf's.
    fn measured(
        (width, height): (usize, usize),
        alpha: bool,
        color: impl Fn(usize, usize) -> [u8; 4],
        screen: (usize, usize),
        area: [usize; 4],
    ) -> Option<Luminances> {
        let channels = if alpha { 4 } else { 3 };
        let stride = (width * channels).next_multiple_of(4) + 4;
        let mut bytes = vec![0; stride * height];
        for y in 0..height {
            for x in 0..width {
                let at = y * stride + x * channels;
                bytes[at..at + channels].copy_from_slice(&color(x, y)[..channels]);
            }
        }
        // GdkPixbuf's last row has no padding.
        bytes.truncate(stride * (height - 1) + width * channels);
        let picture = Picture {
            width,
            height,
            stride,
            alpha,
            bytes: &bytes,
        };
        let [x, y, width, height] = area;
        let area = Area {
            x,
            y,
            width,
            height,
        };
        measure(&picture, screen, &[area])
    }

    const WHITE: [u8; 4] = [255; 4];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn measures_luminance_not_brightness() {
        let gray = |_, _| [119, 119, 119, 255];
        let all = measured((10, 10), false, gray, (100, 100), [0, 0, 100, 100]).unwrap();
        assert!(near(all.mean(), 0.184));
        // The gray on which black and white are as readable.
        assert!((contrast(1.0, all.mean()) - contrast(0.0, all.mean())).abs() < 0.3);
        assert!(near(contrast(0.0, 1.0), 21.0));
        let green = measured((3, 3), false, |_, _| [0, 255, 0, 255], (9, 9), [0, 0, 9, 9]);
        assert!(near(green.unwrap().mean(), 0.7152));
    }

    #[test]
    fn measures_only_the_area() {
        let half = |x, _| if x < 50 { BLACK } else { WHITE };
        let at =
            |x, width| measured((100, 50), false, half, (200, 100), [x, 0, width, 30]).unwrap();
        assert_eq!(at(0, 100).mean(), 0.0);
        assert!(near(at(100, 100).mean(), 1.0));
        let both = at(50, 100);
        assert!(near(both.mean(), 0.5));
        assert_eq!(both.percentile(0.1), 0.0);
        assert!(near(both.percentile(0.9), 1.0) && near(both.percentile(1.0), 1.0));
    }

    #[test]
    fn crops_as_the_screen_does() {
        // White only in the middle square, which is all a square screen shows.
        let wide = |x: usize, _| {
            if (100..200).contains(&x) {
                WHITE
            } else {
                BLACK
            }
        };
        let square = measured((300, 100), false, wide, (50, 50), [0, 0, 50, 50]);
        assert!(near(square.unwrap().percentile(0.0), 1.0));
        let tall = |_, y: usize| {
            if (100..200).contains(&y) {
                WHITE
            } else {
                BLACK
            }
        };
        let top = measured((100, 300), false, tall, (400, 400), [0, 0, 400, 30]);
        assert!(near(top.unwrap().percentile(0.0), 1.0));
        // The whole picture, on a screen of its shape.
        let whole = measured((300, 100), false, wide, (600, 200), [0, 0, 600, 200]);
        assert!(near(whole.unwrap().mean(), 1.0 / 3.0));
    }

    #[test]
    fn averages_what_one_pixel_shows() {
        let dither = |x, y| if (x + y) % 2 == 0 { WHITE } else { BLACK };
        let all = measured((200, 200), false, dither, (100, 100), [0, 0, 100, 100]).unwrap();
        assert!(near(all.percentile(0.0), 0.5) && near(all.percentile(1.0), 0.5));
    }

    #[test]
    fn has_no_answer_for_what_it_cant_see() {
        let hole = |x, _| if x < 5 { [255, 255, 255, 200] } else { WHITE };
        let at = |x| measured((10, 10), true, hole, (10, 10), [x, 0, 5, 10]);
        assert!(at(0).is_none());
        assert!(near(at(5).unwrap().mean(), 1.0));
        let nothing = measured((10, 10), false, |_, _| WHITE, (10, 10), [0, 0, 0, 10]);
        assert!(nothing.is_none());
        // Past the screen's edge the picture's last pixels count.
        assert!(measured((10, 10), false, |_, _| WHITE, (10, 10), [5, 5, 50, 50]).is_some());
    }
}
