//! What theme/palette.toml says, for programs: the generator writes files from it, and
//! this is for what has none.

const PALETTE: &str = include_str!("../../theme/palette.toml");

/// A value, as it's written there. Empty when there is none.
pub fn value(section: &str, key: &str) -> &'static str {
    let mut lines = PALETTE.lines();
    let head = |line: &str| {
        line.strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
            == Some(section)
    };
    lines.by_ref().find(|line| head(line));
    lines
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == key)
        .map_or("", |(_, value)| value.trim().trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::value;

    #[test]
    fn reads_one_section() {
        assert_eq!(value("window", "radius"), "15");
        assert_eq!(value("font", "radius"), "");
        assert_eq!(value("none", "radius"), "");
        assert!(value("dark", "window_bg").starts_with('#'));
    }
}
