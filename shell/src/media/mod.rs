//! What's playing, through MPRIS, which media players and browsers offer on the
//! session bus: in the bar (`item`), in the pane it opens (`pane`) and, while it isn't
//! in the bar, in the command center (command_center/media.rs). Of several players the
//! one that played last comes first.
//! https://specifications.freedesktop.org/mpris-spec/latest/

mod cover;
pub mod item;
pub mod pane;
mod volume;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gio, glib};
use lux_shell::panel_config::{self, Item};
use lux_shell::{icons, ini};

use crate::dbus::{self, dict_get, prop};
use crate::shared::Shared;
use cover::Cover;

const PREFIX: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
/// playerctl's stand-in for the other players.
const NOT_A_PLAYER: &str = "org.mpris.MediaPlayer2.playerctld";

const MAX_TEXT: usize = 200;
/// How long something paused stays in the bar.
const PAUSED_FOR: Duration = Duration::from_secs(10 * 60);

/// What a player plays, or has paused.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The player's name on the bus.
    pub player: String,
    /// What the player calls itself.
    pub identity: String,
    icon: gio::Icon,
    /// The player's name for media without one.
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Only of the first of them, once it's read.
    pub cover: Option<Cover>,
    pub playing: bool,
    /// Whether it can be paused, or played.
    pub can_toggle: bool,
    pub can_previous: bool,
    pub can_next: bool,
    /// In microseconds, when it can be played from another place.
    pub length: Option<i64>,
    /// The track's object path, if the player has one for it.
    id: Option<String>,
}

impl Track {
    /// The app's icon, on its tile.
    pub fn app_icon(&self) -> gio::Icon {
        icons::app_icon(&self.icon)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    /// The one that shows, then the other players'.
    pub tracks: Vec<Track>,
    /// Whether the panels have it. Else the command center does.
    pub in_bar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Previous,
    Toggle,
    Next,
}

struct Player {
    name: String,
    proxy: gio::DBusProxy,
    identity: String,
    icon: gio::Icon,
    playing: Cell<bool>,
    /// Counts up each time any of them starts or stops playing.
    last: Cell<u64>,
    /// Whether its volume can be changed, once that's known.
    volume: Cell<Option<bool>>,
}

pub struct Media {
    players: RefCell<Vec<Rc<Player>>>,
    turns: Cell<u64>,
    pub playing: Rc<Shared<Playing>>,
    /// Whether the user wants it in the bar.
    pub wanted: Rc<Shared<bool>>,
    /// Whose picture is wanted, the player and the address, and it, once it's read.
    cover: RefCell<((String, String), Option<Cover>)>,
    /// A picture is being read. Never two: a slow disk would pile them up.
    reading: Cell<bool>,
    /// What is paused, and since when.
    paused: RefCell<Paused>,
    /// Told when a player went to another place in a track.
    moved: RefCell<Option<Rc<dyn Fn()>>>,
    volume: volume::Volume,
}

#[derive(Default)]
struct Paused {
    /// The player and the title.
    what: Option<(String, String)>,
    timer: Option<glib::SourceId>,
    too_long: bool,
}

impl Media {
    /// It follows the players from now on.
    pub fn new(app: &adw::Application) -> Rc<Media> {
        let this = Rc::new(Media {
            players: RefCell::default(),
            turns: Cell::new(0),
            playing: Shared::new(Playing::default()),
            wanted: Shared::new(panel_config::shows(Item::Music)),
            cover: RefCell::default(),
            reading: Cell::new(false),
            paused: RefCell::default(),
            moved: RefCell::default(),
            volume: volume::Volume::new(app),
        });
        let media = Rc::clone(&this);
        // For as long as the shell runs, as the players.
        std::mem::forget(ini::watch(&panel_config::path(), move || {
            media.wanted.set(panel_config::shows(Item::Music));
            media.update();
        }));
        let media = Rc::clone(&this);
        glib::spawn_future_local(async move {
            if let Err(err) = media.watch().await {
                eprintln!("lux-shell: media: {err}");
            }
        });
        this
    }

