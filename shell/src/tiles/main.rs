//! App icons on tiles of one shape: `lux-tiles` makes an icon theme out of the icons of the
//! apps on this computer, in the user's own folder. It runs at login and when apps come and
//! go (session/systemd/lux-tiles.path), draws what is new and ends.
//!
//!   lux-tiles          bring the theme up to date
//!   lux-tiles draw     one icon, from its input to its output. Only for lux-tiles itself.
//!   lux-tiles show FILE OUT    a file's tile as a PNG, to look at
//!   lux-tiles symbols SOURCES FOLDER [BASE]    the theme's symbols, from theme/icons. For
//!                      theme/build-symbols.sh; BASE is MoreWaita's folder, if it's there

mod color;
mod draw;
mod files;
mod find;
mod measure;
mod picture;
mod symbols;
mod update;

use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::SystemTime;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::{icons, own_settings, palette, real_session};
use resvg::tiny_skia::Transform;

use draw::Look;
use picture::Source;

/// Another number draws all tiles again. For a change to the rule, not to the palette.
const RULE: u32 = 1;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        [] => keep_up(),
        ["draw"] => draw_input(),
        ["show", file, out] => show(file, out),
        ["symbols", sources, folder] => make_symbols(sources, folder, None),
        ["symbols", sources, folder, base] => make_symbols(sources, folder, Some(base)),
        _ => Err("usage: lux-tiles".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lux-tiles: {err}");
            ExitCode::FAILURE
        }
    }
}

fn keep_up() -> Result<(), String> {
    // A nested session has folders of its own. Without them this would be the user's own
    // theme, changed by a program that is only being tried out.
    let home = glib::home_dir().join(".local/share");
    let own_folder = std::env::var_os("XDG_DATA_HOME").is_some_and(|data| Path::new(&data) != home);
    if !real_session() && !(own_settings() && own_folder) {
        return Err("only in a session of its own".into());
    }
    let folder = icons::folder();
    if icons::default_theme() != icons::TILES {
        return update::remove(&folder).map_err(|err| err.to_string());
    }

    let data = data_folders();
    let before = changed(&data);
    let themes = [palette::value("icons", "base"), "Adwaita", "hicolor"];
    let wanted = find::wanted(&find::Themes::new(&data, &themes));
    let program = std::env::current_exe().map_err(|err| err.to_string())?;
    let look = format!("{RULE} {:?}", Look::from_palette());
    // First, if the theme is there already: programs may be starting.
    set_accent();
    let start = std::time::Instant::now();
    let count = update::update(&folder, &wanted, &look, |data| {
        update::draw_apart(&program, data)
    })
    .map_err(|err| err.to_string())?;
    set_accent();
    if count > 0 {
        println!("drew {count} of {} in {:?}", wanted.len(), start.elapsed());
    }
    // Something was installed meanwhile: systemd doesn't look while this runs. As a new
    // process, since GLib keeps its list of apps.
    if changed(&data) != before {
        return Err(Command::new(program).exec().to_string());
    }
    Ok(())
}

/// Folders in the color chosen in Settings. lux-bridge follows it from then on.
fn set_accent() {
    let settings = gio::Settings::new("org.gnome.desktop.interface");
    if let Err(err) = icons::set_accent(&settings.string("accent-color")) {
        eprintln!("the color of folders: {err}");
    }
}

fn data_folders() -> Vec<PathBuf> {
    let mut data = vec![glib::user_data_dir()];
    data.extend(glib::system_data_dirs());
    data
}

/// When apps last came or went.
fn changed(data: &[PathBuf]) -> Vec<Option<SystemTime>> {
    let time = |folder: PathBuf| folder.metadata().ok()?.modified().ok();
    let folders = data.iter().map(|data| data.join("applications"));
    folders.map(time).collect()
}

fn draw_input() -> Result<(), String> {
    picture::limits();
    let mut data = Vec::new();
    std::io::stdin()
        .take(picture::MOST_BYTES)
        .read_to_end(&mut data)
        .map_err(|err| err.to_string())?;
    let pictures = make(&data)?;
    std::io::stdout()
        .write_all(&update::pack(&pictures))
        .map_err(|err| err.to_string())
}

/// A picture for each of `update::SIZES`.
fn make(data: &[u8]) -> Result<[Vec<u8>; 3], String> {
    let source = Source::read(data)?;
    if source.too_small() {
        return Err("too small for a tile".into());
    }
    let (tile, _) = draw::tile(&source, Look::from_palette()).ok_or("nothing to see")?;
    let plain = source.draw(Transform::identity()).ok_or("no memory")?;
    let small = |size: u32| {
        // The smallest without a tile, as in theme/icons/index.theme.
        let from = if size == 16 { &plain } else { &tile };
        let picture = picture::shrink(from, size).ok_or("no memory")?;
        picture.encode_png().map_err(|err| err.to_string())
    };
    let [a, b, c] = update::SIZES;
    Ok([small(a)?, small(b)?, small(c)?])
}

fn show(file: &str, out: &str) -> Result<(), String> {
    let data = std::fs::read(file).map_err(|err| err.to_string())?;
    let source = Source::read(&data)?;
    let (tile, kind) = draw::tile(&source, Look::from_palette()).ok_or("nothing to see")?;
    println!("{kind:?}");
    tile.save_png(out).map_err(|err| err.to_string())
}

fn make_symbols(sources: &str, folder: &str, base: Option<&str>) -> Result<(), String> {
    let base = base.map(Path::new);
    let adwaita = Path::new("/usr/share/icons/Adwaita");
    let done = symbols::build(Path::new(sources), adwaita, base, Path::new(folder))?;
    println!("{done}");
    Ok(())
}

#[cfg(test)]
mod tests;
