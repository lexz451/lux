//! Folders, files and devices in color: for `lux-tiles symbols`, from the same drawings as
//! the symbols. theme/icons/files.txt says which name gets what. Folders are made once for
//! each accent color, and `icons::set_accent` picks the ones GTK sees.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use lux_shell::{icons, palette};

use crate::color::Lab;
use crate::draw::Look;
use crate::symbols;

/// The side of a drawing here. A symbol has 16.
const SIDE: f64 = 128.0;
/// A folder's front, its symbol and its back: how light they are.
const FRONT: f32 = 0.81;
const ON_FRONT: f32 = 0.54;
const BACK: f32 = 0.64;
/// Accent colors with more color than this lose some, as in `pastel` in theme/generate.py.
const PASTEL: f32 = 0.09;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Folder,
    /// Its color, from `[pages]` in the palette.
    Page([u8; 3]),
    Tile,
    FullTile,
}

struct Entry {
    kind: Kind,
    symbol: Option<String>,
    names: Vec<String>,
}

impl Entry {
    fn in_accent(&self) -> bool {
        matches!(self.kind, Kind::Folder | Kind::FullTile)
    }
}

fn read_list(text: &str) -> Result<Vec<Entry>, String> {
    let mut list = Vec::new();
    let mut all = BTreeSet::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || format!("files.txt: {line}");
        let (what, names) = line.split_once(':').ok_or_else(bad)?;
        let mut words = what.split_whitespace();
        let kind = match words.next().ok_or_else(bad)? {
            "folder" => Kind::Folder,
            "page" => {
                let color = words.next().ok_or_else(bad)?;
                Kind::Page(color_of("pages", color).ok_or_else(bad)?)
            }
            "tile" => Kind::Tile,
            "full-tile" => Kind::FullTile,
            _ => return Err(bad()),
        };
        let symbol = words.next().map(str::to_owned);
        let names: Vec<String> = names.split_whitespace().map(str::to_owned).collect();
        if words.next().is_some() || names.is_empty() {
            return Err(bad());
        }
        for name in &names {
            if !all.insert(name.clone()) {
                return Err(format!("{name} is twice in files.txt"));
            }
        }
        list.push(Entry {
            kind,
            symbol,
            names,
        });
    }
    Ok(list)
}

fn color_of(section: &str, name: &str) -> Option<[u8; 3]> {
    let digits = palette::value(section, name).strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    (digits.len() == 6).then(|| [16, 8, 0].map(|shift| (number >> shift & 0xff) as u8))
}

// ------------------------------------------------------------------ drawing

fn hex(color: Lab) -> String {
    let [r, g, b] = color.rgb();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The same hue, so light and at most so colorful.
fn shade(color: Lab, l: f32, most: f32) -> String {
    hex(Lab::from_hue(l, color.chroma().min(most), color.hue()))
}

/// A symbol around a point. Its lines are `thick` times Lucide's.
struct Symbol<'a> {
    sources: &'a Path,
    drawing: &'a str,
}

impl Symbol<'_> {
    fn draw(&self, at: [f64; 2], size: f64, thick: f64, color: &str) -> Result<String, String> {
        let paths = symbols::paths(self.drawing, self.sources, thick, color)?;
        let [x, y] = at.map(|at| at - size / 2.0);
        let scale = size / symbols::SIDE;
        Ok(format!(
            "<g transform=\"translate({x} {y}) scale({scale})\">{paths}</g>"
        ))
    }
}

fn draw(entry: &Entry, accent: [u8; 3], sources: &Path) -> Result<String, String> {
    let symbol = entry.symbol.as_deref();
    let symbol = symbol.map(|drawing| Symbol { sources, drawing });
    let inside = match entry.kind {
        Kind::Folder => folder(Lab::new(accent), symbol)?,
        Kind::Page(color) => page(Lab::new(color), symbol)?,
        Kind::Tile => tile(None, symbol)?,
        Kind::FullTile => tile(Some(Lab::new(accent)), symbol)?,
    };
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SIDE}\" height=\"{SIDE}\" viewBox=\"0 0 {SIDE} {SIDE}\">{inside}</svg>\n"
    ))
}

fn folder(accent: Lab, symbol: Option<Symbol>) -> Result<String, String> {
    let (back, front) = (shade(accent, BACK, PASTEL), shade(accent, FRONT, PASTEL));
    let mut text = format!(
        "<path fill=\"{back}\" d=\"M24 16h22a12 12 0 0 1 9 4l6 7h43a12 12 0 0 1 12 12v60H12V28a12 12 0 0 1 12-12z\"/>\
         <path fill=\"{front}\" d=\"M24 38h80a12 12 0 0 1 12 12v52a12 12 0 0 1-12 12H24a12 12 0 0 1-12-12V50a12 12 0 0 1 12-12z\"/>"
    );
    if let Some(symbol) = symbol {
        let color = shade(accent, ON_FRONT, PASTEL + 0.01);
        text += &symbol.draw([64.0, 76.0], 44.0, 1.1, &color)?;
    }
    Ok(text)
}

