//! What `/proc` tells of a process, and when it ends.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use gtk::glib;

/// Tells once when a process ends, for as long as it's kept.
pub struct Watch {
    source: Option<glib::SourceId>,
    _process: OwnedFd,
}

impl Watch {
    /// None if there is no such process.
    pub fn new(pid: u32, ended: impl FnOnce() + 'static) -> Option<Watch> {
        let pid = libc::pid_t::try_from(pid).ok().filter(|pid| *pid > 0)?;
        // SAFETY: it takes two numbers and gives a new descriptor, or -1.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        let fd = i32::try_from(fd).ok().filter(|fd| *fd >= 0)?;
        // SAFETY: it's open, and nobody else has it.
        let process = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut ended = Some(ended);
        let source = glib_unix::unix_fd_add_local(
            process.as_raw_fd(),
            glib::IOCondition::IN,
            move |_, _| {
                if let Some(ended) = ended.take() {
                    ended();
                }
                // It stays readable: the source goes with the watch.
                glib::ControlFlow::Continue
            },
        );
        Some(Watch {
            source: Some(source),
            _process: process,
        })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

/// When it started, in the kernel's ticks: with the process ID that is one process for
/// good, also when the number is used again.
pub fn started(pid: u32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    field(&stat, 22).map(str::to_owned)
}

pub fn parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    field(&stat, 4)?.parse().ok()
}

/// Counted from 1. The second is the program's name, in which anything can be.
fn field(stat: &str, at: usize) -> Option<&str> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(at.checked_sub(3)?)
}

/// A variable the process was started with.
pub fn variable(pid: u32, name: &str) -> Option<String> {
    let all = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let value = all
        .split(|byte| *byte == 0)
        .find_map(|line| line.strip_prefix(name.as_bytes())?.strip_prefix(b"="))?;
    String::from_utf8(value.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_after_any_name() {
        let stat = "42 (a) b (c) S 7 42 42 0 -1 4194560 1 0 0 0 0 0 0 0 20 0 1 0 98765 0";
        assert_eq!(field(stat, 4), Some("7"));
        assert_eq!(field(stat, 22), Some("98765"));
        assert_eq!(field(stat, 90), None);
        assert_eq!(field("nonsense", 4), None);
    }

    #[test]
    fn knows_a_process() {
        let own = std::process::id();
        assert!(started(own).is_some_and(|ticks| ticks.parse::<u64>().is_ok()));
        assert!(parent(own).is_some());
        assert!(variable(own, "PATH").is_some());
        assert_eq!(variable(own, "PAT"), None);
        assert_eq!(started(0), None);
    }

    #[test]
    fn tells_when_it_ends() {
        let context = glib::MainContext::default();
        let _own = context.acquire().unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let ended = std::rc::Rc::new(std::cell::Cell::new(false));
        let tell = std::rc::Rc::clone(&ended);
        let watch = Watch::new(child.id(), move || tell.set(true)).unwrap();
        assert!(!context.iteration(false) && !ended.get());
        child.kill().unwrap();
        // Until it's waited for it's a zombie, which counts as ended.
        for _ in 0..50 {
            context.iteration(false);
            if ended.get() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(ended.get());
        drop(watch);
        child.wait().unwrap();
        assert!(Watch::new(child.id(), || ()).is_none());
    }
}
