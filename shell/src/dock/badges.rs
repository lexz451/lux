//! Counts, progress and "look at me" from apps, through the LauncherEntry
//! D-Bus signal that Ubuntu's dock, KDE and others follow (browsers, mail and
//! chat apps send it).

use std::collections::HashMap;

use gtk::{gio, glib};

const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
/// Some apps only send updates while something owns this name.
const NAME: &str = "com.canonical.Unity";

/// The parts of an update that were sent; the rest stays as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    pub count: Option<i64>,
    pub count_visible: Option<bool>,
    pub progress: Option<f64>,
    pub progress_visible: Option<bool>,
    pub urgent: Option<bool>,
}

impl Update {
    /// Put a later one on top.
    pub fn add(&mut self, later: Update) {
        self.count = later.count.or(self.count);
        self.count_visible = later.count_visible.or(self.count_visible);
        self.progress = later.progress.or(self.progress);
        self.progress_visible = later.progress_visible.or(self.progress_visible);
        self.urgent = later.urgent.or(self.urgent);
    }
}

/// Call `on_update` with a desktop file ID and its update. The subscription
/// lasts as long as the program.
pub fn watch(connection: &gio::DBusConnection, on_update: impl Fn(&str, Update) + 'static) {
    let subscription = connection.subscribe_to_signal(
        None,
        Some(INTERFACE),
        Some("Update"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some((id, update)) = parse(signal.parameters) {
                on_update(&id, update);
            }
        },
    );
    std::mem::forget(subscription);
    gio::bus_own_name_on_connection(
        connection,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
}

/// Parameters are (`application://firefox.desktop`, properties). Anything
/// else is ignored: any app can send this signal.
fn parse(parameters: &glib::Variant) -> Option<(String, Update)> {
    let (uri, properties) = parameters.get::<(String, HashMap<String, glib::Variant>)>()?;
    let id = uri.strip_prefix("application://")?.to_owned();
    let flag = |name: &str| properties.get(name).and_then(|value| value.get::<bool>());
    Some((
        id,
        Update {
            count: properties.get("count").and_then(|value| {
                value
                    .get::<i64>()
                    .or_else(|| value.get::<i32>().map(i64::from))
            }),
            count_visible: flag("count-visible"),
            progress: properties
                .get("progress")
                .and_then(|value| value.get::<f64>())
                .filter(|progress| progress.is_finite()),
            progress_visible: flag("progress-visible"),
            urgent: flag("urgent"),
        },
    ))
}

/// The text of a badge.
pub fn count_text(count: i64) -> String {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::prelude::*;

    #[test]
    fn reads_updates() {
        let properties = HashMap::from([
            ("count".to_owned(), 5i64.to_variant()),
            ("count-visible".to_owned(), true.to_variant()),
            ("progress".to_owned(), "half".to_variant()),
        ]);
        let (id, update) = parse(&("application://a.desktop", properties).to_variant()).unwrap();
        assert_eq!(id, "a.desktop");
        assert_eq!(update.count, Some(5));
        assert_eq!(update.count_visible, Some(true));
        assert_eq!(update.progress, None);
        assert_eq!(update.urgent, None);
    }

    #[test]
    fn ignores_other_signals() {
        assert_eq!(parse(&("application://a.desktop",).to_variant()), None);
        let empty: HashMap<String, glib::Variant> = HashMap::new();
        assert_eq!(parse(&("a.desktop", empty).to_variant()), None);
    }

    #[test]
    fn later_updates_keep_the_rest() {
        let mut badge = Update {
            count: Some(5),
            count_visible: Some(true),
            ..Update::default()
        };
        badge.add(Update {
            count: Some(6),
            urgent: Some(true),
            ..Update::default()
        });
        assert_eq!(badge.count, Some(6));
        assert_eq!(badge.count_visible, Some(true));
        assert_eq!(badge.urgent, Some(true));
    }

    #[test]
    fn long_counts_are_cut() {
        assert_eq!(count_text(7), "7");
        assert_eq!(count_text(100), "99+");
    }
}
