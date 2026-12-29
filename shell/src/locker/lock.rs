//! What the lock screen shows, once for all screens (`State`), and unlocking.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::account_view;
use lux_shell::backdrop::Backdrop;
use lux_shell::conversation::{Conversation, Next, Reply, Request, WRONG};
use lux_shell::decode::{self, Source};
use lux_shell::secret::Secret;
use lux_shell::shared::Shared;

use crate::check::{Check, FIRST, Said};
use crate::finger::{self, AfterEnter, Tries};
use crate::pam::Outcome;

const TOO_MANY: &str = "Too many tries. Use your password.";
const BROKEN: &str = "The password couldn't be checked. Try again.";
/// A longer question than this doesn't fit in the text field, and is shown below it
/// too.
const FITS: usize = 22;
/// Without a measured value, dark enough for any picture (`VEIL` in
/// theme/generate.py).
const VEIL: u32 = 54;

/// What the text field is for.
#[derive(Clone, PartialEq)]
pub enum Field {
    Password,
    /// Nothing was typed, and PAM checks that: it may wait for a finger. Typing ends
    /// it.
    Empty,
    /// PAM's own question.
    Question {
        secret: bool,
        text: String,
    },
    /// Nothing: PAM is working.
    Busy,
}

#[derive(Clone, PartialEq)]
pub struct State {
    pub field: Field,
    /// What went wrong, or what PAM says.
    pub notice: String,
    /// The reader waits for a finger.
    pub finger: bool,
}

pub struct Lock {
    /// PAM's rules for the password, and for a finger alone.
    service: String,
    finger_service: Option<String>,
    pub name: String,
    pub portrait: Rc<Shared<Option<gdk::Texture>>>,
    /// The text field's, the same on every screen: whichever comes and goes, what was
    /// typed is still there.
    pub typed: gtk::PasswordEntryBuffer,
    pub state: Rc<Shared<State>>,
    pub backdrop: Rc<Shared<Option<Backdrop>>>,
    /// Nothing behind the backdrop: only without a picture of the user's is it Lux's own,
    /// and that isn't known at first.
    pub black: Rc<Shared<bool>>,
    /// While PAM waits for an answer.
    asking: RefCell<Option<(Conversation, Check)>>,
    attempt: RefCell<Option<glib::JoinHandle<()>>>,
    tries: RefCell<Tries>,
    after_enter: RefCell<AfterEnter>,
    finger: RefCell<Option<glib::JoinHandle<()>>>,
    unlock: Box<dyn Fn()>,
}

impl Lock {
    pub fn new(
        service: String,
        finger_service: Option<String>,
        unlock: impl Fn() + 'static,
    ) -> Rc<Lock> {
        let user = glib::user_name().to_string_lossy().into_owned();
        // GLib's word for an account without a name.
        let name = glib::real_name().to_string_lossy().trim().to_owned();
        let lock = Rc::new(Lock {
            service,
            finger_service,
            name: match name.as_str() {
                "" | "Unknown" => user,
                _ => name,
            },
            portrait: Shared::new(None),
            typed: gtk::PasswordEntryBuffer::new(),
            state: Shared::new(State {
                field: Field::Password,
                notice: String::new(),
                finger: false,
            }),
            backdrop: Shared::new(None),
            black: Shared::new(true),
            asking: RefCell::default(),
            attempt: RefCell::default(),
            tries: RefCell::default(),
            after_enter: RefCell::default(),
            finger: RefCell::default(),
            unlock: Box::new(unlock),
        });
        let weak = Rc::downgrade(&lock);
        lock.typed.connect_length_notify(move |typed| {
            if let Some(lock) = weak.upgrade()
                && typed.length() > 0
                && lock.state.get().field == Field::Empty
            {
                lock.stop();
            }
        });
        lock
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.get();
        change(&mut state);
        self.state.set(state);
    }

    pub fn unlock(&self) {
        (self.unlock)();
    }

    /// Enter in the text field.
    pub fn submit(self: &Rc<Self>) {
        let state = self.state.get();
        match state.field {
            Field::Busy | Field::Empty => {}
            Field::Password => {
                let typed = Secret::typed(&self.typed);
                let empty = typed.is_empty();
                if empty && state.finger {
                    // The reader waits already.
                    return;
                }
                if empty {
                    // PAM's rules for the password may ask for a finger too.
                    if self.tries.borrow().over() {
                        return self.change(|state| state.notice = TOO_MANY.into());
                    }
                    self.stop_finger();
                }
                match Check::start(&self.service) {
                    Ok(check) => {
                        // Who it is, the check knows itself.
                        let (conversation, _) = Conversation::begin("", Some(typed));
                        self.go_on(conversation, check, empty);
                    }
                    Err(err) => {
                        eprintln!("lux-locker: the password check didn't start: {err}");
                        self.failed(BROKEN.into());
                    }
                }
            }
            Field::Question { .. } => {
                if let Some((mut conversation, mut check)) = self.asking.take() {
                    let answer = conversation.answer(Secret::typed(&self.typed));
                    match pass_on(&mut check, answer) {
                        Ok(()) => self.go_on(conversation, check, false),
                        Err(text) => self.failed(text),
                    }
                }
            }
        }
    }

