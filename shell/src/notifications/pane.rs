//! The pane under the date: the notifications by app, a button that clears
//! them, and a calendar with the weather of the days ahead and the events of the
//! chosen one. Each is a surface by itself, with the desktop between
//! them. The banners (`banners.rs`) are the same list in the same window
//! (`window.rs`): one that shows as the pane opens is its top card.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gio_unix::DesktopAppInfo;
use gtk::prelude::*;
use gtk::{gdk, glib};
use lux_shell::shift::Shift;
use lux_shell::surface::{GAP, PADDING, REVEAL};

use crate::calendar::Calendar;
use crate::card::{self, Act, Card, Place};
use crate::center::Center;
use crate::edges::Edges;
use crate::events::Events;
use crate::forecast;
use crate::notification::{Notification, ago};
use crate::reply::Field;
use crate::rows::{Key, Motion, Row, Rows};
use crate::server::Reason;
use crate::store::Group;
use crate::window::{Change, State, Window};

/// Under the last banner, for its shadow.
const SHADOW: i32 = 18;
/// The least room for the notifications. On a screen too low for that and the
/// calendar, the calendar scrolls with them.
const LEAST: i32 = 160;
/// And for events under the calendar: an open one.
const LEAST_EVENTS: i32 = 160;

pub struct Pane {
    pub window: Rc<Window>,
    pub rows: Rc<Rows>,
    /// Banners to show when the pane is gone from the window.
    pub waiting: RefCell<Vec<u32>>,
    pub center: Weak<Center>,
    scroll: gtk::ScrolledWindow,
    edges: Edges,
    /// What scrolls: the rows, and on a low screen the calendar.
    scrolled: gtk::Box,
    /// What the pane has below the rows.
    below: Shift,
    bottom: gtk::Box,
    clear: gtk::Button,
    calendar: Rc<Calendar>,
    events: Rc<Events>,
    /// Groups that show all their notifications.
    expanded: RefCell<HashSet<String>>,
    /// The notifications there were at the last change of the list.
    known: RefCell<HashMap<u32, Notification>>,
    refresh_waits: Cell<bool>,
    /// Runs while it's open (`keep_times`).
    times: RefCell<Option<glib::SourceId>>,
}

