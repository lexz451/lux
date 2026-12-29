//! Keeps the theme's folder as it should be: a tile for each icon there is, drawn again
//! only when its icon or the look changed, and none for what is gone.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use lux_shell::{icons, palette};

use crate::picture::MOST_BYTES;

/// As in theme/icons/index.theme. The child writes one picture for each, in this order.
pub const SIZES: [u32; 3] = [16, 64, 256];
const INDEX: &str = include_str!("../../../theme/icons/index.theme");
/// Its first line: only a folder with it is ours to change.
const MARK: &str = "# Made by lux-tiles.";
/// How many are drawn at once: quick, without taking the whole computer at login.
const AT_ONCE: usize = 4;

/// What the tiles in the folder were made from: for each name the hash of its icon, and
/// whether there is a tile. A file that gives none isn't tried again until it changes.
type Made = BTreeMap<String, (u64, bool)>;

fn read_made(folder: &Path) -> Made {
    let text = fs::read_to_string(folder.join(icons::SOURCES)).unwrap_or_default();
    let line = |line: &str| {
        let mut parts = line.split(' ');
        let hash = u64::from_str_radix(parts.next()?, 16).ok()?;
        let there = parts.next()? == "tile";
        Some((parts.collect::<Vec<_>>().join(" "), (hash, there)))
    };
    text.lines().filter_map(line).collect()
}

fn write_made(made: &Made) -> String {
    let line = |(name, (hash, there)): (&String, &(u64, bool))| {
        let what = if *there { "tile" } else { "none" };
        format!("{hash:016x} {what} {name}\n")
    };
    made.iter().map(line).collect()
}

pub fn index() -> String {
    INDEX
        .replace("@NAME@", icons::TILES)
        .replace("@BASE@", palette::value("icons", "base"))
}

/// Replaced in one step: a program may be reading it.
fn write(file: &Path, data: &[u8]) -> io::Result<()> {
    if fs::read(file).is_ok_and(|old| old == data) {
        return Ok(());
    }
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    fs::write(&new, data)?;
    fs::rename(&new, file)
}

fn ours(folder: &Path) -> bool {
    fs::read_to_string(folder.join("index.theme")).is_ok_and(|text| text.starts_with(MARK))
}

fn other(folder: &Path) -> io::Error {
    let text = format!("{} is another theme: left alone", folder.display());
    io::Error::new(io::ErrorKind::AlreadyExists, text)
}

/// For when the palette names another theme.
pub fn remove(folder: &Path) -> io::Result<()> {
    if !folder.exists() {
        return Ok(());
    }
    if !ours(folder) {
        return Err(other(folder));
    }
    fs::remove_dir_all(folder)
}

fn file(folder: &Path, size: u32, name: &str) -> PathBuf {
    folder.join(format!("{size}x{size}/apps/{name}.png"))
}

/// What a drawing program made of an icon: a picture for each size, or none.
pub type Drawn = Option<[Vec<u8>; 3]>;

/// Bring the folder up to date. `draw` fails only when it couldn't be tried at all.
/// Returns how many were drawn.
pub fn update(
    folder: &Path,
    wanted: &BTreeMap<String, PathBuf>,
    look: &str,
    draw: impl Fn(&[u8]) -> io::Result<Drawn> + Sync,
) -> io::Result<usize> {
    let empty = fs::read_dir(folder).map_or(true, |mut files| files.next().is_none());
    if !empty && !ours(folder) {
        return Err(other(folder));
    }
    fs::create_dir_all(folder)?;
    // First, for the other icons: they are there before the first tile is.
    write(&folder.join("index.theme"), index().as_bytes())?;
    for size in SIZES {
        fs::create_dir_all(folder.join(format!("{size}x{size}/apps")))?;
    }
    // One at a time. Released when it's closed.
    let lock = fs::File::open(folder)?;
    lock.lock()?;

    let before = read_made(folder);
    let made = Mutex::new(Made::new());
    let count = Mutex::new(0);
    let jobs = Mutex::new(wanted.iter());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some((name, icon)) = { jobs.lock().unwrap().next() } {
                    let Some(data) = read_icon(icon) else {
                        continue;
                    };
                    let hash = icons::hash(&data) ^ icons::hash(look.as_bytes());
                    let there = |size: &u32| file(folder, *size, name).is_file();
                    let same = before
                        .get(name)
                        .filter(|(old, tile)| *old == hash && (!tile || SIZES.iter().all(there)));
                    let tile = if let Some((_, tile)) = same {
                        *tile
                    } else {
                        *count.lock().unwrap() += 1;
                        match draw(&data).and_then(|drawn| save(folder, name, drawn)) {
                            Ok(tile) => tile,
                            Err(err) => {
                                eprintln!("the tile of {name}: {err}");
                                continue;
                            }
                        }
                    };
                    made.lock().unwrap().insert(name.clone(), (hash, tile));
                }
            });
        }
    });
    let made = made.into_inner().unwrap_or_default();

    for size in SIZES {
        for entry in fs::read_dir(folder.join(format!("{size}x{size}/apps")))?.flatten() {
            let name = entry.file_name();
            let name = name.to_str().and_then(|name| name.strip_suffix(".png"));
            if !name.is_some_and(|name| made.get(name).is_some_and(|(_, tile)| *tile)) {
                fs::remove_file(entry.path())?;
            }
        }
    }
    // Last: programs look for the new tiles when this changes (icons::follow). It also
    // makes the folder itself newer, which is where GTK looks.
    write(&folder.join(icons::SOURCES), write_made(&made).as_bytes())?;
    Ok(count.into_inner().unwrap_or_default())
}

