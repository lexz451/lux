//! Tray icon menus. Apps publish them with the `com.canonical.dbusmenu`
//! protocol; this reads the layout into a `gio::Menu` and sends clicks back.
//! Supported: labels, separators, submenus, disabled and hidden items, and
//! checkmarks. Not yet: icons in menu items and shortcuts.

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::dbus::dict_get;

const DBUSMENU_IFACE: &str = "com.canonical.dbusmenu";

/// The menu at `path` on `bus`, with its actions under the `tray` prefix.
pub async fn load(
    bus: &str,
    path: &str,
) -> Result<(gio::Menu, gio::SimpleActionGroup), glib::Error> {
    let proxy = gio::DBusProxy::for_bus_future(
        gio::BusType::Session,
        gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES | gio::DBusProxyFlags::DO_NOT_AUTO_START,
        None,
        bus,
        path,
        DBUSMENU_IFACE,
    )
    .await?;
    // Lets the app update the menu before it shows; optional in the protocol.
    let _ = proxy
        .call_future(
            "AboutToShow",
            Some(&(0i32,).to_variant()),
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await;
    let empty: Vec<String> = Vec::new();
    let reply = proxy
        .call_future(
            "GetLayout",
            Some(&(0i32, -1i32, empty).to_variant()),
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await?;
    // (u revision, (i id, a{sv} properties, av children))
    if reply.type_().as_str() != "(u(ia{sv}av))" {
        return Err(glib::Error::new(
            gio::IOErrorEnum::InvalidData,
            &format!("GetLayout returned {}", reply.type_()),
        ));
    }
    let layout = reply.child_value(1);
    let actions = gio::SimpleActionGroup::new();
    let menu = build(&layout, &actions, &proxy, 0);
    Ok((menu, actions))
}

/// Submenus deeper than this are left out: a broken or hostile app could
/// nest them without end.
const MAX_DEPTH: usize = 8;

fn build(
    node: &glib::Variant,
    actions: &gio::SimpleActionGroup,
    proxy: &gio::DBusProxy,
    depth: usize,
) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    for child in node.child_value(2).iter() {
        let child = unbox(child);
        // (i id, a{sv} properties, av children); skip anything else.
        if child.type_().as_str() != "(ia{sv}av)" {
            continue;
        }
        let id = child.child_value(0).get::<i32>().unwrap_or(0);
        let props = child.child_value(1);
        let string = |key| dict_get(&props, key).and_then(|v| v.get::<String>());
        let boolean = |key, default| {
            dict_get(&props, key)
                .and_then(|v| v.get::<bool>())
                .unwrap_or(default)
        };

        if !boolean("visible", true) {
            continue;
        }
        if string("type").as_deref() == Some("separator") {
            if section.n_items() > 0 {
                menu.append_section(None, &section);
                section = gio::Menu::new();
            }
            continue;
        }
        let label = clean_label(&string("label").unwrap_or_default());
        if string("children-display").as_deref() == Some("submenu") {
            if depth < MAX_DEPTH {
                let submenu = build(&child, actions, proxy, depth + 1);
                section.append_submenu(Some(&label), &submenu);
            }
            continue;
        }

        let name = format!("item{id}");
        let toggle = string("toggle-type").filter(|t| t == "checkmark" || t == "radio");
        let action = match toggle {
            Some(_) => {
                let on = dict_get(&props, "toggle-state").and_then(|v| v.get::<i32>()) == Some(1);
                gio::SimpleAction::new_stateful(&name, None, &on.to_variant())
            }
            None => gio::SimpleAction::new(&name, None),
        };
        action.set_enabled(boolean("enabled", true));
        let proxy = proxy.clone();
        action.connect_activate(move |_, _| {
            let proxy = proxy.clone();
            glib::spawn_future_local(async move {
                // (i id, s event, v data, u timestamp)
                let args = (id, "clicked", 0i32.to_variant(), 0u32).to_variant();
                if let Err(err) = proxy
                    .call_future("Event", Some(&args), gio::DBusCallFlags::NONE, -1)
                    .await
                {
                    eprintln!("lux-shell: tray: menu: {err}");
                }
            });
        });
        actions.add_action(&action);
        section.append(Some(&label), Some(&format!("tray.{name}")));
    }
    if section.n_items() > 0 {
        menu.append_section(None, &section);
    }
    menu
}

/// Children come boxed in a variant; take them out, however deep.
fn unbox(mut value: glib::Variant) -> glib::Variant {
    while let Some(inner) = value
        .type_()
        .is_variant()
        .then(|| value.as_variant())
        .flatten()
    {
        value = inner;
    }
    value
}

/// dbusmenu labels mark the access key with "_" and write a literal "_" as
/// "__"; GTK menus here show no access keys, so drop the markers.
fn clean_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                chars.next();
                out.push('_');
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::clean_label;

    #[test]
    fn drops_access_key_markers() {
        assert_eq!(clean_label("_Quit"), "Quit");
        assert_eq!(clean_label("Show __hidden__ files"), "Show _hidden_ files");
        assert_eq!(clean_label("Plain"), "Plain");
    }
}
