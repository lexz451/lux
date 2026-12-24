//! A notification, as read from an app's `Notify` call.

use std::collections::HashMap;
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::glib;
use gtk::prelude::*;

use crate::image::Picture;
use crate::markup;
use crate::reply::{self, Reply};

/// How long a banner stays when the app leaves it to us.
const BANNER: Duration = Duration::from_secs(5);
const MAX_TITLE: usize = 200;
const MAX_ACTIONS: usize = 6;
/// Longest action key, in bytes. A longer one can't be cut: it has to go back
/// to the app as it was, so its action is dropped.
const MAX_KEY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timeout {
    /// Left to us: the banner goes, the notification stays in the pane.
    Default,
    /// The banner stays until someone closes it.
    Never,
    /// The app's own: the notification expires, and the app is told.
    After(Duration),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    /// Set by the store.
    pub id: u32,
    /// Its program's own name on the bus.
    pub sender: String,
    pub app: App,
    pub icon: Option<Picture>,
    /// A picture of its own (an album cover, who wrote), next to the text.
    pub image: Option<Picture>,
    pub title: String,
    /// Pango markup, cleaned.
    pub body: String,
    /// Key and label, without the default action.
    pub actions: Vec<(String, String)>,
    /// Can be answered with a text.
    pub reply: Option<Reply>,
    /// Has a `default` action: what a click runs.
    pub has_default: bool,
    pub critical: bool,
    pub timeout: Timeout,
    /// Not to be kept once its banner is gone.
    pub transient: bool,
    /// Stays after its actions run.
    pub resident: bool,
    /// The app still waits for its actions or its end. After it expired it's
    /// only history.
    pub live: bool,
    /// When it came, in seconds since 1970.
    pub time: i64,
}

/// Who sent it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// Notifications with the same key are one group.
    pub key: String,
    pub name: String,
    pub desktop: Option<DesktopAppInfo>,
}

impl Notification {
    /// From the parameters of `Notify`, `(susssasa{sv}i)`, with the ID it
    /// replaces (0: none). Hints of the wrong type are ignored.
    pub fn parse(
        parameters: &glib::Variant,
        sender: &str,
        time: i64,
    ) -> Option<(Notification, u32)> {
        type Parameters = (
            String,
            u32,
            String,
            String,
            String,
            Vec<String>,
            HashMap<String, glib::Variant>,
            i32,
        );
        let (app_name, replaces, app_icon, summary, body, actions, hints, timeout) =
            parameters.get::<Parameters>()?;
        let text = |name: &str| hints.get(name).and_then(|hint| hint.get::<String>());
        let flag = |name: &str| {
            let hint = hints.get(name);
            hint.and_then(|hint| hint.get::<bool>()).unwrap_or(false)
        };

        let entry = text("desktop-entry").unwrap_or_default();
        let app = App::find(&entry, &app_name);
        // In the order the specification gives, with the names old versions
        // of it had.
        let data = |names: &[&str]| {
            let hint = names.iter().find_map(|name| hints.get(*name));
            hint.and_then(Picture::from_data)
        };
        let mut image = data(&["image-data", "image_data"])
            .or_else(|| {
                let path = text("image-path").or_else(|| text("image_path"))?;
                Picture::from_name(&path)
            })
            .or_else(|| data(&["icon_data"]));
        // The app's own icon. Without a desktop file, that's the one it sent;
        // with one, a different icon is about this notification.
        let own = app.desktop.as_ref().and_then(|desktop| desktop.icon());
        let icon = match own {
            Some(own) => {
                let same = own.to_string().is_some_and(|own| own == app_icon);
                if image.is_none() && !same && app_icon != entry {
                    image = Picture::from_name(&app_icon);
                }
                Some(Picture::Icon(own))
            }
            None => Picture::from_name(&app_icon),
        };

        let actions: Vec<(String, String)> = actions
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|[key, _]| key.len() <= MAX_KEY)
            .map(|[key, label]| (key.clone(), markup::cut(&markup::one_line(label), 60)))
            .collect();
        let reply = actions.iter().find(|(key, _)| key == reply::ACTION);
        let reply = reply.map(|(_, label)| {
            let placeholder = text("x-kde-reply-placeholder-text").unwrap_or_default();
            let placeholder = markup::cut(&markup::one_line(&placeholder), 60);
            let or =
                |text: &str, other: &str| if text.is_empty() { other } else { text }.to_owned();
            Reply {
                label: or(label, "Reply"),
                placeholder: or(&placeholder, "Reply"),
            }
        });
        let title = markup::cut(&markup::one_line(&summary), MAX_TITLE);
        let notification = Notification {
            id: 0,
            sender: sender.to_owned(),
            title: if title.trim().is_empty() {
                app.name.clone()
            } else {
                title
            },
            app,
            icon,
            image,
            body: markup::clean(&body),
            reply,
            has_default: actions.iter().any(|(key, _)| key == "default"),
            actions: actions
                .into_iter()
                .filter(|(key, _)| key != "default" && key != reply::ACTION)
                .take(MAX_ACTIONS)
                .collect(),
            critical: hints.get("urgency").and_then(number) == Some(2),
            timeout: match timeout {
                0 => Timeout::Never,
                1.. => Timeout::After(Duration::from_millis(timeout as u64)),
                _ => Timeout::Default,
            },
            transient: flag("transient"),
            resident: flag("resident"),
            live: true,
            time,
        };
        Some((notification, replaces))
    }

    /// How long until its time is up. Critical ones wait for the user.
    pub fn lifetime(&self) -> Option<Duration> {
        match self.timeout {
            _ if self.critical => None,
            Timeout::Never => None,
            Timeout::Default => Some(BANNER),
            Timeout::After(time) => Some(time),
        }
    }
}

