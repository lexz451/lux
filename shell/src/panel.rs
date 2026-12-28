//! What lux-shell puts on each screen: the background and the panel. What they
//! show and open is there once (`Services`), and every panel has buttons for it.

use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lux_shell::notch::panel_height;
use lux_shell::weather::{self, Weather};
use lux_shell::{ini, panel_config, toplevels, wayfire};

use crate::command_center::{self, CommandCenter};
use crate::notifications::Notifications;
use crate::recording::Recording;
use crate::shared::Shared;
use crate::sharing::Sharing;
use crate::tray::Tray;
use crate::{background, clock, layout, legible, menus};

pub struct Services {
    notifications: Rc<Notifications>,
    command_center: Rc<CommandCenter>,
    recording: Rc<Recording>,
    sharing: Rc<Sharing>,
    tray: Rc<Tray>,
    weather: Rc<Shared<Weather>>,
    /// The names of the screens with a maximized or fullscreen window.
    pub covered: Rc<Shared<BTreeSet<String>>>,
    /// The names of the screens with a window under the panel.
    pub under: Rc<Shared<BTreeSet<String>>>,
    pub high_contrast: Rc<Shared<bool>>,
}

impl Services {
    pub fn new(app: &adw::Application) -> Services {
        let notifications = Notifications::new();
        let covered = Shared::new(BTreeSet::new());
        let shown = Rc::clone(&covered);
        toplevels::watch_maximized(move |screens| shown.set(screens));
        let under = Shared::new(BTreeSet::new());
        let shown = Rc::clone(&under);
        glib::spawn_future_local(async move {
            let result = wayfire::watch_views(|views| shown.set(legible::under_panel(views))).await;
            if let Err(err) = result {
                eprintln!("lux-shell: window positions: {err}");
            }
            shown.set(BTreeSet::new());
        });
        let style = adw::StyleManager::default();
        let high_contrast = Shared::new(style.is_high_contrast());
        let follow = Rc::clone(&high_contrast);
        style.connect_high_contrast_notify(move |style| follow.set(style.is_high_contrast()));
        let recording = Recording::new();
        Services {
            command_center: command_center::new(app, &notifications),
            notifications,
            sharing: Sharing::new(&recording),
            recording,
            tray: Tray::new(),
            weather: weather::follow(),
            covered,
            under,
            high_contrast,
        }
    }

    fn close_panes(&self) {
        self.notifications.close_pane();
        self.command_center.close();
    }
}

/// The windows on one screen.
#[derive(Clone)]
pub struct Screen {
    background: gtk::ApplicationWindow,
    panel: gtk::ApplicationWindow,
}

impl Screen {
    pub fn close(&self) {
        self.panel.destroy();
        self.background.destroy();
    }
}

/// Put the background and the panel on a screen; `name` is its connector.
pub fn open(
    app: &adw::Application,
    monitor: &gdk::Monitor,
    name: &str,
    services: &Rc<Services>,
) -> Screen {
    let background = background::window(app, monitor);
    // The panes and menus of another screen; those of this one cover it, or
    // take the click.
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.connect_pressed(glib::clone!(
        #[weak]
        background,
        #[strong]
        services,
        move |_, _, _, _| {
            menus::close_others(&background);
            services.close_panes();
        }
    ));
    background.add_controller(click);

    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_monitor(Some(monitor));
    window.set_namespace(Some("lux-panel"));
    window.add_css_class("lux-panel");
    window.set_layer(Layer::Top);
    for edge in [Edge::Top, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    // Reserve the panel's space so maximized windows don't cover it.
    window.auto_exclusive_zone_enable();
    window.set_height_request(panel_height(monitor));
    // Another resolution or scale, with a notch, or the user wants it matched.
    let weak = window.downgrade();
    let set_height = move |monitor: &gdk::Monitor| {
        if let Some(window) = weak.upgrade() {
            let height = panel_height(monitor);
            window.set_height_request(height);
            // Without this it only grows: an open window keeps its size.
            window.set_default_size(-1, height);
        }
    };
    monitor.connect_geometry_notify(set_height.clone());
    let watched = monitor.clone();
    let watch = ini::watch(&panel_config::path(), move || set_height(&watched));
    // As long as the panel is there.
    window.connect_destroy(move |_| {
        let _ = &watch;
    });

    // The Apps button on the left; on the right the status icons, then
    // the date and time at the far end, as in macOS. The center stays empty.
    let clock = clock::button(&services.notifications, name);
    let status = services.command_center.button(name);
    let bar = gtk::CenterBox::new();
    bar.add_css_class("lux-bar");
    let (start, end) = (apps_button(), end(services, &status, &clock));
    bar.set_start_widget(Some(&start));
    bar.set_end_widget(Some(&end));
    close_on_click(&bar, services, &clock, &status);
    window.set_child(Some(&bar));

    let ends = [start.upcast_ref(), end.upcast_ref()];
    legible::follow(&window, monitor, name, ends, services);
    window.present();
    Screen {
        background,
        panel: window,
    }
}

/// A click on the rest of the panel closes the open pane, as one anywhere
/// else does: the panes' windows don't cover the panels. So does one on
/// another screen's panel, and it closes the menus there.
fn close_on_click(
    bar: &gtk::CenterBox,
    services: &Rc<Services>,
    clock: &gtk::ToggleButton,
    status: &gtk::ToggleButton,
) {
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(glib::clone!(
        #[weak]
        bar,
        #[strong]
        services,
        #[weak]
        clock,
        #[weak]
        status,
        move |_, _, x, y| {
            if let Some(window) = bar.root() {
                menus::close_others(&window);
            }
            let clicked = bar.pick(x, y, gtk::PickFlags::DEFAULT);
            let on = |button: &gtk::ToggleButton| {
                clicked
                    .as_ref()
                    .is_some_and(|widget| widget == button || widget.is_ancestor(button))
            };
            if !on(&clock) {
                services.notifications.close_pane();
            }
            if !on(&status) {
                services.command_center.close();
            }
        }
    ));
    bar.add_controller(click);
}

/// Opens and closes Vicinae, the launcher, like Super+Space does
/// (session/wayfire.ini).
fn apps_button() -> gtk::Button {
    static ICON: &[u8] = include_bytes!("../assets/apps-symbolic.svg");
    let icon = gtk::Svg::from_bytes(&glib::Bytes::from_static(ICON));
    let button = gtk::Button::new();
    button.set_child(Some(&gtk::Image::from_paintable(Some(&icon))));
    button.set_has_frame(false);
    button.add_css_class("lux-apps");
    button.set_tooltip_text(Some("Apps"));
    button.update_property(&[gtk::accessible::Property::Label("Apps")]);
    button.connect_clicked(|_| vicinae("toggle"));
    button
}

/// Tell the launcher to `toggle` or `close` its window.
pub fn vicinae(command: &str) {
    match gio::Subprocess::newv(
        &["vicinae".as_ref(), command.as_ref()],
        gio::SubprocessFlags::NONE,
    ) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: vicinae {command}: {err}"),
    }
}

/// The right end: who captures the screen and the recording, while there are
/// any, tray icons from apps, the keyboard layout, the system status button,
/// which opens the command center, the weather, which opens its app, then the clock,
/// which opens the notifications.
fn end(services: &Services, status: &gtk::ToggleButton, clock: &gtk::ToggleButton) -> gtk::Box {
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.append(&services.sharing.button());
    end.append(&services.recording.button());
    end.append(&services.tray.area());
    end.append(&layout::button());
    end.append(status);
    end.append(&clock::weather_button(&services.weather));
    end.append(clock);
    end
}
