//! Whether someone plays an instrument or sings: how loud it is where a program already
//! records from, such as a guitar amplifier. Only the peak of each tenth of a second is
//! looked at, for ten seconds, and none of the sound is kept.
//!
//! It connects to the very ports the program uses, and lets go when the program does, so
//! no microphone is ever opened for this. The links are passive and the node async: it
//! doesn't keep a device awake, and nobody's sound waits for this process.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::os::fd::AsRawFd;
use std::rc::{Rc, Weak};

use gtk::glib;
use pipewire as pw;
use pw::link::Link;
use pw::properties::properties;
use pw::registry::GlobalObject;
use pw::spa::param::ParamType;
use pw::spa::param::audio::{AudioFormat, AudioInfoRaw};
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{Object, Pod, Value};
use pw::spa::utils::dict::DictRef;
use pw::spa::utils::{Direction, SpaTypes};
use pw::stream::{StreamFlags, StreamListener, StreamRc};
use pw::types::ObjectType;

const RATE: u32 = 48000;
/// A tenth of a second.
const BLOCK: usize = RATE as usize / 10;
const BLOCKS: usize = 100;
/// Of these, the first after a new connection don't count: they start from silence.
const START: usize = 10;
/// -50 dB. An input with nothing on it is far below, a guitar far above.
const LOUD: f32 = 0.003;
/// 6 dB between the loudest and the quietest. Hum stays as loud as it is.
const LIVELY: f32 = 2.0;

// Dropped in this order.
pub struct Sound {
    source: Option<glib::SourceId>,
    lost: Rc<Cell<bool>>,
    meter: Rc<RefCell<Meter>>,
    graph: Rc<RefCell<Graph>>,
    _registry_listener: pw::registry::Listener,
    _registry: pw::registry::RegistryRc,
    _stream_listener: StreamListener<()>,
    _stream: StreamRc,
    _core_listener: pw::core::Listener,
    _core: pw::core::CoreRc,
    _context: pw::context::ContextRc,
    _main_loop: pw::main_loop::MainLoopRc,
}

impl Drop for Sound {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
        // Out of the cell first: what is dropped may look at it.
        drop(self.graph.take());
    }
}

impl Sound {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        pw::init();
        let main_loop = pw::main_loop::MainLoopRc::new(None)?;
        let context = pw::context::ContextRc::new(&main_loop, None)?;
        let core = context.connect_rc(None)?;
        let lost = Rc::new(Cell::new(false));
        let core_listener = core
            .add_listener_local()
            .error({
                let lost = Rc::clone(&lost);
                move |id, _, code, _| {
                    if id == pw::core::PW_ID_CORE && code == -libc::EPIPE {
                        lost.set(true);
                    }
                }
            })
            .register();

        let stream = StreamRc::new(
            core.clone(),
            "lux-bridge",
            properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CATEGORY => "Monitor",
                *pw::keys::MEDIA_NAME => "Whether someone plays",
                *pw::keys::STREAM_MONITOR => "true",
                *pw::keys::NODE_PASSIVE => "true",
                "node.async" => "true",
                // Only the links made here.
                *pw::keys::NODE_AUTOCONNECT => "false",
            },
        )?;
        let meter = Rc::new(RefCell::new(Meter::default()));
        let stream_listener = stream
            .add_local_listener::<()>()
            .process({
                let meter = Rc::clone(&meter);
                move |stream, ()| {
                    while let Some(mut buffer) = stream.dequeue_buffer() {
                        let Some(data) = buffer.datas_mut().first_mut() else {
                            continue;
                        };
                        let start = data.chunk().offset() as usize;
                        let end = start + data.chunk().size() as usize;
                        if let Some(bytes) = data.data().and_then(|data| data.get(start..end)) {
                            meter.borrow_mut().take(bytes);
                        }
                    }
                }
            })
            .register()?;
        let format = format()?;
        let format = Pod::from_bytes(&format).ok_or("no format")?;
        // Not RT_PROCESS: `process` runs here, on the main loop.
        stream.connect(
            Direction::Input,
            None,
            StreamFlags::MAP_BUFFERS,
            &mut [format],
        )?;

        let registry = core.get_registry_rc()?;
        let graph = Rc::new(RefCell::new(Graph::default()));
        let refresh = {
            let core = core.downgrade();
            let stream = stream.downgrade();
            let meter = Rc::clone(&meter);
            Rc::new(
                move |graph: &Weak<RefCell<Graph>>, change: &dyn Fn(&mut Graph)| {
                    let (Some(graph), Some(core), Some(stream)) =
                        (graph.upgrade(), core.upgrade(), stream.upgrade())
                    else {
                        return;
                    };
                    let mut graph = graph.borrow_mut();
                    change(&mut graph);
                    if graph.follow(&core, stream.node_id()) {
                        meter.borrow_mut().restart();
                    }
                },
            )
        };
        let registry_listener = registry
            .add_listener_local()
            .global({
                let refresh = Rc::clone(&refresh);
                let graph = Rc::downgrade(&graph);
                move |object| refresh(&graph, &|graph| graph.added(object))
            })
            .global_remove({
                let graph = Rc::downgrade(&graph);
                move |id| refresh(&graph, &|graph| graph.removed(id))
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
        Ok(Sound {
            source: Some(source),
            lost,
            meter,
            graph,
            _registry_listener: registry_listener,
            _registry: registry,
            _stream_listener: stream_listener,
            _stream: stream,
            _core_listener: core_listener,
            _core: core,
            _context: context,
            _main_loop: main_loop,
        })
    }

    /// PipeWire is gone, and this with it.
    pub fn lost(&self) -> bool {
        self.lost.get()
    }

    /// Whether someone played in the last ten seconds.
    pub fn played(&self) -> bool {
        self.meter.borrow().played()
    }
}

