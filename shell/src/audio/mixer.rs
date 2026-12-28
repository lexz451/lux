//! A connection to PipeWire that knows the default output's volume at any time
//! and sets it, without starting a program for each key press. It runs on GTK's
//! main loop, without a thread, and does nothing until PipeWire has news.
//!
//! An output that belongs to a sound card has its volume on the card's route
//! (its port), where WirePlumber also remembers it. One without a card, such as
//! a filter or a speaker on the network, has it on the node. This is what
//! WirePlumber's own mixer does.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::os::fd::AsRawFd;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::glib;
use pipewire as pw;
use pw::device::{Device, DeviceChangeMask, DeviceListener};
use pw::metadata::{Metadata, MetadataListener};
use pw::node::{Node, NodeChangeMask, NodeListener};
use pw::registry::{GlobalObject, RegistryRc};
use pw::spa::param::ParamType;
use pw::spa::pod::deserialize::PodDeserializer;
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{Object, Pod, Property, Value, ValueArray};
use pw::spa::sys;
use pw::spa::utils::dict::DictRef;
use pw::types::ObjectType;

/// How long what was set last counts, not what PipeWire says: until then it may
/// be a step behind, and a held key would step from there.
const SETTLE: Duration = Duration::from_millis(300);
const RETRY: Duration = Duration::from_secs(2);

/// As PipeWire has them: a factor for each channel, and mute.
#[derive(Clone, Debug, PartialEq)]
struct Levels {
    channels: Vec<f32>,
    muted: bool,
}

impl Levels {
    /// From 0 to 1 as people see it: the cube root of the factor, as everywhere
    /// in PipeWire and PulseAudio. The loudest channel counts.
    fn volume(&self) -> f64 {
        f64::from(self.channels.iter().copied().fold(0.0, f32::max)).cbrt()
    }

    /// The balance between the channels stays.
    fn set_volume(&mut self, volume: f64) {
        let factor = volume.powi(3) as f32;
        let loudest = self.channels.iter().copied().fold(0.0, f32::max);
        for channel in &mut self.channels {
            *channel = if loudest > 0.0 {
                *channel / loudest * factor
            } else {
                factor
            };
        }
    }

    fn read(props: &Object) -> Option<Levels> {
        let Value::ValueArray(ValueArray::Float(channels)) =
            value(props, sys::SPA_PROP_channelVolumes)?
        else {
            return None;
        };
        let muted = matches!(value(props, sys::SPA_PROP_mute), Some(Value::Bool(true)));
        (!channels.is_empty()).then(|| Levels {
            channels: channels.clone(),
            muted,
        })
    }

    fn props(&self) -> Object {
        Object {
            type_: sys::SPA_TYPE_OBJECT_Props,
            id: sys::SPA_PARAM_Route,
            properties: vec![
                Property::new(sys::SPA_PROP_mute, Value::Bool(self.muted)),
                Property::new(
                    sys::SPA_PROP_channelVolumes,
                    Value::ValueArray(ValueArray::Float(self.channels.clone())),
                ),
            ],
        }
    }
}

/// A port of a card that's in use.
#[derive(Clone, Debug, PartialEq)]
struct Route {
    index: i32,
    /// The part of the card it's for: a node's `card.profile.device`.
    device: i32,
    levels: Levels,
}

impl Route {
    fn read(route: &Object) -> Option<Route> {
        let int = |key| match value(route, key) {
            Some(Value::Int(number)) => Some(*number),
            _ => None,
        };
        let Some(Value::Object(props)) = value(route, sys::SPA_PARAM_ROUTE_props) else {
            return None;
        };
        Some(Route {
            index: int(sys::SPA_PARAM_ROUTE_index)?,
            device: int(sys::SPA_PARAM_ROUTE_device)?,
            levels: Levels::read(props)?,
        })
    }