    /// Follow the players that are there, and those that come and go, for as
    /// long as the shell runs.
    async fn watch(self: Rc<Self>) -> Result<(), glib::Error> {
        const BUS: &str = "org.freedesktop.DBus";
        const BUS_PATH: &str = "/org/freedesktop/DBus";
        let bus = gio::bus_get_future(gio::BusType::Session).await?;
        let this = Rc::clone(&self);
        let subscription = bus.subscribe_to_signal(
            Some(BUS),
            Some(BUS),
            Some("NameOwnerChanged"),
            Some(BUS_PATH),
            Some(PREFIX),
            gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            move |signal| {
                let changed = signal.parameters.get::<(String, String, String)>();
                let Some((name, _, owner)) = changed.filter(|(name, ..)| is_player(name)) else {
                    return;
                };
                this.remove(&name);
                if !owner.is_empty() {
                    glib::spawn_future_local(Rc::clone(&this).add(name));
                }
            },
        );
        // As long as the shell runs.
        std::mem::forget(subscription);
        let names = bus
            .call_future(
                Some(BUS),
                BUS_PATH,
                BUS,
                "ListNames",
                None,
                None,
                gio::DBusCallFlags::NONE,
                -1,
            )
            .await?;
        let names: Vec<String> = names.child_value(0).get().unwrap_or_default();
        // Each by itself: one that hangs mustn't keep the others waiting.
        for name in names.into_iter().filter(|name| is_player(name)) {
            glib::spawn_future_local(Rc::clone(&self).add(name));
        }
        Ok(())
    }

    async fn add(self: Rc<Self>, name: String) {
        let proxy = |interface: &'static str| {
            gio::DBusProxy::for_bus_future(
                gio::BusType::Session,
                gio::DBusProxyFlags::DO_NOT_AUTO_START
                    | gio::DBusProxyFlags::GET_INVALIDATED_PROPERTIES,
                None,
                &name,
                PATH,
                interface,
            )
        };
        let (Ok(app), Ok(player)) = (proxy(PREFIX).await, proxy(PLAYER_IFACE).await) else {
            return;
        };
        // Gone while we asked, or asked twice.
        let known = self.players.borrow().iter().any(|p| p.name == name);
        if known || player.name_owner().is_none() {
            return;
        }
        let entry = prop::<String>(&app, "DesktopEntry").unwrap_or_default();
        let desktop = (!entry.is_empty() && !entry.contains('/'))
            .then(|| DesktopAppInfo::new(&format!("{entry}.desktop")))
            .flatten();
        let icon = desktop.and_then(|desktop| desktop.icon());
        let new = Rc::new(Player {
            name,
            proxy: player.clone(),
            identity: one_line(&prop::<String>(&app, "Identity").unwrap_or_default()),
            icon: icon.unwrap_or_else(|| gio::ThemedIcon::new("audio-x-generic").upcast()),
            playing: Cell::new(false),
            last: Cell::new(0),
            volume: Cell::new(None),
        });
        self.players.borrow_mut().push(Rc::clone(&new));
        self.follow(&new);
        let (this, player_) = (Rc::downgrade(&self), Rc::downgrade(&new));
        dbus::on_properties_changed(&player, move |_| {
            if let (Some(this), Some(player)) = (this.upgrade(), player_.upgrade()) {
                this.follow(&player);
            }
        });
        let this = Rc::downgrade(&self);
        dbus::on_signal(&player, move |signal, _| {
            let moved = this.upgrade().and_then(|this| this.moved.borrow().clone());
            if let ("Seeked", Some(moved)) = (signal, moved) {
                moved();
            }
        });
    }

    fn remove(self: &Rc<Self>, name: &str) {
        self.players.borrow_mut().retain(|p| p.name != name);
        self.update();
    }

