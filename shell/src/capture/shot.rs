//! Taking screenshots: grim for areas and screens, Wayfire itself for windows
//! (compositor/plugins/lux-capture), and wl-copy for the clipboard. wl-copy
//! stays behind to serve what it copied, so it outlives this program.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::wayfire;

use crate::config::Config;

const EDITED: &str = " (edited)";

/// A rectangle in the layout of all screens, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    /// As grim and wf-recorder take it.
    pub fn geometry(&self) -> String {
        format!("{},{} {}x{}", self.x, self.y, self.width, self.height)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Screen {
        output: String,
    },
    Area {
        output: String,
        area: Area,
    },
    /// The part of it on the screen, for recording.
    Window {
        id: i64,
        output: String,
        area: Area,
    },
}

/// Take a screenshot, save it, and copy it. The file, once all of it is done.
pub async fn take(target: &Target, config: &Config) -> Result<PathBuf, String> {
    let file = new_file(&config.screenshots(), "Screenshot", "png")?;
    match target {
        Target::Window { id, .. } => window(*id, config.window_shadow, &file).await?,
        _ => screen(target, config.pointer, &file).await?,
    }
    copy(&file).await?;
    Ok(file)
}

/// What a recording begins with, in a PNG file.
pub async fn first_picture(target: &Target, file: &Path) -> Result<(), String> {
    match target {
        Target::Window { id, .. } => window(*id, false, file).await,
        _ => screen(target, false, file).await,
    }
}

/// The screen as it is, in a PNG file.
async fn screen(target: &Target, pointer: bool, file: &Path) -> Result<(), String> {
    let mut args: Vec<OsString> = vec!["grim".into()];
    if pointer {
        args.push("-c".into());
    }
    match target {
        Target::Screen { output } => args.extend(["-o".into(), output.into()]),
        Target::Area { area, .. } | Target::Window { area, .. } => {
            args.extend(["-g".into(), area.geometry().into()]);
        }
    }
    args.push(file.into());
    run(&args, None).await
}

async fn window(id: i64, shadow: bool, file: &Path) -> Result<(), String> {
    let raw = glib::user_runtime_dir().join(format!("lux-capture-{}.raw", std::process::id()));
    let _ = std::fs::remove_file(&raw);
    let picture = wayfire::capture_window(id, &raw).map_err(|err| format!("Wayfire: {err}"));
    let pixels = std::fs::read(&raw);
    let _ = std::fs::remove_file(&raw);
    let (picture, pixels) = (picture?, pixels.map_err(|err| err.to_string())?);
    let file = file.to_owned();
    // Encoding a large window takes a moment.
    gio::spawn_blocking(move || save_window(picture, &pixels, shadow, &file))
        .await
        .map_err(|_| "encoding the picture failed".to_owned())?
}

fn save_window(
    picture: wayfire::Picture,
    pixels: &[u8],
    shadow: bool,
    file: &Path,
) -> Result<(), String> {
    let [x, y, width, height] = if shadow {
        [0, 0, picture.width, picture.height]
    } else {
        picture.window
    };
    let stride = picture.width * 4;
    let fits = x + width <= picture.width && y + height <= picture.height;
    if !fits || width == 0 || height == 0 || pixels.len() != stride * picture.height {
        return Err("Wayfire's picture has the wrong size".into());
    }
    // From the first pixel shown to the last.
    let start = y * stride + x * 4;
    let end = (y + height - 1) * stride + (x + width) * 4;
    let texture = gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &glib::Bytes::from(&pixels[start..end]),
        stride,
    );
    texture.save_to_png(file).map_err(|err| err.to_string())
}

/// Put a PNG file's picture on the clipboard.
pub async fn copy(file: &Path) -> Result<(), String> {
    let args = ["wl-copy", "--type", "image/png"].map(OsString::from);
    run(&args, Some(file)).await
}

async fn run(args: &[OsString], input: Option<&Path>) -> Result<(), String> {
    let name = args[0].to_string_lossy().into_owned();
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
    if let Some(input) = input {
        launcher.set_stdin_file_path(Some(input));
    }
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    let result = match launcher.spawn(&args) {
        Ok(process) => process.wait_check_future().await,
        Err(err) => Err(err),
    };
    result.map_err(|err| format!("{name}: {err}"))
}

/// A name for a new file, "Screenshot 2026-12-22 15-04-05.png", in a folder
/// that's made if needed.
pub fn new_file(folder: &Path, what: &str, extension: &str) -> Result<PathBuf, String> {
    let error = |err: io::Error| format!("{}: {err}", folder.display());
    std::fs::create_dir_all(folder).map_err(error)?;
    let now = glib::DateTime::now_local().and_then(|now| now.format("%Y-%m-%d %H-%M-%S"));
    let now = now.map_err(|err| err.to_string())?;
    Ok(free_name(folder, &format!("{what} {now}"), extension))
}

/// Where an edit of a screenshot goes: beside it, "Screenshot … (edited).png".
/// Editing that one again gives "(edited) (2)".
pub fn edited_file(file: &Path) -> PathBuf {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let name = name.split(EDITED).next().unwrap_or_default();
    let folder = file.parent().unwrap_or(file);
    free_name(folder, &format!("{name}{EDITED}"), "png")
}

fn free_name(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let first = folder.join(format!("{name}.{extension}"));
    std::iter::once(first)
        .chain((2..).map(|n| folder.join(format!("{name} ({n}).{extension}"))))
        .find(|path| !path.exists())
        .expect("the numbers don't end")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_dont_collide() {
        let folder = std::env::temp_dir().join(format!("lux-capture-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = free_name(&folder, "a", "png");
        assert_eq!(first, folder.join("a.png"));
        std::fs::write(&first, "").unwrap();
        assert_eq!(free_name(&folder, "a", "png"), folder.join("a (2).png"));

        let edited = edited_file(&first);
        assert_eq!(edited, folder.join("a (edited).png"));
        std::fs::write(&edited, "").unwrap();
        let again = folder.join("a (edited) (2).png");
        assert_eq!(edited_file(&edited), again);
        assert_eq!(edited_file(&first), again);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn refuses_pictures_of_the_wrong_size() {
        let picture = wayfire::Picture {
            width: 4,
            height: 4,
            window: [2, 2, 3, 1],
        };
        let file = Path::new("/nonexistent/a.png");
        assert!(save_window(picture, &[0; 64], false, file).is_err());
        assert!(save_window(picture, &[0; 60], true, file).is_err());
    }
}
