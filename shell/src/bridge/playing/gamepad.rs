//! Whether someone uses a gamepad, from the kernel's joystick devices (`js0`...). Those
//! are the only input devices opened here: a keyboard's or mouse's never is.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

/// How far a stick has to go, of 32767: more than a worn one trembles.
const FAR: i32 = 8000;
const BUTTON: u8 = 1;
const AXIS: u8 = 2;
/// Added to the kind where the kernel says how things are, not that they changed. It
/// does at the start, and again when more came than was read.
const STATE: u8 = 0x80;

pub struct Gamepads {
    folder: PathBuf,
    open: HashMap<PathBuf, Gamepad>,
}

impl Gamepads {
    pub fn new(folder: PathBuf) -> Self {
        let mut gamepads = Gamepads {
            folder,
            open: HashMap::new(),
        };
        gamepads.find();
        gamepads
    }

    /// Whether one was used since the last time. Also looks for new ones.
    pub fn moved(&mut self) -> bool {
        self.find();
        let mut moved = false;
        self.open.retain(|_, gamepad| {
            let there = gamepad.read();
            moved |= std::mem::take(&mut gamepad.moved);
            there
        });
        moved
    }

    fn find(&mut self) {
        for entry in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            let number = name.to_str().and_then(|name| name.strip_prefix("js"));
            let path = entry.path();
            if number.is_none_or(|number| number.parse::<u32>().is_err())
                || self.open.contains_key(&path)
            {
                continue;
            }
            let mut options = OpenOptions::new();
            options.read(true).custom_flags(libc::O_NONBLOCK);
            // Without the right to, as another user, it's as if it weren't there.
            if let Ok(file) = options.open(&path) {
                self.open.insert(path, Gamepad::new(file));
            }
        }
    }
}

struct Gamepad {
    file: File,
    /// Where each button and stick was when it last counted as moved.
    at: HashMap<(u8, u8), i32>,
    moved: bool,
}

impl Gamepad {
    fn new(file: File) -> Self {
        Gamepad {
            file,
            at: HashMap::new(),
            moved: false,
        }
    }

    /// Take what is waiting. False once it's unplugged.
    fn read(&mut self) -> bool {
        let mut events = [0; 8 * 64];
        // The kernel keeps 64 at most: more than a few turns would be a broken one.
        for _ in 0..16 {
            match self.file.read(&mut events) {
                Ok(0) => return true,
                Ok(size) => events[..size]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .for_each(|event| self.event(event)),
                Err(err) => return err.kind() == std::io::ErrorKind::WouldBlock,
            }
        }
        true
    }

    /// `struct js_event`: time (4 bytes), value (2), kind, number.
    fn event(&mut self, event: &[u8; 8]) {
        let value = i32::from(i16::from_ne_bytes([event[4], event[5]]));
        let kind = event[6] & !STATE;
        let far = match kind {
            BUTTON => 1,
            AXIS => FAR,
            _ => return,
        };
        let at = self.at.entry((kind, event[7])).or_insert(value);
        if (value - *at).abs() >= far {
            *at = value;
            self.moved = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u8, number: u8, value: i16) -> [u8; 8] {
        let [low, high] = value.to_ne_bytes();
        [0, 0, 0, 0, low, high, kind, number]
    }

    fn moves(events: &[[u8; 8]]) -> bool {
        let mut gamepad = Gamepad::new(File::open("/dev/null").unwrap());
        events.iter().for_each(|one| gamepad.event(one));
        gamepad.moved
    }

    #[test]
    fn being_there_is_not_moving() {
        assert!(!moves(&[
            event(BUTTON | STATE, 0, 0),
            event(AXIS | STATE, 0, -32767),
            event(AXIS | STATE, 1, 0),
        ]));
    }

    #[test]
    fn a_button_moves_and_a_trembling_stick_does_not() {
        assert!(moves(&[event(BUTTON | STATE, 0, 0), event(BUTTON, 0, 1)]));
        let rest = event(AXIS | STATE, 1, 100);
        assert!(!moves(&[rest, event(AXIS, 1, 3000), event(AXIS, 1, -3000)]));
        assert!(moves(&[rest, event(AXIS, 1, 20000)]));
        // The two ends are further apart than fits in 16 bits.
        assert!(moves(&[
            event(AXIS | STATE, 1, i16::MIN),
            event(AXIS, 1, i16::MAX)
        ]));
    }

    #[test]
    fn what_was_missed_counts_too() {
        assert!(moves(&[
            event(AXIS | STATE, 1, 0),
            event(AXIS | STATE, 1, 20000)
        ]));
    }
}
