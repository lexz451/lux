//! The wallpaper of the person who's chosen, from the copy their session left
//! (login_picture.rs), darkened as on the lock screen. What a user left may be
//! anything, so it's decoded as any wallpaper is (decode.rs). Without one, or
//! when something is wrong with it, Lux's own shows, which is the window's
//! background.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::decode::{self, Source};
use lux_shell::{login_picture, veil};

use crate::login::Login;
use crate::people::Person;

/// From one picture to the next, in milliseconds.
const FADE: u32 = 250;

#[derive(Clone, PartialEq)]
pub struct Backdrop {
    texture: gdk::Texture,
    file: PathBuf,
    /// By how many percent it's darkened.
    veil: u32,
}

impl Backdrop {
    /// So that the session begins with the same picture (session/lux-session).
    pub fn env(&self) -> [String; 2] {
        [
            format!("LUX_CURTAIN={}", self.file.display()),
            format!("LUX_CURTAIN_VEIL={}", self.veil),
        ]
    }
}

pub async fn load(person: Person, cancel: Arc<AtomicBool>) -> Option<Backdrop> {
    let file = login_picture::path(&person.user)?;
    let uid = person.uid?;
    let path = file.clone();
    let read = gio::spawn_blocking(move || {
        let open = match login_picture::open(&path, uid) {
            Ok(open) => open,
            Err(err) => {
                if err.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("lux-greeter: {}: {err}", path.display());
                }
                return None;
            }
        };
        let pixels = decode::apart(Source::Open(open, login_picture::LARGEST), &cancel)
            .inspect_err(|err| eprintln!("lux-greeter: {}: {err:?}", path.display()))
            .ok()?;
        let veil = veil::percent(&pixels.picture())?;
        Some((pixels, veil))
    });
    let (pixels, veil) = read.await.ok().flatten()?;
    Some(Backdrop {
        texture: pixels.texture(),
        file,
        veil,
    })
}

/// The picture on one screen. It fades to the next one.
pub fn view(login: &Rc<Login>) -> gtk::Stack {
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(FADE);
    login.backdrop.show_on(&stack, |stack, backdrop| {
        let page = page(backdrop.as_ref());
        stack.add_child(&page);
        stack.set_visible_child(&page);
        // The one before stays for the fade, no longer: it's large.
        let mut child = stack.first_child();
        while let Some(old) = child {
            child = old.next_sibling();
            if old != page {
                let stack = stack.downgrade();
                glib::timeout_add_local_once(
                    std::time::Duration::from_millis(u64::from(FADE) * 2),
                    move || {
                        if let Some(stack) = stack.upgrade()
                            && old.parent().is_some()
                        {
                            stack.remove(&old);
                        }
                    },
                );
            }
        }
    });
    stack
}

/// Nothing for Lux's own, which is behind it.
fn page(backdrop: Option<&Backdrop>) -> gtk::Widget {
    let Some(backdrop) = backdrop else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let picture = gtk::Picture::for_paintable(&backdrop.texture);
    picture.set_content_fit(gtk::ContentFit::Cover);
    let dark = gtk::Box::new(gtk::Orientation::Vertical, 0);
    dark.add_css_class("lux-veil");
    dark.set_opacity(f64::from(backdrop.veil) / 100.0);
    let both = gtk::Overlay::new();
    both.set_child(Some(&picture));
    both.add_overlay(&dark);
    both.upcast()
}
