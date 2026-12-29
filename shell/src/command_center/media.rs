//! What's playing (../media), as a card, only while the bar doesn't show it: after a
//! long pause, or when the user left it out there.

use std::rc::Rc;

use gtk::prelude::*;
use lux_shell::surface::GAP;

use crate::media::Media;
use crate::media::pane::{Buttons, line, show_cover};

const COVER: i32 = 48;

pub fn card(media: &Rc<Media>) -> gtk::Box {
    let cover = gtk::Image::new();
    cover.set_pixel_size(COVER);
    cover.set_overflow(gtk::Overflow::Hidden);
    cover.add_css_class("lux-cover");
    let (title, artist) = (line("title"), line("lux-dim"));
    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_valign(gtk::Align::Center);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&artist);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 11);
    root.add_css_class("lux-fill");
    root.add_css_class("lux-media");
    root.set_margin_top(GAP);
    root.append(&cover);
    root.append(&text);
    let buttons = Buttons::new("flat");
    buttons.connect(media);
    root.append(&buttons.root);

    media.playing.show_on(&root, move |root, now| {
        let track = now.tracks.first().filter(|_| !now.in_bar);
        root.set_visible(track.is_some());
        let Some(track) = track else {
            cover.clear();
            return;
        };
        show_cover(&cover, track);
        title.set_label(&track.title);
        artist.set_label(&track.artist);
        artist.set_visible(!track.artist.is_empty());
        buttons.show(track);
    });
    root
}
