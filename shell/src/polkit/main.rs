//! lux-polkit: asks for a password when a program needs more rights, as polkit's
//! agent for the session. polkit says what for and who may answer; its own
//! helper checks the password (helper.rs). One request at a time has the
//! window, the others wait.
//!
//! Only in a real Lux session: nested, it would register for the host's login
//! session, and take the requests from the desktop's own agent.

mod helper;
mod request;
mod window;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use lux_shell::surface;

use crate::request::Request;
use crate::window::Prompt;

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
const AGENT_PATH: &str = "/io/github/lexz451/Lux/PolkitAgent";
const AGENT: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const CANCELLED: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";
const FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
    <method name="BeginAuthentication">
      <arg name="action_id" type="s" direction="in"/>
      <arg name="message" type="s" direction="in"/>
      <arg name="icon_name" type="s" direction="in"/>
      <arg name="details" type="a{ss}" direction="in"/>
      <arg name="cookie" type="s" direction="in"/>
      <arg name="identities" type="a(sa{sv})" direction="in"/>
    </method>
    <method name="CancelAuthentication">
      <arg name="cookie" type="s" direction="in"/>
    </method>
  </interface>
</node>
"#;

fn main() -> glib::ExitCode {
    if !lux_shell::real_session() {
        eprintln!("lux-polkit: not in a Lux session (LUX_SESSION isn't 1), doing nothing");
        return glib::ExitCode::SUCCESS;
    }
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let failed = Rc::new(RefCell::new(None));
    app.connect_activate(glib::clone!(
        #[strong]
        failed,
        move |app| {
            if !gtk4_layer_shell::is_supported() {
                failed.replace(Some("this compositor has no layer-shell support".into()));
                return app.quit();
            }
            surface::load();
            surface::follow_glass();
            surface::add_css(window::CSS);
            let (app, failed) = (app.clone(), Rc::clone(&failed));
            // Without a window most of the time.
            let hold = app.hold();
            glib::spawn_future_local(async move {
                let _hold = hold;
                if let Err(err) = serve(&app).await {
                    failed.replace(Some(err.to_string()));
                    app.quit();
                }
            });
        }
    ));
    app.run();
    if let Some(err) = &*failed.borrow() {
        eprintln!("lux-polkit: {err}");
        return glib::ExitCode::FAILURE;
    }
    glib::ExitCode::SUCCESS
}

/// Runs until something is wrong. systemd starts it again then.
async fn serve(app: &adw::Application) -> Result<(), glib::Error> {
    let bus = gio::bus_get_future(gio::BusType::System).await?;
    let agent = Rc::new(Agent {
        app: app.clone(),
        polkit: RefCell::default(),
        waiting: RefCell::default(),
        prompt: RefCell::default(),
    });
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node.lookup_interface(AGENT).expect("interface in XML");
    let this = Rc::clone(&agent);
    bus.register_object(AGENT_PATH, &interface)
        .method_call(move |_, sender, _, _, method, args, invocation| {
            this.call(sender, method, &args, invocation);
        })
        .build()?;
    let session = session(&bus).await?;

    // Now, and again whenever polkit starts: it forgets its agents.
    let (told, failed) = (
        Rc::new(RefCell::new(None)),
        Rc::new(gio::Cancellable::new()),
    );
    let watch = gio::bus_watch_name_on_connection(
        &bus,
        POLKIT,
        gio::BusNameWatcherFlags::AUTO_START,
        glib::clone!(
            #[strong]
            agent,
            #[strong]
            told,
            #[strong]
            failed,
            move |bus, _, owner| {
                agent.polkit.replace(Some(owner.to_owned()));
                let (session, told, failed) =
                    (session.clone(), Rc::clone(&told), Rc::clone(&failed));
                glib::spawn_future_local(async move {
                    if let Err(err) = register(&bus, &session).await {
                        told.replace(Some(err));
                        failed.cancel();
                    }
                });
            }
        ),
        glib::clone!(
            #[strong]
            agent,
            move |_, _| {
                agent.polkit.replace(None);
                agent.forget_all();
            }
        ),
    );
    failed.future().await;
    gio::bus_unwatch_name(watch);
    agent.forget_all();
    Err(told
        .take()
        .unwrap_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "no reason")))
}

