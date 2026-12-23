//! The trash at the end of the dock. GVfs says whether there's something in it
//! (`trash:///`, that of every drive); without GVfs the dock shows none. Files
//! does the rest: it opens it, asks before emptying it, and moves files there.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

/// Its item's ID in the dock.
pub const ID: &str = "trash";

const URI: &str = "trash:///";
const COUNT: &str = "trash::item-count";
/// Emptying it reports every single file.
const WAIT: Duration = Duration::from_millis(200);

/// Call `changed` with whether something is in the trash, now and after every
/// change, for as long as the program runs. Not at all without GVfs.
pub fn watch(changed: impl Fn(bool) + 'static) {
    glib::spawn_future_local(async move {
        let trash = gio::File::for_uri(URI);
        let Some(full) = full(&trash).await else {
            return;
        };
        changed(full);
        let monitor =
            match trash.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
                Ok(monitor) => monitor,
                Err(err) => return eprintln!("lux-dock: watching the trash: {err}"),
            };
        let (changed, waiting) = (Rc::new(changed), Rc::new(Cell::new(false)));
        monitor.connect_changed(move |_, _, _, _| {
            if waiting.replace(true) {
                return;
            }
            let (trash, changed, waiting) = (trash.clone(), changed.clone(), waiting.clone());
            glib::spawn_future_local(async move {
                glib::timeout_future(WAIT).await;
                waiting.set(false);
                if let Some(full) = self::full(&trash).await {
                    changed(full);
                }
            });
        });
        // Kept for as long as the program runs, or it would stop reporting.
        std::mem::forget(monitor);
    });
}

async fn full(trash: &gio::File) -> Option<bool> {
    let info = trash
        .query_info_future(
            COUNT,
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await
        .ok()?;
    Some(info.attribute_uint32(COUNT) > 0)
}

pub fn open(context: Option<&gtk::gdk::AppLaunchContext>) {
    if let Err(err) = gio::AppInfo::launch_default_for_uri(URI, context) {
        eprintln!("lux-dock: opening the trash: {err}");
    }
}

/// Files asks first, and shows how far it is.
pub fn empty() {
    ask_files("EmptyTrash", (true, platform_data()).to_variant());
}

/// Files can undo it, and asks about what can't go to a trash.
pub fn take(files: &[gio::File]) {
    let uris: Vec<String> = files.iter().map(|file| file.uri().into()).collect();
    ask_files("TrashURIs", (uris, platform_data()).to_variant());
}

/// Nothing to say about the window it's called from.
fn platform_data() -> glib::VariantDict {
    glib::VariantDict::new(None)
}

fn ask_files(method: &'static str, parameters: glib::Variant) {
    glib::spawn_future_local(async move {
        let call = async {
            gio::bus_get_future(gio::BusType::Session)
                .await?
                .call_future(
                    Some("org.gnome.Nautilus"),
                    "/org/gnome/Nautilus/FileOperations2",
                    "org.gnome.Nautilus.FileOperations2",
                    method,
                    Some(&parameters),
                    None,
                    gio::DBusCallFlags::NONE,
                    -1,
                )
                .await
        };
        if let Err(err) = call.await {
            eprintln!("lux-dock: trash: {err}");
        }
    });
}
