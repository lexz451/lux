//! What's playing: a card with the title, who it's by, a picture, and buttons,
//! through MPRIS, which media players and browsers offer on the session bus.
//! Of several players it shows the one that played last.
//! https://specifications.freedesktop.org/mpris-spec/latest/

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use lux_shell::icons;
use lux_shell::pictures;
use lux_shell::surface::GAP;

use super::icon_button;
use crate::dbus::{self, dict_get, prop};

const PREFIX: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
/// playerctl's stand-in for the other players.
const NOT_A_PLAYER: &str = "org.mpris.MediaPlayer2.playerctld";

/// The picture's size, and how much is read of it: for scaled screens, and for
/// wide ones, which are cut to a square.
const COVER: i32 = 48;
const KEEP: i32 = 4 * COVER;
/// The longest address read: a `data:` one is the picture itself.
const MAX_ADDRESS: usize = 16 << 20;
const MAX_TEXT: usize = 200;

struct Player {
    name: String,
    proxy: gio::DBusProxy,
    /// What it calls itself, for media without a title.
    identity: String,
    icon: gio::Icon,
    playing: Cell<bool>,
    /// Counts up each time any of them starts or stops playing.
    last: Cell<u64>,
}

struct Media {
    players: RefCell<Vec<Rc<Player>>>,
    turns: Cell<u64>,
    root: gtk::Box,
    cover: gtk::Image,
    title: gtk::Label,
    artist: gtk::Label,
    previous: gtk::Button,
    play: gtk::Button,
    next: gtk::Button,
    /// Whose picture shows, or is about to: the player and the address.
    shown: RefCell<(String, String)>,
    /// A picture is being read. Never two: a slow disk would pile them up.
    reading: Cell<bool>,
}

/// Hidden until something plays. It follows the players from now on.
pub fn card() -> gtk::Box {
    let label = |class: &str| {
        let label = gtk::Label::new(None);
        label.add_css_class(class);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label
    };
    let cover = gtk::Image::new();
    cover.set_pixel_size(COVER);
    cover.set_overflow(gtk::Overflow::Hidden);
    cover.add_css_class("lux-cover");
    let (title, artist) = (label("title"), label("lux-dim"));
    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&artist);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 11);
    root.add_css_class("lux-fill");
    root.add_css_class("lux-media");
    root.set_margin_top(GAP);
    root.set_visible(false);
    root.append(&cover);
    root.append(&text);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    buttons.set_valign(gtk::Align::Center);
    let button = |icon: &str, name: &str| {
        let button = icon_button(icon, name, "flat");
        buttons.append(&button);
        button
    };
    let previous = button("media-skip-backward-symbolic", "Previous");
    let play = button("media-playback-start-symbolic", "Play");
    let next = button("media-skip-forward-symbolic", "Next");
    root.append(&buttons);

    let media = Rc::new(Media {
        players: RefCell::default(),
        turns: Cell::new(0),
        root: root.clone(),
        cover,
        title,
        artist,
        previous,
        play,
        next,
        shown: RefCell::default(),
        reading: Cell::new(false),
    });
    media.connect_buttons();
    glib::spawn_future_local(async move {
        if let Err(err) = media.watch().await {
            eprintln!("lux-shell: media: {err}");
        }
    });
    root
}

impl Media {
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
        for name in names.into_iter().filter(|name| is_player(name)) {
            Rc::clone(&self).add(name).await;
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
            identity: prop(&app, "Identity").unwrap_or_default(),
            icon: icon.unwrap_or_else(|| gio::ThemedIcon::new("audio-x-generic").upcast()),
            playing: Cell::new(false),
            last: Cell::new(0),
        });
        self.players.borrow_mut().push(Rc::clone(&new));
        self.follow(&new);
        let (this, player_) = (Rc::downgrade(&self), Rc::downgrade(&new));
        dbus::on_properties_changed(&player, move |_| {
            if let (Some(this), Some(player)) = (this.upgrade(), player_.upgrade()) {
                this.follow(&player);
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

    /// The one the card is about.
    fn current(&self) -> Option<Rc<Player>> {
        let players = self.players.borrow();
        let states = players.iter().map(|p| (p.status(), p.last.get()));
        choose(states).map(|at| Rc::clone(&players[at]))
    }

    fn update(self: &Rc<Self>) {
        let Some(player) = self.current() else {
            self.root.set_visible(false);
            self.shown.take();
            self.cover.clear();
            return;
        };
        let about = player.proxy.cached_property("Metadata");
        let about = about.as_ref();
        let title = about.map(title).unwrap_or_default();
        self.title.set_label(if title.is_empty() {
            &player.identity
        } else {
            &title
        });
        let artist = about.map(artist).unwrap_or_default();
        self.artist.set_label(&artist);
        self.artist.set_visible(!artist.is_empty());

        let can = |what: &str| player.can("CanControl") && player.can(what);
        let playing = player.status() == Some(true);
        self.previous.set_sensitive(can("CanGoPrevious"));
        self.next.set_sensitive(can("CanGoNext"));
        self.play
            .set_sensitive(can(if playing { "CanPause" } else { "CanPlay" }));
        let (icon, name) = if playing {
            ("media-playback-pause-symbolic", "Pause")
        } else {
            ("media-playback-start-symbolic", "Play")
        };
        if self.play.icon_name().as_deref() != Some(icon) {
            self.play.set_icon_name(icon);
            self.play.set_tooltip_text(Some(name));
            self.play
                .update_property(&[gtk::accessible::Property::Label(name)]);
        }

        let address = about.and_then(|about| text(about, "mpris:artUrl"));
        let cover = (player.name.clone(), address.unwrap_or_default());
        if *self.shown.borrow() != cover {
            self.shown.replace(cover);
            self.cover.set_from_gicon(&icons::app_icon(&player.icon));
            if !self.reading.replace(true) {
                glib::spawn_future_local(Rc::clone(self).read_covers());
            }
        }
        self.root.set_visible(true);
    }

    /// Read the picture off the main thread, and again if it's another one by
    /// then. The app's icon stands in for it, and for one there isn't.
    async fn read_covers(self: Rc<Self>) {
        loop {
            let wanted = self.shown.borrow().clone();
            let address = wanted.1.clone();
            let cover = gio::spawn_blocking(move || read_cover(&address)).await;
            if *self.shown.borrow() == wanted {
                if let Ok(Some(cover)) = cover {
                    self.cover.set_paintable(Some(&cover));
                }
                self.reading.set(false);
                return;
            }
        }
    }

    fn connect_buttons(self: &Rc<Self>) {
        let press = |button: &gtk::Button, method: fn(bool) -> &'static str| {
            let this = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                let Some(player) = this.upgrade().and_then(|this| this.current()) else {
                    return;
                };
                let method = method(player.can("CanPause"));
                glib::spawn_future_local(async move {
                    if let Err(err) = dbus::call(&player.proxy, method, None).await {
                        eprintln!("lux-shell: media: {method}: {err}");
                    }
                });
            });
        };
        press(&self.previous, |_| "Previous");
        press(&self.next, |_| "Next");
        // PlayPause is only for those that can pause.
        press(&self.play, |pause| if pause { "PlayPause" } else { "Play" });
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
}

