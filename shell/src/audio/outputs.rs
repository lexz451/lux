//! The outputs sound can go to, from PipeWire's `pw-dump` (pipewire-utils):
//! unlike `wpctl` it tells an output's port, with the name people know it by
//! ("Headphones"), and whether something is plugged in.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    id: u32,
    pub name: String,
    /// The card, monitor or headset it belongs to; may be empty.
    pub device: String,
    pub icon: &'static str,
    /// Where sound goes now.
    pub current: bool,
}

/// Send sound there. What's playing moves along, except what an app or a
/// mixer tied to an output of its own.
pub async fn choose(output: &Output) -> Result<(), glib::Error> {
    let id = output.id.to_string();
    super::run(&["wpctl", "set-default", &id]).await.map(|_| ())
}

/// Follows PipeWire until dropped: calls back with the outputs, soon after the
/// start and whenever something changes, a volume too.
pub struct Watch(gio::Subprocess);

impl Watch {
    /// None when `pw-dump` can't be run.
    pub fn new(changed: Rc<dyn Fn(Vec<Output>)>) -> Option<Watch> {
        let argv = ["pw-dump", "--monitor", "--no-colors"].map(std::ffi::OsStr::new);
        let process = gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDOUT_PIPE).ok()?;
        let lines = gio::DataInputStream::new(&process.stdout_pipe()?);
        // Reaped when it exits.
        process.wait_async(None::<&gio::Cancellable>, |_| {});
        let objects: Rc<RefCell<Objects>> = Rc::default();
        let waiting = Rc::new(Cell::new(false));
        glib::spawn_future_local(async move {
            // It prints a list of everything, then one of what changed for
            // each change. Only their brackets start a line.
            let mut list = Vec::new();
            // The first is thousands of lines, just as the command center opens:
            // after drawing, or its animation stops until they're read.
            while let Ok(line) = lines.read_line_future(glib::Priority::LOW).await
                && let Some(line) = line
            {
                list.extend_from_slice(&line);
                if line[..] != *b"]" {
                    continue;
                }
                let news = serde_json::from_slice(&std::mem::take(&mut list));
                if !news.is_ok_and(|news| update(&mut objects.borrow_mut(), news))
                    || waiting.replace(true)
                {
                    continue;
                }
                let (changed, waiting) = (Rc::clone(&changed), Rc::clone(&waiting));
                let objects = Rc::clone(&objects);
                glib::timeout_add_local_once(Duration::from_millis(60), move || {
                    waiting.set(false);
                    let outputs = parse(&objects.borrow());
                    changed(outputs);
                });
            }
        });
        Some(Watch(process))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.force_exit();
    }
}

/// PipeWire's objects by ID, those that matter here.
type Objects = BTreeMap<u64, Value>;

/// Take in what `pw-dump` printed. False if none of it matters: programs that
/// connect, as `wpctl` does each time it reads the volume.
fn update(objects: &mut Objects, news: Vec<Value>) -> bool {
    let mut matters = false;
    for object in news {
        let Some(id) = object["id"].as_u64() else {
            continue;
        };
        matters |= if ["Node", "Device", "Metadata"]
            .iter()
            .any(|kind| is(&object, kind))
        {
            merge(objects, id, object);
            true
        } else {
            // Gone, which it says without the type, or something else.
            objects.remove(&id).is_some()
        };
    }
    matters
}

/// A changed node or device is printed in full, but metadata only with the
/// entries that changed: a new default input comes without the default output.
fn merge(objects: &mut Objects, id: u64, mut object: Value) {
    let old = objects.remove(&id).filter(|old| is(old, "Metadata"));
    if let Some(Value::Array(mut entries)) = old.map(|mut old| old["metadata"].take())
        && let Some(news) = object["metadata"].as_array_mut()
    {
        entries.retain(|old| {
            !news
                .iter()
                .any(|new| new["subject"] == old["subject"] && new["key"] == old["key"])
        });
        news.append(&mut entries);
    }
    objects.insert(id, object);
}

