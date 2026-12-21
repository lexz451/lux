//! Wayfire's IPC socket (`$WAYFIRE_SOCKET`, set for the programs Wayfire
//! starts): a message is a 4-byte little-endian length, then JSON
//! `{"method": ..., "data": ...}`; the reply has the same framing.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Set config options, e.g. `("lux-decoration/color_scheme", "dark")`.
/// Wayfire locks them, so a reload of its config file doesn't undo them.
pub fn set_options(options: &[(&str, &str)]) -> io::Result<()> {
    let data = options
        .iter()
        .map(|(name, value)| format!("{}:{}", json_string(name), json_string(value)))
        .collect::<Vec<_>>()
        .join(",");
    let reply = call(&format!(
        r#"{{"method":"wayfire/set-config-options","data":{{{data}}}}}"#
    ))?;
    if reply.contains(r#""result":"ok""#) {
        Ok(())
    } else {
        Err(io::Error::other(reply))
    }
}

fn call(message: &str) -> io::Result<String> {
    let path = std::env::var_os("WAYFIRE_SOCKET")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "WAYFIRE_SOCKET isn't set"))?;
    let mut socket = UnixStream::connect(path)?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.write_all(&frame(message))?;

    let mut len = [0u8; 4];
    socket.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > 1 << 20 {
        return Err(io::Error::other("reply too long"));
    }
    let mut body = vec![0u8; len];
    socket.read_exact(&mut body)?;
    String::from_utf8(body).map_err(io::Error::other)
}

fn frame(message: &str) -> Vec<u8> {
    let mut out = (message.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(message.as_bytes());
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_with_little_endian_length() {
        assert_eq!(frame("{}"), vec![2, 0, 0, 0, b'{', b'}']);
    }

    #[test]
    fn escapes_json_strings() {
        assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(json_string("\n"), r#""\u000a""#);
    }
}