    fn param(&self) -> Object {
        Object {
            type_: sys::SPA_TYPE_OBJECT_ParamRoute,
            id: sys::SPA_PARAM_Route,
            properties: vec![
                Property::new(sys::SPA_PARAM_ROUTE_index, Value::Int(self.index)),
                Property::new(sys::SPA_PARAM_ROUTE_device, Value::Int(self.device)),
                Property::new(
                    sys::SPA_PARAM_ROUTE_props,
                    Value::Object(self.levels.props()),
                ),
                // Remembered for the next time it's plugged in.
                Property::new(sys::SPA_PARAM_ROUTE_save, Value::Bool(true)),
            ],
        }
    }
}

fn value(object: &Object, key: u32) -> Option<&Value> {
    let property = object.properties.iter().find(|p| p.key == key)?;
    Some(&property.value)
}

fn read(pod: Option<&Pod>) -> Option<Object> {
    match PodDeserializer::deserialize_any_from(pod?.as_bytes()) {
        Ok((_, Value::Object(object))) => Some(object),
        _ => None,
    }
}

fn write(object: Object) -> Option<Vec<u8>> {
    let (bytes, _) =
        PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(object)).ok()?;
    Some(bytes.into_inner())
}

/// `{"name": "..."}`
fn default_name(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value["name"].as_str().map(str::to_owned)
}

// In these three the listener goes first, then what it listens to.
struct Sink {
    _listener: NodeListener,
    node: Node,
    name: String,
    /// The card and the part of it, if it has one.
    card: Option<(u32, i32)>,
    levels: Option<Levels>,
}

struct Card {
    _listener: DeviceListener,
    device: Device,
    routes: Vec<Route>,
}

#[derive(Default)]
struct State {
    sinks: BTreeMap<u32, Sink>,
    cards: BTreeMap<u32, Card>,
    metadata: Option<(u32, MetadataListener, Metadata)>,
    /// The default output's name.
    default: Option<String>,
    asked: Option<(Instant, Levels)>,
}

impl State {
    fn sink(&self) -> Option<&Sink> {
        let name = self.default.as_ref()?;
        self.sinks.values().find(|sink| sink.name == *name)
    }

    fn route(&self, sink: &Sink) -> Option<(&Card, &Route)> {
        let (id, part) = sink.card?;
        let card = self.cards.get(&id)?;
        let route = card.routes.iter().find(|route| route.device == part)?;
        Some((card, route))
    }

    fn levels(&self) -> Option<Levels> {
        let sink = self.sink()?;
        if let Some((at, levels)) = &self.asked
            && at.elapsed() < SETTLE
        {
            return Some(levels.clone());
        }
        match self.route(sink) {
            Some((_, route)) => Some(route.levels.clone()),
            None => sink.levels.clone(),
        }
    }

    fn set(&mut self, levels: Levels) -> Option<()> {
        let sink = self.sink()?;
        if let Some((card, route)) = self.route(sink) {
            let route = Route {
                levels: levels.clone(),
                ..route.clone()
            };
            let param = write(route.param())?;
            card.device
                .set_param(ParamType::Route, 0, Pod::from_bytes(&param)?);
        } else {
            let mut props = levels.props();
            props.id = sys::SPA_PARAM_Props;
            let param = write(props)?;
            sink.node
                .set_param(ParamType::Props, 0, Pod::from_bytes(&param)?);
        }
        self.asked = Some((Instant::now(), levels));
        Some(())
    }
}

type Shared = Rc<RefCell<State>>;

// Dropped in this order.
struct Connection {
    source: Option<glib::SourceId>,
    state: Shared,
    _registry_listener: pw::registry::Listener,
    _registry: RegistryRc,
    _core_listener: pw::core::Listener,
    _core: pw::core::CoreRc,
    _context: pw::context::ContextRc,
    _main_loop: pw::main_loop::MainLoopRc,
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
        // Out of the cell first: what is dropped may look at it.
        drop(self.state.take());
    }
}

thread_local! {
    static CONNECTION: RefCell<Option<Connection>> = const { RefCell::new(None) };
}

/// Connect, and again whenever PipeWire was restarted.
pub fn start() {
    match connect() {
        Ok(connection) => CONNECTION.set(Some(connection)),
        Err(err) => {
            eprintln!("lux-shell: sound: {err}");
            glib::timeout_add_local_once(RETRY, start);
        }
    }
}

