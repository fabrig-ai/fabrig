//! Select help or a ctl call. The host still checks ctl's arguments and then
//! the reach of the precise row that ctl selected.
use super::{Answer, Class};
use crate::jig::{
    argv::Usage,
    call::{Call, waiting},
    json,
    table::{Reach, Tool},
};
use crate::{limits, table};
use alloc::boxed::Box;
use skein_json::{
    Document, Kind,
    writer::{Encoder, Limits},
};
use skein_lib::{
    Writer,
    bytes::{concat, decimal},
    len_u64,
};

const READ_FIELDS: &[&[u8]] = &[b"tool", b"arguments", b"json"];
const HELP_FIELDS: &[&[u8]] = &[b"tool", b"page", b"search", b"from"];
const READ_SHAPE: &[u8] =
    b"read and act take tool (a string), arguments (an object), and optional json (a boolean); nothing else";
const HELP_SHAPE: &[u8] =
    b"help takes at most one of tool, page and search (each a string); from (a nonnegative offset) is only with page";
const KEY_RULE: &[u8] = b"an act over MCP names arguments.key: a name for this request, the same on every retry of it";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    Read,
    Act,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Help {
    Overview,
    Tool(Box<[u8]>),
    Page { name: Box<[u8]>, from: u32 },
    Search(Box<[u8]>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Help(Help),
    Call { call: Box<[u8]>, json: bool, asked: Asking },
    Refused(Answer),
}

/// Route a tool name and its arguments object (use `{}` for omitted arguments).
#[must_use]
pub fn route(tool: &[u8], arguments: &[u8]) -> Route {
    let (asked, shape) = match tool {
        b"help" => (None, HELP_SHAPE),
        b"read" => (Some(Asking::Read), READ_SHAPE),
        b"act" => (Some(Asking::Act), READ_SHAPE),
        _ => return Route::Refused(Answer::refused(b"call help, read or act".as_slice().into())),
    };
    let ask_bytes = limits::tools().ask_bytes;
    // The projected call loses the outer `json` member. The input envelope
    // can be larger than ctl's ask, but it does not raise ctl's bound.
    if len_u64(arguments.len()) > ask_bytes.saturating_add(4096) {
        return Route::Refused(ctl_refusal(Usage::Json));
    }
    let Ok(doc) = json::document_depth(arguments, 32) else {
        return Route::Refused(Answer::refused(shape.into()));
    };
    match asked {
        Some(asked) => read_or_act(asked, &doc, ask_bytes),
        None => match help_request(&doc) {
            Some(help) => Route::Help(help),
            None => Route::Refused(Answer::refused(shape.into())),
        },
    }
}

fn help_request(doc: &Document) -> Option<Help> {
    let [tool, page, search, from] = members(doc, HELP_FIELDS)?;
    match (tool, page, search, from) {
        (None, None, None, None) => Some(Help::Overview),
        (Some(at), None, None, None) => Some(Help::Tool(string(doc, at)?.into())),
        (None, Some(at), None, from) => {
            let from = if let Some(at) = from {
                let offset = doc.token(at)?;
                if offset.kind != Kind::Number {
                    return None;
                }
                u32::try_from(decimal(doc.text(offset)?)?).ok()?
            } else {
                0
            };
            Some(Help::Page { name: string(doc, at)?.into(), from })
        }
        (None, None, Some(at), None) => Some(Help::Search(string(doc, at)?.into())),
        _ => None,
    }
}

fn read_or_act(asked: Asking, doc: &Document, ask_bytes: u64) -> Route {
    let Some((name, args, json)) = call_members(doc) else {
        return Route::Refused(Answer::refused(READ_SHAPE.into()));
    };
    let mut other = None;
    for row in table::TOOLS {
        if row.name == name {
            if serves(row, asked) {
                if let Some(answer) = external_argument(row, doc, args) {
                    return Route::Refused(answer);
                }
                if asked == Asking::Act && !has_key(doc, args) {
                    return Route::Refused(Answer::refused(KEY_RULE.into()));
                }
                let bounds = Limits { depth: 32, length: u32::try_from(ask_bytes).expect("ask bound fits") };
                let mut measure = Encoder::measure(&bounds);
                encode_call(doc, name, args, &mut measure);
                let Ok(size) = measure.measured() else { return Route::Refused(ctl_refusal(Usage::Json)) };
                let mut write = Encoder::write(size, &bounds);
                encode_call(doc, name, args, &mut write);
                return Route::Call { call: write.finish(), json, asked };
            }
            if other.is_none() {
                other = Some(*row);
            }
        }
    }
    Route::Refused(if let Some(row) = other { wrong_tool(row) } else { ctl_refusal(Usage::Tool) })
}

fn call_members(doc: &Document) -> Option<(&[u8], u32, bool)> {
    let [Some(tool), Some(args), json, None] = members(doc, READ_FIELDS)? else { return None };
    if doc.token(args)?.kind != Kind::ObjectStart {
        return None;
    }
    let json = if let Some(at) = json {
        match doc.token(at)?.kind {
            Kind::True => true,
            Kind::False => false,
            Kind::ObjectStart
            | Kind::ObjectEnd
            | Kind::ArrayStart
            | Kind::ArrayEnd
            | Kind::Key
            | Kind::String
            | Kind::Number
            | Kind::Null
            | Kind::Long => return None,
        }
    } else {
        false
    };
    Some((string(doc, tool)?, args, json))
}

/// Top-level fields in the supplied order, rejecting any extra or repeated field.
fn members(doc: &Document, names: &[&[u8]]) -> Option<[Option<u32>; 4]> {
    if doc.token(0)?.kind != Kind::ObjectStart {
        return None;
    }
    let mut fields = [None; 4];
    let mut at = 1;
    for _ in 1..doc.len() {
        let key = doc.token(at)?;
        if key.kind == Kind::ObjectEnd {
            return Some(fields);
        }
        let name = doc.text(key)?;
        let value = at.checked_add(1)?;
        let mut found = false;
        for (wanted, slot) in names.iter().zip(&mut fields) {
            if name == *wanted {
                if slot.is_some() {
                    return None;
                }
                *slot = Some(value);
                found = true;
                break;
            }
        }
        if !found {
            return None;
        }
        at = doc.value_end(value)?;
    }
    None
}

/// Check the JSON spelling before the ctl decoder can treat `-` as stdin.
fn external_argument(row: &Tool, doc: &Document, args: u32) -> Option<Answer> {
    for form in row.forms {
        for spec in *form {
            if spec.kind.is_path() {
                let name = json::argument_name(spec.name);
                if doc.member(args, &name).is_some() {
                    return Some(external_refusal(row, &name, b"a path"));
                }
            }
        }
    }
    let mut at = args.checked_add(1)?;
    for _ in 1..doc.len() {
        let key = doc.token(at)?;
        if key.kind != Kind::Key {
            break;
        }
        let name = doc.text(key)?;
        let value = at.checked_add(1)?;
        at = doc.value_end(value)?;
        // Only argument names, never supplied values, belong in this line.
        if name.len() <= 32 && ascii_argument_name(name) && has_dash(doc, value, at) {
            return Some(external_refusal(row, name, b"standard input"));
        }
    }
    None
}

fn ascii_argument_name(name: &[u8]) -> bool {
    for byte in name {
        if !byte.is_ascii_lowercase() && !byte.is_ascii_digit() && *byte != b'_' {
            return false;
        }
    }
    !name.is_empty()
}

fn has_dash(doc: &Document, start: u32, end: u32) -> bool {
    for at in start..end {
        if string(doc, at) == Some(b"-") {
            return true;
        }
    }
    false
}

fn external_refusal(row: &Tool, argument: &[u8], kind: &[u8]) -> Answer {
    Answer::refused(concat(&[
        row.name,
        b"'s ",
        argument,
        b" is ",
        kind,
        b": the shell's alone, temper ctl DIR ",
        row.name,
        b" ...",
    ]))
}

fn has_key(doc: &Document, args: u32) -> bool {
    let Some(at) = doc.member(args, b"key") else { return false };
    string(doc, at).is_some()
}

fn string(doc: &Document, at: u32) -> Option<&[u8]> {
    let value = doc.token(at)?;
    if value.kind != Kind::String {
        return None;
    }
    doc.text(value)
}

fn encode_call(doc: &Document, name: &[u8], args: u32, out: &mut Encoder) {
    out.object_start();
    out.key(b"tool");
    out.string(name);
    out.key(b"arguments");
    let end = doc.value_end(args).expect("arguments object was parsed");
    for at in args..end {
        let record = doc.token(at).expect("record in object");
        let text = doc.text(record).expect("retained record text");
        match record.kind {
            Kind::ObjectStart => out.object_start(),
            Kind::ObjectEnd => out.object_end(),
            Kind::ArrayStart => out.array_start(),
            Kind::ArrayEnd => out.array_end(),
            Kind::Key => out.key(text),
            Kind::String => out.string(text),
            Kind::Number => out.number(text),
            Kind::True => out.boolean(true),
            Kind::False => out.boolean(false),
            Kind::Null => out.null(),
            Kind::Long => unreachable!("input string bound fits the whole input"),
        }
    }
    out.object_end();
}

pub(super) fn serves(row: &Tool, asked: Asking) -> bool {
    row.name != b"help"
        && row.reach
            == match asked {
                Asking::Read => Reach::Read,
                Asking::Act => Reach::Act,
            }
}

/// Check again after ctl's decoder has picked a row and form. A name can
/// have several rows; a successful route does not authorize them all.
pub fn check_reach(asked: Asking, call: &Call) -> Result<Class, Answer> {
    let row = table::TOOLS.get(usize::from(call.tool)).expect("decoded tool");
    if !serves(row, asked) {
        return Err(wrong_tool(row));
    }
    Ok(match asked {
        Asking::Act => Class::Act,
        Asking::Read if waiting(row, call) => Class::Wait,
        Asking::Read => Class::Read,
    })
}

fn wrong_tool(row: &Tool) -> Answer {
    if row.name == b"help" {
        return Answer::refused(b"help is its own tool: call help".as_slice().into());
    }
    Answer::refused(match row.reach {
        Reach::Shell { .. } => concat(&[row.name, b" is the shell's alone: temper ctl DIR ", row.name, b" ..."]),
        Reach::Read => concat(&[row.name, b" is a read: call read"]),
        Reach::Act => concat(&[row.name, b" is an act: call act, with a key"]),
        Reach::Retired => row.prints.into(),
    })
}

fn ctl_refusal(why: Usage) -> Answer {
    let mut measure = Writer::measure(1024);
    put_refusal(why, &mut measure);
    let mut write = Writer::new(measure.written());
    put_refusal(why, &mut write);
    Answer::refused(write.finish())
}

fn put_refusal(why: Usage, out: &mut Writer) {
    out.put(b"temper ctl: ").expect("refusal prefix fits");
    table::refusal(why, &[], out).expect("ctl usage line fits");
    out.put(b"\n").expect("refusal newline fits");
}
