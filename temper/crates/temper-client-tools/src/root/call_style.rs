//! Next steps in the host's call syntax (temper/docs/design/client/ctl/mcp.md, 6).
use crate::jig::{
    argv,
    call::{Call, Project, Value, argument, value},
    json,
    render::{Parts, ShellCall, Text, lists},
    table::{Keyed, Reach, Tool},
};
use crate::table::TOOLS;
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits};
use skein_lib::bytes::concat;

pub(crate) const SHELL_PREFIX: &[u8] = b"temper ctl ";
pub(crate) use crate::jig::render::suggestion::Suggestion;
pub(crate) use temper_client_tools_forge::DIRECTORY_PREFIX;

pub(crate) fn tool_number(name: &[u8]) -> u8 {
    find_tool(name).expect("every suggested tool has a row")
}

pub(super) fn find_tool(name: &[u8]) -> Option<u8> {
    crate::jig::render::suggestion::find_tool(TOOLS, name)
}

pub(crate) fn help_for(parts: &dyn Parts, name: &[u8]) -> Box<[u8]> {
    let (group, verb) = crate::jig::table::name_words(name);
    let mut next = Suggestion::new(TOOLS, b"help");
    if !group.is_empty() {
        next.text(b"group", group);
    }
    if let Some(verb) = verb {
        next.text(b"verb", verb);
    }
    next.print(parts, SHELL_PREFIX, ShellCall::Text)
}

#[derive(Clone, Copy, Debug)]
pub enum CallStyle {
    Shell,
    Mcp,
}

pub(super) fn print(style: CallStyle, call: &Call, shell_prefix: &[u8], shell: ShellCall<'_>) -> Box<[u8]> {
    match style {
        CallStyle::Shell => shell_call(call, shell_prefix, shell),
        CallStyle::Mcp => mcp(call, shell),
    }
}

fn shell_call(call: &Call, prefix: &[u8], form: ShellCall<'_>) -> Box<[u8]> {
    let row = TOOLS.get(usize::from(call.tool)).expect("printed tool is in the table");
    if form == ShellCall::KeyPlaceholder
        && (row.name == crate::making::MAKE.name || row.name == crate::making::COPY.name)
    {
        // The shell's repository remedies put project and forge before the operand.
        let mut measure = Text::measure();
        repository_retry(row, call, prefix, &mut measure);
        let mut out = Text::writing_exact(measure);
        repository_retry(row, call, prefix, &mut out);
        out.finish()
    } else {
        argv::shell_call(TOOLS, call, prefix, form)
    }
}

fn repository_retry(row: &Tool, call: &Call, prefix: &[u8], out: &mut Text) {
    out.put(prefix);
    out.put(row.name);
    out.put(b" --project ");
    if let Some(Value::Project(Project::Number(project))) = argument(row, call, b"project") {
        out.number(u64::from(*project));
    } else if let Some(Value::Placeholder(project)) = argument(row, call, b"project") {
        out.put(project);
    }
    out.put(b" --forge ");
    if let Some(Value::Number(forge)) = argument(row, call, b"forge") {
        out.number(*forge);
    } else if let Some(Value::Placeholder(forge)) = argument(row, call, b"forge") {
        out.put(forge);
    }
    out.put(b" ");
    if row.name == crate::making::COPY.name {
        let Some(Value::Text(address)) = argument(row, call, b"address") else { unreachable!("copy retry address") };
        let Some(Value::Text(destination)) = argument(row, call, b"as") else { unreachable!("copy retry destination") };
        lists::argument(address, out);
        out.put(b" --as ");
        out.put(destination);
    } else if let Some(Value::Text(repository)) = argument(row, call, b"repository") {
        out.put(repository);
    } else if let Some(Value::Placeholder(repository)) = argument(row, call, b"repository") {
        out.put(repository);
    }
    if argument(row, call, b"no-home").is_some() {
        out.put(b" --no-home");
    }
    if argument(row, call, b"until").is_some() {
        out.put(b" --until adopted");
    }
    out.put(b" --key KEY");
}

fn mcp(call: &Call, shell: ShellCall<'_>) -> Box<[u8]> {
    let row = TOOLS.get(usize::from(call.tool)).expect("printed tool is in the table");
    if row.name == b"help" {
        return prefixed(b"help ", &help(call));
    }
    if row.reach == Reach::Read || row.reach == Reach::Act {
        let specs = row.forms.get(usize::from(call.form)).expect("printed form is in the table");
        for (spec, value) in specs.iter().zip(&call.values) {
            if spec.kind.is_path() && value.is_some() {
                return concat(&[b"the shell's alone: temper ctl DIR ", row.name, b" ..."]);
            }
        }
    }
    match row.reach {
        Reach::Read => prefixed(b"read ", &json::write_call(TOOLS, call).expect("printable read")),
        Reach::Act => prefixed(b"act ", &json::write_call_with_key(TOOLS, call, b"KEY").expect("printable act")),
        Reach::Retired => row.prints.into(),
        Reach::Shell { .. } => {
            // Even a shell-only next step in MCP is built from the typed call.
            let form = match shell {
                ShellCall::Verbatim(_) => match row.keyed {
                    Keyed::Never => ShellCall::Text,
                    Keyed::Optional | Keyed::Required => ShellCall::KeyPlaceholder,
                },
                ShellCall::Text | ShellCall::JsonRetry | ShellCall::KeyPlaceholder => shell,
            };
            argv::shell_call(TOOLS, call, b"the shell's alone: temper ctl DIR ", form)
        }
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
