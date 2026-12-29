//! The shortcuts that can be changed, and `~/.config/lux/shortcuts.ini`, which
//! has the changed ones: `lux-bridge` passes them on to Wayfire, and the
//! Shortcuts page in the settings app (`settings/pages`, which builds this same
//! file) writes them.
//!
//! ```ini
//! [shortcuts]
//! expo/toggle = <super> KEY_W
//! command/terminal =
//! ```
//!
//! A line's name is Wayfire's option, its value the keys in Wayfire's words, or
//! nothing for none. Without a line, what `wayfire.ini` says holds, or Wayfire's
//! default. What a shortcut does is never taken from this file.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use gtk::glib;

use crate::{ini, keyboard_config, wayfire};

/// What `wayfire.ini` says for a Cmd that works as on macOS, where the apps have most
/// of its combinations, and the keys there are when that is turned off
/// (`keyboard_config.rs`). The first ones are the same in `session/wayfire.ini`.
const WITHOUT_MAC: &[(&str, &str, &str)] = &[
    (
        "command/terminal",
        "<super> <ctrl> KEY_ENTER",
        "<super> KEY_ENTER",
    ),
    (LOCK, "<super> <ctrl> KEY_Q", "<super> KEY_L"),
    (
        "command/command_center",
        "<super> <ctrl> KEY_C",
        "<super> KEY_A",
    ),
    (
        "command/notifications",
        "<super> <ctrl> KEY_N",
        "<super> KEY_N",
    ),
    ("command/dock_1", "<super> <ctrl> KEY_1", "<super> KEY_1"),
    ("command/dock_2", "<super> <ctrl> KEY_2", "<super> KEY_2"),
    ("command/dock_3", "<super> <ctrl> KEY_3", "<super> KEY_3"),
    ("command/dock_4", "<super> <ctrl> KEY_4", "<super> KEY_4"),
    ("command/dock_5", "<super> <ctrl> KEY_5", "<super> KEY_5"),
    ("command/dock_6", "<super> <ctrl> KEY_6", "<super> KEY_6"),
    ("command/dock_7", "<super> <ctrl> KEY_7", "<super> KEY_7"),
    ("command/dock_8", "<super> <ctrl> KEY_8", "<super> KEY_8"),
    ("command/dock_9", "<super> <ctrl> KEY_9", "<super> KEY_9"),
    ("switcher/next_view", "<super> KEY_TAB", "<alt> KEY_TAB"),
    (
        "switcher/prev_view",
        "<super> <shift> KEY_TAB",
        "<alt> <shift> KEY_TAB",
    ),
    (
        "scale/toggle",
        "<ctrl> KEY_UP | KEY_SCALE",
        "<super> KEY_P | KEY_SCALE",
    ),
    ("expo/toggle", "<ctrl> KEY_DOWN", "<super> KEY_E"),
    (
        "grid/slot_l",
        "<super> <ctrl> KEY_LEFT | <super> <ctrl> KEY_KP4",
        "<super> KEY_LEFT | <super> KEY_KP4",
    ),
    (
        "grid/slot_r",
        "<super> <ctrl> KEY_RIGHT | <super> <ctrl> KEY_KP6",
        "<super> KEY_RIGHT | <super> KEY_KP6",
    ),
    (
        "grid/slot_c",
        "<super> <ctrl> KEY_UP | <super> <ctrl> KEY_KP5",
        "<super> KEY_UP | <super> KEY_KP5",
    ),
    (
        "grid/restore",
        "<super> <ctrl> KEY_DOWN | <super> <ctrl> KEY_KP0",
        "<super> KEY_DOWN | <super> KEY_KP0",
    ),
    (
        "vswitch/binding_left",
        "<ctrl> KEY_LEFT",
        "<super> <alt> KEY_LEFT",
    ),
    (
        "vswitch/binding_right",
        "<ctrl> KEY_RIGHT",
        "<super> <alt> KEY_RIGHT",
    ),
    (
        "vswitch/with_win_left",
        "<ctrl> <shift> KEY_LEFT",
        "<super> <alt> <shift> KEY_LEFT",
    ),
    (
        "vswitch/with_win_right",
        "<ctrl> <shift> KEY_RIGHT",
        "<super> <alt> <shift> KEY_RIGHT",
    ),
];

const FILE: &str = "shortcuts.ini";
const GROUP: &str = "shortcuts";

