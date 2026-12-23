//! A systemd scope for each app Lux starts. Started plainly, an app belongs to
//! the unit of the program that started it, so systemd-oomd takes all of them
//! when one eats the memory. In a scope it stands alone, under a name that also
//! tells the desktop portals which app it is.

use gtk::prelude::*;
use gtk::{gio, glib};

/// Put what `context` starts in scopes. Only in a real session: nested, the
/// user's systemd is the host's.
pub fn follow(context: &gio::AppLaunchContext) {
    if !crate::real_session() {
        return;
    }
    context.connect_launched(|_, app, data| {
        let Some(pid) = started(data) else { return };
        let id = app.id().unwrap_or_default();
        let name = app.name().to_string();
        glib::spawn_future_local(async move {
            if let Err(err) = start(&unit_name(&id, pid), &name, pid).await
                // A program that passed on to one that runs already is gone.
                && std::path::Path::new(&format!("/proc/{pid}")).exists()
            {
                eprintln!("lux: a scope for {name}: {err}");
            }
        });
    });
}

/// The process GIO started. It says 0 when D-Bus started the app, which has a
/// unit then; systemd would take 0 for the program that asks.
fn started(data: &glib::Variant) -> Option<u32> {
    let pid = glib::VariantDict::new(Some(data)).lookup::<i32>("pid");
    u32::try_from(pid.ok()??).ok().filter(|pid| *pid > 0)
}

async fn start(unit: &str, description: &str, pid: u32) -> Result<(), glib::Error> {
    let properties = vec![
        ("PIDs", vec![pid].to_variant()),
        ("Description", description.to_variant()),
        ("Slice", "app.slice".to_variant()),
        // What outlives the session's end goes with it, within 5 seconds.
        ("PartOf", vec!["lux-session.target"].to_variant()),
        ("TimeoutStopUSec", 5_000_000u64.to_variant()),
        // Out of memory, the kernel ends one process, such as a browser's tab:
        // the rest of the app stays.
        ("OOMPolicy", "continue".to_variant()),
        ("CollectMode", "inactive-or-failed".to_variant()),
    ];
    let auxiliary: Vec<(String, Vec<(String, glib::Variant)>)> = Vec::new();
    let bus = gio::bus_get_future(gio::BusType::Session).await?;
    bus.call_future(
        Some("org.freedesktop.systemd1"),
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "StartTransientUnit",
        Some(&(unit, "fail", properties, auxiliary).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
    )
    .await
    .map(|_| ())
}

/// `app-<who started it>-<app ID>-<number>.scope`, systemd's form for apps:
/// <https://systemd.io/DESKTOP_ENVIRONMENTS>
fn unit_name(id: &str, pid: u32) -> String {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    let mut escaped = String::new();
    for byte in id.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b':' | b'.' => {
                escaped.push(byte.into());
            }
            _ => escaped.push_str(&format!("\\x{byte:02x}")),
        }
    }
    format!("app-lux-{escaped}-{pid}.scope")
}

#[cfg(test)]
mod tests {
    use super::{started, unit_name};
    use gtk::glib::VariantDict;

    #[test]
    fn leaves_apps_from_dbus_alone() {
        let data = |pid: i32| {
            let data = VariantDict::new(None);
            data.insert("pid", pid);
            data.end()
        };
        assert_eq!(started(&data(7)), Some(7));
        assert_eq!(started(&data(0)), None);
        assert_eq!(started(&VariantDict::new(None).end()), None);
    }

    #[test]
    fn names_scopes() {
        assert_eq!(
            unit_name("org.gnome.Files.desktop", 7),
            "app-lux-org.gnome.Files-7.scope"
        );
        assert_eq!(
            unit_name("brave-origin.desktop", 12),
            "app-lux-brave\\x2dorigin-12.scope"
        );
    }
}
