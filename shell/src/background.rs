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
//! The user's file is decoded in a process of its own, `lux-shell
//! decode-wallpaper FILE`. Some files keep GTK's image loader busy forever, and
//! so does a network folder that stopped answering. A process can be ended,
//! with the loader it started, and takes its memory with it; a thread can't.
//!
//! There may be a window per monitor. They share one `Wallpaper`, which has
//! the picture and all signal handlers and lives as long as the process.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gtk::gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use lux_shell::luminance::Picture;

use crate::shared::Shared;
use crate::veil;

static WALLPAPER: &[u8] = include_bytes!("../assets/wallpaper.jpg");

const BACKGROUND_SCHEMA: &str = "org.gnome.desktop.background";
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

/// Pictures are scaled down to cover this, a 5K screen.
const COVER: (f64, f64) = (5120.0, 2880.0);
/// Neither side is longer than this, however narrow the picture.
const LONGEST: f64 = 16384.0;
/// Larger pictures aren't decoded: at 3 or 4 bytes a pixel this is up to 1 GB
/// of memory. The largest camera sensors, in phones, have 200 megapixels.
const MOST_PIXELS: i64 = 250_000_000;
/// Decoding takes at most this long. A JPEG of 200 megapixels took 2 seconds in
/// a virtual machine; the rest is for slow disks and networks.
const LIMIT: Duration = Duration::from_secs(15);
const DECODE: &str = "decode-wallpaper";
/// Its exit code when the file can't be reached.
const UNREACHABLE: u8 = 3;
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

/// Copies share the bytes, with the texture too.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    width: u32,
    height: u32,
    stride: u32,
    alpha: bool,
    bytes: glib::Bytes,
}

/// Why there is no picture.
#[derive(Debug, PartialEq)]
enum Failure {
    /// The file isn't a picture, or isn't there.
    Broken,
    /// It took too long, or the file can't be reached.
    NoAnswer,
    /// Another one was chosen meanwhile.
    Cancelled,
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
            let decoded = gio::spawn_blocking(move || decode_apart(&path, &cancel)).await;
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

/// Decode a file in a process of its own. Call it off the main thread.
fn decode_apart(path: &Path, cancel: &AtomicBool) -> Result<Pixels, Failure> {
    let run = || -> std::io::Result<(File, Child)> {
        let output = unnamed_file()?;
        // Also right when the program was replaced by a new build.
        let child = Command::new("/proc/self/exe")
            .arg(DECODE)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .spawn()?;
        Ok((output, child))
    };
    let (mut output, mut child) = run().map_err(|err| {
        eprintln!("lux-shell: wallpaper: {err}");
        Failure::Broken
    })?;
    // Those the kernel didn't let go at once, to be forgotten when they're gone.
    static ENDED: Mutex<Vec<Child>> = Mutex::new(Vec::new());
    let mut ended = ENDED.lock().unwrap_or_else(|err| err.into_inner());
    ended.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
    if let Err(failure) = wait(&mut child, LIMIT, cancel) {
        ended.push(child);
        return Err(failure);
    }
    output
        .rewind()
        .and_then(|()| Pixels::read(&mut output))
        .map_err(|_| Failure::Broken)
}

/// Wait for a process to succeed, and end it when it takes too long.
fn wait(child: &mut Child, limit: Duration, cancel: &AtomicBool) -> Result<(), Failure> {
    let start = Instant::now();
    let failure = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) if status.code() == Some(UNREACHABLE.into()) => {
                return Err(Failure::NoAnswer);
            }
            Ok(Some(_)) | Err(_) => return Err(Failure::Broken),
            Ok(None) => {}
        }
        if cancel.load(Ordering::Relaxed) {
            break Failure::Cancelled;
        }
        if start.elapsed() >= limit {
            break Failure::NoAnswer;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = child.kill();
    // Gone at once, unless the kernel itself waits for the file.
    for _ in 0..50 {
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(failure)
}

/// A file in memory that goes away when it's closed.
fn unnamed_file() -> std::io::Result<File> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("lux-wallpaper.{}.{count}", std::process::id());
    let path = glib::user_runtime_dir().join(name);
    let file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::fs::remove_file(path)?;
    Ok(file)
}

