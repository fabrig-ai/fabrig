//! Best-effort side projection (skein/docs/design/data/json.md, 5.1). The tokenizer still
//! checks the entire value; only direct array entries and their two fields can
//! contribute. The mandatory walk sees an empty array, never these records.
use super::{Limits, Supplement};
use crate::Token;
use alloc::boxed::Box;
use core::mem;
use skein_lib::{List, bytes, len_u64, sha256, usize_of};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    None,
    Tag,
    Text,
}

#[derive(Debug)]
struct Entry {
    field: Field,
    seen: u8,
    typed: bool,
    duplicate: bool,
    text: Box<[u8]>,
}

impl Entry {
    fn new() -> Entry {
        Entry { field: Field::None, seen: 0, typed: false, duplicate: false, text: Box::new([]) }
    }
}

#[derive(Debug)]
enum Policy {
    Keep,
    Exclude(Box<Needle>),
    Omit,
}

// A rolling prefilter avoids hashing every possible window. Confirm hits
// against the full-length SHA-256 digest; keep neither raw bytes nor prefixes.
struct Needle {
    width: usize,
    roll: u64,
    front: u64,
    digest: [u8; 32],
}

impl core::fmt::Debug for Needle {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.debug_struct("Needle").finish_non_exhaustive()
    }
}

enum Check {
    Clear,
    Match,
    Unchecked,
}

const BASE: u64 = 0x100_0000_01b3;

fn extend(roll: u64, byte: u8) -> u64 {
    // Polynomial arithmetic modulo 2^64, not a byte count.
    roll.wrapping_mul(BASE).wrapping_add(u64::from(byte))
}

fn fingerprint(text: &[u8]) -> u64 {
    let mut roll = 0;
    for &byte in text {
        roll = extend(roll, byte);
    }
    roll
}

impl Needle {
    fn new(needle: &[u8], width: u32) -> Needle {
        Needle {
            width: usize_of(width),
            roll: fingerprint(needle),
            front: BASE.wrapping_pow(width.checked_sub(1).expect("nonempty pattern")),
            digest: sha256::digest(needle),
        }
    }

    fn check(&self, text: &[u8]) -> Check {
        let Some(first) = text.get(..self.width) else { return Check::Clear };
        let mut roll = fingerprint(first);
        let mut tail = text.get(self.width..).expect("first window fit").iter();
        // Bound confirmation work even for peer-chosen prefilter collisions.
        // If a remaining window cannot be checked, omit the supplement.
        let mut room = text.len();
        for window in text.windows(self.width) {
            if roll == self.roll {
                let Some(left) = room.checked_sub(self.width) else { return Check::Unchecked };
                room = left;
                if sha256::digest(window) == self.digest {
                    return Check::Match;
                }
            }
            if let Some(&byte) = tail.next() {
                let outgoing = u64::from(*window.first().expect("nonempty window"));
                roll = extend(roll.wrapping_sub(outgoing.wrapping_mul(self.front)), byte);
            }
        }
        Check::Clear
    }
}

#[derive(Debug)]
pub(super) struct Capture {
    spec: Option<&'static Supplement>,
    depth: u32,
    array: bool,
    clipped: bool,
    policy: Policy,
    entry: Option<Entry>,
    joined: List<u8>,
}

fn capacity(spec: Option<&Supplement>, limits: &Limits) -> u32 {
    match spec {
        Some(spec) => spec.bytes.min(limits.text).min(limits.tokenizer.string),
        None => 0,
    }
}

pub(super) fn bound(spec: Option<&Supplement>, limits: &Limits) -> u64 {
    // One joined buffer and one tentative entry, or a joined buffer being
    // handed up. The tokenizer's current token is priced by the collector.
    u64::from(capacity(spec, limits)).checked_mul(2).expect("u32 capacity times two")
}

impl Capture {
    pub fn new(spec: Option<&'static Supplement>, limits: &Limits) -> Capture {
        Capture {
            spec: None,
            depth: 0,
            array: false,
            clipped: false,
            policy: Policy::Keep,
            entry: None,
            joined: List::with_capacity(capacity(spec, limits)),
        }
    }

    pub fn exclude(&mut self, value: &[u8], room: u64) {
        self.policy = match u32::try_from(value.len()) {
            // No accepted entry can contain a longer pattern.
            Ok(0) => Policy::Keep,
            Ok(width) if width <= self.joined.capacity() => {
                if room < len_u64(size_of::<Needle>()) {
                    Policy::Omit
                } else {
                    Policy::Exclude(Box::new(Needle::new(value, width)))
                }
            }
            Ok(_) | Err(_) => Policy::Keep,
        };
    }

    pub fn disable(&mut self) -> bool {
        let admitted = match mem::replace(&mut self.policy, Policy::Omit) {
            Policy::Keep | Policy::Exclude(_) => true,
            Policy::Omit => false,
        };
        self.clipped = true;
        self.entry = None;
        self.joined.clear();
        admitted
    }