    /// A player is new, or something about it is.
    fn follow(self: &Rc<Self>, player: &Player) {
        let playing = player.status() == Some(true);
        if player.playing.replace(playing) != playing {
            self.turns.set(self.turns.get() + 1);
            player.last.set(self.turns.get());
        }
        self.update();
    }

    fn update(self: &Rc<Self>) {
        let players = self.players.borrow().clone();
        let states = players.iter().map(|p| (p.status(), p.last.get()));
        let order = order(states);
        let mut tracks: Vec<Track> = order.iter().map(|at| players[*at].track()).collect();
        self.time_pause(tracks.first());
        match (tracks.first_mut(), order.first()) {
            (Some(first), Some(at)) => first.cover = self.cover_of(&players[*at]),
            _ => drop(self.cover.take()),
        }
        let in_bar = self.wanted.get() && !tracks.is_empty() && !self.paused.borrow().too_long;
        self.playing.set(Playing { tracks, in_bar });
    }

    /// Count from when it was paused, or from when something else came up.
    fn time_pause(self: &Rc<Self>, first: Option<&Track>) {
        let what = first
            .filter(|track| !track.playing)
            .map(|track| (track.player.clone(), track.title.clone()));
        let mut paused = self.paused.borrow_mut();
        if paused.what == what {
            return;
        }
        if let Some(timer) = paused.timer.take() {
            timer.remove();
        }
        paused.too_long = false;
        paused.timer = what.is_some().then(|| {
            let this = Rc::clone(self);
            glib::timeout_add_local_once(paused_for(), move || {
                {
                    let mut paused = this.paused.borrow_mut();
                    paused.timer = None;
                    paused.too_long = true;
                }
                this.update();
            })
        });
        paused.what = what;
    }

    /// The picture, if it's read. Else it comes later, by another update.
    fn cover_of(self: &Rc<Self>, player: &Player) -> Option<Cover> {
        let address = player
            .about()
            .and_then(|about| text(&about, "mpris:artUrl"));
        let wanted = (player.name.clone(), address.unwrap_or_default());
        if self.cover.borrow().0 != wanted {
            self.cover.replace((wanted, None));
            if !self.reading.replace(true) {
                glib::spawn_future_local(Rc::clone(self).read_covers());
            }
        }
        self.cover.borrow().1.clone()
    }

    /// Read the picture off the main thread, and again if it's another one by
    /// then. The app's icon stands in for it, and for one there isn't.
    async fn read_covers(self: Rc<Self>) {
        loop {
            let wanted = self.cover.borrow().0.clone();
            let address = wanted.1.clone();
            let cover = gio::spawn_blocking(move || cover::read(&address)).await;
            if self.cover.borrow().0 == wanted {
                self.cover.borrow_mut().1 = cover.ok().flatten();
                self.reading.set(false);
                self.update();
                return;
            }
        }
    }

    fn player(&self, name: &str) -> Option<Rc<Player>> {
        self.players
            .borrow()
            .iter()
            .find(|p| p.name == name)
            .cloned()
    }

    pub fn press(&self, player: &str, press: Press) {
        let Some(player) = self.player(player) else {
            return;
        };
        let method = match press {
            Press::Previous => "Previous",
            Press::Next => "Next",
            // Only for those that can pause.
            Press::Toggle if player.can("CanPause") => "PlayPause",
            Press::Toggle => "Play",
        };
        glib::spawn_future_local(async move {
            if let Err(err) = dbus::call(&player.proxy, method, None).await {
                eprintln!("lux-shell: media: {method}: {err}");
            }
        });
    }

    /// Louder or quieter by so many steps: what shows in the bar, or the computer.
    pub fn scroll_volume(&self, steps: i32) {
        let first = self.playing.get().tracks.first().map(|t| t.player.clone());
        self.volume
            .step(first.and_then(|name| self.player(&name)), steps);
    }

