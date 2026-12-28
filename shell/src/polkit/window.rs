//! The window: what is asked for, who answers, and a field for the password, as
//! on the login and lock screens, on the surface of the shell's dialogs. It's
//! over everything and has the keyboard to itself. Enter starts an attempt; the
//! password answers PAM's first secret question, and all others are shown.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use lux_shell::pictures;
use lux_shell::secret::Secret;

use crate::helper::{Helper, LONGEST, Said};
use crate::request::{Account, Request};

pub const CSS: &str = "
.lux-ask {
  min-width: 340px;
  padding: 20px;
  margin: 24px;
}
.lux-ask .lux-button {
  min-height: 34px;
}
.lux-account {
  min-width: 104px;
  padding: 10px 8px;
  background: none;
  box-shadow: none;
  border-radius: var(--lux-card-radius);
  font-weight: 600;
}
button.lux-account:hover {
  background-color: var(--lux-fill);
}
.lux-account.chosen {
  background-color: var(--lux-fill);
}
.lux-avatar {
  min-width: 56px;
  min-height: 56px;
  margin-bottom: 8px;
  border-radius: var(--lux-round);
  background-color: var(--lux-fill-active);
  -gtk-icon-size: 32px;
}
.lux-ask entry {
  min-height: 34px;
  border-radius: var(--lux-card-radius);
}
.lux-ask .suggested {
  background-color: var(--accent-bg-color);
  color: var(--lux-on-accent);
}
.lux-ask .suggested:hover {
  background-image: image(var(--lux-shade-hover));
}
.lux-ask .suggested:active {
  background-image: image(var(--lux-shade-active));
}
.lux-ask .suggested:focus:focus-visible {
  outline-color: var(--lux-on-accent);
  outline-offset: -4px;
}
";

pub struct Prompt {
    window: gtk::Window,
    accounts: Vec<Account>,
    chosen: Cell<usize>,
    cookie: String,
    typed: gtk::PasswordEntryBuffer,
    entry: gtk::Entry,
    notice: gtk::Label,
    go: gtk::Button,
    /// While PAM waits for an answer.
    asking: RefCell<Option<Helper>>,
    attempt: RefCell<Option<glib::JoinHandle<()>>>,
    done: Box<dyn Fn(bool)>,
}

impl Prompt {
    /// `done` hears whether polkit has its answer.
    pub fn open(
        app: &adw::Application,
        request: &Request,
        accounts: Vec<Account>,
        done: impl Fn(bool) + 'static,
    ) -> Rc<Prompt> {
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.set_title(Some("Password Needed"));
        window.init_layer_shell();
        window.set_namespace(Some("lux-dialog"));
        window.add_css_class("lux-pane");
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::Exclusive);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        content.add_css_class("lux-surface");
        content.add_css_class("lux-ask");
        content.append(&label("Password Needed", "title-4", 2));
        content.append(&label(&request.message, "lux-body", 6));

        // This user first, if they may answer.
        let me = glib::user_name();
        let own = accounts
            .iter()
            .position(|account| me.to_str() == Some(&account.user));

        let notice = label("", "lux-body", 4);
        notice.set_visible(false);
        let typed = gtk::PasswordEntryBuffer::new();
        let prompt = Rc::new(Prompt {
            window,
            chosen: Cell::new(own.unwrap_or(0)),
            accounts,
            cookie: request.cookie.clone(),
            entry: gtk::Entry::with_buffer(&typed),
            typed,
            notice,
            go: button("Continue"),
            asking: RefCell::default(),
            attempt: RefCell::default(),
            done: Box::new(done),
        });
        content.append(&prompt.people());

        prompt.entry.set_max_length((LONGEST / 4) as i32);
        prompt.wait_for("Enter password", true);
        content.append(&prompt.entry);
        content.append(&prompt.notice);
        content.append(&details(request));

        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        buttons.set_homogeneous(true);
        let cancel = button("Cancel");
        prompt.go.add_css_class("suggested");
        buttons.append(&cancel);
        buttons.append(&prompt.go);
        content.append(&buttons);
        prompt.window.set_child(Some(&content));

