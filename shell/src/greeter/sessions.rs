//! The desktops that can be started: the files in `wayland-sessions`.

use std::path::Path;

use gtk::glib;

const FOLDERS: [&str; 2] = [
    "/usr/local/share/wayland-sessions",
    "/usr/share/wayland-sessions",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// The file's name without `.desktop`.
    pub id: String,
    pub name: String,
    /// For a shell: quoted.
    pub command: String,
    pub env: Vec<String>,
}

/// Lux first, then by name.
pub fn all() -> Vec<Session> {
    in_folders(&FOLDERS.map(Path::new))
}

fn in_folders(folders: &[&Path]) -> Vec<Session> {
    let mut sessions: Vec<Session> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for folder in folders {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = file.path();
            let id = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            // The first folder's wins, also to hide one.
            if path.extension().is_none_or(|it| it != "desktop") || seen.contains(&id) {
                continue;
            }
            seen.push(id.clone());
            let entry = glib::KeyFile::new();
            match entry.load_from_file(&path, glib::KeyFileFlags::NONE) {
                Ok(()) => sessions.extend(read(&id, &entry)),
                Err(err) => eprintln!("lux-greeter: {}: {err}", path.display()),
            }
        }
    }
    sessions.sort_by_key(|session| (session.id != lux_shell::APP_ID, session.name.clone()));
    sessions
}

fn read(id: &str, entry: &glib::KeyFile) -> Option<Session> {
    let text = |key| entry.string(glib::KEY_FILE_DESKTOP_GROUP, key).ok();
    let is = |key| entry.boolean(glib::KEY_FILE_DESKTOP_GROUP, key) == Ok(true);
    if is("Hidden") || is("NoDisplay") {
        return None;
    }
    if text("TryExec").is_some_and(|program| glib::find_program_in_path(&*program).is_none()) {
        return None;
    }
    let name = entry
        .locale_string(glib::KEY_FILE_DESKTOP_GROUP, "Name", None)
        .map_or(id.to_owned(), Into::into);
    let words = glib::shell_parse_argv(&*text("Exec")?).ok()?;
    // %f and the like stand for files, of which there are none.
    let mut command: Vec<String> = words
        .iter()
        .map(|word| word.to_string_lossy())
        .filter(|word| !(word.len() == 2 && word.starts_with('%')))
        .map(|word| glib::shell_quote(&*word).to_string_lossy().into_owned())
        .collect();
    if command.is_empty() {
        return None;
    }
    // What the session prints goes to the journal, not on the text console
    // behind it.
    command.insert(0, "systemd-cat --identifier=lux-login-session --".into());
    let desktops = text("DesktopNames").unwrap_or_default();
    let desktops: Vec<_> = desktops
        .split(';')
        .filter(|name| !name.is_empty())
        .collect();
    let mut env = vec![
        "XDG_SESSION_TYPE=wayland".to_owned(),
        format!("XDG_SESSION_DESKTOP={id}"),
    ];
    if !desktops.is_empty() {
        env.push(format!("XDG_CURRENT_DESKTOP={}", desktops.join(":")));
    }
    Some(Session {
        id: id.to_owned(),
        name,
        command: command.join(" "),
        env,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(lines: &str) -> Option<Session> {
        let entry = glib::KeyFile::new();
        let data = format!("[Desktop Entry]\n{lines}");
        entry
            .load_from_data(&data, glib::KeyFileFlags::NONE)
            .unwrap();
        read("test", &entry)
    }

    #[test]
    fn reads_a_session() {
        let session =
            entry("Name=Lux\nExec=/usr/bin/lux-session --a 'b c' %U\nDesktopNames=Lux;GNOME;\n");
        let session = session.unwrap();
        assert_eq!(session.name, "Lux");
        assert_eq!(
            session.command,
            "systemd-cat --identifier=lux-login-session -- '/usr/bin/lux-session' '--a' 'b c'"
        );
        assert!(
            session
                .env
                .contains(&"XDG_CURRENT_DESKTOP=Lux:GNOME".into())
        );
        assert!(session.env.contains(&"XDG_SESSION_DESKTOP=test".into()));
    }

    #[test]
    fn leaves_out_what_cant_start() {
        assert_eq!(entry("Name=A\nExec=a\nHidden=true\n"), None);
        assert_eq!(entry("Name=A\nExec=a\nNoDisplay=true\n"), None);
        assert_eq!(entry("Name=A\nExec=a\nTryExec=/nonexistent\n"), None);
        assert_eq!(entry("Name=A\n"), None);
    }

    #[test]
    fn lux_is_first_and_the_first_folder_wins() {
        let top = std::env::temp_dir().join(format!("lux-sessions-{}", std::process::id()));
        let (local, system) = (top.join("local"), top.join("system"));
        for (folder, id, lines) in [
            (&local, "gnome", "Name=GNOME\nExec=a\nHidden=true\n"),
            (&system, "gnome", "Name=GNOME\nExec=a\n"),
            (&system, "a", "Name=Another\nExec=a\n"),
            (&system, lux_shell::APP_ID, "Name=Lux\nExec=a\n"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
            let file = folder.join(format!("{id}.desktop"));
            std::fs::write(file, format!("[Desktop Entry]\n{lines}")).unwrap();
        }
        let names: Vec<_> = in_folders(&[&local, &system, Path::new("/nonexistent")])
            .into_iter()
            .map(|session| session.name)
            .collect();
        assert_eq!(names, ["Lux", "Another"]);
        std::fs::remove_dir_all(top).unwrap();
    }
}
