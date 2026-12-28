//! The wallpaper of the person who's chosen, from the copy their session left
//! (login_picture.rs), darkened as on the lock screen. What a user left may be
//! anything, so it's decoded as any wallpaper is (decode.rs). Without one, or
//! when something is wrong with it, Lux's own shows.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gtk::gio;
use lux_shell::backdrop::Backdrop;
use lux_shell::decode::{self, Source};
use lux_shell::{login_picture, veil};

use crate::people::Person;

pub struct Picture {
    file: PathBuf,
    pub backdrop: Backdrop,
}

impl Picture {
    /// So that the session begins with the same picture (session/lux-session).
    pub fn env(&self) -> [String; 2] {
        [
            format!("LUX_CURTAIN={}", self.file.display()),
            format!("LUX_CURTAIN_VEIL={}", self.backdrop.veil),
        ]
    }
}

pub async fn load(person: Person, cancel: Arc<AtomicBool>) -> Option<Picture> {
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
    Some(Picture {
        file,
        backdrop: Backdrop {
            texture: pixels.texture(),
            veil,
        },
    })
}