    /// Escape: empty the field, or end PAM's question.
    pub fn back(self: &Rc<Self>) {
        match self.state.get().field {
            Field::Busy => {}
            Field::Password => self.typed.set_text(""),
            Field::Empty | Field::Question { .. } => self.stop(),
        }
    }

    /// End the attempt, to begin another one.
    fn stop(self: &Rc<Self>) {
        let question = self.asking.take().is_some();
        if let Some(attempt) = self.attempt.take() {
            attempt.abort();
        }
        if question {
            self.typed.set_text("");
        }
        self.failed(match self.enter_ended(false) {
            true => TOO_MANY.into(),
            false => String::new(),
        });
    }

    /// Whether the last finger was refused with it.
    fn enter_ended(&self, by_pam: bool) -> bool {
        self.after_enter.take().ended(by_pam) && self.tries.borrow_mut().refused()
    }

    fn failed(self: &Rc<Self>, notice: String) {
        self.change(|state| {
            state.field = Field::Password;
            state.notice = notice;
        });
        self.renew_finger();
    }

    /// Until PAM asks something, or it's decided.
    fn go_on(self: &Rc<Self>, mut conversation: Conversation, mut check: Check, empty: bool) {
        self.typed.set_text("");
        self.after_enter.take();
        self.change(|state| {
            state.field = if empty { Field::Empty } else { Field::Busy };
            state.notice.clear();
        });
        let this = Rc::clone(self);
        let attempt = glib::MainContext::default().spawn_local_with_priority(FIRST, async move {
            loop {
                let reply = match check.next().await {
                    Said::Question { secret, text } => Reply::Question { secret, text },
                    Said::Message(text) => {
                        if empty
                            && this.after_enter.borrow_mut().said(&text)
                            && this.tries.borrow_mut().refused()
                        {
                            return this.failed(TOO_MANY.into());
                        }
                        Reply::Message(text)
                    }
                    Said::End(Outcome::Right) => return this.unlock(),
                    Said::End(Outcome::Wrong) if this.enter_ended(true) => {
                        return this.failed(TOO_MANY.into());
                    }
                    // Without a word about a finger, it was the password.
                    Said::End(_) if conversation.messages().is_empty() => {
                        return this.failed(WRONG.into());
                    }
                    Said::End(_) => Reply::Error {
                        wrong: true,
                        text: String::new(),
                    },
                    Said::Broken => return this.failed(BROKEN.into()),
                };
                match conversation.on_reply(reply) {
                    Next::Send(answer) => {
                        this.change(|state| state.notice = conversation.messages());
                        if let Err(text) = pass_on(&mut check, answer) {
                            return this.failed(text);
                        }
                    }
                    Next::Ask { secret, text } => {
                        this.change(|state| {
                            state.notice = conversation.messages();
                            if text.chars().count() > FITS {
                                state.notice = format!("{}\n{text}", state.notice).trim().into();
                            }
                            state.field = Field::Question { secret, text };
                        });
                        this.asking.replace(Some((conversation, check)));
                        return;
                    }
                    Next::Failed(text) => return this.failed(text),
                    // Only `Reply::Success` would be, which is never passed on.
                    Next::Ready => return this.failed(BROKEN.into()),
                }
            }
        });
        self.attempt.replace(Some(attempt));
    }

    /// The screen is locked: the reader may listen from now on.
    pub fn locked(self: &Rc<Self>) {
        self.renew_finger();
        let this = Rc::clone(self);
        let slept = Cell::new(slept());
        glib::timeout_add_seconds_local(1, move || {
            let now = self::slept();
            if now > slept.replace(now) + Duration::from_secs(1) {
                // A reader that slept with the computer may never answer.
                this.stop_finger();
                this.renew_finger();
            }
            glib::ControlFlow::Continue
        });
    }

    fn stop_finger(&self) {
        if let Some(wait) = self.finger.take() {
            wait.abort();
        }
        self.change(|state| state.finger = false);
    }

