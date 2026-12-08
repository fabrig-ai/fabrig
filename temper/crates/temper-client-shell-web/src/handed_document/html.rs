//! Tokens and text values of the handed document's balanced HTML subset.

use std::borrow::Cow;

const MAX_ATTRIBUTES: usize = 32;
const MAX_NAME: usize = 64;

pub(super) struct Tag<'a> {
    pub name: String,
    pub self_closed: bool,
    attributes: Vec<(&'a str, &'a str)>,
}

impl<'a> Tag<'a> {
    pub(super) fn attr(&self, name: &str) -> Option<&'a str> {
        self.attributes.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| *value)
    }
}

pub(super) fn white(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\t' | b'\r' | 0x0c)
}

pub(super) fn start(input: &str) -> Option<(Tag<'_>, &str)> {
    let (name, mut rest) = name(input)?;
    let mut tag = Tag { name: name.to_ascii_lowercase(), self_closed: false, attributes: Vec::new() };
    loop {
        let at = space(rest);
        if let Some(after) = at.strip_prefix('>') {
            return Some((tag, after));
        }
        if let Some(after) = at.strip_prefix("/>") {
            tag.self_closed = true;
            return Some((tag, after));
        }
        if at.len() == rest.len() || tag.attributes.len() == MAX_ATTRIBUTES {
            return None;
        }
        let (key, after) = name_part(at)?;
        if tag.attr(key).is_some() {
            return None;
        }
        if let Some(value) = space(after).strip_prefix('=') {
            let (value, after) = attribute_value(space(value))?;
            tag.attributes.push((key, value));
            rest = after;
        } else {
            tag.attributes.push((key, ""));
            rest = after;
        }
    }
}

fn attribute_value(input: &str) -> Option<(&str, &str)> {
    if let Some(quoted) = input.strip_prefix('"') {
        return quoted.split_once('"');
    }
    if let Some(quoted) = input.strip_prefix('\'') {
        return quoted.split_once('\'');
    }
    let end = input
        .bytes()
        .position(|b| white(b) || matches!(b, b'>' | b'<' | b'=' | b'"' | b'\'' | b'`'))
        .unwrap_or(input.len());
    (end > 0).then(|| input.split_at(end))
}

fn name(input: &str) -> Option<(&str, &str)> {
    input.as_bytes().first().filter(|b| b.is_ascii_alphabetic())?;
    name_part(input)
}

fn name_part(input: &str) -> Option<(&str, &str)> {
    let size = input
        .bytes()
        .take(MAX_NAME + 1)
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
        .count();
    (size > 0 && size <= MAX_NAME).then(|| input.split_at(size))
}

fn space(s: &str) -> &str {
    s.trim_start_matches([' ', '\n', '\t', '\r', '\u{c}'])
}

pub(super) fn end(input: &str) -> Option<(&str, &str)> {
    let (tag, rest) = name(input)?;
    Some((tag, space(rest).strip_prefix('>')?))
}

pub(super) fn doctype(input: &str) -> Option<&str> {
    let (declaration, rest) = input.split_once('>')?;
    let mut words = declaration.split_ascii_whitespace();
    if !words.next()?.eq_ignore_ascii_case("!doctype")
        || !words.next()?.eq_ignore_ascii_case("html")
        || words.next().is_some()
    {
        return None;
    }
    Some(rest)
}

pub(super) fn comment(input: &str) -> Option<&str> {
    let (comment, rest) = input.split_once("-->")?;
    // Reject the alternate and abrupt closes that an HTML reader may recover at.
    if comment.starts_with('>') || comment.starts_with("->") || comment.contains("--") {
        return None;
    }
    Some(rest)
}

pub(super) fn void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
            | "basefont"
            | "bgsound"
            | "frame"
            | "keygen"
            | "spacer"
    )
}

pub(super) fn raw(name: &str) -> bool {
    matches!(name, "style" | "script" | "textarea" | "title" | "iframe" | "xmp" | "noembed" | "noframes")
}

pub(super) fn raw_body<'a>(input: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    for (at, _) in input.match_indices('<') {
        let rest = input.get(at + 1..)?;
        if name == "script" && rest.starts_with('!') {
            // Do not guess at the legacy script escaped/double-escaped modes.
            return None;
        }
        if let Some(end) = rest.strip_prefix('/')
            && end.get(..name.len()).is_some_and(|s| s.eq_ignore_ascii_case(name))
            && end.as_bytes().get(name.len()).is_some_and(|b| white(*b) || matches!(b, b'>' | b'/'))
        {
            let (_, after) = self::end(end)?;
            return Some((input.get(..at)?, after));
        }
    }
    None
}

/// The subset has explicit, semicolon-terminated references. Unrecognised ones remain literal.
pub(super) fn references(mut s: &str) -> Cow<'_, str> {
    let Some(mut amp) = s.find('&') else {
        return Cow::Borrowed(s);
    };
    let mut out = String::new();
    loop {
        out.push_str(&s[..amp]);
        s = &s[amp + 1..];
        if let Some((ch, rest)) = reference(s) {
            out.push(ch);
            s = rest;
        } else {
            out.push('&');
        }
        let Some(next) = s.find('&') else {
            break;
        };
        amp = next;
    }
    out.push_str(s);
    Cow::Owned(out)
}

fn reference(s: &str) -> Option<(char, &str)> {
    let end = s.bytes().take(16).position(|b| b == b';')?;
    let name = s.get(..end)?;
    let ch = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        _ => {
            let number = name.strip_prefix('#')?;
            let (digits, radix) = number.strip_prefix(['x', 'X']).map_or((number, 10), |hex| (hex, 16));
            if digits.is_empty()
                || !digits.bytes().all(|b| b.is_ascii_digit() || (radix == 16 && b.is_ascii_hexdigit()))
            {
                return None;
            }
            char::from_u32(u32::from_str_radix(digits, radix).ok()?).filter(|ch| *ch != '\0')?
        }
    };
    Some((ch, s.get(end + 1..)?))
}