pub struct Shortcut {
    /// Wayfire's option. `command/launcher` stands for the line
    /// `binding_launcher` in `[command]`.
    pub option: &'static str,
    pub title: &'static str,
    /// Shown, and can't be changed: without it there may be no way out.
    pub fixed: bool,
}

const fn shortcut(option: &'static str, title: &'static str) -> Shortcut {
    Shortcut {
        option,
        title,
        fixed: false,
    }
}

const fn fixed(option: &'static str, title: &'static str) -> Shortcut {
    Shortcut {
        option,
        title,
        fixed: true,
    }
}

pub const LOCK: &str = "command/lock";
pub const EXIT: &str = "command/log_out";

pub const GROUPS: &[(&str, &[Shortcut])] = &[
    (
        "Apps",
        &[
            shortcut("command/launcher", "Open the Launcher"),
            shortcut("command/terminal", "Open a Terminal"),
            shortcut("command/dock_1", "First App in the Dock"),
            shortcut("command/dock_2", "Second App in the Dock"),
            shortcut("command/dock_3", "Third App in the Dock"),
            shortcut("command/dock_4", "Fourth App in the Dock"),
            shortcut("command/dock_5", "Fifth App in the Dock"),
            shortcut("command/dock_6", "Sixth App in the Dock"),
            shortcut("command/dock_7", "Seventh App in the Dock"),
            shortcut("command/dock_8", "Eighth App in the Dock"),
            shortcut("command/dock_9", "Ninth App in the Dock"),
        ],
    ),
    (
        "Windows",
        &[
            shortcut("switcher/next_view", "Next App or Window"),
            shortcut("switcher/prev_view", "Previous App or Window"),
            shortcut("scale/toggle", "Show All Windows"),
            shortcut("grid/slot_l", "Left Half"),
            shortcut("grid/slot_r", "Right Half"),
            shortcut("grid/slot_c", "Maximize"),
            shortcut("grid/restore", "Restore Size"),
        ],
    ),
    (
        "Workspaces",
        &[
            shortcut("expo/toggle", "Show All Workspaces"),
            shortcut("vswitch/binding_left", "Go Left"),
            shortcut("vswitch/binding_right", "Go Right"),
            shortcut("vswitch/binding_up", "Go Up"),
            shortcut("vswitch/binding_down", "Go Down"),
            shortcut("vswitch/with_win_left", "Take the Window Left"),
            shortcut("vswitch/with_win_right", "Take the Window Right"),
            shortcut("vswitch/with_win_up", "Take the Window Up"),
            shortcut("vswitch/with_win_down", "Take the Window Down"),
        ],
    ),
    (
        "Screen Capture",
        &[
            shortcut("command/capture", "Open Screen Capture"),
            shortcut("command/capture_area", "Capture an Area"),
            shortcut("command/capture_screen", "Capture the Whole Screen"),
            shortcut("command/capture_stop", "Stop Recording"),
        ],
    ),
    (
        "System",
        &[
            shortcut("command/command_center", "Open the Command Center"),
            shortcut("command/notifications", "Open Notifications"),
            shortcut("command/layout", "Next Keyboard Layout"),
            fixed(LOCK, "Lock the Screen"),
            fixed(EXIT, "Leave the Session"),
        ],
    ),
];

pub fn all() -> impl Iterator<Item = &'static Shortcut> {
    GROUPS.iter().flat_map(|(_, shortcuts)| shortcuts.iter())
}

/// Wayfire's names for them, in the order they're shown.
const MODIFIERS: [&str; 4] = ["<ctrl>", "<alt>", "<shift>", "<super>"];

/// A key and what is held with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    /// As in `MODIFIERS`.
    held: [bool; 4],
    /// "KEY_W"
    pub key: String,
}

impl Keys {
    pub fn parse(text: &str) -> Option<Keys> {
        let mut held = [false; 4];
        let text = text.replace('<', " <").replace('>', "> ");
        let mut words: Vec<&str> = text.split_whitespace().collect();
        let key = words.pop()?;
        for word in words {
            held[MODIFIERS.iter().position(|modifier| *modifier == word)?] = true;
        }
        let name = key.strip_prefix("KEY_")?;
        let known = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
        (!name.is_empty() && name.chars().all(known)).then(|| Keys {
            held,
            key: key.to_owned(),
        })
    }

    pub fn text(&self) -> String {
        let held = MODIFIERS.iter().zip(self.held).filter(|(_, held)| *held);
        let mut words: Vec<&str> = held.map(|(name, _)| *name).collect();
        words.push(&self.key);
        words.join(" ")
    }

