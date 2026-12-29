//! What theme/palette.toml says, for programs: the generator writes files from it, and
//! this is for what has none.

const PALETTE: &str = include_str!("../../theme/palette.toml");

/// A value, as it's written there. Empty when there is none.
pub fn value(section: &str, key: &str) -> &'static str {
    lines(section)
        .find(|(name, _)| *name == key)
        .map_or("", |(_, value)| value)
}

/// The names in a section, in their order.
pub fn keys(section: &str) -> impl Iterator<Item = &'static str> {
    lines(section).map(|(name, _)| name)
}

fn lines(section: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let mut lines = PALETTE.lines();
    let head = |line: &str| {
        line.strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
            == Some(section)
    };
    lines.by_ref().find(|line| head(line));
    lines
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.trim(), value.trim().trim_matches('"')))
}

#[cfg(test)]
mod tests {
    use super::{keys, value};

    #[test]
    fn reads_one_section() {
        assert_eq!(value("window", "radius"), "15");
        assert_eq!(value("font", "radius"), "");
        assert_eq!(value("none", "radius"), "");
        assert!(value("dark", "window_bg").starts_with('#'));
        assert_eq!(keys("accents").count(), 9);
    }
}
