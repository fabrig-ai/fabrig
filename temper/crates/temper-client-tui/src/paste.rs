//! The box's literal placeholders and their text (temper/docs/design/client/tui/pages/paste.md, 1).
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Writer, bytes, usize_of};
use temper_client_domain::pages::composer;

const MARK: &[u8] = b"[Pasted text #";
const INLINE: u64 = 800;

#[derive(Clone, Debug)]
pub struct Paste {
    number: u64,
    marker: Box<[u8]>,
    text: Box<[u8]>,
    characters: u64,
}

#[derive(Debug)]
pub struct Edit {
    pub words: Box<[u8]>,
    pub caret: usize,
    pub paste: Option<Paste>,
}

#[derive(Clone, Debug)]
pub struct Pastes(List<Paste>);

impl Pastes {
    #[must_use]
    pub fn empty() -> Self {
        Self(List::with_capacity(crate::limits::PASTES))
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Boxed bytes copied when the host keeps an undo snapshot.
    #[must_use]
    pub fn byte_size(&self) -> usize {
        let mut size = 0_usize;
        for paste in &self.0 {
            size = size.saturating_add(paste.marker.len()).saturating_add(paste.text.len());
        }
        size
    }

    pub fn retain(&mut self, words: &[u8]) {
        for i in (0..self.0.len()).rev() {
            let paste = self.0.get(i).expect("index in the paste list");
            if bytes::find(words, &paste.marker).is_none() {
                self.0.swap_remove(i);
            }
        }
    }

    pub fn insert(&mut self, paste: Paste) {
        self.0.push(paste).expect("admitted paste has a slot");
    }

    /// A preview for both the key event and its application. Refusal changes no state.
    /// `at` is the caret's byte offset into `words`.
    pub fn edit(&self, words: &[u8], at: usize, pasted: &[u8], bound: u32) -> Result<Option<Edit>, u64> {
        let text = normalize(pasted);
        let mut end = 0;
        let mut breaks = 0_u64;
        for (index, &byte) in text.iter().enumerate() {
            if byte == b'\n' {
                breaks = breaks.saturating_add(1);
            } else {
                end = index.saturating_add(1);
            }
        }
        if end == 0 {
            return Ok(None);
        }
        let short = text.get(..end).expect("end of the last non-break byte");
        let chars = composer::over(short, 0, 0);
        let placeholder = short.contains(&b'\n') || chars > INLINE;
        let mut count = 0_u32;
        let mut last = 0;
        for paste in &self.0 {
            if bytes::find(words, &paste.marker).is_some() {
                count = count.saturating_add(1);
                last = last.max(paste.number);
            }
        }
        let (insert, paste) = if placeholder && count < crate::limits::PASTES {
            let number = last.checked_add(1).expect("paste numbers fit a run");
            let lines = breaks.saturating_add(u64::from(end == text.len()));
            let marker = marker(number, lines);
            let characters =
                chars.saturating_add(u64::try_from(text.len().saturating_sub(end)).expect("line breaks fit"));
            (marker.clone(), Some(Paste { number, marker, text, characters }))
        } else {
            (if placeholder || end == text.len() { text } else { short.into() }, None)
        };
        let (before, after) = words.split_at_checked(at).expect("caret is in box value");
        let words = bytes::concat(&[before, &insert, after]);
        let measurement = self.measure(&words, paste.as_ref(), bound);
        if measurement.over > 0 {
            return Err(measurement.over);
        }
        Ok(Some(Edit { words, caret: at.saturating_add(insert.len()), paste }))
    }

    /// Remove a whole marker ending at the caret, if one is still present there.
    #[must_use]
    pub fn backspace(&self, words: &[u8], at: usize) -> Option<Edit> {
        let (before, after) = words.split_at_checked(at).expect("caret is in box value");
        for paste in &self.0 {
            if let Some(prefix) = before.strip_suffix(paste.marker.as_ref()) {
                let words = bytes::concat(&[prefix, after]);
                return Some(Edit { words, caret: prefix.len(), paste: None });
            }
        }
        None
    }

    /// Count without allocating an expansion, even if a large paste stands many times.
    #[must_use]
    pub fn over(&self, words: &[u8], bound: u32) -> u64 {
        self.measure(words, None, bound).over
    }

    /// Expand each occurrence once; a paste's own bytes are not placeholders.
    pub fn expand(&self, words: &[u8], bound: u32) -> Result<Box<[u8]>, u64> {
        let Measure { room, over } = self.measure(words, None, bound);
        if over > 0 {
            return Err(over);
        }
        let mut writer = Writer::new(usize_of(bound.saturating_sub(room)));
        let mut from = 0;
        while let Some((at, paste)) = self.next(words, from, None) {
            writer.put(words.get(from..at).expect("literal before next marker")).expect("message measured");
            writer.put(&paste.text).expect("message measured");
            from = at.saturating_add(paste.marker.len());
        }
        writer.put(words.get(from..).expect("literal after markers")).expect("message measured");
        Ok(writer.finish())
    }

    fn measure(&self, words: &[u8], extra: Option<&Paste>, bound: u32) -> Measure {
        let mut measure = Measure { room: bound, over: 0 };
        let mut from = 0;
        while let Some((at, paste)) = self.next(words, from, extra) {
            measure.add(words.get(from..at).expect("literal before next marker"), None);
            measure.add(&paste.text, Some(paste.characters));
            from = at.saturating_add(paste.marker.len());
        }
        measure.add(words.get(from..).expect("literal after markers"), None);
        measure
    }

    fn next<'a>(&'a self, words: &[u8], mut from: usize, extra: Option<&'a Paste>) -> Option<(usize, &'a Paste)> {
        if self.0.is_empty() && extra.is_none() {
            return None;
        }
        while let Some(at) = bytes::find_from(words, MARK, from) {
            let rest = words.get(at..).expect("marker prefix found in words");
            if let Some(paste) = extra
                && rest.starts_with(&paste.marker)
            {
                return Some((at, paste));
            }
            for paste in &self.0 {
                if rest.starts_with(&paste.marker) {
                    return Some((at, paste));
                }
            }
            from = at.saturating_add(MARK.len());
        }
        None
    }
}

struct Measure {
    room: u32,
    over: u64,
}
impl Measure {
    fn add(&mut self, words: &[u8], characters: Option<u64>) {
        if words.len() <= usize_of(self.room) {
            self.room = self.room.saturating_sub(u32::try_from(words.len()).expect("fits the remaining room"));
        } else {
            let over = if let (0, Some(characters)) = (self.room, characters) {
                characters
            } else {
                composer::over(words, 0, self.room)
            };
            // An invalid suffix made only of continuation bytes still does not fit.
            self.over = self.over.saturating_add(over).max(1);
            self.room = 0;
        }
    }
}

fn normalize(text: &[u8]) -> Box<[u8]> {
    let pairs = bytes::count(text, b"\r\n", u32::MAX);
    let mut result = Writer::new(text.len().saturating_sub(usize_of(pairs)));
    let mut cr = false;
    for &byte in text {
        if !(cr && byte == b'\n') {
            let byte = if byte == b'\r' { b'\n' } else { byte };
            result.put(core::slice::from_ref(&byte)).expect("normalized paste measured");
        }
        cr = byte == b'\r';
    }
    result.finish()
}

#[must_use]
pub(crate) fn marker(number: u64, lines: u64) -> Box<[u8]> {
    bytes::concat(&[
        MARK,
        Decimal::of(number).as_bytes(),
        b" +",
        Decimal::of(lines).as_bytes(),
        if lines == 1 { b" line]" } else { b" lines]" },
    ])
}
