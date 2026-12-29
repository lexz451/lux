//! The pane under what's playing: the picture, what it is, where it is in the track,
//! and buttons, then a row for each other player.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::surface::{GAP, PADDING};

use super::{Media, Playing, Press, Track};
use crate::command_center::icon_button;

const WIDTH: i32 = 336;
pub const COVER: i32 = 84;
/// The slider rests this long before the player is told where to go.
const REST: Duration = Duration::from_millis(150);

pub struct MusicPane {
    pub pane: Rc<SidePane>,
}

struct View {
    media: Rc<Media>,
    pane: Rc<SidePane>,
    cover: gtk::Image,
    title: gtk::Label,
    artist: gtk::Label,
    album: gtk::Label,
    seek: gtk::Scale,
    at: gtk::Label,
    length: gtk::Label,
    buttons: Buttons,
    others: gtk::Box,
    /// What the rows are for.
    shown: RefCell<Vec<Track>>,
    /// The player is asked where it is, or is told where to go.
    asking: Cell<bool>,
    seeking: RefCell<Option<glib::SourceId>>,
    /// Once a second, while it's open.
    tick: RefCell<Option<glib::SourceId>>,
}

impl MusicPane {
    /// One for all screens.
    pub fn new(app: &adw::Application, media: &Rc<Media>) -> MusicPane {
        let cover = gtk::Image::new();
        cover.set_pixel_size(COVER);
        cover.set_overflow(gtk::Overflow::Hidden);
        cover.add_css_class("lux-cover");
        let (title, artist, album) = (line("title"), line("lux-dim"), line("lux-dim"));
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        for label in [&title, &artist, &album] {
            text.append(label);
        }
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        top.append(&cover);
        top.append(&text);

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 5.0);
        seek.update_property(&[gtk::accessible::Property::Label("Position")]);
        let time = || {
            let label = gtk::Label::new(None);
            label.add_css_class("lux-dim");
            label.add_css_class("numeric");
            label
        };
        let (at, length) = (time(), time());
        let buttons = Buttons::new("icon");
        buttons.root.set_spacing(6);
        let below = gtk::CenterBox::new();
        below.set_start_widget(Some(&at));
        below.set_center_widget(Some(&buttons.root));
        below.set_end_widget(Some(&length));

        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        card.add_css_class("lux-fill");
        card.add_css_class("lux-music");
        card.append(&top);
        card.append(&seek);
        card.append(&below);
        let others = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        others.set_visible(false);
        let content = gtk::Box::new(gtk::Orientation::Vertical, GAP);
        content.set_margin_top(PADDING);
        content.set_margin_bottom(PADDING);
        content.set_margin_start(PADDING);
        content.set_margin_end(PADDING);
        content.append(&card);
        content.append(&others);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&content));
        let pane = SidePane::new(app, "lux-music-pane", "Now Playing", WIDTH, &scroll);

        let view = Rc::new(View {
            media: Rc::clone(media),
            pane: Rc::clone(&pane),
            cover,
            title,
            artist,
            album,
            seek,
            at,
            length,
            buttons,
            others,
            shown: RefCell::default(),
            asking: Cell::new(false),
            seeking: RefCell::default(),
            tick: RefCell::default(),
        });
        view.connect();
        pane.prepare();
        MusicPane { pane }
    }
}

impl View {
    /// For as long as the shell runs, as the pane.
    fn connect(self: &Rc<Self>) {
        self.buttons.connect(&self.media);
        let this = Rc::clone(self);
        self.media
            .playing
            .show_on(&self.others, move |_, now| this.show(now));
        let this = Rc::clone(self);
        self.seek.connect_change_value(move |_, _, value| {
            this.go_to(value);
            glib::Propagation::Proceed
        });
        let this = Rc::clone(self);
        self.pane.connect_changed(move |change| match change {
            Change::Opening => {
                // The space bar pauses, whatever was used last.
                this.buttons.toggle.grab_focus();
                this.ask();
            }
            Change::Opened => {
                let view = Rc::clone(&this);
                let tick = glib::timeout_add_local(Duration::from_secs(1), move || {
                    if view.track().is_some_and(|track| track.playing) {
                        view.ask();
                    }
                    glib::ControlFlow::Continue
                });
                if let Some(old) = this.tick.replace(Some(tick)) {
                    old.remove();
                }
            }
            Change::Closing => {
                if let Some(tick) = this.tick.take() {
                    tick.remove();
                }
            }
            Change::Closed => {}
        });
        let this = Rc::clone(self);
        self.media.connect_moved(move || {
            if this.pane.is_open() {
                this.ask();
            }
        });
    }

    fn track(&self) -> Option<Track> {
        self.media.playing.get().tracks.into_iter().next()
    }

    fn show(self: &Rc<Self>, now: &Playing) {
        if !now.in_bar {
            self.pane.close();
        }
        let Some((track, others)) = now.tracks.split_first() else {
            self.cover.clear();
            return;
        };
        show_cover(&self.cover, track);
        self.title.set_label(&track.title);
        for (label, text) in [(&self.artist, &track.artist), (&self.album, &track.album)] {
            label.set_label(text);
            label.set_visible(!text.is_empty());
        }
        self.buttons.show(track);
        let length = track.length.map(|length| length as f64 / 1e6);
        self.seek.set_visible(length.is_some());
        self.at.set_visible(length.is_some());
        self.length.set_visible(length.is_some());
        if let Some(length) = length {
            self.seek.set_range(0.0, length);
            self.length.set_label(&clock(length));
        }
        if self.pane.is_open() {
            self.ask();
        }
        if *self.shown.borrow() != others {
            self.shown.replace(others.to_vec());
            while let Some(row) = self.others.first_child() {
                self.others.remove(&row);
            }
            for track in others {
                self.others.append(&self.row(track));
            }
            self.others.set_visible(!others.is_empty());
        }
    }