/// The volume (1 is 100%) and whether it's muted. None without an output.
pub fn get() -> Option<(f64, bool)> {
    let levels = with_state(|state| state.levels())?;
    Some((levels.volume(), levels.muted))
}

/// Set the volume, mute, or both. None without an output.
pub fn set(volume: Option<f64>, muted: Option<bool>) -> Option<()> {
    with_state(|state| {
        let mut levels = state.levels()?;
        if let Some(volume) = volume {
            levels.set_volume(volume);
        }
        levels.muted = muted.unwrap_or(levels.muted);
        state.set(levels)
    })
}

fn with_state<T>(use_it: impl FnOnce(&mut State) -> Option<T>) -> Option<T> {
    CONNECTION.with_borrow(|connection| use_it(&mut connection.as_ref()?.state.borrow_mut()))
}

fn connect() -> Result<Connection, pw::Error> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;
    let registry = core.get_registry_rc()?;
    let state = Shared::default();

    let core_listener = core
        .add_listener_local()
        .error(|id, _, code, message| {
            // Others are about one object, such as one that's gone already.
            if id == pw::core::PW_ID_CORE && code == -libc::EPIPE {
                eprintln!("lux-shell: sound: lost PipeWire ({message})");
                // Not from in here, which belongs to the connection.
                glib::idle_add_local_once(|| {
                    CONNECTION.set(None);
                    glib::timeout_add_local_once(RETRY, start);
                });
            }
        })
        .register();
    let registry_listener = registry
        .add_listener_local()
        .global({
            let registry = registry.downgrade();
            let state = Rc::downgrade(&state);
            move |object| {
                if let (Some(registry), Some(state)) = (registry.upgrade(), state.upgrade()) {
                    added(&registry, &state, object);
                }
            }
        })
        .global_remove({
            let state = Rc::downgrade(&state);
            move |id| {
                if let Some(state) = state.upgrade() {
                    removed(&state, id);
                }
            }
        })
        .register();

    let events = main_loop.clone();
    let source = glib_unix::unix_fd_add_local(
        main_loop.loop_().fd().as_raw_fd(),
        glib::IOCondition::IN,
        move |_, _| {
            events.loop_().iterate(pw::loop_::Timeout::None);
            glib::ControlFlow::Continue
        },
    );
    Ok(Connection {
        source: Some(source),
        state,
        _registry_listener: registry_listener,
        _registry: registry,
        _core_listener: core_listener,
        _core: core,
        _context: context,
        _main_loop: main_loop,
    })
}

fn added(registry: &RegistryRc, state: &Shared, object: &GlobalObject<&DictRef>) {
    let Some(props) = object.props else { return };
    let id = object.id;
    let weak = Rc::downgrade(state);
    match (&object.type_, props.get("media.class")) {
        (ObjectType::Node, Some("Audio/Sink")) => {
            let (Some(name), Ok(node)) = (props.get("node.name"), registry.bind::<Node, _>(object))
            else {
                return;
            };
            let sink = Sink {
                _listener: listen_to_sink(&node, id, weak),
                node,
                name: name.to_owned(),
                card: None,
                levels: None,
            };
            state.borrow_mut().sinks.insert(id, sink);
        }
        (ObjectType::Device, Some("Audio/Device")) => {
            let Ok(device) = registry.bind::<Device, _>(object) else {
                return;
            };
            let card = Card {
                _listener: listen_to_card(&device, id, weak),
                device,
                routes: Vec::new(),
            };
            state.borrow_mut().cards.insert(id, card);
        }
        (ObjectType::Metadata, _) if props.get("metadata.name") == Some("default") => {
            let Ok(metadata) = registry.bind::<Metadata, _>(object) else {
                return;
            };
            let listener = metadata
                .add_listener_local()
                .property(move |_, key, _, value| {
                    // No key: all are gone.
                    if key.is_none_or(|key| key == "default.audio.sink")
                        && let Some(state) = weak.upgrade()
                    {
                        let mut state = state.borrow_mut();
                        state.default = value.and_then(default_name);
                        state.asked = None;
                    }
                    0
                })
                .register();
            state.borrow_mut().metadata = Some((id, listener, metadata));
        }
        _ => {}
    }
}