    /// The names of what is held, as on the keyboard, in the order they're
    /// said there.
    pub fn held(&self, apple: bool) -> Vec<&'static str> {
        let names = match apple {
            true => ["Control", "Option", "Shift", "Cmd"],
            false => ["Ctrl", "Alt", "Shift", "Super"],
        };
        let order = if apple { [0, 1, 2, 3] } else { [3, 0, 1, 2] };
        let held = order.iter().filter(|at| self.held[**at]);
        held.map(|at| names[*at]).collect()
    }

    fn function_key(&self) -> Option<u32> {
        self.key.strip_prefix("KEY_F")?.parse().ok()
    }

    /// Whether it can be a shortcut. If not, why.
    pub fn check(&self, option: &str, taken: &[(&str, Keys)]) -> Result<(), &'static str> {
        let [ctrl, alt, _, logo] = self.held;
        if taken.iter().any(|(_, keys)| keys == self) {
            return Err("This one locks the screen or leaves the session, and can't be changed.");
        }
        if HARDWARE.contains(&self.key.as_str()) {
            return Err("This key keeps what it does.");
        }
        if ctrl && alt && self.function_key().is_some_and(|key| key <= 12) {
            return Err("This one switches to a text console, and can't be changed.");
        }
        // It works while its modifier is held.
        if option.starts_with("switcher/") && !(ctrl || alt || logo) {
            return Err("Switching windows needs a key that is held.");
        }
        let alone = self.function_key().is_some() || ALONE.contains(&self.key.as_str());
        if !(ctrl || alt || logo || alone) {
            return Err("Apps need this key. Hold a key such as Ctrl or Alt with it.");
        }
        Ok(())
    }
}

/// Volume, brightness, media and power keys. Also in the `lux-shortcuts` plugin
/// (compositor/plugins), which leaves them alone.
const HARDWARE: &[&str] = &[
    "KEY_MUTE",
    "KEY_VOLUMEDOWN",
    "KEY_VOLUMEUP",
    "KEY_MICMUTE",
    "KEY_BRIGHTNESSDOWN",
    "KEY_BRIGHTNESSUP",
    "KEY_KBDILLUMTOGGLE",
    "KEY_KBDILLUMDOWN",
    "KEY_KBDILLUMUP",
    "KEY_PLAYPAUSE",
    "KEY_PLAY",
    "KEY_PAUSECD",
    "KEY_PLAYCD",
    "KEY_STOPCD",
    "KEY_NEXTSONG",
    "KEY_PREVIOUSSONG",
    "KEY_FASTFORWARD",
    "KEY_REWIND",
    "KEY_POWER",
    "KEY_POWER2",
    "KEY_SLEEP",
    "KEY_SUSPEND",
    "KEY_WAKEUP",
    "KEY_RFKILL",
];

/// Special keys no app types with.
const ALONE: &[&str] = &[
    "KEY_SCALE",
    "KEY_ALL_APPLICATIONS",
    "KEY_SYSRQ",
    "KEY_PRINT",
    "KEY_SELECTIVE_SCREENSHOT",
    "KEY_CALC",
    "KEY_MAIL",
    "KEY_WWW",
    "KEY_HOMEPAGE",
    "KEY_SEARCH",
    "KEY_FILE",
    "KEY_COMPUTER",
    "KEY_CONFIG",
    "KEY_MEDIA",
    "KEY_PROG1",
    "KEY_PROG2",
    "KEY_PROG3",
    "KEY_PROG4",
];

/// Several can do the same: "<super> KEY_LEFT | <super> KEY_KP4". What isn't a
/// key, such as a gesture, is left out.
pub fn parse(value: &str) -> Vec<Keys> {
    value.split('|').filter_map(Keys::parse).collect()
}

/// As Wayfire wants it.
pub fn text(keys: &[Keys]) -> String {
    match keys {
        [] => "none".into(),
        _ => keys.iter().map(Keys::text).collect::<Vec<_>>().join(" | "),
    }
}

/// What holds without `shortcuts.ini`: the lines of the `wayfire.ini` in use.
pub struct Original {
    lines: BTreeMap<String, String>,
}

impl Original {
    /// None if there's no Wayfire, or its file can't be read.
    pub fn load() -> Option<Original> {
        let path = std::env::var_os("WAYFIRE_CONFIG_FILE")?;
        Some(Original::read(&std::fs::read_to_string(path).ok()?))
    }

