//! What the login screen shows, once for all screens (`State`), and logging in.

use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::backdrop::Backdrop;
use lux_shell::conversation::{Conversation, Next, Reply, Request};
use lux_shell::layouts::{self, Source};
use lux_shell::logind::{self, Action};
use lux_shell::secret::Secret;
use lux_shell::shared::Shared;
use lux_shell::wayfire;

use crate::finger;
use crate::greetd::Greetd;
use crate::people::{Memory, Person};
use crate::picture::{self, Picture};
use crate::sessions::Session;
use crate::view;

/// How long PAM's words stay when the login goes on after them ("Your password
/// expires in 3 days").
const READING: Duration = Duration::from_secs(3);

/// After this, what a window was told to show is on the screen: two or three
/// frames.
const DRAWN: Duration = Duration::from_millis(50);

/// How long the login screen waits at its start for the picture of the one who's
/// chosen, before it shows Lux's own.
const PATIENCE: Duration = Duration::from_secs(1);

/// A longer question than this doesn't fit in the text field, and is shown
/// below it too.
const FITS: usize = 22;

#[derive(Clone, PartialEq)]
pub enum Who {
    /// One of the list.
    Listed(usize),
    /// Someone else, by the account's name.
    Typed(String),
    /// Their name is about to be typed.
    Unknown,
}

/// What the text field is for.
#[derive(Clone, PartialEq)]
pub enum Field {
    Name,
    Password,
    /// PAM's own question.
    Question {
        secret: bool,
        text: String,
    },
    /// Nothing: greetd is working.
    Busy,
}

#[derive(Clone, PartialEq)]
pub struct State {
    pub who: Who,
    pub field: Field,
    /// What went wrong, or what PAM says.
    pub notice: String,
    /// Where in `sessions`.
    pub session: usize,
    /// Whether the chosen one can log in with a finger too.
    pub finger: bool,
}

pub struct Login {
    app: adw::Application,
    greetd: Greetd,
    memory: Memory,
    pub people: Vec<Person>,
    pub sessions: Vec<Session>,
    pub layouts: Vec<Source>,
    pub layout: Rc<Shared<usize>>,
    /// The text field's, the same on every screen: what was typed is still
    /// there when a screen goes and comes back.
    pub typed: gtk::PasswordEntryBuffer,
    pub state: Rc<Shared<State>>,
    /// The wallpaper of the one who's chosen, or None for Lux's own.
    pub backdrop: Rc<Shared<Option<Backdrop>>>,
    /// The same, with its file.
    picture: RefCell<Option<Picture>>,
    /// Ends the decoding, when someone else is chosen. None when it's done.
    decoding: RefCell<Option<Arc<AtomicBool>>>,
    /// While PAM waits for an answer.
    conversation: RefCell<Option<Conversation>>,
    done: Cell<bool>,
}

impl Login {
    pub fn new(
        app: &adw::Application,
        greetd: Greetd,
        people: Vec<Person>,
        sessions: Vec<Session>,
        layouts: Vec<Source>,
    ) -> Rc<Login> {
        let memory = Memory::new();
        let who = first(&people, memory.last_user());
        let login = Rc::new(Login {
            app: app.clone(),
            greetd,
            memory,
            people,
            sessions,
            layouts,
            layout: Shared::new(0),
            typed: gtk::PasswordEntryBuffer::new(),
            state: Shared::new(State {
                who: Who::Unknown,
                field: Field::Name,
                notice: String::new(),
                session: 0,
                finger: false,
            }),
            backdrop: Shared::new(None),
            picture: RefCell::default(),
            decoding: RefCell::default(),
            conversation: RefCell::default(),
            done: Cell::new(false),
        });
        login.choose(who);
        login
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.get();
        change(&mut state);
        self.state.set(state);
    }

    fn user(&self, who: &Who) -> Option<String> {
        match who {
            Who::Listed(index) => Some(self.people.get(*index)?.user.clone()),
            Who::Typed(user) => Some(user.clone()),
            Who::Unknown => None,
        }
    }

    pub fn choose(self: &Rc<Self>, who: Who) {
        let state = self.state.get();
        if state.field == Field::Busy {
            return;
        }
        // PAM was asking this one something.
        if self.conversation.take().is_some() {
            let this = Rc::clone(self);
            self.change(|state| state.field = Field::Busy);
            glib::spawn_future_local(async move {
                this.call(&Request::Cancel).await;
                this.show(who);
            });
        } else if state.who != who || state.field == Field::Name {
            self.show(who);
        }
    }

