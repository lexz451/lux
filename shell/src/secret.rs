//! A password on its way from the text field to what checks it, overwritten
//! afterwards.

use std::ffi::CStr;
use std::io::Read;

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;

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
        Secret::new(text)
    }

    pub fn new(text: &[u8]) -> Secret {
        // Room for what ends it: growing would leave a copy behind.
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text);
        Secret(bytes)
    }

    /// What comes before this byte, or None when the other side is gone or says
    /// too much. Nothing may follow it: that would be lost.
    pub fn read_until(input: &mut impl Read, end: u8) -> Option<Secret> {
        let mut secret = Secret(vec![0; 8192]);
        let mut length = 0;
        loop {
            match input.read(&mut secret.0[length..]) {
                Ok(read) if read > 0 => length += read,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                _ => return None,
            }
            if let Some(at) = secret.0[..length].iter().position(|byte| *byte == end) {
                return Some(Secret::new(&secret.0[..at]));
            }
        }
    }

    /// With one more byte, which tells the other side where it ends.
    pub fn with_end(mut self, end: u8) -> Secret {
        self.0.push(end);
        self
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Empty if it isn't text, which nothing typed can be.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Secret) -> bool {
        self.0 == other.0
    }
}

/// Never the password: this may end up in a log.
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Secret")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_where_it_is_and_is_never_shown() {
        let secret = Secret::new("contraseña".as_bytes());
        let place = secret.as_bytes().as_ptr();
        let secret = secret.with_end(0);
        assert_eq!(secret.as_bytes().as_ptr(), place);
        assert_eq!(secret.as_str(), "contraseña\0");
        assert_eq!(format!("{:?}", Some(secret)), "Some(Secret)");
    }

    #[test]
    fn reads_to_its_end() {
        /// In pieces, as a pipe may.
        struct Slow(&'static [u8]);
        impl Read for Slow {
            fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
                let some = self.0.len().min(2).min(to.len());
                to[..some].copy_from_slice(&self.0[..some]);
                self.0 = &self.0[some..];
                Ok(some)
            }
        }
        let read = |from| Secret::read_until(&mut Slow(from), 0);
        assert_eq!(read(b"secret\0"), Some(Secret::new(b"secret")));
        assert_eq!(read(b"\0"), Some(Secret::new(b"")));
        assert_eq!(read(b"half"), None);
        assert_eq!(read(b""), None);
        assert_eq!(read(&[b'a'; 9000]), None);
    }
}
