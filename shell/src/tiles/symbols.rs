//! The symbols of the theme: `lux-tiles symbols` turns Lucide's lines into shapes, since GTK
//! colors only what is filled. theme/icons/symbols.txt says which name gets which drawing.
//! All other symbols are Adwaita's, a little thinner to go with them. Run when Lux is
//! built, not on the user's computer (theme/build-symbols.sh).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::stroke::offset::StrokeOffset;
use i_overlay::mesh::float::style::{LineCap, LineJoin, OutlineStyle, StrokeStyle};
use lux_shell::icons;
use resvg::tiny_skia::{PathSegment, Point};
use resvg::usvg;

use crate::{files, update};

/// The side of a symbol. Everything here is measured in its pixels.
pub const SIDE: f64 = 16.0;
/// Lucide's lines are 2 wide in 24. A little thicker they go with the letters beside them.
const THICKER: f64 = 1.2;
/// What Adwaita's lose on each side: their lines are 2 wide, and Lucide's now 1.6.
const THINNER: f64 = 0.2;
/// How round the corners of Adwaita's get, where there is room.
const ROUNDER: f64 = 0.7;
/// The gap around a drawing laid over another.
const GAP: f64 = 0.8;
const SPECK: f64 = 0.15;
/// How strong a `dim` drawing is, as in Adwaita's.
const DIM: f32 = 0.35;

type Contour = Vec<[f64; 2]>;
/// Areas, each with its outline first and then its holes.
type Shapes = Vec<Vec<Contour>>;

/// GTK gives these a color of their own. The drawings have them as a plain color, since
/// usvg doesn't tell the class.
const CLASSES: [(&str, [u8; 3]); 3] = [
    ("error", [255, 0, 0]),
    ("warning", [255, 255, 0]),
    ("success", [0, 255, 0]),
];
const WHITE: [u8; 3] = [255; 3];

/// A part of a symbol, in one color and as strong.
#[derive(Clone)]
struct Layer {
    class: &'static str,
    opacity: f32,
    shapes: Shapes,
}

// ------------------------------------------------------------------ the list

/// How to make a symbol, from a line of symbols.txt.
#[derive(Clone, Debug, PartialEq)]
struct Recipe {
    drawing: String,
    dim: bool,
    over: Vec<String>,
}

struct Entry {
    recipe: Recipe,
    /// Also as in a mirror, for languages written from right to left.
    mirrored: bool,
}

fn read_list(text: &str) -> Result<BTreeMap<String, Entry>, String> {
    let mut list = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || format!("symbols.txt: {line}");
        let (recipe, names) = line.split_once(':').ok_or_else(bad)?;
        let mut words = recipe.split_whitespace();
        let drawing = words.next().ok_or_else(bad)?.to_owned();
        let (mut dim, mut over) = (false, Vec::new());
        for word in words {
            match word.strip_prefix('+') {
                Some(other) => over.push(other.to_owned()),
                None if word == "dim" => dim = true,
                None => return Err(bad()),
            }
        }
        let recipe = Recipe { drawing, dim, over };
        for name in names.split_whitespace() {
            let entry = Entry {
                recipe: recipe.clone(),
                mirrored: name.starts_with('~'),
            };
            let name = name.trim_start_matches('~').to_owned();
            if list.insert(name, entry).is_some() {
                return Err(format!("twice in {}", bad()));
            }
        }
    }
    Ok(list)
}

// ------------------------------------------------------------------ shapes

fn union(shapes: &Shapes) -> Shapes {
    shapes.simplify_shape(FillRule::NonZero)
}

fn cut(shapes: &Shapes, away: &Shapes) -> Shapes {
    shapes.overlay(away, OverlayRule::Difference, FillRule::NonZero)
}

fn common(shapes: &Shapes, other: &Shapes) -> Shapes {
    shapes.overlay(other, OverlayRule::Intersect, FillRule::NonZero)
}

/// Larger by so much on all sides, or smaller.
fn grow(shapes: &Shapes, by: f64) -> Shapes {
    let style = OutlineStyle::new(by).line_join(LineJoin::Round(0.1));
    union(&shapes.outline(&style))
}

fn area(shape: &[Contour]) -> f64 {
    let one = |contour: &Contour| {
        let next = contour.iter().cycle().skip(1);
        let sum: f64 = contour
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        sum.abs() / 2.0
    };
    let holes: f64 = shape.iter().skip(1).map(one).sum();
    shape.first().map_or(0.0, one) - holes
}

