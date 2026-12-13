//! A job log's location, split for origin admission (forge/github.md, 10).

use alloc::boxed::Box;
use skein_lib::{Writer, bytes};

use crate::api;

/// The scheme, host (with IPv6 brackets), and port of a location.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Origin {
    pub tls: bool,
    pub host: Box<[u8]>,
    pub port: u16,
}

/// A family of origins whose hosts differ only in a decimal number (forge/github.md, 10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Family {
    pub tls: bool,
    pub prefix: &'static [u8],
    pub suffix: &'static [u8],
    pub port: u16,
}

/// GitHub Actions' results hosts.
pub const RESULTS: Family =
    Family { tls: true, prefix: b"productionresultssa", suffix: b".blob.core.windows.net", port: 443 };

impl Family {
    /// A matching scheme and port, with the whole host made of prefix,
    /// one or more ASCII decimal digits, and suffix, ignoring ASCII case.
    #[must_use]
    pub fn holds(&self, origin: &Origin) -> bool {
        origin.tls == self.tls && origin.port == self.port && self.holds_host(&origin.host) == Some(true)
    }

    fn holds_host(&self, host: &[u8]) -> Option<bool> {
        let prefix = host.get(..self.prefix.len())?;
        let suffix_at = host.len().checked_sub(self.suffix.len())?;
        let suffix = host.get(suffix_at..)?;
        let digits = host.get(self.prefix.len()..suffix_at)?;
        if !prefix.eq_ignore_ascii_case(self.prefix) || !suffix.eq_ignore_ascii_case(self.suffix) || digits.is_empty() {
            return Some(false);
        }
        for digit in digits {
            if !digit.is_ascii_digit() {
                return Some(false);
            }
        }
        Some(true)
    }
}

/// A location's origin and its path and query, with no fragment.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Redirect {
    pub origin: Origin,
    pub target: Box<[u8]>,
}

impl Origin {
    /// Host comparison ignores ASCII case; the scheme and port are exact
    /// (forge/connection-calls.md, 1.5).
    #[must_use]
    pub fn same(&self, other: &Origin) -> bool {
        self.tls == other.tls && self.port == other.port && self.host.eq_ignore_ascii_case(&other.host)
    }
}

/// Parses an absolute HTTP or HTTPS location, defaulting ports to 80 or 443.
/// An absent path becomes `/`, including before a query. Refuses user
/// information, an empty host, a malformed port, or a field past its bound.
pub fn parse(location: &[u8], host_bytes: u32, target_bytes: u32) -> Result<Redirect, api::Error> {
    parse_location(location, host_bytes, target_bytes).ok_or(api::Error::InvalidAnswer)
}

fn parse_location(location: &[u8], host_bytes: u32, target_bytes: u32) -> Option<Redirect> {
    for byte in location {
        if !byte.is_ascii() || *byte <= b' ' || *byte == 127 || *byte == b'\\' {
            return None;
        }
    }
    let scheme_end = bytes::find(location, b"://")?;
    let scheme = location.get(..scheme_end)?;
    let tls = if scheme.eq_ignore_ascii_case(b"https") {
        true
    } else if scheme.eq_ignore_ascii_case(b"http") {
        false
    } else {
        return None;
    };
    let rest = location.get(scheme_end.checked_add(3)?..)?;
    let mut end = rest.len();
    for (at, byte) in rest.iter().enumerate() {
        if b"/?#".contains(byte) {
            end = at;
            break;
        }
    }
    let authority = rest.get(..end)?;
    if authority.contains(&b'@') {
        return None;
    }
    let (host, port) = authority_parts(authority, if tls { 443 } else { 80 })?;
    if host.is_empty() || host.len() > usize::try_from(host_bytes).ok()? {
        return None;
    }
    let tail = rest.get(end..)?;
    let fragment = bytes::find(tail, b"#").unwrap_or(tail.len());
    let path = tail.get(..fragment)?;
    let prefix: &[u8] = if path.starts_with(b"/") { b"" } else { b"/" };
    let length = prefix.len().checked_add(path.len())?;
    if length > usize::try_from(target_bytes).ok()? {
        return None;
    }
    let mut target = Writer::new(length);
    target.put(prefix).ok()?;
    target.put(path).ok()?;
    Some(Redirect { origin: Origin { tls, host: bytes::copy_of(host), port }, target: target.finish() })
}

fn authority_parts(authority: &[u8], default_port: u16) -> Option<(&[u8], u16)> {
    let host_end = if authority.starts_with(b"[") {
        let close = bytes::find(authority, b"]")?;
        let address = authority.get(1..close)?;
        if address.is_empty() || !address.contains(&b':') {
            return None;
        }
        for byte in address {
            if !byte.is_ascii_hexdigit() && !b":.".contains(byte) {
                return None;
            }
        }
        close.checked_add(1)?
    } else {
        bytes::find(authority, b":").unwrap_or(authority.len())
    };
    let host = authority.get(..host_end)?;
    if !host.starts_with(b"[") && (host.contains(&b'[') || host.contains(&b']')) {
        return None;
    }
    let suffix = authority.get(host_end..)?;
    if suffix.is_empty() {
        return Some((host, default_port));
    }
    let port = u16::try_from(bytes::decimal(suffix.strip_prefix(b":")?)?).ok()?;
    Some((host, port))
}

/// GET the target as given, without credentials or Range. The caller selects
/// the connection by `redirect.origin`; User-Agent and Accept are `JobLog`'s.
#[must_use]
pub fn request(redirect: &Redirect) -> super::request::Request {
    super::request::Request::Followed { target: bytes::copy_of(&redirect.target) }
}
