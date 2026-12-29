//! Which icons get a tile, and the file each one comes from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::icons;

/// Not an app's, but on the dock beside them: what an app without an icon gets.
const OTHERS: [&str; 1] = ["application-x-executable"];

/// The themes to look in, one after the other, each with its folders for icons.
pub struct Themes {
    folders: Vec<Vec<PathBuf>>,
    pixmaps: Vec<PathBuf>,
}

impl Themes {
    /// `data`: the folders that have `icons` in them, the user's own first.
    pub fn new(data: &[PathBuf], names: &[&str]) -> Themes {
        Themes {
            folders: names.iter().map(|name| folders(data, name)).collect(),
            pixmaps: data.iter().map(|data| data.join("pixmaps")).collect(),
        }
    }

    /// The best file for an icon: from the first theme that has it, an SVG before a PNG,
    /// and of those the largest.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        if name.is_empty() || name.contains('/') {
            return None;
        }
        let in_folders = |folders: &[PathBuf]| {
            ["svg", "png"].iter().find_map(|kind| {
                let file = format!("{name}.{kind}");
                let files = folders.iter().map(|folder| folder.join(&file));
                files.into_iter().find(|file| file.is_file())
            })
        };
        let mut themes = self.folders.iter().chain([&self.pixmaps]);
        themes.find_map(|theme| in_folders(theme))
    }
}

/// A theme's folders, the ones with the largest icons first.
fn folders(data: &[PathBuf], theme: &str) -> Vec<PathBuf> {
    let places = data.iter().map(|data| data.join("icons").join(theme));
    let places: Vec<PathBuf> = places.filter(|place| place.is_dir()).collect();
    let index = glib::KeyFile::new();
    let read = places.iter().any(|place| {
        let file = place.join("index.theme");
        index.load_from_file(file, glib::KeyFileFlags::NONE).is_ok()
    });
    if !read {
        return Vec::new();
    }
    let list = index
        .string("Icon Theme", "Directories")
        .unwrap_or_default();
    let mut names: Vec<(i32, &str)> = list
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.contains(".."))
        .map(|name| {
            let number = |key: &str| index.integer(name, key).unwrap_or(0);
            (
                number("Size").max(number("MaxSize")) * number("Scale").max(1),
                name,
            )
        })
        .collect();
    names.sort_by_key(|(size, _)| -size);
    names
        .iter()
        .flat_map(|(_, name)| places.iter().map(move |place| place.join(name)))
        .filter(|folder| folder.is_dir())
        .collect()
}

/// The tiles to make: their names, and the icons they are made from.
pub fn wanted(themes: &Themes) -> BTreeMap<String, PathBuf> {
    let mut tiles = BTreeMap::new();
    for name in OTHERS {
        if let Some(file) = themes.find(name) {
            tiles.insert(icons::alias(name), file);
        }
    }
    // All of them, also those that aren't in the menu: they have windows and notifications.
    for icon in gio::AppInfo::all().iter().filter_map(AppInfoExt::icon) {
        if let Some(path) = icon.downcast_ref::<gio::FileIcon>() {
            if let Some(path) = path.file().path()
                && !path
                    .file_stem()
                    .is_some_and(|name| symbol(&name.to_string_lossy()))
            {
                tiles.insert(icons::alias(&path.display().to_string()), path);
            }
        } else if let Some(icon) = icon.downcast_ref::<gio::ThemedIcon>()
            && let Some(name) = icon.names().first()
            && !symbol(name)
            && let Some(file) = themes.find(name)
        {
            tiles.insert(tile_name(name, &file), file);
        }
    }
    tiles
}

/// A symbol takes the color of the text beside it, on a tile it couldn't. Settings' pages
/// have menu entries with one.
fn symbol(name: &str) -> bool {
    name.ends_with("-symbolic") || name.ends_with("-symbolic-rtl")
}

/// The icon's own name, but not for one that stands for something else too, such as a
/// printer or a folder: a tile must not show up for those in lists of files.
fn tile_name(icon: &str, file: &Path) -> String {
    let shared = [
        "places",
        "devices",
        "mimetypes",
        "actions",
        "status",
        "emblems",
        "categories",
    ];
    let kinds = file.parent().into_iter().flat_map(Path::components);
    let mut kinds = kinds.filter_map(|part| part.as_os_str().to_str());
    if kinds.any(|kind| shared.contains(&kind)) {
        icons::alias(icon)
    } else {
        icon.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_best_file() {
        let data = std::env::temp_dir().join(format!("lux-tiles-find-{}", std::process::id()));
        let put = |file: &str, text: &str| {
            let file = data.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        put(
            "icons/A/index.theme",
            "[Icon Theme]\nDirectories=16/apps,64/apps,big/apps\n[16/apps]\nSize=16\n\
             [64/apps]\nSize=64\n[big/apps]\nSize=16\nMaxSize=512\n",
        );
        put(
            "icons/B/index.theme",
            "[Icon Theme]\nDirectories=s/apps,../../x\n[s/apps]\nSize=48\n",
        );
        for file in [
            "A/16/apps/a.png",
            "A/64/apps/a.png",
            "A/16/apps/b.svg",
            "A/64/apps/b.png",
        ] {
            put(&format!("icons/{file}"), "");
        }
        put("icons/B/s/apps/a.svg", "");
        put("icons/B/s/apps/c.svg", "");
        put("pixmaps/d.png", "");
        let themes = Themes::new(std::slice::from_ref(&data), &["None", "A", "B"]);
        let find = |name| {
            let file = themes.find(name)?;
            Some(file.strip_prefix(&data).unwrap().display().to_string())
        };
        assert_eq!(find("a").unwrap(), "icons/A/64/apps/a.png");
        assert_eq!(find("b").unwrap(), "icons/A/16/apps/b.svg");
        assert_eq!(find("c").unwrap(), "icons/B/s/apps/c.svg");
        assert_eq!(find("d").unwrap(), "pixmaps/d.png");
        assert_eq!(find("e"), None);
        assert_eq!(find("../../pixmaps/d"), None);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn symbols_get_no_tile() {
        assert!(symbol("org.gnome.Settings-sound-symbolic"));
        assert!(symbol("go-next-symbolic-rtl"));
        assert!(!symbol("org.gnome.Settings"));
        assert!(!symbol("org.x.symbolic-links"));
    }

    #[test]
    fn a_printer_stays_a_printer() {
        let name = |icon, file| tile_name(icon, Path::new(file));
        assert_eq!(
            name(
                "org.x.App",
                "/usr/share/icons/hicolor/scalable/apps/org.x.App.svg"
            ),
            "org.x.App"
        );
        assert_eq!(
            name(
                "printer",
                "/usr/share/icons/Adwaita/scalable/devices/printer.svg"
            ),
            icons::alias("printer")
        );
    }
}