fn is(object: &Value, kind: &str) -> bool {
    object["type"]
        .as_str()
        .is_some_and(|name| name.strip_prefix("PipeWire:Interface:") == Some(kind))
}

fn parse(objects: &Objects) -> Vec<Output> {
    let default = objects
        .values()
        .filter(|object| is(object, "Metadata") && object["props"]["metadata.name"] == "default")
        .flat_map(|object| object["metadata"].as_array().into_iter().flatten())
        .find(|entry| entry["key"] == "default.audio.sink")
        .and_then(|entry| entry["value"]["name"].as_str());

    let mut outputs: Vec<Output> = objects
        .values()
        .filter(|object| {
            is(object, "Node") && object["info"]["props"]["media.class"] == "Audio/Sink"
        })
        .filter_map(|node| {
            let props = &node["info"]["props"];
            let current = default.is_some() && props["node.name"].as_str() == default;
            let device = number(&props["device.id"])
                .and_then(|id| objects.get(&id))
                .filter(|object| is(object, "Device"));
            let port = device.and_then(|device| {
                let routes = device["info"]["params"]["Route"].as_array()?;
                routes.iter().find(|route| {
                    route["direction"] == "Output"
                        && number(&route["device"]) == number(&props["card.profile.device"])
                })
            });
            // Nothing plugged in.
            if !current && port.is_some_and(|port| port["available"] == "no") {
                return None;
            }
            let text = |value: &Value| {
                let text = value.as_str().map(str::trim)?;
                (!text.is_empty()).then(|| text.to_owned())
            };
            let own = text(&props["node.description"])
                .or_else(|| text(&props["node.nick"]))
                .or_else(|| text(&props["node.name"]))?;
            let card = device.map_or(&Value::Null, |device| &device["info"]["props"]);
            let port_name = port.and_then(|port| text(&port["description"]));
            let of = port
                .and_then(|port| info(port, "device.product.name"))
                .map(str::to_owned)
                .or_else(|| text(&card["device.description"]));
            let (name, device) = match port_name {
                Some(name) => (name, of.unwrap_or_default()),
                None => (own, String::new()),
            };
            Some(Output {
                id: number(&node["id"])?.try_into().ok()?,
                name,
                device,
                icon: icon(port, card),
                current,
            })
        })
        .collect();
    // PipeWire's order changes as devices come and go.
    outputs.sort_by_key(|output| (output.name.to_lowercase(), output.id));
    outputs
}

/// Properties are numbers or numbers in a string.
fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

/// A port's own properties: a count, then names and values in turn.
fn info<'a>(port: &'a Value, name: &str) -> Option<&'a str> {
    let all = port["info"].as_array()?;
    let at = all.iter().position(|entry| entry == name)?;
    all.get(at + 1)?.as_str().filter(|value| !value.is_empty())
}

fn icon(port: Option<&Value>, card: &Value) -> &'static str {
    let kind = port.and_then(|port| info(port, "port.type"));
    let form = card["device.form-factor"].as_str();
    match kind.or(form) {
        Some("headphones" | "headphone") => "audio-headphones-symbolic",
        Some("headset" | "hands-free" | "handset") => "audio-headset-symbolic",
        Some("hdmi" | "tv") => "video-display-symbolic",
        _ => "audio-speakers-symbolic",
    }
}

#[cfg(test)]
mod tests {
    use super::{Objects, Output, update};
    use serde_json::{Value, json};

    fn parse(dump: &Value) -> Vec<Output> {
        let mut objects = Objects::new();
        update(&mut objects, dump.as_array().unwrap().clone());
        super::parse(&objects)
    }

    fn sink(id: u32, name: &str, props: Value) -> Value {
        let mut all = json!({ "media.class": "Audio/Sink", "node.name": name });
        let props = props.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(props);
        json!({ "id": id, "type": "PipeWire:Interface:Node", "info": { "props": all } })
    }

