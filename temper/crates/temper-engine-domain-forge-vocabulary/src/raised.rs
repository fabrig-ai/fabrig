//! A change's raised lines (temper/docs/design/domain/forge/change/README.md, 2, step 7).

use alloc::boxed::Box;
use skein_lib::{Buffer, Decimal, Set, Writer, usize_of};

const CUT_END: &[u8] = b" lines cut]";

/// The retained prefix and the number of lines cut from its end. The marker is
/// kept separate so that a line from a run is never mistaken for a cut count.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RaisedLines {
    pub lines: Box<[u8]>,
    pub cut: u64,
}

impl RaisedLines {
    /// Append the new lines of one successful result, in their given order.
    pub fn add(&mut self, incoming: &[u8], bound: u32) {
        let prior = self.lines.as_ref();
        let bytes = u32::try_from(prior.len().saturating_add(incoming.len()).saturating_add(1))
            .expect("two bounded raised results");
        let mut seen = Set::with_capacity(bytes);
        let mut joined = Buffer::with_capacity(bytes.min(bound));
        let mut rest = prior;
        while !rest.is_empty() {
            let (line, tail) = next_line(rest);
            seen.insert(line).expect("at most one line per byte");
            rest = tail;
        }
        let (prior, mut cut) = fit_prefix(prior, self.cut, usize_of(bound));
        joined.put(prior).expect("fitted prefix");
        let mut rest = incoming;
        while !rest.is_empty() {
            let (line, tail) = next_line(rest);
            rest = tail;
            if line.is_empty() || !seen.insert(line).expect("at most one line per byte") {
                continue;
            }
            let separator = usize::from(!joined.is_empty());
            if cut != 0 || line.len().saturating_add(separator) > usize_of(joined.room()) {
                cut = cut.saturating_add(1);
                continue;
            }
            if separator != 0 {
                joined.put(b"\n").expect("measured separator");
            }
            joined.put(line).expect("measured line");
        }
        let (prefix, cut) = fit_prefix(joined.as_slice(), cut, usize_of(bound));
        self.lines = Box::from(prefix);
        self.cut = cut;
    }

    /// The result payload, fitted also when the deployment bound has fallen.
    #[must_use]
    pub fn result(&self, bound: u32) -> Box<[u8]> {
        let (prefix, cut) = fit_prefix(&self.lines, self.cut, usize_of(bound));
        if cut == 0 {
            return Box::from(prefix);
        }
        let count = Decimal::of(cut);
        let marker = marker_len(&count);
        if marker > usize_of(bound) {
            return Box::new([]);
        }
        let mut out = Writer::new(prefix.len().saturating_add(usize::from(!prefix.is_empty())).saturating_add(marker));
        if !prefix.is_empty() {
            out.put(prefix).expect("measured prefix");
            out.put(b"\n").expect("measured separator");
        }
        out.put(b"[").expect("measured marker");
        out.put(count.as_bytes()).expect("measured count");
        out.put(CUT_END).expect("measured marker");
        out.finish()
    }
}

fn marker_len(count: &Decimal) -> usize {
    1_usize.saturating_add(count.as_bytes().len()).saturating_add(CUT_END.len())
}

fn next_line(text: &[u8]) -> (&[u8], &[u8]) {
    let Some(at) = skein_lib::bytes::find(text, b"\n") else { return (text, b"") };
    let line = text.get(..at).expect("the newline is in the text");
    let tail = text.get(at.saturating_add(1)..).expect("the tail follows the newline");
    (line, tail)
}

fn before_last_line(text: &[u8]) -> &[u8] {
    for (at, byte) in text.iter().enumerate().rev() {
        if *byte == b'\n' {
            return text.get(..at).expect("the newline is in the text");
        }
    }
    b""
}

fn fit_prefix(mut prefix: &[u8], mut cut: u64, bound: usize) -> (&[u8], u64) {
    while !prefix.is_empty() {
        let suffix = if cut == 0 { 0 } else { 1_usize.saturating_add(marker_len(&Decimal::of(cut))) };
        if prefix.len().saturating_add(suffix) <= bound {
            break;
        }
        cut = cut.saturating_add(1);
        prefix = before_last_line(prefix);
    }
    (prefix, cut)
}
