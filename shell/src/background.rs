//! Desktop background: a layer-shell surface on the background layer that
//! fills the output, so the desktop isn't the compositor's bare background.
//!
//! It shows the picture chosen in Settings (GNOME's `picture-uri`, or
//! `picture-uri-dark` in dark style), scaled to cover the output. Without one,
//! or when it can't be read, it shows Lux's own wallpaper
//! (`assets/wallpaper.jpg`, built into the binary). Behind it is a gradient
//! from `style.rs`, seen until the picture is there.
//!
//! There may be a window per monitor. They share one `Wallpaper`, which has
//! the picture and all signal handlers and lives as long as the process.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

static WALLPAPER: &[u8] = include_bytes!("../assets/wallpaper.jpg");

const BACKGROUND_SCHEMA: &str = "org.gnome.desktop.background";
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

/// Pictures are scaled down to cover this, a 5K screen.
const COVER: (f64, f64) = (5120.0, 2880.0);
/// Neither side is longer than this, however narrow the picture.
const LONGEST: f64 = 16384.0;
/// From this brightness (0 to 255) of the picture's top, the panel's white
/// text needs a shade behind it.
const BRIGHT: f64 = 110.0;
/// A file being written changes many times.
const WAIT: Duration = Duration::from_millis(300);

pub fn window(app: &adw::Application) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_namespace(Some("lux-background"));
    window.set_layer(Layer::Background);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // -1: fill the whole output, under the panel too, ignoring its zone.
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.add_css_class("lux-background");

    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    let shade = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    shade.add_css_class("lux-shade");
    shade.set_valign(gtk::Align::Start);
    shade.set_visible(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&picture));
    overlay.add_overlay(&shade);
    window.set_child(Some(&overlay));

    WINDOWS.with(|wallpaper| {
        wallpaper.add(View {
            picture: picture.downgrade(),
            shade: shade.downgrade(),
        });
    });
    window
}

thread_local! {
    static WINDOWS: Rc<Wallpaper> = Wallpaper::new();
}

/// A window's widgets. Weak, so that a closed window goes away.
struct View {
    picture: glib::WeakRef<gtk::Picture>,
    shade: glib::WeakRef<gtk::Box>,
}

impl View {
    /// False once the window is gone.
    fn show(&self, image: &Image) -> bool {
        let (Some(picture), Some(shade)) = (self.picture.upgrade(), self.shade.upgrade()) else {
            return false;
        };
        picture.set_paintable(Some(&image.texture));
        shade.set_visible(image.bright);
        true
    }
}

/// A decoded picture. The windows share the texture.
struct Image {
    texture: gdk::Texture,
    /// White text at the top is hard to read.
    bright: bool,
}

/// The user's picture, or None for Lux's own.
type Choice = Option<PathBuf>;

struct Wallpaper {
    /// Background and interface. None where they're the host user's.
    settings: Option<(gio::Settings, gio::Settings)>,
    views: RefCell<Vec<View>>,
    image: RefCell<Option<Image>>,
    /// What `image` was made from. None: load it again.
    loaded: RefCell<Option<Choice>>,
    /// One picture is decoded at a time.
    loading: Cell<bool>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    file_changed: Cell<bool>,
}

impl Wallpaper {
    fn new() -> Rc<Self> {
        let installed = |schema| {
            gio::SettingsSchemaSource::default()
                .is_some_and(|all| all.lookup(schema, true).is_some())
        };
        let settings = (lux_shell::own_settings()
            && installed(BACKGROUND_SCHEMA)
            && installed(INTERFACE_SCHEMA))
        .then(|| {
            (
                gio::Settings::new(BACKGROUND_SCHEMA),
                gio::Settings::new(INTERFACE_SCHEMA),
            )
        });
        let wallpaper = Rc::new(Self {
            settings,
            views: RefCell::default(),
            image: RefCell::default(),
            loaded: RefCell::default(),
            loading: Cell::new(false),
            monitor: RefCell::default(),
            file_changed: Cell::new(false),
        });
        if let Some((background, interface)) = &wallpaper.settings {
            for (settings, key) in [
                (background, "picture-uri"),
                (background, "picture-uri-dark"),
                (interface, "color-scheme"),
            ] {
                let weak = Rc::downgrade(&wallpaper);
                settings.connect_changed(Some(key), move |_, _| {
                    if let Some(wallpaper) = weak.upgrade() {
                        wallpaper.refresh();
                    }
                });
            }
        }
        wallpaper
    }

