//! The three tools and their input schemas (temper/docs/design/client/ctl/mcp.md, sections 3 and 4).
use super::route::{Asking, serves};
use crate::table::TOOLS;
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits};

pub const INSTRUCTIONS: &[u8] = br#"Use help to find tools and pages. Help takes one of tool, page (optionally with from), or search; with no arguments it lists groups.
help {"tool":"task message"}
Read and act take a ctl tool name and an arguments object, with optional "json":true for a typed record.
read {"tool":"me","arguments":{}}
act {"tool":"task stop","arguments":{"task":12,"reason":"Not ready","key":"stop-12"}}
In a help template, replace placeholders and keep only the arguments for the form you want. Reuse an act's key only for the same request, including a retry after cancellation or timeout. Pass file contents inline where shown. Use the shell for paths, stdin and shell-only tools."#;

const SCHEMA: &[u8] = b"https://json-schema.org/draft/2020-12/schema";
const HELP_SCHEMA: &[u8] = br#"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"tool":{"type":"string"},"page":{"type":"string"},"search":{"type":"string"},"from":{"type":"integer","minimum":0,"maximum":4294967295}}}"#;
const LIST_BYTES: u32 = 16_384;

#[derive(Debug)]
pub struct Tool {
    pub name: &'static [u8],
    pub title: &'static [u8],
    pub description: &'static [u8],
    pub input_schema: Box<[u8]>,
    pub read_only: bool,
    pub destructive: bool,
}

/// The server's tool metadata, in publication order. The schemas are JSON text.
#[must_use]
pub fn tools() -> [Tool; 3] {
    [
        Tool {
            name: b"help",
            title: b"Temper help",
            description: b"Read the ctl overview, help for a group or tool, a documentation page, or search the documentation.",
            input_schema: HELP_SCHEMA.into(),
            read_only: true,
            destructive: false,
        },
        Tool {
            name: b"read",
            title: b"Read Temper",
            description: b"Run a ctl read, including waits. Name the tool and supply its ctl arguments. See help for their forms.",
            input_schema: schema(Asking::Read),
            read_only: true,
            destructive: false,
        },
        Tool {
            name: b"act",
            title: b"Act in Temper",
            description: b"Run a ctl act. Name arguments.key for this request, the same on every retry of it. A cancelled or timed-out act may have been done; call again with the same key to learn its answer. Approval also covers the kept requests this call sends again.",
            input_schema: schema(Asking::Act),
            read_only: false,
            destructive: true,
        },
    ]
}

fn schema(asked: Asking) -> Box<[u8]> {
    let limits = Limits { depth: 8, length: LIST_BYTES };
    let mut measure = Encoder::measure(&limits);
    describe(asked, &mut measure);
    let mut write = Encoder::write(measure.measured().expect("tool schema fits the list"), &limits);
    describe(asked, &mut write);
    write.finish()
}

fn describe(asked: Asking, out: &mut Encoder) {
    out.object_start();
    out.key(b"$schema");
    out.string(SCHEMA);
    out.key(b"type");
    out.string(b"object");
    out.key(b"additionalProperties");
    out.boolean(false);
    required(&[b"tool", b"arguments"], out);
    out.key(b"properties");
    out.object_start();
    property(b"tool", b"string", out);
    out.key(b"enum");
    out.array_start();
    for (at, row) in TOOLS.iter().enumerate() {
        if !serves(row, asked) {
            continue;
        }
        let mut named = false;
        for prior in TOOLS.iter().take(at) {
            named |= prior.name == row.name && serves(prior, asked);
        }
        if !named {
            out.string(row.name);
        }
    }
    out.array_end();
    out.object_end();
    property(b"arguments", b"object", out);
    if asked == Asking::Act {
        required(&[b"key"], out);
        out.key(b"properties");
        out.object_start();
        property(b"key", b"string", out);
        out.object_end();
        out.object_end();
    }
    out.object_end();
    property(b"json", b"boolean", out);
    out.object_end();
    out.object_end();
    out.object_end();
}

fn property(name: &[u8], kind: &[u8], out: &mut Encoder) {
    out.key(name);
    out.object_start();
    out.key(b"type");
    out.string(kind);
}

fn required(names: &[&[u8]], out: &mut Encoder) {
    out.key(b"required");
    out.array_start();
    for name in names {
        out.string(name);
    }
    out.array_end();
}
