//! A table row's typed arguments (tools contract, 5.1).
use super::{key::Name, subject::Condition};
use alloc::boxed::Box;
use jig_client::contract::{InboxGroup, ProposalKey, QueryOrder, TurnName};
/// The client tools' carried key bound (client/ctl/bounds.md, 1).
pub const PROGRAM_NAME: u32 = jig_client::contract::PROGRAM_NAME;
/// jig's protocol/configuration.md program-adapter names are at most 32 bytes.
pub const PROGRAM_ADAPTER: u32 = 32;
pub const KEY_BYTES: u32 = 4096;
/// Whole moved records, client/ctl/bounds.md, 1.
pub const MOVED_BYTES: u32 = 128 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub tool: u8,
    pub form: u8,
    pub values: Box<[Option<Values>]>,
    pub key: Option<Name>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Values {
    One(Value),
    Many(Box<[Value]>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// A word for the reader to fill in, never a parsed argument.
    Placeholder(&'static [u8]),
    SettingsFile(Box<SettingsFile>),
    Number(u64),
    Word(u8),
    Text(Box<[u8]>),
    Stdin,
    File(Box<[u8]>),
    Duration(skein_lib::Duration),
    Proposal(ProposalKey),
    Digest([u8; 8]),
    Sha256([u8; 32]),
    Condition(Condition),
    Switch,
    Project(Project),
    Turn(TurnName),
    Cursor(Box<[u8]>),
    Group(InboxKind),
    Order(QueryOrder),
    Tool(u8),
}
/// Offers are a supplemental inbox section, not a jig inbox group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxKind {
    Jig(InboxGroup),
    Offers,
}
/// External settings input retained until the tools assemble its directories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsFile {
    pub name: Box<[u8]>,
    pub bytes: Box<[u8]>,
    pub directories: skein_lib::List<settings_form::overlay::Directory>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Project {
    Number(u32),
    Name(Box<[u8]>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    Call { call: Call, json: bool },
    File { file: Source, json: bool },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Path(Box<[u8]>),
    Stdin,
}

#[must_use]
pub fn value(call: &Call, index: usize) -> Option<&Value> {
    match call.values.get(index) {
        Some(Some(Values::One(value))) => Some(value),
        _ => None,
    }
}
#[must_use]
pub fn repeated(call: &Call, index: usize) -> Option<&[Value]> {
    let Some(Some(Values::Many(values))) = call.values.get(index) else { return None };
    Some(values)
}

/// A model may contain colons; effort and speed names do not.
pub(crate) fn split_model_value(text: &[u8]) -> Option<(&[u8], &[u8])> {
    for (index, byte) in text.iter().enumerate().rev() {
        if *byte == b':' {
            let (model, tail) = text.split_at_checked(index)?;
            return Some((model, tail.get(1..)?));
        }
    }
    None
}

#[must_use]
pub fn number(call: &Call, index: usize) -> Option<u64> {
    match value(call, index) {
        Some(Value::Number(number)) => Some(*number),
        _ => None,
    }
}
pub(crate) fn cursor(call: &Call, index: usize) -> Option<jig_client::contract::Cursor> {
    match value(call, index) {
        Some(Value::Cursor(bytes)) => {
            Some(jig_client::contract::Cursor::new(bytes.clone(), u32::MAX).expect("parsed cursor"))
        }
        _ => None,
    }
}

/// Whether this read was asked to wait.
#[must_use]
pub fn waiting(row: &super::table::Tool, call: &Call) -> bool {
    row.name != b"landing history"
        && (argument(row, call, b"since").is_some() || argument(row, call, b"until").is_some())
}
#[must_use]
pub fn argument<'a>(row: &super::table::Tool, call: &'a Call, name: &[u8]) -> Option<&'a Value> {
    let args = row.forms.get(usize::from(call.form))?;
    for (index, arg) in args.iter().enumerate() {
        if arg.name == name {
            return value(call, index);
        }
    }
    None
}
