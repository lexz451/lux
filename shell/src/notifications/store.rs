//! The notifications there are, for the pane. Bounded: apps can send any
//! number of them.

use std::collections::HashMap;

use crate::notification::Notification;

/// Most notifications kept.
pub const MAX: usize = 100;

pub struct Store {
    /// Oldest first.
    items: Vec<Notification>,
    next_id: u32,
}

/// An app's notifications, newest first.
pub struct Group {
    pub key: String,
    pub items: Vec<Notification>,
}

impl Store {
    /// IDs count up from `first_id`.
    pub fn new(first_id: u32) -> Store {
        Store {
            items: Vec::new(),
            next_id: first_id.max(1),
        }
    }

    /// The ones from before a restart, oldest first.
    pub fn restore(&mut self, items: Vec<Notification>) {
        self.items = items;
    }

    /// Oldest first.
    pub fn items(&self) -> &[Notification] {
        &self.items
    }

    /// Add a notification, in place of the one called `replaces` (0: none).
    /// Returns its ID, and those that had to go to make room.
    pub fn add(&mut self, mut new: Notification, replaces: u32) -> (u32, Vec<Notification>) {
        // An ID we don't know is one from before a restart: the app keeps it.
        let id = match replaces {
            0 => self.new_id(),
            id => id,
        };
        self.remove(id);
        new.id = id;
        self.items.push(new);

        let mut gone = Vec::new();
        while self.items.len() > MAX {
            gone.push(self.items.remove(self.least_missed()));
        }
        (id, gone)
    }

    /// The oldest notification of the app that has the most, so that one app
    /// can't push out everyone else's.
    fn least_missed(&self) -> usize {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for item in &self.items {
            *counts.entry(&item.app.key).or_default() += 1;
        }
        let most = counts.values().copied().max().unwrap_or(0);
        self.items
            .iter()
            .position(|item| counts[item.app.key.as_str()] == most)
            .unwrap_or(0)
    }

    fn new_id(&mut self) -> u32 {
        loop {
            let id = self.next_id;
            self.next_id = self.next_id.checked_add(1).unwrap_or(1);
            if self.get(id).is_none() {
                return id;
            }
        }
    }

    pub fn get(&self, id: u32) -> Option<&Notification> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Notification> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    pub fn remove(&mut self, id: u32) -> Option<Notification> {
        let at = self.items.iter().position(|item| item.id == id)?;
        Some(self.items.remove(at))
    }

    /// By app: the app with the newest notification first.
    pub fn groups(&self) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for item in self.items.iter().rev() {
            match groups.iter_mut().find(|group| group.key == item.app.key) {
                Some(group) => group.items.push(item.clone()),
                None => groups.push(Group {
                    key: item.app.key.clone(),
                    items: vec![item.clone()],
                }),
            }
        }
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notification::tests::notify;

    fn from(app: &str) -> Notification {
        notify(app, &[], vec![], -1)
    }

    fn layout(store: &Store) -> Vec<(String, Vec<u32>)> {
        let ids = |group: &Group| group.items.iter().map(|item| item.id).collect();
        let groups = store.groups();
        groups.iter().map(|g| (g.key.clone(), ids(g))).collect()
    }

    #[test]
    fn groups_by_app_newest_first() {
        let mut store = Store::new(1);
        for app in ["a", "b", "a", "c"] {
            store.add(from(app), 0);
        }
        let expected = [("c", vec![4]), ("a", vec![3, 1]), ("b", vec![2])];
        assert_eq!(layout(&store), expected.map(|(k, ids)| (k.to_owned(), ids)));
    }

    #[test]
    fn replacing_keeps_the_id_and_moves_it_up() {
        let mut store = Store::new(1);
        store.add(from("a"), 0);
        store.add(from("a"), 0);
        assert_eq!(store.add(from("a"), 1).0, 1);
        assert_eq!(layout(&store), [("a".to_owned(), vec![1, 2])]);
        // Unknown: kept, and new IDs go around it.
        assert_eq!(store.add(from("b"), 3).0, 3);
        assert_eq!(store.add(from("b"), 0).0, 4);
    }

    #[test]
    fn ids_never_are_zero() {
        let mut store = Store::new(u32::MAX);
        assert_eq!(store.add(from("a"), 0).0, u32::MAX);
        assert_eq!(store.add(from("a"), 0).0, 1);
        assert_eq!(Store::new(0).add(from("a"), 0).0, 1);
    }

    #[test]
    fn a_flood_only_pushes_out_its_own() {
        let mut store = Store::new(1);
        store.add(from("quiet"), 0);
        let mut gone = 0;
        for _ in 0..500 {
            let (_, evicted) = store.add(from("loud"), 0);
            assert!(evicted.iter().all(|item| item.app.key == "loud"));
            gone += evicted.len();
        }
        assert_eq!(gone, 501 - MAX);
        assert!(store.get(1).is_some());
        assert!(store.get(501).is_some());
    }
}