    fn add(self: &Rc<Self>, view: View) {
        let mut views = self.views.borrow_mut();
        views.retain(|view| view.picture.upgrade().is_some());
        if let Some(image) = &*self.image.borrow() {
            view.show(image);
        }
        views.push(view);
        drop(views);
        self.refresh();
    }

    /// The user's choice. A setting nobody changed says GNOME's wallpaper, so
    /// only what the user set counts.
    fn choice(&self) -> Choice {
        let (background, interface) = self.settings.as_ref()?;
        let set = |key: &str| background.user_value(key)?.get::<String>();
        choose(
            set("picture-uri"),
            set("picture-uri-dark"),
            interface.string("color-scheme") == "prefer-dark",
        )
    }

    /// Load the chosen picture, unless it is already there.
    fn refresh(self: &Rc<Self>) {
        if self.loading.replace(true) {
            return; // it checks the choice again when it's done
        }
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            loop {
                let choice = this.choice();
                if this.loaded.borrow().as_ref() == Some(&choice) && !this.file_changed.get() {
                    break;
                }
                this.file_changed.set(false);
                this.watch(choice.as_deref());
                let own_settings = this.settings.is_some();
                let path = choice.clone();
                let image = gio::spawn_blocking(move || load(path.as_deref(), own_settings)).await;
                if this.choice() != choice {
                    continue;
                }
                match image {
                    Ok(Ok(image)) => this.show(image),
                    Ok(Err(err)) => eprintln!("lux-shell: wallpaper: {err}"),
                    Err(_) => eprintln!("lux-shell: wallpaper: decoding it crashed"),
                }
                this.loaded.replace(Some(choice));
            }
            this.loading.set(false);
        });
    }

    fn show(&self, image: Image) {
        self.views.borrow_mut().retain(|view| view.show(&image));
        self.image.replace(Some(image));
    }

    /// Load the picture again when its file changes, comes or goes.
    fn watch(self: &Rc<Self>, path: Option<&Path>) {
        let monitor = path.and_then(|path| {
            gio::File::for_path(path)
                .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                .ok()
        });
        if let Some(monitor) = &monitor {
            let weak = Rc::downgrade(self);
            let waiting = Rc::new(Cell::new(false));
            monitor.connect_changed(move |_, _, _, _| {
                if waiting.replace(true) {
                    return;
                }
                let (weak, waiting) = (weak.clone(), Rc::clone(&waiting));
                glib::timeout_add_local_once(WAIT, move || {
                    waiting.set(false);
                    if let Some(wallpaper) = weak.upgrade() {
                        wallpaper.file_changed.set(true);
                        wallpaper.refresh();
                    }
                });
            });
        }
        if let Some(old) = self.monitor.replace(monitor) {
            old.cancel();
        }
    }
}

/// The picture for the style, from the settings' values. Only the light one
/// set counts for both styles.
fn choose(light: Option<String>, dark: Option<String>, is_dark: bool) -> Choice {
    let light = light.filter(|uri| !uri.is_empty());
    let dark = dark.filter(|uri| !uri.is_empty());
    let uri = if is_dark { dark.or(light) } else { light }?;
    let file = if uri.starts_with('/') {
        gio::File::for_path(&uri)
    } else {
        gio::File::for_uri(&uri)
    };
    // One without a path isn't on this computer: Lux's own is shown.
    file.path()
}

/// Decode a picture, or Lux's own without one. It takes long for a large one:
/// call it off the main thread.
fn load(path: Option<&Path>, own_settings: bool) -> Result<Image, glib::Error> {
    if let Some(path) = path {
        match decode(path) {
            Ok(pixbuf) => {
                if let Err(err) = copy_for_lock_screen(Some(&pixbuf)) {
                    eprintln!("lux-shell: wallpaper: for the lock screen: {err}");
                }
                return Ok(Image {
                    texture: gdk::Texture::for_pixbuf(&pixbuf),
                    bright: top_brightness(&pixbuf) >= BRIGHT,
                });
            }
            Err(err) => eprintln!(
                "lux-shell: wallpaper: {}: {err}; showing Lux's own",
                path.display()
            ),
        }
    }
    if own_settings && let Err(err) = copy_for_lock_screen(None) {
        eprintln!("lux-shell: wallpaper: for the lock screen: {err}");
    }
    Ok(Image {
        texture: gdk::Texture::from_bytes(&glib::Bytes::from_static(WALLPAPER))?,
        bright: false,
    })
}

