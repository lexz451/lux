//! The search for a city, in the list that comes with libgweather. What is
//! typed stays on the computer.

use gtk::glib;
use libgweather::{Location, LocationLevel};
use lux_shell::weather_config::City;

const MOST: usize = 30;

struct Entry {
    /// The name in the user's language and in English, to compare with.
    names: [String; 2],
    city: City,
}

pub struct Cities(Vec<Entry>);

impl Cities {
    pub fn load() -> Cities {
        let mut entries = Vec::new();
        if let Some(world) = Location::world() {
            collect(&world, &mut Vec::new(), &mut entries);
        }
        Cities(entries)
    }

    /// Those with a word that starts like this, the ones that start with it first.
    pub fn search(&self, text: &str) -> Vec<&City> {
        let text = fold(text.trim());
        if text.is_empty() {
            return Vec::new();
        }
        let rank = |entry: &Entry| {
            let rank = |name: &String| {
                let rest = name.strip_prefix(&text)?;
                Some(usize::from(!rest.is_empty()))
            };
            let within = |name: &String| {
                let starts = |(at, _)| !name[..at].ends_with(char::is_alphanumeric);
                name.match_indices(&text).any(starts).then_some(2)
            };
            let ranks = entry
                .names
                .iter()
                .filter_map(|n| rank(n).or_else(|| within(n)));
            ranks.min()
        };
        let mut found: Vec<_> = self
            .0
            .iter()
            .filter_map(|entry| Some((rank(entry)?, &entry.names[0], &entry.city)))
            .collect();
        found.sort_by(|a, b| (a.0, a.1, &a.2.region).cmp(&(b.0, b.1, &b.2.region)));
        found.truncate(MOST);
        found.into_iter().map(|(.., city)| city).collect()
    }
}

/// `above`: the state and the country a place is in.
fn collect(parent: &Location, above: &mut Vec<String>, entries: &mut Vec<Entry>) {
    let mut child = parent.next_child(None);
    while let Some(place) = child {
        let name = place.name().map(String::from).unwrap_or_default();
        match place.level() {
            LocationLevel::City if place.has_coords() => {
                let (latitude, longitude) = place.coords();
                // Berlin is in the state of Berlin.
                let above = above.iter().rev().filter(|above| **above != name);
                let region: Vec<&str> = above.map(String::as_str).collect();
                let region = region.join(", ");
                let english = place.english_name().map(String::from);
                entries.push(Entry {
                    names: [fold(&name), fold(&english.unwrap_or_default())],
                    city: City {
                        name,
                        region,
                        latitude,
                        longitude,
                    },
                });
            }
            LocationLevel::Country | LocationLevel::Adm1 => {
                above.push(name);
                collect(&place, above, entries);
                above.pop();
            }
            LocationLevel::Region => collect(&place, above, entries),
            _ => {}
        }
        child = parent.next_child(Some(place));
    }
}

/// To compare: without accents, in lower case.
fn fold(text: &str) -> String {
    let apart = glib::normalize(text, glib::NormalizeMode::All);
    let letters = apart
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    letters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cities_as_people_type_them() {
        let cities = Cities::load();
        let names = |text: &str| -> Vec<(&str, &str)> {
            let found = cities.search(text).into_iter();
            found
                .map(|c| (c.name.as_str(), c.region.as_str()))
                .collect()
        };
        assert!(names("berlin").contains(&("Berlin", "Germany")));
        assert!(names("BERLIN").contains(&("Berlin", "New Hampshire, United States")));
        assert_eq!(names("sao paulo")[0].1, "Brazil");
        // A later word.
        assert!(names("york").iter().any(|(name, _)| *name == "New York"));
        assert!(names("erlin").is_empty());
        assert!(names("  ").is_empty());
        assert!(names("a").len() == MOST);
    }
}
