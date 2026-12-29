//! What's playing, in the panel: its picture, title and artist, and a sign that stands
//! still, since a moving one would redraw the bar all the time. A click opens the pane, a
//! middle click plays or pauses, the wheel changes the volume.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};

use super::pane::MusicPane;
use super::{Media, Playing, Press, Track};
use crate::style::asset_icon;

pub const COVER: i32 = 18;
const GAP: i32 = 7;
/// The longest title and artist, in characters.
const LONGEST: i32 = 30;

/// The button on one panel.
#[derive(Clone)]
pub struct MusicItem {
    pub button: gtk::ToggleButton,
    label: gtk::Label,
}

impl MusicItem {
    /// For the panel of the screen with this name.
    pub fn new(media: &Rc<Media>, pane: &MusicPane, screen: &str) -> MusicItem {
        static BARS: &[u8] = include_bytes!("../../assets/playing-symbolic.svg");
        let cover = gtk::Image::new();
        cover.set_overflow(gtk::Overflow::Hidden);
        cover.add_css_class("lux-small-cover");
        let label = gtk::Label::new(None);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(LONGEST);
        let (playing, paused) = (
            asset_icon(BARS),
            gtk::Image::from_icon_name("media-playback-pause-symbolic"),
        );
        let content = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        content.append(&cover);
        content.append(&label);
        content.append(&playing);
        content.append(&paused);
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&content));
        button.set_has_frame(false);
        button.add_css_class("lux-playing");

        let text = label.clone();
        media
            .playing
            .show_on(&button, move |button, now: &Playing| {
                let first = now.tracks.first().filter(|_| now.in_bar);
                button.set_visible(first.is_some());
                let Some(track) = first else { return };
                match &track.cover {
                    Some(picture) => cover.set_paintable(Some(&picture.small)),
                    None => cover.set_from_gicon(&track.app_icon()),
                }
                text.set_label(&line(track, text.direction()));
                playing.set_visible(track.playing);
                paused.set_visible(!track.playing);
                content.set_opacity(if track.playing { 1.0 } else { 0.7 });
                let state = if track.playing { "Playing" } else { "Paused" };
                let lines = [track.title.as_str(), track.artist.as_str()];
                let lines: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
                button.set_tooltip_text(Some(&lines.join("\n")));
                let spoken = format!("{state}: {}", lines.join(", "));
                button.update_property(&[gtk::accessible::Property::Label(&spoken)]);
            });
        pane.pane.follow(&button, screen, true);

        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_MIDDLE);
        let weak = Rc::downgrade(media);
        click.connect_released(move |_, _, _, _| {
            if let Some(media) = weak.upgrade()
                && let Some(track) = media.playing.get().tracks.first()
                && track.can_toggle
            {
                media.press(&track.player, Press::Toggle);
            }
        });
        button.add_controller(click);
        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let weak = Rc::downgrade(media);
        scroll.connect_scroll(move |_, _, dy| {
            let steps = -dy.round() as i32;
            if let Some(media) = weak.upgrade().filter(|_| steps != 0) {
                media.scroll_volume(steps);
            }
            glib::Propagation::Stop
        });
        button.add_controller(scroll);
        MusicItem { button, label }
    }

    /// How much wider it is with the text than without, whether that shows or not.
    pub fn text_width(&self) -> i32 {
        if !self.button.is_visible() {
            return 0;
        }
        let layout = self.label.create_pango_layout(Some(&self.label.label()));
        let metrics = self.label.pango_context().metrics(None, None);
        let letter = metrics
            .approximate_char_width()
            .max(metrics.approximate_digit_width());
        let longest = f64::from(LONGEST * letter) / f64::from(pango::SCALE);
        layout.pixel_size().0.min(longest.ceil() as i32) + GAP
    }

    pub fn show_text(&self, on: bool) {
        self.label.set_visible(on);
    }

    pub fn shows_text(&self) -> bool {
        self.label.get_visible()
    }
}

/// "Title – Artist", in the direction of the interface, and each in its own: a Hebrew
/// title mustn't put the artist before it.
fn line(track: &Track, direction: gtk::TextDirection) -> String {
    let first = match direction {
        gtk::TextDirection::Rtl => '\u{200f}',
        _ => '\u{200e}',
    };
    let alone = |text: &str| format!("\u{2068}{text}\u{2069}");
    if track.artist.is_empty() {
        return format!("{first}{}", alone(&track.title));
    }
    format!("{first}{} – {}", alone(&track.title), alone(&track.artist))
}
