//! Wayfire's IPC socket (`$WAYFIRE_SOCKET`, set for the programs Wayfire
//! starts): a message is `{"method": ..., "data": ...}`, framed as in
//! `frames`; so is the reply.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use gtk::gio;
use gtk::prelude::*;
use serde_json::{Value, json};

use crate::frames;

/// Set config options, e.g. `("animate/duration", "0ms")`.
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

/// A config option's value and Wayfire's own default for it.
pub fn option(name: &str) -> io::Result<(String, String)> {
    let reply = call(&json!({"method": "wayfire/get-config-option", "data": {"option": name}}))?;
    let text = |key: &str| reply[key].as_str().map(str::to_owned);
    text("value")
        .zip(text("default"))
        .ok_or_else(|| io::Error::other(reply.to_string()))
}

/// The three kinds of `[command]` lines Lux has: `binding_`, `always_binding_`
/// and `repeatable_binding_`.
pub const COMMANDS: [&str; 3] = [
    "command/bindings",
    "command/always_bindings",
    "command/repeatable_bindings",
];

/// A command and its keys: `[name, command, keys]`.
pub type Command = [String; 3];

pub fn commands(kind: &str) -> io::Result<Vec<Command>> {
    let reply = call(&json!({"method": "wayfire/get-config-option", "data": {"option": kind}}))?;
    let command = |line: &Value| {
        let text = |at: usize| Some(line[at].as_str()?.to_owned());
        Some([text(0)?, text(1)?, text(2)?])
    };
    reply["value"]
        .as_array()
        .and_then(|lines| lines.iter().map(command).collect())
        .ok_or_else(|| io::Error::other(reply.to_string()))
}

/// All of a kind at once. Locked, as in `set_options`.
pub fn set_commands(kind: &str, commands: &[Command]) -> io::Result<()> {
    let lines: serde_json::Map<String, Value> = commands
        .iter()
        .map(|[name, command, keys]| (name.clone(), json!([command, keys])))
        .collect();
    let reply = call(&json!({"method": "wayfire/set-config-options", "data": {kind: lines}}))?;
    match reply["result"] == "ok" {
        true => Ok(()),
        false => Err(io::Error::other(reply.to_string())),
    }
}

/// The next keys pressed, in Wayfire's words, which then do nothing else
/// (compositor/plugins/lux-shortcuts). None if it ended without: after 10
/// seconds, or when this program lost the focus, which it needs to have. To
/// give up, drop the future.
pub async fn record_keys() -> io::Result<Option<String>> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let record = json!({"method": "lux-shortcuts/record", "data": {"pid": std::process::id()}});
    frames::send(&connection.output_stream(), &record).await?;
    loop {
        let message = frames::receive(&connection.input_stream()).await?;
        if let Some(err) = message["error"].as_str() {
            return Err(io::Error::other(err));
        }
        if message["event"] == "lux-shortcut" {
            return Ok(message["binding"].as_str().map(str::to_owned));
        }
    }
}

/// A key of this program's own for as long as this is kept, whatever `wayfire.ini`
/// says. It works in the overview and on the lock screen too.
pub struct BoundKey(gio::SocketConnection);

impl BoundKey {
    /// `keys` in Wayfire's words: "KEY_POWER".
    pub async fn new(keys: &str) -> io::Result<BoundKey> {
        let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
        let connection = socket.connection_factory_create_connection();
        let bind = json!({"method": "command/register-binding",
            "data": {"binding": keys, "exec-always": true}});
        frames::send(&connection.output_stream(), &bind).await?;
        let reply = frames::receive(&connection.input_stream()).await?;
        match reply["result"] == "ok" {
            true => Ok(BoundKey(connection)),
            false => Err(io::Error::other(reply.to_string())),
        }
    }

