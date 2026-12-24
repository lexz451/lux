//! polkit's own helper, which checks the password: with PAM, as root, and then
//! tells polkit itself. This talks to it as polkit's library does (127,
//! polkitagentsession.c): through its socket where that is on, else by starting
//! it. The password goes only through that connection.

use std::ffi::CStr;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::{gio, glib};

const SOCKET: &str = "/run/polkit/agent-helper.socket";
const PROGRAM: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";
/// The helper reads no more of an answer than this, with its end.
pub const LONGEST: usize = 511;

/// What the helper says, one a line.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// It waits for an answer.
    Question {
        secret: bool,
        text: String,
    },
    Message(String),
    /// polkit knows already.
    Success,
    Failure,
}

/// One attempt. Dropped, it ends.
pub struct Helper {
    child: Option<Child>,
    input: Box<dyn Write>,
    output: gio::DataInputStream,
}

impl Helper {
    pub fn start(user: &str, cookie: &str) -> io::Result<Helper> {
        // They'd be two lines to the helper.
        if [user, cookie]
            .iter()
            .any(|word| word.contains(['\n', '\0']))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut helper = match UnixStream::connect(SOCKET) {
            Ok(socket) => {
                let output = reader(socket.try_clone()?.into());
                let mut input: Box<dyn Write> = Box::new(socket);
                input.write_all(format!("{user}\n").as_bytes())?;
                Helper {
                    child: None,
                    input,
                    output,
                }
            }
            Err(_) => {
                let mut child = Command::new(PROGRAM)
                    .arg(user)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                let pipes = child.stdin.take().zip(child.stdout.take());
                let (input, output) = pipes.expect("both are piped");
                Helper {
                    child: Some(child),
                    input: Box::new(input),
                    output: reader(output.into()),
                }
            }
        };
        // Not as an argument, which every program could read.
        helper.input.write_all(format!("{cookie}\n").as_bytes())?;
        Ok(helper)
    }

    /// The next line. An error or its end is a failure.
    pub async fn next(&self) -> Said {
        let line = self.output.read_line_future(glib::Priority::DEFAULT).await;
        match line {
            Ok(line) => said(line.as_deref().unwrap_or_default()),
            Err(err) => {
                eprintln!("lux-polkit: polkit's helper: {err}");
                Said::Failure
            }
        }
    }

    /// Answer a question. Both go in one piece, so the helper never sees half.
    pub fn answer(&mut self, mut answer: Secret) -> io::Result<()> {
        answer.0.push(b'\n');
        self.input.write_all(&answer.0)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.input = Box::new(io::sink());
        if let Some(mut child) = self.child.take() {
            // It also ends by itself, when its input does.
            let _ = child.kill();
            std::thread::spawn(move || child.wait());
        }
    }
}

fn reader(output: OwnedFd) -> gio::DataInputStream {
    let stream = gio_unix::InputStream::take_fd(output);
    gio::DataInputStream::new(&stream)
}

/// An answer on its way to the helper, overwritten afterwards.
pub struct Secret(Vec<u8>);

impl Secret {
    /// What is typed in the field, straight from GTK's protected memory: a
    /// `GString` would be a copy that nobody can overwrite.
    pub fn typed(buffer: &gtk::PasswordEntryBuffer) -> Secret {
        let buffer = buffer.upcast_ref::<gtk::EntryBuffer>();
        // SAFETY: GTK's text ends with a zero, and stays until it's changed.
        let text = unsafe {
            let text = gtk::ffi::gtk_entry_buffer_get_text(buffer.to_glib_none().0);
            CStr::from_ptr(text).to_bytes()
        };
        // Room for the end of the line: growing would leave a copy behind.
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text);
        Secret(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            // SAFETY: it's our own. Volatile, or the compiler could leave it out,
            // since nobody reads it.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
    }
}

fn said(line: &[u8]) -> Said {
    let line = unescape(line);
    let (kind, text) = line.split_once(' ').unwrap_or((&line, ""));
    let text = text.trim().to_owned();
    match kind {
        "PAM_PROMPT_ECHO_OFF" => Said::Question { secret: true, text },
        "PAM_PROMPT_ECHO_ON" => Said::Question {
            secret: false,
            text,
        },
        "PAM_ERROR_MSG" | "PAM_TEXT_INFO" => Said::Message(text),
        "SUCCESS" => Said::Success,
        // Also when it ended without a word.
        _ => Said::Failure,
    }
}

/// Undo `g_strescape`: backslashes, control characters, and all that isn't
/// ASCII as octal numbers.
fn unescape(line: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(line.len());
    let mut rest = line.iter().copied().peekable();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let digit = |byte: &u8| (b'0'..=b'7').contains(byte);
        if rest.peek().is_some_and(digit) {
            let mut value = 0u32;
            for _ in 0..3 {
                let Some(byte) = rest.next_if(digit) else {
                    break;
                };
                value = value * 8 + u32::from(byte - b'0');
            }
            bytes.push(value as u8);
            continue;
        }
        bytes.push(match rest.next() {
            Some(b'n' | b'r' | b'v' | b'f') => b'\n',
            Some(b't' | b'b') => b' ',
            Some(byte) => byte,
            None => break,
        });
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_helpers_lines() {
        let question = |secret, text: &str| Said::Question {
            secret,
            text: text.into(),
        };
        assert_eq!(
            said(b"PAM_PROMPT_ECHO_OFF Password: "),
            question(true, "Password:")
        );
        assert_eq!(said(b"PAM_PROMPT_ECHO_ON Code:"), question(false, "Code:"));
        assert_eq!(
            said(br#"PAM_TEXT_INFO Contrase\303\261a\n\"a\\b\""#),
            Said::Message("Contraseña\n\"a\\b\"".into())
        );
        assert_eq!(said(b"PAM_ERROR_MSG "), Said::Message(String::new()));
        assert_eq!(said(b"SUCCESS"), Said::Success);
        for line in [&b"FAILURE"[..], b"", b"SUCCESSFUL", b"\\", b"\xff"] {
            assert_eq!(said(line), Said::Failure);
        }
    }

    #[test]
    fn refuses_what_would_be_two_lines() {
        assert!(Helper::start("ada\nroot", "cookie").is_err());
        assert!(Helper::start("ada", "cookie\nmore").is_err());
    }
}
