//! Pictures of windows, for the dock's previews: of one window at a time,
//! copied by Wayfire at full size (ext-image-copy-capture, from the source
//! compositor/plugins/lux-capture offers) and scaled down here.
//!
//! All of it blocks, so it runs off the main thread, on a Wayland connection of
//! its own that is there only while previews are.

use std::fs::File;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::wayfire;
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_buffer, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// How long to wait for Wayfire at a time.
const PATIENCE: Duration = Duration::from_secs(1);
/// Neither side of a window is larger.
const LARGEST: u32 = 16384;

/// Rows of 4-byte pixels (B, G, R, A, premultiplied), without padding.
#[derive(Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

pub struct Camera {
    queue: EventQueue<State>,
    conn: Connection,
    state: State,
    shm: wl_shm::WlShm,
    sources: ExtForeignToplevelImageCaptureSourceManagerV1,
    copies: ExtImageCopyCaptureManagerV1,
}

#[derive(Default)]
struct State {
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    size: (u32, u32),
    /// The size is known.
    ready: bool,
    /// The frame is there, or won't come.
    copied: Option<bool>,
}

impl Camera {
    pub fn new() -> Result<Camera, Error> {
        let conn = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        // Wayfire gives windows an identifier while this list is open.
        globals.bind::<ExtForeignToplevelListV1, _, _>(&qh, 1..=1, ())?;
        Ok(Camera {
            shm: globals.bind(&qh, 1..=1, ())?,
            sources: globals.bind(&qh, 1..=1, ())?,
            copies: globals.bind(&qh, 1..=1, ())?,
            state: State::default(),
            queue,
            conn,
        })
    }

    /// The window with this ID in Wayfire's IPC, scaled down to fit in `room`.
    /// After an error, or when `cancel` ended it, the camera is of no more use.
    pub fn take(
        &mut self,
        id: i64,
        room: (usize, usize),
        cancel: &gio::Cancellable,
    ) -> Result<Picture, Error> {
        // The windows there are now.
        self.queue.roundtrip(&mut self.state)?;
        let identifier = wayfire::capture_identifier(id)?;
        let window = self.state.windows.iter().find(|(_, i)| *i == identifier);
        let (window, _) = window.ok_or("the window isn't listed")?;

        let qh = self.queue.handle();
        let source = self.sources.create_source(window, &qh, ());
        let session = self
            .copies
            .create_session(&source, Options::empty(), &qh, ());
        self.state.ready = false;
        self.state.copied = None;
        self.wait(cancel, |state| state.ready)?;
        let (width, height) = self.state.size;
        if !(1..=LARGEST).contains(&width) || !(1..=LARGEST).contains(&height) {
            return Err(format!("a window of {width}x{height}").into());
        }

        let stride = width * 4;
        let file = memory(u64::from(stride) * u64::from(height))?;
        let bytes = i32::try_from(stride * height)?;
        let pool = self.shm.create_pool(file.as_fd(), bytes, &qh, ());
        let (w, h) = (width as i32, height as i32);
        let format = wl_shm::Format::Argb8888;
        let buffer = pool.create_buffer(0, w, h, stride as i32, format, &qh, ());
        let frame = session.create_frame(&qh, ());
        frame.attach_buffer(&buffer);
        frame.damage_buffer(0, 0, w, h);
        frame.capture();
        self.wait(cancel, |state| state.copied.is_some())?;
        // Ended at once: a program that is captured goes on drawing.
        frame.destroy();
        session.destroy();
        source.destroy();
        buffer.destroy();
        pool.destroy();
        self.conn.flush()?;
        if self.state.copied != Some(true) {
            return Err("Wayfire could not copy the window".into());
        }

        let read = |row: usize, line: &mut [u8]| {
            if cancel.is_cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            file.read_exact_at(line, row as u64 * u64::from(stride))
        };
        Ok(scale_down(width as usize, height as usize, room, read)?)
    }

    fn wait(&mut self, cancel: &gio::Cancellable, done: fn(&State) -> bool) -> Result<(), Error> {
        let fd = self.conn.backend().poll_fd().try_clone_to_owned()?;
        let socket = gio::Socket::from_fd(fd)?;
        loop {
            self.queue.dispatch_pending(&mut self.state)?;
            if done(&self.state) {
                return Ok(());
            }
            self.conn.flush()?;
            let Some(guard) = self.queue.prepare_read() else {
                continue;
            };
            socket.condition_timed_wait(
                glib::IOCondition::IN,
                PATIENCE.as_micros() as i64,
                Some(cancel),
            )?;
            match guard.read() {
                Err(WaylandError::Io(err)) if err.kind() == io::ErrorKind::WouldBlock => {}
                result => {
                    result?;
                }
            }
        }
    }
}