/// One channel, into which everything that's connected is mixed.
fn format() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(1);
    let object = Value::Object(Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    });
    let (cursor, _) = PodSerializer::serialize(Cursor::new(Vec::new()), &object)?;
    Ok(cursor.into_inner())
}

/// A link between two programs or devices: the nodes and ports at its ends.
#[derive(Clone, Copy)]
struct Ends {
    from: (u32, u32),
    to: u32,
}

/// What PipeWire has, as far as it matters here.
#[derive(Default)]
struct Graph {
    /// Their `media.class`; JACK programs have none.
    nodes: HashMap<u32, String>,
    /// The ports sound goes into, and their nodes.
    inputs: HashMap<u32, u32>,
    links: HashMap<u32, Ends>,
    /// Ours, by the port they come from.
    ours: HashMap<u32, Link>,
}

impl Graph {
    fn added(&mut self, object: &GlobalObject<&DictRef>) {
        let Some(props) = object.props else { return };
        let number = |key| props.get(key)?.parse::<u32>().ok();
        match object.type_ {
            ObjectType::Node => {
                let class = props.get("media.class").unwrap_or_default();
                self.nodes.insert(object.id, class.to_owned());
            }
            ObjectType::Port if props.get("port.direction") == Some("in") => {
                if let Some(node) = number("node.id") {
                    self.inputs.insert(object.id, node);
                }
            }
            ObjectType::Link => {
                if let (Some(node), Some(port), Some(to)) = (
                    number("link.output.node"),
                    number("link.output.port"),
                    number("link.input.node"),
                ) {
                    let from = (node, port);
                    self.links.insert(object.id, Ends { from, to });
                }
            }
            _ => {}
        }
    }

    fn removed(&mut self, id: u32) {
        self.nodes.remove(&id);
        self.inputs.remove(&id);
        self.links.remove(&id);
    }

    /// The ports of microphones and instruments that programs record from.
    fn recorded(&self, us: u32) -> HashSet<u32> {
        let class = |node| self.nodes.get(&node).map_or("", String::as_str);
        self.links
            .values()
            .filter(|link| {
                let from = class(link.from.0);
                // PipeWire's own parts, such as those that take an interface apart.
                let inside = class(link.to).ends_with("/Internal");
                (from.starts_with("Audio/Source") || from.starts_with("Audio/Duplex"))
                    && !inside
                    && link.to != us
            })
            .map(|link| link.from.1)
            .collect()
    }