/// This user's session on the screen, for logind. A systemd user unit is in
/// none itself.
async fn session(bus: &gio::DBusConnection) -> Result<String, glib::Error> {
    const LOGIND: &str = "org.freedesktop.login1";
    // logind's own name for the caller's user.
    let args = ("org.freedesktop.login1.User", "Display").to_variant();
    let reply = bus
        .call_future(
            Some(LOGIND),
            "/org/freedesktop/login1/user/self",
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await?;
    let display = reply.child_value(0).as_variant();
    let session = display.and_then(|display| display.child_value(0).str().map(str::to_owned));
    session
        .filter(|session| !session.is_empty())
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::NotFound, "no session on the screen"))
}

async fn register(bus: &gio::DBusConnection, session: &str) -> Result<(), glib::Error> {
    let details = glib::VariantDict::new(None);
    details.insert("session-id", session);
    let locale = std::env::var("LANG").unwrap_or_else(|_| "C.UTF-8".into());
    let subject = glib::Variant::tuple_from_iter(["unix-session".to_variant(), details.end()]);
    let args =
        glib::Variant::tuple_from_iter([subject, locale.to_variant(), AGENT_PATH.to_variant()]);
    bus.call_future(
        Some(POLKIT),
        AUTHORITY_PATH,
        AUTHORITY,
        "RegisterAuthenticationAgent",
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        -1,
    )
    .await
    .map(|_| ())
}

struct Waiting {
    request: Request,
    invocation: gio::DBusMethodInvocation,
}

struct Agent {
    app: adw::Application,
    /// polkit's name on the bus: nobody else may ask.
    polkit: RefCell<Option<String>>,
    /// The first one has the window.
    waiting: RefCell<VecDeque<Waiting>>,
    prompt: RefCell<Option<Rc<Prompt>>>,
}

impl Agent {
    fn call(
        self: &Rc<Self>,
        sender: Option<&str>,
        method: &str,
        args: &glib::Variant,
        invocation: gio::DBusMethodInvocation,
    ) {
        if sender.is_none() || sender != self.polkit.borrow().as_deref() {
            eprintln!("lux-polkit: refused {method} from a program that isn't polkit");
            return invocation.return_dbus_error(FAILED, "Only polkit may ask");
        }
        if method == "CancelAuthentication" {
            let cookie = args.child_value(0);
            self.end(cookie.str().unwrap_or_default(), false);
            return invocation.return_value(None);
        }
        let Some(request) = Request::read(args) else {
            return invocation.return_dbus_error(FAILED, "Not a request");
        };
        let first = self.waiting.borrow().is_empty();
        self.waiting.borrow_mut().push_back(Waiting {
            request,
            invocation,
        });
        if first {
            self.ask();
        }
    }

    /// Show the window for the first one.
    fn ask(self: &Rc<Self>) {
        let (uids, cookie) = match self.waiting.borrow().front() {
            Some(first) => (first.request.uids.clone(), first.request.cookie.clone()),
            None => return,
        };
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let accounts = gio::spawn_blocking(move || request::accounts(&uids)).await;
            let accounts = accounts.unwrap_or_default();
            // Withdrawn meanwhile: then it's another one's turn already.
            let is_first = |first: &Waiting| first.request.cookie == cookie;
            if !this.waiting.borrow().front().is_some_and(is_first) {
                return;
            }
            if accounts.is_empty() {
                eprintln!("lux-polkit: no account that may answer");
                return this.end(&cookie, false);
            }
            let prompt = {
                let waiting = this.waiting.borrow();
                let request = &waiting.front().expect("it's there").request;
                let (agent, cookie) = (Rc::downgrade(&this), cookie.clone());
                Prompt::open(&this.app, request, accounts, move |allowed| {
                    if let Some(agent) = agent.upgrade() {
                        agent.end(&cookie, allowed);
                    }
                })
            };
            this.prompt.replace(Some(prompt));
        });
    }

    /// Answer polkit, and go on with the next one if this had the window.
    fn end(self: &Rc<Self>, cookie: &str, allowed: bool) {
        let mut waiting = self.waiting.borrow_mut();
        let Some(at) = waiting.iter().position(|it| it.request.cookie == cookie) else {
            return;
        };
        let ended = waiting.remove(at).expect("it's there");
        drop(waiting);
        if allowed {
            ended.invocation.return_value(None);
        } else {
            ended
                .invocation
                .return_dbus_error(CANCELLED, "Nobody gave a password");
        }
        if at == 0 {
            if let Some(prompt) = self.prompt.take() {
                prompt.close();
            }
            self.ask();
        }
    }

    /// polkit is gone, and nobody waits for an answer.
    fn forget_all(&self) {
        self.waiting.borrow_mut().clear();
        if let Some(prompt) = self.prompt.take() {
            prompt.close();
        }
    }
}