fn page(color: Lab, symbol: Option<Symbol>) -> Result<String, String> {
    let fold = shade(color, color.l - 0.13, 1.0);
    let mut text = format!(
        "<path fill=\"{}\" d=\"M30 8h44l34 34v66a12 12 0 0 1-12 12H30a12 12 0 0 1-12-12V20A12 12 0 0 1 30 8z\"/>\
         <path fill=\"{fold}\" d=\"M74 8l34 34H84a10 10 0 0 1-10-10z\"/>",
        hex(color)
    );
    if let Some(symbol) = symbol {
        text += &symbol.draw([63.0, 78.0], 50.0, 1.1, &shade(color, 0.36, 0.07))?;
    }
    Ok(text)
}

/// As the tiles of apps are (draw.rs), so that they go together on the dock.
fn tile(accent: Option<Lab>, symbol: Option<Symbol>) -> Result<String, String> {
    let look = Look::from_palette();
    let side = SIDE * f64::from(look.tile);
    let start = (SIDE - side) / 2.0;
    let corner = side * f64::from(look.corner);
    let (top, bottom, on) = match accent {
        None => {
            let (top, bottom) = crate::draw::gray(look.plate);
            let gray = |l| hex(Lab::from_hue(l, 0.0, 0.0));
            (gray(top), gray(bottom), "#f2f2f2".to_owned())
        }
        Some(accent) => (
            shade(accent, look.plate, PASTEL),
            shade(accent, look.plate - 0.13, PASTEL),
            shade(accent, 0.87, PASTEL),
        ),
    };
    let mut text = format!(
        "<linearGradient id=\"a\" x2=\"0\" y2=\"1\"><stop stop-color=\"{top}\"/><stop offset=\"1\" stop-color=\"{bottom}\"/></linearGradient>\
         <linearGradient id=\"b\" x2=\"0\" y2=\"1\"><stop stop-color=\"#fff\" stop-opacity=\"{edge:.2}\"/><stop offset=\"1\" stop-color=\"#fff\" stop-opacity=\"{half:.2}\"/></linearGradient>\
         <rect x=\"{start}\" y=\"{start}\" width=\"{side}\" height=\"{side}\" rx=\"{corner}\" fill=\"url(#a)\"/>\
         <rect x=\"{inner}\" y=\"{inner}\" width=\"{less}\" height=\"{less}\" rx=\"{rounder}\" fill=\"none\" stroke=\"url(#b)\" stroke-width=\"1.4\"/>",
        edge = look.edge,
        half = look.edge / 2.0,
        inner = start + 0.7,
        less = side - 1.4,
        rounder = corner - 0.7,
    );
    if let Some(symbol) = symbol {
        text += &symbol.draw([SIDE / 2.0; 2], 72.0, 0.95, &on)?;
    }
    Ok(text)
}

// ------------------------------------------------------------------ all of them

/// Into the theme's folder; the names it has now.
pub fn build(sources: &Path, folder: &Path) -> Result<BTreeSet<String>, String> {
    let error = |err: std::io::Error| err.to_string();
    let text = fs::read_to_string(sources.join("files.txt")).map_err(error)?;
    let list = read_list(&text)?;
    let write = |entry: &Entry, accent: [u8; 3], to: &Path| {
        let (first, others) = entry.names.split_first().ok_or("no name")?;
        let picture =
            draw(entry, accent, sources).map_err(|err| format!("files.txt: {first}: {err}"))?;
        fs::write(to.join(format!("{first}.svg")), picture).map_err(error)?;
        for name in others {
            symlink(format!("{first}.svg"), to.join(format!("{name}.svg"))).map_err(error)?;
        }
        Ok::<_, String>(())
    };

    let to = folder.join("files");
    fs::create_dir_all(&to).map_err(error)?;
    for entry in list.iter().filter(|entry| !entry.in_accent()) {
        write(entry, [0; 3], &to)?;
    }
    for name in palette::keys("accents") {
        let accent = color_of("accents", name).ok_or_else(|| format!("[accents] {name}"))?;
        let to = folder.join(icons::ACCENTS).join(name);
        fs::create_dir_all(&to).map_err(error)?;
        for entry in list.iter().filter(|entry| entry.in_accent()) {
            write(entry, accent, &to)?;
        }
    }
    // Until the user's own is set, and for the login screen.
    let first = Path::new(icons::ACCENTS).join(icons::DEFAULT_ACCENT);
    symlink(first, folder.join(icons::ACCENT)).map_err(error)?;
    let mut names = BTreeSet::new();
    names.extend(list.into_iter().flat_map(|entry| entry.names));
    Ok(names)
}
