//! The copy of a user's wallpaper for the login screen, which can't read
//! anyone's home. lux-shell leaves it in a folder that only the image has
//! (image/files/usr/lib/tmpfiles.d/lux.conf): everyone may put files there, but
//! not list it, and what is put there gets the group `greetd`. So the other
//! users can't open it.

use std::fs::{File, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use gtk::glib;

const FOLDER: &str = "/var/lib/lux/login";
/// Larger copies are neither left nor read. Those of a 5K photo have up to 10 MB.
pub const LARGEST: u64 = 32 << 20;

/// Put this user's copy there, or with None take it away. Only in a real
/// session, and without the folder it does nothing.
pub fn leave(picture: Option<&Path>) {
    let folder = Path::new(FOLDER);
    let user = glib::user_name();
    if !crate::real_session() || !folder.is_dir() {
        return;
    }
    let left = match user.to_str().and_then(|user| file(folder, user)) {
        Some(copy) => put(picture, &copy),
        None => return,
    };
    if let Err(err) = left {
        eprintln!("lux-shell: wallpaper: for the login screen: {err}");
    }
}

fn put(picture: Option<&Path>, copy: &Path) -> io::Result<()> {
    let small = picture.filter(|it| it.metadata().is_ok_and(|it| it.len() <= LARGEST));
    let Some(picture) = small else {
        return remove(copy);
    };
    // Replaced in one step: the login screen may read it meanwhile.
    let new = copy.with_added_extension("new");
    let write = || {
        remove(&new)?;
        // A new file, never one that someone else put there.
        let mut options = OpenOptions::new();
        let options = options.write(true).create_new(true).mode(0o600);
        let mut to = options.open(&new)?;
        io::copy(&mut File::open(picture)?, &mut to)?;
        to.set_permissions(Permissions::from_mode(0o640))?;
        std::fs::rename(&new, copy)
    };
    let done = write();
    if done.is_err() {
        let _ = remove(&new);
        // Better none than the one from before.
        let _ = remove(copy);
    }
    done
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// For the login screen: where this user's copy is.
pub fn path(user: &str) -> Option<PathBuf> {
    file(Path::new(FOLDER), user)
}

fn file(folder: &Path, user: &str) -> Option<PathBuf> {
    let plain = !user.is_empty() && !user.starts_with('.') && !user.contains(['/', '\0']);
    plain.then(|| folder.join(format!("{user}.jpg")))
}

/// Open a copy, if it's an ordinary file that belongs to this user: anyone may
/// put one there under any name. It may wait for the disk.
pub fn open(path: &Path, uid: u32) -> io::Result<File> {
    let refuse = |why: &str| Err(io::Error::other(why));
    // Not a link, which could lead to a file only the login screen may read, and
    // without waiting for the other end of a pipe. What it is, only the opened
    // file says: the name may stand for another one by then.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let opened = file.metadata()?;
    if !opened.is_file() {
        return refuse("not a file");
    }
    if opened.uid() != uid {
        return refuse("another user's");
    }
    if opened.len() > LARGEST {
        return refuse("too large");
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_replaces_and_removes() {
        let folder = std::env::temp_dir().join(format!("lux-login-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (one, copy) = (folder.join("one"), file(&folder, "ada").unwrap());
        std::fs::write(&one, "1").unwrap();
        put(Some(&one), &copy).unwrap();
        std::fs::write(&one, "2").unwrap();
        put(Some(&one), &copy).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"2");
        assert_eq!(copy.metadata().unwrap().mode() & 0o777, 0o640);

        let uid = copy.metadata().unwrap().uid();
        assert!(open(&copy, uid).is_ok());
        assert!(open(&copy, uid + 1).is_err());
        assert!(open(&folder, uid).is_err());
        let link = folder.join("link.jpg");
        std::os::unix::fs::symlink(&copy, &link).unwrap();
        assert!(open(&link, uid).is_err());
        // Without waiting for someone to write to it.
        let pipe = folder.join("pipe.jpg");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert_eq!(open(&pipe, uid).unwrap_err().to_string(), "not a file");

        // One that's too large leaves none.
        File::create(&one).unwrap().set_len(LARGEST + 1).unwrap();
        put(Some(&one), &copy).unwrap();
        assert!(!copy.exists());
        put(None, &copy).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_stay_in_the_folder() {
        assert_eq!(path("ada"), Some(format!("{FOLDER}/ada.jpg").into()));
        for user in ["", "..", ".ada", "a/b", "../ada"] {
            assert_eq!(path(user), None);
        }
    }
}