/// The urgency is a byte; some apps send another integer.
fn number(hint: &glib::Variant) -> Option<i64> {
    hint.get::<u8>()
        .map(i64::from)
        .or_else(|| hint.get::<i32>().map(i64::from))
        .or_else(|| hint.get::<u32>().map(i64::from))
}

impl App {
    fn find(entry: &str, app_name: &str) -> App {
        let desktop = [entry, app_name].into_iter().find_map(desktop_file);
        let name = match &desktop {
            Some(desktop) => markup::one_line(&desktop.name()),
            None => markup::cut(markup::one_line(app_name).trim(), 60),
        };
        let key = match desktop.as_ref().and_then(|desktop| desktop.id()) {
            Some(id) => id.to_string(),
            None => name.to_lowercase(),
        };
        App {
            key,
            name: if name.is_empty() {
                "Notification".into()
            } else {
                name
            },
            desktop,
        }
    }
}

fn desktop_file(name: &str) -> Option<DesktopAppInfo> {
    let name = name.strip_suffix(".desktop").unwrap_or(name);
    if name.is_empty() || name.len() > 255 || name.contains('/') {
        return None;
    }
    DesktopAppInfo::new(&format!("{name}.desktop"))
        .or_else(|| DesktopAppInfo::new(&format!("{}.desktop", name.to_lowercase())))
}

