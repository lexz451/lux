//! The dock's context menu: the app's windows and actions, pinning, and the
//! dock's settings.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::apps;
use crate::config::{Config, Hide, SIZES};
use crate::item::Item;
use crate::trash;
use crate::view::Dock;

/// The action group's name on the widget the menu opens from.
pub const GROUP: &str = "dock";
const TITLE_LENGTH: usize = 40;

/// The menu for an item, or for the dock itself.
pub fn build(dock: &Rc<Dock>, item: Option<&Rc<Item>>) -> (gio::Menu, gio::SimpleActionGroup) {
    let menu = gio::Menu::new();
    let actions = gio::SimpleActionGroup::new();
    match item {
        Some(item) => {
            match item.is_trash() {
                true => add_trash(item, &menu, &actions),
                false => add_item(dock, item, &menu, &actions),
            }
            let settings = gio::Menu::new();
            add_settings(dock, &settings, &actions);
            let section = gio::Menu::new();
            section.append_submenu(Some("Dock"), &settings);
            menu.append_section(None, &section);
        }
        None => add_settings(dock, &menu, &actions),
    }
    (menu, actions)
}

fn add_item(dock: &Rc<Dock>, item: &Rc<Item>, menu: &gio::Menu, actions: &gio::SimpleActionGroup) {
    let windows = item.windows.borrow();
    if !windows.is_empty() {
        let section = gio::Menu::new();
        for window in windows.iter() {
            let title = if window.title.is_empty() {
                &item.name
            } else {
                &window.title
            };
            let entry = gio::MenuItem::new(Some(&label(title)), None);
            entry.set_action_and_target_value(Some("dock.window"), Some(&window.id().to_variant()));
            section.append_item(&entry);
        }
        menu.append_section(None, &section);
    }
    on(actions, "window", Some(glib::VariantTy::UINT32), {
        let (dock, item) = (dock.clone(), item.clone());
        move |id| {
            let id = id.and_then(|id| id.get::<u32>());
            let window = item
                .windows
                .borrow()
                .iter()
                .find(|w| Some(w.id()) == id)
                .cloned();
            if let Some(window) = window {
                dock.model.focus(&window);
            }
        }
    });

    let section = gio::Menu::new();
    if let Some(app) = &item.app {
        if apps::new_window_action(app).is_none() {
            section.append(Some("New Window"), Some("dock.new-window"));
        }
        for action in app.list_actions() {
            let entry = gio::MenuItem::new(Some(&label(&app.action_name(&action))), None);
            entry.set_action_and_target_value(Some("dock.app-action"), Some(&action.to_variant()));
            section.append_item(&entry);
        }
        on(actions, "new-window", None, {
            let (dock, item) = (dock.clone(), item.clone());
            move |_| dock.new_window(&item)
        });
        on(actions, "app-action", Some(glib::VariantTy::STRING), {
            let app = app.clone();
            move |action| {
                if let Some(action) = action.and_then(|action| action.str()) {
                    apps::launch_action(&app, action);
                }
            }
        });
    }
    menu.append_section(None, &section);

    let section = gio::Menu::new();
    if item.app.is_some() {
        let pinned = dock.model.is_pinned(&item.id);
        let text = if pinned {
            "Unpin from Dock"
        } else {
            "Pin to Dock"
        };
        section.append(Some(text), Some("dock.pin"));
        on(actions, "pin", None, {
            let (dock, id) = (dock.clone(), item.id.clone());
            move |_| dock.model.set_pinned(&id, !pinned)
        });
    }
    if !windows.is_empty() {
        let text = if windows.len() == 1 {
            "Close Window"
        } else {
            "Close All Windows"
        };
        section.append(Some(text), Some("dock.close"));
        on(actions, "close", None, {
            let (dock, item) = (dock.clone(), item.clone());
            move |_| dock.model.close_windows(&item)
        });
    }
    menu.append_section(None, &section);
}

fn add_trash(item: &Item, menu: &gio::Menu, actions: &gio::SimpleActionGroup) {
    let section = gio::Menu::new();
    section.append(Some("Open"), Some("dock.open-trash"));
    on(actions, "open-trash", None, |_| {
        trash::open(apps::context().as_ref())
    });
    menu.append_section(None, &section);
    let section = gio::Menu::new();
    section.append(Some("Empty Trash…"), Some("dock.empty-trash"));
    // Without its action the entry is there, but can't be chosen.
    if item.full.get() {
        on(actions, "empty-trash", None, |_| trash::empty());
    }
    menu.append_section(None, &section);
}

