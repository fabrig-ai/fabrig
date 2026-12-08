//! Recognize a declaration in the trusted bundle head (temper/docs/design/client/web/serving.md, 1).
use skein_lib::bytes;

const MARKER: &[u8] = b"<meta name=\"temper-handed-preview\" content=\"static\">";

/// The bundle is bounded and this runs once at adoption. Only the bundle heads we build are
/// recognized: text in comments, raw text elements or attribute values is not a declaration.
pub(super) fn declared(page: &[u8]) -> Option<bool> {
    let page = page.strip_prefix(b"\xef\xbb\xbf").unwrap_or(page);
    let start = skip_comments(page)?;
    let start = skip_comments(start.strip_prefix(b"<!doctype html>").unwrap_or(start))?;
    let start =
        if let Some(after_html) = start.strip_prefix(b"<html") { skip_comments(end_tag(after_html)?)? } else { start };
    let mut head = end_tag(start.strip_prefix(b"<head")?)?;
    let mut marked = false;
    for _ in 0..head.len() {
        head = skip_comments(head)?;
        if head.starts_with(b"</head>") {
            return Some(marked);
        }
        if let Some(rest) = head.strip_prefix(MARKER) {
            marked = true;
            head = rest;
        } else if let Some(attrs) = head.strip_prefix(b"<meta").or(head.strip_prefix(b"<link")) {
            head = end_tag(attrs)?;
        } else {
            let (attrs, close) = if let Some(attrs) = head.strip_prefix(b"<title") {
                (attrs, b"</title>".as_slice())
            } else if let Some(attrs) = head.strip_prefix(b"<script") {
                (attrs, b"</script>".as_slice())
            } else {
                (head.strip_prefix(b"<style")?, b"</style>".as_slice())
            };
            let text = end_tag(attrs)?;
            head = text.get(bytes::find(text, b"<")?..)?.strip_prefix(close)?;
        }
    }
    None
}

/// Only complete comments in the built head's syntax.
fn skip_comments(mut rest: &[u8]) -> Option<&[u8]> {
    for _ in 0..rest.len() {
        rest = rest.trim_ascii_start();
        let Some(text) = rest.strip_prefix(b"<!--") else { break };
        if text.starts_with(b">") || text.starts_with(b"->") {
            return None;
        }
        rest = text.get(bytes::find(text, b"--")?..)?.strip_prefix(b"-->")?;
    }
    Some(rest)
}

/// Skip a start tag in the bundle's generated syntax, with quoted attributes.
fn end_tag(mut rest: &[u8]) -> Option<&[u8]> {
    for _ in 0..rest.len() {
        let field = rest.trim_ascii_start();
        if let Some(after) = field.strip_prefix(b">") {
            return Some(after);
        }
        if field.len() == rest.len() {
            return None;
        }
        let eq = bytes::find(field, b"=")?;
        let name = field.get(..eq)?;
        if name.is_empty() {
            return None;
        }
        for byte in name {
            if !byte.is_ascii_alphanumeric() && *byte != b'-' {
                return None;
            }
        }
        let (quote, value) = field.get(eq.checked_add(1)?..)?.split_first()?;
        if *quote != b'"' && *quote != b'\'' {
            return None;
        }
        let end = bytes::find(value, core::slice::from_ref(quote))?;
        rest = value.get(end.checked_add(1)?..)?;
    }
    None
}
