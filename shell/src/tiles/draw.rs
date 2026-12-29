//! The rule: how an icon becomes a tile. An icon that is a plate already, square or round,
//! fills the tile, and its own ground is carried on into the corners. Any other goes on a
//! plate in a dark shade of its own color.

use lux_shell::palette;
use resvg::tiny_skia::{Pixmap, PremultipliedColorU8, Transform};

use crate::color::Lab;
use crate::measure::{Icon, mean, outside};
use crate::picture::{SIDE, Source};

/// Above this, an icon's own ground is no single color that could be carried on.
const UNEVEN: f32 = 0.075;
/// A light plate, for icons that can't be seen on a dark one.
const LIGHT: f32 = 0.97;
/// From how dark on a tile gets the light line.
const DARK: f32 = 0.5;

/// `[icons]` in theme/palette.toml.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub tile: f32,
    pub corner: f32,
    pub fill: f32,
    pub plate: f32,
    pub edge: f32,
}

impl Look {
    pub fn from_palette() -> Look {
        let number = |key: &str, least: f32, most: f32| {
            let value = palette::value("icons", key).parse().unwrap_or(least);
            f32::clamp(value, least, most)
        };
        Look {
            tile: number("tile", 0.5, 1.0),
            corner: number("corner", 0.0, 0.5),
            fill: number("fill", 0.3, 1.0),
            plate: number("plate", 0.0, 1.0),
            edge: number("edge", 0.0, 1.0),
        }
    }
}

/// What became of an icon, for the tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// It was a plate itself.
    Whole,
    OnDark,
    OnLight,
}

/// None for a picture with nothing to see.
pub fn tile(source: &Source, look: Look) -> Option<(Pixmap, Kind)> {
    let icon = Icon::new(&source.draw(Transform::identity())?)?;
    if let Some(corner) = icon.plate {
        let ground = icon.ground();
        // Corners that are no rounder than the tile's are only cut.
        if corner <= look.corner * 2.0 + 0.07 || icon.uneven(&ground, corner) < UNEVEN {
            return Some((whole(source, &icon, &ground, look)?, Kind::Whole));
        }
    }
    on_plate(source, &icon, look)
}

/// The tile's pixels, for each what is on it (premultiplied, 0 to 1) and how light the line
/// around it is.
fn paint(
    look: Look,
    art: &Pixmap,
    line: f32,
    ground: impl Fn(f32, f32) -> [u8; 3],
    seen: impl Fn(usize) -> f32,
) -> Option<Pixmap> {
    let mut picture = Pixmap::new(SIDE, SIDE)?;
    let side = SIDE as f32;
    let (middle, half) = (side / 2.0, side * look.tile / 2.0);
    let corner = look.corner * 2.0 * half;
    let art = art.pixels();
    for (at, pixel) in picture.pixels_mut().iter_mut().enumerate() {
        let x = (at % SIDE as usize) as f32 + 0.5 - middle;
        let y = (at / SIDE as usize) as f32 + 0.5 - middle;
        let far = outside(x, y, half, corner);
        // Soft over one pixel.
        let there = (0.5 - far).clamp(0.0, 1.0);
        if there == 0.0 {
            continue;
        }
        // As a light from above: weaker at the bottom.
        let around = (0.5 + far + 4.0).clamp(0.0, 1.0) * line * (0.75 - 0.25 * y / half);
        let ground = ground((x + half) / (2.0 * half), (y + half) / (2.0 * half));
        let on = art[at];
        let seen = seen(at);
        let alpha = f32::from(on.alpha()) / 255.0 * seen;
        let mix = |on: u8, ground: u8| {
            let color = f32::from(on) * seen + f32::from(ground) * (1.0 - alpha);
            let color = color + (255.0 - color) * around;
            (color * there).round() as u8
        };
        let alpha = (there * 255.0).round() as u8;
        *pixel = PremultipliedColorU8::from_rgba(
            mix(on.red(), ground[0]).min(alpha),
            mix(on.green(), ground[1]).min(alpha),
            mix(on.blue(), ground[2]).min(alpha),
            alpha,
        )?;
    }
    Some(picture)
}

