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

/// An app's ID, its name, and the app ID of each of its windows.
type App = (String, String, Vec<String>);

#[derive(Default)]
pub struct Told {
    /// What was told of each app: the name, and its windows' app IDs.
    apps: RefCell<HashMap<String, (String, Vec<String>)>>,
    /// The apps and windows there were then.
    last: RefCell<Vec<App>>,
}

impl Told {
    /// Icons or names may be others now.
    pub fn forget(&self) {
        self.apps.borrow_mut().clear();
        self.last.borrow_mut().clear();
    }

    /// Whether an app, a window or a name came or went. Asking the plugin takes Wayfire's time,
    /// and the dock is brought up to date at every title and every change of focus.
    fn is_new(&self, mut now: Vec<App>) -> bool {
        now.sort();
        self.last.replace_with(|_| now.clone()) != now
    }

    /// Only what is new: with each app's first window, usually. The plugin says what it
    /// knows, which is nothing after it was loaded anew.
    pub fn tell<'a>(
        &self,
        items: impl Iterator<Item = &'a Item> + Clone,
        renderer: &gsk::Renderer,
    ) {
        let now = items.clone().map(|item| {
            let mut ids = app_ids(item);
            ids.sort();
            (item.id.clone(), item.name.clone(), ids)
        });
        if !self.is_new(now.collect()) {
            return;
        }
        // Without the plugin, there's nobody to tell.
        let Ok(known) = wayfire::switcher_apps() else {
            return;
        };
        for item in items {
            let mut ids = app_ids(item);
            ids.sort();
            ids.dedup();
            if ids.is_empty() {
                continue;
            }
            let new = (item.name.clone(), ids);
            if known.contains(&item.id) && self.apps.borrow().get(&item.id) == Some(&new) {
                continue;
            }
            let icon = item.icon().and_then(|icon| pixels(&icon, renderer));
            let icon = icon.map(|pixels| glib::base64_encode(&pixels));
            let icon = icon.as_deref().unwrap_or_default();
            if let Err(err) = wayfire::set_switcher_app(&item.id, &new.0, &new.1, SIZE, icon) {
                eprintln!("lux-dock: an app's name for the switcher: {err}");
                continue;
            }
            self.apps.borrow_mut().insert(item.id.clone(), new);
        }
    }
}

fn app_ids(item: &Item) -> Vec<String> {
    let windows = item.windows.borrow();
    windows.iter().map(|window| window.app_id.clone()).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, windows: &[&str]) -> App {
        let windows = windows.iter().map(|id| id.to_string()).collect();
        (id.into(), name.into(), windows)
    }

    #[test]
    fn asks_only_when_something_came_or_went() {
        let told = Told::default();
        let files = app("files", "Files", &["org.gnome.Nautilus"]);
        let web = app("web", "Web", &["web"]);
        assert!(told.is_new(vec![files.clone(), web.clone()]));
        // A title, the focus, or another order in the dock.
        assert!(!told.is_new(vec![files.clone(), web.clone()]));
        assert!(!told.is_new(vec![web.clone(), files.clone()]));
        // The plugin may have been loaded anew before this window.
        let two = app("web", "Web", &["web", "web"]);
        assert!(told.is_new(vec![files.clone(), two.clone()]));
        assert!(!told.is_new(vec![files.clone(), two]));
        assert!(told.is_new(vec![files.clone(), app("web", "Browser", &["web"])]));
        assert!(told.is_new(vec![files.clone()]));
        told.forget();
        assert!(told.is_new(vec![files]));
    }
}
