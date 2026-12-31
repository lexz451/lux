//! One tray icon: a StatusNotifierItem shown as a button on every panel.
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
use crate::shared::Shared;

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
    proxy: gio::DBusProxy,
    bus: String,
    look: Rc<Shared<Look>>,
    props: RefCell<Props>,
    /// One on each panel.
    buttons: RefCell<Vec<glib::WeakRef<gtk::Button>>>,
}

/// How its buttons look.
#[derive(Clone, Default, PartialEq)]
struct Look {
    visible: bool,
    icon: Option<Icon>,
    tooltip: String,
}

#[derive(Clone, PartialEq)]
enum Icon {
    Name(String),
    Texture(gdk::Texture),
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
    let item = Rc::new(Item {
        proxy: proxy.clone(),
        bus,
        look: Shared::new(Look::default()),
        props: RefCell::default(),
        buttons: RefCell::default(),
    });
    item.update().await;

    let weak = Rc::downgrade(&item);
    proxy.connect_local("g-signal", false, move |args| {
        let signal = args[2].get::<String>().unwrap_or_default();
        if UPDATE_SIGNALS.contains(&signal.as_str())
            && let Some(item) = weak.upgrade()
        {
            glib::spawn_future_local(async move { item.update().await });
        }
        None
    });
    Ok(item)
}

/// Where a menu of this icon belongs, on all screens together: at its left edge, right
/// under the panel.
fn below(button: &gtk::Widget) -> (i32, i32) {
    let place = || {
        let window = button.root().and_downcast::<gtk::Window>()?;
        let monitor =
            gtk::prelude::WidgetExt::display(&window).monitor_at_surface(&window.surface()?)?;
        let left = button.compute_bounds(&window)?.x() as i32;
        let area = monitor.geometry();
        let left = left.clamp(0, area.width() - 1);
        Some((area.x() + left, area.y() + window.height()))
    };
    place().unwrap_or_default()
}

/// Close the icons behind the arrow: the app's window or menu needs the keyboard (area.rs).
fn fold(button: &gtk::Widget) {
    if let Some(folded) = button.ancestor(gtk::Popover::static_type()) {
        folded.downcast::<gtk::Popover>().unwrap().popdown();
    }
}

impl Item {
    /// A button for one more panel.
    pub fn button(self: &Rc<Self>) -> gtk::Button {
        let image = gtk::Image::new();
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.set_child(Some(&image));
        self.look.show_on(&button, move |button, look| {
            button.set_visible(look.visible);
            match &look.icon {
                Some(Icon::Name(name)) => image.set_icon_name(Some(name)),
                Some(Icon::Texture(texture)) => image.set_paintable(Some(texture)),
                None => {}
            }
            button.set_tooltip_text((!look.tooltip.is_empty()).then_some(&look.tooltip));
        });

        let popover = gtk::PopoverMenu::from_model(None::<&gio::MenuModel>);
        popover.set_has_arrow(false);
        popover.set_parent(&button);
        menus::watch(&popover);
        // Parented by hand, so it doesn't go with the button by itself.
        let menu = popover.clone();
        button.connect_destroy(move |_| menu.unparent());

        // Left click.
        button.connect_clicked(glib::clone!(
            #[strong(rename_to = this)]
            self,
            #[weak]
            popover,
            move |button| {
                let (is_menu, has_menu) = {
                    let props = this.props.borrow();
                    (props.item_is_menu, props.menu.is_some())
                };
                if is_menu && has_menu {
                    this.show_menu(&popover);
                } else {
                    call(
                        &this.proxy,
                        "Activate",
                        below(button.upcast_ref()).to_variant(),
                    );
                    fold(button.upcast_ref());
                }
            }
        ));

        // Right and middle click.
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.connect_released(glib::clone!(
            #[strong(rename_to = this)]
            self,
            #[weak]
            popover,
            move |gesture, _, _, _| {
                let Some(button) = gesture.widget() else {
                    return;
                };
                match gesture.current_button() {
                    gdk::BUTTON_SECONDARY => {
                        if this.props.borrow().menu.is_some() {
                            this.show_menu(&popover);
                        } else {
                            // The app opens a menu of its own there.
                            call(&this.proxy, "ContextMenu", below(&button).to_variant());
                            fold(&button);
                        }
                    }
                    gdk::BUTTON_MIDDLE => {
                        let place = below(&button).to_variant();
                        call(&this.proxy, "SecondaryActivate", place);
                    }
                    _ => {}
                }
            }
        ));
        button.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        let proxy = self.proxy.clone();
        scroll.connect_scroll(move |_, _, dy| {
            // The protocol counts up as positive.
            let delta = -dy.round() as i32;
            if delta != 0 {
                call(&proxy, "Scroll", (delta, "vertical").to_variant());
            }
            glib::Propagation::Stop
        });
        button.add_controller(scroll);

        let mut buttons = self.buttons.borrow_mut();
        buttons.retain(|button| button.upgrade().is_some());
        buttons.push(button.downgrade());
        button
    }