    /// Where the player is in its track, in microseconds.
    pub async fn position(&self, player: &str) -> Option<i64> {
        self.player(player)?
            .read("Position")
            .await
            .as_ref()
            .and_then(number)
    }

    /// Play `track` from this place.
    pub async fn go_to(&self, track: &Track, position: i64) {
        let Some(player) = self.player(&track.player) else {
            return;
        };
        let result = match &track.id {
            Some(id) => {
                let place = (dbus::object_path(id), position).to_variant();
                dbus::call(&player.proxy, "SetPosition", Some(place)).await
            }
            // Without a name for the track, only from where it is.
            None => {
                let now = self.position(&track.player).await.unwrap_or(0);
                let by = (position - now,).to_variant();
                dbus::call(&player.proxy, "Seek", Some(by)).await
            }
        };
        if let Err(err) = result {
            eprintln!("lux-shell: media: position: {err}");
        }
    }

    /// Call `f` when a player went to another place in its track.
    fn connect_moved(&self, f: impl Fn() + 'static) {
        self.moved.replace(Some(Rc::new(f)));
    }
}

impl Player {
    /// Playing or paused; None when it has nothing.
    fn status(&self) -> Option<bool> {
        match prop::<String>(&self.proxy, "PlaybackStatus")?.as_str() {
            "Playing" => Some(true),
            "Paused" => Some(false),
            _ => None,
        }
    }

    /// Players that leave out what they can do mostly can.
    fn can(&self, what: &str) -> bool {
        prop(&self.proxy, what).unwrap_or(true)
    }

    fn about(&self) -> Option<glib::Variant> {
        // Anything may come here, and looking for a key in a number panics.
        let about = self.proxy.cached_property("Metadata")?;
        (about.type_().as_str() == "a{sv}").then_some(about)
    }

    fn track(&self) -> Track {
        let playing = self.status() == Some(true);
        let can = |what: &str| self.can("CanControl") && self.can(what);
        let about = self.about();
        let about = about.as_ref();
        let line = |key| one_line(&about.and_then(|about| text(about, key)).unwrap_or_default());
        let title = line("xesam:title");
        let length = about.and_then(|about| number(&dict_get(about, "mpris:length")?));
        let id = about.and_then(|about| dict_get(about, "mpris:trackid"));
        let id = id.and_then(|id| id.str().map(str::to_owned));
        Track {
            player: self.name.clone(),
            identity: self.identity.clone(),
            icon: self.icon.clone(),
            title: if title.is_empty() {
                self.identity.clone()
            } else {
                title
            },
            artist: about.map(artist).unwrap_or_default(),
            album: line("xesam:album"),
            cover: None,
            playing,
            can_toggle: can(if playing { "CanPause" } else { "CanPlay" }),
            can_previous: can("CanGoPrevious"),
            can_next: can("CanGoNext"),
            length: length.filter(|length| *length > 0 && can("CanSeek")),
            id: id.filter(|id| glib::Variant::is_object_path(id)),
        }
    }

    /// Ask the player itself: these change without it saying so.
    async fn read(&self, property: &str) -> Option<glib::Variant> {
        let args = (PLAYER_IFACE, property).to_variant();
        let get = "org.freedesktop.DBus.Properties.Get";
        // Not the usual 25 seconds: by then nobody waits for it.
        let flags = gio::DBusCallFlags::NONE;
        let reply = self.proxy.call_future(get, Some(&args), flags, 2000).await;
        let reply = reply.ok()?;
        (reply.type_().as_str() == "(v)").then(|| reply.child_value(0).as_variant())?
    }
}

fn paused_for() -> Duration {
    // For the tests (dev/bench/topbar.py), in seconds.
    let seconds = std::env::var("LUX_MUSIC_PAUSED_FOR").ok();
    let seconds = seconds.and_then(|seconds| seconds.parse().ok());
    seconds.map_or(PAUSED_FOR, Duration::from_secs)
}