    /// Returns when it's pressed.
    pub async fn pressed(&self) -> io::Result<()> {
        loop {
            let message = frames::receive(&self.0.input_stream()).await?;
            if message["event"] == "command-binding" {
                return Ok(());
            }
        }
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
    if !is_window(view) || view["minimized"] == true {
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

/// A window as in `View`, and what lux-capture needs to pick it.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: i64,
    pub view: View,
}

/// The windows that are shown, the one in front first.
pub fn windows() -> io::Result<Vec<Window>> {
    let reply = call(&json!({"method": "window-rules/list-views", "data": {}}))?;
    let views = reply
        .as_array()
        .ok_or_else(|| io::Error::other(reply.to_string()))?;
    Ok(in_front_first(views))
}

/// What the portal can share.
#[derive(Clone, Debug, PartialEq)]
pub enum Shareable {
    Screen(String),
    Window {
        id: i64,
        title: String,
        app_id: String,
    },
}

/// The screens, then all windows, also minimized ones: the one used last first.
pub fn shareable() -> io::Result<Vec<Shareable>> {
    let list = |method: &str| {
        let reply = call(&json!({"method": method, "data": {}}))?;
        let list = reply.as_array().cloned();
        list.ok_or_else(|| io::Error::other(reply.to_string()))
    };
    Ok(parse_shareable(
        &list("window-rules/list-outputs")?,
        list("window-rules/list-views")?,
    ))
}

fn parse_shareable(outputs: &[Value], mut views: Vec<Value>) -> Vec<Shareable> {
    views.retain(is_window);
    let used = |view: &Value| view["last-focus-timestamp"].as_i64().unwrap_or(0);
    views.sort_by_key(|view| std::cmp::Reverse(used(view)));
    let screen = |output: &Value| Some(Shareable::Screen(output["name"].as_str()?.to_owned()));
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let window = |view: &Value| {
        Some(Shareable::Window {
            id: view["id"].as_i64()?,
            title: text(&view["title"]),
            app_id: text(&view["app-id"]),
        })
    };
    let screens = outputs.iter().filter_map(screen);
    screens.chain(views.iter().filter_map(window)).collect()
}

/// An app's window, wherever it is.
#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub id: i64,
    /// Its program's, 0 if Wayfire doesn't know.
    pub pid: u32,
    pub app_id: String,
    pub title: String,
    pub minimized: bool,
}

/// All windows but dialogs, also minimized ones and those of other workspaces, in
/// the order they opened.
pub fn app_windows() -> io::Result<Vec<AppWindow>> {
    let reply = call(&json!({"method": "window-rules/list-views", "data": {}}))?;
    let views = reply
        .as_array()
        .ok_or_else(|| io::Error::other(reply.to_string()))?;
    Ok(parse_app_windows(views))
}

fn parse_app_windows(views: &[Value]) -> Vec<AppWindow> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut windows: Vec<_> = views
        .iter()
        .filter(|view| is_window(view) && view["parent"].as_i64().is_none_or(|id| id < 0))
        .filter_map(|view| {
            let pid = view["pid"].as_i64().and_then(|pid| pid.try_into().ok());
            Some(AppWindow {
                id: view["id"].as_i64()?,
                pid: pid.unwrap_or(0),
                app_id: text(&view["app-id"]),
                title: text(&view["title"]),
                minimized: view["minimized"] == true,
            })
        })
        .collect();
    windows.sort_by_key(|window| window.id);
    windows
}

/// Go to a window: also when it's minimized or on another workspace.
pub fn focus_window(id: i64) -> io::Result<()> {
    on_window("window-rules/focus-view", id).map(|_| ())
}

pub fn close_window(id: i64) -> io::Result<()> {
    on_window("window-rules/close-view", id).map(|_| ())
}

/// The name a window has in ext-foreign-toplevel-list, to capture it with
/// (compositor/plugins/lux-capture). Only while someone has that list open.
pub fn capture_identifier(id: i64) -> io::Result<String> {
    let reply = on_window("lux-capture/identifier", id)?;
    let identifier = reply["identifier"].as_str().map(str::to_owned);
    identifier.ok_or_else(|| io::Error::other(reply.to_string()))
}

fn on_window(method: &str, id: i64) -> io::Result<Value> {
    let reply = call(&json!({"method": method, "data": {"id": id}}))?;
    match reply["result"] == "ok" {
        true => Ok(reply),
        false => Err(io::Error::other(reply.to_string())),
    }
}

/// Where windows go when they're minimized (compositor/plugins/lux-minimize): for
/// each app ID the middle of its icon, from the left and the bottom edge of the screen.
pub fn set_minimize_targets(
    screen: &str,
    size: i32,
    targets: &[(String, i32, i32)],
) -> io::Result<()> {
    let targets: Vec<Value> = targets
        .iter()
        .map(|(app_id, x, up)| json!({"app-id": app_id, "x": x, "up": up}))
        .collect();
    let data = json!({"screen": screen, "size": size, "targets": targets});
    let reply = call(&json!({"method": "lux-minimize/targets", "data": data}))?;
    match reply["result"] == "ok" {
        true => Ok(()),
        false => Err(io::Error::other(reply.to_string())),
    }
}

