//! Folders, files and devices in color: for `lux-tiles symbols`, from the same drawings as
//! the symbols. theme/icons/files.txt says which name gets what. Folders are made once for
//! each accent color, and `icons::set_accent` picks the ones GTK sees.

use std::collections::{BTreeSet, HashMap};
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
        "<path fill=\"{back}\" d=\"M24 16h22a12 12 0 0 1 9 4l6 7h43a12 12 0 0 1 12 12v11H12V28a12 12 0 0 1 12-12z\"/>\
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

/// Into the theme's folder; the names it has now. `base` is the theme below.
pub fn build(
    sources: &Path,
    base: Option<&Path>,
    folder: &Path,
) -> Result<BTreeSet<String>, String> {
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

    // The rest of its types too: Files takes the first of a type's names that any theme has,
    // so a page of another look would come before our `text-x-generic`.
    let kinds = fs::read_to_string("/usr/share/mime/generic-icons").unwrap_or_default();
    let kinds: HashMap<&str, &str> = kinds
        .lines()
        .filter_map(|line| line.split_once(':'))
        .collect();
    let theirs = base.map(|base| fs::read_dir(base.join("scalable/mimetypes")));
    for file in theirs.into_iter().flatten().flatten().flatten() {
        let file = file.file_name();
        let Some(name) = file.to_str().and_then(|name| name.strip_suffix(".svg")) else {
            continue;
        };
        if names.contains(name) {
            continue;
        }
        let page = kind_of(name, &kinds, &names);
        symlink(format!("{page}.svg"), to.join(&file)).map_err(error)?;
        names.insert(name.to_owned());
    }
    Ok(names)
}

/// In names that office suites and Google Drive have for theirs, and the page they get.
const OFFICE: [(&str, &str); 7] = [
    ("spreadsheet", "x-office-spreadsheet"),
    ("table", "x-office-spreadsheet"),
    ("database", "x-office-database"),
    ("presentation", "x-office-presentation"),
    ("slides", "x-office-presentation"),
    ("draw", "x-office-drawing"),
    ("doc", "x-office-document"),
];

/// The page for a type the list doesn't have: by what the system's list of types says, by
/// its group, or by its name.
fn kind_of(name: &str, kinds: &HashMap<&str, &str>, names: &BTreeSet<String>) -> String {
    let kind = kinds.get(name.replacen('-', "/", 1).as_str()).copied();
    let kind = kind.map(str::to_owned).or_else(|| {
        let (group, _) = name.split_once('-')?;
        (group != "application").then(|| format!("{group}-x-generic"))
    });
    if let Some(kind) = kind.filter(|kind| names.contains(kind)) {
        return kind;
    }
    let office = OFFICE.iter().find(|(part, _)| name.contains(part));
    let office = office.or_else(|| {
        let writer = name.contains("office") || name.starts_with("oasis");
        writer.then_some(&OFFICE[OFFICE.len() - 1])
    });
    let page = office.map_or("application-x-generic", |(_, page)| page);
    page.to_owned()
}

/// The symbols the list uses.
#[cfg(test)]
pub fn drawings(sources: &Path) -> BTreeSet<String> {
    let list = read_list(&fs::read_to_string(sources.join("files.txt")).unwrap()).unwrap();
    list.into_iter().filter_map(|entry| entry.symbol).collect()
}

#[cfg(test)]
mod tests {
    use resvg::{tiny_skia, usvg};

    use super::*;

