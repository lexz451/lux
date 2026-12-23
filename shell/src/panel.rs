//! What lux-shell puts on each screen: the background and the panel. What they
//! show and open is there once (`Services`), and every panel has buttons for it.

use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lux_shell::{PANEL_HEIGHT, toplevels};

use crate::command_center::{self, CommandCenter};
use crate::notifications::Notifications;
use crate::recording::Recording;
use crate::shared::Shared;
use crate::tray::Tray;
use crate::{background, clock, layout, menus};

pub struct Services {
    notifications: Rc<Notifications>,
    command_center: Rc<CommandCenter>,
    recording: Rc<Recording>,
    tray: Rc<Tray>,
    /// The names of the screens with a maximized or fullscreen window.
    covered: Rc<Shared<BTreeSet<String>>>,
}

impl Services {
    pub fn new(app: &adw::Application) -> Services {
        let notifications = Notifications::new();
        let covered = Shared::new(BTreeSet::new());
        let shown = Rc::clone(&covered);
        toplevels::watch_maximized(move |screens| shown.set(screens));
        Services {
            command_center: command_center::new(app, &notifications),
            notifications,
            recording: Recording::new(),
            tray: Tray::new(),
            covered,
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
    let background = background::window(app);
    background.set_monitor(Some(monitor));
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
    background.present();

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
    window.set_height_request(PANEL_HEIGHT);

    // The Apps button on the left; on the right the status icons, then
    // the date and time at the far end, as in macOS. The center stays empty.
    let clock = clock::button(&services.notifications, name);
    let status = services.command_center.button(name);
    let bar = gtk::CenterBox::new();
    bar.add_css_class("lux-bar");
    bar.set_start_widget(Some(&apps_button()));
    bar.set_end_widget(Some(&end(services, &status, &clock)));
    close_on_click(&bar, services, &clock, &status);
    window.set_child(Some(&bar));

    // Transparent over the background, solid while a window is maximized.
    let name = name.to_owned();
    services.covered.show_on(&window, move |window, covered| {
        if covered.contains(&name) {
            window.add_css_class("solid");
        } else {
            window.remove_css_class("solid");
        }
    });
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
    let button = gtk::Button::with_label("Apps");
    button.set_has_frame(false);
    button.set_margin_start(10);
    button.connect_clicked(|_| toggle_vicinae());
    button
}

fn toggle_vicinae() {
    match gio::Subprocess::newv(
        &["vicinae".as_ref(), "toggle".as_ref()],
        gio::SubprocessFlags::NONE,
    ) {
        // Reaped when it exits.
        Ok(process) => process.wait_async(None::<&gio::Cancellable>, |_| {}),
        Err(err) => eprintln!("lux-shell: vicinae toggle: {err}"),
    }
}

/// The right end: the recording, while there is one, tray icons from apps, the
/// keyboard layout, the system status button, which opens the command center,
/// then the clock, which opens the notifications.
fn end(services: &Services, status: &gtk::ToggleButton, clock: &gtk::ToggleButton) -> gtk::Box {
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    end.set_margin_end(10);
    end.append(&services.recording.button());
    end.append(&services.tray.area());
    end.append(&layout::button());
    end.append(status);
    end.append(clock);
    end
}