// Both ask for the values at each change. Subscribing to them isn't enough: for
// what WirePlumber brings, which is every real card, PipeWire then sends the first
// ones and never again.
fn listen_to_sink(node: &Node, id: u32, state: Weak<RefCell<State>>) -> NodeListener {
    let on_param = state.clone();
    node.add_listener_local()
        .info(move |info| {
            let number = |key| info.props()?.get(key)?.parse::<u32>().ok();
            if let Some(state) = state.upgrade()
                && let Some(sink) = state.borrow_mut().sinks.get_mut(&id)
            {
                if let (Some(card), Some(part)) =
                    (number("device.id"), number("card.profile.device"))
                {
                    sink.card = Some((card, part as i32));
                }
                if info.change_mask().contains(NodeChangeMask::PARAMS) {
                    sink.node
                        .enum_params(0, Some(ParamType::Props), 0, u32::MAX);
                }
            }
        })
        .param(move |_, _, _, _, pod| {
            // Filters have a second one, for their own settings.
            if let Some(levels) = read(pod).as_ref().and_then(Levels::read)
                && let Some(state) = on_param.upgrade()
                && let Some(sink) = state.borrow_mut().sinks.get_mut(&id)
            {
                sink.levels = Some(levels);
            }
        })
        .register()
}

fn listen_to_card(device: &Device, id: u32, state: Weak<RefCell<State>>) -> DeviceListener {
    let on_param = state.clone();
    device
        .add_listener_local()
        .info(move |info| {
            if info.change_mask().contains(DeviceChangeMask::PARAMS)
                && let Some(state) = state.upgrade()
                && let Some(card) = state.borrow().cards.get(&id)
            {
                card.device
                    .enum_params(0, Some(ParamType::Route), 0, u32::MAX);
            }
        })
        .param(move |_, _, index, _, pod| {
            if let Some(state) = on_param.upgrade()
                && let Some(card) = state.borrow_mut().cards.get_mut(&id)
            {
                // All of them come each time, from 0.
                if index == 0 {
                    card.routes.clear();
                }
                card.routes.extend(read(pod).as_ref().and_then(Route::read));
            }
        })
        .register()
}

fn removed(state: &Shared, id: u32) {
    let mut state = state.borrow_mut();
    let sink = state.sinks.remove(&id);
    let card = state.cards.remove(&id);
    let metadata = state.metadata.take_if(|(of, ..)| *of == id);
    if metadata.is_some() {
        state.default = None;
    }
    drop(state);
    drop((sink, card, metadata));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(channels: &[f32], muted: bool) -> Levels {
        Levels {
            channels: channels.to_vec(),
            muted,
        }
    }

    #[test]
    fn volume_is_the_cube_root() {
        assert!((levels(&[0.125, 0.125], false).volume() - 0.5).abs() < 1e-6);
        let mut set = levels(&[1.0; 2], false);
        set.set_volume(0.4);
        assert!((set.volume() - 0.4).abs() < 1e-6);
    }

    #[test]
    fn balance_stays() {
        let mut uneven = levels(&[0.5, 0.25], false);
        uneven.set_volume(1.0);
        assert_eq!(uneven.channels, [1.0, 0.5]);
        // From silence there is none to keep.
        let mut silent = levels(&[0.0, 0.0], true);
        silent.set_volume(0.5);
        assert_eq!(silent.channels, [0.125, 0.125]);
        assert!(silent.muted);
    }

    #[test]
    fn a_route_comes_back_as_it_was_written() {
        let route = Route {
            index: 3,
            device: 1,
            levels: levels(&[0.5, 0.25], true),
        };
        let bytes = write(route.param()).unwrap();
        let object = read(Pod::from_bytes(&bytes)).unwrap();
        assert_eq!(Route::read(&object), Some(route));
    }

    #[test]
    fn reads_the_default_outputs_name() {
        assert_eq!(
            default_name(r#"{"name":"speakers"}"#),
            Some("speakers".into())
        );
        assert_eq!(default_name("null"), None);
    }
}