    fn read(text: &str) -> Original {
        let mut lines = BTreeMap::new();
        let mut section = "";
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim();
            } else if let Some((name, value)) = line.split_once('=') {
                let name = name.trim();
                let name = match section {
                    "command" => ["", "always_", "repeatable_", "release_"]
                        .iter()
                        .find_map(|kind| name.strip_prefix(kind)?.strip_prefix("binding_")),
                    _ => Some(name),
                };
                if let Some(name) = name {
                    lines.insert(format!("{section}/{name}"), value.trim().to_owned());
                }
            }
        }
        Original { lines }
    }

    /// None if the file doesn't say, and Wayfire's default holds.
    pub fn get(&self, option: &str) -> Option<&str> {
        self.lines.get(option).map(String::as_str)
    }
}

/// Every shortcut's keys, by its option.
pub type All = BTreeMap<&'static str, Vec<Keys>>;

/// Those of the fixed ones, which nothing else can have.
pub fn taken(original: &All) -> Vec<(&'static str, Keys)> {
    let keys = |option: &'static str| {
        let keys = original.get(option).cloned().unwrap_or_default();
        keys.into_iter().map(move |keys| (option, keys))
    };
    all()
        .filter(|shortcut| shortcut.fixed)
        .flat_map(|shortcut| keys(shortcut.option))
        .collect()
}

/// What holds without `shortcuts.ini`: `wayfire.ini`'s, or Wayfire's own, and without
/// macOS's shortcuts the keys from before those.
pub fn original() -> io::Result<All> {
    let file = Original::load().ok_or_else(|| io::Error::other("no wayfire.ini to read"))?;
    let mut original = All::new();
    for shortcut in all() {
        let keys = match file.get(shortcut.option) {
            Some(value) => parse(value),
            // One that isn't in the user's own wayfire.ini doesn't exist.
            None if shortcut.option.starts_with("command/") => continue,
            None => parse(&wayfire::option(shortcut.option)?.1),
        };
        original.insert(shortcut.option, keys);
    }
    if !keyboard_config::mac_shortcuts() {
        without_mac(&mut original);
    }
    Ok(original)
}

/// Other keys, in the user's own `wayfire.ini`, stay.
fn without_mac(original: &mut All) {
    for (option, mac, other) in WITHOUT_MAC {
        if let Some(keys) = original.get_mut(option)
            && *keys == parse(mac)
        {
            *keys = parse(other);
        }
    }
}

/// The changed ones over the original ones. Lines with an unknown name, a fixed
/// shortcut or keys that can't be one count for nothing.
pub fn apply(original: &All, changed: &BTreeMap<String, String>) -> All {
    let taken = taken(original);
    let mut result = original.clone();
    for shortcut in all().filter(|shortcut| !shortcut.fixed) {
        let Some(value) = changed.get(shortcut.option) else {
            continue;
        };
        let keys = parse(value);
        let none = matches!(value.trim(), "" | "none");
        let fine = |keys: &Keys| keys.check(shortcut.option, &taken).is_ok();
        // Wayfire's switcher takes only one.
        let several = shortcut.option.starts_with("switcher/") && keys.len() > 1;
        // Not in this wayfire.ini.
        let missing = !original.contains_key(shortcut.option);
        if missing || several {
            continue;
        }
        if none || (!keys.is_empty() && keys.iter().all(fine)) {
            result.insert(shortcut.option, keys);
        }
    }
    result
}

/// Have Wayfire use what `shortcuts.ini` says now.
///
/// Wayfire locks options set over its IPC for good, so one that is back to the
/// original is set again too. Only what differs is sent: without changed
/// shortcuts nothing is, and `wayfire.ini` stays in charge.
pub fn send() -> io::Result<()> {
    let original = original()?;
    let mut wanted = apply(&original, &changed());
    let refused = send_these(&wanted)?;
    if refused.is_empty() {
        return Ok(());
    }
    for option in &refused {
        eprintln!("lux: shortcuts: Wayfire doesn't know the keys for {option}");
        wanted.insert(option, original[option].clone());
    }
    send_these(&wanted).map(|_| ())
}

