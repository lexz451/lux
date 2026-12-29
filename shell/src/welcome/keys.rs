//! The shortcuts that are shown, in the words on the user's keyboard.

use lux_shell::key_names::{apple_keyboard, key_name};
use lux_shell::keyboard_config;
use lux_shell::shortcuts::{self, Keys};

pub const LAUNCHER: &str = "command/launcher";
const NEXT_WINDOW: &str = "switcher/next_view";

#[derive(Clone, Copy)]
pub struct Keyboard {
    /// Apple's, which says Cmd next to the space bar. When there are several, one of
    /// Apple's counts, as in Settings.
    pub apple: bool,
    /// Cmd works as on macOS (`keyboard_config`).
    pub mac: bool,
}

impl Keyboard {
    pub fn now() -> Keyboard {
        Keyboard {
            apple: apple_keyboard(),
            mac: keyboard_config::mac_shortcuts(),
        }
    }

    /// What is written on the keys to press. On other keyboards than Apple's, the
    /// plugin lux-mac-keys has Alt and the Windows key change places.
    fn names(self, keys: &Keys, key: String) -> Vec<String> {
        let swapped = self.mac && !self.apple;
        let held = keys.held(self.apple).into_iter().map(|name| match name {
            "Super" if swapped => "Alt",
            "Alt" if swapped => "Super",
            name => name,
        });
        held.map(str::to_owned).chain([key]).collect()
    }

    /// Keys as Wayfire writes them, with the letter that apps go by.
    fn fixed(self, keys: &str) -> Vec<String> {
        let keys = Keys::parse(keys).expect("written here");
        let key = keys.key.trim_start_matches("KEY_").to_owned();
        self.names(&keys, key)
    }

    /// The keys that copy.
    pub fn copy(self) -> Vec<String> {
        self.fixed(if self.mac {
            "<super> KEY_C"
        } else {
            "<ctrl> KEY_C"
        })
    }

    /// What the first page lists. The last one can be changed in Settings, and may be
    /// off.
    pub fn list(self, next_window: Option<Vec<String>>) -> Vec<(&'static str, Vec<String>)> {
        let (paste, quit) = if self.mac {
            ("<super> KEY_V", ("Quit an App", "<super> KEY_Q"))
        } else {
            // As lux-bridge sets it (bridge/shortcuts.rs).
            ("<ctrl> KEY_V", ("Close a Window", "<super> KEY_Q"))
        };
        let mut list = vec![
            ("Copy", self.copy()),
            ("Paste", self.fixed(paste)),
            (quit.0, self.fixed(quit.1)),
        ];
        // One card for each app, or for each window (lux-switcher).
        let next = if self.mac { "Next App" } else { "Next Window" };
        list.extend(next_window.map(|keys| (next, keys)));
        list
    }

    /// The keys of the launcher and of the next window, with the user's own changes.
    /// None for one that is off.
    pub fn shortcuts(self, display: &gtk::gdk::Display) -> [Option<Vec<String>>; 2] {
        let all = shortcuts::original()
            .inspect_err(|err| eprintln!("lux-welcome: shortcuts: {err}"))
            .map(|original| shortcuts::apply(&original, &shortcuts::changed()));
        [LAUNCHER, NEXT_WINDOW].map(|option| {
            let keys = all.as_ref().ok()?.get(option)?.first()?;
            Some(self.names(keys, key_name(&keys.key, display)))
        })
    }
}

/// "Cmd+C"
pub fn text(names: &[String]) -> String {
    names.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: Keyboard = Keyboard {
        apple: true,
        mac: true,
    };

    fn space(keyboard: Keyboard) -> String {
        let keys = Keys::parse("<super> KEY_SPACE").unwrap();
        text(&keyboard.names(&keys, "Space".into()))
    }

    #[test]
    fn says_what_is_on_the_keyboard() {
        let off = Keyboard { mac: false, ..MAC };
        let pc = Keyboard {
            apple: false,
            ..MAC
        };
        let pc_off = Keyboard {
            apple: false,
            ..off
        };
        assert_eq!(space(MAC), "Cmd+Space");
        assert_eq!(space(off), "Cmd+Space");
        assert_eq!(space(pc), "Alt+Space");
        assert_eq!(space(pc_off), "Super+Space");
        assert_eq!(text(&MAC.copy()), "Cmd+C");
        assert_eq!(text(&off.copy()), "Control+C");
        assert_eq!(text(&pc.copy()), "Alt+C");
        assert_eq!(text(&pc_off.copy()), "Ctrl+C");
        // Lux's Option key is the Windows key there.
        let option = Keys::parse("<alt> KEY_TAB").unwrap();
        assert_eq!(text(&pc.names(&option, "Tab".into())), "Super+Tab");
    }

    #[test]
    fn leaves_out_a_shortcut_that_is_off() {
        assert_eq!(MAC.list(None).len(), 3);
        let list = MAC.list(Some(vec!["Cmd".into(), "Tab".into()]));
        assert_eq!(list.last().unwrap().0, "Next App");
    }

    #[test]
    fn knows_the_shortcuts_it_shows() {
        for option in [LAUNCHER, NEXT_WINDOW] {
            assert!(shortcuts::all().any(|known| known.option == option));
        }
    }
}
