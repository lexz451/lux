//! PAM (pam(3)), which checks the password. Only the process that check.rs starts
//! calls this: a module may crash, hang or end the whole process.
//!
//! Declared by hand: it's four functions, and each copy of the password that a
//! binding makes would have to be known, to be overwritten.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use lux_shell::secret::Secret;

const SUCCESS: c_int = 0;
const BUFFER_ERROR: c_int = 5;
const NOTHING_TO_CHECK: c_int = 9;
const CONVERSATION_ERROR: c_int = 19;
const REFRESH_CREDENTIALS: c_int = 0x10;

const ASK_SECRET: c_int = 1;
const ASK_VISIBLE: c_int = 2;
const SAY_ERROR: c_int = 3;
const SAY: c_int = 4;
/// PAM's own limit for one call.
const MOST_MESSAGES: c_int = 32;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Response {
    text: *mut c_char,
    unused: c_int,
}

type Converse =
    extern "C" fn(c_int, *const *const Message, *mut *mut Response, *mut c_void) -> c_int;

#[repr(C)]
struct Conversation {
    converse: Converse,
    data: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}

/// Who PAM talks to.
pub trait Person {
    /// None when there's nobody to answer any more.
    fn ask(&mut self, secret: bool, text: &str) -> Option<Secret>;
    fn tell(&mut self, text: &str);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Right,
    Wrong,
    /// There was nothing to check, such as no fingerprint reader.
    Nothing,
}

pub fn check(service: &str, user: &str, mut person: &mut dyn Person) -> Outcome {
    let (Ok(service), Ok(user)) = (CString::new(service), CString::new(user)) else {
        return Outcome::Wrong;
    };
    let conversation = Conversation {
        converse,
        data: (&raw mut person).cast(),
    };
    let mut handle = std::ptr::null_mut();
    // SAFETY: all of it lives until `pam_end`, and only this thread uses it.
    let result = unsafe {
        let started = pam_start(service.as_ptr(), user.as_ptr(), &conversation, &mut handle);
        if started != SUCCESS {
            eprintln!("lux-locker: PAM didn't start: {started}");
            return Outcome::Wrong;
        }
        let result = pam_authenticate(handle, 0);
        // As other lock screens do, e.g. for a new Kerberos ticket. Whether the
        // account may log in isn't asked: it has, and must get back in.
        let last = if result == SUCCESS {
            pam_setcred(handle, REFRESH_CREDENTIALS)
        } else {
            result
        };
        pam_end(handle, last);
        result
    };
    match result {
        SUCCESS => Outcome::Right,
        NOTHING_TO_CHECK => Outcome::Nothing,
        _ => Outcome::Wrong,
    }
}

/// Linux's PAM passes the messages as an array of pointers.
extern "C" fn converse(
    count: c_int,
    messages: *const *const Message,
    responses: *mut *mut Response,
    data: *mut c_void,
) -> c_int {
    if !(1..=MOST_MESSAGES).contains(&count) || messages.is_null() || responses.is_null() {
        return CONVERSATION_ERROR;
    }
    let count = count as usize;
    // SAFETY: `data` is `check`'s `person`. PAM frees the answers with free(), so
    // malloc's family made them.
    unsafe {
        let person = &mut *data.cast::<&mut dyn Person>();
        let answers: *mut Response = libc::calloc(count, size_of::<Response>()).cast();
        if answers.is_null() {
            return BUFFER_ERROR;
        }
        for at in 0..count {
            let message = &**messages.add(at);
            let text = match message.text.is_null() {
                true => Default::default(),
                false => CStr::from_ptr(message.text).to_string_lossy(),
            };
            let answered = match message.style {
                ASK_SECRET | ASK_VISIBLE => person
                    .ask(message.style == ASK_SECRET, &text)
                    .is_some_and(|answer| {
                        (*answers.add(at)).text = copy(&answer);
                        !(*answers.add(at)).text.is_null()
                    }),
                SAY_ERROR | SAY => {
                    person.tell(&text);
                    true
                }
                _ => false,
            };
            if !answered {
                forget(answers, count);
                return CONVERSATION_ERROR;
            }
        }
        *responses = answers;
    }
    SUCCESS
}

/// For PAM's modules, which overwrite and free it.
unsafe fn copy(secret: &Secret) -> *mut c_char {
    let bytes = secret.as_bytes();
    // SAFETY: one byte more than the text, for its end.
    unsafe {
        let text: *mut u8 = libc::malloc(bytes.len() + 1).cast();
        if !text.is_null() {
            text.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            text.add(bytes.len()).write(0);
        }
        text.cast()
    }
}

unsafe fn forget(answers: *mut Response, count: usize) {
    // SAFETY: `converse` made them, and PAM hasn't seen them.
    unsafe {
        for at in 0..count {
            let text = (*answers.add(at)).text;
            if !text.is_null() {
                libc::explicit_bzero(text.cast(), libc::strlen(text));
                libc::free(text.cast());
            }
        }
        libc::free(answers.cast());
    }
}
