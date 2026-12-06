//! Call arguments for the work line (temper/docs/design/client/pages/README.md).
use alloc::boxed::Box;
use skein_json::{
    Document, Kind, Token,
    tokenizer::{Event, Feed, Request},
};
use skein_lib::Writer;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Touched {
    Doc { topic: Box<[u8]>, from: Option<u64> },
    Search { words: Box<[u8]> },
    Inventory,
    Setting { kind: Box<[u8]>, number: Option<u64> },
    SettingHistory,
    Deliver { title: Option<Box<[u8]>>, offer: bool },
    Task { number: Option<u64>, argument: Option<Box<[u8]>> },
    Other { argument: Option<Box<[u8]>> },
}
#[must_use]
pub fn touched(tool: &[u8], input: &[u8]) -> Touched {
    if tool == b"propose_settings" {
        return Touched::Other { argument: None };
    }
    if tool == b"deliver" {
        return deliver(input);
    }
    let Some(doc) = parse(input) else {
        let argument = first_member(input);
        return if tool == b"read_task" {
            Touched::Task { number: None, argument }
        } else {
            Touched::Other { argument }
        };
    };
    if tool == b"read_docs" {
        if let Some(words) = string(&doc, 0, b"search") {
            return Touched::Search { words: bounded(words) };
        }
        if let Some(topic) = string(&doc, 0, b"topic") {
            return Touched::Doc { topic: bounded(topic), from: number(&doc, 0, b"from") };
        }
    }
    if tool == b"settings" {
        if let Some(setting) = doc.member(0, b"setting")
            && let Some(kind) = string(&doc, setting, b"kind")
        {
            return Touched::Setting { kind: bounded(kind), number: number(&doc, setting, b"number") };
        }
        if let Some(history) = doc.member(0, b"history")
            && let Some(token) = doc.token(history)
            && token.kind != Kind::False
            && token.kind != Kind::Null
        {
            return Touched::SettingHistory;
        }
        return Touched::Inventory;
    }
    let argument = doc_argument(&doc);
    if tool == b"read_task" {
        Touched::Task { number: number(&doc, 0, b"task"), argument }
    } else {
        Touched::Other { argument }
    }
}

fn doc_argument(doc: &Document) -> Option<Box<[u8]>> {
    let mut cursor = 1;
    for _step in 0..doc.len() {
        let Some(key) = doc.token(cursor) else { break };
        if key.kind != Kind::Key {
            break;
        }
        let Some(value) = cursor.checked_add(1) else { break };
        let Some(token) = doc.token(value) else { break };
        if token.kind == Kind::String {
            return Some(bounded(first_line(doc.text(token)?)));
        }
        if token.kind == Kind::Number {
            let key = doc.text(key).unwrap_or(b"");
            let value = doc.text(token).unwrap_or(b"");
            return Some(number_argument(key, value));
        }
        let Some(end) = doc.value_end(value) else { break };
        cursor = end;
    }
    None
}
/// The body of a note in the role's own scope, when reading its expanded call.
#[must_use]
pub fn status_note_body(input: &[u8], project: u32, task: u64) -> Option<Box<[u8]>> {
    let doc = parse(input)?;
    if string(&doc, 0, b"description")? != b"now" {
        return None;
    }
    let scope = doc.member(0, b"scope")?;
    if string(&doc, scope, b"kind")? != b"goal"
        || number(&doc, scope, b"project")? != u64::from(project)
        || number(&doc, scope, b"goal")? != task
    {
        return None;
    }
    Some(string(&doc, 0, b"body")?.into())
}

// Read only the direct members of fields. Keep a closed title even when the input ends inside the body.
fn deliver(input: &[u8]) -> Touched {
    let mut title = None;
    let mut offer = false;
    if let Some(mut feed) = input_feed(input)
        && open_fields(&mut feed, input.len())
    {
        let mut depth = 1_u32;
        let mut title_key = false;
        for _step in 0..input.len() {
            match feed.answer(Request::Next) {
                Event::Token(Token::Key(key)) if depth == 1 => {
                    if key.as_ref() == b"title" {
                        title_key = true;
                        continue;
                    }
                    if !skip_member(&mut feed) {
                        break;
                    }
                    offer |= key.as_ref() == b"way";
                }
                Event::Token(Token::String(text)) if title_key => title = Some(bounded(first_line(&text))),
                Event::Token(Token::ObjectStart | Token::ArrayStart) => depth = depth.saturating_add(1),
                Event::Token(Token::ObjectEnd | Token::ArrayEnd) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                Event::Token(_) => (),
                Event::Long(_) | Event::Skipped(_) | Event::Done | Event::Failed(_) | Event::Closed => break,
            }
            title_key = false;
        }
    }
    Touched::Deliver { title, offer }
}