/// The options Wayfire has other keys for afterwards: it takes a key it doesn't
/// know without a word, and then has none.
fn send_these(wanted: &All) -> io::Result<Vec<&'static str>> {
    let mut refused = Vec::new();
    for kind in wayfire::COMMANDS {
        let mut commands = wayfire::commands(kind)?;
        if replace(&mut commands, wanted) {
            wayfire::set_commands(kind, &commands)?;
            for [name, _, keys] in wayfire::commands(kind)? {
                let mut options = wanted.iter();
                let option = options.find(|(o, _)| o.strip_prefix("command/") == Some(&name));
                if let Some((option, wanted)) = option
                    && parse(&keys) != *wanted
                {
                    refused.push(*option);
                }
            }
        }
    }
    for shortcut in all().filter(|shortcut| !shortcut.fixed) {
        let option = shortcut.option;
        let Some(keys) = wanted
            .get(option)
            .filter(|_| !option.starts_with("command/"))
        else {
            continue;
        };
        if parse(&wayfire::option(option)?.0) != *keys {
            let set = wayfire::set_options(&[(option, &text(keys))]);
            if set.is_err() || parse(&wayfire::option(option)?.0) != *keys {
                refused.push(option);
            }
        }
    }
    Ok(refused)
}

/// Put the keys in these commands. Only the keys: the commands, and those of
/// the user's own, stay as Wayfire has them. Whether anything changed.
fn replace(commands: &mut [wayfire::Command], wanted: &All) -> bool {
    let mut changed = false;
    for [name, _, value] in commands {
        let mut options = wanted.iter();
        let found = options.find(|(o, _)| o.strip_prefix("command/") == Some(name.as_str()));
        if let Some((option, keys)) = found
            && *option != EXIT
            // There's always a way to lock.
            && !(*option == LOCK && keys.is_empty())
            && parse(value) != *keys
        {
            *value = text(keys);
            changed = true;
        }
    }
    changed
}

/// The other shortcut that has these keys.
pub fn holder(shortcuts: &All, option: &str, keys: &Keys) -> Option<&'static Shortcut> {
    all().find(|other| {
        other.option != option
            && shortcuts
                .get(other.option)
                .is_some_and(|all| all.contains(keys))
    })
}

pub fn path() -> PathBuf {
    ini::path(FILE)
}

/// The lines of `shortcuts.ini`.
pub fn changed() -> BTreeMap<String, String> {
    let file = glib::KeyFile::new();
    if let Err(err) = file.load_from_file(path(), glib::KeyFileFlags::NONE) {
        if !err.matches(glib::FileError::Noent) {
            eprintln!("{}: {err}", path().display());
        }
        return BTreeMap::new();
    }
    let Ok(names) = file.keys(GROUP) else {
        return BTreeMap::new();
    };
    names
        .iter()
        .filter_map(|name| Some((name.to_string(), file.value(GROUP, name).ok()?.into())))
        .collect()
}

/// Write shortcuts. What is as in `original` needs no line.
pub fn save(original: &All, new: &[(&str, Vec<Keys>)]) -> Result<(), String> {
    ini::edit(&path(), |file| {
        for (option, keys) in new {
            if original.get(option) == Some(keys) {
                let _ = file.remove_key(GROUP, option);
            } else {
                let value = if keys.is_empty() { "" } else { &text(keys) };
                file.set_value(GROUP, option, value);
            }
        }
    })
}