    /// Connect to the ports programs record from, and to no others. Whether that changed.
    fn follow(&mut self, core: &pw::core::CoreRc, us: u32) -> bool {
        let Some(input) = self.inputs.iter().find(|(_, node)| **node == us) else {
            return false;
        };
        let input = input.0.to_string();
        let recorded = self.recorded(us);
        let gone = self.ours.extract_if(|port, _| !recorded.contains(port));
        let gone: Vec<_> = gone.collect();
        let mut changed = !gone.is_empty();
        for (_, link) in gone {
            let _ = core.destroy_object(link);
        }
        for port in recorded {
            if self.ours.contains_key(&port) {
                continue;
            }
            let link = core.create_object::<Link>(
                "link-factory",
                &properties! {
                    *pw::keys::LINK_OUTPUT_PORT => port.to_string(),
                    *pw::keys::LINK_INPUT_PORT => input.as_str(),
                    *pw::keys::LINK_PASSIVE => "true",
                },
            );
            if let Ok(link) = link {
                self.ours.insert(port, link);
                changed = true;
            }
        }
        changed
    }
}

/// The loudest sample of each block.
#[derive(Default)]
struct Meter {
    peaks: VecDeque<f32>,
    /// Blocks still to leave out.
    skip: usize,
    /// The block that isn't full yet.
    peak: f32,
    samples: usize,
}

impl Meter {
    fn restart(&mut self) {
        *self = Meter {
            skip: START,
            ..Meter::default()
        };
    }

    fn take(&mut self, bytes: &[u8]) {
        for sample in bytes.as_chunks::<4>().0 {
            let sample = f32::from_le_bytes(*sample);
            self.peak = self.peak.max(sample.abs());
            self.samples += 1;
            if self.samples == BLOCK {
                self.samples = 0;
                let peak = std::mem::take(&mut self.peak);
                if self.skip > 0 {
                    self.skip -= 1;
                    continue;
                }
                self.peaks.truncate(BLOCKS - 1);
                self.peaks.push_front(peak);
            }
        }
    }

    fn played(&self) -> bool {
        let loudest = self.peaks.iter().copied().fold(0.0, f32::max);
        let quietest = self.peaks.iter().copied().fold(f32::INFINITY, f32::min);
        loudest >= LOUD && loudest >= quietest * LIVELY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of a 110 Hz tone, as loud as `loud` says at each moment.
    fn tone(meter: &mut Meter, seconds: usize, loud: impl Fn(f32) -> f32) {
        for sample in 0..seconds * RATE as usize {
            let time = sample as f32 / RATE as f32;
            let value = (time * 110.0 * std::f32::consts::TAU).sin() * loud(time);
            meter.take(&value.to_le_bytes());
        }
    }

    fn played(loud: impl Fn(f32) -> f32) -> bool {
        let mut meter = Meter::default();
        meter.restart();
        tone(&mut meter, 5, loud);
        meter.played()
    }

    #[test]
    fn a_plucked_string_is_played() {
        // Each second one that fades, also a quiet one.
        assert!(played(|time| 0.3 * (-3.0 * time.fract()).exp()));
        assert!(played(|time| 0.01 * (-3.0 * time.fract()).exp()));
    }

    #[test]
    fn silence_and_hum_are_not() {
        assert!(!Meter::default().played());
        assert!(!played(|_| 0.0));
        assert!(!played(|_| 0.05));
        // Too quiet, though it changes.
        assert!(!played(|time| 0.001 * (-3.0 * time.fract()).exp()));
    }

    #[test]
    fn it_is_over_after_ten_seconds() {
        let mut meter = Meter::default();
        tone(&mut meter, 2, |time| 0.3 * (-3.0 * time.fract()).exp());
        assert!(meter.played());
        tone(&mut meter, 11, |_| 0.0);
        assert!(!meter.played());
        assert_eq!(meter.peaks.len(), BLOCKS);
    }

    #[test]
    fn only_what_a_program_records_from_is_followed() {
        let mut graph = Graph::default();
        for (id, class) in [
            (1, "Audio/Source"),
            (2, "Audio/Sink"),
            (3, "Stream/Input/Audio/Internal"),
            (4, ""),
            (5, "Stream/Input/Audio"),
            (9, "Stream/Input/Audio"),
        ] {
            graph.nodes.insert(id, class.to_owned());
        }
        // An interface taken apart, a recorded speaker, this program itself.
        for (id, from, to) in [(20, (1, 10), 3), (21, (2, 12), 5), (22, (1, 11), 9)] {
            graph.links.insert(id, Ends { from, to });
        }
        assert!(graph.recorded(9).is_empty());
        let (from, to) = ((1, 11), 4);
        graph.links.insert(23, Ends { from, to });
        assert_eq!(graph.recorded(9), HashSet::from([11]));
        graph.removed(23);
        assert!(graph.recorded(9).is_empty());
    }
}
