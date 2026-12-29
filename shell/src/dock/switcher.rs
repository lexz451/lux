//! Tells the cards of Cmd+Tab (compositor/plugins/lux-switcher) the names and icons of
//! the apps that have windows. The compositor draws those cards, and shouldn't read icon
//! files itself: a crash there ends the session.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use lux_shell::wayfire;

use crate::item::Item;

/// In pixels. The cards show it at 20, on screens with a scale of up to 3 sharp.
const SIZE: i32 = 64;

/// What was told of each app: the name, and its windows' app IDs.
#[derive(Default)]
pub struct Told(RefCell<HashMap<String, (String, Vec<String>)>>);

impl Told {
    /// Icons or names may be others now.
    pub fn forget(&self) {
        self.0.borrow_mut().clear();
    }

    /// Only what is new: with each app's first window, usually. The plugin says what it
    /// knows, which is nothing after it was loaded anew.
    pub fn tell<'a>(&self, items: impl Iterator<Item = &'a Item>, renderer: &gsk::Renderer) {
        // Without the plugin, there's nobody to tell.
        let Ok(known) = wayfire::switcher_apps() else {
            return;
        };
        for item in items {
            let mut ids: Vec<String> = item
                .windows
                .borrow()
                .iter()
                .map(|window| window.app_id.clone())
                .collect();
            ids.sort();
            ids.dedup();
            if ids.is_empty() {
                continue;
            }
            let new = (item.name.clone(), ids);
            if known.contains(&item.id) && self.0.borrow().get(&item.id) == Some(&new) {
                continue;
            }
            let icon = item.icon().and_then(|icon| pixels(&icon, renderer));
            let icon = icon.map(|pixels| glib::base64_encode(&pixels));
            let icon = icon.as_deref().unwrap_or_default();
            if let Err(err) = wayfire::set_switcher_app(&item.id, &new.0, &new.1, SIZE, icon) {
                eprintln!("lux-dock: an app's name for the switcher: {err}");
                continue;
            }
            self.0.borrow_mut().insert(item.id.clone(), new);
        }
    }
}

/// Rows of B, G, R, A, premultiplied.
fn pixels(icon: &gdk::Paintable, renderer: &gsk::Renderer) -> Option<Vec<u8>> {
    let size = f64::from(SIZE);
    let snapshot = gtk::Snapshot::new();
    icon.snapshot(&snapshot, size, size);
    let area = graphene::Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32);
    let texture = renderer.render_texture(snapshot.to_node()?, Some(&area));
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::B8g8r8a8Premultiplied);
    let (bytes, stride) = downloader.download_bytes();
    let row = SIZE as usize * 4;
    let rows = bytes.chunks(stride).take(SIZE as usize);
    Some(
        rows.flat_map(|line| &line[..row.min(line.len())])
            .copied()
            .collect(),
    )
}
