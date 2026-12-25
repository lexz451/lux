//! A Wayland connection of the program's own, for protocols GTK doesn't expose,
//! read from the GLib main loop.

use gtk::{gio, glib};
use wayland_client::backend::WaylandError;
use wayland_client::{Connection, EventQueue};

type Error = Box<dyn std::error::Error>;

/// Handle what comes on the connection for as long as it lasts, and call
/// `after` each time. `name` is for the messages. Destroy the result to end it.
pub(crate) fn attach<S: 'static>(
    name: &'static str,
    conn: Connection,
    mut queue: EventQueue<S>,
    mut state: S,
    after: impl Fn(&mut S) + 'static,
) -> Result<glib::Source, Error> {
    // Through a GSocket on a duplicate of its fd, so GIO never closes the
    // connection's own fd.
    let socket = gio::Socket::from_fd(conn.backend().poll_fd().try_clone_to_owned()?)?;
    let source = gio::prelude::SocketExtManual::create_source(
        &socket,
        glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
        None::<&gio::Cancellable>,
        Some(name),
        glib::Priority::DEFAULT,
        move |_, condition| {
            if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                eprintln!("lux: {name}: lost the Wayland connection");
                return glib::ControlFlow::Break;
            }
            match read(&conn, &mut queue, &mut state) {
                Ok(()) => {
                    after(&mut state);
                    glib::ControlFlow::Continue
                }
                Err(err) => {
                    eprintln!("lux: {name}: {err}");
                    glib::ControlFlow::Break
                }
            }
        },
    );
    source.attach(None);
    Ok(source)
}

/// Read what's waiting on the socket (it's readable, so this doesn't block),
/// handle it, and send any replies.
fn read<S>(conn: &Connection, queue: &mut EventQueue<S>, state: &mut S) -> Result<(), Error> {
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
