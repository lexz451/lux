//! One window's pictures, one after the other, for a recording that follows it:
//! over ext-image-copy-capture, from the source that the `lux-capture` plugin
//! offers (compositor/plugins/lux-capture/window-source.hpp). wf-recorder can
//! only record a part of the screen.
//!
//! All of it blocks, so it runs on threads of its own.

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use lux_shell::wayfire;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_callback::WlCallback, wl_registry, wl_shm, wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
};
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

pub struct Stream {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    session: ExtImageCopyCaptureSessionV1,
    buffer: WlBuffer,
    /// What `buffer` shares with Wayfire.
    memory: File,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
struct State {
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    size: Option<(u32, u32)>,
    /// The session has told what it needs.
    ready: bool,
    /// The window has closed.
    ended: bool,
    /// How the picture asked for came out.
    frame: Option<bool>,
}

impl Stream {
    /// The size is the window's now, and stays, whatever becomes of the window.
    pub fn open(id: i64) -> Result<Stream, Error> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let shm: WlShm = globals.bind(&qh, 1..=1, ())?;
        let _list: ExtForeignToplevelListV1 = globals.bind(&qh, 1..=1, ())?;
        let sources: ExtForeignToplevelImageCaptureSourceManagerV1 =
            globals.bind(&qh, 1..=1, ())?;
        let captures: ExtImageCopyCaptureManagerV1 = globals.bind(&qh, 1..=1, ())?;
        let mut state = State::default();
        // The windows, then their names.
        queue.roundtrip(&mut state)?;
        queue.roundtrip(&mut state)?;

        let name = wayfire::capture_identifier(id)?;
        let window = state.windows.iter().find(|(_, window)| *window == name);
        let (window, _) = window.ok_or("the window is gone")?;
        let source = sources.create_source(window, &qh, ());
        let session = captures.create_session(&source, Options::PaintCursors, &qh, ());
        while !state.ready && !state.ended {
            queue.blocking_dispatch(&mut state)?;
        }
        let (width, height) = state.size.ok_or("the window has no picture")?;

        let memory = memory(u64::from(width) * u64::from(height) * 4)?;
        let size = |size: u32| i32::try_from(size);
        let bytes = i32::try_from(memory.metadata()?.len())?;
        let pool = shm.create_pool(memory.as_fd(), bytes, &qh, ());
        let format = wl_shm::Format::Argb8888;
        let stride = size(width * 4)?;
        let buffer = pool.create_buffer(0, size(width)?, size(height)?, stride, format, &qh, ());
        pool.destroy();
        Ok(Stream {
            conn,
            queue,
            state,
            session,
            buffer,
            memory,
            width,
            height,
        })
    }

    /// Write `rate` pictures a second to `output`, the last one again while the
    /// window doesn't change. Returns when the window or `output` closes.
    pub fn write(mut self, rate: u32, mut output: impl Write + Send) -> Result<(), Error> {
        let time = Duration::from_secs(1) / rate;
        let bytes = self.width as usize * self.height as usize * 4;
        let over = AtomicBool::new(false);
        let mut picture = vec![0; bytes];
        while !self.capture(&mut picture, &over)? {
            if self.state.ended {
                return Ok(());
            }
        }

        let latest = Mutex::new(picture.clone());
        let (conn, qh) = (self.conn.clone(), self.queue.handle());
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let mut picture = vec![0; bytes];
                let mut next = Instant::now();
                while !over.load(Ordering::Relaxed) {
                    picture.copy_from_slice(&latest.lock().unwrap_or_else(PoisonError::into_inner));
                    if output.write_all(&picture).is_err() {
                        break;
                    }
                    // When it's behind, it leaves some out: GStreamer times
                    // them by the clock.
                    next = (next + time).max(Instant::now());
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
                over.store(true, Ordering::Relaxed);
                // The other thread may wait for a window that doesn't change:
                // the answer to this wakes it.
                conn.display().sync(&qh, ());
                let _ = conn.flush();
            });

            let mut result = Ok(());
            while !over.load(Ordering::Relaxed) && !self.state.ended {
                let started = Instant::now();
                match self.capture(&mut picture, &over) {
                    Ok(true) => latest
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .copy_from_slice(&picture),
                    Ok(false) => {}
                    Err(err) => {
                        result = Err(err);
                        break;
                    }
                }
                std::thread::sleep(time.saturating_sub(started.elapsed()));
            }
            over.store(true, Ordering::Relaxed);
            result
        })
    }

    /// Wait for the next picture. False when there's none to come, or not this
    /// time.
    fn capture(&mut self, picture: &mut [u8], over: &AtomicBool) -> Result<bool, Error> {
        let (width, height) = (self.width as i32, self.height as i32);
        self.state.frame = None;
        let frame = self.session.create_frame(&self.queue.handle(), ());
        frame.attach_buffer(&self.buffer);
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        while self.state.frame.is_none() && !self.state.ended && !over.load(Ordering::Relaxed) {
            self.queue.blocking_dispatch(&mut self.state)?;
        }
        frame.destroy();
        let ready = self.state.frame == Some(true);
        if ready {
            self.memory.read_exact_at(picture, 0)?;
        }
        Ok(ready)
    }
}

/// A file in memory that no other program finds.
fn memory(bytes: u64) -> io::Result<File> {
    let path =
        gtk::glib::user_runtime_dir().join(format!("lux-capture-{}.window", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    file.set_len(bytes)?;
    Ok(file)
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
        if let ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } = event {
            for (window, name) in &mut state.windows {
                if window == handle {
                    name.clone_from(&identifier);
                }
            }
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
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                state.size = Some((width, height));
            }
            ext_image_copy_capture_session_v1::Event::Done => state.ready = true,
            ext_image_copy_capture_session_v1::Event::Stopped => state.ended = true,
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
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => state.frame = Some(true),
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => state.frame = Some(false),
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

delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlCallback);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(State: ExtImageCaptureSourceV1);
delegate_noop!(State: ExtImageCopyCaptureManagerV1);