    /// Not for a typed name: it would tell that there's such an account.
    fn look_for_finger(self: &Rc<Self>) {
        let who = self.state.get().who;
        let Who::Listed(_) = who else { return };
        let Some(user) = self.user(&who) else { return };
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let enrolled = finger::enrolled(&user).await;
            if this.state.get().who == who {
                this.change(|state| state.finger = enrolled);
            }
        });
    }

    fn show(self: &Rc<Self>, who: Who) {
        self.load_backdrop(&who);
        self.typed.set_text("");
        let last = self.user(&who).and_then(|user| self.memory.session(&user));
        let session = self
            .sessions
            .iter()
            .position(|session| Some(&session.id) == last.as_ref());
        self.state.set(State {
            field: match who {
                Who::Unknown => Field::Name,
                _ => Field::Password,
            },
            who,
            notice: String::new(),
            session: session.unwrap_or(0),
            finger: false,
        });
        self.look_for_finger();
    }

    /// Lux's own for a typed name: a picture would tell that the account exists.
    fn load_backdrop(self: &Rc<Self>, who: &Who) {
        if let Some(cancel) = self.decoding.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        let person = match who {
            Who::Listed(index) => self.people.get(*index).cloned(),
            _ => None,
        };
        let Some(person) = person else {
            return self.show_picture(None);
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.decoding.replace(Some(Arc::clone(&cancel)));
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let picture = picture::load(person, Arc::clone(&cancel)).await;
            // Not once a session starts either: it begins with what is shown.
            if !cancel.load(Ordering::Relaxed) {
                this.decoding.replace(None);
                this.show_picture(picture);
            }
        });
    }

    fn show_picture(&self, picture: Option<Picture>) {
        self.backdrop
            .set(picture.as_ref().map(|it| it.backdrop.clone()));
        self.picture.replace(picture);
    }

    /// Until the first picture is there, or takes too long.
    pub async fn picture_ready(&self) {
        let start = Instant::now();
        while self.decoding.borrow().is_some() && start.elapsed() < PATIENCE {
            glib::timeout_future(Duration::from_millis(10)).await;
        }
    }

    /// The next one in the list, or the one before.
    pub fn step(self: &Rc<Self>, by: isize) {
        if let Who::Listed(index) = self.state.get().who {
            let last = self.people.len().saturating_sub(1);
            self.choose(Who::Listed(index.saturating_add_signed(by).min(last)));
        }
    }

    /// Escape: empty the field, or go back to the list.
    pub fn back(self: &Rc<Self>) {
        let state = self.state.get();
        if state.field == Field::Busy {
            return;
        }
        let asking = self.conversation.borrow().is_some();
        if self.typed.length() > 0 && !asking {
            self.typed.set_text("");
        } else if asking {
            self.choose(state.who);
        } else if !matches!(state.who, Who::Listed(_)) {
            self.choose(first(&self.people, None));
        }
    }

    pub fn choose_session(&self, index: usize) {
        self.change(|state| state.session = index);
    }

    /// Enter in the text field.
    pub fn submit(self: &Rc<Self>) {
        let state = self.state.get();
        match state.field {
            Field::Busy => {}
            Field::Name => {
                let user = self.typed.text();
                let user = user.trim();
                if !user.is_empty() {
                    let listed = self.people.iter().position(|person| person.user == user);
                    self.choose(listed.map_or(Who::Typed(user.into()), Who::Listed));
                }
            }
            Field::Password => {
                if let Some(user) = self.user(&state.who) {
                    let typed = Secret::typed(&self.typed);
                    let password = (!typed.is_empty() || state.finger).then_some(typed);
                    let (conversation, request) = Conversation::begin(&user, password);
                    self.go_on(conversation, request);
                }
            }
            Field::Question { .. } => {
                if let Some(mut conversation) = self.conversation.take() {
                    let request = conversation.answer(Secret::typed(&self.typed));
                    self.go_on(conversation, request);
                }
            }
        }
    }

    /// Until PAM asks something, or it's decided.
    fn go_on(self: &Rc<Self>, mut conversation: Conversation, mut request: Request) {
        self.typed.set_text("");
        self.change(|state| {
            state.field = Field::Busy;
            state.notice.clear();
        });
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let failed = loop {
                let reply = this.call(&request).await;
                match conversation.on_reply(reply) {
                    Next::Send(next) => {
                        // Already now: the reader waits for a finger.
                        this.change(|state| state.notice = conversation.messages());
                        request = next;
                    }
                    Next::Ask { secret, text } => {
                        this.change(|state| {
                            state.notice = conversation.messages();
                            if text.chars().count() > FITS {
                                state.notice = format!("{}\n{text}", state.notice).trim().into();
                            }
                            state.field = Field::Question { secret, text };
                        });
                        this.conversation.replace(Some(conversation));
                        return;
                    }
                    Next::Ready => match this.start(&conversation.messages()).await {
                        Ok(()) => return,
                        Err(text) => break text,
                    },
                    Next::Failed(text) => break text,
                }
            };
            // Also after an error: greetd keeps an attempt until it's told.
            this.call(&Request::Cancel).await;
            this.change(|state| {
                state.field = Field::Password;
                state.notice = failed;
            });
        });
    }

    async fn start(&self, messages: &str) -> Result<(), String> {
        let state = self.state.get();
        let (Some(user), Some(session)) = (self.user(&state.who), self.sessions.get(state.session))
        else {
            return Err("There is no desktop to start on this computer.".into());
        };
        if !messages.is_empty() {
            self.change(|state| state.notice = messages.to_owned());
            glib::timeout_future(READING).await;
        }
        // What is shown now stays, until the desktop has taken over.
        if let Some(cancel) = self.decoding.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        let mut env = session.env.clone();
        if let Some(picture) = &*self.picture.borrow()
            && session.id == lux_shell::APP_ID
        {
            env.extend(picture.env());
        }
        let request = Request::Start {
            command: session.command.clone(),
            env,
        };
        match self.call(&request).await {
            Reply::Success => {
                self.memory.save(&user, &session.id);
                self.done.set(true);
                self.leave().await;
                Ok(())
            }
            reply => {
                eprintln!("lux-greeter: starting {}: {reply:?}", session.id);
                Err(format!("{} didn't start.", session.name))
            }
        }
    }

    /// greetd starts the session once this login screen has ended. Its last
    /// picture stays on the screens until the session has something to show, so
    /// that is the picture alone, and the windows stay until the compositor
    /// ends: lux-login sees to that.
    async fn leave(&self) {
        for window in self.app.windows() {
            view::leave_picture(&window);
        }
        glib::timeout_future(DRAWN).await;
        let ended = std::env::var_os("LUX_LOGIN")
            .is_some_and(|login| Command::new(login).arg("--done").spawn().is_ok());
        if !ended {
            self.app.quit();
        }
    }

    /// Without greetd nobody can log in here: lux-login starts this again, or
    /// another login screen.
    async fn call(&self, request: &Request) -> Reply {
        match self.greetd.call(request).await {
            Ok(reply) => reply,
            Err(err) => {
                eprintln!("lux-greeter: greetd: {err}");
                std::process::exit(1);
            }
        }
    }

    /// Whether the session was handed over.
    pub fn done(&self) -> bool {
        self.done.get()
    }

    pub fn next_layout(&self) {
        if self.layouts.len() > 1 {
            self.layout
                .set((self.layout.get() + 1) % self.layouts.len());
            apply_layout(self.layouts.get(self.layout.get()), &[]);
        }
    }

    pub fn power(self: &Rc<Self>, action: &'static Action) {
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let blockers = logind::blockers(action).await.unwrap_or_default();
            let notice = if let Some(blocker) = blockers.first() {
                let why = match blocker.why.as_str() {
                    "" => String::new(),
                    why => format!(" ({why})"),
                };
                format!("{} is held off by {}{why}.", action.label, blocker.who)
            } else if let Err(err) = logind::perform(action, false).await {
                eprintln!("lux-greeter: {}: {err}", action.method);
                let mut err = err;
                gio::DBusError::strip_remote_error(&mut err);
                let why = logind::one_line(err.message(), 200);
                format!("{} didn't work: {why}", action.label)
            } else {
                return;
            };
            this.change(|state| state.notice = notice);
        });
    }
}

