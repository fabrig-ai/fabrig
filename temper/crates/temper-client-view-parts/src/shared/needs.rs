//! Need marks and prompts (temper/docs/design/client/tui/pages/launchpad.md, 2, 5 and 6).
use super::{NeedLine, Question, need_line, question::for_card};
use crate::{
    common::{approval, ask, inbox},
    forge_sign_in::Forges,
    words::Words,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Wall};
use temper_client_domain::{
    Address, Domain,
    address::Filter,
    forge::approvals::Yours,
    pages::needs::{self, Need},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedMark {
    Question,
    Money,
    SignOff,
    Other,
}

/// The identity of a prompt in a launchpad walk, not necessarily an inbox object.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedTarget {
    Object(c::ObjectKey),
    Stock { project: u32 },
    RoleFile { project: u32, file: u64 },
}

impl NeedTarget {
    /// A walk normally opens Needs you, but the stock notice has a settings page of its own.
    #[must_use]
    pub const fn web_page(self, project: Option<u32>) -> Address {
        match self {
            Self::Object(_) => Address::Inbox { filter: Filter { project, ..Filter::ALL } },
            Self::Stock { project } => Address::Settings { project },
            Self::RoleFile { project, .. } => {
                Address::Inbox { filter: Filter { project: Some(project), ..Filter::ALL } }
            }
        }
    }
}

#[derive(Debug)]
pub struct NeedPrompt {
    pub target: NeedTarget,
    pub project: Option<u32>,
    pub mark: NeedMark,
    /// As `need_line` says it.
    pub line: NeedLine,
    pub act: NeedAct,
    pub change: Option<u64>,
    pub since: Option<Wall>,
    pub overdue: Option<Wall>,
    pub path: Option<Box<[u8]>>,
    pub why: Option<Box<[u8]>>,
    pub ready: bool,
}

#[derive(Debug)]
pub enum NeedAct {
    /// A question the person may answer, as `shared::question` builds one.
    Answer(Question),
    /// The browser's review or sign-off words and the forge's review page.
    Review { words: Box<[u8]>, address: Box<[u8]> },
    /// Decided on the web.
    Web,
}

#[must_use]
pub fn need_prompts(root: &Domain, w: &Words) -> Box<[NeedPrompt]> {
    let Some(inbox) = root.pages().inbox() else { return Box::default() };
    if inbox.too_large(root.client()).is_some() {
        return Box::default();
    }
    let needs = root.pages().needs().needs(inbox, root.forge().approvals());
    let mut prompts = List::with_capacity(u32::try_from(needs.len()).expect("needs fit"));
    let forges = Forges::new();
    let budgets = super::budgets(root);
    for need in &needs {
        let (target, mark, act) = match need {
            Need::Card(card) => {
                let mark = match ask::read(card, w, budgets).kind {
                    ask::Kind::Question => NeedMark::Question,
                    ask::Kind::Funds { .. } => NeedMark::Money,
                    ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::PersonTask => NeedMark::Other,
                };
                let act = if card.group == c::InboxGroup::Questions || needs::chat_card(root, *need).is_some() {
                    match for_card(card, w, budgets) {
                        Some(question) => NeedAct::Answer(question),
                        None => NeedAct::Web,
                    }
                } else {
                    NeedAct::Web
                };
                (NeedTarget::Object(card.object), mark, act)
            }
            Need::Approval(row) => {
                let act = if row.yours == Yours::Counts {
                    match approval::address(row, &forges) {
                        Some(address) => NeedAct::Review { words: approval::review_words(row, w), address },
                        None => NeedAct::Web,
                    }
                } else {
                    NeedAct::Web
                };
                (NeedTarget::Object(c::ObjectKey::Task(row.task)), NeedMark::SignOff, act)
            }
            Need::Follow { key_task, .. } => {
                (NeedTarget::Object(c::ObjectKey::Task(*key_task)), NeedMark::Other, NeedAct::Web)
            }
            Need::Stock(row) => (NeedTarget::Stock { project: row.project }, NeedMark::Other, NeedAct::Web),
            Need::RoleFile(row) => (role_file_target(row), NeedMark::Other, NeedAct::Web),
        };
        let (since, overdue) = match need {
            Need::Card(card) => {
                let since = match &card.page {
                    Some(page) => inbox::waiting_since(page),
                    None => None,
                };
                let overdue = if let Some(row) = inbox.need_row(card.object)
                    && let Some(c::waits::Bound::At { at, then: c::AtBound::Overdue }) = row.bound
                {
                    Some(at)
                } else {
                    None
                };
                (since, overdue)
            }
            Need::Approval(row) => (Some(row.since), row.bound),
            Need::Follow { row, .. } => (Some(row.since), Some(row.bound)),
            Need::Stock(row) => (Some(Wall::from_nanos(row.since)), None),
            Need::RoleFile(row) => (Some(Wall::from_nanos(row.since)), None),
        };
        let path = super::path(root, w, *need);
        let why = super::why(root, w, *need);
        let ready = path.is_none() || needs::ready(root, *need);
        prompts
            .push(NeedPrompt {
                target,
                project: need.project(),
                mark,
                line: need_line(root, need, w, budgets),
                act,
                change: change(root, *need),
                since,
                overdue,
                path,
                why,
                ready,
            })
            .expect("needs fit");
    }
    prompts.into_boxed()
}

fn change(root: &Domain, need: Need<'_>) -> Option<u64> {
    let project = root.pages().project()?;
    if need.project() != Some(project) {
        return None;
    }
    let forge = root.forge_number();
    let card = match need {
        Need::Approval(row) => return Some(row.task),
        Need::Card(card) => card,
        Need::Follow { .. } | Need::Stock(_) | Need::RoleFile(_) => return None,
    };
    if let Some(task) = card.document()
        && task.project == project
        && temper_client_domain::forge::change::is_task(task, forge)
    {
        return Some(task.chip.task);
    }
    if let Some(path) = needs::path(root, need) {
        for node in &path.nodes {
            if node.kind == temper_client_protocol_wire::v1::NeedNodeKind::Change {
                return Some(node.task);
            }
        }
    }
    if let Some(c::ReadValue::Question(question)) = &card.page {
        if temper_client_domain::forge::change::procedure(&question.task, forge) {
            return Some(question.task.task);
        }
        if let Some(c::Requester::Task(asker)) = question.from
            && let Some(task) = root.pages().inbox()?.card_asker(asker, Some(project))
            && temper_client_domain::forge::change::is_task(task, forge)
        {
            return Some(asker);
        }
    }
    if let Some(c::ReadValue::PersonTask(task)) = &card.page
        && let c::TaskContractDocument::Approval { part, .. } = &task.contract
        && part.connector == forge
        && part.kind == c::PartKind::Procedure
        && let c::PartKey::Number(change) = part.key
        && task.requester == c::Requester::Task(change)
    {
        return Some(change);
    }
    None
}

fn role_file_target(row: &temper_client_domain::forge::approvals::RoleFileNeed) -> NeedTarget {
    // Like a task subject, this stays the same when a retry changes the row's words or commit.
    let hash = skein_lib::sha256::digest(&row.path);
    let prefix = hash.get(..8).expect("digest prefix").try_into().expect("eight-byte digest prefix");
    let file = u64::from_be_bytes(prefix);
    NeedTarget::RoleFile { project: row.project, file }
}