/// How long ago, as macOS words it.
pub fn ago(time: i64, now: &glib::DateTime) -> String {
    let seconds = now.to_unix() - time;
    let minutes = seconds / 60;
    let Ok(then) = glib::DateTime::from_unix_utc(time).and_then(|t| t.to_timezone(&now.timezone()))
    else {
        return String::new();
    };
    let day = |date: &glib::DateTime| date.format("%F").ok();
    let yesterday = now.add_days(-1).ok();
    let format = |format| then.format(format).map(String::from).unwrap_or_default();
    match minutes {
        ..1 => "now".into(),
        1..60 => format!("{minutes}m ago"),
        _ if day(&then) == day(now) || minutes < 6 * 60 => format!("{}h ago", minutes / 60),
        _ if yesterday.is_some_and(|yesterday| day(&then) == day(&yesterday)) => "Yesterday".into(),
        _ if minutes < 6 * 24 * 60 => format("%A"),
        _ => format("%b %-d"),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn notify(
        app: &str,
        actions: &[&str],
        hints: Vec<(&str, glib::Variant)>,
        timeout: i32,
    ) -> Notification {
        let hints: HashMap<String, glib::Variant> = hints
            .into_iter()
            .map(|(name, hint)| (name.to_owned(), hint))
            .collect();
        let actions: Vec<String> = actions.iter().map(|a| a.to_string()).collect();
        let parameters = (app, 7u32, "", "Title", "Body", actions, hints, timeout).to_variant();
        assert_eq!(parameters.type_().as_str(), "(susssasa{sv}i)");
        let (notification, replaces) = Notification::parse(&parameters, ":1.1", 0).unwrap();
        assert_eq!(replaces, 7);
        notification
    }

    #[test]
    fn reads_the_reply() {
        let hint = ("x-kde-reply-placeholder-text", "Write\nback".to_variant());
        let n = notify("x", &["inline-reply", "", "a", "Later"], vec![hint], -1);
        let reply = Reply {
            label: "Reply".into(),
            placeholder: "Write back".into(),
        };
        assert_eq!(n.reply, Some(reply));
        assert_eq!(n.actions, [("a".to_owned(), "Later".to_owned())]);
        assert_eq!(notify("x", &["a", "Later"], vec![], -1).reply, None);
    }

    #[test]
    fn reads_actions() {
        let n = notify("x", &["default", "Open", "a", "Reply", "odd"], vec![], -1);
        assert!(n.has_default);
        assert_eq!(n.actions, [("a".to_owned(), "Reply".to_owned())]);
        assert_eq!(
            notify("x", &["a", "b"].repeat(50), vec![], -1)
                .actions
                .len(),
            6
        );
    }

    #[test]
    fn actions_with_long_keys_are_dropped() {
        let (fits, long) = ("k".repeat(MAX_KEY), "k".repeat(MAX_KEY + 1));
        let n = notify("x", &[&long, "Long", &fits, "Fits"], vec![], -1);
        assert_eq!(n.actions, [(fits, "Fits".to_owned())]);
    }

    #[test]
    fn labels_and_app_names_are_one_line() {
        let n = notify(
            "My\nold\u{2028}app\n",
            &["a", "b\nc\td\u{2029}e"],
            vec![],
            -1,
        );
        assert_eq!(n.app.name, "My old app");
        assert_eq!(n.actions[0].1, "b c d e");
    }

    #[test]
    fn hints_of_the_wrong_type_are_ignored() {
        let wrong = vec![
            ("urgency", "high".to_variant()),
            ("transient", 1i32.to_variant()),
            ("resident", "yes".to_variant()),
            ("image-data", (1i32, 2i32).to_variant()),
            ("image-path", 5u8.to_variant()),
            ("desktop-entry", vec!["a", "b"].to_variant()),
        ];
        let n = notify("x", &[], wrong, -1);
        assert!(!n.critical && !n.transient && !n.resident);
        assert!(n.image.is_none());
        assert_eq!(n.app.name, "x");
    }

    #[test]
    fn urgency_and_timeout_set_the_lifetime() {
        let critical = |hint: glib::Variant| notify("x", &[], vec![("urgency", hint)], 10);
        assert_eq!(critical(2u8.to_variant()).lifetime(), None);
        assert_eq!(critical(2i32.to_variant()).lifetime(), None);
        assert_eq!(
            critical(1u8.to_variant()).lifetime(),
            Some(Duration::from_millis(10))
        );
        assert_eq!(notify("x", &[], vec![], 0).lifetime(), None);
        assert_eq!(notify("x", &[], vec![], -1).lifetime(), Some(BANNER));
        assert_eq!(notify("x", &[], vec![], i32::MIN).lifetime(), Some(BANNER));
    }

    #[test]
    fn desktop_entries_stay_in_their_folders() {
        assert!(desktop_file("../../etc/passwd").is_none());
        assert!(desktop_file("").is_none());
        assert!(desktop_file(&"x".repeat(5000)).is_none());
    }

    #[test]
    fn words_for_times() {
        let utc = glib::TimeZone::utc();
        // A Tuesday, 15:00.
        let now = glib::DateTime::new(&utc, 2026, 12, 22, 15, 0, 0.0).unwrap();
        let ago = |seconds: i64| ago(now.to_unix() - seconds, &now);
        const HOUR: i64 = 3600;
        assert_eq!(ago(-5), "now");
        assert_eq!(ago(59), "now");
        assert_eq!(ago(60), "1m ago");
        assert_eq!(ago(2 * HOUR), "2h ago");
        assert_eq!(ago(14 * HOUR), "14h ago");
        assert_eq!(ago(16 * HOUR), "Yesterday");
        assert_eq!(ago(3 * 24 * HOUR), "Saturday");
        assert_eq!(ago(20 * 24 * HOUR), "Dec 2");
    }
}