/// Without corners thinner than twice `radius`: what a round pen of that size can fill.
fn opened(shapes: &Shapes, radius: f64) -> Shapes {
    grow(&grow(shapes, -radius), radius)
}

/// The parts of a shape that `rest` lost, if they are more than specks.
fn lost(shapes: &Shapes, rest: &Shapes, near: f64, least: f64) -> Vec<Vec<Contour>> {
    let lost = cut(shapes, &grow(rest, near));
    lost.into_iter().filter(|part| area(part) > least).collect()
}

/// Adwaita's drawing thinner and with rounder ends. What is too fine for it stays.
fn softer(shapes: &Shapes) -> Shapes {
    let mut thin = grow(shapes, -THINNER);
    thin.extend(lost(shapes, &thin, THINNER * 1.6, 0.12));
    let thin = union(&thin);
    let mut round = opened(&thin, ROUNDER);
    for radius in [0.75, 0.5, 0.25].map(|part| ROUNDER * part) {
        let finer = opened(&thin, radius);
        let missing = lost(&finer, &round, 0.12, 0.02);
        if !missing.is_empty() {
            round.extend(common(&finer, &grow(&missing, 0.35)));
            round = union(&round);
        }
    }
    let missing = lost(&thin, &round, 0.15, 0.05);
    round.extend(common(&thin, &grow(&missing, 0.16)));
    // The inner corners a little too.
    grow(&grow(&union(&round), 0.15), -0.15)
}

fn mirror(layers: &[Layer]) -> Vec<Layer> {
    let mut layers = layers.to_vec();
    let points = layers.iter_mut().flat_map(|layer| &mut layer.shapes);
    for contour in points.flatten() {
        for point in &mut *contour {
            point[0] = SIDE - point[0];
        }
        // Keeps its direction, by which an outline differs from a hole.
        contour.reverse();
    }
    layers
}

// ------------------------------------------------------------------ reading a drawing

