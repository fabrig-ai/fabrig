//! Classification uses the tools' single argument table.
use temper_client_tools::{
    chat_files,
    jig::{
        argv::Usage,
        call::{Call, Parsed, Source, Value, Values},
        json, rows,
        table::{Kind, Reach},
    },
    table::{self, TOOLS},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Act,
    Read,
    Wait,
    SignIn,
    SignOut,
    Link,
    Pending,
    Help,
    SettingsUpgrade,
    Mcp,
}
impl Class {
    #[must_use]
    pub const fn locks(self) -> bool {
        matches!(self, Self::Act | Self::SignIn | Self::SignOut)
    }

    pub(crate) const fn box_refusal(self) -> Option<&'static str> {
        match self {
            Self::SignIn => {
                Some("manual sign-in is unavailable in a Box ctl directory; use temper box connect PROGRAM")
            }
            Self::Link => Some("asked links are unavailable in a Box ctl directory"),
            Self::Mcp => Some("stdio MCP is unavailable in a Box ctl directory"),
            Self::Act
            | Self::Read
            | Self::Wait
            | Self::SignOut
            | Self::Pending
            | Self::Help
            | Self::SettingsUpgrade => None,
        }
    }
}
/// Parse the words after DIRECTORY through the tools' own table.
/// # Errors
/// Returns the table's usage error unchanged.
pub fn parse(words: &[&[u8]]) -> Result<Parsed, Usage> {
    table::parse(words)
}
/// Decode exactly the call that `--call` would run. Use `Source::Stdin` for
/// an in-memory request, with no stdin left for arguments to read.
/// # Errors
/// Returns the shell's status and stderr line, with no stdout.
pub fn decode_call(bytes: &[u8], from: Source) -> Result<(Call, Class), crate::calls::Value> {
    let decoded = json::call(TOOLS, bytes, from, &temper_client_tools::limits::tools()).and_then(|call| {
        table::check_application(&call)?;
        Ok(call)
    });
    let call = decoded.map_err(|why| {
        let mut measured = skein_lib::Writer::new(1024);
        table::refusal(why, &[], &mut measured).expect("refusal");
        let mut exact = skein_lib::Writer::new(measured.written());
        table::refusal(why, &[], &mut exact).expect("refusal");
        crate::calls::Value::refused(usage_status(why), &exact.finish())
    })?;
    reject_call_files(&call)?;
    let class = class(&call);
    if class == Class::Mcp {
        return Err(crate::calls::Value::refused(1, b"mcp runs only as temper ctl DIRECTORY mcp"));
    }
    Ok((call, class))
}

/// The same check applies when the enclosing host already has a decoded call.
pub(crate) fn reject_call_files(call: &Call) -> Result<(), crate::calls::Value> {
    let row = TOOLS[usize::from(call.tool)];
    let specs = row.forms[usize::from(call.form)];
    // These copy rows also take a path from the shell when --into is absent.
    if matches!(call.tool, table::CHARTER_COPY_AT | table::WAY_COPY_AT) {
        return Err(crate::calls::Value::refused(
            1,
            &[row.name, b" takes its destination from command-line arguments, not --call"].concat(),
        ));
    }
    for (spec, values) in specs.iter().zip(&call.values) {
        if values.is_none() {
            continue;
        }
        if spec.kind == Kind::Path {
            return Err(crate::calls::Value::refused(
                1,
                b"chat file paths must come from command-line arguments, not --call",
            ));
        }
        if spec.kind == Kind::File {
            return Err(crate::calls::Value::refused(1, table::USAGE));
        }
    }
    Ok(())
}

/// Select the display projection before a machine call file can be parsed as a tool call.
pub(crate) fn activity_thinking(parsed: &Parsed) -> bool {
    matches!(parsed, Parsed::Call { call, json: true } if call.tool == rows::ACTIVITY_AT)
}

#[cfg(test)]
#[test]
fn only_direct_activity_json_selects_thinking() {
    let forms: &[(&[&[u8]], bool)] = &[
        (&[b"task", b"activity", b"7", b"--json"], true),
        (&[b"task", b"activity", b"7"], false),
        (&[b"--call", b"-", b"--json"], false),
        (&[b"chat", b"show", b"7", b"--json"], false),
        (&[b"task", b"turn", b"7", b"1.1", b"--json"], false),
    ];
    for (words, selected) in forms {
        let parsed = parse(words).expect("command form");
        assert_eq!(activity_thinking(&parsed), *selected, "{words:?}");
    }
}

/// The missing stop reason is refused as a usage error before the call opens DIRECTORY.
pub(crate) const fn usage_status(why: Usage) -> u8 {
    if matches!(why, Usage::Retired { .. } | Usage::Missing { tool: rows::STOP_AT, argument: 1, .. }) { 2 } else { 1 }
}
/// The path of the local file parent or copy anchor, opened separately from DIRECTORY.
#[must_use]
pub fn file_root(parsed: &Parsed) -> Option<Box<[u8]>> {
    file_parent(parsed).map(|parent| match parent {
        FileParent::File(path) | FileParent::Copy(path) => path,
    })
}

pub(crate) enum FileParent {
    File(Box<[u8]>),
    Copy(Box<[u8]>),
}

