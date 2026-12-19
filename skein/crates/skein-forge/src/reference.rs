//! Full names for exact ref reads.

/// The route suffix, without the common namespace prefix.
#[must_use]
pub fn suffix(name: &[u8]) -> Option<&[u8]> {
    let suffix = name.strip_prefix(b"refs/")?;
    if suffix.is_empty() { None } else { Some(suffix) }
}