fn decode(path: &Path) -> Result<Pixbuf, String> {
    if !path.is_file() {
        return Err("no such file".into());
    }
    let (_, width, height) = Pixbuf::file_info(path).ok_or("not a picture")?;
    let pixbuf = match scaled(width, height) {
        Some((width, height)) => Pixbuf::from_file_at_scale(path, width, height, true),
        None => Pixbuf::from_file(path),
    }
    .map_err(|err| err.to_string())?;
    // Photos taken with the camera on its side.
    Ok(pixbuf.apply_embedded_orientation().unwrap_or(pixbuf))
}

/// The size to scale a picture down to, or None to keep it.
fn scaled(width: i32, height: i32) -> Option<(i32, i32)> {
    let (width, height) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let factor = (COVER.0 / width)
        .max(COVER.1 / height)
        .min(LONGEST / width.max(height));
    let size = |side: f64| ((side * factor).round() as i32).max(1);
    (factor < 1.0).then(|| (size(width), size(height)))
}

/// How bright the picture is where the panel is, from 0 to 255.
fn top_brightness(pixbuf: &Pixbuf) -> f64 {
    let bytes = pixbuf.read_pixel_bytes();
    let channels = pixbuf.n_channels() as usize;
    let row = pixbuf.width() as usize * channels;
    let rows = (pixbuf.height() as usize / 25).max(1);
    let (mut sum, mut count) = (0.0, 0.0);
    for line in bytes.chunks(pixbuf.rowstride() as usize).take(rows) {
        for pixel in line[..row.min(line.len())].chunks_exact(channels) {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f64::from);
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            count += 1.0;
        }
    }
    sum / f64::max(count, 1.0)
}

/// The lock screen (session/lux-lock) shows the same picture, from a copy: it
/// has to come up at once, whatever the file's size and format, and also when
/// the file is gone. None: Lux's own, which it has.
fn copy_for_lock_screen(pixbuf: Option<&Pixbuf>) -> Result<(), String> {
    let folder = glib::user_data_dir().join("lux/lock");
    let copy = folder.join("picture.jpg");
    let Some(pixbuf) = pixbuf else {
        return match std::fs::remove_file(copy) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.to_string()),
            _ => Ok(()),
        };
    };
    std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
    // Replaced in one step: the screen may lock meanwhile.
    let new = folder.join("picture.jpg.new");
    pixbuf
        .savev(&new, "jpeg", &[("quality", "92")])
        .map_err(|err| err.to_string())?;
    std::fs::rename(new, copy).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_by_style() {
        let uri = |name: &str| Some(format!("file:///a/{name}%20x.jpg"));
        let path = |name: &str| Some(PathBuf::from(format!("/a/{name} x.jpg")));
        assert_eq!(choose(uri("l"), uri("d"), false), path("l"));
        assert_eq!(choose(uri("l"), uri("d"), true), path("d"));
        assert_eq!(choose(uri("l"), None, true), path("l"));
        assert_eq!(choose(uri("l"), Some(String::new()), true), path("l"));
        assert_eq!(choose(None, uri("d"), false), None);
        assert_eq!(choose(None, None, true), None);
        let plain = choose(Some("/a/l x.jpg".into()), None, false);
        assert_eq!(plain, path("l"));
    }

    #[test]
    fn scales_only_large_pictures_down() {
        assert_eq!(scaled(3840, 2160), None);
        assert_eq!(scaled(5120, 2880), None);
        // Still covers the screen in both directions.
        assert_eq!(scaled(10240, 7680), Some((5120, 3840)));
        assert_eq!(scaled(20000, 2000), Some((16384, 1638)));
        assert_eq!(scaled(0, 0), None);
    }

    #[test]
    fn missing_and_broken_pictures_fail() {
        assert!(decode(Path::new("/nonexistent.jpg")).is_err());
        assert!(decode(Path::new("/")).is_err());
        assert!(decode(Path::new(file!())).is_err());
    }
}
