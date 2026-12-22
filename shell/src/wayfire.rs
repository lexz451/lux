//! Wayfire's IPC socket (`$WAYFIRE_SOCKET`, set for the programs Wayfire
//! starts): a message is a 4-byte little-endian length, then JSON
//! `{"method": ..., "data": ...}`; the reply has the same framing.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};

/// Longest message we accept.
const MAX_LEN: usize = 1 << 22;

/// Set config options, e.g. `("lux-decoration/color_scheme", "dark")`.
/// Wayfire locks them, so a reload of its config file doesn't undo them.
pub fn set_options(options: &[(&str, &str)]) -> io::Result<()> {
    let data: serde_json::Map<String, Value> = options
        .iter()
        .map(|(name, value)| (name.to_string(), json!(value)))
        .collect();
    let reply = call(&json!({"method": "wayfire/set-config-options", "data": data}))?;
    if reply["result"] == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(reply.to_string()))
    }
}

/// A window on the current workspace or next to it: its position is relative
/// to the current workspace, so one on another workspace is off the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub output: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

fn parse_view(view: &Value) -> Option<View> {
    if view["role"] != "toplevel" || view["mapped"] != true || view["minimized"] == true {
        return None;
    }
    // Wayfire writes them with decimals: 262.0.
    let geometry = |name: &str| Some(view["geometry"][name].as_f64()?.round() as i64);
    Some(View {
        output: view["output-name"].as_str()?.to_owned(),
        x: geometry("x")?,
        y: geometry("y")?,
        width: geometry("width")?,
        height: geometry("height")?,
    })
}

/// Call `on_views` with the windows that are shown (mapped and not
/// minimized), once now and again when one appears, goes, moves or is
/// minimized, or the workspace changes. Returns only when the connection
/// ends.
pub async fn watch_views(on_views: impl Fn(&[View])) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let (input, output) = (connection.input_stream(), connection.output_stream());

    let watch = json!({"method": "window-rules/events/watch", "data": {"events": [
        "view-mapped", "view-unmapped", "view-geometry-changed", "view-minimized",
        "view-workspace-changed", "view-set-output", "wset-workspace-changed",
    ]}});
    let list = json!({"method": "window-rules/list-views", "data": {}});
    send(&output, &watch).await?;

    // Events only say that something changed; the list is asked for again,
    // one request at a time, so a moving window can't pile them up.
    let (mut waiting, mut changed) = (false, true);
    loop {
        if changed && !waiting {
            send(&output, &list).await?;
            (waiting, changed) = (true, false);
        }
        let len = read(&input, 4).await?;
        let len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
        check_len(len)?;
        let message = read(&input, len).await?;
        match serde_json::from_slice(&message).map_err(io::Error::other)? {
            Value::Array(views) => {
                waiting = false;
                on_views(&views.iter().filter_map(parse_view).collect::<Vec<_>>());
            }
            message => {
                if let Some(err) = message.get("error") {
                    return Err(io::Error::other(err.to_string()));
                }
                changed |= message.get("event").is_some();
            }
        }
    }
}

async fn send(output: &gio::OutputStream, message: &Value) -> io::Result<()> {
    match output
        .write_all_future(frame(&message.to_string()), glib::Priority::DEFAULT)
        .await
    {
        Ok((_, _, None)) => Ok(()),
        Ok((_, _, Some(err))) | Err((_, err)) => Err(io::Error::other(err)),
    }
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

fn connect() -> io::Result<UnixStream> {
    let path = std::env::var_os("WAYFIRE_SOCKET")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "WAYFIRE_SOCKET isn't set"))?;
    let socket = UnixStream::connect(path)?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    Ok(socket)
}

fn call(message: &Value) -> io::Result<Value> {
    let mut socket = connect()?;
    socket.write_all(&frame(&message.to_string()))?;

    let mut len = [0u8; 4];
    socket.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    check_len(len)?;
    let mut body = vec![0u8; len];
    socket.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(io::Error::other)
}

fn check_len(len: usize) -> io::Result<()> {
    if len > MAX_LEN {
        return Err(io::Error::other("message too long"));
    }
    Ok(())
}

fn frame(message: &str) -> Vec<u8> {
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
    }

    #[test]
    fn reads_shown_windows_only() {
        let mut view = json!({"role": "toplevel", "mapped": true, "minimized": false,
            "output-name": "WL-1", "geometry": {"x": 1.0, "y": -2.0, "width": 30.0, "height": 40.5}});
        let parsed = parse_view(&view).unwrap();
        assert_eq!(
            (parsed.x, parsed.y, parsed.width, parsed.height),
            (1, -2, 30, 41)
        );
        view["minimized"] = json!(true);
        assert_eq!(parse_view(&view), None);
        view["minimized"] = json!(false);
        view["role"] = json!("desktop-environment");
        assert_eq!(parse_view(&view), None);
        assert_eq!(parse_view(&json!({})), None);
    }
}
