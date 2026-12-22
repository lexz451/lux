//! One tray icon: a StatusNotifierItem shown as a panel button.
//!
//! Left click activates the app (or opens its menu, for items that are only
//! a menu), right click opens its menu, middle click is the secondary
//! action, and scrolling is passed on. Hidden while the item says it's
//! passive.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use super::{menu, of_type};
use crate::dbus::dict_get;
use crate::menus;

const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";

/// Item signals after which its properties are read again.
const UPDATE_SIGNALS: [&str; 6] = [
    "NewIcon",
    "NewAttentionIcon",
    "NewOverlayIcon",
    "NewTitle",
    "NewToolTip",
    "NewStatus",
];

pub struct Item {
    pub button: gtk::Button,
    popover: gtk::PopoverMenu,
}

impl Drop for Item {
    fn drop(&mut self) {
        // The popover is parented to the button by hand; let it go with it.
        self.popover.unparent();
    }
}

#[derive(Default)]
struct Props {
    item_is_menu: bool,
    /// Object path of the item's dbusmenu, if it has one.
    menu: Option<String>,
}

pub async fn new(bus: String, path: String) -> Result<Rc<Item>, glib::Error> {
    let proxy = gio::DBusProxy::for_bus_future(
        gio::BusType::Session,
        gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES | gio::DBusProxyFlags::DO_NOT_AUTO_START,
        None,
        &bus,
        &path,
        ITEM_IFACE,
    )
    .await?;

    let image = gtk::Image::new();
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.set_child(Some(&image));
    let popover = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
    popover.set_has_arrow(false);
    popover.set_parent(&button);
    menus::watch(&popover);

    let props = Rc::new(RefCell::new(Props::default()));
    let item = Rc::new(Item {
        button: button.clone(),
        popover: popover.clone(),
    });

    update(&proxy, &button, &image, &props).await;
    proxy.connect_local(
        "g-signal",
        false,
        glib::clone!(
            #[weak]
            button,
            #[weak]
            image,
            #[strong]
            props,
            #[upgrade_or]
            None,
            move |args| {
                let signal = args[2].get::<String>().unwrap_or_default();
                let proxy = args[0].get::<gio::DBusProxy>().ok()?;
                if UPDATE_SIGNALS.contains(&signal.as_str()) {
                    let (button, image, props) = (button.clone(), image.clone(), Rc::clone(&props));
                    glib::spawn_future_local(async move {
                        update(&proxy, &button, &image, &props).await;
                    });
                }
                None
            }
        ),
    );

    // Left click.
    button.connect_clicked(glib::clone!(
        #[strong]
        proxy,
        #[strong]
        props,
        #[weak]
        popover,
        #[strong]
        bus,
        move |_| {
            let (is_menu, has_menu) = {
                let props = props.borrow();
                (props.item_is_menu, props.menu.is_some())
            };
            if is_menu && has_menu {
                show_menu(&bus, &props, &popover);
            } else {
                call(&proxy, "Activate", (0i32, 0i32).to_variant());
            }
        }
    ));

    // Right and middle click.
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.connect_released(glib::clone!(
        #[strong]
        proxy,
        #[strong]
        props,
        #[weak]
        popover,
        move |gesture, _, _, _| match gesture.current_button() {
            gdk::BUTTON_SECONDARY => {
                if props.borrow().menu.is_some() {
                    show_menu(&bus, &props, &popover);
                } else {
                    call(&proxy, "ContextMenu", (0i32, 0i32).to_variant());
                }
            }
            gdk::BUTTON_MIDDLE => call(&proxy, "SecondaryActivate", (0i32, 0i32).to_variant()),
            _ => {}
        }
    ));
    button.add_controller(click);

    let scroll = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    scroll.connect_scroll(glib::clone!(
        #[strong]
        proxy,
        move |_, _, dy| {
            // The protocol counts up as positive.
            let delta = -dy.round() as i32;
            if delta != 0 {
                call(&proxy, "Scroll", (delta, "vertical").to_variant());
            }
            glib::Propagation::Stop
        }
    ));
    button.add_controller(scroll);

    Ok(item)
}

fn call(proxy: &gio::DBusProxy, method: &'static str, args: glib::Variant) {
    let proxy = proxy.clone();
    glib::spawn_future_local(async move {
        if let Err(err) = proxy
            .call_future(method, Some(&args), gio::DBusCallFlags::NONE, -1)
            .await
        {
            eprintln!("lux-shell: tray: {method}: {}", err.message());
        }
    });
}

fn show_menu(bus: &str, props: &RefCell<Props>, popover: &gtk::PopoverMenu) {
    let Some(path) = props.borrow().menu.clone() else {
        return;
    };
    let (bus, popover) = (bus.to_owned(), popover.clone());
    glib::spawn_future_local(async move {
        match menu::load(&bus, &path).await {
            Ok((model, actions)) => {
                if let Some(button) = popover.parent() {
                    button.insert_action_group("tray", Some(&actions));
                }
                popover.set_menu_model(Some(&model));
                popover.popup();
            }
            Err(err) => eprintln!("lux-shell: tray: menu: {}", err.message()),
        }
    });
}