fn is_player(name: &str) -> bool {
    let rest = name.strip_prefix(PREFIX);
    rest.is_some_and(|rest| rest.starts_with('.')) && name != NOT_A_PLAYER
}

/// Of each player's status and when that last changed: one that plays, else
/// one that is paused, and of several the last.
fn choose(states: impl Iterator<Item = (Option<bool>, u64)>) -> Option<usize> {
    states
        .enumerate()
        .filter_map(|(at, (status, last))| Some((status?, last, at)))
        .max()
        .map(|(_, _, at)| at)
}

fn title(about: &glib::Variant) -> String {
    one_line(&text(about, "xesam:title").unwrap_or_default())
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

fn one_line(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(MAX_TEXT).collect()
}

/// The picture at a `file:` or `data:` address. Nothing else: Lux gets nothing
/// from the internet by itself.
fn read_cover(address: &str) -> Option<gdk::MemoryTexture> {
    if address.len() > MAX_ADDRESS {
        return None;
    }
    let pixels = if address.starts_with("file:///") {
        pictures::from_file(&gio::File::for_uri(address).path()?, KEEP)?
    } else {
        pictures::from_bytes(&data(address)?, KEEP)?
    };
    let (width, height) = (pixels.width(), pixels.height());
    let side = width.min(height);
    let pixels = pixels.new_subpixbuf((width - side) / 2, (height - side) / 2, side, side);
    let format = if pixels.has_alpha() {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    Some(gdk::MemoryTexture::new(
        pixels.width(),
        pixels.height(),
        format,
        &pixels.read_pixel_bytes(),
        pixels.rowstride() as usize,
    ))
}

/// What's in a `data:image/png;base64,...` address.
fn data(address: &str) -> Option<Vec<u8>> {
    let (kind, data) = address.strip_prefix("data:")?.split_once(',')?;
    (kind.starts_with("image/") && kind.ends_with(";base64")).then(|| glib::base64_decode(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn shows_the_one_that_played_last() {
        let choose = |states: &[(Option<bool>, u64)]| choose(states.iter().copied());
        assert_eq!(choose(&[]), None);
        assert_eq!(choose(&[(None, 3)]), None);
        // One that plays, though another was paused after it began.
        assert_eq!(choose(&[(Some(true), 1), (Some(false), 3)]), Some(0));
        assert_eq!(choose(&[(Some(true), 1), (Some(true), 2)]), Some(1));
        assert_eq!(
            choose(&[(Some(false), 4), (Some(false), 2), (None, 9)]),
            Some(0)
        );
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
        assert_eq!(title(&list), "A long title");
        assert_eq!(artist(&list), "One, Two");
        assert_eq!(artist(&about("Only one".to_variant())), "Only one");
        assert_eq!(artist(&about(5u32.to_variant())), "");
        assert_eq!(one_line(&"x".repeat(5000)).len(), MAX_TEXT);
    }

    #[test]
    fn pictures_only_from_here() {
        assert!(read_cover("https://example.com/a.png").is_none());
        assert!(read_cover("file://example.com/a.png").is_none());
        assert!(read_cover("file:///etc/passwd").is_none());
        assert!(read_cover("").is_none());
        assert!(data("data:text/html;base64,AAAA").is_none());
        assert!(data("data:image/png,AAAA").is_none());
        // One pixel.
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        assert_eq!(read_cover(png).unwrap().width(), 1);
    }
}
