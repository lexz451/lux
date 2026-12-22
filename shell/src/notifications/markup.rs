//! Notification bodies: apps may send a little markup (`<b>`, `<i>`, `<u>`,
//! links, images), or text that only looks like it. This turns any of it into
//! markup Pango accepts: bold, italic and underline stay, other tags go (a
//! link leaves its text), and everything else is escaped.

use gtk::pango;

/// Longest body kept, in characters and in lines: a label only limits the
/// lines of each paragraph.
const MAX: usize = 2000;
const MAX_LINES: usize = 8;
/// Unicode's line and paragraph separators, which aren't control characters.
const SEPARATORS: [char; 2] = ['\u{2028}', '\u{2029}'];

pub fn clean(body: &str) -> String {
    let body = cut(body.trim(), MAX).replace(SEPARATORS, "\n");
    let markup = short(&convert(&body));
    // Whatever slipped through (`&#0;`) is shown as it was sent.
    match pango::parse_markup(&markup, '\0') {
        Ok(_) => markup,
        Err(_) => short(&escape(&body)),
    }
}

/// With spaces for line breaks and other control characters.
pub fn one_line(text: &str) -> String {
    text.replace(|c: char| c.is_control() || SEPARATORS.contains(&c), " ")
}

/// The first `max` characters, with an ellipsis when there were more.
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The text of cleaned markup, for screen readers.
pub fn plain(markup: &str) -> String {
    pango::parse_markup(markup, '\0')
        .map(|(_, text, _)| text.to_string())
        .unwrap_or_default()
}

/// Without empty lines, and the lines past the limit run together: they may
/// hold closing tags.
fn short(markup: &str) -> String {
    let lines: Vec<&str> = markup
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let mut out = String::with_capacity(markup.len());
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push(if i < MAX_LINES { '\n' } else { ' ' });
        }
        out.push_str(line);
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        push_escaped(&mut out, c);
    }
    out
}

fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '\n' | '\t' => out.push(c),
        c if c.is_control() => {}
        c => out.push(c),
    }
}

fn convert(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut open: Vec<&str> = Vec::new();
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some((tag, after)) = tag(rest)
        {
            rest = after;
            match tag {
                Tag::Open(name) => {
                    open.push(name);
                    out.push_str(&format!("<{name}>"));
                }
                // Closes what was opened inside it too: `<b><i></b>`.
                Tag::Close(name) => {
                    if let Some(at) = open.iter().rposition(|other| *other == name) {
                        for name in open.drain(at..).rev() {
                            out.push_str(&format!("</{name}>"));
                        }
                    }
                }
                Tag::Break => out.push('\n'),
                Tag::Other => {}
            }
            continue;
        }
        if c == '&'
            && let Some(len) = entity(rest)
        {
            out.push_str(&rest[..len]);
            rest = &rest[len..];
            continue;
        }
        push_escaped(&mut out, c);
        rest = &rest[c.len_utf8()..];
    }
    for name in open.iter().rev() {
        out.push_str(&format!("</{name}>"));
    }
    out
}

enum Tag {
    Open(&'static str),
    Close(&'static str),
    Break,
    Other,
}

/// The tag `text` starts with, and what follows it. `<3` or `a < b` isn't one.
fn tag(text: &str) -> Option<(Tag, &str)> {
    let inner = text.strip_prefix('<')?;
    let end = inner.find(['>', '<'])?;
    let after = inner[end..].strip_prefix('>')?;
    let inner = &inner[..end];
    let (closing, name) = match inner.strip_prefix('/') {
        Some(name) => (true, name),
        None => (false, inner),
    };
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = name
        .split(|c: char| c.is_whitespace() || c == '/')
        .next()?
        .to_ascii_lowercase();
    let kept = match name.as_str() {
        "b" | "strong" => Some("b"),
        "i" | "em" => Some("i"),
        "u" => Some("u"),
        _ => None,
    };
    let tag = match kept {
        Some(_) if !closing && inner.ends_with('/') => Tag::Other,
        Some(name) if closing => Tag::Close(name),
        Some(name) => Tag::Open(name),
        None if name == "br" || (name == "p" && closing) => Tag::Break,
        None => Tag::Other,
    };
    Some((tag, after))
}

/// The length of the entity `text` starts with, if it is one.
fn entity(text: &str) -> Option<usize> {
    let end = text.bytes().take(10).position(|byte| byte == b';')?;
    let name = &text[1..end];
    let number = |digits: &str, radix| {
        u32::from_str_radix(digits, radix)
            .ok()
            .and_then(char::from_u32)
            .is_some_and(|c| !c.is_control())
    };
    let known = match name.strip_prefix('#') {
        Some(digits) => match digits.strip_prefix('x') {
            Some(digits) => number(digits, 16),
            None => number(digits, 10),
        },
        None => ["amp", "lt", "gt", "quot", "apos"].contains(&name),
    };
    known.then_some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_simple_markup() {
        assert_eq!(clean("a <b>b</b> <I>c</I>"), "a <b>b</b> <i>c</i>");
        assert_eq!(clean("Tom &amp; Ann &#8364;"), "Tom &amp; Ann &#8364;");
    }

    #[test]
    fn drops_other_tags_and_keeps_their_text() {
        assert_eq!(clean("<a href=\"http://x\">link</a>"), "link");
        assert_eq!(clean("a<img src='x' alt='y'/>b"), "ab");
        assert_eq!(clean("<span size='999999'>big</span>"), "big");
        assert_eq!(clean("one<br/>two"), "one\ntwo");
    }

    #[test]
    fn escapes_what_only_looks_like_markup() {
        assert_eq!(clean("I <3 R&D, 1 < 2"), "I &lt;3 R&amp;D, 1 &lt; 2");
        assert_eq!(
            clean("&nbsp; &#0; &#xD800;"),
            "&amp;nbsp; &amp;#0; &amp;#xD800;"
        );
        assert_eq!(clean("a < b <b>c</b>"), "a &lt; b <b>c</b>");
        assert_eq!(clean("<"), "&lt;");
    }

    #[test]
    fn balances_tags() {
        assert_eq!(clean("<b><i>x</b>y"), "<b><i>x</i></b>y");
        assert_eq!(clean("</b>x<u>y"), "x<u>y</u>");
    }

    #[test]
    fn long_bodies_are_cut() {
        let body = clean(&"é".repeat(MAX + 50));
        assert_eq!(body.chars().count(), MAX + 1);
        assert!(body.ends_with('…'));
        // Cut inside a tag or an entity, it's still valid.
        for extra in 0..12 {
            let body = format!("{}<b>x</b>&amp;", "a".repeat(MAX - extra));
            assert!(pango::parse_markup(&clean(&body), '\0').is_ok());
        }
    }

    #[test]
    fn many_lines_are_few() {
        assert_eq!(clean("a\n\n \nb"), "a\nb");
        let body = clean(&format!("<b>{}x</b>", "y\n".repeat(500)));
        assert_eq!(body.lines().count(), MAX_LINES);
        assert!(body.ends_with("x</b>"));
        assert_eq!(clean(&"y\u{2029}".repeat(500)).lines().count(), MAX_LINES);
    }

    #[test]
    fn plain_text_of_markup() {
        assert_eq!(plain(&clean("<b>a</b> & b")), "a & b");
    }
}
