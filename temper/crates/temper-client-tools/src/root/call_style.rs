//! Next steps in the host's call syntax (temper/docs/design/client/ctl/mcp.md, 6).
use crate::jig::{
    argv,
    call::{Call, Project, Value, Values, argument, value},
    json,
    render::{Parts, ShellCall, Text, lists},
    table::{Keyed, Kind, Tool},
};
use crate::table::TOOLS;
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits};
use skein_lib::{List, bytes::concat};

pub(crate) const SHELL_PREFIX: &[u8] = b"temper ctl ";
pub(crate) const DIRECTORY_PREFIX: &[u8] = b"temper ctl DIR ";

/// Bind a displayed follow-up's named arguments to its row's first form.
pub(crate) struct Suggestion {
    call: Call,
}

pub(crate) fn tool_number(name: &[u8]) -> u8 {
    find_tool(name).expect("every suggested tool has a row")
}

pub(super) fn find_tool(name: &[u8]) -> Option<u8> {
    for (index, row) in TOOLS.iter().enumerate() {
        if row.name == name {
            return Some(u8::try_from(index).expect("tool index fits"));
        }
    }
    None
}

impl Suggestion {
    pub(crate) fn new(name: &[u8]) -> Self {
        let tool = tool_number(name);
        let form = TOOLS.get(usize::from(tool)).expect("tool index").forms.first().expect("tool form");
        let mut values = List::with_capacity(u32::try_from(form.len()).expect("argument count fits"));
        for _ in *form {
            values.push(None).expect("one slot per argument");
        }
        Self { call: Call { tool, form: 0, values: values.into_boxed(), key: None } }
    }

    pub(crate) fn set(&mut self, name: &[u8], values: Values) {
        let row = TOOLS.get(usize::from(self.call.tool)).expect("tool index");
        let form = row.forms.first().expect("tool form");
        for (spec, slot) in form.iter().zip(&mut self.call.values) {
            if spec.name == name {
                *slot = Some(values);
                return;
            }
        }
        unreachable!("every suggested argument belongs to the form")
    }

    pub(crate) fn arg(&mut self, name: &[u8], value: Value) {
        self.set(name, Values::One(value));
    }

    pub(crate) fn number(&mut self, name: &[u8], number: u64) {
        self.arg(name, Value::Number(number));
    }

    pub(crate) fn project(&mut self, project: u32) {
        self.arg(b"project", Value::Project(Project::Number(project)));
    }

    pub(crate) fn text(&mut self, name: &[u8], word: &[u8]) {
        self.arg(name, Value::Text(word.into()));
    }

    pub(crate) fn word(&mut self, name: &[u8], word: &[u8]) {
        let row = TOOLS.get(usize::from(self.call.tool)).expect("tool index");
        let form = row.forms.first().expect("tool form");
        for spec in *form {
            if spec.name == name
                && let Kind::Word { set } = spec.kind
            {
                for (index, option) in set.iter().enumerate() {
                    if *option == word {
                        self.arg(name, Value::Word(u8::try_from(index).expect("word index fits")));
                        return;
                    }
                }
            }
        }
        unreachable!("every suggested choice belongs to the form's word set")
    }

    pub(crate) fn placeholder(&mut self, name: &[u8], word: &'static [u8]) {
        self.arg(name, Value::Placeholder(word));
    }

    pub(crate) fn print(&self, parts: &dyn Parts, prefix: &[u8], shell: ShellCall<'_>) -> Box<[u8]> {
        parts.print_call(&self.call, prefix, shell)
    }
}

pub(crate) fn help_for(parts: &dyn Parts, name: &[u8]) -> Box<[u8]> {
    let (group, verb) = crate::jig::table::name_words(name);
    let mut next = Suggestion::new(b"help");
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
