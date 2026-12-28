//! One attempt to unlock, in a process of its own: this program again, as
//! `check-password SERVICE`. PAM's modules are other people's code. One that crashes or
//! ends the process counts as a failed attempt, and one that hangs is ended after a
//! while. Only the words this process says itself after PAM let someone in unlock the
//! screen, never how it ends.
//!
//! It says what PAM says in lines of JSON. The answers go the other way, each up to a
//! zero byte, which no password has.

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::secret::Secret;
use serde_json::{Value, json};

use crate::pam::{self, Outcome, Person};

const CHECK: &str = "check-password";
/// How long PAM may work without a word. A wait for a finger ends by itself after 40
/// seconds (image/files/etc/pam.d/lux-finger-wait).
const LIMIT: Duration = Duration::from_secs(45);
/// For following a check: before any key, which could end it with a refused finger unread
/// and so not counted.
pub const FIRST: glib::Priority = glib::Priority::HIGH;

#[derive(Debug, PartialEq)]
pub enum Said {
    /// It waits for an answer.
    Question {
        secret: bool,
        text: String,
    },
    Message(String),
    End(Outcome),
    /// It crashed or took too long.
    Broken,
}

/// Dropped, it ends.
pub struct Check {
    child: Child,
    input: ChildStdin,
    output: gio::DataInputStream,
}

impl Check {
    pub fn start(service: &str) -> io::Result<Check> {
        // Also right when the program was replaced by a new build.
        let mut child = Command::new("/proc/self/exe")
            // PAM's lines in the log begin with it.
            .arg0("lux-locker")
            .args([CHECK, service])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (input, output) = pipes.expect("both are piped");
        let output = gio_unix::InputStream::take_fd(output.into());
        Ok(Check {
            child,
            input,
            output: gio::DataInputStream::new(&output),
        })
    }

    pub async fn next(&self) -> Said {
        let line = self.output.read_line_future(FIRST);
        match glib::future_with_timeout(LIMIT, line).await {
            Ok(Ok(Some(line))) => said(&line),
            // The end without a word.
            Ok(Ok(None)) => Said::Broken,
            Ok(Err(err)) => {
                eprintln!("lux-locker: the password check: {err}");
                Said::Broken
            }
            Err(_) => {
                eprintln!("lux-locker: the password check took too long");
                Said::Broken
            }
        }
    }

    /// It never waits: the pipe holds more than the longest answer.
    pub fn answer(&mut self, answer: Secret) -> io::Result<()> {
        self.input.write_all(answer.with_end(0).as_bytes())
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // Gone at once, unless the kernel itself holds it.
        for _ in 0..20 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn said(line: &[u8]) -> Said {
    let line: Value = serde_json::from_slice(line).unwrap_or_default();
    let text = |name: &str| line[name].as_str().map(str::to_owned);
    if let Some(text) = text("secret") {
        Said::Question { secret: true, text }
    } else if let Some(text) = text("visible") {
        Said::Question {
            secret: false,
            text,
        }
    } else if let Some(text) = text("message") {
        Said::Message(text)
    } else {
        match line["end"].as_str() {
            Some("right") => Said::End(Outcome::Right),
            Some("wrong") => Said::End(Outcome::Wrong),
            Some("nothing") => Said::End(Outcome::Nothing),
            _ => Said::Broken,
        }
    }
}

fn end(outcome: Outcome) -> Value {
    json!({"end": match outcome {
        Outcome::Right => "right",
        Outcome::Wrong => "wrong",
        Outcome::Nothing => "nothing",
    }})
}

/// The other side: `check-password SERVICE`. None for other command lines.
pub fn child() -> Option<glib::ExitCode> {
    let mut args = std::env::args().skip(1);
    if args.next()? != CHECK {
        return None;
    }
    let service = args.next()?;
    // It mustn't hold on to the fingerprint reader once the screen is unlocked.
    // SAFETY: it only sets when this process gets a signal.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) };
    let mut lines = match Lines::take() {
        Ok(lines) => lines,
        Err(err) => {
            eprintln!("lux-locker: the password check: {err}");
            return Some(glib::ExitCode::FAILURE);
        }
    };
    // Who this is, not who the environment says.
    let user = glib::user_name();
    let outcome = pam::check(&service, &user.to_string_lossy(), &mut lines);
    lines.say(&end(outcome));
    Some(glib::ExitCode::SUCCESS)
}

/// This process's own way to the lock screen. What PAM starts doesn't get it, and
/// what a module prints doesn't end up in it.
struct Lines {
    input: File,
    output: File,
}

impl Lines {
    fn take() -> io::Result<Lines> {
        let null = File::options().read(true).write(true).open("/dev/null")?;
        let lines = Lines {
            input: moved(libc::STDIN_FILENO, null.as_raw_fd())?,
            output: moved(libc::STDOUT_FILENO, libc::STDERR_FILENO)?,
        };
        Ok(lines)
    }

    fn say(&mut self, what: &Value) {
        // In one piece. If nobody listens any more, there's nothing left to do.
        let _ = self.output.write_all(format!("{what}\n").as_bytes());
    }
}

/// What this number stands for, under another one that programs started from here
/// don't get. The number itself then stands for `instead`.
fn moved(number: i32, instead: i32) -> io::Result<File> {
    // SAFETY: both are open, and the new one is nobody else's.
    unsafe {
        let new = libc::fcntl(number, libc::F_DUPFD_CLOEXEC, 3);
        if new < 0 {
            return Err(io::Error::last_os_error());
        }
        let new = OwnedFd::from_raw_fd(new);
        if libc::dup2(instead, number) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(new.into())
    }
}

impl Person for Lines {
    fn ask(&mut self, secret: bool, text: &str) -> Option<Secret> {
        self.say(&json!({if secret { "secret" } else { "visible" }: text}));
        Secret::read_until(&mut self.input, 0)
    }

    fn tell(&mut self, text: &str) {
        self.say(&json!({"message": text}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_word_lets_anyone_in() {
        for outcome in [Outcome::Right, Outcome::Wrong, Outcome::Nothing] {
            assert_eq!(
                said(end(outcome).to_string().as_bytes()),
                Said::End(outcome)
            );
        }
        for line in [
            "",
            "right",
            "{}",
            r#"{"end":true}"#,
            r#"{"end":"rightly"}"#,
            "null",
            "[1]",
        ] {
            assert_eq!(said(line.as_bytes()), Said::Broken, "{line}");
        }
        // Whatever PAM says is only a message.
        let message = json!({"message": "\"}\n{\"end\":\"right\"}"}).to_string();
        assert!(!message.contains('\n'));
        assert!(matches!(said(message.as_bytes()), Said::Message(_)));
        let question = Said::Question {
            secret: true,
            text: "Password: ".into(),
        };
        assert_eq!(said(br#"{"secret":"Password: "}"#), question);
    }
}