    fn card(routes: Value) -> Value {
        json!({
            "id": 40,
            "type": "PipeWire:Interface:Device",
            "info": {
                "props": { "device.description": "Built-in Audio" },
                "params": { "Route": routes },
            },
        })
    }

    fn default(name: &str) -> Value {
        json!({
            "id": 30,
            "type": "PipeWire:Interface:Metadata",
            "props": { "metadata.name": "default" },
            "metadata": [
                { "subject": 0, "key": "default.configured.audio.sink", "value": { "name": "x" } },
                { "subject": 0, "key": "default.audio.sink", "value": { "name": name } },
            ],
        })
    }

    #[test]
    fn names_come_from_the_port_and_its_device() {
        let dump = json!([
            sink(
                51,
                "hdmi",
                json!({ "device.id": 40, "card.profile.device": 3, "node.description": "Built-in Audio HDMI 1" })
            ),
            sink(
                50,
                "analog",
                json!({ "device.id": "40", "card.profile.device": "0" })
            ),
            sink(
                52,
                "hdmi2",
                json!({ "device.id": 40, "card.profile.device": 7 })
            ),
            card(json!([
                { "direction": "Input", "device": 0, "description": "Microphone", "available": "yes" },
                { "direction": "Output", "device": 0, "description": "Headphones", "available": "yes",
                  "info": [1, "port.type", "headphones"] },
                { "direction": "Output", "device": 3, "description": "HDMI / DisplayPort", "available": "yes",
                  "info": [2, "port.type", "hdmi", "device.product.name", "DELL U2723QE"] },
                { "direction": "Output", "device": 7, "description": "HDMI / DisplayPort 2", "available": "no" },
            ])),
            default("analog"),
        ]);
        let outputs = parse(&dump);
        let shown: Vec<_> = outputs
            .iter()
            .map(|o| (o.id, &*o.name, &*o.device, o.icon, o.current))
            .collect();
        // The second HDMI port has nothing plugged in.
        assert_eq!(
            shown,
            [
                (
                    51,
                    "HDMI / DisplayPort",
                    "DELL U2723QE",
                    "video-display-symbolic",
                    false
                ),
                (
                    50,
                    "Headphones",
                    "Built-in Audio",
                    "audio-headphones-symbolic",
                    true
                ),
            ]
        );
    }

    #[test]
    fn sinks_without_a_device_use_their_own_name() {
        let dump = json!([
            sink(60, "effects", json!({ "node.description": "Easy Effects Sink" })),
            sink(61, "plain", json!({})),
            { "id": 62, "type": "PipeWire:Interface:Node",
              "info": { "props": { "media.class": "Audio/Sink/Internal", "node.name": "raw" } } },
            { "id": 63, "type": "PipeWire:Interface:Node", "info": null },
        ]);
        let names: Vec<_> = parse(&dump)
            .into_iter()
            .map(|o| (o.name, o.current))
            .collect();
        assert_eq!(
            names,
            [
                ("Easy Effects Sink".into(), false),
                ("plain".to_owned(), false)
            ]
        );
    }

    #[test]
    fn keeps_up_with_changes() {
        let mut objects = Objects::new();
        let client = json!({ "id": 9, "type": "PipeWire:Interface:Client", "info": {} });
        let gone = |id: u32| json!({ "id": id, "info": null });
        assert!(update(
            &mut objects,
            vec![
                sink(1, "a", json!({})),
                sink(2, "b", json!({})),
                default("a")
            ]
        ));
        assert!(!update(&mut objects, vec![client]));
        assert!(!update(&mut objects, vec![gone(9)]));
        assert!(update(&mut objects, vec![default("b")]));
        assert!(update(&mut objects, vec![gone(1)]));
        // Another default input: the output stays the current one.
        let mut input = default("");
        input["metadata"] = json!([
            { "subject": 0, "key": "default.audio.source", "value": { "name": "microphone" } },
        ]);
        assert!(update(&mut objects, vec![input]));
        let outputs = super::parse(&objects);
        assert_eq!(outputs.len(), 1);
        assert!(outputs[0].current);
    }
}