pub(crate) fn file_parent(parsed: &Parsed) -> Option<FileParent> {
    let path = match parsed {
        Parsed::File { file: Source::Path(path), .. } => path.as_ref(),
        Parsed::File { file: Source::Stdin, .. } => return None,
        Parsed::Call { call, .. } if matches!(call.tool, table::CHARTER_COPY_AT | table::WAY_COPY_AT) => {
            let into = if let Some(Value::Text(path)) = temper_client_tools::jig::call::value(call, 1) {
                Some(path.as_ref())
            } else {
                None
            };
            return crate::directory::copy::Destination::new(into)
                .map(|destination| FileParent::Copy(destination.anchor));
        }
        Parsed::Call { call, .. } => {
            if let Some(path) = chat_files::destination(call) {
                return Some(FileParent::File(parent(path).into()));
            }
            if class(call) == Class::Help {
                return None;
            }
            let specs = TOOLS[usize::from(call.tool)].forms[usize::from(call.form)];
            specs.iter().zip(&call.values).find_map(|(spec, values)| {
                if !spec.kind.is_content()
                    && let Some(Values::One(Value::File(path))) = values
                {
                    Some(path.as_ref())
                } else {
                    None
                }
            })?
        }
    };
    if path == b"-" {
        return None;
    }
    Some(FileParent::File(parent(path).into()))
}

fn parent(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|byte| *byte == b'/') {
        Some(0) => b"/",
        Some(at) => &path[..at],
        None => b".",
    }
}
#[must_use]
pub fn class(call: &Call) -> Class {
    let tool = TOOLS.get(usize::from(call.tool)).expect("parsed tool");
    if tool.name == rows::SIGN_IN.name {
        return Class::SignIn;
    } else if tool.name == rows::SIGN_OUT.name {
        return Class::SignOut;
    } else if tool.name == rows::LINK.name {
        return Class::Link;
    } else if tool.name == rows::PENDING.name {
        return Class::Pending;
    } else if tool.name == rows::UPGRADE_SETTINGS.name {
        return Class::SettingsUpgrade;
    } else if tool.name == rows::HELP.name {
        return Class::Help;
    } else if tool.name == table::MCP.name {
        return Class::Mcp;
    }
    match tool.reach {
        Reach::Act | Reach::Shell { lock: true } => Class::Act,
        Reach::Retired => unreachable!("retired tools refuse before classifying a call"),
        Reach::Read | Reach::Shell { lock: false } => {
            if temper_client_tools::jig::call::waiting(tool, call) {
                Class::Wait
            } else {
                Class::Read
            }
        }
    }
}

/// Key files have a separate purpose and never feed the ordinary text input.
pub(crate) fn key_file(call: &Call) -> Option<&[u8]> {
    let name = TOOLS.get(usize::from(call.tool))?.name;
    let index = if name == rows::IMPORT.name || name == b"push add" {
        0
    } else if name == b"forge connect" && call.form == 0 {
        3
    } else if name == b"forge connect" && (call.form == 2 || call.form == 3 || call.form == 4) {
        2
    } else if (name == b"forge connect" && (call.form == 6 || call.form == 7))
        || name == b"forge replace"
        || name == rows::ADD_KEY.name
        || name == rows::REPLACE_KEY.name
    {
        1
    } else {
        return None;
    };
    match call.values.get(index)? {
        Some(Values::One(Value::File(path))) => Some(path),
        _ => None,
    }
}

/// Text inputs and message attachments each get their own parent, opened before the loop.
#[must_use]
pub fn text_files(parsed: &Parsed) -> Vec<(u8, Box<[u8]>)> {
    let mut files = Vec::new();
    let Parsed::Call { call, .. } = parsed else { return files };
    if let Some(paths) = chat_files::paths(call) {
        for (index, path) in paths.iter().enumerate() {
            let Value::Text(path) = path else { unreachable!("checked --file path") };
            files.push((u8::try_from(index).expect("file index"), parent(path).into()));
        }
        return files;
    }
    let specs = TOOLS[usize::from(call.tool)].forms[usize::from(call.form)];
    for (index, (spec, slot)) in specs.iter().zip(&call.values).enumerate() {
        if !spec.kind.is_content() {
            continue;
        }
        let values = match slot {
            Some(Values::One(value)) => core::slice::from_ref(value),
            Some(Values::Many(values)) => values,
            None => continue,
        };
        for (ordinal, value) in values.iter().enumerate() {
            if let Value::File(path) = value {
                let id = if call.tool == rows::CHANGE_SETTINGS_AT { ordinal } else { index };
                files.push((u8::try_from(id).expect("input index"), parent(path).into()));
            }
        }
    }
    files
}

/// A forge credential reserves the carried bundle's framing within jig's 4096-byte bound.
pub(crate) fn key_bytes(call: &Call) -> u32 {
    if call.tool == temper_client_tools::jig::rows::IMPORT_AT {
        temper_client_tools::limits::MOVED_BYTES
    } else if TOOLS[usize::from(call.tool)].name == b"forge connect"
        || TOOLS[usize::from(call.tool)].name == b"forge replace"
    {
        u32::try_from(temper_client_domain_forge::forge::forges::PASTED_PAYLOAD).expect("carried bundle bound")
    } else {
        temper_client_tools::limits::KEY_BYTES
    }
}