/// A path as straight lines short enough for any size a symbol is shown at.
fn contours(path: &usvg::Path, scale: f64) -> Vec<(Contour, bool)> {
    let place = path.abs_transform();
    let point = |at: Point| {
        let mut at = at;
        place.map_point(&mut at);
        [f64::from(at.x) * scale, f64::from(at.y) * scale]
    };
    let mut all: Vec<(Contour, bool)> = Vec::new();
    let curve = |all: &mut Vec<(Contour, bool)>, parts: &[[f64; 2]]| {
        let Some((line, _)) = all.last_mut() else {
            return;
        };
        let from = *line.last().unwrap_or(&parts[0]);
        let whole: Vec<_> = std::iter::once(from).chain(parts.iter().copied()).collect();
        let length: f64 = whole.windows(2).map(|p| distance(p[0], p[1])).sum();
        let steps = (length * 5.0).ceil().clamp(4.0, 40.0);
        for step in 1..=steps as usize {
            // De Casteljau's: between the points, between those, and so on.
            let (at, mut points) = (step as f64 / steps, whole.clone());
            while points.len() > 1 {
                points = points
                    .windows(2)
                    .map(|p| [0, 1].map(|i| p[0][i] + (p[1][i] - p[0][i]) * at))
                    .collect();
            }
            line.push(points[0]);
        }
    };
    for segment in path.data().segments() {
        match segment {
            PathSegment::MoveTo(to) => all.push((vec![point(to)], false)),
            PathSegment::LineTo(to) => {
                if let Some((line, _)) = all.last_mut() {
                    line.push(point(to));
                }
            }
            PathSegment::QuadTo(a, to) => curve(&mut all, &[point(a), point(to)]),
            PathSegment::CubicTo(a, b, to) => curve(&mut all, &[point(a), point(b), point(to)]),
            PathSegment::Close => {
                if let Some((_, closed)) = all.last_mut() {
                    *closed = true;
                }
            }
        }
    }
    for (line, closed) in &mut all {
        line.dedup_by(|a, b| distance(*a, *b) < 1e-4);
        if *closed && line.len() > 2 && distance(line[0], line[line.len() - 1]) < 1e-4 {
            line.pop();
        }
    }
    all
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A drawing's layers, from the lowest up. White takes away from those below it.
fn read(text: &str, thicker: f64) -> Result<Vec<Layer>, String> {
    let mut text = text.to_owned();
    for (class, [r, g, b]) in CLASSES {
        let color = format!("style=\"fill:#{r:02x}{g:02x}{b:02x}\"");
        text = text.replace(&format!("class=\"{class}\""), &color);
    }
    let resolvers = usvg::Resolvers::default();
    let tree = usvg::Tree::from_str(&text, &usvg::Options::default(), &resolvers);
    let tree = tree.map_err(|err| err.to_string())?;
    let scale = SIDE / f64::from(tree.size().width().max(tree.size().height()));
    let mut layers = Vec::new();
    read_group(tree.root(), 1.0, scale, thicker, &mut layers)?;
    Ok(layers)
}

fn read_group(
    group: &usvg::Group,
    opacity: f32,
    scale: f64,
    thicker: f64,
    layers: &mut Vec<Layer>,
) -> Result<(), String> {
    if group.clip_path().is_some() || group.mask().is_some() || !group.filters().is_empty() {
        return Err("more than shapes".into());
    }
    let opacity = opacity * group.opacity().get();
    for part in group.children() {
        let path = match part {
            usvg::Node::Group(group) => {
                read_group(group, opacity, scale, thicker, layers)?;
                continue;
            }
            usvg::Node::Path(path) if path.is_visible() => path,
            _ => continue,
        };
        let lines = contours(path, scale);
        if let Some(fill) = path.fill() {
            let rule = match fill.rule() {
                usvg::FillRule::NonZero => FillRule::NonZero,
                usvg::FillRule::EvenOdd => FillRule::EvenOdd,
            };
            let lines: Vec<_> = lines.iter().map(|(line, _)| line.clone()).collect();
            let shapes = lines.simplify_shape(rule);
            add(layers, fill.paint(), opacity * fill.opacity().get(), shapes)?;
        }
        if let Some(stroke) = path.stroke() {
            let place = path.abs_transform();
            let size = f64::from(place.sx.hypot(place.ky)) * scale;
            let style = StrokeStyle::new(f64::from(stroke.width().get()) * size * thicker);
            let style = match stroke.linecap() {
                usvg::LineCap::Butt => style,
                usvg::LineCap::Round => style
                    .start_cap(LineCap::Round(0.1))
                    .end_cap(LineCap::Round(0.1)),
                usvg::LineCap::Square => style.start_cap(LineCap::Square).end_cap(LineCap::Square),
            };
            let style = match stroke.linejoin() {
                usvg::LineJoin::Round => style.line_join(LineJoin::Round(0.1)),
                usvg::LineJoin::Bevel => style.line_join(LineJoin::Bevel),
                _ => style.line_join(LineJoin::Miter(0.5)),
            };
            let half = f64::from(stroke.width().get()) * size * thicker / 2.0;
            let line = |(line, closed): &(Contour, bool)| {
                // A ring too small for a hole, such as a dot.
                let inside: Shapes = line.simplify_shape(FillRule::NonZero);
                if *closed && !inside.is_empty() && grow(&inside, -half).is_empty() {
                    return grow(&inside, half);
                }
                line.stroke(style.clone(), *closed)
            };
            let shapes = union(&lines.iter().flat_map(line).collect());
            let opacity = opacity * stroke.opacity().get();
            add(layers, stroke.paint(), opacity, shapes)?;
        }
    }
    Ok(())
}

/// What has the same color becomes one shape: apart, a line would show where they touch.
fn add(
    layers: &mut Vec<Layer>,
    paint: &usvg::Paint,
    opacity: f32,
    shapes: Shapes,
) -> Result<(), String> {
    let usvg::Paint::Color(color) = paint else {
        return Err("more than colors".into());
    };
    let color = [color.red, color.green, color.blue];
    if color == WHITE {
        for layer in layers.iter_mut() {
            layer.shapes = cut(&layer.shapes, &shapes);
        }
        return Ok(());
    }
    let class = CLASSES.iter().find(|(_, value)| *value == color);
    let class = class.map_or("", |(class, _)| class);
    let same = layers
        .iter_mut()
        .find(|layer| layer.class == class && (layer.opacity - opacity).abs() < 0.01);
    match same {
        Some(layer) => {
            layer.shapes.extend(shapes);
            layer.shapes = union(&layer.shapes);
        }
        None => layers.push(Layer {
            class,
            opacity,
            shapes,
        }),
    }
    Ok(())
}

// ------------------------------------------------------------------ making one

fn make(recipe: &Recipe, sources: &Path) -> Result<Vec<Layer>, String> {
    make_as(recipe, sources, THICKER)
}

fn make_as(recipe: &Recipe, sources: &Path, thicker: f64) -> Result<Vec<Layer>, String> {
    let drawing = |name: &str| {
        let own = sources.join(format!("drawn/{name}.svg"));
        let file = if own.exists() {
            own
        } else {
            sources.join(format!("lucide/{name}.svg"))
        };
        let text = fs::read_to_string(&file).map_err(|err| format!("{}: {err}", file.display()))?;
        read(&text, thicker)
    };
    let mut layers = drawing(&recipe.drawing)?;
    if recipe.dim {
        for layer in &mut layers {
            layer.opacity *= DIM;
        }
    }
    for over in &recipe.over {
        let over = drawing(over)?;
        let whole: Shapes = over.iter().flat_map(|layer| layer.shapes.clone()).collect();
        let around = grow(&union(&whole), GAP);
        for layer in &mut layers {
            layer.shapes = cut(&layer.shapes, &around);
            // Not the specks that stay between the two.
            layer.shapes.retain(|shape| area(shape) > SPECK);
        }
        layers.extend(over);
    }
    Ok(layers)
}

/// A drawing in one color, for a larger picture: its paths, in a box of `SIDE`.
pub fn paths(name: &str, sources: &Path, thicker: f64, color: &str) -> Result<String, String> {
    let recipe = Recipe {
        drawing: name.to_owned(),
        dim: false,
        over: Vec::new(),
    };
    let layers = make_as(&recipe, sources, thicker)?;
    let line = |layer: &Layer| {
        let mut path = format!("<path fill=\"{color}\"");
        if layer.opacity < 1.0 {
            let _ = write!(path, " opacity=\"{:.2}\"", layer.opacity);
        }
        path + &format!(" d=\"{}\"/>", outline(layer))
    };
    Ok(layers.iter().map(line).collect())
}

/// A layer as SVG writes a path.
fn outline(layer: &Layer) -> String {
    let mut line = String::new();
    for contour in layer.shapes.iter().flatten() {
        for (at, [x, y]) in fewer(contour).iter().enumerate() {
            let start = if at == 0 { 'M' } else { 'L' };
            // To a thousandth, without zeros at the end.
            let round = |value: &f64| (value * 1000.0).round() / 1000.0;
            let _ = write!(line, "{start}{} {}", round(x), round(y));
        }
        line.push('Z');
    }
    line
}

/// As a file. The color is what GTK 3 looks for, and what is seen where nothing colors it.
fn svg(layers: &[Layer]) -> String {
    let mut text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SIDE}\" height=\"{SIDE}\" viewBox=\"0 0 {SIDE} {SIDE}\">"
    );
    for layer in layers {
        let line = outline(layer);
        if line.is_empty() {
            continue;
        }
        text += "<path fill=\"#2e3436\"";
        if !layer.class.is_empty() {
            let _ = write!(text, " class=\"{}\"", layer.class);
        }
        if layer.opacity < 1.0 {
            let _ = write!(text, " opacity=\"{:.2}\"", layer.opacity);
        }
        let _ = write!(text, " d=\"{line}\"/>");
    }
    text + "</svg>\n"
}

