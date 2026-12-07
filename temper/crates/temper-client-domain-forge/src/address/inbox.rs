//! Needs you detail identities (temper/docs/design/client/web/addresses.md, 1).
use super::{Address, Filter, Place, ProjectPage, decimal, parse_filter, print_filter, project_decimal, segment};
use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxDetail {
    Need(NeedKey),
    About { asker: u64, question: u64 },
    Decided { number: u32, project: Option<u32> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedKey {
    Task { task: u64, at: Option<TaskNeed> },
    Approval(u64),
    PartyProposal { party: u64, number: u64 },
    Follow { project: u32, follow: u32, after: [u8; 32] },
    Stock(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskNeed {
    Question(u64),
    Words(u64),
    Proposal(u64),
    Held,
    PersonTask,
}

impl InboxDetail {
    pub(super) fn within(self, scope: Option<u32>) -> Option<Self> {
        if let (Self::Decided { number, project: Some(project) }, Some(scope)) = (self, scope) {
            if scope == project { Some(Self::Decided { number, project: None }) } else { None }
        } else {
            Some(self)
        }
    }
}

pub(super) fn print(name: Option<&[u8]>, mut filter: Filter, detail: Option<InboxDetail>) -> Box<[u8]> {
    let scope = filter.project;
    let named;
    let base = if let Some(name) = name {
        named = bytes::concat(&[b"/", name, b"/needs"]);
        filter.project = None;
        named.as_ref()
    } else {
        b"/needs".as_slice()
    };
    let Some(detail) = detail else { return print_filter(base, filter, b"", b"") };
    let (path, field, value) = match detail {
        InboxDetail::Need(NeedKey::Task { task, at }) => {
            let path = bytes::concat(&[base, b"/", Decimal::of(task).as_bytes()]);
            let Some(at) = at else { return print_filter(&path, filter, b"", b"") };
            return print_filter(&path, filter, b"at=", &print_at(at));
        }
        InboxDetail::Need(NeedKey::Approval(change)) => {
            (bytes::concat(&[base, b"/approval/", Decimal::of(change).as_bytes()]), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::PartyProposal { party, number }) => {
            (pair(base, b"/proposal/", party, number), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::Stock(project)) => {
            (bytes::concat(&[base, b"/stock/", Decimal::of(u64::from(project)).as_bytes()]), b"".as_slice(), None)
        }
        InboxDetail::Need(NeedKey::Follow { project, follow, after }) => {
            let head = pair(base, b"/follow/", u64::from(project), u64::from(follow));
            let mut hex = [0; 64];
            for (byte, digits) in after.into_iter().zip(hex.as_chunks_mut::<2>().0) {
                *digits = [bytes::hex_digit(byte >> 4_u8), bytes::hex_digit(byte & 15)];
            }
            (bytes::concat(&[&head, b"/", &hex]), b"".as_slice(), None)
        }
        InboxDetail::About { asker, question } => (pair(base, b"/question/", asker, question), b"".as_slice(), None),
        InboxDetail::Decided { number, project } => (
            bytes::concat(&[base, b"/decided/", Decimal::of(u64::from(number)).as_bytes()]),
            b"in=".as_slice(),
            if scope.is_none() { project } else { None },
        ),
    };
    if let Some(value) = value {
        print_filter(&path, filter, field, Decimal::of(u64::from(value)).as_bytes())
    } else {
        print_filter(&path, filter, b"", b"")
    }
}

fn pair(base: &[u8], family: &[u8], first: u64, second: u64) -> Box<[u8]> {
    bytes::concat(&[base, family, Decimal::of(first).as_bytes(), b"/", Decimal::of(second).as_bytes()])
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
    if head == b"finding" && former_finding(tail) {
        return Place::Address(Address::Inbox { filter });
    }
    if let Some(detail) = parse_detail(head, tail, query)
        && let Some(detail) = detail.within(filter.project)
    {
        Place::Address(Address::InboxDetail { filter, detail })
    } else {
        Place::Missing
    }
}

pub(super) fn parse_named(path: &[u8], query: &[u8]) -> Option<ProjectPage> {
    let Filter { kind, goal, .. } = parse_filter(query);
    let detail = if path.is_empty() {
        None
    } else {
        let (head, tail) = segment(path);
        if head == b"finding" && former_finding(tail) { None } else { Some(parse_detail(head, tail, query)?) }
    };
    Some(ProjectPage::Inbox { kind, goal, detail })
}

// A saved link to a finding opens the same inbox list, without a detail.
fn former_finding(tail: &[u8]) -> bool {
    let (project, number) = segment(tail);
    project_decimal(project).is_some() && project_decimal(number).is_some()
}

fn parse_detail(head: &[u8], tail: &[u8], query: &[u8]) -> Option<InboxDetail> {
    let (first, rest) = segment(tail);
    let key = match head {
        b"approval" => NeedKey::Approval(decimal(tail)?),
        b"stock" => NeedKey::Stock(project_decimal(tail)?),
        b"proposal" => NeedKey::PartyProposal { party: decimal(first)?, number: decimal(rest)? },
        b"follow" => {
            let (follow, after) = segment(rest);
            NeedKey::Follow {
                project: project_decimal(first)?,
                follow: project_decimal(follow)?,
                after: parse_after(after)?,
            }
        }
        b"question" => return Some(InboxDetail::About { asker: decimal(first)?, question: decimal(rest)? }),
        b"decided" => {
            let project = if let Some(value) = field(query, b"in") { Some(project_decimal(value)?) } else { None };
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
