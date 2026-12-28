//! lux-welcome: what a new user should know, at their first login. How shortcuts work,
//! how to open the launcher, and where the settings are.
//!
//! session/lux-session leaves a note for a user who never had a Lux session, and
//! lux-welcome.service starts this only where there is one. It goes once the window is
//! on the screen: if this fails before that, the next login tries again. "Welcome" in
//! the launcher opens it at any time.

mod accent;
mod keys;
mod network;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property;
use gtk::{gdk, gio, glib};
use lux_shell::{WELCOME_ID, ini, keyboard_config, settings_app, shortcuts, wayfire};

use crate::keys::Keyboard;

const LAUNCHER_PAGE: &str = "launcher";
const END_PAGE: &str = "end";
/// The launcher's window, by the name session/wayfire.ini knows it by too.
const LAUNCHER_WINDOW: &str = "vicinae-zone";

const CSS: &str = "
.key { background: alpha(currentColor, .1); border-radius: 9px; padding: 6px 12px;
  min-width: 14px; font-weight: bold; box-shadow: inset 0 -2px alpha(currentColor, .12); }
.large .key { font-size: 2rem; padding: 14px 24px; border-radius: 14px; }
";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(WELCOME_ID)
        .build();
    app.connect_startup(|_| {
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let css = gtk::CssProvider::new();
        css.load_from_string(&format!("{CSS}{}", accent::css()));
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => open(app),
    });
    app.run()
}

/// session/lux-session writes it.
fn note() -> PathBuf {
    lux_shell::state_file("first-start")
}

fn open(app: &adw::Application) {
    let view = adw::NavigationView::new();
    // Escape closes the window.
    view.set_pop_on_escape(false);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Welcome")
        .default_width(500)
        .default_height(580)
        .content(&view)
        .build();
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        gtk::ShortcutAction::parse_string("action(window.close)"),
    ));
    window.add_controller(keys);
    window.connect_map(|_| {
        if let Err(err) = std::fs::remove_file(note())
            && err.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("lux-welcome: {}: {err}", note().display());
        }
    });

    let keyboard_page = KeyboardPage::new(&window, &view);
    let launcher_page = LauncherPage::new(&window, &view);
    view.add(&keyboard_page.parts.page);
    view.add(&launcher_page.parts.page);
    view.add(&end_page(&window));

    let refresh = Rc::new(move || {
        let keyboard = Keyboard::now();
        let [launcher, next_window] = keyboard.shortcuts(&gdk::Display::default().unwrap());
        keyboard_page.show(keyboard, next_window);
        launcher_page.show(launcher);
    });
    refresh();
    // The switch on the first page, Settings, or the user's editor.
    let files = [keyboard_config::path(), shortcuts::path()];
    let monitors: Vec<_> = files
        .iter()
        .filter_map(|file| {
            let refresh = Rc::clone(&refresh);
            ini::watch(file, move || refresh())
        })
        .collect();
    // Kept, or they'd stop: for as long as the window.
    window.connect_destroy(move |_| {
        for monitor in &monitors {
            monitor.cancel();
        }
    });
    window.present();
}

/// The parts every page has: a heading, a text, and buttons at the bottom.
struct Page {
    page: adw::NavigationPage,
    heading: gtk::Label,
    text: gtk::Label,
    content: gtk::Box,
    /// Has the focus when the page opens.
    on: gtk::Button,
}

impl Page {
    fn new(tag: &str, buttons: &[&gtk::Button], on: gtk::Button) -> Page {
        let label = |class| {
            gtk::Label::builder()
                .css_classes([class])
                .wrap(true)
                .justify(gtk::Justification::Center)
                .build()
        };
        let heading = label("title-1");
        let text = label("body");
        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_margin_top(12);
        content.set_margin_bottom(24);
        content.set_margin_start(24);
        content.set_margin_end(24);
        content.append(&heading);
        content.append(&text);
        // On a small screen or with large text.
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp(&content))
            .build();

        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        bar.set_homogeneous(true);
        bar.set_margin_bottom(24);
        bar.set_margin_start(24);
        bar.set_margin_end(24);
        for button in buttons.iter().copied().chain([&on]) {
            button.add_css_class("pill");
            bar.append(button);
        }
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&scrolled));
        view.add_bottom_bar(&clamp(&bar));
        let page = adw::NavigationPage::with_tag(&view, "Welcome", tag);
        on.add_css_class("suggested-action");
        page.connect_shown(glib::clone!(
            #[weak]
            on,
            move |_| {
                on.grab_focus();
            }
        ));
        Page {
            page,
            heading,
            text,
            content,
            on,
        }
    }

    fn say(&self, heading: &str, text: &str) {
        self.heading.set_label(heading);
        self.text.set_label(text);
        // A screen reader starts with what has the focus: with it, it reads the page.
        let page = format!("{heading}. {text}");
        self.on.update_property(&[Property::Description(&page)]);
    }
}

