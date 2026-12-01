//! Whole-document grammar and table definitions (skein/docs/design/data/toml.md, 2, 3 and 6).

use alloc::boxed::Box;
use core::ops::Range;
use skein_lib::{Buffer, List, Stack, usize_of};

use crate::cursor::Cursor;
use crate::document::{Build, Stored, TableState, Text};
use crate::{Document, Limit, Limits, Refusal, Why, atom, string};

/// Reads one whole TOML 1.0 document under `limits`, or returns its first fault.
/// No input is retained by reference and no partial document is returned.
pub fn parse(input: &[u8], limits: &Limits) -> Result<Document, Refusal> {
    let (mut parser, input) = prepare(input, limits)?;
    parser.read(input, &[])?;
    Ok(parser.build.finish())
}

/// Keep the source of a TOML document except statements under the named root keys.
/// Keys are matched after decoding, including the first segment of a dotted path.
/// # Errors
/// The input does not parse within `limits`.
pub fn without_root_keys(input: &[u8], limits: &Limits, keys: &[&[u8]]) -> Result<Box<[u8]>, Refusal> {
    let (mut parser, source) = prepare(input, limits)?;
    let omitted = parser.read(source, keys)?;
    let mut out = Buffer::with_capacity(limits.input_bytes);
    let bom = input.len().saturating_sub(source.len());
    out.put(input.get(..bom).expect("prefix before the parsed document")).expect("the input fits its bound");
    let mut from = 0;
    for &Range { start, end } in &omitted {
        out.put(source.get(from..start).expect("statements in source order")).expect("the input fits its bound");
        from = end;
    }
    out.put(source.get(from..).expect("remaining source")).expect("the input fits its bound");
    Ok(out.to_boxed())
}

fn prepare<'a>(input: &'a [u8], limits: &Limits) -> Result<(Parser, &'a [u8]), Refusal> {
    if input.len() > usize_of(limits.input_bytes) {
        return Err(Refusal { line: 1, why: Why::Limit(Limit::InputBytes) });
    }
    let (cursor, input) = Cursor::new(input);
    Ok((Parser { cursor, build: Build::new(limits), frames: Stack::with_capacity(limits.depth) }, input))
}

#[derive(Clone, Copy)]
enum Path {
    Key,
    Header,
    ArrayHeader,
}

