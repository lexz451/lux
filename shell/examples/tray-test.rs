//! A test app that puts an icon in the tray, through the StatusNotifierItem
//! protocol, to try the panel's tray with. Run it in the nested session's
//! toolbox (`cargo run --example tray-test`) and stop it with Ctrl+C.
//!
//! - Left click: switches the icon between a sun and a moon.
//! - Right click: a menu with "Switch Icon", a "Checked" checkmark and
//!   "Quit" (com.canonical.dbusmenu).
//! - Middle click and scrolling: printed.
//!
//! Every call the app gets is printed, to follow the round trip.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";
const MENU_IFACE: &str = "com.canonical.dbusmenu";

const ITEM_XML: &str = r#"
<node>
  <interface name="org.kde.StatusNotifierItem">
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <signal name="NewIcon"/>
    <signal name="NewTitle"/>
    <signal name="NewStatus"><arg type="s"/></signal>
    <signal name="NewToolTip"/>
  </interface>
</node>
"#;

const MENU_XML: &str = r#"
<node>
  <interface name="com.canonical.dbusmenu">
    <method name="GetLayout">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" direction="in"/><arg type="s" direction="in"/>
      <arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
    <method name="AboutToShow">
      <arg type="i" direction="in"/><arg type="b" direction="out"/>
    </method>
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
    <signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
  </interface>
</node>
"#;

/// Menu item ids.
const SWITCH: i32 = 1;
const CHECKED: i32 = 2;
const SEPARATOR: i32 = 3;
const QUIT: i32 = 4;

struct App {
    conn: gio::DBusConnection,
    main_loop: glib::MainLoop,
    night: Cell<bool>,
    checked: Cell<bool>,
    revision: Cell<u32>,
}

impl App {
    fn icon(&self) -> &'static str {
        if self.night.get() {
            "weather-clear-night-symbolic"
        } else {
            "weather-clear-symbolic"
        }
    }

    fn switch_icon(&self) {
        self.night.set(!self.night.get());
        println!("tray-test: icon is now {}", self.icon());
        self.emit(ITEM_PATH, ITEM_IFACE, "NewIcon", None);
        self.emit(ITEM_PATH, ITEM_IFACE, "NewToolTip", None);
    }

    fn emit(&self, path: &str, iface: &str, signal: &str, args: Option<glib::Variant>) {
        if let Err(err) = self
            .conn
            .emit_signal(None, path, iface, signal, args.as_ref())
        {
            eprintln!("tray-test: {signal}: {err}");
        }
    }

    fn menu_event(&self, id: i32) {
        match id {
            SWITCH => self.switch_icon(),
            CHECKED => {
                self.checked.set(!self.checked.get());
                println!("tray-test: checked is now {}", self.checked.get());
                self.revision.set(self.revision.get() + 1);
                let args = (self.revision.get(), 0i32).to_variant();
                self.emit(MENU_PATH, MENU_IFACE, "LayoutUpdated", Some(args));
            }
            QUIT => {
                println!("tray-test: quit");
                self.main_loop.quit();
            }
            _ => {}
        }
    }

    /// (ia{sv}av): the root and its children.
    fn layout(&self) -> glib::Variant {
        let item = |id: i32, props: Vec<(&str, glib::Variant)>| {
            let props: std::collections::HashMap<String, glib::Variant> =
                props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            let children: Vec<glib::Variant> = Vec::new();
            (id, props, children).to_variant()
        };
        let children = vec![
            item(SWITCH, vec![("label", "_Switch Icon".to_variant())]),
            item(
                CHECKED,
                vec![
                    ("label", "Checked".to_variant()),
                    ("toggle-type", "checkmark".to_variant()),
                    ("toggle-state", i32::from(self.checked.get()).to_variant()),
                ],
            ),
            item(SEPARATOR, vec![("type", "separator".to_variant())]),
            item(QUIT, vec![("label", "_Quit".to_variant())]),
        ];
        let root_props: std::collections::HashMap<String, glib::Variant> =
            [("children-display".to_owned(), "submenu".to_variant())].into();
        (0i32, root_props, children).to_variant()
    }
}