/// Not wider than this in a large window, and up to there as wide as it is.
fn clamp(child: &gtk::Box) -> adw::Clamp {
    adw::Clamp::builder()
        .maximum_size(560)
        .tightening_threshold(560)
        .child(child)
        .build()
}

fn skip(window: &adw::ApplicationWindow) -> gtk::Button {
    let button = gtk::Button::with_label("Skip");
    button.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    button
}

fn next(view: &adw::NavigationView, page: &'static str) -> gtk::Button {
    let button = gtk::Button::with_label("Continue");
    button.connect_clicked(glib::clone!(
        #[weak]
        view,
        move |_| view.push_by_tag(page)
    ));
    button
}

/// Keys as they look on a keyboard, one word for a screen reader.
fn keycaps(names: &[String]) -> gtk::Box {
    let keys = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .accessible_role(gtk::AccessibleRole::Img)
        .build();
    keys.update_property(&[Property::Label(&keys::text(names))]);
    for name in names {
        let key = gtk::Label::new(Some(name));
        key.add_css_class("key");
        keys.append(&key);
    }
    keys
}

/// Which key that is: its name isn't written on it.
fn about_super(names: &[String]) -> &'static str {
    if names.iter().any(|name| name == "Super") {
        " Super is the key with the Windows logo."
    } else {
        ""
    }
}

struct KeyboardPage {
    parts: Page,
    list: gtk::ListBox,
    mac: adw::SwitchRow,
    /// While the file's value is put in the switch.
    loading: Rc<Cell<bool>>,
}

impl KeyboardPage {
    fn new(window: &adw::ApplicationWindow, view: &adw::NavigationView) -> KeyboardPage {
        let parts = Page::new("keyboard", &[&skip(window)], next(view, LAUNCHER_PAGE));
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_margin_top(12);
        parts.content.append(&list);

        let mac = adw::SwitchRow::builder().title("Mac Shortcuts").build();
        let loading = Rc::new(Cell::new(false));
        mac.connect_active_notify(glib::clone!(
            #[strong]
            loading,
            move |row| {
                // The page follows the file.
                if !loading.get()
                    && let Err(err) = keyboard_config::set_mac_shortcuts(row.is_active())
                {
                    eprintln!("lux-welcome: Mac shortcuts: {err}");
                }
            }
        ));
        let group = adw::PreferencesGroup::new();
        group.set_margin_top(12);
        group.add(&mac);
        parts.content.append(&group);
        KeyboardPage {
            parts,
            list,
            mac,
            loading,
        }
    }

    fn show(&self, keyboard: Keyboard, next_window: Option<Vec<String>>) {
        let list = keyboard.list(next_window);
        let copy = &list[0].1;
        if keyboard.mac {
            let text = if keyboard.apple {
                "The Cmd key copies, pastes and quits, in every app."
            } else {
                "The Alt key, next to the space bar, copies, pastes and quits in every app. \
                 Settings calls it Cmd."
            };
            self.parts.say("Shortcuts work as on a Mac", text);
        } else {
            let about = list.iter().map(|(_, keys)| about_super(keys)).max();
            let text = format!(
                "{} copies and pastes, as in Windows and Linux.{}",
                copy[0],
                about.unwrap_or_default()
            );
            self.parts.say("Shortcuts work as on a PC", &text);
        }

        self.list.remove_all();
        for (title, keys) in &list {
            let row = adw::ActionRow::builder().title(*title).build();
            // In place of the subtitle, which it has none of.
            let item = row.upcast_ref::<gtk::ListBoxRow>();
            item.reset_relation(gtk::AccessibleRelation::DescribedBy);
            item.update_property(&[Property::Description(&keys::text(keys))]);
            row.add_suffix(&keycaps(keys));
            self.list.append(&row);
        }

        let other = Keyboard {
            mac: !keyboard.mac,
            ..keyboard
        };
        let turn = if keyboard.mac { "off" } else { "on" };
        let copy = keys::text(&other.copy());
        self.mac
            .set_subtitle(&format!("Turn this {turn} to copy with {copy}"));
        self.loading.set(true);
        self.mac.set_active(keyboard.mac);
        self.loading.set(false);
    }
}

struct LauncherPage {
    parts: Page,
    /// The keys, large.
    keys: adw::Bin,
    /// Shows whether the user tried them.
    tried: gtk::Stack,
    shown: RefCell<Option<Vec<String>>>,
}