fn is_player(name: &str) -> bool {
    let rest = name.strip_prefix(PREFIX);
    rest.is_some_and(|rest| rest.starts_with('.')) && name != NOT_A_PLAYER
}

/// Of each player's status and when that last changed: those that play, then those
/// that are paused, the last ones first.
fn order(states: impl Iterator<Item = (Option<bool>, u64)>) -> Vec<usize> {
    let mut known: Vec<_> = states
        .enumerate()
        .filter_map(|(at, (status, last))| Some((status?, last, at)))
        .collect();
    known.sort_unstable_by(|a, b| b.cmp(a));
    known.into_iter().map(|(_, _, at)| at).collect()
}

/// A list, which some players send as one text.
fn artist(about: &glib::Variant) -> String {
    let artist = dict_get(about, "xesam:artist");
    let artist = artist.and_then(|artist| {
        let list = artist.get::<Vec<String>>().map(|list| list.join(", "));
        list.or_else(|| artist.get::<String>())
    });
    one_line(&artist.unwrap_or_default())
}

fn text(about: &glib::Variant, key: &str) -> Option<String> {
    dict_get(about, key)?.get()
}

/// Times are 64 bit numbers with a sign, but not from every player.
fn number(value: &glib::Variant) -> Option<i64> {
    let small = || Some(i64::from(value.get::<i32>()?));
    let unsigned = || i64::try_from(value.get::<u64>()?).ok();
    let real = || Some(value.get::<f64>().filter(|value| value.is_finite())? as i64);
    value.get().or_else(unsigned).or_else(small).or_else(real)
}

fn one_line(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(MAX_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn the_one_that_played_last_comes_first() {
        let order = |states: &[(Option<bool>, u64)]| order(states.iter().copied());
        assert!(order(&[]).is_empty() && order(&[(None, 3)]).is_empty());
        // One that plays, though another was paused after it began.
        assert_eq!(order(&[(Some(false), 3), (Some(true), 1)]), [1, 0]);
        assert_eq!(order(&[(Some(true), 1), (Some(true), 2)]), [1, 0]);
        let paused = [(Some(false), 4), (Some(false), 2), (None, 9)];
        assert_eq!(order(&paused), [0, 1]);
    }

    #[test]
    fn knows_players() {
        assert!(is_player("org.mpris.MediaPlayer2.vlc"));
        assert!(is_player("org.mpris.MediaPlayer2.chromium.instance12"));
        assert!(!is_player("org.mpris.MediaPlayer2.playerctld"));
        assert!(!is_player("org.mpris.MediaPlayer2"));
        assert!(!is_player("org.mpris.MediaPlayer2x.y"));
    }

    #[test]
    fn reads_what_players_say() {
        let about = |artist: glib::Variant| {
            HashMap::from([
                ("xesam:title", "A\nlong  title\u{7}".to_variant()),
                ("xesam:artist", artist),
            ])
            .to_variant()
        };
        let list = about(vec!["One", "Two"].to_variant());
        let title = text(&list, "xesam:title").unwrap();
        assert_eq!(one_line(&title), "A long title");
        assert_eq!(artist(&list), "One, Two");
        assert_eq!(artist(&about("Only one".to_variant())), "Only one");
        assert_eq!(artist(&about(5u32.to_variant())), "");
        assert_eq!(one_line(&"x".repeat(5000)).len(), MAX_TEXT);
    }

    #[test]
    fn reads_times() {
        assert_eq!(number(&5i64.to_variant()), Some(5));
        assert_eq!(number(&5u64.to_variant()), Some(5));
        assert_eq!(number(&5i32.to_variant()), Some(5));
        assert_eq!(number(&5.9f64.to_variant()), Some(5));
        assert_eq!(number(&u64::MAX.to_variant()), None);
        assert_eq!(number(&f64::NAN.to_variant()), None);
        assert_eq!(number(&"5".to_variant()), None);
    }
}