/// Without the points that make no difference to be seen (Douglas and Peucker's way).
fn fewer(contour: &Contour) -> Contour {
    const LEAST: f64 = 0.004;
    fn between(points: &[[f64; 2]], keep: &mut Contour) {
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return;
        };
        let length = distance(*first, *last);
        let off = |p: &[f64; 2]| {
            if length < 1e-9 {
                return distance(*p, *first);
            }
            let cross = (last[0] - first[0]) * (first[1] - p[1]);
            (cross - (first[0] - p[0]) * (last[1] - first[1])).abs() / length
        };
        let inner = 1..points.len().max(2) - 1;
        let farthest = inner.max_by(|a, b| off(&points[*a]).total_cmp(&off(&points[*b])));
        match farthest.filter(|at| off(&points[*at]) > LEAST) {
            Some(at) => {
                between(&points[..=at], keep);
                between(&points[at..], keep);
            }
            None => keep.push(*last),
        }
    }
    let mut whole = contour.clone();
    whole.extend(contour.first());
    let mut keep = Vec::new();
    between(&whole, &mut keep);
    keep
}

// ------------------------------------------------------------------ all of them

/// Where a symbol of a theme lies, by its name without the end.
fn symbols_in(folder: &Path) -> BTreeMap<String, PathBuf> {
    files_in(folder, 2)
        .into_iter()
        .filter_map(|file| {
            let name = file.file_name()?.to_str()?.strip_suffix(".svg")?.to_owned();
            Some((name, file))
        })
        .collect()
}