/// None for what isn't a file of an icon's size: a pipe would never end.
fn read_icon(path: &Path) -> Option<Vec<u8>> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(MOST_BYTES + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= MOST_BYTES).then_some(data)
}

fn save(folder: &Path, name: &str, drawn: Drawn) -> io::Result<bool> {
    let Some(pictures) = drawn else {
        return Ok(false);
    };
    for (size, picture) in SIZES.iter().zip(&pictures) {
        write(&file(folder, *size, name), picture)?;
    }
    Ok(true)
}

/// Draw in a process of its own: this program again, as `lux-tiles draw`.
pub fn draw_apart(program: &Path, data: &[u8]) -> io::Result<Drawn> {
    let mut child = Command::new(program)
        .arg("draw")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // It reads everything before it writes. When it ended early, this fails: no tile.
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut to| to.write_all(data).is_ok());
    let mut answer = Vec::new();
    if let Some(from) = child.stdout.take() {
        from.take(MOST_BYTES).read_to_end(&mut answer)?;
    }
    let ended = child.wait()?;
    Ok(if sent && ended.success() {
        unpack(&answer)
    } else {
        None
    })
}

/// Each picture after its length.
pub fn pack(pictures: &[Vec<u8>]) -> Vec<u8> {
    let part = |picture: &Vec<u8>| {
        let mut part = (picture.len() as u32).to_le_bytes().to_vec();
        part.extend(picture);
        part
    };
    pictures.iter().flat_map(part).collect()
}

fn unpack(mut data: &[u8]) -> Drawn {
    let mut pictures: [Vec<u8>; 3] = Default::default();
    for picture in &mut pictures {
        let (length, rest) = data.split_first_chunk::<4>()?;
        let (one, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        *picture = one.to_vec();
        data = rest;
    }
    data.is_empty().then_some(pictures)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lux-tiles-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn draws_only_what_changed() {
        let base = temporary("update");
        let folder = base.join("icons/Tiles");
        let icon = |name: &str, text: &str| {
            fs::write(base.join(name), text).unwrap();
            (name.to_owned(), base.join(name))
        };
        let mut wanted: BTreeMap<_, _> = [
            icon("a", "1"),
            icon("b", "2"),
            icon("bad", "x"),
            icon("two words", "3"),
        ]
        .into();
        wanted.insert("gone".into(), base.join("nothing"));
        let tries = AtomicUsize::new(0);
        let draw = |data: &[u8]| {
            tries.fetch_add(1, Ordering::Relaxed);
            Ok((data != b"x").then(|| [data.to_vec(), data.to_vec(), data.to_vec()]))
        };
        let run = |wanted: &_, look| update(&folder, wanted, look, draw).unwrap();
        assert_eq!(run(&wanted, "1"), 4);
        assert_eq!(fs::read(file(&folder, 64, "a")).unwrap(), b"1");
        assert!(!file(&folder, 64, "bad").exists());
        // Nothing to do, also for the bad one, and the file programs watch stays.
        let time = |file: &str| fs::metadata(folder.join(file)).unwrap().modified().unwrap();
        let sources = time(icons::SOURCES);
        assert_eq!(run(&wanted, "1"), 0);
        assert_eq!(time(icons::SOURCES), sources);

        icon("a", "4");
        wanted.remove("b");
        fs::remove_file(file(&folder, 256, "two words")).unwrap();
        assert_eq!(run(&wanted, "1"), 2);
        assert_eq!(fs::read(file(&folder, 16, "a")).unwrap(), b"4");
        assert!(!file(&folder, 16, "b").exists());
        assert!(file(&folder, 256, "two words").exists());
        // Another look: all of them.
        assert_eq!(run(&wanted, "2"), 3);

        remove(&folder).unwrap();
        assert!(!folder.exists());
        remove(&folder).unwrap();
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn leaves_another_theme_alone() {
        let folder = temporary("other");
        fs::write(folder.join("index.theme"), "[Icon Theme]\nName=Tiles\n").unwrap();
        assert!(update(&folder, &BTreeMap::new(), "", |_| Ok(None)).is_err());
        assert!(remove(&folder).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn takes_only_a_whole_answer() {
        let pictures = [vec![1], vec![], vec![2, 3]];
        let data = pack(&pictures);
        assert_eq!(unpack(&data), Some(pictures));
        assert_eq!(unpack(&data[..data.len() - 1]), None);
        assert_eq!(unpack(&[&data[..], &[0]].concat()), None);
        assert_eq!(unpack(&[255; 8]), None);
    }

    #[test]
    fn the_index_is_filled_in() {
        assert!(index().starts_with(MARK) && !index().contains('@'));
        for size in SIZES {
            assert!(index().contains(&format!("\n[{size}x{size}/apps]\n")));
        }
    }
}