fn open_fields(feed: &mut Feed<'_>, steps: usize) -> bool {
    if !open_object(feed) {
        return false;
    }
    for _step in 0..steps {
        let key = match feed.answer(Request::Next) {
            Event::Token(Token::Key(key)) => key,
            Event::Token(_) | Event::Long(_) | Event::Skipped(_) | Event::Done | Event::Failed(_) | Event::Closed => {
                return false;
            }
        };
        if key.as_ref() == b"fields" {
            return open_object(feed);
        }
        if !skip_member(feed) {
            return false;
        }
    }
    false
}

fn open_object(feed: &mut Feed<'_>) -> bool {
    match feed.answer(Request::Next) {
        Event::Token(Token::ObjectStart) => true,
        Event::Token(_) | Event::Long(_) | Event::Skipped(_) | Event::Done | Event::Failed(_) | Event::Closed => false,
    }
}

fn skip_member(feed: &mut Feed<'_>) -> bool {
    match feed.answer(Request::Skip) {
        Event::Skipped(_) => true,
        Event::Token(_) | Event::Long(_) | Event::Done | Event::Failed(_) | Event::Closed => false,
    }
}

fn input_feed(input: &[u8]) -> Option<Feed<'_>> {
    let length = u32::try_from(input.len()).ok()?;
    if length == u32::MAX {
        return None;
    }
    Some(Feed::new(
        input,
        &skein_json::tokenizer::Limits { depth: 16, string: length, number: length, chunk: 256, length },
    ))
}

fn first_member(input: &[u8]) -> Option<Box<[u8]>> {
    let mut feed = input_feed(input)?;
    if !open_object(&mut feed) {
        return None;
    }
    let key = match feed.answer(Request::Next) {
        Event::Token(Token::Key(key)) => key,
        Event::Token(_) | Event::Long(_) | Event::Skipped(_) | Event::Done | Event::Failed(_) | Event::Closed => {
            return None;
        }
    };
    match feed.answer(Request::Next) {
        Event::Token(Token::String(text)) => Some(bounded(first_line(&text))),
        Event::Token(Token::Number(value)) => Some(number_argument(&key, &value)),
        Event::Token(
            Token::ObjectStart
            | Token::ObjectEnd
            | Token::ArrayStart
            | Token::ArrayEnd
            | Token::Key(_)
            | Token::True
            | Token::False
            | Token::Null,
        )
        | Event::Long(_)
        | Event::Skipped(_)
        | Event::Done
        | Event::Failed(_)
        | Event::Closed => None,
    }
}
fn number_argument(key: &[u8], value: &[u8]) -> Box<[u8]> {
    let mut argument = Writer::new(
        key.len().checked_add(value.len()).expect("input bounds joined text").checked_add(1).expect("separator fits"),
    );
    argument.put(key).expect("key fits");
    argument.put(b" ").expect("separator fits");
    argument.put(value).expect("number fits");
    bounded(&argument.finish())
}
fn parse(input: &[u8]) -> Option<Document> {
    let length = u32::try_from(input.len()).ok()?;
    if length == u32::MAX {
        return None;
    }
    skein_json::parse(
        input,
        &skein_json::tokenizer::Limits { depth: 16, string: length, number: length, chunk: 256, length },
        &skein_json::document::Limits { tokens: length, text: length },
    )
    .ok()
}
fn string<'a>(doc: &'a Document, object: u32, key: &[u8]) -> Option<&'a [u8]> {
    let token = doc.token(doc.member(object, key)?)?;
    if token.kind == Kind::String { doc.text(token) } else { None }
}
fn number(doc: &Document, object: u32, key: &[u8]) -> Option<u64> {
    let token = doc.token(doc.member(object, key)?)?;
    if token.kind != Kind::Number {
        return None;
    }
    let mut number = 0_u64;
    for byte in doc.text(token)? {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
    }
    Some(number)
}
fn bounded(bytes: &[u8]) -> Box<[u8]> {
    let mut end = bytes.len().min(256);
    for _continuation in 0_u8..3 {
        match bytes.get(end) {
            Some(byte) if byte & 0xc0 == 0x80 => end = end.saturating_sub(1),
            Some(_) | None => break,
        }
    }
    skein_lib::bytes::copy_of(bytes.get(..end).expect("character boundary"))
}
#[must_use]
pub fn first_line(outcome: &[u8]) -> &[u8] {
    for (at, byte) in outcome.iter().enumerate() {
        if *byte == b'\n' || *byte == b'\r' {
            return outcome.get(..at).expect("first line prefix");
        }
    }
    outcome
}