impl Pixels {
    pub fn picture(&self) -> Picture<'_> {
        Picture {
            width: self.width as usize,
            height: self.height as usize,
            stride: self.stride as usize,
            alpha: self.alpha,
            bytes: &self.bytes,
        }
    }

    fn texture(&self) -> gdk::Texture {
        let format = if self.alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        let (width, height) = (self.width as i32, self.height as i32);
        gdk::MemoryTexture::new(width, height, format, &self.bytes, self.stride as usize).upcast()
    }

    fn write(&self, mut to: impl Write) -> std::io::Result<()> {
        let alpha = u32::from(self.alpha);
        for number in [self.width, self.height, self.stride, alpha] {
            to.write_all(&number.to_le_bytes())?;
        }
        to.write_all(&self.bytes)?;
        to.flush()
    }

    fn read(from: &mut impl Read) -> std::io::Result<Self> {
        let mut number = || {
            let mut bytes = [0; 4];
            from.read_exact(&mut bytes)?;
            Ok::<_, std::io::Error>(u32::from_le_bytes(bytes))
        };
        let (width, height, stride, alpha) = (number()?, number()?, number()?, number()?);
        let mut bytes = Vec::new();
        from.read_to_end(&mut bytes)?;
        let alpha = alpha != 0;
        let row = u64::from(width) * if alpha { 4 } else { 3 };
        // The last row may be without its padding.
        let least = u64::from(stride) * u64::from(height.saturating_sub(1)) + row;
        if width == 0 || height == 0 || u64::from(stride) < row || (bytes.len() as u64) < least {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            width,
            height,
            stride,
            alpha,
            bytes: glib::Bytes::from_owned(bytes),
        })
    }
}

/// `lux-shell decode-wallpaper FILE`, which `decode_apart` runs: the lock
/// screen's copy, and the pixels on its standard output. None for other
/// command lines.
pub fn decoder() -> Option<glib::ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != DECODE {
        return None;
    }
    let path = PathBuf::from(args.next()?);
    // When lux-shell is gone, nobody ends this process, and the next lux-shell
    // may be loading another picture. The limit is for one gone before this.
    let (parent, start) = (std::os::unix::process::parent_id(), Instant::now());
    std::thread::spawn(move || {
        while std::os::unix::process::parent_id() == parent && start.elapsed() < LIMIT * 2 {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::process::exit(1);
    });
    let result = decode(&path).and_then(|pixbuf| {
        if let Err(err) = copy_for_lock_screen(Some((&path, &pixbuf))) {
            eprintln!("lux-shell: wallpaper: for the lock screen: {err}");
        }
        let pixels = Pixels {
            width: pixbuf.width() as u32,
            height: pixbuf.height() as u32,
            stride: pixbuf.rowstride() as u32,
            alpha: pixbuf.has_alpha(),
            bytes: pixbuf.read_pixel_bytes(),
        };
        let output = std::io::stdout().lock();
        pixels.write(output).map_err(|err| err.to_string())
    });
    Some(match result {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lux-shell: wallpaper: {}: {err}", path.display());
            match path.metadata() {
                Err(err) if !gone(err.kind()) => glib::ExitCode::from(UNREACHABLE),
                _ => glib::ExitCode::FAILURE,
            }
        }
    })
}

/// Whether an error is about the file, not about the disk or network it's on.
fn gone(err: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound, PermissionDenied};
    matches!(err, NotFound | NotADirectory | PermissionDenied)
}

fn decode(path: &Path) -> Result<Pixbuf, String> {
    if !path.is_file() {
        return Err("no such file".into());
    }
    let (_, width, height) = Pixbuf::file_info(path).ok_or("not a picture")?;
    if too_large(width, height) {
        return Err(format!("{width}x{height} is too large"));
    }
    let pixbuf = match scaled(width, height) {
        Some((width, height)) => Pixbuf::from_file_at_scale(path, width, height, true),
        None => Pixbuf::from_file(path),
    }
    .map_err(|err| err.to_string())?;
    // Photos taken with the camera on its side.
    Ok(pixbuf.apply_embedded_orientation().unwrap_or(pixbuf))
}

