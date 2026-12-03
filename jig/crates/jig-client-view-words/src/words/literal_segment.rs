//! Resource name segments are display bytes, never joined or parsed (authority.md, 4).
//! Their text bound belongs to the words (jig/docs/design/client/domain/view-crates.md, 3.3).
use alloc::boxed::Box;
use skein_lib::List;
use skein_ui::{Builder, Role, Run};

/// Display byte count without changing the supplied segment.
#[must_use]
pub fn display_bytes(bytes: &[u8]) -> Option<u32> {
    let count = u32::try_from(bytes.len()).ok()?;
    if skein_lib::bytes::is_utf8(bytes) { Some(count) } else { count.checked_mul(4) }
}

/// Byte envelope for a single segment, including non-UTF-8 escaping.
#[must_use]
pub fn max_bytes(text: u32) -> Option<u32> {
    text.checked_mul(4)
}

/// Room for a path's preceding words, omitted-segment mark and one escaped segment.
#[must_use]
pub fn node_text(text: u32, phrase: u32) -> Option<u32> {
    let segment = max_bytes(text)?;
    Some(phrase.checked_mul(2)?.checked_add(segment)?.max(segment.checked_mul(2)?))
}

/// Preserve UTF-8 whole; escape a non-UTF-8 segment's bytes for display only.
pub fn render(b: &mut Builder, bytes: &[u8]) {
    if skein_lib::bytes::is_utf8(bytes) {
        b.text(Run::Code, bytes);
        return;
    }
    b.text(Run::Code, escaped(bytes).as_slice());
}

/// The view's excerpt of an owner value, leaving its held bytes alone.
pub fn render_bounded(b: &mut Builder, bytes: &[u8], bound: u32) {
    let bound = skein_lib::length::usize_of(bound);
    if bytes.len() <= bound {
        render(b, bytes);
        return;
    }
    b.open(Role::Text);
    if skein_lib::bytes::is_utf8(bytes) {
        b.run(Run::Code, skein_lib::bytes::utf8_prefix(bytes, bound));
    } else {
        let prefix = bytes.get(..bound).expect("excerpt fits owner bytes");
        b.run(Run::Code, escaped(prefix).as_slice());
    }
    b.run(Run::Plain, "…".as_bytes());
    b.close();
}

fn escaped(bytes: &[u8]) -> List<u8> {
    let count = u32::try_from(bytes.len()).expect("bounded segment");
    let mut display = List::with_capacity(max_bytes(count).expect("escaped segment fits"));
    let digits = b"0123456789ABCDEF";
    for byte in bytes {
        for escaped in [
            b'\\',
            b'x',
            *digits.get(usize::from(byte / 16)).expect("high nibble is below sixteen"),
            *digits.get(usize::from(byte % 16)).expect("low nibble is below sixteen"),
        ] {
            display.push(escaped).expect("four bytes per input byte fit");
        }
    }
    display
}

/// The words beside a displayed path share its finite node-text allowance.
#[derive(Debug)]
pub struct PathDisplay {
    pub text: u32,
    pub reserved: u32,
    pub keep_last: bool,
    /// A part's individual segments can exceed the view's text allowance.
    pub bound_items: bool,
}
pub trait Segment {
    fn bytes(&self) -> &[u8];
}
impl Segment for Box<[u8]> {
    fn bytes(&self) -> &[u8] {
        self
    }
}
impl Segment for jig_client::contract::Bytes {
    fn bytes(&self) -> &[u8] {
        self.bytes()
    }
}
pub fn path<S: Segment>(b: &mut Builder, path: &[S], words: &crate::words::Words, space: PathDisplay) {
    let mut total = 0_u32;
    for segment in path {
        total =
            total.checked_add(display_bytes(segment.bytes()).expect("bounded segment")).expect("bounded path bytes");
    }
    let minimum = max_bytes(space.text)
        .expect("checked segment bytes")
        .checked_mul(2)
        .expect("checked node text")
        .saturating_sub(space.reserved);
    let bound = if total <= minimum { minimum } else { words.node_text(space.text).saturating_sub(space.reserved) };
    let mut first = 0;
    if total > bound {
        let mark = words
            .book()
            .say(words.language(), crate::words::authority_words::AuthorityPhrase::OmittedSegments.id(), &[])
            .expect("checked path mark")
            .text;
        first = path.len();
        let mut bytes = u32::try_from(mark.len()).expect("bounded mark");
        for segment in path.iter().rev() {
            let next =
                bytes.checked_add(display_bytes(segment.bytes()).expect("bounded segment")).expect("bounded path");
            if next > bound && !(space.keep_last && first == path.len()) {
                break;
            }
            bytes = next;
            first = first.checked_sub(1).expect("one preceding segment remains");
        }
        b.text(Run::Plain, &mark);
    }
    for segment in path.get(first..).expect("suffix lies inside path") {
        if space.bound_items {
            render_bounded(b, segment.bytes(), space.text);
        } else {
            render(b, segment.bytes());
        }
    }
}
