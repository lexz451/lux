//! The open windows, through wlr-foreign-toplevel-management (Wayfire's
//! foreign-toplevel plugin): their titles, apps and states, and requests to
//! focus, minimize or close them. The panel turns solid while a window is
//! maximized; the dock shows and controls all of them.
//!
//! GTK doesn't expose this protocol, so this opens a second Wayland connection
//! of its own and reads it from the GLib main loop.

use gtk::{gio, glib};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

type Error = Box<dyn std::error::Error>;

/// Call `on_change` with whether any window is maximized or fullscreen (and
/// not minimized), once now and again whenever that changes.
pub fn watch_maximized<F: Fn(bool) + 'static>(on_change: F) {
    let last = std::cell::Cell::new(None);
    let result = Toplevels::watch(move |windows| {
        let any = windows.iter().any(Window::covers_panel);
        if last.replace(Some(any)) != Some(any) {
            on_change(any);
        }
    });
    if let Err(err) = result {
        eprintln!("lux-shell: window states: {err}");
    }
}

/// An open window.
#[derive(Clone, Debug)]
pub struct Window {
    pub app_id: String,
    pub title: String,
    /// A dialog of another window.
    pub is_child: bool,
    states: Vec<u32>,
    handle: ZwlrForeignToplevelHandleV1,
}

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        self.handle == other.handle
    }
}

impl Window {
    /// Unique among the open windows.
    pub fn id(&self) -> u32 {
        self.handle.id().protocol_id()
    }

    pub fn is_active(&self) -> bool {
        self.states.contains(&ACTIVATED)
    }

    pub fn is_minimized(&self) -> bool {
        self.states.contains(&MINIMIZED)
    }

    pub fn covers_panel(&self) -> bool {
        covers_panel(&self.states)
    }
}

/// The connection that keeps the list of windows, for requests on them.
#[derive(Clone)]
pub struct Toplevels {
    conn: Connection,
    seat: Option<WlSeat>,
}

impl Toplevels {
    /// Call `on_change` with the open windows, oldest first, once now and
    /// again after every change.
    pub fn watch<F: Fn(&[Window]) + 'static>(on_change: F) -> Result<Toplevels, Error> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, ())?;
        let toplevels = Toplevels {
            conn: conn.clone(),
            seat: globals.bind(&qh, 1..=1, ()).ok(),
        };

        let mut state = State {
            windows: Vec::new(),
            changed: true,
        };
        // Receive the windows that already exist before going async.
        queue.roundtrip(&mut state)?;
        state.report(&on_change);

        // Watch the connection from the GLib main loop through a GSocket on a
        // duplicate of its fd, so GIO never closes the connection's own fd.
        let socket = gio::Socket::from_fd(conn.backend().poll_fd().try_clone_to_owned()?)?;
        let source = gio::prelude::SocketExtManual::create_source(
            &socket,
            glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
            None::<&gio::Cancellable>,
            Some("lux window states"),
            glib::Priority::DEFAULT,
            move |_, condition| {
                if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                    eprintln!("lux: window states: lost the Wayland connection");
                    return glib::ControlFlow::Break;
                }
                match read(&conn, &mut queue, &mut state) {
                    Ok(()) => {
                        state.report(&on_change);
                        glib::ControlFlow::Continue
                    }
                    Err(err) => {
                        eprintln!("lux: window states: {err}");
                        glib::ControlFlow::Break
                    }
                }
            },
        );
        source.attach(None);
        Ok(toplevels)
    }

    /// Focus a window, bringing it back if it's minimized.
    pub fn activate(&self, window: &Window) {
        if window.is_minimized() {
            window.handle.unset_minimized();
        }
        if let Some(seat) = &self.seat {
            window.handle.activate(seat);
        }
        self.flush();
    }

    pub fn minimize(&self, window: &Window) {
        window.handle.set_minimized();
        self.flush();
    }

    pub fn close(&self, window: &Window) {
        window.handle.close();
        self.flush();
    }

    fn flush(&self) {
        if let Err(err) = self.conn.flush() {
            eprintln!("lux: window request: {err}");
        }
    }
}

/// Read what's waiting on the socket (it's readable, so this doesn't block),
/// handle it, and send any replies.
fn read(conn: &Connection, queue: &mut EventQueue<State>, state: &mut State) -> Result<(), Error> {
    if let Some(guard) = queue.prepare_read() {
        match guard.read() {
            Ok(_) => {}
            Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(err) => return Err(err.into()),
        }
    }
    queue.dispatch_pending(state)?;
    conn.flush()?;
    Ok(())
}

/// A window as of its last `done` event, and with what was sent since.
struct Tracked {
    pending: Window,
    /// None until the first `done`.
    current: Option<Window>,
}

struct State {
    windows: Vec<Tracked>,
    changed: bool,
}

impl State {
    fn report(&mut self, on_change: &dyn Fn(&[Window])) {
        if std::mem::take(&mut self.changed) {
            let windows: Vec<Window> = self
                .windows
                .iter()
                .filter_map(|window| window.current.clone())
                .collect();
            on_change(&windows);
        }
    }
}

const ACTIVATED: u32 = zwlr_foreign_toplevel_handle_v1::State::Activated as u32;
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

delegate_noop!(State: ignore WlSeat);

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
            state.windows.push(Tracked {
                pending: Window {
                    app_id: String::new(),
                    title: String::new(),
                    is_child: false,
                    states: Vec::new(),
                    handle: toplevel,
                },
                current: None,
            });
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
        let Some(index) = state
            .windows
            .iter()
            .position(|window| window.pending.handle == *handle)
        else {
            return;
        };
        let window = &mut state.windows[index];
        match event {
            Event::Title { title } => window.pending.title = title,
            Event::AppId { app_id } => window.pending.app_id = app_id,
            Event::Parent { parent } => window.pending.is_child = parent.is_some(),
            Event::State { state: bytes } => window.pending.states = parse_states(&bytes),
            Event::Done => {
                window.current = Some(window.pending.clone());
                state.changed = true;
            }
            Event::Closed => {
                state.windows.remove(index);
                handle.destroy();
                state.changed = true;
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