/// Memory to share with Wayfire: a file that no longer has a name, in a folder
/// that is in memory.
fn memory(size: u64) -> io::Result<File> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
    let path = PathBuf::from(folder).join(format!("lux-dock-{}-{count}", std::process::id()));
    let file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    file.set_len(size)?;
    Ok(file)
}

/// The largest size with these proportions that fits in `room`, but no larger
/// than it is.
fn fit(width: usize, height: usize, room: (usize, usize)) -> (usize, usize) {
    let scale = (room.0 as f64 / width as f64)
        .min(room.1 as f64 / height as f64)
        .min(1.0);
    let side = |length: usize| ((length as f64 * scale).round() as usize).max(1);
    (side(width), side(height))
}

/// Each pixel is the average of those it stands for. Row by row, so the full
/// picture isn't in memory a second time.
fn scale_down(
    width: usize,
    height: usize,
    room: (usize, usize),
    read: impl Fn(usize, &mut [u8]) -> io::Result<()>,
) -> io::Result<Picture> {
    let (to_width, to_height) = fit(width, height, room);
    let mut line = vec![0; width * 4];
    let mut sums = vec![[0u32; 4]; to_width];
    let mut pixels = Vec::with_capacity(to_width * to_height * 4);
    for to_row in 0..to_height {
        let rows = to_row * height / to_height..(to_row + 1) * height / to_height;
        let count = rows.len();
        sums.fill([0; 4]);
        for row in rows {
            read(row, &mut line)?;
            let (from, _) = line.as_chunks::<4>();
            for (x, sum) in sums.iter_mut().enumerate() {
                for pixel in &from[x * width / to_width..(x + 1) * width / to_width] {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*value);
                    }
                }
            }
        }
        for (x, sum) in sums.iter().enumerate() {
            let columns = (x + 1) * width / to_width - x * width / to_width;
            let count = (count * columns) as u32;
            pixels.extend(sum.map(|sum| ((sum + count / 2) / count) as u8));
        }
    }
    Ok(Picture {
        width: to_width,
        height: to_height,
        pixels,
    })
}

impl Dispatch<ExtForeignToplevelListV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.windows.push((toplevel, String::new()));
        }
    }

    event_created_child!(State, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_foreign_toplevel_handle_v1::Event;
        match event {
            Event::Identifier { identifier } => {
                let window = state.windows.iter_mut().find(|(h, _)| h == handle);
                if let Some(window) = window {
                    window.1 = identifier;
                }
            }
            Event::Closed => {
                state.windows.retain(|(h, _)| h != handle);
                handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        match event {
            Event::BufferSize { width, height } => state.size = (width, height),
            Event::Done => state.ready = true,
            // The window is gone. No size: `take` gives up.
            Event::Stopped => {
                if !state.ready {
                    state.size = (0, 0);
                }
                state.ready = true;
                state.copied.get_or_insert(false);
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        match event {
            Event::Ready => state.copied = Some(true),
            Event::Failed { .. } => state.copied = Some(false),
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(State: ExtImageCaptureSourceV1);
delegate_noop!(State: ExtImageCopyCaptureManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_without_growing() {
        assert_eq!(fit(1920, 1080, (200, 125)), (200, 113));
        assert_eq!(fit(500, 1000, (200, 125)), (63, 125));
        assert_eq!(fit(100, 50, (200, 125)), (100, 50));
        assert_eq!(fit(10000, 1, (200, 125)), (200, 1));
    }

    #[test]
    fn scales_to_averages() {
        // 4x2 pixels: two columns of 10 and two of 30, then one row more.
        let read = |row: usize, line: &mut [u8]| {
            for (x, pixel) in line.chunks_mut(4).enumerate() {
                let value = if x < 2 { 10 } else { 30 } + row as u8 * 2;
                pixel.copy_from_slice(&[value, 0, 0, 255]);
            }
            Ok(())
        };
        let picture = scale_down(4, 2, (2, 2), read).unwrap();
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.pixels, [11, 0, 0, 255, 31, 0, 0, 255]);
    }
}
