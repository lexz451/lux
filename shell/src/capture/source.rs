//! What to share, asked in Vicinae for xdg-desktop-portal-wlr
//! (session/portals/xdg-desktop-portal-wlr.ini): the screens, then the windows,
//! the one used last first. It prints the choice as that program wants it,
//! `Monitor: DP-1` or `Window: <identifier>`, or nothing.
//!
//! Titles come from the programs, so they are only shown: the choice comes back
//! from Vicinae as a number.

use std::io::{self, Write};
use std::process::{Command, Stdio};

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use lux_shell::wayfire::{self, Shareable};

/// A title longer than this is cut.
const LETTERS: usize = 80;

pub fn choose() -> io::Result<()> {
    let sources = wayfire::shareable()?;
    let screens = sources
        .iter()
        .filter(|source| matches!(source, Shareable::Screen(_)))
        .count();
    let list: Vec<String> = sources.iter().map(|source| line(source, screens)).collect();
    let Some(source) = ask(&list)?.and_then(|index| sources.get(index)) else {
        return Ok(());
    };
    match source {
        Shareable::Screen(name) => println!("Monitor: {name}"),
        Shareable::Window { id, .. } => println!("Window: {}", wayfire::capture_identifier(*id)?),
    }
    Ok(())
}

fn ask(list: &[String]) -> io::Result<Option<usize>> {
    let mut vicinae = Command::new("vicinae")
        .args(["dmenu", "--format", "index", "--no-section"])
        .args(["--navigation-title", "Share your screen"])
        .args(["--placeholder", "Choose what to share…"])
        .args(["--no-metadata", "--no-quick-look"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut input) = vicinae.stdin.take() {
        input.write_all(list.join("\n").as_bytes())?;
    }
    let output = vicinae.wait_with_output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().parse().ok())
}

fn line(source: &Shareable, screens: usize) -> String {
    match source {
        Shareable::Screen(_) if screens == 1 => "Entire Screen".into(),
        Shareable::Screen(name) => format!("Screen {name}"),
        Shareable::Window { title, app_id, .. } => {
            let app = DesktopAppInfo::new(&format!("{app_id}.desktop"))
                .map_or(app_id.clone(), |app| app.name().into());
            let (title, app) = (clean(title), clean(&app));
            match (title.is_empty(), app.is_empty()) {
                (true, true) => "Window without a title".into(),
                (true, false) => format!("Window: {app}"),
                (false, true) => format!("Window: {title}"),
                (false, false) if title == app => format!("Window: {title}"),
                (false, false) => format!("Window: {title} — {app}"),
            }
        }
    }
}

/// On one line, and without what would make it look like another one: control
/// characters, and those that turn the direction of the text.
fn clean(text: &str) -> String {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let text: String = text
        .chars()
        .map(|c| if c.is_control() || hidden(c) { ' ' } else { c })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(LETTERS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_stays_on_its_line() {
        assert_eq!(
            clean("a\nMonitor: DP-1\r\t\u{1b}[31m b"),
            "a Monitor: DP-1 [31m b"
        );
        assert_eq!(clean("\u{202e}cod.exe\u{2028}x"), "cod.exe x");
        assert_eq!(clean(&"é".repeat(81)), format!("{}…", "é".repeat(80)));
        assert_eq!(clean(" \n "), "");
    }

    #[test]
    fn names_what_to_share() {
        let window = |title: &str, app_id: &str| Shareable::Window {
            id: 1,
            title: title.into(),
            app_id: app_id.into(),
        };
        let screen = Shareable::Screen("DP-1".into());
        assert_eq!(line(&screen, 1), "Entire Screen");
        assert_eq!(line(&screen, 2), "Screen DP-1");
        assert_eq!(
            line(&window("Mail", "no.such.App"), 1),
            "Window: Mail — no.such.App"
        );
        assert_eq!(line(&window("\n", "no.such.App"), 1), "Window: no.such.App");
        assert_eq!(line(&window("", ""), 1), "Window without a title");
    }
}
