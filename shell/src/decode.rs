//! Decoding a picture that may be anything, in a process of its own: this
//! program again, as `decode-wallpaper FILE`. Some files keep GTK's image loader
//! busy forever, and so does a network folder that stopped answering. A process
//! can be ended, with the loader it started, and takes its memory with it; a
//! thread can't. `lux-shell` reads the wallpaper this way, and `lux-greeter` the
//! copies the users left for it (login_picture.rs).

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk::gdk_pixbuf::{Pixbuf, PixbufLoader};
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::luminance::Picture;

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
/// In place of the file's name: it's open already, as the standard input.
const OPEN: &str = "-";
/// Its exit code when the file can't be reached.
const UNREACHABLE: u8 = 3;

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
pub enum Failure {
    /// The file isn't a picture, or isn't there.
    Broken,
    /// It took too long, or the file can't be reached.
    NoAnswer,
    /// Another one was chosen meanwhile.
    Cancelled,
}

/// What to decode.
pub enum Source<'a> {
    Path(&'a Path),
    /// An open file, of which no more than this many bytes are read.
    Open(File, u64),
}

/// Decode a file in a process of its own. Call it off the main thread.
pub fn apart(source: Source, cancel: &AtomicBool) -> Result<Pixels, Failure> {
    let (path, most, input) = match source {
        Source::Path(path) => (path, None, Stdio::null()),
        Source::Open(file, most) => (Path::new(OPEN), Some(most.to_string()), file.into()),
    };
    let run = || -> std::io::Result<(File, Child)> {
        let output = unnamed_file()?;
        // Also right when the program was replaced by a new build.
        let child = Command::new("/proc/self/exe")
            .arg(DECODE)
            .arg(path)
            .args(most)
            .stdin(input)
            .stdout(output.try_clone()?)
            .spawn()?;
        Ok((output, child))
    };
    let (mut output, mut child) = run().map_err(|err| {
        eprintln!("lux: wallpaper: {err}");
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

    pub fn pixbuf(&self) -> Pixbuf {
        let (width, height) = (self.width as i32, self.height as i32);
        let colors = gtk::gdk_pixbuf::Colorspace::Rgb;
        let stride = self.stride as i32;
        Pixbuf::from_bytes(&self.bytes, colors, self.alpha, 8, width, height, stride)
    }

    pub fn texture(&self) -> gdk::Texture {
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

/// `decode-wallpaper FILE`, which `apart` runs: the pixels on its standard
/// output. None for other command lines.
pub fn decoder() -> Option<glib::ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != DECODE {
        return None;
    }
    let path = PathBuf::from(args.next()?);
    let most = args.next().and_then(|most| most.to_str()?.parse().ok());
    // When its parent is gone, nobody ends this process, and the next one
    // may be loading another picture. The limit is for one gone before this.
    let (parent, start) = (std::os::unix::process::parent_id(), Instant::now());
    std::thread::spawn(move || {
        while std::os::unix::process::parent_id() == parent && start.elapsed() < LIMIT * 2 {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::process::exit(1);
    });
    let result = match most {
        Some(most) => decode_open(std::io::stdin().lock(), most),
        None => decode(&path),
    };
    let result = result.and_then(|pixbuf| {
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
            eprintln!("lux: wallpaper: {}: {err}", path.display());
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

pub fn decode(path: &Path) -> Result<Pixbuf, String> {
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

/// How every JPEG begins.
const JPEG: [u8; 3] = [0xff, 0xd8, 0xff];

/// Only a JPEG. The size is checked when the loader knows it, before it decodes.
fn decode_open(file: impl Read, most: u64) -> Result<Pixbuf, String> {
    let mut bytes = Vec::new();
    let read = file.take(most + 1).read_to_end(&mut bytes);
    read.map_err(|err| err.to_string())?;
    if bytes.len() as u64 > most {
        return Err("the file is too large".into());
    }
    // The loader itself goes by the content, whatever type it's asked for.
    if !bytes.starts_with(&JPEG) {
        return Err("not a JPEG".into());
    }
    let loader = PixbufLoader::new();
    let refused = std::rc::Rc::new(std::cell::Cell::new(false));
    let refuse = std::rc::Rc::clone(&refused);
    loader.connect_size_prepared(move |loader, width, height| {
        if too_large(width, height) {
            refuse.set(true);
            loader.set_size(1, 1);
        } else if let Some((width, height)) = scaled(width, height) {
            loader.set_size(width, height);
        }
    });
    let written = loader.write(&bytes);
    // Also after an error, or it complains.
    let closed = loader.close();
    written.and(closed).map_err(|err| err.to_string())?;
    match loader.pixbuf() {
        Some(pixbuf) if !refused.get() => Ok(pixbuf),
        _ => Err("too large or not a picture".into()),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn scales_only_large_pictures_down() {
        assert_eq!(scaled(3840, 2160), None);
        assert_eq!(scaled(5120, 2880), None);
        // Still covers the screen in both directions.
        assert_eq!(scaled(10240, 7680), Some((5120, 3840)));
        assert_eq!(scaled(20000, 2000), Some((16384, 1638)));
        assert_eq!(scaled(0, 0), None);
    }

    #[test]
    fn reads_an_open_file_up_to_a_limit() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpaper.jpg");
        let size = file.metadata().unwrap().len();
        let open = || File::open(&file).unwrap();
        let picture = decode_open(open(), size).unwrap();
        assert_eq!(picture.width(), decode(&file).unwrap().width());
        assert!(decode_open(open(), size - 1).is_err());
        let png = b"\x89PNG\r\n\x1a\n";
        assert_eq!(decode_open(&png[..], 100).unwrap_err(), "not a JPEG");
        assert!(decode_open(&JPEG[..], 100).is_err());
        assert!(decode_open(&b""[..], 100).is_err());
    }

    #[test]
    fn missing_and_broken_pictures_fail() {
        assert!(decode(Path::new("/nonexistent.jpg")).is_err());
        assert!(decode(Path::new("/")).is_err());
        assert!(decode(Path::new(file!())).is_err());
    }
}
