//! One attempt to log in or to unlock: what to do after each reply of what talks
//! to PAM, which is greetd for the login screen and a process of its own for the
//! lock screen. PAM asks whatever it's set up to ask, usually the password,
//! sometimes a code from a phone or for a new password, and may say things in
//! between.

use crate::secret::Secret;

pub const WRONG: &str = "Wrong password. Try again.";

#[derive(Debug, PartialEq)]
pub enum Request {
    /// Begin logging this user in.
    Create(String),
    /// Answer a question, or go on after a message.
    Answer(Option<Secret>),
    /// Start this command once the login screen has ended.
    Start { command: String, env: Vec<String> },
    /// Forget the login that was begun.
    Cancel,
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

/// What comes next.
#[derive(Debug, PartialEq)]
pub enum Next {
    Send(Request),
    /// The user has to answer: `Conversation::answer`.
    Ask {
        secret: bool,
        text: String,
    },
    /// The session can start.
    Ready,
    /// This attempt is over. greetd still has to be told (`Request::Cancel`).
    Failed(String),
}

/// `password` is what the user typed before PAM asked, or empty for a
/// fingerprint. It's the answer to the first secret question only.
pub struct Conversation {
    password: Option<Secret>,
    /// Nothing typed: what PAM says is about the finger.
    finger: bool,
    messages: Vec<String>,
}

impl Conversation {
    /// Without a password PAM's question is shown.
    pub fn begin(user: &str, password: Option<Secret>) -> (Conversation, Request) {
        let conversation = Conversation {
            finger: password.as_ref().is_some_and(Secret::is_empty),
            password,
            messages: Vec::new(),
        };
        (conversation, Request::Create(user.to_owned()))
    }

    pub fn on_reply(&mut self, reply: Reply) -> Next {
        match reply {
            Reply::Success => Next::Ready,
            Reply::Message(text) => {
                // A fingerprint reader says the same for each attempt: once, and
                // last.
                let text = text.trim();
                self.messages.retain(|message| message != text);
                self.messages.push(text.to_owned());
                Next::Send(Request::Answer(None))
            }
            Reply::Question { secret, text } => match self.password.take_if(|_| secret) {
                Some(password) => Next::Send(Request::Answer(Some(password))),
                None => Next::Ask { secret, text },
            },
            // greetd 0.10 can't ask for the new password; a text login can.
            Reply::Error { text, .. } if text.contains("NEW_AUTHTOK_REQD") => Next::Failed(
                "This password has expired. To set a new one, press Ctrl+Alt+F3 \
                 and log in there, then come back with Ctrl+Alt+F1."
                    .into(),
            ),
            // Not what to do with the finger, now that the reader is off.
            Reply::Error { wrong: true, .. } if self.finger => Next::Failed(
                (self.messages.pop()).unwrap_or("Your fingerprint couldn't be read.".into()),
            ),
            // PAM's own words say more than "wrong": the account is locked,
            // the new password is too short.
            Reply::Error { wrong: true, .. } => Next::Failed(match self.messages() {
                messages if messages.is_empty() => WRONG.into(),
                messages => messages,
            }),
            Reply::Error { wrong: false, text } => {
                self.messages
                    .push(format!("Logging in didn't work: {text}"));
                Next::Failed(self.messages())
            }
        }
    }

    pub fn answer(&mut self, answer: Secret) -> Request {
        // They were about what came before.
        self.messages.clear();
        Request::Answer(Some(answer))
    }

