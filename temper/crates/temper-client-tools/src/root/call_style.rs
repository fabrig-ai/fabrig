//! Next steps in the host's call syntax (temper/docs/design/client/ctl/mcp.md, 6).
use crate::jig::{
    argv,
    call::{Call, Value, value},
    json,
    render::ShellCall,
    table::{Keyed, Kind, Tool},
};
use crate::table::TOOLS;
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits};
use skein_lib::bytes::concat;

#[derive(Clone, Copy, Debug)]
pub enum CallStyle {
    Shell,
    Mcp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Read,
    Act,
    Shell,
}

// Stand-in until reach is declared by each row.
pub(crate) fn reach(row: &Tool) -> Reach {
    match row.name {
        b"sign-in" | b"sign-out" | b"link" | b"charter copy" | b"way copy" | b"account export" | b"account connect"
        | b"forge connect" | b"forge install" | b"forge link-client" | b"forge link" | b"party make"
        | b"party reissue" => return Reach::Shell,
        _ => {}
    }
    for form in row.forms {
        for argument in *form {
            if argument.kind == Kind::File && !json::file_takes_words(argument) {
                return Reach::Shell;
            }
        }
    }
    match row.keyed {
        Keyed::Never => Reach::Read,
        Keyed::Optional | Keyed::Required => Reach::Act,
    }
}

pub(super) fn print(style: CallStyle, call: &Call, shell_prefix: &[u8], shell: ShellCall) -> Box<[u8]> {
    match style {
        CallStyle::Shell => argv::shell_call(TOOLS, call, shell_prefix, shell),
        CallStyle::Mcp => mcp(call, shell),
    }
}

fn mcp(call: &Call, shell: ShellCall) -> Box<[u8]> {
    let row = TOOLS.get(usize::from(call.tool)).expect("printed tool is in the table");
    if row.name == b"help" {
        return prefixed(b"help ", &help(call));
    }
    match reach(row) {
        Reach::Read => prefixed(b"read ", &json::write_call(TOOLS, call).expect("printable read")),
        Reach::Act => prefixed(b"act ", &json::write_call_with_key(TOOLS, call, b"KEY").expect("printable act")),
        Reach::Shell => argv::shell_call(TOOLS, call, b"the shell's alone: temper ctl DIR ", shell),
    }
}

fn help(call: &Call) -> Box<[u8]> {
    let mut name = None;
    if let Some(group) = value(call, 0) {
        let group = help_word(group);
        name = Some(if let Some(verb) = value(call, 1) {
            concat(&[group, b" ", help_word(verb)])
        } else {
            Box::from(group)
        });
    }
    let limits = Limits { depth: 1, length: u32::MAX };
    let mut measured = Encoder::measure(&limits);
    encode_help(name.as_deref(), &mut measured);
    let mut out = Encoder::write(measured.measured().expect("printable help"), &limits);
    encode_help(name.as_deref(), &mut out);
    out.finish()
}

fn help_word(value: &Value) -> &[u8] {
    match value {
        Value::Text(word) => word,
        Value::Placeholder(word) => word,
        Value::SettingsFile(_)
        | Value::Number(_)
        | Value::Word(_)
        | Value::Stdin
        | Value::File(_)
        | Value::Duration(_)
        | Value::Proposal(_)
        | Value::Digest(_)
        | Value::Sha256(_)
        | Value::Condition(_)
        | Value::Switch
        | Value::Project(_)
        | Value::Turn(_)
        | Value::Cursor(_)
        | Value::Group(_)
        | Value::Order(_)
        | Value::Tool(_) => unreachable!("help names are words"),
    }
}

fn encode_help(name: Option<&[u8]>, out: &mut Encoder) {
    out.object_start();
    if let Some(name) = name {
        out.key(b"tool");
        out.string(name);
    }
    out.object_end();
}

fn prefixed(prefix: &[u8], words: &[u8]) -> Box<[u8]> {
    concat(&[prefix, words])
}