fn too_large(width: i32, height: i32) -> bool {
    i64::from(width) * i64::from(height) > MOST_PIXELS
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

/// The lock screen (session/lux-lock) shows the same picture, from a copy: it
/// has to come up at once, whatever the file's size and format, and also when
/// the file is gone. Beside it is how much to darken it (veil.rs). None: Lux's
/// own, which it has.
fn copy_for_lock_screen(picture: Option<(&Path, &Pixbuf)>) -> Result<(), String> {
    let folder = glib::user_data_dir().join("lux/lock");
    let (copy, veil) = (folder.join("picture.jpg"), folder.join("veil"));
    let Some((path, pixbuf)) = picture else {
        return remove(&copy).and_then(|()| remove(&veil));
    };
    // The copy itself was chosen: writing it would look like a change.
    if same_file(path, &copy) {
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
    std::fs::rename(new, copy).map_err(|err| err.to_string())?;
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

    fn run(command: &str) -> Child {
        Command::new("sh").args(["-c", command]).spawn().unwrap()
    }

    #[test]
    fn ends_a_process_that_takes_too_long_or_isnt_wanted() {
        let limit = Duration::from_millis(100);
        let cancel = AtomicBool::new(false);
        assert_eq!(wait(&mut run("exit 0"), LIMIT, &cancel), Ok(()));
        assert_eq!(
            wait(&mut run("exit 1"), LIMIT, &cancel),
            Err(Failure::Broken)
        );
        let unreachable = format!("exit {UNREACHABLE}");
        assert_eq!(
            wait(&mut run(&unreachable), LIMIT, &cancel),
            Err(Failure::NoAnswer)
        );
        let mut slow = run("exec sleep 60");
        assert_eq!(wait(&mut slow, limit, &cancel), Err(Failure::NoAnswer));
        assert!(slow.try_wait().unwrap().is_some());
        cancel.store(true, Ordering::Relaxed);
        let mut unwanted = run("exec sleep 60");
        assert_eq!(wait(&mut unwanted, LIMIT, &cancel), Err(Failure::Cancelled));
        assert!(unwanted.try_wait().unwrap().is_some());
    }

    #[test]
    fn pixels_survive_the_trip() {
        let pixels = Pixels {
            width: 2,
            height: 2,
            stride: 8,
            alpha: false,
            bytes: glib::Bytes::from_owned((0..14).collect::<Vec<u8>>()),
        };
        let mut file = Vec::new();
        pixels.write(&mut file).unwrap();
        assert_eq!(Pixels::read(&mut file.as_slice()).unwrap(), pixels);
        // Cut short, as by a process that was ended.
        assert!(Pixels::read(&mut &file[..file.len() - 1]).is_err());
        assert!(Pixels::read(&mut &file[..10]).is_err());
        assert!(Pixels::read(&mut &[][..]).is_err());
    }

    #[test]
    fn tells_a_missing_file_from_a_dead_disk() {
        use std::io::ErrorKind;
        assert!(gone(ErrorKind::NotFound));
        assert!(!gone(ErrorKind::HostUnreachable));
        assert!(!gone(ErrorKind::NotConnected));
    }

    #[test]
    fn refuses_absurd_sizes() {
        // Phase One and phone sensors.
        assert!(!too_large(14204, 10652));
        assert!(!too_large(16320, 12240));
        assert!(too_large(24000, 24000));
        assert!(too_large(i32::MAX, i32::MAX));
    }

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

    #[test]
    fn scales_only_large_pictures_down() {
        assert_eq!(scaled(3840, 2160), None);
        assert_eq!(scaled(5120, 2880), None);
        // Still covers the screen in both directions.
        assert_eq!(scaled(10240, 7680), Some((5120, 3840)));
        assert_eq!(scaled(20000, 2000), Some((16384, 1638)));
        assert_eq!(scaled(0, 0), None);
    }

    /// The panel's text is white on it without measuring (legible.rs).
    #[test]
    fn luxs_own_is_dark_behind_the_panel() {
        let picture = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpaper.jpg");
        let pixbuf = decode(&picture).unwrap();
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

    #[test]
    fn missing_and_broken_pictures_fail() {
        assert!(decode(Path::new("/nonexistent.jpg")).is_err());
        assert!(decode(Path::new("/")).is_err());
        assert!(decode(Path::new(file!())).is_err());
    }
}