        let weak = Rc::downgrade(&prompt);
        let act = move |act: fn(&Rc<Prompt>)| {
            let weak = weak.clone();
            move || {
                if let Some(prompt) = weak.upgrade() {
                    act(&prompt);
                }
            }
        };
        let submit = act(Prompt::submit);
        prompt.entry.connect_activate(move |_| submit());
        let submit = act(Prompt::submit);
        prompt.go.connect_clicked(move |_| submit());
        let give_up = act(|prompt| (prompt.done)(false));
        cancel.connect_clicked(move |_| give_up());
        let give_up = act(|prompt| (prompt.done)(false));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                give_up();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        prompt.window.add_controller(keys);
        prompt.window.present();
        prompt.entry.grab_focus();
        prompt
    }

    /// Take the window away and end the attempt, with its helper.
    pub fn close(&self) {
        if let Some(attempt) = self.attempt.take() {
            attempt.abort();
        }
        self.asking.take();
        self.entry.set_text("");
        self.window.destroy();
    }

    /// Who answers: a card, or several to choose from.
    fn people(self: &Rc<Self>) -> gtk::Widget {
        if let [account] = &self.accounts[..] {
            let face = face(account);
            face.add_css_class("lux-account");
            face.add_css_class("chosen");
            face.set_halign(gtk::Align::Center);
            return face.upcast();
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.set_halign(gtk::Align::Center);
        for (index, account) in self.accounts.iter().enumerate() {
            let button = gtk::Button::new();
            button.add_css_class("lux-account");
            button.set_child(Some(&face(account)));
            button.update_property(&[gtk::accessible::Property::Label(&account.name)]);
            if index == self.chosen.get() {
                button.add_css_class("chosen");
            }
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |button| {
                if let Some(prompt) = weak.upgrade() {
                    prompt.choose(index, button);
                }
            });
            row.append(&button);
        }
        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scrolled.set_child(Some(&row));
        scrolled.upcast()
    }

    /// Someone else answers: from the start.
    fn choose(&self, index: usize, button: &gtk::Button) {
        if let Some(attempt) = self.attempt.take() {
            attempt.abort();
        }
        self.asking.take();
        self.chosen.set(index);
        let mut other = button.parent().and_then(|row| row.first_child());
        while let Some(widget) = other {
            widget.remove_css_class("chosen");
            other = widget.next_sibling();
        }
        button.add_css_class("chosen");
        self.say("");
        self.wait_for("Enter password", true);
        self.entry.grab_focus();
    }

    /// Enter: the password, or the answer to what PAM asked.
    fn submit(self: &Rc<Self>) {
        if !self.entry.is_editable() {
            return;
        }
        let answer = Secret::typed(&self.typed);
        self.entry.set_text("");
        self.say("");
        self.entry.set_editable(false);
        self.go.set_sensitive(false);
        self.entry.set_placeholder_text(Some("Checking…"));
        let asking = self.asking.take();
        let this = Rc::clone(self);
        let attempt = glib::spawn_future_local(async move {
            let started = match asking {
                Some(mut helper) => helper.answer(answer).map(|()| (helper, None)),
                None => Helper::start(&this.accounts[this.chosen.get()].user, &this.cookie)
                    .map(|helper| (helper, (!answer.is_empty()).then_some(answer))),
            };
            match started {
                Ok((helper, password)) => this.go_on(helper, password).await,
                Err(err) => {
                    eprintln!("lux-polkit: polkit's helper: {err}");
                    this.failed(&["The password couldn't be checked.".into()]);
                }
            }
        });
        self.attempt.replace(Some(attempt));
    }

    /// Until PAM asks something else, or it's decided.
    async fn go_on(&self, mut helper: Helper, mut password: Option<Secret>) {
        let mut messages: Vec<String> = Vec::new();
        loop {
            match helper.next().await {
                Said::Message(text) => {
                    messages.push(text);
                    self.say(&messages.join("\n"));
                }
                Said::Question { secret, text } => match password.take_if(|_| secret) {
                    Some(password) => {
                        // If it's gone, the next line says so.
                        let _ = helper.answer(password);
                    }
                    None => {
                        self.wait_for(text.trim_end_matches(':'), secret);
                        self.asking.replace(Some(helper));
                        return;
                    }
                },
                Said::Success => return (self.done)(true),
                Said::Failure => return self.failed(&messages),
            }
        }
    }

    fn failed(&self, messages: &[String]) {
        self.wait_for("Enter password", true);
        self.say(&match messages {
            [] => "Wrong password. Try again.".into(),
            messages => messages.join("\n"),
        });
    }

    fn wait_for(&self, what: &str, secret: bool) {
        self.entry.set_placeholder_text(Some(what));
        self.entry
            .update_property(&[gtk::accessible::Property::Label(what)]);
        self.entry.set_visibility(!secret);
        self.entry.set_input_purpose(if secret {
            gtk::InputPurpose::Password
        } else {
            gtk::InputPurpose::FreeForm
        });
        self.entry.set_editable(true);
        self.go.set_sensitive(true);
    }

    fn say(&self, text: &str) {
        self.notice.set_label(text);
        self.notice.set_visible(!text.is_empty());
        if !text.is_empty() {
            self.notice
                .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }
}

/// Which program and what for, for who wants to know.
fn details(request: &Request) -> gtk::Expander {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 1);
    for text in [request.program(), request.action.clone()] {
        let label = label(&text, "lux-dim", 3);
        label.set_wrap_mode(pango::WrapMode::Char);
        rows.append(&label);
    }
    let expander = gtk::Expander::new(Some("Details"));
    expander.set_child(Some(&rows));
    expander
}

/// A picture over a name.
fn face(account: &Account) -> gtk::Box {
    let face = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let icon = gtk::Image::from_icon_name("avatar-default-symbolic");
    icon.add_css_class("lux-avatar");
    icon.set_halign(gtk::Align::Center);
    icon.set_overflow(gtk::Overflow::Hidden);
    // As on the lock screen.
    let file = PathBuf::from("/var/lib/AccountsService/icons").join(&account.user);
    if let Some(picture) = pictures::from_file(&file, 112) {
        let format = if picture.has_alpha() {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        icon.set_paintable(Some(&gdk::MemoryTexture::new(
            picture.width(),
            picture.height(),
            format,
            &picture.read_pixel_bytes(),
            picture.rowstride() as usize,
        )));
        icon.set_pixel_size(56);
    }
    face.append(&icon);
    let name = gtk::Label::new(Some(&account.name));
    name.set_ellipsize(pango::EllipsizeMode::End);
    name.set_max_width_chars(18);
    face.append(&name);
    face
}

fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("lux-button");
    button
}

/// At most `lines` long, and never read as markup.
fn label(text: &str, class: &str, lines: i32) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
    label.set_width_chars(1);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label.set_lines(lines);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}