fn files_in(folder: &Path, deep: usize) -> Vec<PathBuf> {
    let Ok(files) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let paths = files.flatten().map(|file| file.path());
    paths
        .flat_map(|path| {
            if path.is_dir() && deep > 0 {
                files_in(&path, deep - 1)
            } else {
                vec![path]
            }
        })
        .collect()
}

/// Where the themes below have colored icons that aren't an app's.
const COLORED: [&str; 5] = [
    "scalable/devices",
    "scalable/legacy",
    "scalable/mimetypes",
    "scalable/places",
    "scalable/status",
];

/// The part of the theme that is the same for everyone, into `folder`: the symbols, the
/// folders and files (files.rs), and the colored icons of others that would be hidden by a
/// symbol. GTK looks for all of an icon's names in one theme before the next, so with a
/// symbol here and the colored one further down, it would show the symbol.
pub fn build(
    sources: &Path,
    adwaita: &Path,
    base: Option<&Path>,
    folder: &Path,
) -> Result<String, String> {
    let error = |err: io::Error| err.to_string();
    update::remove(folder).map_err(error)?;
    if icons::default_theme() != icons::TILES {
        return Ok("another theme is the default: no symbols".into());
    }
    let list = fs::read_to_string(sources.join("symbols.txt")).map_err(error)?;
    let list = read_list(&list)?;
    let theirs = symbols_in(&adwaita.join("symbolic"));
    if theirs.is_empty() {
        return Err(format!("no symbols in {}", adwaita.display()));
    }
    let to = folder.join("symbolic");
    fs::create_dir_all(&to).map_err(error)?;
    fs::write(folder.join("index.theme"), update::index()).map_err(error)?;

    // Each with what makes it, several at once.
    let mut jobs: Vec<(String, Option<&Entry>, Option<&PathBuf>)> = Vec::new();
    for (name, entry) in &list {
        jobs.push((format!("{name}-symbolic"), Some(entry), None));
    }
    let listed: BTreeSet<String> = list.keys().flat_map(|name| names(name)).collect();
    for (name, file) in &theirs {
        if !listed.contains(name) {
            jobs.push((name.clone(), None, Some(file)));
        }
    }
    let count = jobs.len();
    let jobs = Mutex::new(jobs.into_iter());
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) {
            scope.spawn(|| {
                while let Some((name, entry, file)) = { jobs.lock().unwrap().next() } {
                    let done = match (entry, file) {
                        (Some(entry), _) => listed_symbol(&name, entry, sources, &to),
                        (None, Some(file)) => their_symbol(&name, file, &to),
                        _ => Ok(()),
                    };
                    if let Err(err) = done {
                        failed.lock().unwrap().push(format!("{name}: {err}"));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap_or_default();
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    let files = files::build(sources, base, folder)?;
    let others = colored(adwaita, base, folder, &files).map_err(error)?;
    Ok(format!(
        "{count} symbols, {} of them in the list; {} names of folders and files, {others} of others",
        list.len(),
        files.len()
    ))
}

/// A symbol's names: the plain one, and the two that GTK has used for the mirrored one.
fn names(name: &str) -> [String; 3] {
    [
        format!("{name}-symbolic"),
        format!("{name}-symbolic-rtl"),
        format!("{name}-rtl-symbolic"),
    ]
}

fn listed_symbol(name: &str, entry: &Entry, sources: &Path, to: &Path) -> Result<(), String> {
    let write = |name: &str, layers: &[Layer]| {
        fs::write(to.join(format!("{name}.svg")), svg(layers)).map_err(|err| err.to_string())
    };
    let layers = make(&entry.recipe, sources)?;
    write(name, &layers)?;
    if entry.mirrored {
        let [_, one, other] = names(name.trim_end_matches("-symbolic"));
        let layers = mirror(&layers);
        write(&one, &layers)?;
        write(&other, &layers)?;
    }
    Ok(())
}

fn their_symbol(name: &str, file: &Path, to: &Path) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|err| err.to_string())?;
    // GTK's own words for lines, or more than shapes: as it is.
    let text = match read(&text, 1.0) {
        Ok(mut layers) if !text.contains("foreground-stroke") && !layers.is_empty() => {
            for layer in &mut layers {
                layer.shapes = softer(&layer.shapes);
            }
            svg(&layers)
        }
        _ => text,
    };
    fs::write(to.join(format!("{name}.svg")), text).map_err(|err| err.to_string())
}

/// The colored icons that Adwaita and the base theme have beside a symbol of ours, and we
/// have no picture for. How many there are.
fn colored(
    adwaita: &Path,
    base: Option<&Path>,
    folder: &Path,
    ours: &BTreeSet<String>,
) -> io::Result<usize> {
    let to = folder.join("colored");
    fs::create_dir_all(&to)?;
    let mut there = ours.clone();
    let mut count = 0;
    for theme in base.into_iter().chain([adwaita]) {
        for file in COLORED
            .iter()
            .flat_map(|part| files_in(&theme.join(part), 0))
        {
            let Some(name) = file.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            let symbol = folder.join(format!("symbolic/{name}-symbolic.svg"));
            if symbol.is_file() && there.insert(name.to_owned()) {
                // What a link leads to, not the link.
                fs::copy(&file, to.join(format!("{name}.svg")))?;
                count += 1;
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use resvg::tiny_skia::{Pixmap, Transform};

    use super::*;

    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

    fn sources() -> PathBuf {
        Path::new(REPO).join("theme/icons")
    }

    fn list() -> BTreeMap<String, Entry> {
        read_list(&fs::read_to_string(sources().join("symbols.txt")).unwrap()).unwrap()
    }

    fn drawn(text: &str, side: u32) -> Pixmap {
        let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
        let tree = usvg::Tree::from_str(text, &options, &resolvers).unwrap();
        let scale = side as f32 / tree.size().width();
        let mut picture = Pixmap::new(side, side).unwrap();
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut picture.as_mut(),
        );
        picture
    }

    fn strengths(picture: &Pixmap) -> impl Iterator<Item = i32> {
        picture
            .pixels()
            .iter()
            .map(|pixel| i32::from(pixel.alpha()))
    }

    /// Each word ending in "-symbolic" in a file, without that. Not files, which are the
    /// program's own.
    fn asked_for(text: &str) -> Vec<&str> {
        let part = |c: char| c.is_ascii_alphanumeric() || "+-._".contains(c);
        text.split(|c| !part(c))
            .filter_map(|word| word.strip_suffix("-symbolic"))
            .filter(|name| !name.is_empty())
            .collect()
    }

    #[test]
    fn has_every_symbol_lux_asks_for() {
        let list = list();
        let mut missing = BTreeSet::new();
        let mut found = 0;
        for folder in ["shell/src", "settings/pages", "session", "settings/patches"] {
            for file in files_in(&Path::new(REPO).join(folder), 3) {
                // This folder has the names of tests and of GTK.
                if file
                    .parent()
                    .is_some_and(|folder| folder.ends_with("tiles"))
                {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&file) else {
                    continue;
                };
                for name in asked_for(&text) {
                    found += 1;
                    if !list.contains_key(name) {
                        missing.insert(format!("{name} in {}", file.display()));
                    }
                }
            }
        }
        assert!(
            found > 100,
            "only {found} names: is the code elsewhere now?"
        );
        // Those that programs put together, or are told by others.
        let weather = "clear clear-night few-clouds few-clouds-night overcast fog showers \
            showers-scattered snow storm severe-alert tornado windy";
        let bluetooth = "audio-card audio-headphones audio-headset camera-photo camera-video computer \
            input-gaming input-keyboard input-mouse input-tablet modem multimedia-player \
            network-wireless phone printer scanner video-display";
        let power = "empty caution low good full full-charged caution-charging low-charging \
            good-charging full-charging missing";
        let mut others: Vec<String> = bluetooth.split_whitespace().map(str::to_owned).collect();
        others.extend(weather.split_whitespace().map(|n| format!("weather-{n}")));
        others.extend(power.split_whitespace().map(|n| format!("battery-{n}")));
        for level in (0..=100).step_by(10) {
            for end in ["", "-charging", "-plugged-in"] {
                others.push(format!("battery-level-{level}{end}"));
            }
        }
        missing.extend(others.into_iter().filter(|name| !list.contains_key(name)));
        assert!(
            missing.is_empty(),
            "add to theme/icons/symbols.txt: {missing:#?}"
        );
    }

    #[test]
    fn every_drawing_gives_a_symbol() {
        let mut used = files::drawings(&sources());
        for (name, entry) in list() {
            let layers = make(&entry.recipe, &sources()).unwrap_or_else(|err| panic!("{err}"));
            let text = svg(&layers);
            let seen = strengths(&drawn(&text, 16))
                .filter(|alpha| *alpha > 60)
                .count();
            assert!(seen > 3, "{name} is empty");
            assert!(!text.contains("stroke") && !text.contains("NaN"), "{name}");
            used.insert(entry.recipe.drawing);
            used.extend(entry.recipe.over);
        }
        for file in files_in(&sources().join("lucide"), 0) {
            let name = file.file_stem().unwrap().to_str().unwrap();
            assert!(
                used.contains(name) || name == "LICENSE",
                "{name} isn't used"
            );
        }
    }

    #[test]
    fn shapes_look_like_the_lines() {
        for file in files_in(&sources().join("lucide"), 0) {
            if file.extension().is_none_or(|end| end != "svg") {
                continue;
            }
            let lines = fs::read_to_string(&file).unwrap();
            let thick = lines.replace("stroke-width=\"2\"", "stroke-width=\"2.4\"");
            let shapes = svg(&read(&lines, THICKER).unwrap());
            let (one, other) = (drawn(&thick, 64), drawn(&shapes, 64));
            let far = |(a, b): (i32, i32)| (a - b).abs() > 90;
            // tiny-skia leaves a ring in dots that small, and only those are fuller here.
            let dots = lines.contains("r=\".5\"");
            let pairs = strengths(&one).zip(strengths(&other));
            let differ = pairs.filter(|p| far(*p) && !(dots && p.1 > p.0)).count();
            assert!(differ < 20, "{}: {differ}", file.display());
        }
    }

    /// At the size of the panel, on a screen with a scale of 1.
    #[test]
    fn states_can_be_told_apart() {
        let list = list();
        let levels = |end: &str| -> Vec<String> {
            let one = |level| format!("battery-level-{level}{end}");
            (0..=100).step_by(20).map(one).collect()
        };
        let named = |start: &str, ends: &str| -> Vec<String> {
            let one = |end| format!("{start}-{end}");
            ends.split_whitespace().map(one).collect()
        };
        let bars = "signal-none signal-weak signal-ok signal-good signal-excellent acquiring no-route offline";
        let mut wifi = named("network-wireless", bars);
        wifi.push("network-wireless-disabled".into());
        let mut charging: Vec<_> = ["battery-level-60", "battery-level-60-plugged-in"]
            .map(String::from)
            .into();
        charging.push("battery-level-60-charging".into());
        for states in [
            levels(""),
            levels("-charging"),
            levels("-plugged-in"),
            charging,
            wifi,
            named("network-cellular", bars),
            named("audio-volume", "muted low medium high overamplified"),
            named("microphone-sensitivity", "muted low medium high"),
            named("network-wired", "acquiring no-route disconnected"),
            named("network-vpn", "acquiring no-route disconnected disabled"),
            named("bluetooth", "active acquiring disconnected disabled"),
            named(
                "weather",
                "clear clear-night few-clouds few-clouds-night overcast fog showers showers-scattered snow storm",
            ),
        ] {
            let pictures: Vec<_> = states
                .iter()
                .map(|name| drawn(&svg(&make(&list[name].recipe, &sources()).unwrap()), 16))
                .collect();
            for (at, one) in pictures.iter().enumerate() {
                for (other, name) in pictures.iter().zip(&states).skip(at + 1) {
                    let differ: i32 = strengths(one)
                        .zip(strengths(other))
                        .map(|(a, b)| (a - b).abs())
                        .sum();
                    // In whole pixels.
                    let differ = f64::from(differ) / 255.0;
                    assert!(differ > 3.0, "{} and {name}: {differ:.1}", states[at]);
                }
            }
        }
    }

    /// Record is only a filled circle: nothing else may look like one.
    #[test]
    fn nothing_looks_like_record() {
        let list = list();
        let picture = |entry: &Entry| drawn(&svg(&make(&entry.recipe, &sources()).unwrap()), 16);
        let record = picture(&list["media-record"]);
        for (name, entry) in &list {
            if name == "media-record" {
                continue;
            }
            let other = picture(entry);
            let differ = strengths(&record).zip(strengths(&other));
            let differ: i32 = differ.map(|(a, b)| (a - b).abs()).sum();
            // In whole pixels, of about 175 that the circle has.
            let differ = f64::from(differ) / 255.0;
            assert!(differ > 40.0, "{name} looks like it: {differ:.1}");
        }
    }

    #[test]
    fn mirrored_where_adwaita_is() {
        let list = list();
        let mut missing = Vec::new();
        for name in symbols_in(Path::new("/usr/share/icons/Adwaita/symbolic")).keys() {
            if let Some(name) = name.strip_suffix("-symbolic-rtl")
                && let Some(entry) = list.get(name)
                && !entry.mirrored
            {
                missing.push(name.to_owned());
            }
        }
        assert!(missing.is_empty(), "add a ~ in symbols.txt: {missing:?}");
        let layers = make(&list["go-next"].recipe, &sources()).unwrap();
        let next = drawn(&svg(&mirror(&layers)), 32);
        let back = make(&list["go-previous"].recipe, &sources()).unwrap();
        let back = drawn(&svg(&back), 32);
        let differ = strengths(&next).zip(strengths(&back));
        assert!(differ.map(|(a, b)| (a - b).abs()).max().unwrap() < 40);
    }

    #[test]
    fn keeps_colors_and_strengths() {
        let text = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\">\
            <path class=\"error\" d=\"M1 1h5v5H1z\" fill=\"#123456\"/>\
            <path opacity=\".35\" d=\"M8 8h7v7H8z\"/><path fill=\"white\" d=\"M8 8h7v3H8z\"/></svg>";
        let made = svg(&read(text, 1.0).unwrap());
        assert!(made.contains("class=\"error\" d=\"M") && made.contains("opacity=\"0.35\""));
        assert_eq!(made.matches("<path").count(), 2);
        let picture = drawn(&made, 16);
        let at = |x, y| picture.pixel(x, y).unwrap().alpha();
        assert_eq!((at(2, 2), at(10, 9), at(7, 12)), (255, 0, 0));
        assert!((85..95).contains(&at(10, 13)));
    }

    #[test]
    fn colored_icons_are_not_hidden() {
        let adwaita = Path::new("/usr/share/icons/Adwaita");
        if !adwaita.join("symbolic").is_dir() || icons::default_theme() != icons::TILES {
            return;
        }
        let name = format!("lux-symbols-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        // A theme below with one of its own, which must stay before Adwaita's, and with one
        // that only GTK's fallback leads to.
        let base = folder.join("Base");
        fs::create_dir_all(base.join("scalable/legacy")).unwrap();
        for name in ["system-users", "folder", "of-its-own"] {
            fs::write(base.join(format!("scalable/legacy/{name}.svg")), name).unwrap();
        }
        let theme = folder.join("Tiles");
        build(&sources(), adwaita, Some(&base), &theme).unwrap();
        let text = |file: &str| fs::read_to_string(theme.join(file)).unwrap_or_default();
        assert_eq!(text("colored/system-users.svg"), "system-users");
        assert!(text("colored/folder.svg").is_empty() && text("colored/of-its-own.svg").is_empty());
        assert!(text("colored/avatar-default.svg").contains("<svg"));
        assert!(theme.join("symbolic/folder-symbolic.svg").exists());
        assert!(theme.join("symbolic/go-next-symbolic-rtl.svg").exists());
        let index = update::index();
        let folders = index
            .lines()
            .find_map(|line| line.strip_prefix("Directories="));
        for part in folders.unwrap().split(',') {
            assert!(index.contains(&format!("\n[{part}]\n")), "{part}");
            // Those of apps are lux-tiles' at login.
            assert!(
                part.ends_with("/apps") || theme.join(part).is_dir(),
                "{part}"
            );
        }
        // All of Adwaita's have one.
        for name in symbols_in(&adwaita.join("symbolic")).keys() {
            assert!(
                theme.join(format!("symbolic/{name}.svg")).exists(),
                "{name}"
            );
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn reads_the_list() {
        let list = read_list("# a\n\nwifi dim +dots +x: a ~b\n").unwrap();
        let recipe = Recipe {
            drawing: "wifi".into(),
            dim: true,
            over: vec!["dots".into(), "x".into()],
        };
        assert_eq!(list["a"].recipe, recipe);
        assert!(!list["a"].mirrored && list["b"].mirrored);
        for bad in ["a: b\nc: b", "wifi", "wifi faint: a", ": a"] {
            assert!(read_list(bad).is_err(), "{bad}");
        }
    }
}