/// Read the item's properties and show them.
async fn update(
    proxy: &gio::DBusProxy,
    button: &gtk::Button,
    image: &gtk::Image,
    props: &RefCell<Props>,
) {
    let reply = proxy
        .call_future(
            "org.freedesktop.DBus.Properties.GetAll",
            Some(&(ITEM_IFACE,).to_variant()),
            gio::DBusCallFlags::NONE,
            -1,
        )
        .await;
    let all = match reply.map(|reply| of_type(reply, "(a{sv})")) {
        Ok(Some(reply)) => reply.child_value(0),
        Ok(None) => return eprintln!("lux-shell: tray: GetAll returned the wrong type"),
        Err(err) => return eprintln!("lux-shell: tray: {}", err.message()),
    };
    let string = |key| {
        dict_get(&all, key)
            .and_then(|v| v.get::<String>())
            .unwrap_or_default()
    };

    let status = string("Status");
    button.set_visible(status != "Passive");

    // NeedsAttention shows the attention icon, when there is one.
    let attention = status == "NeedsAttention";
    let (name_key, pixmap_key) = if attention && !string("AttentionIconName").is_empty() {
        ("AttentionIconName", "AttentionIconPixmap")
    } else {
        ("IconName", "IconPixmap")
    };
    let icon_name = string(name_key);
    let theme_path = string("IconThemePath");
    if !theme_path.is_empty() {
        let theme = gtk::IconTheme::for_display(&button.display());
        if !theme
            .search_path()
            .iter()
            .any(|p| p.to_str() == Some(theme_path.as_str()))
        {
            theme.add_search_path(&theme_path);
        }
    }
    let pixmap = dict_get(&all, pixmap_key).and_then(|p| texture(&p));
    match (icon_name.is_empty(), pixmap) {
        (false, _) => image.set_icon_name(Some(&icon_name)),
        (true, Some(texture)) => image.set_paintable(Some(&texture)),
        (true, None) => image.set_icon_name(Some("application-x-executable-symbolic")),
    }

    // ToolTip: (s icon name, a(iiay) icon pixmaps, s title, s description).
    let tooltip = dict_get(&all, "ToolTip")
        .and_then(|t| of_type(t, "(sa(iiay)ss)"))
        .and_then(|t| t.child_value(2).get::<String>())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| string("Title"));
    button.set_tooltip_text((!tooltip.is_empty()).then_some(tooltip.as_str()));

    let mut props = props.borrow_mut();
    props.item_is_menu = dict_get(&all, "ItemIsMenu")
        .and_then(|v| v.get::<bool>())
        .unwrap_or(false);
    props.menu = dict_get(&all, "Menu")
        .and_then(|v| v.str().map(str::to_owned))
        .filter(|p| p != "/");
}

/// The pixmap closest to panel size from an `a(iiay)` list: width, height,
/// ARGB32 pixels in network byte order.
fn texture(pixmaps: &glib::Variant) -> Option<gdk::MemoryTexture> {
    let (width, height, bytes) = of_type(pixmaps.clone(), "a(iiay)")?
        .iter()
        .filter_map(|p| p.get::<(i32, i32, Vec<u8>)>())
        .filter(|(w, h, bytes)| pixmap_len(*w, *h) == Some(bytes.len()))
        .min_by_key(|(w, _, _)| pixmap_rank(*w))?;
    Some(gdk::MemoryTexture::new(
        width,
        height,
        gdk::MemoryFormat::A8r8g8b8,
        &glib::Bytes::from_owned(bytes),
        width as usize * 4,
    ))
}

/// Bytes in a `width` x `height` ARGB32 pixmap, or None for sizes no icon
/// has (up to 1024 px a side), so the maths can't overflow.
fn pixmap_len(width: i32, height: i32) -> Option<usize> {
    const MAX: i32 = 1024;
    ((1..=MAX).contains(&width) && (1..=MAX).contains(&height))
        .then(|| width as usize * height as usize * 4)
}

/// Prefer the smallest pixmap at least 32px wide (sharp at 2x scale), then
/// the largest smaller one.
fn pixmap_rank(width: i32) -> (bool, i32) {
    if width >= 32 {
        (false, width)
    } else {
        (true, -width)
    }
}

#[cfg(test)]
mod tests {
    use super::{pixmap_len, pixmap_rank};

    #[test]
    fn pixmap_sizes_are_bounded() {
        assert_eq!(pixmap_len(16, 16), Some(1024));
        assert_eq!(pixmap_len(0, 16), None);
        assert_eq!(pixmap_len(-4, 16), None);
        assert_eq!(pixmap_len(i32::MAX, i32::MAX), None);
    }

    #[test]
    fn prefers_smallest_pixmap_from_32px() {
        let mut widths = vec![16, 64, 32, 22];
        widths.sort_by_key(|w| pixmap_rank(*w));
        assert_eq!(widths, [32, 64, 22, 16]);
    }
}