    fn row(&self, track: &Track) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 11);
        row.add_css_class("lux-fill");
        row.add_css_class("lux-other-player");
        let icon = gtk::Image::from_gicon(&track.app_icon());
        icon.set_pixel_size(16);
        row.append(&icon);
        let (title, state) = (line("title"), line("lux-dim"));
        title.set_label(&track.title);
        let playing = if track.playing { "Playing" } else { "Paused" };
        state.set_label(&match track.identity.as_str() {
            "" => playing.to_owned(),
            identity => format!("{playing} · {identity}"),
        });
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        text.append(&title);
        text.append(&state);
        row.append(&text);
        let (symbol, name) = toggle(track.playing);
        let button = icon_button(symbol, name, "flat");
        button.set_valign(gtk::Align::Center);
        button.set_sensitive(track.can_toggle);
        let (media, player) = (Rc::downgrade(&self.media), track.player.clone());
        button.connect_clicked(move |_| {
            if let Some(media) = media.upgrade() {
                media.press(&player, Press::Toggle);
            }
        });
        row.append(&button);
        row
    }

    /// Ask the player where it is. Not while the slider is moved, and not twice.
    fn ask(self: &Rc<Self>) {
        let Some(track) = self.track().filter(|track| track.length.is_some()) else {
            return;
        };
        if self.seeking.borrow().is_some() || self.asking.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let position = this.media.position(&track.player).await;
            this.asking.set(false);
            if this.seeking.borrow().is_none() {
                this.show_position(position.unwrap_or(0).max(0) as f64 / 1e6);
            }
        });
    }

    fn show_position(&self, seconds: f64) {
        self.seek.set_value(seconds);
        let seconds = self.seek.value();
        self.at.set_label(&clock(seconds));
        self.seek
            .update_property(&[gtk::accessible::Property::ValueText(&clock(seconds))]);
    }

    /// The slider was moved there. The player is told once it rests.
    fn go_to(self: &Rc<Self>, seconds: f64) {
        let Some(track) = self.track() else { return };
        let Some(length) = track.length else { return };
        let position = ((seconds * 1e6) as i64).clamp(0, length);
        self.at.set_label(&clock(position as f64 / 1e6));
        let this = Rc::clone(self);
        let rest = glib::timeout_add_local_once(REST, move || {
            glib::spawn_future_local(async move {
                this.media.go_to(&track, position).await;
                this.seeking.take();
                this.ask();
            });
        });
        if let Some(old) = self.seeking.replace(Some(rest)) {
            // It may be done, and only waiting for the player.
            if glib::MainContext::default()
                .find_source_by_id(&old)
                .is_some()
            {
                old.remove();
            }
        }
    }
}

/// Previous, play or pause, and next, for the first player.
pub struct Buttons {
    pub root: gtk::Box,
    previous: gtk::Button,
    toggle: gtk::Button,
    next: gtk::Button,
}

impl Buttons {
    /// `kind` is the middle one's look.
    pub fn new(kind: &str) -> Buttons {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        root.set_valign(gtk::Align::Center);
        let button = |icon: &str, name: &str, kind: &str| {
            let button = icon_button(icon, name, kind);
            root.append(&button);
            button
        };
        let previous = button("media-skip-backward-symbolic", "Previous", "flat");
        let (icon, name) = toggle(false);
        let toggle = button(icon, name, kind);
        let next = button("media-skip-forward-symbolic", "Next", "flat");
        Buttons {
            root,
            previous,
            toggle,
            next,
        }
    }

    pub fn connect(&self, media: &Rc<Media>) {
        for (button, press) in [
            (&self.previous, Press::Previous),
            (&self.toggle, Press::Toggle),
            (&self.next, Press::Next),
        ] {
            let media = Rc::downgrade(media);
            button.connect_clicked(move |_| {
                if let Some(media) = media.upgrade()
                    && let Some(track) = media.playing.get().tracks.first()
                {
                    media.press(&track.player, press);
                }
            });
        }
    }

    pub fn show(&self, track: &Track) {
        self.previous.set_sensitive(track.can_previous);
        self.next.set_sensitive(track.can_next);
        self.toggle.set_sensitive(track.can_toggle);
        let (icon, name) = toggle(track.playing);
        if self.toggle.icon_name().as_deref() != Some(icon) {
            self.toggle.set_icon_name(icon);
            self.toggle.set_tooltip_text(Some(name));
            self.toggle
                .update_property(&[gtk::accessible::Property::Label(name)]);
        }
    }
}

fn toggle(playing: bool) -> (&'static str, &'static str) {
    if playing {
        ("media-playback-pause-symbolic", "Pause")
    } else {
        ("media-playback-start-symbolic", "Play")
    }
}

/// The app's icon stands in for a picture there isn't.
pub fn show_cover(cover: &gtk::Image, track: &Track) {
    match &track.cover {
        Some(picture) => cover.set_paintable(Some(&picture.large)),
        None => cover.set_from_gicon(&track.app_icon()),
    }
}

/// A line of text that is cut at its end.
pub fn line(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}

/// "3:48", or "1:02:07".
fn clock(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn writes_times() {
        let times = [0.0, 59.9, 228.0, 3727.0, -3.0].map(clock);
        assert_eq!(times, ["0:00", "0:59", "3:48", "1:02:07", "0:00"]);
    }
}
