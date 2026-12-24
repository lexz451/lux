//! Desktop background: a layer-shell surface on the background layer that
//! fills the output, so the desktop isn't the compositor's bare background.
//!
//! It shows the picture chosen in Settings (GNOME's `picture-uri`, or
//! `picture-uri-dark` in dark style), scaled to cover the output. Without one,
//! or when it can't be read, it shows Lux's own wallpaper
//! (`assets/wallpaper.jpg`, built into the binary). Behind it is a gradient
//! from `style.rs`, seen where the picture has transparent parts, or takes
//! longer than `PATIENCE`.
//!
//! The user's file is decoded in a process of its own (decode.rs), which also
//! leaves the lock and login screens their copies.
//!
//! There may be a window per monitor. They share one `Wallpaper`, which has
//! the picture and all signal handlers and lives as long as the process.

use std::cell::{Cell, RefCell};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::decode::{self, Failure, Pixels, Source};
use lux_shell::luminance::Picture;
use lux_shell::{login_picture, veil};

use crate::shared::Shared;

static WALLPAPER: &[u8] = include_bytes!("../assets/wallpaper.jpg");

const BACKGROUND_SCHEMA: &str = "org.gnome.desktop.background";
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

/// A file being written changes many times.
const WAIT: Duration = Duration::from_millis(300);

/// How long the desktop waits for its picture before it shows the gradient: no
/// longer than lux-curtain (compositor/plugins/) waits for it at login.
const PATIENCE: Duration = Duration::from_secs(1);

/// The background of a screen. It shows itself once it has its picture.
pub fn window(app: &adw::Application, monitor: &gdk::Monitor) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_monitor(Some(monitor));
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
    window.set_child(Some(&picture));

    WINDOWS.with(|wallpaper| wallpaper.add(&picture));
    // Not before there's a picture, or the gradient would flash up at login.
    // One that takes long, from a network folder, isn't waited for.
    if picture.paintable().is_some() {
        window.present();
        return window;
    }
    let shown = picture.connect_paintable_notify(glib::clone!(
        #[weak]
        window,
        move |_| {
            if !window.is_visible() {
                window.present();
            }
        }
    ));
    glib::timeout_add_local_once(
        PATIENCE,
        glib::clone!(
            #[weak]
            window,
            #[weak]
            picture,
            move || {
                picture.disconnect(shown);
                if !window.is_visible() {
                    window.present();
                }
            }
        ),
    );
    window
}

/// The picture's pixels, or None for Lux's own.
pub fn pixels() -> Rc<Shared<Option<Pixels>>> {
    WINDOWS.with(|wallpaper| Rc::clone(&wallpaper.pixels))
}

thread_local! {
    static WINDOWS: Rc<Wallpaper> = Wallpaper::new();
}

/// A decoded picture on its way to the main thread, where textures from pixels
/// are made.
enum Decoded {
    Texture(gdk::Texture),
    Pixels(Pixels),
}

/// The user's picture, or None for Lux's own.
type Choice = Option<PathBuf>;

struct Wallpaper {
    /// Background and interface. None where they're the host user's.
    settings: Option<(gio::Settings, gio::Settings)>,
    /// The windows' widgets, one each. They share the texture.
    views: RefCell<Vec<glib::WeakRef<gtk::Picture>>>,
    texture: RefCell<Option<gdk::Texture>>,
    pixels: Rc<Shared<Option<Pixels>>>,
    /// What `texture` was made from. None: load it again.
    loaded: RefCell<Option<Choice>>,
    /// One picture is decoded at a time: this one.
    loading: RefCell<Option<Choice>>,
    /// Ends the decoding.
    cancel: Arc<AtomicBool>,
    monitor: RefCell<Option<(PathBuf, gio::FileMonitor)>>,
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
            texture: RefCell::default(),
            pixels: Shared::new(None),
            loaded: RefCell::default(),
            loading: RefCell::default(),
            cancel: Arc::default(),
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

