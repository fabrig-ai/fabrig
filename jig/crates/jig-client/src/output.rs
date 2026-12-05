//! A process's output as text (jig/docs/design/client/domain/client/helpers.md, 7).
use crate::contract as c;
use alloc::boxed::Box;
use core::mem;
use skein_lib::List;

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text {
        runs: Box<[Run]>,
        /// The pipe that closed this line, if it ended with a line feed.
        line_feed: Option<c::OutputPipe>,
    },
    Gap {
        bytes: u64,
    },
    End(c::OutputEnd),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    pub pipe: c::OutputPipe,
    /// Decoded UTF-8 with controls escaped, without a line feed.
    pub text: Box<[u8]>,
}

/// A decoded line and its stream offset, for keeping the reader's place as pages move.
#[derive(Debug, PartialEq, Eq)]
pub struct LocatedLine {
    pub at: u64,
    pub line: Line,
}

/// Decode one process's window of committed records in stream order.
#[must_use]
pub fn lines(records: &[c::OutputRecord]) -> Box<[Line]> {
    let located = located_lines(records);
    let count = u32::try_from(located.len()).expect("the decoded line count fits a u32");
    let mut lines = List::with_capacity(count);
    for LocatedLine { line, .. } in located {
        lines.push(line).expect("one line for each located line");
    }
    lines.into_boxed()
}

/// Decode consecutive records, giving the source offset of each line.
#[must_use]
pub fn located_lines(records: &[c::OutputRecord]) -> Box<[LocatedLine]> {
    let Some(first) = records.first() else { return Box::default() };
    let mut decoder = Decoder::new(first.at, u32::MAX);
    for record in records {
        if decoder.record(record) {
            break;
        }
    }
    decoder.seal();
    let mut lines = List::with_capacity(decoder.text.lines.len());
    for decoded in decoder.take_lines().into_boxed() {
        lines.push(decoded.located).expect("one line for each decoded line");
    }
    lines.into_boxed()
}

/// One line from a forward decoder, with enough context to replay it.
#[derive(Debug)]
pub struct DecodedLine {
    pub located: LocatedLine,
    /// A replay must start no later than this source byte. A pipe's pending
    /// UTF-8 bytes can precede a feed from the other pipe.
    pub restart: u64,
    /// The decoder kept only a prefix of this line's text.
    pub cut: bool,
}

/// Decode consecutive records a page at a time without flushing at page edges.
#[derive(Debug)]
pub struct Decoder {
    stdout: Prefix,
    stderr: Prefix,
    last_pipe: c::OutputPipe,
    text: Text,
}

impl Decoder {
    /// Keep up to `line_bytes` of decoded text per line. Continue reading the
    /// rest of a cut line so its pipes and the next line's offset stay exact.
    #[must_use]
    pub fn new(first: u64, line_bytes: u32) -> Self {
        Self {
            stdout: Prefix::empty(),
            stderr: Prefix::empty(),
            last_pipe: c::OutputPipe::Stdout,
            text: Text::new(first, line_bytes),
        }
    }

    /// Accept a record, returning true at End. Do not feed records after End.
    pub fn record(&mut self, record: &c::OutputRecord) -> bool {
        match &record.part {
            c::OutputPart::Begin(_) => (),
            c::OutputPart::Chunk(chunk) => self.chunk(record.at, chunk),
            c::OutputPart::Gap(gap) => {
                self.seal();
                self.text.add(record.at, record.at, Line::Gap { bytes: gap.bytes });
                self.text.next(record.at.saturating_add(gap.bytes), record.at.saturating_add(gap.bytes));
            }
            c::OutputPart::End(end) => {
                self.seal();
                self.text.add(record.at, record.at, Line::End(*end));
                return true;
            }
        }
        false
    }