fn add_settings(dock: &Rc<Dock>, menu: &gio::Menu, actions: &gio::SimpleActionGroup) {
    let config = dock.model.config.borrow().clone();

    let hide = gio::Menu::new();
    for (text, value) in [
        ("Always Show", Hide::Never),
        ("Make Way for Windows", Hide::Dodge),
        ("Always Hide", Hide::Always),
    ] {
        choice(&hide, text, "dock.hide", &value.name().to_variant());
    }
    menu.append_section(None, &hide);
    choose(actions, "hide", &config.hide.name().to_variant(), {
        let dock = dock.clone();
        move |value| {
            if let Some(hide) = value.str().and_then(Hide::parse) {
                dock.model.configure(|config| config.hide = hide);
            }
        }
    });

    let sizes = gio::Menu::new();
    for (text, size) in SIZES {
        choice(&sizes, text, "dock.size", &size.to_variant());
    }
    menu.append_section(Some("Icon Size"), &sizes);
    choose(actions, "size", &config.icon_size.to_variant(), {
        let dock = dock.clone();
        move |value| {
            if let Some(size) = value.get::<i32>() {
                dock.model.configure(|config| config.icon_size = size);
            }
        }
    });

    let section = gio::Menu::new();
    switch(
        dock,
        &section,
        actions,
        ("Magnification", "magnify", config.magnify),
        |config| config.magnify = !config.magnify,
    );
    switch(
        dock,
        &section,
        actions,
        ("Window Previews", "previews", config.previews),
        |config| config.previews = !config.previews,
    );
    switch(
        dock,
        &section,
        actions,
        ("Trash", "trash", config.trash),
        |config| config.trash = !config.trash,
    );
    menu.append_section(None, &section);
}

/// An entry with a check mark: its text, its action, and whether it's on.
fn switch(
    dock: &Rc<Dock>,
    menu: &gio::Menu,
    actions: &gio::SimpleActionGroup,
    (text, name, on): (&str, &str, bool),
    change: fn(&mut Config),
) {
    menu.append(Some(text), Some(&format!("{GROUP}.{name}")));
    let action = gio::SimpleAction::new_stateful(name, None, &on.to_variant());
    let dock = dock.clone();
    action.connect_activate(move |_, _| dock.model.configure(change));
    actions.add_action(&action);
}

fn on(
    actions: &gio::SimpleActionGroup,
    name: &str,
    parameter: Option<&glib::VariantTy>,
    run: impl Fn(Option<&glib::Variant>) + 'static,
) {
    let action = gio::SimpleAction::new(name, parameter);
    action.connect_activate(move |_, parameter| run(parameter));
    actions.add_action(&action);
}

fn choice(menu: &gio::Menu, text: &str, action: &str, value: &glib::Variant) {
    let entry = gio::MenuItem::new(Some(text), None);
    entry.set_action_and_target_value(Some(action), Some(value));
    menu.append_item(&entry);
}

/// An action whose menu entries show as a set of radio buttons.
fn choose(
    actions: &gio::SimpleActionGroup,
    name: &str,
    state: &glib::Variant,
    run: impl Fn(&glib::Variant) + 'static,
) {
    let action = gio::SimpleAction::new_stateful(name, Some(state.type_()), state);
    action.connect_activate(move |action, value| {
        if let Some(value) = value {
            action.set_state(value);
            run(value);
        }
    });
    actions.add_action(&action);
}

/// Text for a menu entry: cut to a length, and with `_` kept as it is (menus
/// read it as a mnemonic).
fn label(text: &str) -> String {
    let mut out: String = text.chars().take(TITLE_LENGTH).collect();
    if text.chars().count() > TITLE_LENGTH {
        out.push('…');
    }
    out.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_cut_and_escaped() {
        assert_eq!(label("my_file"), "my__file");
        assert_eq!(label(&"é".repeat(41)), format!("{}…", "é".repeat(40)));
    }
}
