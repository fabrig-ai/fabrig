//! Needs you detail identities (temper/docs/design/client/web/addresses.md, 1).
use super::{Address, Filter, Place, decimal, parse_filter, print_filter, project_decimal, segment};
use crate::forge::findings;
use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxDetail {
    Need(NeedKey),
    Decided { number: u32, project: Option<u32> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedKey {
    Task { task: u64, at: Option<TaskNeed> },
    Approval(u64),
    Finding(findings::Id),
    PartyProposal { party: u64, number: u64 },
    Follow { project: u32, follow: u32, after: [u8; 32] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskNeed {
    Question(u64),
    Words(u64),
    Proposal(u64),
    Held,
    PersonTask,
}

pub(super) fn print(filter: Filter, detail: InboxDetail) -> Box<[u8]> {
    let (path, field, value) = match detail {
        InboxDetail::Need(NeedKey::Task { task, at }) => {
            let path = bytes::concat(&[b"/needs/", Decimal::of(task).as_bytes()]);
            let Some(at) = at else { return print_filter(&path, filter, b"", b"") };
            return print_filter(&path, filter, b"at=", &print_at(at));
        }
        InboxDetail::Need(NeedKey::Approval(change)) => {
            (bytes::concat(&[b"/needs/approval/", Decimal::of(change).as_bytes()]), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::Finding(id)) => {
            (pair(b"/needs/finding/", u64::from(id.project), u64::from(id.number)), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::PartyProposal { party, number }) => {
            (pair(b"/needs/proposal/", party, number), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::Follow { project, follow, after }) => {
            let head = pair(b"/needs/follow/", u64::from(project), u64::from(follow));
            let mut hex = [0; 64];
            for (byte, digits) in after.into_iter().zip(hex.as_chunks_mut::<2>().0) {
                *digits = [bytes::hex_digit(byte >> 4_u8), bytes::hex_digit(byte & 15)];
            }
            (bytes::concat(&[&head, b"/", &hex]), b"".as_slice(), None)
        }
        InboxDetail::Decided { number, project } => (
            bytes::concat(&[b"/needs/decided/", Decimal::of(u64::from(number)).as_bytes()]),
            b"in=".as_slice(),
            if filter.project.is_none() { project } else { None },
        ),
    };
    if let Some(value) = value {
        print_filter(&path, filter, field, Decimal::of(u64::from(value)).as_bytes())
    } else {
        print_filter(&path, filter, b"", b"")
    }
}

fn pair(prefix: &[u8], first: u64, second: u64) -> Box<[u8]> {
    bytes::concat(&[prefix, Decimal::of(first).as_bytes(), b"/", Decimal::of(second).as_bytes()])
}

fn print_at(at: TaskNeed) -> Box<[u8]> {
    let (prefix, number) = match at {
        TaskNeed::Question(number) => (b"question-".as_slice(), number),
        TaskNeed::Words(number) => (b"words-".as_slice(), number),
        TaskNeed::Proposal(number) => (b"proposal-".as_slice(), number),
        TaskNeed::Held => return b"held".as_slice().into(),
        TaskNeed::PersonTask => return b"person-task".as_slice().into(),
    };
    bytes::concat(&[prefix, Decimal::of(number).as_bytes()])
}

pub(super) fn parse(head: &[u8], tail: &[u8], query: &[u8]) -> Place {
    let filter = parse_filter(query);
    match parse_detail(head, tail, query, filter) {
        Some(detail) => Place::Address(Address::InboxDetail { filter, detail }),
        None => Place::Missing,
    }
}

fn parse_detail(head: &[u8], tail: &[u8], query: &[u8], filter: Filter) -> Option<InboxDetail> {
    let (first, rest) = segment(tail);
    let key = match head {
        b"approval" => NeedKey::Approval(decimal(tail)?),
        b"finding" => {
            NeedKey::Finding(findings::Id { project: project_decimal(first)?, number: project_decimal(rest)? })
        }
        b"proposal" => NeedKey::PartyProposal { party: decimal(first)?, number: decimal(rest)? },
        b"follow" => {
            let (follow, after) = segment(rest);
            NeedKey::Follow {
                project: project_decimal(first)?,
                follow: project_decimal(follow)?,
                after: parse_after(after)?,
            }
        }
        b"decided" => {
            let project = if let Some(value) = field(query, b"in") {
                let project = project_decimal(value)?;
                match filter.project {
                    Some(filtered) if filtered == project => None,
                    Some(_) => return None,
                    None => Some(project),
                }
            } else {
                None
            };
            return Some(InboxDetail::Decided { number: project_decimal(tail)?, project });
        }
        _ if tail.is_empty() => {
            let at = match field(query, b"at") {
                Some(value) => Some(parse_at(value)?),
                None => None,
            };
            NeedKey::Task { task: decimal(head)?, at }
        }
        _ => return None,
    };
    Some(InboxDetail::Need(key))
}

// A named but valueless identity is explicit and malformed, not a bare address.
fn field<'a>(query: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut fields = query;
    for _ in 0..query.len() {
        if fields.is_empty() {
            break;
        }
        let end = bytes::find(fields, b"&").unwrap_or(fields.len());
        let (field, tail) = fields.split_at_checked(end).expect("separator in query");
        fields = tail.strip_prefix(b"&").unwrap_or(b"");
        if let Some(rest) = field.strip_prefix(name) {
            if rest.is_empty() {
                return Some(b"");
            }
            if let Some(value) = rest.strip_prefix(b"=") {
                return Some(value);
            }
        }
    }
    None
}

fn parse_at(value: &[u8]) -> Option<TaskNeed> {
    match value {
        b"held" => Some(TaskNeed::Held),
        b"person-task" => Some(TaskNeed::PersonTask),
        _ => {
            if let Some(number) = value.strip_prefix(b"question-") {
                Some(TaskNeed::Question(decimal(number)?))
            } else if let Some(number) = value.strip_prefix(b"words-") {
                Some(TaskNeed::Words(decimal(number)?))
            } else {
                Some(TaskNeed::Proposal(decimal(value.strip_prefix(b"proposal-")?)?))
            }
        }
    }
}

fn parse_after(value: &[u8]) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut after = [0; 32];
    for (byte, &[high, low]) in after.iter_mut().zip(value.as_chunks::<2>().0) {
        if high.is_ascii_uppercase() || low.is_ascii_uppercase() {
            return None;
        }
        *byte = (bytes::hex_value(high)? << 4_u8) | bytes::hex_value(low)?;
    }
    Some(after)
}