    pub fn begin(&mut self, spec: &'static Supplement) {
        self.reset();
        self.spec = Some(spec);
    }

    pub fn reset(&mut self) {
        self.spec = None;
        self.depth = 0;
        self.array = false;
        self.clipped = match self.policy {
            Policy::Omit => true,
            Policy::Keep | Policy::Exclude(_) => false,
        };
        self.entry = None;
        self.joined.clear();
    }

    pub fn take(&mut self) -> Box<[u8]> {
        let capacity = self.joined.capacity();
        mem::replace(&mut self.joined, List::with_capacity(capacity)).into_boxed()
    }

    pub fn demand(&self) -> u32 {
        // Request no text once the lane is full. Nested fields never earn a
        // box, even before exhaustion, unless the whole-value lane needs one.
        if self.depth != 2 || self.clipped || self.joined.room() == 0 {
            return 0;
        }
        let Some(entry) = &self.entry else { return 0 };
        if entry.duplicate {
            return 0;
        }
        let spec = self.spec.expect("active supplement");
        match entry.field {
            Field::None => u32::try_from(spec.tag.len().max(spec.text.len())).expect("static key length"),
            Field::Tag => u32::try_from(spec.value.len()).expect("static tag length"),
            Field::Text => self.joined.capacity(),
        }
    }

    pub fn long(&mut self) -> bool {
        if self.depth == 2
            && let Some(entry) = &mut self.entry
        {
            entry.field = Field::None;
        }
        self.depth == 0
    }

    /// True when the tokenizer has finished the entire field value.
    pub fn token(&mut self, token: &Token) -> bool {
        if self.depth == 0 {
            match token {
                Token::ArrayStart => self.array = true,
                Token::ObjectStart => self.array = false,
                Token::Key(_) | Token::ObjectEnd | Token::ArrayEnd => unreachable!("supplement object member"),
                Token::String(_) | Token::Number(_) | Token::True | Token::False | Token::Null => return true,
            }
            self.depth = 1;
            return false;
        }
        if self.depth == 2
            && let Some(entry) = &mut self.entry
        {
            let spec = self.spec.expect("active supplement");
            match token {
                Token::Key(key) if key.as_ref() == spec.tag => {
                    entry.duplicate |= entry.seen & 1 != 0;
                    entry.seen |= 1;
                    entry.field = Field::Tag;
                }
                Token::Key(key) if key.as_ref() == spec.text => {
                    entry.duplicate |= entry.seen & 2 != 0;
                    entry.seen |= 2;
                    entry.field = Field::Text;
                }
                Token::String(text) => {
                    match entry.field {
                        Field::Tag => entry.typed = text.as_ref() == spec.value,
                        Field::Text if text.len() <= usize_of(self.joined.capacity()) => entry.text.clone_from(text),
                        Field::Text | Field::None => {}
                    }
                    entry.field = Field::None;
                }
                Token::Key(_)
                | Token::ObjectStart
                | Token::ObjectEnd
                | Token::ArrayStart
                | Token::ArrayEnd
                | Token::Number(_)
                | Token::True
                | Token::False
                | Token::Null => entry.field = Field::None,
            }
        }
        match token {
            Token::ObjectStart => {
                if self.array && self.depth == 1 && !self.clipped && self.joined.room() != 0 {
                    self.entry = Some(Entry::new());
                }
                self.depth = self.depth.checked_add(1).expect("tokenizer checked depth");
            }
            Token::ArrayStart => self.depth = self.depth.checked_add(1).expect("tokenizer checked depth"),
            Token::ObjectEnd | Token::ArrayEnd => {
                self.depth = self.depth.checked_sub(1).expect("tokenizer checked depth");
                if self.depth == 1
                    && let Some(entry) = self.entry.take()
                    && entry.typed
                    && !entry.duplicate
                    && !entry.text.is_empty()
                {
                    self.append(&entry.text);
                }
            }
            Token::Key(_) | Token::String(_) | Token::Number(_) | Token::True | Token::False | Token::Null => {}
        }
        self.depth == 0
    }

    fn append(&mut self, text: &[u8]) {
        let checked = match &self.policy {
            Policy::Keep => Check::Clear,
            Policy::Exclude(needle) => needle.check(text),
            Policy::Omit => Check::Unchecked,
        };
        match checked {
            Check::Clear => {}
            Check::Match => {
                self.joined.clear();
                self.clipped = true;
                return;
            }
            Check::Unchecked => {
                self.disable();
                return;
            }
        }
        let separator = u32::from(!self.joined.is_empty());
        let room = usize_of(self.joined.room().saturating_sub(separator));
        let prefix = bytes::utf8_prefix(text, room);
        if !prefix.is_empty() {
            if separator != 0 {
                self.joined.push(b'\n').expect("measured separator");
            }
            for &byte in prefix {
                self.joined.push(byte).expect("measured UTF-8 prefix");
            }
        }
        self.clipped = prefix.len() < text.len();
    }
}
