//! Window states from the compositor, through wlr-foreign-toplevel-management
//! (Wayfire's foreign-toplevel plugin). For now it answers one question: is
//! any window maximized or fullscreen? The panel turns solid while one is.
//!
//! GTK doesn't expose this protocol, so this opens a second Wayland connection
//! of its own and reads it from the GLib main loop.

use std::collections::HashMap;

use gtk::{gio, glib};
use wayland_client::backend::{ObjectId, WaylandError};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// Call `on_change` with whether any window is maximized or fullscreen (and
/// not minimized), once now and again whenever that changes.
pub fn watch_maximized<F: Fn(bool) + 'static>(on_change: F) {
    if let Err(err) = start(Box::new(on_change)) {
        eprintln!("lux-shell: window states: {err}");
    }
}

fn start(on_change: Box<dyn Fn(bool)>) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, ())?;

    let mut state = State {
        windows: HashMap::new(),
        any_maximized: None,
        on_change,
    };
    // Receive the windows that already exist before going async.
    queue.roundtrip(&mut state)?;
    state.report();

    // Watch the connection from the GLib main loop through a GSocket on a
    // duplicate of its fd, so GIO never closes the connection's own fd.
    let socket = gio::Socket::from_fd(conn.backend().poll_fd().try_clone_to_owned()?)?;
    let source = gio::prelude::SocketExtManual::create_source(
        &socket,
        glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
        None::<&gio::Cancellable>,
        Some("lux-shell window states"),
        glib::Priority::DEFAULT,
        move |_, condition| {
            if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                eprintln!("lux-shell: window states: lost the Wayland connection");
                return glib::ControlFlow::Break;
            }
            match read(&conn, &mut queue, &mut state) {
                Ok(()) => glib::ControlFlow::Continue,
                Err(err) => {
                    eprintln!("lux-shell: window states: {err}");
                    glib::ControlFlow::Break
                }
            }
        },
    );
    source.attach(None);
    Ok(())
}

/// Read what's waiting on the socket (it's readable, so this doesn't block),
/// handle it, and send any replies.
fn read(
    conn: &Connection,
    queue: &mut EventQueue<State>,
    state: &mut State,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(guard) = queue.prepare_read() {
        match guard.read() {
            Ok(_) => {}
            Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(err.into()),
        }
    }
    queue.dispatch_pending(state)?;
    conn.flush()?;
    state.report();
    Ok(())
}

#[derive(Default)]
struct Window {
    /// States sent since the last `done` event.
    pending: Vec<u32>,
    /// States as of the last `done` event.
    current: Vec<u32>,
}

struct State {
    windows: HashMap<ObjectId, Window>,
    /// What we last reported, so `on_change` only runs on changes.
    any_maximized: Option<bool>,
    on_change: Box<dyn Fn(bool)>,
}

impl State {
    fn report(&mut self) {
        let any = self
            .windows
            .values()
            .any(|window| covers_panel(&window.current));
        if self.any_maximized != Some(any) {
            self.any_maximized = Some(any);
            (self.on_change)(any);
        }
    }
}

const MAXIMIZED: u32 = zwlr_foreign_toplevel_handle_v1::State::Maximized as u32;
const MINIMIZED: u32 = zwlr_foreign_toplevel_handle_v1::State::Minimized as u32;
const FULLSCREEN: u32 = zwlr_foreign_toplevel_handle_v1::State::Fullscreen as u32;

/// Whether a window with these states reaches the panel: maximized or
/// fullscreen, and not minimized.
fn covers_panel(states: &[u32]) -> bool {
    (states.contains(&MAXIMIZED) || states.contains(&FULLSCREEN)) && !states.contains(&MINIMIZED)
}

/// The protocol sends states as an array of native-endian u32s.
fn parse_states(bytes: &[u8]) -> Vec<u32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks
        .iter()
        .map(|chunk| u32::from_ne_bytes(*chunk))
        .collect()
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

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.windows.insert(toplevel.id(), Window::default());
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        match event {
            Event::State { state: bytes } => {
                if let Some(window) = state.windows.get_mut(&handle.id()) {
                    window.pending = parse_states(&bytes);
                }
            }
            Event::Done => {
                if let Some(window) = state.windows.get_mut(&handle.id()) {
                    window.current = window.pending.clone();
                }
            }
            Event::Closed => {
                state.windows.remove(&handle.id());
                handle.destroy();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(states: &[u32]) -> Vec<u8> {
        states.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    #[test]
    fn parses_state_array() {
        assert_eq!(parse_states(&bytes(&[MAXIMIZED, 2])), vec![MAXIMIZED, 2]);
        assert_eq!(parse_states(&[]), Vec::<u32>::new());
    }

    #[test]
    fn maximized_or_fullscreen_covers_the_panel() {
        assert!(covers_panel(&[MAXIMIZED]));
        assert!(covers_panel(&[FULLSCREEN, 2]));
        assert!(!covers_panel(&[]));
        assert!(!covers_panel(&[2]));
    }

    #[test]
    fn minimized_windows_dont() {
        assert!(!covers_panel(&[MAXIMIZED, MINIMIZED]));
    }
}
