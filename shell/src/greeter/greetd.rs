//! greetd's protocol (greetd-ipc(7)): requests over the socket in
//! `$GREETD_SOCK`, one reply to each.

use std::io;
use std::os::unix::net::UnixStream;

use gtk::gio;
use gtk::prelude::*;
use lux_shell::frames;
use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Request {
    /// Begin logging this user in.
    Create(String),
    /// Answer a question, or go on after a message.
    Answer(Option<String>),
    /// Start this command once the login screen has ended.
    Start { command: String, env: Vec<String> },
    /// Forget the login that was begun.
    Cancel,
}

impl Request {
    fn json(&self) -> Value {
        match self {
            Request::Create(user) => json!({"type": "create_session", "username": user}),
            Request::Answer(None) => json!({"type": "post_auth_message_response"}),
            Request::Answer(Some(answer)) => {
                json!({"type": "post_auth_message_response", "response": answer})
            }
            // greetd joins the words and has a shell read them, so it's one
            // word here, already quoted.
            Request::Start { command, env } => {
                json!({"type": "start_session", "cmd": [command], "env": env})
            }
            Request::Cancel => json!({"type": "cancel_session"}),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Success,
    /// `wrong` when it's about who logs in: usually the password.
    Error {
        wrong: bool,
        text: String,
    },
    /// A question. A secret answer mustn't be seen.
    Question {
        secret: bool,
        text: String,
    },
    /// Something to tell the user.
    Message(String),
}

impl Reply {
    fn parse(reply: &Value) -> Option<Reply> {
        let text = |name: &str| reply[name].as_str().unwrap_or_default().to_owned();
        Some(match reply["type"].as_str()? {
            "success" => Reply::Success,
            "error" => Reply::Error {
                wrong: reply["error_type"] == "auth_error",
                text: text("description"),
            },
            "auth_message" => {
                let secret = match reply["auth_message_type"].as_str()? {
                    "secret" => true,
                    "visible" => false,
                    "info" | "error" => return Some(Reply::Message(text("auth_message"))),
                    _ => return None,
                };
                Reply::Question {
                    secret,
                    text: text("auth_message"),
                }
            }
            _ => return None,
        })
    }
}

pub struct Greetd {
    // Its streams end with it.
    _connection: gio::SocketConnection,
    input: gio::InputStream,
    output: gio::OutputStream,
}

impl Greetd {
    pub fn connect() -> io::Result<Greetd> {
        let path = std::env::var_os("GREETD_SOCK")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "GREETD_SOCK isn't set"))?;
        let socket = UnixStream::connect(path)?;
        let socket = gio::Socket::from_fd(socket.into()).map_err(io::Error::other)?;
        let connection = socket.connection_factory_create_connection();
        Ok(Greetd {
            input: connection.input_stream(),
            output: connection.output_stream(),
            _connection: connection,
        })
    }

    /// One at a time: replies don't say what they answer.
    pub async fn call(&self, request: &Request) -> io::Result<Reply> {
        frames::send(&self.output, &request.json()).await?;
        let reply = frames::receive(&self.input).await?;
        Reply::parse(&reply).ok_or_else(|| io::Error::other("a reply it doesn't know"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_requests() {
        assert_eq!(
            Request::Create("me".into()).json(),
            json!({"type": "create_session", "username": "me"})
        );
        assert_eq!(
            Request::Answer(None).json(),
            json!({"type": "post_auth_message_response"})
        );
        assert_eq!(
            Request::Answer(Some("a\"b".into())).json()["response"],
            "a\"b"
        );
    }

    #[test]
    fn reads_replies() {
        let message = |kind: &str| {
            Reply::parse(&json!({"type": "auth_message", "auth_message_type": kind,
                "auth_message": "Hi"}))
        };
        let text = || "Hi".to_owned();
        let question = |secret| {
            Some(Reply::Question {
                secret,
                text: text(),
            })
        };
        assert_eq!(message("secret"), question(true));
        assert_eq!(message("visible"), question(false));
        assert_eq!(message("info"), Some(Reply::Message(text())));
        assert_eq!(message("error"), Some(Reply::Message(text())));
        assert_eq!(message("new"), None);
        let error = |kind: &str| {
            Reply::parse(&json!({"type": "error", "error_type": kind, "description": "Hi"}))
        };
        let failed = |wrong| {
            Some(Reply::Error {
                wrong,
                text: text(),
            })
        };
        assert_eq!(error("auth_error"), failed(true));
        assert_eq!(error("error"), failed(false));
        assert_eq!(
            Reply::parse(&json!({"type": "success"})),
            Some(Reply::Success)
        );
        assert_eq!(Reply::parse(&json!({})), None);
    }
}