/// All as in the beginning.
pub fn reset() -> Result<(), String> {
    ini::edit(&path(), |file| {
        let _ = file.remove_group(GROUP);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Keys {
        Keys::parse(text).unwrap()
    }

    fn original() -> All {
        let file = Original::read(
            "[command]\n# Mine\nbinding_launcher = <super> KEY_SPACE # the launcher\n\
             command_launcher = vicinae toggle\nalways_binding_lock = <super> KEY_L\n\
             [expo]\ntoggle=<super>KEY_E\n",
        );
        assert_eq!(file.get("command/launcher"), Some("<super> KEY_SPACE"));
        assert_eq!(file.get("scale/toggle"), None);
        let mut all = All::new();
        for option in ["command/launcher", LOCK, "expo/toggle"] {
            all.insert(option, parse(file.get(option).unwrap()));
        }
        all.insert(EXIT, parse("<ctrl> <alt> KEY_BACKSPACE"));
        all
    }

    fn changed(option: &str, value: &str) -> All {
        let lines = BTreeMap::from([(option.to_owned(), value.to_owned())]);
        apply(&original(), &lines)
    }

    #[test]
    fn keys_without_macs() {
        let session = Original::read(include_str!("../../session/wayfire.ini"));
        let mut all = All::new();
        for (option, mac, _) in WITHOUT_MAC {
            assert_eq!(session.get(option).map(parse), Some(parse(mac)), "{option}");
            all.insert(option, parse(mac));
        }
        all.insert("scale/toggle", parse("KEY_F9"));
        without_mac(&mut all);
        assert_eq!(all[LOCK], parse("<super> KEY_L"));
        assert_eq!(all["scale/toggle"], parse("KEY_F9"));
    }

    #[test]
    fn no_two_with_the_same_keys() {
        let session = Original::read(include_str!("../../session/wayfire.ini"));
        let mut all = All::new();
        for shortcut in super::all() {
            let keys = session.get(shortcut.option).map(parse);
            all.insert(shortcut.option, keys.unwrap_or_default());
        }
        for mac in [true, false] {
            if !mac {
                without_mac(&mut all);
            }
            for (option, keys) in &all {
                for keys in keys {
                    let other = holder(&all, option, keys).map(|other| other.option);
                    assert_eq!(other, None, "{option}");
                }
            }
        }
    }

    #[test]
    fn reads_and_writes_keys() {
        assert_eq!(keys("<shift><super>KEY_5").text(), "<shift> <super> KEY_5");
        assert_eq!(keys("<super> <shift> KEY_5").held(true), ["Shift", "Cmd"]);
        assert_eq!(
            keys("<super> <shift> KEY_5").held(false),
            ["Super", "Shift"]
        );
        for bad in [
            "",
            "<super>",
            "<hyper> KEY_A",
            "KEY_",
            "BTN_LEFT",
            "KEY_A; rm",
        ] {
            assert_eq!(Keys::parse(bad), None, "{bad}");
        }
        assert_eq!(parse("<super> KEY_LEFT | swipe up 3 | KEY_F5").len(), 2);
        assert_eq!(text(&[]), "none");
    }

    #[test]
    fn needs_a_modifier() {
        let taken = taken(&original());
        let check = |text: &str| keys(text).check("expo/toggle", &taken);
        for good in [
            "<super> KEY_W",
            "<alt> KEY_TAB",
            "KEY_F9",
            "KEY_SYSRQ",
            "<shift> KEY_F1",
        ] {
            assert!(check(good).is_ok(), "{good}");
        }
        for bad in [
            "KEY_W",
            "<shift> KEY_W",
            "KEY_ENTER",
            "KEY_ESC",
            "KEY_TAB",
            "<super> KEY_L",
            "<ctrl> <alt> KEY_BACKSPACE",
            "<ctrl> <alt> KEY_F3",
            "KEY_VOLUMEUP",
            "<super> KEY_POWER",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert!(keys("KEY_F9").check("switcher/next_view", &taken).is_err());
    }

    #[test]
    fn only_known_and_safe_lines_count() {
        let new = changed("expo/toggle", "<super> KEY_W");
        assert_eq!(new["expo/toggle"], [keys("<super> KEY_W")]);
        assert_eq!(changed("expo/toggle", "")["expo/toggle"], []);
        for (option, value) in [
            ("expo/toggle", "<super> KEY_L"),
            ("expo/toggle", "KEY_A | <super> KEY_W"),
            ("expo/toggle", "nonsense"),
            (LOCK, ""),
            (EXIT, "<super> KEY_Q"),
            ("command/evil", "<super> KEY_X"),
            ("core/plugins", "none"),
        ] {
            assert_eq!(changed(option, value), original(), "{option} = {value}");
        }
    }

    #[test]
    fn finds_who_has_the_keys() {
        let all = original();
        let found = |option, text| holder(&all, option, &keys(text)).map(|other| other.option);
        assert_eq!(
            found("command/terminal", "<super> KEY_E"),
            Some("expo/toggle")
        );
        assert_eq!(found("expo/toggle", "<super> KEY_E"), None);
        assert_eq!(found("expo/toggle", "<super> KEY_Q"), None);
    }

    #[test]
    fn only_keys_are_replaced() {
        let command = |name: &str, keys: &str| [name.into(), format!("run {name}"), keys.into()];
        let mut commands = [
            command("launcher", "<super> KEY_SPACE"),
            command("mine", "<super> KEY_M"),
            command("lock", "<super> KEY_L"),
        ];
        let wanted =
            |keys: &str| All::from([("command/launcher", parse(keys)), (LOCK, Vec::new())]);
        assert!(!replace(&mut commands, &wanted("<super>KEY_SPACE")));
        assert!(replace(&mut commands, &wanted("<super> KEY_D")));
        assert_eq!(commands[0], command("launcher", "<super> KEY_D"));
        assert!(replace(&mut commands, &wanted("")));
        assert_eq!(commands[0], command("launcher", "none"));
        assert_eq!(commands[1], command("mine", "<super> KEY_M"));
        assert_eq!(commands[2], command("lock", "<super> KEY_L"));
    }
}
