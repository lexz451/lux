//! `org.freedesktop.ScreenSaver` on the session bus: how browsers, video
//! players and the gtk Inhibit portal ask to keep the screen on. Each request
//! is an idle inhibitor of logind's, which swayidle respects
//! (session/lux-lock), until the app lets go or leaves the bus.
//!
//! Only in a real session: the inhibitors belong to the computer's logind,
//! which a nested session shares with the host.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

const NAME: &str = "org.freedesktop.ScreenSaver";
/// The second is KDE's old one, which some apps still use.
const PATHS: [&str; 2] = ["/org/freedesktop/ScreenSaver", "/ScreenSaver"];

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.ScreenSaver">
    <method name="Inhibit">
      <arg name="application_name" type="s" direction="in"/>
      <arg name="reason_for_inhibit" type="s" direction="in"/>
      <arg name="cookie" type="u" direction="out"/>
    </method>
    <method name="UnInhibit">
      <arg name="cookie" type="u" direction="in"/>
    </method>
  </interface>
</node>
"#;

struct Request {
    app: String,
    /// logind lets go when this closes. None until it has answered.
    inhibitor: Option<OwnedFd>,
    watch: Option<gio::WatcherId>,
}

#[derive(Default)]
struct Requests {
    last: Cell<u32>,
    held: RefCell<HashMap<u32, Request>>,
}

/// Runs until the process ends.
pub async fn run() {
    if let Err(err) = serve().await {
        eprintln!("lux-bridge: {NAME}: {err}");
    }
    std::future::pending::<()>().await;
}

async fn serve() -> Result<(), glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(NAME).expect("interface in XML");
    let requests = Rc::new(Requests::default());
    for path in PATHS {
        let requests = Rc::clone(&requests);
        bus.register_object(path, &interface)
            .method_call(move |bus, sender, _, _, method, args, invocation| {
                let sender = sender.unwrap_or_default().to_owned();
                match method {
                    "Inhibit" => {
                        let (app, reason) = args.get().unwrap_or_default();
                        glib::spawn_future_local(inhibit(
                            Rc::clone(&requests),
                            bus,
                            sender,
                            app,
                            reason,
                            invocation,
                        ));
                    }
                    _ => {
                        let (cookie,) = args.get().unwrap_or_default();
                        requests.release(cookie, &sender);
                        invocation.return_value(None);
                    }
                }
            })
            .build()?;
    }
    gio::bus_own_name_on_connection(
        &bus,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, name| eprintln!("lux-bridge: another program owns {name}"),
    );
    std::future::pending().await
}

async fn inhibit(
    requests: Rc<Requests>,
    bus: gio::DBusConnection,
    sender: String,
    app: String,
    reason: String,
    invocation: gio::DBusMethodInvocation,
) {
    let cookie = requests.add(&sender);
    // Before asking logind, so that an app that leaves meanwhile is noticed.
    let gone = Rc::clone(&requests);
    let owner = sender.clone();
    let watch = gio::bus_watch_name_on_connection(
        &bus,
        &sender,
        gio::BusNameWatcherFlags::NONE,
        |_, _, _| {},
        move |_, _| gone.release(cookie, &owner),
    );
    if let Some(request) = requests.held.borrow_mut().get_mut(&cookie) {
        request.watch = Some(watch);
    }

    match logind_inhibitor(&app, &reason).await {
        Ok(inhibitor) => {
            // If the app is gone, so is its request, and the inhibitor closes.
            if let Some(request) = requests.held.borrow_mut().get_mut(&cookie) {
                request.inhibitor = Some(inhibitor);
            }
            invocation.return_value(Some(&(cookie,).to_variant()));
        }
        Err(err) => {
            eprintln!("lux-bridge: keeping the screen on for {app}: {err}");
            requests.release(cookie, &sender);
            // An error, not a cookie, so the app can try another way.
            invocation.return_gerror(err);
        }
    }
}

impl Requests {
    fn add(&self, sender: &str) -> u32 {
        let mut held = self.held.borrow_mut();
        let mut cookie = self.last.get();
        // Never 0, which apps take for none.
        loop {
            cookie = cookie.wrapping_add(1).max(1);
            if !held.contains_key(&cookie) {
                break;
            }
        }
        self.last.set(cookie);
        let request = Request {
            app: sender.to_owned(),
            inhibitor: None,
            watch: None,
        };
        held.insert(cookie, request);
        cookie
    }

    /// Let go of a request, if it is this app's.
    fn release(&self, cookie: u32, sender: &str) {
        let mut held = self.held.borrow_mut();
        if held.get(&cookie).is_some_and(|held| held.app == sender)
            && let Some(watch) = held.remove(&cookie).and_then(|request| request.watch)
        {
            gio::bus_unwatch_name(watch);
        }
    }
}

async fn logind_inhibitor(app: &str, reason: &str) -> Result<OwnedFd, glib::Error> {
    let system = gio::bus_get_future(gio::BusType::System).await?;
    let (_, files) = system
        .call_with_unix_fd_list_future(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "Inhibit",
            Some(&("idle", app, reason, "block").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            None::<&gio::UnixFDList>,
        )
        .await?;
    match files {
        Some(files) => files.get(0),
        None => Err(glib::Error::new(
            gio::IOErrorEnum::Failed,
            "logind sent no inhibitor",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_app_that_asked_lets_go() {
        let requests = Requests::default();
        let first = requests.add(":1.5");
        let second = requests.add(":1.6");
        assert_ne!(first, second);
        requests.release(first, ":1.6");
        assert!(requests.held.borrow().contains_key(&first));
        requests.release(first, ":1.5");
        assert_eq!(requests.held.borrow().len(), 1);
    }

    #[test]
    fn cookies_are_never_0_or_taken() {
        let requests = Requests::default();
        let first = requests.add(":1.5");
        assert_eq!(first, 1);
        requests.last.set(u32::MAX);
        assert_eq!(requests.add(":1.5"), 2);
    }
}