    /// Finish a window without an End record. Any trailing text has no feed.
    pub fn seal(&mut self) {
        // If both pipes have an incomplete character, replace them in the
        // order of their last bytes.
        match self.last_pipe {
            c::OutputPipe::Stdout => {
                self.stderr.flush(&mut self.text, c::OutputPipe::Stderr);
                self.stdout.flush(&mut self.text, c::OutputPipe::Stdout);
            }
            c::OutputPipe::Stderr => {
                self.stdout.flush(&mut self.text, c::OutputPipe::Stdout);
                self.stderr.flush(&mut self.text, c::OutputPipe::Stderr);
            }
        }
        self.text.close(None);
    }

    /// Move out the completed lines, leaving any line in progress alone.
    pub fn take_lines(&mut self) -> List<DecodedLine> {
        mem::replace(&mut self.text.lines, List::uncapped())
    }

    fn chunk(&mut self, mut at: u64, chunk: &c::OutputChunk) {
        let mut bytes = chunk.bytes.as_ref();
        for run in chunk.runs.as_slice() {
            let Some((part, rest)) = bytes.split_at_checked(skein_lib::length::usize_of(run.length)) else { break };
            bytes = rest;
            if !part.is_empty() {
                self.last_pipe = run.pipe;
            }
            for &byte in part {
                self.byte(at, run.pipe, byte);
                at = at.saturating_add(1);
            }
        }
    }

    fn byte(&mut self, at: u64, pipe: c::OutputPipe, byte: u8) {
        let prefix = match pipe {
            c::OutputPipe::Stdout => &mut self.stdout,
            c::OutputPipe::Stderr => &mut self.stderr,
        };
        let pending = prefix.pending();
        let character = match prefix.push(at, byte) {
            Ok(character) => character,
            Err(()) if pending => {
                // The new byte broke an otherwise valid prefix. Replace only the
                // prefix, then read the new byte again as a possible start.
                self.text.character(pipe, char::REPLACEMENT_CHARACTER);
                prefix.push(at, byte).unwrap_or(Some(char::REPLACEMENT_CHARACTER))
            }
            Err(()) => Some(char::REPLACEMENT_CHARACTER),
        };
        if let Some(character) = character {
            self.text.character(pipe, character);
            if character == '\n' {
                let next = at.saturating_add(1);
                self.text.next(next, self.stdout.restart(next).min(self.stderr.restart(next)));
            }
        }
    }
}

const CONTINUATION_LOW: u8 = 0x80;
const CONTINUATION_HIGH: u8 = 0xbf;

#[derive(Debug)]
struct Prefix {
    at: u64,
    value: u32,
    remaining: u8,
    low: u8,
    high: u8,
}

impl Prefix {
    const fn empty() -> Self {
        Self { at: 0, value: 0, remaining: 0, low: CONTINUATION_LOW, high: CONTINUATION_HIGH }
    }

    const fn pending(&self) -> bool {
        self.remaining != 0
    }

    fn restart(&self, next: u64) -> u64 {
        if self.pending() { self.at } else { next }
    }

    // None needs more bytes. Err discards the prefix but not the new byte.
    fn push(&mut self, at: u64, byte: u8) -> Result<Option<char>, ()> {
        if !self.pending() {
            return self.start(at, byte);
        }
        if byte < self.low || byte > self.high {
            self.remaining = 0;
            return Err(());
        }
        self.value = (self.value << 6u32) | u32::from(byte & 0x3f);
        self.remaining = self.remaining.checked_sub(1).expect("the pending prefix needs this byte");
        self.low = CONTINUATION_LOW;
        self.high = CONTINUATION_HIGH;
        if self.pending() {
            Ok(None)
        } else {
            Ok(Some(char::from_u32(self.value).expect("validated UTF-8 encodes one scalar")))
        }
    }