    fn add(self: &Rc<Self>, view: &gtk::Picture) {
        let mut views = self.views.borrow_mut();
        views.retain(|view| view.upgrade().is_some());
        view.set_paintable(self.texture.borrow().as_ref());
        views.push(view.downgrade());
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
        if let Some(loading) = &*self.loading.borrow() {
            // It checks the choice again when it's done: now, if it changed.
            if *loading != self.choice() {
                self.cancel.store(true, Ordering::Relaxed);
            }
            return;
        }
        let this = Rc::clone(self);
        // Before the task runs: a second call mustn't start another.
        self.loading.replace(Some(self.choice()));
        glib::spawn_future_local(async move {
            loop {
                let choice = this.choice();
                if this.loaded.borrow().as_ref() == Some(&choice) && !this.file_changed.get() {
                    break;
                }
                this.loading.replace(Some(choice.clone()));
                this.cancel.store(false, Ordering::Relaxed);
                this.load(choice).await;
            }
            this.loading.replace(None);
        });
    }

    async fn load(self: &Rc<Self>, choice: Choice) {
        self.file_changed.set(false);
        // If this is given up for the picture that was there, that one is loaded
        // again: its monitor and the lock screen's copy may be gone.
        self.loaded.replace(None);
        self.monitor
            .borrow_mut()
            .take_if(|(path, _)| Some(&*path) != choice.as_ref())
            .inspect(|(_, monitor)| {
                monitor.cancel();
            });
        let started = SystemTime::now();
        let mut failure = None;
        let mut image = None;
        if let Some(path) = choice.clone() {
            let cancel = Arc::clone(&self.cancel);
            let decoded =
                gio::spawn_blocking(move || decode::apart(Source::Path(&path), &cancel)).await;
            match decoded.unwrap_or(Err(Failure::Broken)) {
                Ok(pixels) => image = Some(Decoded::Pixels(pixels)),
                Err(err) => failure = Some(err),
            }
        }
        if failure == Some(Failure::Cancelled) || self.choice() != choice {
            return;
        }
        if let (Some(path), Some(failure)) = (&choice, &failure) {
            let path = path.display();
            eprintln!("lux-shell: wallpaper: {path}: {failure:?}; showing Lux's own");
        }
        if image.is_none() {
            let own_settings = self.settings.is_some();
            image = gio::spawn_blocking(move || own(own_settings))
                .await
                .ok()
                .flatten();
            if self.choice() != choice {
                return;
            }
        }
        if let Some(image) = image {
            self.show(image);
        }
        // Not where the file didn't answer: this would wait for it too.
        if let Some(path) = &choice
            && failure != Some(Failure::NoAnswer)
        {
            self.watch(path, started);
        }
        self.loaded.replace(Some(choice));
    }

    fn show(&self, image: Decoded) {
        let (texture, pixels) = match image {
            Decoded::Texture(texture) => (texture, None),
            Decoded::Pixels(pixels) => (pixels.texture(), Some(pixels)),
        };
        for view in self.views.borrow().iter().filter_map(|view| view.upgrade()) {
            view.set_paintable(Some(&texture));
        }
        self.texture.replace(Some(texture));
        self.pixels.set(pixels);
    }

    /// Load the picture again when its file changes, comes or goes, also if it
    /// did since it was loaded.
    fn watch(self: &Rc<Self>, path: &Path, loaded: SystemTime) {
        if self.monitor.borrow().is_some() {
            return;
        }
        let Ok(monitor) = gio::File::for_path(path)
            .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        else {
            return;
        };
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
        self.monitor.replace(Some((path.to_owned(), monitor)));
        if changed_since(path, loaded) {
            self.file_changed.set(true);
        }
    }
}