impl LauncherPage {
    fn new(window: &adw::ApplicationWindow, view: &adw::NavigationView) -> LauncherPage {
        let parts = Page::new(LAUNCHER_PAGE, &[&skip(window)], next(view, END_PAGE));
        let keys = adw::Bin::builder().vexpand(true).build();
        keys.add_css_class("large");
        parts.content.append(&keys);

        let ask = gtk::Label::builder()
            .label("Try it now. The same keys close it again.")
            .css_classes(["dimmed"])
            .wrap(true)
            .build();
        let words = gtk::Label::builder()
            .label("That’s it. It works everywhere, at any time.")
            .css_classes(["heading"])
            .wrap(true)
            .build();
        let done = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        done.set_halign(gtk::Align::Center);
        let check = gtk::Image::from_icon_name("object-select-symbolic");
        check.add_css_class("success");
        done.append(&check);
        done.append(&words);
        let tried = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .margin_bottom(24)
            .build();
        tried.add_named(&ask, Some("ask"));
        tried.add_named(&done, Some("done"));
        parts.content.append(&tried);

        glib::spawn_future_local(glib::clone!(
            #[weak]
            view,
            #[weak]
            tried,
            #[weak]
            words,
            async move {
                let watched = wayfire::watch_opened(|app_id| {
                    let here = view.visible_page().and_then(|page| page.tag());
                    if app_id == LAUNCHER_WINDOW && here.as_deref() == Some(LAUNCHER_PAGE) {
                        tried.set_visible_child_name("done");
                        words.announce(&words.label(), gtk::AccessibleAnnouncementPriority::Medium);
                    }
                });
                if let Err(err) = watched.await {
                    eprintln!("lux-welcome: whether the launcher opened: {err}");
                }
            }
        ));
        LauncherPage {
            parts,
            keys,
            tried,
            shown: RefCell::default(),
        }
    }

    fn show(&self, launcher: Option<Vec<String>>) {
        let Some(names) = &launcher else {
            // Turned off in Settings.
            self.parts.say(
                "Open anything",
                "Click Apps in the top bar, then type the name of an app or a file.",
            );
            self.keys.set_child(gtk::Widget::NONE);
            self.tried.set_visible(false);
            self.shown.replace(None);
            return;
        };
        let which = match names.len() {
            2 => "these two keys",
            _ => "these keys together",
        };
        self.parts.say(
            "Open anything",
            &format!(
                "Press {which}, then type the name of an app or a file.{}",
                about_super(names)
            ),
        );
        if self.shown.borrow().as_ref() != Some(names) {
            let keys = keycaps(names);
            keys.set_spacing(12);
            self.keys.set_child(Some(&keys));
            self.tried.set_visible(true);
            // Other keys, not tried yet.
            self.tried.set_visible_child_name("ask");
            self.shown.replace(launcher);
        }
    }
}

fn end_page(window: &adw::ApplicationWindow) -> adw::NavigationPage {
    let done = skip(window);
    done.set_label("Done");
    let parts = Page::new(END_PAGE, &[], done);
    let settings = settings_app::find().is_some();
    parts.say(
        "Ready to go",
        if settings {
            "Everything else is in Settings: in the dock, and in the menu at the right of the \
             top bar."
        } else {
            "Pick a color, and start."
        },
    );
    let link = |title: &str, page: &'static str| {
        let row = adw::ActionRow::builder()
            .title(title)
            .activatable(true)
            .build();
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        row.connect_activated(move |row| {
            let context = WidgetExt::display(row).app_launch_context();
            settings_app::open(page, context.upcast_ref::<gio::AppLaunchContext>());
        });
        row
    };
    let wifi = link("Connect to Wi-Fi", "wifi");
    wifi.set_subtitle("This computer is offline");
    let offline = adw::PreferencesGroup::builder()
        .visible(false)
        .margin_top(12)
        .build();
    offline.add(&wifi);
    parts.content.append(&offline);
    if settings {
        glib::spawn_future_local(glib::clone!(
            #[weak]
            offline,
            async move {
                let watched = network::watch(move |yes| offline.set_visible(yes));
                if let Err(err) = watched.await {
                    eprintln!("lux-welcome: network: {err}");
                }
            }
        ));
    }
    let group = adw::PreferencesGroup::builder().margin_top(12).build();
    group.add(&accent::row());
    if settings {
        group.add(&link("Wallpaper", "background"));
        group.add(&link("All Settings", ""));
    }
    parts.content.append(&group);
    let again = gtk::Label::builder()
        .label("To see this again, search for “Welcome”.")
        .css_classes(["dimmed"])
        .wrap(true)
        .vexpand(true)
        .valign(gtk::Align::End)
        .build();
    parts.content.append(&again);
    parts.page
}