    fn start(&mut self, at: u64, byte: u8) -> Result<Option<char>, ()> {
        // E0 and F0 rule out overlong encodings, ED surrogates, and F4
        // values above U+10FFFF. Later continuation bytes share one range.
        let (remaining, mask, low, high) = match byte {
            0x00..=0x7f => return Ok(Some(char::from(byte))),
            0xc2..=0xdf => (1, 0x1f, CONTINUATION_LOW, CONTINUATION_HIGH),
            0xe0 => (2, 0x0f, 0xa0, CONTINUATION_HIGH),
            0xe1..=0xec | 0xee..=0xef => (2, 0x0f, CONTINUATION_LOW, CONTINUATION_HIGH),
            0xed => (2, 0x0f, CONTINUATION_LOW, 0x9f),
            0xf0 => (3, 0x07, 0x90, CONTINUATION_HIGH),
            0xf1..=0xf3 => (3, 0x07, CONTINUATION_LOW, CONTINUATION_HIGH),
            0xf4 => (3, 0x07, CONTINUATION_LOW, 0x8f),
            0x80..=0xc1 | 0xf5..=0xff => return Err(()),
        };
        *self = Self { at, value: u32::from(byte & mask), remaining, low, high };
        Ok(None)
    }

    fn flush(&mut self, text: &mut Text, pipe: c::OutputPipe) {
        if self.pending() {
            text.character(pipe, char::REPLACEMENT_CHARACTER);
            self.remaining = 0;
        }
    }
}

#[derive(Debug)]
struct Text {
    lines: List<DecodedLine>,
    start: u64,
    restart: u64,
    runs: List<Run>,
    run: List<u8>,
    pipe: c::OutputPipe,
    limit: u32,
    room: u32,
    cut: bool,
}

impl Text {
    fn new(first: u64, limit: u32) -> Self {
        Self {
            lines: List::uncapped(),
            start: first,
            restart: first,
            runs: List::with_capacity(limit),
            run: List::with_capacity(limit),
            pipe: c::OutputPipe::Stdout,
            limit,
            room: limit,
            cut: false,
        }
    }

    fn next(&mut self, at: u64, restart: u64) {
        self.start = at;
        self.restart = restart;
    }

    fn character(&mut self, pipe: c::OutputPipe, character: char) {
        if character == '\n' {
            self.close(Some(pipe));
            return;
        }
        if self.cut {
            return;
        }
        if self.pipe != pipe {
            self.finish_run();
            self.pipe = pipe;
        }
        if character.is_control() && character != '\t' {
            let escape = character.escape_unicode();
            let width = u32::try_from(escape.len()).expect("one character escape");
            if self.spend(width) {
                for escaped in escape {
                    let mut byte = [0; 4];
                    self.put(escaped.encode_utf8(&mut byte).as_bytes());
                }
            }
        } else {
            let mut utf8 = [0; 4];
            let bytes = character.encode_utf8(&mut utf8).as_bytes();
            if self.spend(u32::try_from(bytes.len()).expect("one UTF-8 character")) {
                self.put(bytes);
            }
        }
    }

    fn spend(&mut self, width: u32) -> bool {
        let Some(room) = self.room.checked_sub(width) else {
            self.cut = true;
            return false;
        };
        self.room = room;
        true
    }

    fn put(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.run.push(byte).expect("decoded bytes fit the line's room");
        }
    }

    fn finish_run(&mut self) {
        if !self.run.is_empty() {
            let text = self.run.to_boxed();
            self.runs.push(Run { pipe: self.pipe, text }).expect("each run uses at least one source byte");
            self.run.clear();
        }
    }

    fn close(&mut self, line_feed: Option<c::OutputPipe>) {
        self.finish_run();
        if line_feed.is_some() || !self.runs.is_empty() || self.cut {
            let next = List::with_capacity(self.runs.capacity());
            let runs = mem::replace(&mut self.runs, next).into_boxed();
            self.add(self.start, self.restart, Line::Text { runs, line_feed });
            self.room = self.limit;
            self.cut = false;
        }
    }

    fn add(&mut self, at: u64, restart: u64, line: Line) {
        let located = LocatedLine { at, line };
        self.lines.push(DecodedLine { located, restart, cut: self.cut }).expect("window line count fits a u32");
    }
}