/// Whether the file was written or put there after `time`.
fn changed_since(path: &Path, time: SystemTime) -> bool {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    path.metadata().is_ok_and(|file| {
        (file.ctime(), file.ctime_nsec()) >= (since.as_secs() as i64, since.subsec_nanos().into())
    })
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

/// Lux's own wallpaper, for the lock screen too.
fn own(own_settings: bool) -> Option<Decoded> {
    if own_settings && let Err(err) = copy_for_lock_screen(None) {
        eprintln!("lux-shell: wallpaper: for the lock screen: {err}");
    }
    gdk::Texture::from_bytes(&glib::Bytes::from_static(WALLPAPER))
        .inspect_err(|err| eprintln!("lux-shell: wallpaper: {err}"))
        .ok()
        .map(Decoded::Texture)
}

/// The process that decodes: see decode.rs. None for other command lines.
pub fn decoder() -> Option<glib::ExitCode> {
    decode::decoder(|path, pixbuf| {
        if let Err(err) = copy_for_lock_screen(Some((path, pixbuf))) {
            eprintln!("lux-shell: wallpaper: for the lock screen: {err}");
        }
    })
}

/// The lock screen (session/lux-lock) shows the same picture, from a copy: it
/// has to come up at once, whatever the file's size and format, and also when
/// the file is gone. Beside it is how much to darken it (veil.rs). None: Lux's
/// own, which it has.
fn copy_for_lock_screen(picture: Option<(&Path, &Pixbuf)>) -> Result<(), String> {
    let folder = glib::user_data_dir().join("lux/lock");
    let (copy, veil) = (folder.join("picture.jpg"), folder.join("veil"));
    let Some((path, pixbuf)) = picture else {
        login_picture::leave(None);
        return remove(&copy).and_then(|()| remove(&veil));
    };
    // The copy itself was chosen: writing it would look like a change.
    if same_file(path, &copy) {
        login_picture::leave(Some(&copy));
        return Ok(());
    }
    std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
    // Replaced in one step: the screen may lock meanwhile.
    let new = folder.join("picture.jpg.new");
    pixbuf
        .savev(&new, "jpeg", &[("quality", "92")])
        .map_err(|err| err.to_string())?;
    // Without the value, the lock screen darkens it enough for any picture. So
    // an old one must be gone before the picture changes, whatever happens then.
    remove(&veil)?;
    std::fs::rename(new, &copy).map_err(|err| err.to_string())?;
    login_picture::leave(Some(&copy));
    let bytes = pixbuf.read_pixel_bytes();
    let picture = Picture {
        width: pixbuf.width() as usize,
        height: pixbuf.height() as usize,
        stride: pixbuf.rowstride() as usize,
        alpha: pixbuf.has_alpha(),
        bytes: &bytes,
    };
    match veil::percent(&picture) {
        Some(percent) => std::fs::write(veil, percent.to_string()).map_err(|err| err.to_string()),
        None => Ok(()),
    }
}

/// Remove a file that may not be there.
fn remove(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.to_string()),
        _ => Ok(()),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lux_shell::luminance::{Area, contrast, measure};

    #[test]
    fn knows_the_same_file() {
        let folder = std::env::temp_dir().join(format!("lux-same-file.{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (file, link) = (folder.join("a"), folder.join("b"));
        let before = SystemTime::now() - Duration::from_secs(5);
        std::fs::write(&file, "").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(same_file(&file, &link));
        assert!(!same_file(&file, &folder.join("none")));
        assert!(!same_file(&folder.join("none"), &folder.join("none")));
        assert!(changed_since(&file, before));
        assert!(!changed_since(&file, SystemTime::now() + WAIT));
        std::fs::remove_dir_all(folder).unwrap();
    }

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

    /// The panel's text is white on it without measuring (legible.rs).
    #[test]
    fn luxs_own_is_dark_behind_the_panel() {
        let picture = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpaper.jpg");
        let pixbuf = decode::decode(&picture).unwrap();
        let bytes = pixbuf.read_pixel_bytes();
        let picture = Picture {
            width: pixbuf.width() as usize,
            height: pixbuf.height() as usize,
            stride: pixbuf.rowstride() as usize,
            alpha: pixbuf.has_alpha(),
            bytes: &bytes,
        };
        for (width, height) in [(1280, 800), (3440, 1440), (1080, 1920), (1280, 1024)] {
            let bar = Area {
                x: 0,
                y: 0,
                width,
                height: lux_shell::PANEL_HEIGHT as usize,
            };
            let behind = measure(&picture, (width, height), &[bar]).unwrap();
            assert!(contrast(1.0, behind.percentile(0.98)) > 7.0);
        }
    }
}
