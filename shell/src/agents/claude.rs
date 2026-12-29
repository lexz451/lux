//! Claude Code's sessions. It keeps a file for each one that is open, `sessions/PID.json`
//! in its settings folder, with its name, its folder and whether it's busy. Nothing says
//! what is in there, so it may change: what doesn't look as expected is left out.

use std::io::Read;
use std::path::{Path, PathBuf};

use gtk::glib;
use lux_shell::agents::{Doing, Session};
use serde_json::Value;

use crate::process;

/// The folder's name.
pub const SESSIONS: &str = "sessions";
/// For tests: folders in place of the user's, with colons between them.
const FOLDERS: &str = "LUX_AGENTS_FOLDERS";
/// They're below one kilobyte.
const LARGEST: u64 = 64 * 1024;
const LONGEST_NAME: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub session: Session,
    /// When its process started (`process::started`).
    started: String,
}

impl Entry {
    pub fn pid(&self) -> u32 {
        self.session.pid
    }

    /// A crash leaves the file behind, and the number may be another process's by now.
    pub fn runs(&self) -> bool {
        process::started(self.pid()).as_ref() == Some(&self.started)
    }

    pub fn is_of_process(&self, other: &Entry) -> bool {
        self.pid() == other.pid() && self.started == other.started
    }
}

/// Where sessions may be, whether the folders are there or not: Claude Code's own, and
/// those of Orca, which gives each account settings of its own.
pub fn folders() -> Vec<PathBuf> {
    if let Some(folders) = std::env::var_os(FOLDERS) {
        return std::env::split_paths(&folders).collect();
    }
    let mut folders = vec![glib::home_dir().join(".claude").join(SESSIONS)];
    for parent in parents() {
        let accounts = std::fs::read_dir(parent).into_iter().flatten().flatten();
        let accounts = accounts.filter(|entry| entry.path().is_dir());
        folders.extend(accounts.map(|entry| entry.path().join("home").join(SESSIONS)));
    }
    folders
}

/// Folders in which more of them may appear.
pub fn parents() -> Vec<PathBuf> {
    if std::env::var_os(FOLDERS).is_some() {
        return Vec::new();
    }
    vec![glib::home_dir().join(".config/orca/claude-profiles")]
}

pub fn files(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let paths = entries.map(|entry| entry.path());
    paths
        .filter(|path| path.extension().is_some_and(|end| end == "json"))
        .collect()
}

pub fn read(file: &Path) -> Option<Entry> {
    // Anything else, such as a pipe, could hold this up.
    if !std::fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = std::fs::File::open(file).ok()?;
    file.take(LARGEST).read_to_string(&mut text).ok()?;
    parse(&text)
}

fn parse(text: &str) -> Option<Entry> {
    let file: Value = serde_json::from_str(text).ok()?;
    // Those in the background have no terminal to go to.
    if file["kind"] != "interactive" {
        return None;
    }
    let doing = match file["status"].as_str()? {
        "busy" => Doing::Working,
        "waiting" => Doing::Waiting,
        "idle" => Doing::Idle,
        // Rather not there than wrong.
        _ => return None,
    };
    let project = Path::new(file["cwd"].as_str()?).file_name();
    let project = short(&project.unwrap_or_default().to_string_lossy());
    let name = short(file["name"].as_str().unwrap_or_default());
    let name = if name.is_empty() {
        "New session".into()
    } else {
        name
    };
    let pid = u32::try_from(file["pid"].as_u64()?).ok()?;
    let since = file["statusUpdatedAt"].as_i64()? / 1000;
    Some(Entry {
        session: Session::new(pid, name, project, doing, since),
        started: file["procStart"].as_str()?.to_owned(),
    })
}

/// On one line, and not longer than anyone reads.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown = line.chars().filter(|c| !c.is_control());
    shown.take(LONGEST_NAME).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file() -> Value {
        json!({"pid": 4711, "sessionId": "x", "cwd": "/home/someone/lux", "procStart": "98765",
            "kind": "interactive", "name": "Fix the\n dock", "status": "busy",
            "statusUpdatedAt": 1798583841399_i64})
    }

    fn with(key: &str, value: Value) -> Option<Entry> {
        let mut file = file();
        file[key] = value;
        parse(&file.to_string())
    }

    #[test]
    fn reads_a_session() {
        let entry = parse(&file().to_string()).unwrap();
        let session = Session::new(
            4711,
            "Fix the dock".into(),
            "lux".into(),
            Doing::Working,
            1798583841,
        );
        assert_eq!(entry.session, session);
        assert_eq!(entry.started, "98765");
        let doing = |status| with("status", json!(status)).map(|entry| entry.session.doing());
        assert_eq!(doing("idle"), Some(Doing::Idle));
        assert_eq!(doing("waiting"), Some(Doing::Waiting));
        assert_eq!(
            with("name", Value::Null).unwrap().session.name,
            "New session"
        );
        let long = with("name", json!("ä".repeat(500))).unwrap().session.name;
        assert_eq!(long.chars().count(), LONGEST_NAME);
        assert_eq!(with("cwd", json!("/")).unwrap().session.project, "");
    }

    #[test]
    fn leaves_out_what_it_does_not_know() {
        for (key, value) in [
            ("status", json!("dreaming")),
            ("status", Value::Null),
            ("kind", json!("bg")),
            ("pid", json!(-1)),
            ("pid", json!("4711")),
            ("procStart", json!(98765)),
            ("statusUpdatedAt", json!("now")),
            ("cwd", json!(["/"])),
        ] {
            assert_eq!(with(key, value), None, "{key}");
        }
        for text in ["", "{", "[]", "7", "{\"pid\": 1"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_number_used_again_is_not_the_session() {
        let own = std::process::id();
        let running = with("pid", json!(own)).unwrap();
        assert!(!running.runs());
        let mut same = file();
        same["pid"] = json!(own);
        same["procStart"] = json!(process::started(own).unwrap());
        let same = parse(&same.to_string()).unwrap();
        assert!(same.runs() && !same.is_of_process(&running));
    }
}