/// The name and icon of an app for the cards of Cmd+Tab (compositor/plugins/lux-switcher).
/// `icon` is `size` x `size` pixels in base64, or empty.
pub fn set_switcher_app(
    app: &str,
    name: &str,
    app_ids: &[String],
    size: i32,
    icon: &str,
) -> io::Result<()> {
    let data = json!({"app": app, "name": name, "app-ids": app_ids, "size": size, "icon": icon});
    let reply = call(&json!({"method": "lux-switcher/app", "data": data}))?;
    match reply["result"] == "ok" {
        true => Ok(()),
        false => Err(io::Error::other(reply.to_string())),
    }
}

/// The apps those cards know. An error without the plugin.
pub fn switcher_apps() -> io::Result<Vec<String>> {
    let reply = call(&json!({"method": "lux-switcher/state", "data": {}}))?;
    let apps = reply["apps"].as_array();
    apps.map(|apps| {
        apps.iter()
            .filter_map(|app| app.as_str().map(str::to_owned))
            .collect()
    })
    .ok_or_else(|| io::Error::other(reply.to_string()))
}

/// Whether any app has a window open, also minimized or on another workspace.
pub fn has_windows() -> io::Result<bool> {
    let reply = call(&json!({"method": "window-rules/list-views", "data": {}}))?;
    let views = reply
        .as_array()
        .ok_or_else(|| io::Error::other(reply.to_string()))?;
    Ok(views.iter().any(is_window))
}

fn is_window(view: &Value) -> bool {
    view["role"] == "toplevel" && view["mapped"] == true
}

/// Wayfire doesn't tell the stacking order, but focusing a window raises it.
fn in_front_first(views: &[Value]) -> Vec<Window> {
    let mut windows: Vec<_> = views
        .iter()
        .filter_map(|view| {
            let order = (
                view["always-on-top"] == true,
                view["last-focus-timestamp"].as_i64().unwrap_or(0),
            );
            let (id, view) = (view["id"].as_i64()?, parse_view(view)?);
            Some((order, Window { id, view }))
        })
        .collect();
    windows.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
    windows.into_iter().map(|(_, window)| window).collect()
}

/// The name of the screen in use.
pub fn focused_output() -> io::Result<String> {
    let reply = call(&json!({"method": "window-rules/get-focused-output", "data": {}}))?;
    let name = reply["info"]["name"].as_str();
    name.map(str::to_owned)
        .ok_or_else(|| io::Error::other(reply.to_string()))
}

/// What `lux-capture/view` answers (compositor/plugins/lux-capture): the
/// picture's size, and where the window without its shadow is in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub window: [usize; 4],
}

/// Have Wayfire draw a window alone into a new file, as 4-byte pixels.
pub fn capture_window(id: i64, file: &std::path::Path) -> io::Result<Picture> {
    let data = json!({"id": id, "file": file});
    let reply = call(&json!({"method": "lux-capture/view", "data": data}))?;
    parse_picture(&reply).ok_or_else(|| io::Error::other(reply.to_string()))
}