/// Who is chosen at first: the last one who logged in, or the first of the
/// list.
fn first(people: &[Person], last: Option<String>) -> Who {
    match last {
        Some(user) => match people.iter().position(|person| person.user == user) {
            Some(index) => Who::Listed(index),
            // An account AccountsService doesn't list, or one that's gone:
            // where there's a list, that comes first.
            None if people.is_empty() => Who::Typed(user),
            None => Who::Listed(0),
        },
        None if people.is_empty() => Who::Unknown,
        None => Who::Listed(0),
    }
}

/// Have Wayfire use this layout. The options are XKB's.
pub fn apply_layout(layout: Option<&Source>, options: &[String]) {
    let (layout, variant) = layouts::xkb(layout);
    let options = layouts::without_switching(options.iter().map(String::as_str));
    let mut set = vec![
        ("input/xkb_layout", layout.as_str()),
        ("input/xkb_variant", variant.as_str()),
    ];
    if !options.is_empty() {
        set.push(("input/xkb_options", options.as_str()));
    }
    if let Err(err) = wayfire::set_options(&set) {
        eprintln!("lux-greeter: keyboard layout: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_the_last_one() {
        let person = |user: &str| Person {
            user: user.into(),
            name: user.into(),
            picture: None,
            uid: None,
        };
        let people = [person("ada"), person("bob")];
        let last = |user: &str| Some(user.to_owned());
        assert!(first(&people, None) == Who::Listed(0));
        assert!(first(&people, last("bob")) == Who::Listed(1));
        assert!(first(&people, last("gone")) == Who::Listed(0));
        assert!(first(&[], None) == Who::Unknown);
        assert!(first(&[], last("eve")) == Who::Typed("eve".into()));
    }
}
