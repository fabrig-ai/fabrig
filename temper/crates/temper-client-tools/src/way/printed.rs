//! Way results (temper/docs/design/client/ctl/ways.md, 1, 2 and 4).
use crate::jig::{
    FileEnd, Limits, Printed,
    render::{self, Text},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_json::writer::{Encoder, Limits as JsonLimits};
use temper_client_protocol_wire::v1 as w;

pub(super) fn command(command: &w::Command) -> &'static [u8] {
    match command {
        w::Command::Chat => b"chat",
        w::Command::Change => b"change",
        w::Command::Goal => b"goal",
        w::Command::Milestone => b"milestone",
    }
}

enum Content<'a> {
    Started { kind: &'a w::Command, work: &'a w::Started },
    Catalog(&'a w::Ways),
    Moved(u64),
    Refused(&'a [u8]),
}
pub(super) fn started(kind: &w::Command, work: &w::Started, json: bool, limits: &Limits) -> Printed {
    print(Content::Started { kind, work }, json, limits)
}
pub(super) fn catalog(catalog: &w::Ways, json: bool, limits: &Limits) -> Printed {
    print(Content::Catalog(catalog), json, limits)
}
pub(super) fn moved(revision: u64, json: bool, limits: &Limits) -> Printed {
    print(Content::Moved(revision), json, limits)
}
pub(super) fn refused(words: &[u8], json: bool, limits: &Limits) -> Printed {
    print(Content::Refused(words), json, limits)
}
pub(super) fn core_refused(operation: &[u8], why: &c::Refusal, json: bool, limits: &Limits) -> Printed {
    let book = render::document::phrasebook(limits.text);
    let mut measure = Text::measure();
    measure.put(operation);
    measure.put(b": ");
    render::acts::refusal(why, &book, &mut measure);
    let mut out = Text::writing_exact(measure);
    out.put(operation);
    out.put(b": ");
    render::acts::refusal(why, &book, &mut out);
    refused(&out.finish(), json, limits)
}
fn print(content: Content<'_>, json: bool, limits: &Limits) -> Printed {
    let bytes = if json {
        let bounds = JsonLimits { depth: 6, length: u32::try_from(limits.result_bytes).expect("result length fits") };
        let mut measure = Encoder::measure(&bounds);
        encode(&content, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        encode(&content, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(&content, &mut measure);
        let mut out = Text::writing_exact(measure);
        text(&content, &mut out);
        out.finish()
    };
    if let Content::Refused(_) = content {
        Printed { file: FileEnd::Keep, status: 1, stdout: Box::default(), stderr: bytes }
    } else {
        Printed { file: FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
    }
}
fn text(content: &Content<'_>, out: &mut Text) {
    match content {
        Content::Started { kind, work } => {
            out.put(b"done: task ");
            out.number(work.task);
            out.put(b", ");
            out.put(command(kind));
            if **kind == w::Command::Chat {
                out.put(b"\nchat: ");
                out.put(&work.source);
                out.put(b"\nYour chat saves its copy and its documents at each turn's end, where whoever can read the repository can read them.\n");
            } else {
                out.put(b"\nway: ");
                out.put(&work.way);
                out.put(b" (");
                out.put(&work.source);
                out.put(b")\n");
            }
            for ignored in &work.ignored {
                out.put(b"ignored: ");
                out.put(ignored);
                out.put(b"\n");
            }
        }
        Content::Catalog(ways) => {
            match &ways.state {
                w::WaysState::Own(own) => {
                    out.put(b"own ways at ");
                    out.number(own.revision);
                    out.put(b" (");
                    out.put(&own.source);
                    out.put(b")\n");
                }
                w::WaysState::Stock => out.put(b"stock ways\n"),
                w::WaysState::Unread => out.put(b".temper/ not read yet\n"),
            }
            if let Some(refused) = &ways.refused {
                out.put(b"refused: ");
                out.put(refused);
                out.put(b"\n");
            }
            for ignored in &ways.ignored {
                out.put(b"ignored: ways.toml: ");
                out.put(ignored);
                out.put(b"\n");
            }
            for way in &ways.offered {
                out.put(&way.name);
                out.put(b"  ");
                if let Some(kind) = &way.command {
                    out.put(command(kind));
                    out.put(b"  ");
                }
                out.put(&way.headline);
                if way.default {
                    out.put(b"  default");
                }
                out.put(b"\n");
                for ignored in &way.ignored {
                    out.put(b"  ignored: ");
                    out.put(ignored);
                    out.put(b"\n");
                }
            }
        }
        Content::Moved(revision) => {
            out.put(b"moved to revision ");
            out.number(*revision);
            out.put(b"\n");
        }
        Content::Refused(words) => {
            out.put(b"temper ctl: ");
            out.put(words);
            out.put(b"\n");
        }
    }
}
fn encode(content: &Content<'_>, out: &mut Encoder) {
    out.object_start();
    match content {
        Content::Started { kind, work } => {
            out.key(b"operation");
            out.string(command(kind));
            out.key(b"outcome");
            let created = c::DocumentOutcome::Created { first: work.task, last: work.task, given: None };
            render::document::answer_json(&c::Answer::Done(c::Outcome::Document(created)), out);
            out.key(b"task");
            out.unsigned(work.task);
            out.key(b"way");
            out.string(&work.way);
            out.key(b"source");
            out.string(&work.source);
            ignored_json(work.ignored.as_slice(), out);
        }
        Content::Catalog(ways) => catalog_json(ways, out),
        Content::Moved(revision) => {
            out.key(b"revision");
            out.unsigned(*revision);
        }
        Content::Refused(words) => {
            out.key(b"error");
            out.string(words);
        }
    }
    out.object_end();
}
fn catalog_json(ways: &w::Ways, out: &mut Encoder) {
    out.key(b"state");
    match &ways.state {
        w::WaysState::Own(own) => {
            out.object_start();
            out.key(b"own");
            out.object_start();
            out.key(b"revision");
            out.unsigned(own.revision);
            out.key(b"source");
            out.string(&own.source);
            out.object_end();
            out.object_end();
        }
        w::WaysState::Stock => out.string(b"stock"),
        w::WaysState::Unread => out.string(b"unread"),
    }
    out.key(b"refused");
    optional(ways.refused.as_deref(), out);
    ignored_json(ways.ignored.as_slice(), out);
    out.key(b"offered");
    out.array_start();
    for way in &ways.offered {
        out.object_start();
        out.key(b"name");
        out.string(&way.name);
        out.key(b"command");
        match &way.command {
            Some(kind) => out.string(command(kind)),
            None => out.null(),
        }
        out.key(b"headline");
        out.string(&way.headline);
        out.key(b"line");
        optional(way.line.as_deref(), out);
        out.key(b"default");
        out.boolean(way.default);
        ignored_json(way.ignored.as_slice(), out);
        out.object_end();
    }
    out.array_end();
}
fn ignored_json(lines: &[Box<[u8]>], out: &mut Encoder) {
    out.key(b"ignored");
    out.array_start();
    for line in lines {
        out.string(line);
    }
    out.array_end();
}
fn optional(text: Option<&[u8]>, out: &mut Encoder) {
    match text {
        Some(text) => out.string(text),
        None => out.null(),
    }
}