    /// Take its buttons off the panels.
    pub fn remove(&self) {
        for button in self.buttons.take().iter().filter_map(|b| b.upgrade()) {
            if let Some(area) = button.parent().and_downcast::<gtk::Box>() {
                area.remove(&button);
            }
        }
    }

    fn show_menu(&self, popover: &gtk::PopoverMenu) {
        let Some(path) = self.props.borrow().menu.clone() else {
            return;
        };
        let (bus, popover) = (self.bus.clone(), popover.clone());
        glib::spawn_future_local(async move {
            match menu::load(&bus, &path).await {
                Ok((model, actions)) => {
                    // None: the screen or the item went meanwhile.
                    let Some(button) = popover.parent() else {
                        return;
                    };
                    button.insert_action_group("tray", Some(&actions));
                    popover.set_menu_model(Some(&model));
                    popover.popup();
                }
                Err(err) => eprintln!("lux-shell: tray: menu: {}", err.message()),
            }
        });
    }

    /// Read the item's properties and show them.
    async fn update(&self) {
        let reply = self
            .proxy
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

        // NeedsAttention shows the attention icon, when there is one.
        let status = string("Status");
        let attention = status == "NeedsAttention";
        let (name_key, pixmap_key) = if attention && !string("AttentionIconName").is_empty() {
            ("AttentionIconName", "AttentionIconPixmap")
        } else {
            ("IconName", "IconPixmap")
        };
        add_theme_path(&string("IconThemePath"));
        let icon_name = string(name_key);
        let pixmap = dict_get(&all, pixmap_key).and_then(|p| texture(&p));
        let icon = match (icon_name.is_empty(), pixmap) {
            (false, _) => Icon::Name(icon_name),
            (true, Some(texture)) => Icon::Texture(texture.upcast()),
            (true, None) => Icon::Name("application-x-executable-symbolic".into()),
        };

        // ToolTip: (s icon name, a(iiay) icon pixmaps, s title, s description).
        let tooltip = dict_get(&all, "ToolTip")
            .and_then(|t| of_type(t, "(sa(iiay)ss)"))
            .and_then(|t| t.child_value(2).get::<String>())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| string("Title"));

        self.props.replace(Props {
            item_is_menu: dict_get(&all, "ItemIsMenu")
                .and_then(|v| v.get::<bool>())
                .unwrap_or(false),
            menu: dict_get(&all, "Menu")
                .and_then(|v| v.str().map(str::to_owned))
                .filter(|p| p != "/"),
        });
        self.look.set(Look {
            visible: status != "Passive",
            icon: Some(icon),
            tooltip,
        });
    }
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

fn add_theme_path(path: &str) {
    let Some(display) = gdk::Display::default().filter(|_| !path.is_empty()) else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    let known = theme.search_path();
    if !known.iter().any(|known| known.to_str() == Some(path)) {
        theme.add_search_path(path);
    }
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