    /// Made once for a test; it takes the folder away itself.
    fn built(name: &str) -> (std::path::PathBuf, BTreeSet<String>) {
        let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../theme/icons");
        let folder = std::env::temp_dir().join(format!("lux-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let names = build(&sources, None, &folder).unwrap();
        (folder, names)
    }

    fn drawn(file: &Path, side: u32) -> tiny_skia::Pixmap {
        let text = fs::read(file).unwrap_or_else(|err| panic!("{}: {err}", file.display()));
        let tree = usvg::Tree::from_data(
            &text,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .unwrap();
        let mut picture = tiny_skia::Pixmap::new(side, side).unwrap();
        let scale = side as f32 / tree.size().width();
        let place = tiny_skia::Transform::from_scale(scale, scale);
        resvg::render(&tree, place, &mut picture.as_mut());
        picture
    }

    fn difference(one: &tiny_skia::Pixmap, other: &tiny_skia::Pixmap) -> f64 {
        let pairs = one.data().iter().zip(other.data());
        let all: u64 = pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        all as f64 / one.data().len() as f64
    }

    #[test]
    fn every_name_has_a_picture() {
        let (folder, names) = built("files");
        let accents: Vec<_> = palette::keys("accents").collect();
        assert!(accents.contains(&icons::DEFAULT_ACCENT));
        for name in &names {
            let file = format!("{name}.svg");
            let once = folder.join("files").join(&file);
            let files: Vec<_> = if once.exists() {
                vec![once]
            } else {
                let one = |accent| folder.join("accents").join(accent).join(&file);
                accents.iter().map(one).collect()
            };
            for file in files {
                let picture = drawn(&file, 32);
                let seen = picture.pixels().iter().filter(|p| p.alpha() > 200).count();
                assert!(seen > 400, "{}: {seen}", file.display());
            }
            assert!(
                folder.join("accent").join(&file).exists()
                    || folder.join("files").join(&file).exists()
            );
        }
        // None of Adwaita's shows between them, nor a kind that GTK falls back on.
        let mut wanted: BTreeSet<String> =
            "text audio video image font package application inode message \
            multipart model chemical"
                .split_whitespace()
                .map(|kind| format!("{kind}-x-generic"))
                .collect();
        for part in ["devices", "mimetypes", "places"] {
            let there = fs::read_dir(format!("/usr/share/icons/Adwaita/scalable/{part}"));
            for file in there.into_iter().flatten().flatten() {
                let name = file.file_name().into_string().unwrap();
                wanted.insert(name.trim_end_matches(".svg").to_owned());
            }
        }
        let missing: Vec<_> = wanted.difference(&names).collect();
        assert!(missing.is_empty(), "add to files.txt: {missing:?}");
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The trash as the dock has it, on a screen with a scale of 1.
    #[test]
    fn a_full_trash_is_another_color() {
        let (folder, _) = built("trash");
        let empty = drawn(&folder.join("files/user-trash.svg"), 36);
        for accent in palette::keys("accents") {
            let full = format!("accents/{accent}/user-trash-full.svg");
            let differ = difference(&empty, &drawn(&folder.join(full), 36));
            // Slate is nearly gray: there the filled can does it.
            assert!(differ > 12.0, "{accent}: {differ:.1}");
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_type_not_in_the_list_gets_its_kind() {
        let kinds = HashMap::from([("application/x-song", "audio-x-generic")]);
        let names = ["audio-x-generic", "text-x-generic", "application-x-generic"];
        let names = names.map(str::to_owned).into();
        let kind = |name| kind_of(name, &kinds, &names);
        assert_eq!(kind("application-x-song"), "audio-x-generic");
        assert_eq!(kind("text-x-new"), "text-x-generic");
        assert_eq!(kind("gdslides"), "x-office-presentation");
        assert_eq!(kind("libreoffice-text"), "x-office-document");
        assert_eq!(kind("application-x-new"), "application-x-generic");
        assert_eq!(kind("org.x.Y-session"), "application-x-generic");
    }

    #[test]
    fn reads_the_list() {
        let list = read_list("# a\n\nfolder: a b\npage gray file: c\ntile usb: d\n").unwrap();
        assert!(list[0].in_accent() && list[0].symbol.is_none() && list[0].names.len() == 2);
        assert_eq!(list[1].kind, Kind::Page([0xc7; 3]));
        assert_eq!(list[2].symbol.as_deref(), Some("usb"));
        for bad in [
            "folder: a a",
            "page: a",
            "page nocolor file: a",
            "sheet: a",
            "folder a b: c",
            "folder:",
        ] {
            assert!(read_list(bad).is_err(), "{bad}");
        }
    }
}
