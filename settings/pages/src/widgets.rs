//! What Lux's pages have in common.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

/// Fill a page of the settings app.
pub fn set_groups(panel: &impl IsA<adw::NavigationPage>, groups: &[&adw::PreferencesGroup]) {
    let page = adw::PreferencesPage::new();
    for group in groups {
        page.add(*group);
    }
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    panel.set_child(Some(&view));
}

/// A row with a menu of numbers. 0 means never, and comes last.
pub struct ChoiceRow {
    pub row: adw::ComboRow,
    values: Rc<RefCell<Vec<u32>>>,
    names: gtk::StringList,
    name: fn(u32) -> String,
}

impl ChoiceRow {
    /// `chosen` also hears of `set`.
    pub fn new(
        title: &str,
        values: &[u32],
        name: fn(u32) -> String,
        chosen: impl Fn(u32) + 'static,
    ) -> ChoiceRow {
        let names = gtk::StringList::new(&[]);
        for value in values {
            names.append(&name(*value));
        }
        let row = adw::ComboRow::builder().title(title).model(&names).build();
        let values = Rc::new(RefCell::new(values.to_vec()));
        let all = Rc::clone(&values);
        row.connect_selected_notify(move |row| {
            let value = all.borrow().get(row.selected() as usize).copied();
            if let Some(value) = value {
                chosen(value);
            }
        });
        ChoiceRow {
            row,
            values,
            names,
            name,
        }
    }

    /// Select a value. One of the user's own, written in the file, joins the
    /// menu.
    pub fn set(&self, value: u32) {
        let (at, new) = place(&self.values.borrow(), value);
        if new {
            self.values.borrow_mut().insert(at, value);
            self.names.splice(at as u32, 0, &[&(self.name)(value)]);
        }
        self.row.set_selected(at as u32);
    }
}

/// Where a value is among the others, or belongs: then true.
fn place(values: &[u32], value: u32) -> (usize, bool) {
    // 0 becomes the largest.
    let order = |value: u32| value.wrapping_sub(1);
    match values.binary_search_by_key(&order(value), |value| order(*value)) {
        Ok(at) => (at, false),
        Err(at) => (at, true),
    }
}

/// "5 minutes", in the largest unit that fits.
pub fn duration(seconds: u32) -> String {
    let (count, unit) = match seconds {
        _ if seconds >= 3600 && seconds.is_multiple_of(3600) => (seconds / 3600, "hour"),
        _ if seconds >= 60 && seconds.is_multiple_of(60) => (seconds / 60, "minute"),
        _ => (seconds, "second"),
    };
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_comes_last() {
        let values = [60, 300, 0];
        assert_eq!(place(&values, 300), (1, false));
        assert_eq!(place(&values, 0), (2, false));
        assert_eq!(place(&values, 1), (0, true));
        assert_eq!(place(&values, 90), (1, true));
        assert_eq!(place(&values, 9999), (2, true));
    }

    #[test]
    fn durations() {
        assert_eq!(duration(1), "1 second");
        assert_eq!(duration(60), "1 minute");
        assert_eq!(duration(90), "90 seconds");
        assert_eq!(duration(600), "10 minutes");
        assert_eq!(duration(3600), "1 hour");
    }
}