impl Path {
    const fn redefined(self) -> Why {
        match self {
            Self::Key => Why::KeyRedefined,
            Self::Header | Self::ArrayHeader => Why::TableRedefined,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    ArrayItem,
    ArrayTail,
    InlineFirst,
    InlineEntry,
    InlineTail,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    node: u32,
    phase: Phase,
}

struct Parser {
    cursor: Cursor,
    build: Build,
    frames: Stack<Frame>,
}

impl Parser {
    fn read(&mut self, input: &[u8], keys: &[&[u8]]) -> Result<List<Range<usize>>, Refusal> {
        let mut table = 0;
        let mut omit_table = false;
        let mut omitted = List::uncapped();
        // A statement reads at least one byte; one extra step checks the end.
        for _ in 0..=input.len() {
            self.cursor.trivia(input)?;
            if self.cursor.at == input.len() {
                self.cursor.end(input)?;
                return Ok(omitted);
            }
            let start = self.cursor.at;
            let omit = if self.cursor.eat(input, b'[') {
                let path = if self.cursor.eat(input, b'[') { Path::ArrayHeader } else { Path::Header };
                (table, omit_table) = self.path(input, 0, path, keys)?;
                omit_table
            } else {
                let (node, omit_key) = self.path(input, table, Path::Key, if table == 0 { keys } else { &[] })?;
                self.start_value(input, node)?;
                self.containers(input)?;
                omit_table || omit_key
            };
            self.cursor.statement_end(input)?;
            if omit {
                omitted.push(start..self.cursor.at).expect("one range per source statement");
            }
        }
        self.cursor.end(input)?;
        Ok(omitted)
    }

    fn path(&mut self, input: &[u8], mut parent: u32, path: Path, keys: &[&[u8]]) -> Result<(u32, bool), Refusal> {
        let mut depth = self.frames.len();
        let mut first_segment = true;
        let mut omit = false;
        for _ in self.cursor.at..=input.len() {
            self.cursor.horizontal(input);
            let line = self.cursor.line;
            let start = self.build.text.len();
            let Some(first) = self.cursor.peek(input) else { return Err(self.cursor.grammar(input)) };
            if !bare(first) && first != b'\'' && first != b'"' {
                return Err(self.cursor.grammar(input));
            }
            if depth == self.frames.capacity() {
                return Err(self.cursor.refuse(Why::Limit(Limit::Depth)));
            }
            depth = depth.saturating_add(1);
            let key = self.segment(input, start)?;
            if first_segment && !keys.is_empty() {
                omit = keys.contains(&key.in_buffer(&self.build.text));
                first_segment = false;
            }
            self.cursor.horizontal(input);
            let present = self.build.find(parent, key);
            if present.is_some() {
                // A later spelling of a segment already in the tree is scratch.
                self.build.text.truncate(start);
            }
            if self.cursor.eat(input, b'.') {
                parent = self.prefix(parent, path, key, line, present)?;
            } else {
                return Ok((self.end_path(input, parent, path, key, line, present)?, omit));
            }
        }
        Err(self.cursor.grammar(input))
    }

    fn segment(&mut self, input: &[u8], start: u32) -> Result<Text, Refusal> {
        if let Some(b'\'' | b'"') = self.cursor.peek(input) {
            return string::read(&mut self.cursor, input, &mut self.build.text, true);
        }
        for _ in self.cursor.at..input.len() {
            let Some(byte) = self.cursor.peek(input) else { break };
            if !bare(byte) {
                break;
            }
            self.cursor.take(input)?;
            self.build.text.push(byte).expect("bare keys occupy at most their admitted input bytes");
        }
        Ok(Text::since(start, &self.build.text))
    }

    fn prefix(&mut self, parent: u32, path: Path, key: Text, line: u64, present: Option<u32>) -> Result<u32, Refusal> {
        let Some(node) = present else {
            let table = match path {
                Path::Key => TableState::Dotted,
                Path::Header | Path::ArrayHeader => TableState::Implicit,
            };
            return self.append(parent, key, line, Stored::Table(table));
        };
        let kind = self.build.kind(node);
        match path {
            Path::Key => match kind.table() {
                Some(TableState::Dotted) => Ok(node),
                Some(TableState::Implicit) => {
                    self.build.set_kind(node, Stored::Table(TableState::Dotted));
                    Ok(node)
                }
                Some(TableState::Root | TableState::Header | TableState::Inline) | None => {
                    Err(Refusal { line, why: path.redefined() })
                }
            },
            Path::Header | Path::ArrayHeader => match kind {
                Stored::Table(TableState::Implicit | TableState::Header | TableState::Dotted) => Ok(node),
                Stored::ArrayOfTables => Ok(self.build.last(node)),
                Stored::Table(TableState::Root | TableState::Inline)
                | Stored::Pending
                | Stored::String(_)
                | Stored::Integer { .. }
                | Stored::Float(_)
                | Stored::Boolean(_)
                | Stored::DateTime { .. }
                | Stored::Array => Err(Refusal { line, why: path.redefined() }),
            },
        }
    }

    fn end_path(
        &mut self,
        input: &[u8],
        parent: u32,
        path: Path,
        key: Text,
        line: u64,
        present: Option<u32>,
    ) -> Result<u32, Refusal> {
        let redefined = Refusal { line, why: path.redefined() };
        match path {
            Path::Key => {
                self.cursor.need(input, b'=')?;
                if present.is_some() {
                    return Err(redefined);
                }
                self.append(parent, key, line, Stored::Pending)
            }
            Path::Header => {
                self.cursor.need(input, b']')?;
                let Some(node) = present else {
                    return self.append(parent, key, line, Stored::Table(TableState::Header));
                };
                if self.build.kind(node).table() != Some(TableState::Implicit) {
                    return Err(redefined);
                }
                self.build.set_kind(node, Stored::Table(TableState::Header));
                self.build.set_line(node, line);
                Ok(node)
            }
            Path::ArrayHeader => {
                self.cursor.need(input, b']')?;
                self.cursor.need(input, b']')?;
                let array = if let Some(node) = present {
                    match self.build.kind(node) {
                        Stored::ArrayOfTables => node,
                        Stored::Table(_)
                        | Stored::Pending
                        | Stored::String(_)
                        | Stored::Integer { .. }
                        | Stored::Float(_)
                        | Stored::Boolean(_)
                        | Stored::DateTime { .. }
                        | Stored::Array => return Err(redefined),
                    }
                } else {
                    self.append(parent, key, line, Stored::ArrayOfTables)?
                };
                self.append(array, Text::EMPTY, line, Stored::Table(TableState::Header))
            }
        }
    }

    fn append(&mut self, parent: u32, key: Text, line: u64, kind: Stored) -> Result<u32, Refusal> {
        self.build.append(parent, key, line, kind).ok_or(Refusal { line, why: Why::Limit(Limit::Entries) })
    }

    fn start_value(&mut self, input: &[u8], node: u32) -> Result<(), Refusal> {
        self.cursor.horizontal(input);
        self.build.set_line(node, self.cursor.line);
        let kind = match self.cursor.peek(input) {
            Some(b'[') => {
                self.open(input, node, b'[', Phase::ArrayItem)?;
                Stored::Array
            }
            Some(b'{') => {
                self.open(input, node, b'{', Phase::InlineFirst)?;
                Stored::Table(TableState::Inline)
            }
            Some(b'\'' | b'"') => Stored::String(string::read(&mut self.cursor, input, &mut self.build.text, false)?),
            Some(_) | None => atom::read(&mut self.cursor, input, &mut self.build.text)?,
        };
        self.build.set_kind(node, kind);
        Ok(())
    }

    fn open(&mut self, input: &[u8], node: u32, byte: u8, phase: Phase) -> Result<(), Refusal> {
        let refusal = self.cursor.refuse(Why::Limit(Limit::Depth));
        self.frames.push(Frame { node, phase }).or(Err(refusal))?;
        self.cursor.need(input, byte)
    }

    fn close(&mut self) {
        self.frames.pop().expect("closing the current frame");
    }

    fn phase(&mut self, phase: Phase) {
        self.frames.top_mut().expect("changing the current frame").phase = phase;
    }

    // Every iteration with a frame either consumes at least one byte or
    // refuses. A value that opens a container pushes rather than recursing.
    fn containers(&mut self, input: &[u8]) -> Result<(), Refusal> {
        for _ in self.cursor.at..=input.len() {
            let Some(&frame) = self.frames.top() else { return Ok(()) };
            match frame.phase {
                Phase::ArrayItem => {
                    self.cursor.trivia(input)?;
                    if self.cursor.eat(input, b']') {
                        self.close();
                    } else {
                        match self.cursor.peek(input) {
                            Some(
                                b'[' | b'{' | b'\'' | b'"' | b't' | b'f' | b'i' | b'n' | b'+' | b'-' | b'0'..=b'9',
                            ) => {}
                            Some(_) | None => return Err(self.cursor.grammar(input)),
                        }
                        let node = self.append(frame.node, Text::EMPTY, self.cursor.line, Stored::Pending)?;
                        self.phase(Phase::ArrayTail);
                        self.start_value(input, node)?;
                    }
                }
                Phase::ArrayTail => {
                    self.cursor.trivia(input)?;
                    if self.cursor.eat(input, b']') {
                        self.close();
                    } else {
                        self.cursor.need(input, b',')?;
                        self.phase(Phase::ArrayItem);
                    }
                }
                Phase::InlineFirst | Phase::InlineEntry => {
                    self.cursor.horizontal(input);
                    if is_inline_first(frame.phase) && self.cursor.eat(input, b'}') {
                        self.close();
                    } else {
                        let (node, _) = self.path(input, frame.node, Path::Key, &[])?;
                        self.phase(Phase::InlineTail);
                        self.start_value(input, node)?;
                    }
                }
                Phase::InlineTail => {
                    self.cursor.horizontal(input);
                    if self.cursor.eat(input, b'}') {
                        self.close();
                    } else {
                        self.cursor.need(input, b',')?;
                        self.phase(Phase::InlineEntry);
                    }
                }
            }
        }
        Err(self.cursor.grammar(input))
    }
}

const fn is_inline_first(phase: Phase) -> bool {
    match phase {
        Phase::InlineFirst => true,
        Phase::ArrayItem | Phase::ArrayTail | Phase::InlineEntry | Phase::InlineTail => false,
    }
}

const fn bare(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}
