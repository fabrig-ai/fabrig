//! A process's output as text (temper/docs/design/client/pages/task-output.md, 5).
use alloc::boxed::Box;
use core::mem;
use jig_client::contract as c;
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

/// Decode with line identities, independent of the window's first page (task-output.md, 4–5).
#[must_use]
pub fn located_lines(records: &[c::OutputRecord]) -> Box<[LocatedLine]> {
    let mut window = Window {
        stdout: Prefix::empty(),
        stderr: Prefix::empty(),
        last_pipe: c::OutputPipe::Stdout,
        text: Text::new(records),
    };
    for record in records {
        match &record.part {
            c::OutputPart::Begin(_) => (),
            c::OutputPart::Chunk(chunk) => window.chunk(record.at, chunk),
            c::OutputPart::Gap(gap) => {
                window.boundary();
                window.text.add(record.at, Line::Gap { bytes: gap.bytes });
                window.text.start = record.at.saturating_add(gap.bytes);
            }
            c::OutputPart::End(end) => {
                window.boundary();
                window.text.add(record.at, Line::End(*end));
                return window.text.lines.into_boxed();
            }
        }
    }
    window.boundary();
    window.text.lines.into_boxed()
}

struct Window {
    stdout: Prefix,
    stderr: Prefix,
    last_pipe: c::OutputPipe,
    text: Text,
}

impl Window {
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
        let character = match prefix.push(byte) {
            Ok(character) => character,
            Err(()) if pending => {
                // The new byte broke an otherwise valid prefix. Replace only the
                // prefix, then read the new byte again as a possible start.
                self.text.character(pipe, char::REPLACEMENT_CHARACTER);
                prefix.push(byte).unwrap_or(Some(char::REPLACEMENT_CHARACTER))
            }
            Err(()) => Some(char::REPLACEMENT_CHARACTER),
        };
        if let Some(character) = character {
            self.text.character(pipe, character);
            if character == '\n' {
                self.text.start = at.saturating_add(1);
            }
        }
    }

    fn boundary(&mut self) {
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
}

const CONTINUATION_LOW: u8 = 0x80;
const CONTINUATION_HIGH: u8 = 0xbf;

struct Prefix {
    value: u32,
    remaining: u8,
    low: u8,
    high: u8,
}

impl Prefix {
    const fn empty() -> Self {
        Self { value: 0, remaining: 0, low: CONTINUATION_LOW, high: CONTINUATION_HIGH }
    }

    const fn pending(&self) -> bool {
        self.remaining != 0
    }

    // None needs more bytes. Err discards the prefix but not the new byte.
    fn push(&mut self, byte: u8) -> Result<Option<char>, ()> {
        if !self.pending() {
            return self.start(byte);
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

    fn start(&mut self, byte: u8) -> Result<Option<char>, ()> {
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
        *self = Self { value: u32::from(byte & mask), remaining, low, high };
        Ok(None)
    }

    fn flush(&mut self, text: &mut Text, pipe: c::OutputPipe) {
        if self.pending() {
            text.character(pipe, char::REPLACEMENT_CHARACTER);
            self.remaining = 0;
        }
    }
}

struct Text {
    lines: List<LocatedLine>,
    start: u64,
    runs: List<Run>,
    run: List<u8>,
    pipe: c::OutputPipe,
}

impl Text {
    fn new(records: &[c::OutputRecord]) -> Self {
        let mut bytes = 0u32;
        for record in records {
            match &record.part {
                c::OutputPart::Chunk(chunk) => {
                    let length = u32::try_from(chunk.bytes.len()).expect("a committed chunk's size fits a u32");
                    bytes = bytes.saturating_add(length);
                }
                c::OutputPart::Begin(_) | c::OutputPart::Gap(_) | c::OutputPart::End(_) => (),
            }
        }
        let count = u32::try_from(records.len()).expect("the process window's record count fits a u32");
        // Each run and text line uses at least one source byte; a gap or end
        // uses one record. The largest escape costs six bytes (e.g. \\u{7f}).
        Self {
            lines: List::with_capacity(bytes.saturating_add(count)),
            start: match records.first() {
                Some(record) => record.at,
                None => 0,
            },
            runs: List::with_capacity(bytes),
            run: List::with_capacity(bytes.saturating_mul(6)),
            pipe: c::OutputPipe::Stdout,
        }
    }

    fn character(&mut self, pipe: c::OutputPipe, character: char) {
        if character == '\n' {
            self.close(Some(pipe));
            return;
        }
        if self.pipe != pipe {
            self.finish_run();
            self.pipe = pipe;
        }
        if character.is_control() && character != '\t' {
            for escaped in character.escape_unicode() {
                self.put(escaped);
            }
        } else {
            self.put(character);
        }
    }

    fn put(&mut self, character: char) {
        let mut utf8 = [0; 4];
        for &byte in character.encode_utf8(&mut utf8).as_bytes() {
            self.run.push(byte).expect("escaped output uses at most six bytes per source byte");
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
        if line_feed.is_some() || !self.runs.is_empty() {
            let next = List::with_capacity(self.runs.capacity());
            let runs = mem::replace(&mut self.runs, next).into_boxed();
            self.add(self.start, Line::Text { runs, line_feed });
        }
    }

    fn add(&mut self, at: u64, line: Line) {
        self.lines.push(LocatedLine { at, line }).expect("each line uses at least one source byte or one record");
    }
}