fn parse_picture(reply: &Value) -> Option<Picture> {
    let size = |value: &Value| usize::try_from(value.as_i64()?).ok();
    let window = &reply["window"];
    Some(Picture {
        width: size(&reply["width"])?,
        height: size(&reply["height"])?,
        window: [
            size(&window["x"])?,
            size(&window["y"])?,
            size(&window["width"])?,
            size(&window["height"])?,
        ],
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
    frames::send(&output, &watch).await?;

    // Events only say that something changed; the list is asked for again,
    // one request at a time, so a moving window can't pile them up.
    let (mut waiting, mut changed) = (false, true);
    loop {
        if changed && !waiting {
            frames::send(&output, &list).await?;
            (waiting, changed) = (true, false);
        }
        match frames::receive(&input).await? {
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

/// Call `on_open` with the app ID of each window that appears, also of those that are
/// part of the desktop, such as the launcher. Returns only when the connection ends.
pub async fn watch_opened(on_open: impl Fn(&str)) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let watch = json!({"method": "window-rules/events/watch",
        "data": {"events": ["view-mapped"]}});
    frames::send(&connection.output_stream(), &watch).await?;
    loop {
        let message = frames::receive(&connection.input_stream()).await?;
        if let Some(err) = message.get("error") {
            return Err(io::Error::other(err.to_string()));
        }
        if let Some(app_id) = message["view"]["app-id"].as_str() {
            on_open(app_id);
        }
    }
}

/// Call `changed` whenever a screen comes, goes or gets other settings.
/// Returns only when the connection ends.
pub async fn watch_screens(changed: impl Fn()) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let watch = json!({"method": "window-rules/events/watch",
        "data": {"events": ["output-layout-changed"]}});
    frames::send(&connection.output_stream(), &watch).await?;
    loop {
        let message = frames::receive(&connection.input_stream()).await?;
        if let Some(err) = message.get("error") {
            return Err(io::Error::other(err.to_string()));
        }
        if message.get("event").is_some() {
            changed();
        }
    }
}

/// Ask Lux's plugin for the screens, `lux-displays/<method>`
/// (compositor/plugins/lux-displays). A screen can take seconds to change its
/// mode, so not on the main thread.
pub fn displays(method: &str, data: &Value) -> io::Result<Value> {
    let message = json!({"method": format!("lux-displays/{method}"), "data": data});
    let reply = call_within(&message, Duration::from_secs(15))?;
    match reply["error"].as_str() {
        Some(err) => Err(io::Error::other(err)),
        None => Ok(reply),
    }
}

/// A program that captures the screen or windows
/// (compositor/plugins/lux-capture/capture-watch.hpp).
#[derive(Clone, Debug, PartialEq)]
pub struct Capturer {
    pub id: i64,
    pub pid: i64,
    pub name: String,
    /// Not only windows.
    pub screen: bool,
    pub can_end: bool,
}

fn parse_capturers(message: &Value) -> Option<Vec<Capturer>> {
    let programs = message["programs"].as_array()?;
    let parse = |program: &Value| Capturer {
        id: program["id"].as_i64().unwrap_or(0),
        pid: program["pid"].as_i64().unwrap_or(0),
        name: program["name"].as_str().unwrap_or_default().to_owned(),
        screen: program["screen"] != false,
        can_end: program["can-end"] == true,
    };
    Some(programs.iter().map(parse).collect())
}

/// Call `on_change` with the programs that capture, now and at every change.
/// Returns only when the connection ends.
pub async fn watch_captures(on_change: impl Fn(Vec<Capturer>)) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let (input, output) = (connection.input_stream(), connection.output_stream());
    frames::send(&output, &json!({"method": "lux-capture/watch", "data": {}})).await?;
    loop {
        let message = frames::receive(&input).await?;
        let programs = parse_capturers(&message);
        on_change(programs.ok_or_else(|| io::Error::other(message.to_string()))?);
    }
}

/// What Lux's plugin does behind see-through surfaces
/// (compositor/plugins/lux-glass).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// It limits how bright the blur behind Lux's surfaces gets.
    pub limit: bool,
    /// And that behind app windows.
    pub windows: bool,
}

fn parse_glass(message: &Value) -> Option<Glass> {
    Some(Glass {
        limit: message["limit"].as_bool()?,
        windows: message["windows"].as_bool()?,
    })
}

/// Call `on_change` with what the plugin does, now and at every change.
/// Returns only when the connection ends.
pub async fn watch_glass(on_change: impl Fn(Glass)) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let (input, output) = (connection.input_stream(), connection.output_stream());
    frames::send(&output, &json!({"method": "lux-glass/watch", "data": {}})).await?;
    loop {
        let message = frames::receive(&input).await?;
        let glass = parse_glass(&message);
        on_change(glass.ok_or_else(|| io::Error::other(message.to_string()))?);
    }
}

/// A key Wayfire hands over instead of giving it to the focused window, also
/// while the screen is locked or the overview is open.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    key: &'static str,
    repeats: bool,
}

impl Binding {
    pub const fn once(key: &'static str) -> Binding {
        let repeats = false;
        Binding { key, repeats }
    }

    /// While it's held, at the keyboard's repeat rate.
    pub const fn repeating(key: &'static str) -> Binding {
        let repeats = true;
        Binding { key, repeats }
    }

    fn message(&self) -> Value {
        let mut data = json!({"binding": self.key, "exec-always": true});
        if self.repeats {
            data["mode"] = json!("repeat");
        }
        json!({"method": "command/register-binding", "data": data})
    }
}