    /// Wait for a finger, if that isn't going on, and it isn't too late for it.
    fn renew_finger(self: &Rc<Self>) {
        let Some(service) = self.finger_service.clone() else {
            return;
        };
        if self.tries.borrow().over() || self.finger.borrow().is_some() {
            return;
        }
        self.tries.borrow_mut().renew();
        let this = Rc::clone(self);
        let wait = glib::MainContext::default().spawn_local_with_priority(FIRST, async move {
            this.wait_for_finger(&service).await;
            this.finger.replace(None);
        });
        self.finger.replace(Some(wait));
    }

    async fn wait_for_finger(&self, service: &str) {
        loop {
            let start = Instant::now();
            let refused = match self.finger_once(service).await {
                Some(Outcome::Right) => return self.unlock(),
                Some(Outcome::Wrong) => true,
                Some(Outcome::Nothing) | None => false,
            };
            let next = self.tries.borrow_mut().ended(refused, start.elapsed());
            let pause = match next {
                finger::Next::Again(pause) => pause,
                finger::Next::Refused(pause) => {
                    self.say_of_finger("Fingerprint not recognized");
                    pause
                }
                finger::Next::TooMany => {
                    self.change(|state| state.finger = false);
                    return self.say_of_finger(TOO_MANY);
                }
                finger::Next::GiveUp => return self.change(|state| state.finger = false),
            };
            if !refused && pause > Duration::from_millis(100) {
                self.change(|state| state.finger = false);
            }
            glib::timeout_future(pause).await;
        }
    }

    /// Not over what is said about the password meanwhile.
    fn say_of_finger(&self, text: &str) {
        self.change(|state| {
            if state.field == Field::Password {
                state.notice = text.into();
            }
        });
    }

    /// None without a reader, a finger enrolled, or an answer.
    async fn finger_once(&self, service: &str) -> Option<Outcome> {
        let check = Check::start(service).ok()?;
        let mut asked = false;
        loop {
            match check.next().await {
                // PAM asks for the finger: only now it's true.
                Said::Message(_) => {
                    asked = true;
                    self.change(|state| state.finger = true);
                }
                Said::End(Outcome::Wrong) if !asked => return None,
                Said::End(outcome) => return Some(outcome),
                // A password is never for these rules.
                Said::Question { .. } | Said::Broken => return None,
            }
        }
    }

    /// The user's wallpaper and picture, once the screen is locked. Whatever is wrong
    /// with them, there's a field to type in by then.
    pub fn load_pictures(self: &Rc<Self>) {
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let backdrop = gio::spawn_blocking(backdrop).await.ok().flatten();
            // Not Lux's own behind the user's, where it would show while that fades in.
            this.black.set(backdrop.is_some());
            this.backdrop.set(backdrop);
        });
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let portrait = gio::spawn_blocking(|| {
                let user = glib::user_name();
                let file = PathBuf::from("/var/lib/AccountsService/icons").join(user);
                let file = file.to_str().filter(|_| file.is_file())?;
                account_view::portrait(file)
            });
            this.portrait.set(portrait.await.ok().flatten());
        });
    }
}

/// An answer of the conversation, for the check.
fn pass_on(check: &mut Check, request: Request) -> Result<(), String> {
    let Request::Answer(Some(answer)) = request else {
        // PAM goes on by itself after a message.
        return Ok(());
    };
    check.answer(answer).map_err(|err| {
        eprintln!("lux-locker: the password check is gone: {err}");
        BROKEN.into()
    })
}

/// lux-shell's copy of the user's wallpaper, and how much it measured for it.
fn backdrop() -> Option<Backdrop> {
    let folder = glib::user_data_dir().join("lux/lock");
    let picture = folder.join("picture.jpg");
    if !picture.is_file() {
        return None;
    }
    let veil = std::fs::read_to_string(folder.join("veil")).ok();
    let pixels = decode::apart(Source::Path(&picture), &AtomicBool::new(false))
        .inspect_err(|err| eprintln!("lux-locker: {}: {err:?}", picture.display()))
        .ok()?;
    Some(Backdrop {
        texture: pixels.texture(),
        veil: veil.as_deref().and_then(percent).unwrap_or(VEIL),
    })
}

/// The same values as session/lux-lock takes.
fn percent(text: &str) -> Option<u32> {
    let percent = text.trim().parse().ok()?;
    (20..60).contains(&percent).then_some(percent)
}

/// How long the computer has slept since it started.
fn slept() -> Duration {
    let read = |clock| {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: it only fills in the time.
        unsafe { libc::clock_gettime(clock, &mut time) };
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    };
    let awake = read(libc::CLOCK_MONOTONIC);
    read(libc::CLOCK_BOOTTIME).saturating_sub(awake)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_in_the_veil_isnt_taken() {
        assert_eq!(percent("37\n"), Some(37));
        for text in ["", "0", "19", "60", "100", "-30", "3x"] {
            assert_eq!(percent(text), None, "{text}");
        }
    }
}