    /// What PAM has said since the last answer.
    pub fn messages(&self) -> String {
        self.messages.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Option<Secret> {
        Some(Secret::new(text.as_bytes()))
    }

    fn secret(text: &str) -> Reply {
        Reply::Question {
            secret: true,
            text: text.into(),
        }
    }

    fn wrong() -> Reply {
        Reply::Error {
            wrong: true,
            text: "AUTH_ERR".into(),
        }
    }

    fn send(answer: &str) -> Next {
        Next::Send(Request::Answer(typed(answer)))
    }

    #[test]
    fn a_password_is_all_it_takes() {
        let (mut login, first) = Conversation::begin("me", typed("secret"));
        assert_eq!(first, Request::Create("me".into()));
        assert_eq!(login.on_reply(secret("Password:")), send("secret"));
        assert_eq!(login.on_reply(Reply::Success), Next::Ready);
    }

    #[test]
    fn a_user_without_a_password_is_let_in() {
        let (mut login, _) = Conversation::begin("me", None);
        assert_eq!(login.on_reply(Reply::Success), Next::Ready);
    }

    #[test]
    fn nothing_typed_is_an_answer_for_a_fingerprint() {
        let (mut login, _) = Conversation::begin("me", typed(""));
        assert_eq!(login.on_reply(secret("Password:")), send(""));
        for text in ["Swipe", "No match", "Swipe"] {
            login.on_reply(Reply::Message(text.into()));
        }
        assert_eq!(login.messages(), "No match\nSwipe");
        login.on_reply(Reply::Message("No match".into()));
        assert_eq!(login.on_reply(wrong()), Next::Failed("No match".into()));
        // Without one, PAM's question is shown.
        let (mut login, _) = Conversation::begin("me", None);
        let asked = Next::Ask {
            secret: true,
            text: "Password:".into(),
        };
        assert_eq!(login.on_reply(secret("Password:")), asked);
    }

    #[test]
    fn a_wrong_password_is_said_plainly() {
        let (mut login, _) = Conversation::begin("me", typed("no"));
        login.on_reply(secret("Password:"));
        let failed = Next::Failed("Wrong password. Try again.".into());
        assert_eq!(login.on_reply(wrong()), failed);
    }

    #[test]
    fn what_pam_says_explains_the_failure() {
        let (mut login, _) = Conversation::begin("me", typed("no"));
        let message = Reply::Message("The account is locked. ".into());
        assert_eq!(login.on_reply(message), Next::Send(Request::Answer(None)));
        login.on_reply(secret("Password:"));
        let failed = Next::Failed("The account is locked.".into());
        assert_eq!(login.on_reply(wrong()), failed);
    }

    #[test]
    fn the_password_answers_only_the_first_secret_question() {
        let ask = |secret, text: &str| Next::Ask {
            secret,
            text: text.into(),
        };
        let (mut login, _) = Conversation::begin("me", typed("old"));
        // One that's shown as it's typed never gets the password.
        let code = Reply::Question {
            secret: false,
            text: "Code:".into(),
        };
        assert_eq!(login.on_reply(code), ask(false, "Code:"));
        assert_eq!(
            login.answer(Secret::new(b"123")),
            Request::Answer(typed("123"))
        );
        assert_eq!(login.on_reply(secret("Password:")), send("old"));
        login.on_reply(Reply::Message("Your password has expired.".into()));
        assert_eq!(
            login.on_reply(secret("New password:")),
            ask(true, "New password:")
        );
        assert_eq!(login.messages(), "Your password has expired.");
        login.answer(Secret::new(b"new"));
        assert_eq!(login.messages(), "");
    }

    #[test]
    fn an_expired_password_says_where_to_change_it() {
        let (mut login, _) = Conversation::begin("me", typed("old"));
        let expired = Reply::Error {
            wrong: true,
            text: "authentication error: pam_acct_mgmt: NEW_AUTHTOK_REQD".into(),
        };
        let Next::Failed(told) = login.on_reply(expired) else {
            panic!("not a failure");
        };
        assert!(told.contains("Ctrl+Alt+F3"));
    }

    #[test]
    fn other_errors_are_told() {
        let (mut login, _) = Conversation::begin("me", typed("x"));
        let error = Reply::Error {
            wrong: false,
            text: "no PAM".into(),
        };
        let failed = Next::Failed("Logging in didn't work: no PAM".into());
        assert_eq!(login.on_reply(error), failed);
    }
}