fn main() -> glib::ExitCode {
    let main_loop = glib::MainLoop::new(None, false);
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("tray-test: session bus: {err}");
            return glib::ExitCode::FAILURE;
        }
    };
    let app = Rc::new(App {
        conn: conn.clone(),
        main_loop: main_loop.clone(),
        night: Cell::new(false),
        checked: Cell::new(true),
        revision: Cell::new(1),
    });

    let item_info = gio::DBusNodeInfo::for_xml(ITEM_XML)
        .expect("item XML")
        .lookup_interface(ITEM_IFACE)
        .expect("item interface");
    let calls = Rc::clone(&app);
    let props = Rc::clone(&app);
    conn.register_object(ITEM_PATH, &item_info)
        .method_call(move |_, _, _, _, method, params, invocation| {
            println!("tray-test: {method}{params}");
            match method {
                "Activate" => calls.switch_icon(),
                "ContextMenu" => println!("tray-test: (the host should show the menu instead)"),
                _ => {}
            }
            invocation.return_value(None);
        })
        .property(move |_, _, _, _, property| match property {
            "Category" => "ApplicationStatus".to_variant(),
            "Id" => "lux-tray-test".to_variant(),
            "Title" => "Lux tray test".to_variant(),
            "Status" => "Active".to_variant(),
            "IconName" => props.icon().to_variant(),
            "ToolTip" => {
                let pixmaps: Vec<(i32, i32, Vec<u8>)> = Vec::new();
                let text = format!("Lux tray test: {}", props.icon());
                ("", pixmaps, text, "").to_variant()
            }
            "ItemIsMenu" => false.to_variant(),
            "Menu" => glib::variant::ObjectPath::try_from(MENU_PATH.to_owned())
                .expect("valid path")
                .to_variant(),
            _ => "".to_variant(),
        })
        .build()
        .expect("register item");

    let menu_info = gio::DBusNodeInfo::for_xml(MENU_XML)
        .expect("menu XML")
        .lookup_interface(MENU_IFACE)
        .expect("menu interface");
    let menu = Rc::clone(&app);
    conn.register_object(MENU_PATH, &menu_info)
        .method_call(move |_, _, _, _, method, params, invocation| match method {
            "GetLayout" => {
                // A tuple of Rust values would box the layout as a "v".
                let reply = glib::Variant::tuple_from_iter([
                    menu.revision.get().to_variant(),
                    menu.layout(),
                ]);
                invocation.return_value(Some(&reply));
            }
            "Event" => {
                let id = params.child_value(0).get::<i32>().unwrap_or(0);
                let event = params.child_value(1).str().unwrap_or_default().to_owned();
                println!("tray-test: menu Event({id}, {event})");
                if event == "clicked" {
                    menu.menu_event(id);
                }
                invocation.return_value(None);
            }
            "AboutToShow" => invocation.return_value(Some(&(false,).to_variant())),
            _ => invocation.return_value(None),
        })
        .property(|_, _, _, _, property| match property {
            "Version" => 3u32.to_variant(),
            _ => "normal".to_variant(),
        })
        .build()
        .expect("register menu");

    let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let registered = conn
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name.as_str(), 4u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
        )
        .and_then(|_| {
            conn.call_sync(
                Some("org.kde.StatusNotifierWatcher"),
                "/StatusNotifierWatcher",
                "org.kde.StatusNotifierWatcher",
                "RegisterStatusNotifierItem",
                Some(&(name.as_str(),).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
            )
        });
    if let Err(err) = registered {
        eprintln!("tray-test: can't register with the StatusNotifierWatcher: {err}");
        return glib::ExitCode::FAILURE;
    }
    println!("tray-test: registered as {name}; Ctrl+C to quit");

    // Ctrl+C ends the process; the watcher drops the icon when it leaves the
    // bus.
    main_loop.run();
    glib::ExitCode::SUCCESS
}