fn whole(source: &Source, icon: &Icon, ground: &[[Lab; 2]], look: Look) -> Option<Pixmap> {
    let side = SIDE as f32;
    // A little larger than the tile, so that no edge of the old plate shows.
    let size = side * look.tile + 2.0;
    let start = (side - size) / 2.0;
    let area = icon.area;
    let (w, h) = (area.width() as f32, area.height() as f32);
    let place = Transform::from_row(
        size / w,
        0.0,
        0.0,
        size / h,
        start - area.left as f32 * size / w,
        start - area.top as f32 * size / h,
    );
    let mut art = source.draw(place)?;

    let tone = mean(ground.iter().flatten().copied()).l;
    // As light as a gray plate, or it couldn't be seen on the dark dock. What is much
    // lighter than the ground stays as it is.
    let lift = (gray(look.plate).0 - 0.05 - tone).max(0.0);
    let raise = |color: Lab| Lab {
        l: color.l + lift * (1.0 - ((color.l - tone) / 0.45).clamp(0.0, 1.0)),
        ..color
    };
    if lift > 0.0 {
        for pixel in art.pixels_mut() {
            let color = pixel.demultiply();
            if color.alpha() > 0 {
                let [r, g, b] = raise(Lab::new([color.red(), color.green(), color.blue()])).rgb();
                *pixel = resvg::tiny_skia::ColorU8::from_rgba(r, g, b, color.alpha()).premultiply();
            }
        }
    }

    let depth = icon.depth(6);
    let line = if tone + lift < DARK { look.edge } else { 0.0 };
    let rows = ground.len();
    paint(
        look,
        &art,
        line,
        |x, y| {
            let [left, right] = ground[((y * rows as f32) as usize).min(rows - 1)];
            let mix = |a: f32, b: f32| a + (b - a) * x.clamp(0.0, 1.0);
            raise(Lab {
                l: mix(left.l, right.l),
                a: mix(left.a, right.a),
                b: mix(left.b, right.b),
            })
            .rgb()
        },
        |at| {
            // The same place in the icon as its file has it.
            let x = ((at % SIDE as usize) as f32 + 0.5 - start) * w / size + area.left as f32;
            let y = ((at / SIDE as usize) as f32 + 0.5 - start) * h / size + area.top as f32;
            let last = SIDE as usize - 1;
            depth[(y.max(0.0) as usize).min(last) * SIDE as usize + (x.max(0.0) as usize).min(last)]
        },
    )
}

/// How light a gray plate is at the top and at the bottom.
pub fn gray(plate: f32) -> (f32, f32) {
    (plate - 0.05, plate - 0.15)
}

fn on_plate(source: &Source, icon: &Icon, look: Look) -> Option<(Pixmap, Kind)> {
    let middle = look.plate - 0.08;
    let on_dark = icon.stands_out(middle);
    let dark = on_dark > 0.13 || on_dark >= icon.stands_out(LIGHT - 0.04);
    // Orange and yellow turn to brown when dark: gray for them.
    let hue = icon.hue.filter(|hue| !(0.35..2.1).contains(hue));
    let (top, bottom) = match (dark, hue) {
        (true, Some(hue)) => (
            Lab::from_hue(look.plate, 0.06, hue),
            Lab::from_hue(look.plate - 0.13, 0.05, hue),
        ),
        (true, None) => {
            let (top, bottom) = gray(look.plate);
            (
                Lab::from_hue(top, 0.0, 0.0),
                Lab::from_hue(bottom, 0.0, 0.0),
            )
        }
        (false, _) => {
            let hue = icon.hue.unwrap_or_default();
            let chroma = if icon.hue.is_some() { 1.0 } else { 0.0 };
            (
                Lab::from_hue(LIGHT, 0.015 * chroma, hue),
                Lab::from_hue(LIGHT - 0.08, 0.03 * chroma, hue),
            )
        }
    };

    let side = SIDE as f32;
    let tile = side * look.tile;
    let area = icon.area;
    let (w, h) = (area.width() as f32, area.height() as f32);
    let scale = (look.fill * tile / icon.outline.sqrt()).min(0.88 * tile / w.max(h));
    let place = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        side / 2.0 - (area.left as f32 + w / 2.0) * scale,
        side / 2.0 - (area.top as f32 + h / 2.0) * scale,
    );
    let art = source.draw(place)?;
    let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
    let picture = paint(
        look,
        &art,
        if dark { look.edge } else { 0.0 },
        |_, y| {
            Lab {
                l: mix(top.l, bottom.l, y),
                a: mix(top.a, bottom.a, y),
                b: mix(top.b, bottom.b, y),
            }
            .rgb()
        },
        |_| 1.0,
    )?;
    Some((picture, if dark { Kind::OnDark } else { Kind::OnLight }))
}