impl Pane {
    pub fn new(app: &adw::Application, center: &Rc<Center>) -> Rc<Pane> {
        let clear = button("Clear All");
        clear.add_css_class("lux-surface");
        clear.set_halign(gtk::Align::End);
        clear.set_margin_end(GAP);
        clear.set_margin_top(GAP);

        let calendar = Calendar::new();
        let month = &calendar.root;
        month.add_css_class("lux-surface");
        month.set_margin_start(GAP);
        month.set_margin_end(GAP);
        month.set_margin_top(GAP);
        month.set_margin_bottom(PADDING);
        let weak = Rc::downgrade(center);
        let open = move |app: &DesktopAppInfo| {
            if let Some(center) = weak.upgrade() {
                center.open_app(app);
                center.pane().close();
            }
        };
        let forecast = forecast::tile(open.clone());
        month.append(&forecast);
        let events = Events::new(&calendar, open);
        month.append(&events.root);

        let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bottom.append(&clear);
        bottom.append(month);
        let below = Shift::new(&bottom);
        below.set_visible(false);

        let scrolled = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        scroll.set_vexpand(true);
        // Not a stop of its own for Tab when nothing in it is.
        scroll.set_focusable(false);
        scroll.set_child(Some(&scrolled));

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let edges = Edges::new(&scroll);
        content.append(&edges);
        content.append(&below);

        let this = Rc::new_cyclic(|weak: &Weak<Pane>| {
            let weak = weak.clone();
            let rows = Rows::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.window.hide_banners();
                    // The pointer can't leave a window that's gone.
                    this.hold(false);
                }
            });
            rows.list.set_margin_bottom(SHADOW);
            scrolled.append(&rows.list);
            Pane {
                window: Window::new(app, &content),
                rows,
                waiting: RefCell::default(),
                center: Rc::downgrade(center),
                scroll,
                edges,
                scrolled,
                below,
                bottom,
                clear,
                calendar,
                events,
                expanded: RefCell::default(),
                known: RefCell::default(),
                refresh_waits: Cell::new(false),
                times: RefCell::default(),
            }
        });
        let weak = Rc::downgrade(&this);
        this.window.connect_changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.changed(change);
            }
        });
        let weak = Rc::downgrade(center);
        this.clear.connect_clicked(move |_| {
            if let Some(center) = weak.upgrade() {
                for id in center.ids() {
                    center.close(id, Reason::Dismissed);
                }
            }
        });
        for part in [&forecast, &this.events.root] {
            let weak = Rc::downgrade(&this);
            part.connect_visible_notify(move |_| {
                if let Some(this) = weak.upgrade().filter(|this| this.is_open()) {
                    this.place_calendar();
                }
            });
        }
        let pointer = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(&this);
        pointer.connect_contains_pointer_notify(move |pointer| {
            if let Some(this) = weak.upgrade() {
                let banners = this.window.state() == State::Banners;
                this.hold(banners && pointer.contains_pointer());
            }
        });
        this.rows.list.add_controller(pointer);
        this.move_with_arrows();
        this.window.prepare();
        this
    }

    pub fn is_open(&self) -> bool {
        self.window.is_open()
    }

    /// Open on the screen with this name, or close if that's where it is.
    pub fn toggle(&self, screen: &str) {
        self.window.toggle(screen);
    }

    pub fn close(&self) {
        self.window.close();
    }

    /// Banners' times don't run out while the pointer is on them.
    fn hold(&self, hold: bool) {
        if let Some(center) = self.center.upgrade() {
            center.hold(hold);
        }
    }

    fn changed(self: &Rc<Self>, change: Change) {
        match change {
            Change::Opening { below } => self.fill(below),
            Change::Opened => {
                // Go on writing.
                if self.writing().is_none() {
                    self.focus_card(0);
                }
                self.tell();
                self.keep_times();
            }
            Change::Closing => {
                if let Some(timer) = self.times.take() {
                    timer.remove();
                }
                self.tell();
            }
            Change::Closed => {
                self.rows.clear();
                self.rows.list.set_margin_bottom(SHADOW);
                self.edges.set_whole(true);
                self.below.set_visible(false);
                self.window.window.set_title(Some("Notifications"));
                self.show_waiting();
            }
        }
    }

    /// The pane opens. With `below`, banners show, and the rest comes in
    /// below them.
    fn fill(self: &Rc<Self>, below: bool) {
        let Some(center) = self.center.upgrade() else {
            return;
        };
        self.hold(false);
        // Opened again before it was gone: they are seen here.
        self.waiting.take();
        // Also those of banners that were on another screen.
        let shown = self.rows.cards();
        for (_, card) in &shown {
            card.settle();
        }
        // Not the cards of a pane that was still fading away.
        if below {
            let ids: Vec<u32> = shown.iter().map(|(item, _)| item.id).collect();
            center.bring_up(&ids);
        }
        self.expanded.borrow_mut().clear();
        self.known.replace(center.items());
        self.window.window.set_title(Some("Notification Center"));
        self.rows.list.set_margin_bottom(0);
        self.edges.set_whole(false);
        self.calendar.reset();
        self.events.reset();
        self.events.ask();
        self.place_calendar();
        self.below.set_visible(true);
        self.below.set_hidden(if below { 1.0 } else { 0.0 });
        if below {
            self.below.reveal(true, REVEAL, || {});
        }
        self.arrange(|_, comes| match (below, comes) {
            (false, _) => Motion::None,
            (true, true) => Motion::Reveal,
            (true, false) => Motion::Fade,
        });
        self.scroll.vadjustment().set_value(0.0);
    }

    /// Below the list, or at its end on a low screen.
    fn place_calendar(&self) {
        let height = self.window.height().unwrap_or(i32::MAX);
        let tall = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Vertical, -1).1;
        let calendar = &self.calendar.root;
        // The events scroll by themselves in what room there is.
        let scroll = &self.events.scroll;
        // Its own, not whether the pane shows already.
        let listed = self.events.root.get_visible();
        scroll.set_vscrollbar_policy(gtk::PolicyType::Automatic);
        scroll.set_max_content_height(0);
        let least = if listed { LEAST_EVENTS } else { 0 };
        // Not lower than its scrollbar.
        let list = if scroll.get_visible() {
            tall(scroll.upcast_ref())
        } else {
            0
        };
        let calendar_only = tall(calendar.upcast_ref()) - list;
        let used = calendar_only + tall(self.clear.upcast_ref());
        let room = height.saturating_sub(used + LEAST);
        let fits = room >= least;
        if fits {
            scroll.set_max_content_height(room);
        } else {
            scroll.set_max_content_height(-1);
            scroll.set_vscrollbar_policy(gtk::PolicyType::Never);
        }
        let place = if fits { &self.bottom } else { &self.scrolled };
        if calendar.parent().as_ref() != Some(place.upcast_ref()) {
            let focus = self
                .focus()
                .is_some_and(|focus| focus.is_ancestor(calendar));
            calendar.unparent();
            place.append(calendar);
            if focus {
                self.calendar.grab_focus();
            }
        }
    }

    /// Keep "5m ago" right, until it closes.
    fn keep_times(self: &Rc<Self>) {
        let this = Rc::clone(self);
        let timer = glib::timeout_add_seconds_local(20, move || {
            this.update_times();
            glib::ControlFlow::Continue
        });
        if let Some(old) = self.times.replace(Some(timer)) {
            old.remove();
        }
    }

    /// Show what changed, once for any number of changes at a time.
    pub fn refresh(self: &Rc<Self>) {
        if !self.is_open() || self.refresh_waits.replace(true) {
            return;
        }
        let this = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(16), move || {
            this.refresh_waits.set(false);
            if this.is_open() {
                this.update();
            }
        });
    }

    fn tell(&self) {
        if let Some(center) = self.center.upgrade() {
            center.pane_changed(&self.window.open_on().unwrap_or_default());
        }
    }

    fn move_with_arrows(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(this) = weak.upgrade().filter(|this| this.is_open()) else {
                return glib::Propagation::Proceed;
            };
            let by = match key {
                gdk::Key::Down => 1,
                gdk::Key::Up => -1,
                // Before the window itself gets it, and closes the pane.
                gdk::Key::Escape => {
                    let Some(field) = this.writing() else {
                        return glib::Propagation::Proceed;
                    };
                    field.stop();
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            };
            if this.move_focus(by) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.window.add_controller(keys);
    }

    // ------------------------------------------------------------- rows

    /// Show what there is now: what's new slides in, what's done with slides
    /// out, and the focus stays where it was.
    fn update(self: &Rc<Self>) {
        let Some(center) = self.center.upgrade() else {
            return;
        };
        let focus = self.focus();
        let at = focus.as_ref().and_then(|focus| {
            let cards = self.rows.cards();
            let on = |(_, card): &(Notification, Card)| focus.is_ancestor(&card.root);
            let at = cards.iter().position(on)?;
            Some((at, cards[at].0.id))
        });
        let writing = self.writing().is_some();
        let in_list = focus.is_none_or(|focus| focus.is_ancestor(&self.rows.list));

        let known = self.known.replace(center.items());
        let now = self.known.borrow().clone();
        self.arrange(|row, comes| {
            let Key::Card(id) = &row.key else {
                return Motion::Fade;
            };
            let done = if comes {
                known.get(id) != now.get(id)
            } else {
                !now.contains_key(id)
            };
            if done { Motion::Slide } else { Motion::Fade }
        });

        // What had the focus may be gone, or built again.
        let still = self.focus().is_some_and(|focus| focus.is_mapped());
        if in_list && !(still && self.in_shown_card()) {
            let cards = self.rows.cards();
            let same = at.and_then(|(_, id)| cards.iter().position(|(item, _)| item.id == id));
            self.focus_card(same.or(at.map(|(at, _)| at)).unwrap_or(0));
            // Go on writing.
            let field = same.and_then(|at| cards[at].1.reply.clone());
            if let Some(field) = field.filter(|field| writing && field.is_open()) {
                field.focus();
            }
        }
    }

    /// Whether the focus is in a card that isn't on its way out.
    fn in_shown_card(&self) -> bool {
        let focus = self.focus();
        let cards = self.rows.cards();
        focus.is_some_and(|focus| cards.iter().any(|(_, card)| focus.is_ancestor(&card.root)))
    }

    fn focus(&self) -> Option<gtk::Widget> {
        gtk::prelude::GtkWindowExt::focus(&self.window.window)
    }

    /// The field for an answer that has the focus.
    fn writing(&self) -> Option<Field> {
        let cards = self.rows.cards();
        let mut fields = cards.into_iter().filter_map(|(_, card)| card.reply);
        fields.find(|field| field.has_focus() && field.is_open())
    }

    /// From a card to the next or the one before, instead of whichever
    /// button is nearest. False outside the cards, or past the first or last.
    fn move_focus(&self, by: isize) -> bool {
        let cards = self.rows.cards();
        let next = self.focus().and_then(|focus| {
            let mut cards = cards.iter();
            let at = cards.position(|(_, card)| focus.is_ancestor(&card.root))?;
            at.checked_add_signed(by)
        });
        match next {
            Some(at) if at < cards.len() => {
                self.window.window.set_focus_visible(true);
                self.focus_card(at);
                true
            }
            _ => false,
        }
    }

    /// Focus the card at this place, or the last one.
    fn focus_card(&self, at: usize) {
        let cards = self.rows.cards();
        let at = at.min(cards.len().saturating_sub(1));
        match cards.get(at) {
            Some((_, card)) => card.main.grab_focus(),
            None => self.calendar.grab_focus(),
        };
    }

    /// The groups, as they're shown: one with an answer the user is writing
    /// isn't in a stack, where it would be out of sight.
    fn groups(&self) -> Vec<Group> {
        let expanded = self.expanded.borrow();
        self.center.upgrade().map_or(Vec::new(), |center| {
            center
                .groups(|item| !expanded.contains(&item.app.key) && center.draft(item.id).is_some())
        })
    }

    /// Bring the rows in line with the notifications.
    fn arrange(self: &Rc<Self>, motion: impl Fn(&Row, bool) -> Motion) {
        let groups = self.groups();
        self.clear.set_visible(!groups.is_empty());
        let mut wanted = Vec::new();
        let mut items: HashMap<u32, (&Notification, usize)> = HashMap::new();
        for group in &groups {
            let more = group.items.len() - 1;
            if more > 0 && self.expanded.borrow().contains(&group.key) {
                wanted.push(Key::Title(group.key.clone()));
                for item in &group.items {
                    wanted.push(Key::Card(item.id));
                    items.insert(item.id, (item, 0));
                }
            } else {
                // The newest, with the edges of the others under it.
                wanted.push(Key::Card(group.items[0].id));
                items.insert(group.items[0].id, (&group.items[0], more));
            }
        }
        if groups.is_empty() {
            wanted.push(Key::Empty);
        }

        let make = |key: &Key| match key {
            Key::Card(id) => {
                let (item, more) = items[id];
                Row::of_card(item, self.card(item, more, Place::Pane, true))
            }
            Key::Title(app) => {
                let name = items.values().find(|(item, _)| item.app.key == *app);
                let name = name.map_or("", |(item, _)| &item.app.name);
                Row::new(key.clone(), &self.title(app, name))
            }
            Key::Empty => {
                let empty = gtk::Label::new(Some("No Notifications"));
                empty.add_css_class("lux-empty");
                empty.add_css_class("lux-surface");
                Row::new(Key::Empty, &empty)
            }
        };
        self.rows.arrange(&wanted, make, motion);

        // The rows that stayed.
        for row in self.rows.shown() {
            let shown = row.card.borrow().clone();
            let Some((old, card)) = shown else { continue };
            let Some((item, more)) = items.get(&old.id).copied() else {
                continue;
            };
            if old != *item {
                let open = card.is_open();
                let card = self.card(item, more, Place::Pane, true);
                if open && more == 0 {
                    card.show(true);
                }
                row.set_card(item, card);
            } else {
                card.set_more(more);
            }
        }
        self.update_times();
    }

    // ------------------------------------------------------------ cards

    /// Over an app's notifications when they aren't stacked.
    fn title(self: &Rc<Self>, key: &str, name: &str) -> gtk::Box {
        let less = button("Show Less");
        let weak = Rc::downgrade(self);
        let app = key.to_owned();
        less.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.expanded.borrow_mut().remove(&app);
                this.update();
            }
        });
        let clear = button("Clear");
        card::set_label(&clear, &format!("Clear {name}"));
        let weak = Rc::downgrade(self);
        let app = key.to_owned();
        clear.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.close_all(|group| group.key == app);
            }
        });
        title(name, &[less, clear])
    }

    pub fn banner(self: &Rc<Self>, item: &Notification, writing: bool) -> Card {
        let card = self.card(item, 0, Place::Banner, writing);
        card.time.set_label("now");
        card
    }

    /// `write`: with an answer the user is writing, open its field.
    fn card(self: &Rc<Self>, item: &Notification, more: usize, place: Place, write: bool) -> Card {
        let id = item.id;
        let draft = self.center.upgrade().and_then(|center| center.draft(id));
        let weak = Rc::downgrade(self);
        let open = draft.as_ref().filter(|_| write);
        let card = card::new(item, more, place, open, move |act| {
            if let Some(this) = weak.upgrade() {
                this.act(id, act);
            }
        });
        if let (Some(field), Some(draft)) = (&card.reply, &draft) {
            field.set_draft(draft);
        }
        let weak = Rc::downgrade(self);
        card.main.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade()
                && !this.expand(id)
                && let Some(center) = this.center.upgrade()
            {
                center.invoke(id, None);
            }
        });
        let weak = Rc::downgrade(self);
        card.expand.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.expand(id);
            }
        });
        let weak = Rc::downgrade(self);
        card.close.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            if this.stack(id).is_some() {
                this.close_all(|group| group.items[0].id == id);
            } else if let Some(center) = this.center.upgrade() {
                center.close(id, Reason::Dismissed);
            }
        });
        card
    }

    /// The app of the stack this card is the top of.
    fn stack(&self, id: u32) -> Option<String> {
        let row = self.rows.find(id)?;
        let shown = row.card.borrow();
        let (item, card) = shown.as_ref()?;
        (card.more() > 0).then(|| item.app.key.clone())
    }

    /// Show all of a stack. False if this card isn't one.
    fn expand(self: &Rc<Self>, id: u32) -> bool {
        let Some(app) = self.stack(id) else {
            return false;
        };
        self.expanded.borrow_mut().insert(app);
        self.update();
        true
    }

    fn close_all(&self, which: impl Fn(&Group) -> bool) {
        let Some(center) = self.center.upgrade() else {
            return;
        };
        for group in self.groups().iter().filter(|group| which(group)) {
            for item in &group.items {
                center.close(item.id, Reason::Dismissed);
            }
        }
    }

    /// A button of a card was pressed.
    fn act(self: &Rc<Self>, id: u32, act: Act) {
        self.act_in_banner(id, &act);
        let Some(center) = self.center.upgrade() else {
            return;
        };
        let before = center.draft(id).is_some();
        center.act(id, act);
        // It leaves its stack, or goes back.
        if center.draft(id).is_some() != before {
            self.refresh();
        }
    }

    fn update_times(&self) {
        let Ok(now) = glib::DateTime::now_local() else {
            return;
        };
        for (item, card) in self.rows.cards() {
            card.time.set_label(&ago(item.time, &now));
        }
    }
}

fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("lux-button");
    button
}

/// A name with buttons at the end.
fn title(name: &str, buttons: &[gtk::Button]) -> gtk::Box {
    let label = gtk::Label::builder()
        .label(name)
        .accessible_role(gtk::AccessibleRole::Heading)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .build();
    label.add_css_class("heading");
    let title = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    title.add_css_class("lux-title");
    title.add_css_class("lux-surface");
    title.append(&label);
    for button in buttons {
        title.append(button);
    }
    title
}
