//! Messages as Wayfire's IPC and greetd's have them: a 4-byte length, then
//! JSON. Wayfire's is little-endian, greetd's the computer's own order, which
//! is the same on every one Lux runs on.

use std::io;

use gtk::prelude::*;
use gtk::{gio, glib};
use serde_json::Value;

/// Longest message we accept.
const MAX_LEN: usize = 1 << 22;

pub async fn send(output: &gio::OutputStream, message: &Value) -> io::Result<()> {
    match output
        .write_all_future(frame(&message.to_string()), glib::Priority::DEFAULT)
        .await
    {
        Ok((_, _, None)) => Ok(()),
        Ok((_, _, Some(err))) | Err((_, err)) => Err(io::Error::other(err)),
    }
}

pub async fn receive(input: &gio::InputStream) -> io::Result<Value> {
    let len = read(input, 4).await?;
    let len = length([len[0], len[1], len[2], len[3]])?;
    let message = read(input, len).await?;
    serde_json::from_slice(&message).map_err(io::Error::other)
}

async fn read(input: &gio::InputStream, len: usize) -> io::Result<Vec<u8>> {
    let (buffer, count, err) = input
        .read_all_future(vec![0u8; len], glib::Priority::DEFAULT)
        .await
        .map_err(|(_, err)| io::Error::other(err))?;
    match err {
        Some(err) => Err(io::Error::other(err)),
        None if count < len => Err(io::ErrorKind::UnexpectedEof.into()),
        None => Ok(buffer),
    }
}

/// The length a message starts with.
pub fn length(bytes: [u8; 4]) -> io::Result<usize> {
    let len = u32::from_le_bytes(bytes) as usize;
    if len > MAX_LEN {
        return Err(io::Error::other("message too long"));
    }
    Ok(len)
}

pub fn frame(message: &str) -> Vec<u8> {
    let mut out = (message.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(message.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_with_little_endian_length() {
        assert_eq!(frame("{}"), vec![2, 0, 0, 0, b'{', b'}']);
        assert_eq!(length([2, 0, 0, 0]).unwrap(), 2);
        assert!(length([0, 0, 0, 1]).is_err());
    }
}
