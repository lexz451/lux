//! What lux-shell puts on each screen: the background and the panel. What they
//! show and open is there once (`Services`), and every panel has buttons for it.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lux_shell::notch::panel_height;
use lux_shell::side_pane::{Change, SidePane};
use lux_shell::{ini, locked, monitors, panel_config, wayfire};

use crate::agents_pane::AgentsPane;
use crate::command_center::{self, CommandCenter};
use crate::corner::CornerButton;
use crate::media::Media;
use crate::media::item::MusicItem;
use crate::media::pane::MusicPane;
use crate::notifications::Notifications;
use crate::recording::Recording;
use crate::shared::Shared;
use crate::sharing::Sharing;
use crate::style::asset_icon;
use crate::tray::Tray;
use crate::weather_pane::WeatherPane;
use crate::{background, clock, fit, layout, legible, menus, remote};

/// What `lux-shell` can be told to open or close, by the shortcuts for them
/// (session/wayfire.ini).
pub const PANES: [&str; 2] = ["command-center", "notifications"];
/// The app's action for them.
const PANE_ACTION: &str = "toggle-pane";

/// `lux-shell command-center` and the like, a process of its own.
pub fn tell(word: &str) -> glib::ExitCode {
    // Wayfire keeps the key from the lock screen; this is for one that was pressed just before.
    if locked() {
        return glib::ExitCode::SUCCESS;
    }
    match remote::activate(PANE_ACTION, word) {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lux-shell: {word}: no answer from the panel: {err}");
            glib::ExitCode::FAILURE
        }
    }
}

pub struct Services {
    notifications: Rc<Notifications>,
    command_center: Rc<CommandCenter>,
    recording: Rc<Recording>,
    sharing: Rc<Sharing>,
    tray: Rc<Tray>,
    pub agents: Rc<AgentsPane>,
    weather: Rc<WeatherPane>,
    pub media: Rc<Media>,
    music: MusicPane,
    /// The names of the screens with a window under the panel.
    pub under: Rc<Shared<BTreeSet<String>>>,
    pub high_contrast: Rc<Shared<bool>>,
}

impl Services {
    pub fn new(app: &adw::Application) -> Services {
        let notifications = Notifications::new();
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
        let media = Media::new(app);
        let services = Services {
            command_center: command_center::new(app, &notifications, &media),
            notifications,
            sharing: Sharing::new(&recording),
            recording,
            tray: Tray::new(),
            agents: AgentsPane::new(app),
            weather: WeatherPane::new(app),
            music: MusicPane::new(app, &media),
            media,
            under,
            high_contrast,
        };
        services.one_pane_at_a_time();
        services
    }

    /// Add the app's action for `PANES`.
    pub fn install(self: &Rc<Self>, app: &adw::Application) {
        let action = gio::SimpleAction::new(PANE_ACTION, Some(glib::VariantTy::STRING));
        let this = Rc::clone(self);
        action.connect_activate(move |_, word| {
            if let Some(word) = word.and_then(|word| word.str()) {
                this.toggle_pane(word);
            }
        });
        app.add_action(&action);
    }

    /// Open a pane on the screen in use, or close it, wherever it is.
    fn toggle_pane(&self, word: &str) {
        let screen = wayfire::focused_output().unwrap_or_else(|err| {
            eprintln!("lux-shell: the screen in use: {err}");
            let first = monitors::every().into_iter().next();
            let name = first.and_then(|monitor| monitor.connector());
            name.unwrap_or_default().into()
        });
        menus::close();
        match word {
            "command-center" => self.command_center.pane.toggle(&screen),
            "notifications" if self.notifications.pane.get().is_empty() => {
                self.notifications.toggle_pane(&screen);
            }
            "notifications" => self.notifications.close_pane(),
            _ => {}
        }
    }

    /// The notifications' is a program of its own, which knows nothing of the others.
    fn one_pane_at_a_time(&self) {
        for pane in [
            &self.command_center.pane,
            &self.weather.pane,
            &self.agents.pane,
            &self.music.pane,
        ] {
            let notifications = Rc::clone(&self.notifications);
            pane.connect_changed(move |change| {
                if change == Change::Opened {
                    notifications.close_pane();
                }
            });
        }
        let was_on = Cell::new(false);
        let notifications = Rc::downgrade(&self.notifications);
        self.notifications.connect_changed(move || {
            let pane = notifications.upgrade().map(|n| n.pane.get());
            let on = pane.is_some_and(|screen| !screen.is_empty());
            if on && !was_on.replace(on) {
                SidePane::close_open();
            }
            was_on.set(on);
        });
    }

    fn close_panes(&self) {
        self.notifications.close_pane();
        SidePane::close_open();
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

    // The Apps button on the left, the agents' face, which is always as wide, then what's
    // playing: nothing else is there that it could move. On the right the date and time at the far end, as in macOS. The
    // center stays empty: a notch may be there.
    let clock = clock::button(&services.notifications, name);
    let status = services.command_center.button(name);
    let weather = services.weather.button(name);
    let bar = gtk::CenterBox::new();
    bar.add_css_class("lux-bar");
    let start = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    start.append(&apps_button());
    let agents = services.agents.button(name);
    start.append(&agents);
    let music = MusicItem::new(&services.media, &services.music, name);
    start.append(&music.button);
    let tray = services.tray.area();
    let end = end(services, &tray.root, &weather, &status, &clock);
    bar.set_start_widget(Some(&start));
    bar.set_end_widget(Some(&end));
    let sides = vec![
        (status, Rc::clone(&services.command_center.pane)),
        (weather, Rc::clone(&services.weather.pane)),
        (agents, Rc::clone(&services.agents.pane)),
        (music.button.clone(), Rc::clone(&services.music.pane)),
    ];
    close_on_click(&bar, services, &clock, sides);
    window.set_child(Some(&bar));

    fit::follow(&window, monitor, (&start, &end), music, tray);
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
    sides: Vec<(gtk::ToggleButton, Rc<SidePane>)>,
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
            for (button, pane) in &sides {
                if !on(button) {
                    pane.close();
                }
            }
        }
    ));
    bar.add_controller(click);
}

/// Opens and closes Vicinae, the launcher, like Super+Space does
/// (session/wayfire.ini).
fn apps_button() -> CornerButton {
    static ICON: &[u8] = include_bytes!("../assets/apps-symbolic.svg");
    let button = CornerButton::default();
    button.set_child(Some(&asset_icon(ICON)));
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
/// any, tray icons from apps, the keyboard layout, the weather, the system status button, which opens the command center, then the clock, which
/// opens the notifications. The last two are always there, so nothing that comes or
/// goes moves them.
fn end(
    services: &Services,
    tray: &gtk::Box,
    weather: &gtk::ToggleButton,
    status: &gtk::ToggleButton,
    clock: &gtk::ToggleButton,
) -> gtk::Box {
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.append(&services.sharing.button());
    end.append(&services.recording.button());
    end.append(tray);
    end.append(&layout::button());
    end.append(weather);
    end.append(status);
    end.append(clock);
    end
}