/// Take these keys, and call `on_press` with the index of each one pressed.
/// Returns only when the connection ends, and Wayfire then gives them back.
pub async fn watch_keys(bindings: &[Binding], on_press: impl Fn(usize)) -> io::Result<()> {
    let socket = gio::Socket::from_fd(connect()?.into()).map_err(io::Error::other)?;
    let connection = socket.connection_factory_create_connection();
    let (input, output) = (connection.input_stream(), connection.output_stream());
    for binding in bindings {
        frames::send(&output, &binding.message()).await?;
    }
    // The replies come in the same order.
    let mut ids = Vec::new();
    loop {
        let message = frames::receive(&input).await?;
        let id = message["binding-id"]
            .as_u64()
            .ok_or_else(|| io::Error::other(message.to_string()))?;
        if message["event"] != "command-binding" {
            ids.push(id);
        } else if let Some(index) = ids.iter().position(|known| *known == id) {
            on_press(index);
        }
    }
}

/// End what a program captures.
pub fn end_capture(id: i64) -> io::Result<()> {
    let reply = call(&json!({"method": "lux-capture/end", "data": {"id": id}}))?;
    if reply["result"] == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(reply.to_string()))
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
    call_within(message, Duration::from_secs(1))
}

fn call_within(message: &Value, time: Duration) -> io::Result<Value> {
    let mut socket = connect()?;
    socket.set_read_timeout(Some(time))?;
    socket.write_all(&frames::frame(&message.to_string()))?;

    let mut len = [0u8; 4];
    socket.read_exact(&mut len)?;
    let len = frames::length(len)?;
    let mut body = vec![0u8; len];
    socket.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_windows_by_focus() {
        let view = |id: i64, focus: i64, above: bool| {
            json!({"id": id, "role": "toplevel", "mapped": true, "minimized": false,
                "last-focus-timestamp": focus, "always-on-top": above, "output-name": "WL-1",
                "geometry": {"x": 0.0, "y": 0.0, "width": 30.0, "height": 40.0}})
        };
        let views = [
            view(1, 5, false),
            view(2, 9, false),
            view(3, 1, true),
            json!({}),
        ];
        let ids: Vec<_> = in_front_first(&views).iter().map(|w| w.id).collect();
        assert_eq!(ids, [3, 2, 1]);
    }

    #[test]
    fn lists_an_apps_windows() {
        let view = |id: i64, parent: i64| {
            json!({"id": id, "parent": parent, "role": "toplevel", "mapped": true,
                "minimized": id == 2, "app-id": "foot", "title": "a"})
        };
        let windows = parse_app_windows(&[view(5, -1), view(2, -1), view(7, 5), json!({})]);
        let ids: Vec<_> = windows.iter().map(|w| (w.id, w.minimized)).collect();
        assert_eq!(ids, [(2, true), (5, false)]);
    }

    #[test]
    fn reads_a_picture() {
        let reply = json!({"result": "ok", "width": 80, "height": 60,
            "window": {"x": 5, "y": 6, "width": 70, "height": 48}});
        let picture = parse_picture(&reply).unwrap();
        assert_eq!((picture.width, picture.height), (80, 60));
        assert_eq!(picture.window, [5, 6, 70, 48]);
        assert_eq!(parse_picture(&json!({"error": "no such window"})), None);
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

    #[test]
    fn reads_who_captures() {
        let message = json!({"event": "lux-capture", "programs": [
            {"id": 3, "pid": 4711, "name": "wf-recorder", "screen": true, "can-end": false},
            {"id": 4}]});
        let programs = parse_capturers(&message).unwrap();
        assert_eq!((programs[0].pid, programs[0].can_end), (4711, false));
        // Rather shown than missed.
        assert!(programs[1].screen);
        assert_eq!(
            parse_capturers(&json!({"error": "No such method found!"})),
            None
        );
    }

    #[test]
    fn reads_whether_the_blur_is_limited() {
        let message = json!({"event": "lux-glass", "limit": true, "windows": false});
        let glass = Glass {
            limit: true,
            windows: false,
        };
        assert_eq!(parse_glass(&message), Some(glass));
        let missing = json!({"error": "No such method found!"});
        assert_eq!(parse_glass(&missing), None);
    }

    #[test]
    fn lists_what_to_share() {
        let window = |id: i64, used: i64| {
            json!({"id": id, "title": "T", "app-id": "a", "role": "toplevel",
                "mapped": true, "minimized": true, "last-focus-timestamp": used})
        };
        let views = vec![
            window(1, 5),
            json!({"id": 2, "role": "desktop-environment"}),
            window(3, 9),
        ];
        let list = parse_shareable(&[json!({"name": "DP-1"})], views);
        let entry = |id| Shareable::Window {
            id,
            title: "T".into(),
            app_id: "a".into(),
        };
        assert_eq!(list, [Shareable::Screen("DP-1".into()), entry(3), entry(1)]);
    }
}
