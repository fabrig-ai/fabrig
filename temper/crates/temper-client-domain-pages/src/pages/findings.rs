//! The person's findings in Needs you (temper/docs/design/client/pages/needs-you.md, 1).
use super::{
    Pages, Request,
    inbox::{Inbox, QuestionWords},
    needs,
};
use crate::pages::{Root, Routing};
use crate::{
    Limits,
    address::{Filter, InboxDetail, Kind, NeedKey, TaskNeed},
    forge,
    owner::Owner,
};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Key, Latest, Told, contract as c};
use skein_lib::{Env, List, Map, Queue, Set, Wall};
use temper_client_protocol_wire::v1 as w;
use temper_client_protocol_wire::v1::Record;

pub const PROJECTS: u32 = 4;
pub const ROWS: u32 = 128;
pub const CARDS: u32 = PROJECTS.checked_mul(ROWS).expect("finding rows fit");
pub use forge::findings::Id;

/// A question's rows, in the order its line names them (client/pages/needs-you.md, 1).
#[derive(Debug)]
pub struct Group<'a> {
    pub project: u32,
    pub noun: Box<[u8]>,
    pub phrase: Box<[u8]>,
    pub rows: Box<[&'a w::FindingRow]>,
}
impl Group<'_> {
    #[must_use]
    pub fn severity(&self) -> w::Severity {
        let mut highest = w::Severity::Low;
        for row in &self.rows {
            match &row.severity {
                w::Severity::High => return w::Severity::High,
                w::Severity::Medium => highest = w::Severity::Medium,
                w::Severity::Low => {}
            }
        }
        highest
    }
    #[must_use]
    pub fn oldest(&self) -> Wall {
        let mut oldest = None;
        for row in &self.rows {
            oldest = Some(match oldest {
                Some(at) => row.at.min(at),
                None => row.at,
            });
        }
        Wall::from_nanos(oldest.unwrap_or(0))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Closed,
    Hand,
    Route,
    Drop,
    Reject { claim: u32 },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Open { id: Id },
    Show { id: Id, mode: Mode },
    Area { id: Id, words: Box<[u8]> },
    Why { id: Id, words: Box<[u8]> },
    Goal { id: Id, task: u64 },
    Reason { id: Id, words: Box<[u8]> },
    Hand { id: Id },
    Route { id: Id },
    Backlog { id: Id },
    Drop { id: Id },
    RejectReason { id: Id, claim: u32, words: Box<[u8]> },
    Answer { id: Id, claim: u32, accept: bool },
}
#[derive(Debug)]
pub struct Card {
    pub id: Id,
    pub row: w::FindingRow,
    pub mode: Mode,
    pub area: Box<[u8]>,
    pub why: Box<[u8]>,
    pub why_beyond: u64,
    pub goal: Option<u64>,
    pub reason: Box<[u8]>,
    pub reason_beyond: u64,
    pub pending: Option<Key>,
    pub refusal: Option<w::FindingRefusal>,
    /// A send with an unknown outcome waits for the subject; it is never retried automatically.
    pub unconfirmed: bool,
}
impl Card {
    /// The forge's `mine` watch lists an ask only for its intended readers.
    #[must_use]
    pub const fn acceptance(&self) -> Option<&w::FindingAskRow> {
        self.row.ask.as_ref()
    }
    #[must_use]
    pub fn acceptance_pull(&self) -> Option<u64> {
        let ask = self.acceptance()?;
        let claim = self.row.claim.as_ref()?;
        if ask.claim == claim.number { claim.pull } else { None }
    }
    #[must_use]
    pub fn since(&self) -> Wall {
        Wall::from_nanos(if let Some(ask) = self.acceptance() { ask.since } else { self.row.at })
    }
    #[must_use]
    pub const fn can_answer(&self) -> bool {
        self.pending.is_none() && !self.unconfirmed
    }
    #[must_use]
    pub fn can_reject(&self) -> bool {
        self.can_answer() && self.reason_beyond == 0 && !self.reason.trim_ascii().is_empty() && self.reason.len() <= 200
    }
    #[must_use]
    pub fn can_hand(&self) -> bool {
        self.pending.is_none() && !self.area.is_empty() && self.why_beyond == 0 && line(&self.why, 200)
    }
    #[must_use]
    pub fn can_drop(&self) -> bool {
        self.pending.is_none()
            && self.reason_beyond == 0
            && !self.reason.trim_ascii().is_empty()
            && self.reason.len() <= 400
    }
}
#[derive(Debug)]
struct Watched {
    project: u32,
    handle: Handle,
    open_handle: Option<Handle>,
    open_document: Option<w::Findings>,
    open_ended: bool,
    goals_handle: Option<Handle>,
    goals: Option<Box<c::Tasks>>,
    document: Option<w::Findings>,
    ended: bool,
    too_large: Option<jig_client::TooLarge>,
    group_too_large: Option<jig_client::TooLarge>,
    goals_too_large: Option<jig_client::TooLarge>,
    cards: List<Card>,
}
#[derive(Debug)]
#[expect(
    clippy::partial_pub_fields,
    reason = "project watches are private; count truncation and the shown card are view facts"
)]
pub struct Store {
    projects: List<Watched>,
    background: Option<u32>,
    pub more: bool,
    pub shown: Option<Id>,
    // Session watches count down below the four fixed handles; page-local reads grow up.
    next: u64,
}
impl Store {
    pub(super) fn new() -> Self {
        Self {
            projects: List::with_capacity(super::decided::WITH_LAUNCHPAD),
            background: None,
            more: false,
            shown: None,
            next: u64::MAX.checked_sub(4).expect("reserved findings handles"),
        }
    }
    #[must_use]
    pub fn group<'a>(&'a self, need: Need<'_>) -> Option<Group<'a>> {
        let Need::Existing(needs::Need::Card(card)) = need else { return None };
        let project = card.project?;
        let parsed = question(need)?;
        for held in &self.projects {
            if self.background == Some(project)
                || held.project != project
                || held.open_ended
                || held.group_too_large.is_some()
            {
                continue;
            }
            let document = held.open_document.as_ref()?;
            let mut rows = List::with_capacity(crate::question::FINDINGS);
            for id in &parsed.findings {
                if id.project != project {
                    continue;
                }
                for row in &document.rows {
                    if row.number == id.number && row.state == w::FindingState::New {
                        rows.push(row).expect("named findings bounded");
                        break;
                    }
                }
            }
            if rows.is_empty() {
                return None;
            }
            let label = parsed.group.unwrap_or(crate::question::Group { noun: Box::default(), phrase: Box::default() });
            return Some(Group { project, noun: label.noun, phrase: label.phrase, rows: rows.into_boxed() });
        }
        None
    }
    fn ready(&self, need: Need<'_>) -> bool {
        let Need::Existing(needs::Need::Card(card)) = need else { return true };
        if self.background != card.project
            && let Some(parsed) = question(need)
            && !parsed.findings.is_empty()
        {
            for held in &self.projects {
                if Some(held.project) == card.project {
                    return held.open_document.is_some() || held.open_ended || held.group_too_large.is_some();
                }
            }
        }
        true
    }
    #[must_use]
    pub fn too_large(&self, filter: Filter) -> Box<[jig_client::TooLarge]> {
        let mut refusals = List::with_capacity(self.projects.len());
        if filter.goal.is_none() && (filter.kind.is_none() || filter.kind == Some(Kind::Finding)) {
            for held in &self.projects {
                if self.background != Some(held.project)
                    && (filter.project.is_none() || filter.project == Some(held.project))
                    && let Some(refused) = held.too_large
                {
                    refusals.push(refused).expect("one refusal per watched project");
                }
            }
        }
        refusals.into_boxed()
    }
    #[must_use]
    pub fn group_too_large(&self, need: Need<'_>) -> Option<jig_client::TooLarge> {
        let Need::Existing(needs::Need::Card(card)) = need else { return None };
        let project = card.project?;
        if question(need)?.findings.is_empty() {
            return None;
        }
        for held in &self.projects {
            if held.project == project {
                return held.group_too_large;
            }
        }
        None
    }
    #[must_use]
    pub fn goals_too_large(&self, id: Id) -> Option<jig_client::TooLarge> {
        for held in &self.projects {
            if held.project == id.project {
                return held.goals_too_large;
            }
        }
        None
    }
    #[must_use]
    pub fn cards(&self) -> Box<[&Card]> {
        let mut cards = List::with_capacity(CARDS);
        for project in &self.projects {
            if self.background == Some(project.project) || project.too_large.is_some() {
                continue;
            }
            for card in &project.cards {
                cards.push(card).expect("finding rows bounded");
            }
        }
        cards.into_boxed()
    }
    #[must_use]
    pub fn project_too_large(&self, project: u32) -> Option<jig_client::TooLarge> {
        for held in &self.projects {
            if held.project == project {
                return held.too_large;
            }
        }
        None
    }
    pub(super) fn document(&self, project: u32) -> Option<&w::Findings> {
        for held in &self.projects {
            if held.project == project {
                return held.document.as_ref();
            }
        }
        None
    }
    pub(super) fn launchpad_failed(&self, project: u32) -> bool {
        for held in &self.projects {
            if held.project == project {
                return held.ended || held.too_large.is_some();
            }
        }
        false
    }
    pub(super) fn complete(&self, project: u32) -> bool {
        for held in &self.projects {
            if held.project == project
                && self.background != Some(project)
                && held.too_large.is_none()
                && let Some(document) = &held.document
            {
                return !document.cut;
            }
        }
        false
    }
    #[must_use]
    pub fn areas(&self, id: Id) -> &[w::AreaRow] {
        for project in &self.projects {
            if project.project == id.project
                && let Some(document) = &project.document
            {
                return document.areas.as_slice();
            }
        }
        &[]
    }
    #[must_use]
    pub fn goals(&self, id: Id) -> &[c::TaskLine] {
        for project in &self.projects {
            if project.project == id.project
                && project.goals_too_large.is_none()
                && let Some(goals) = &project.goals
            {
                return goals.rows.as_slice();
            }
        }
        &[]
    }
    #[must_use]
    pub fn cut(&self, project: Option<u32>) -> bool {
        if project.is_none() && self.more {
            return true;
        }
        for held in &self.projects {
            if self.background != Some(held.project)
                && (project.is_none() || project == Some(held.project))
                && held.too_large.is_none()
                && let Some(document) = &held.document
                && document.cut
            {
                return true;
            }
        }
        false
    }
    #[must_use]
    pub fn cut_for(&self, filter: Filter) -> bool {
        if filter.goal.is_some() || (filter.kind.is_some() && filter.kind != Some(Kind::Finding)) {
            return false;
        }
        self.cut(filter.project)
    }
    pub(super) fn sent(&mut self, id: Id, key: Key) {
        if let Some(card) = self.card_mut(id) {
            sent(card, key);
        }
    }
    pub(super) fn backlog_answered(&mut self, id: Id, outcome: &jig_client::Outcome, limits: forge::Limits) -> bool {
        let outcome = forge::findings::outcome(outcome, limits);
        if let Some(card) = self.card_mut(id) {
            finished(card, outcome.as_ref());
        }
        let Some(w::Outcome::Triaged(_)) = outcome else { return false };
        true
    }
    fn card_mut(&mut self, id: Id) -> Option<&mut Card> {
        for project in self.projects.iter_mut() {
            if project.project == id.project {
                for card in project.cards.iter_mut() {
                    if card.id == id {
                        return Some(card);
                    }
                }
            }
        }
        None
    }
    #[expect(clippy::too_many_lines, reason = "each finding tell stays beside its watch or request correlation")]
    pub(super) fn told(&mut self, told: &Told, client: &Client, limits: forge::Limits) -> bool {
        for project in self.projects.iter_mut() {
            if let Told::Changed { handle } = told {
                if project.open_handle == Some(*handle) {
                    if let Some(document) = client.document(*handle) {
                        project.group_too_large = document.too_large;
                        if project.group_too_large.is_some() {
                            return true;
                        }
                        if document.state == jig_client::State::Ended {
                            project.open_document = None;
                            project.open_ended = true;
                        } else if let Some(Latest::Family(record)) = document.latest
                            && let Some(document) = forge::findings::document(record, &limits)
                            && document.project == project.project
                        {
                            project.open_document = Some(document);
                        }
                    }
                    return true;
                }
                if *handle == project.handle {
                    let Some(document) = client.document(*handle) else { return true };
                    project.too_large = document.too_large;
                    if project.too_large.is_none()
                        && let Some(Latest::Family(record)) = document.latest
                        && let Some(document) = forge::findings::document(record, &limits)
                        && document.project == project.project
                    {
                        let mut cards = List::with_capacity(ROWS);
                        for row in &document.rows {
                            if row.ask.is_none() && row.state != w::FindingState::New && raised(row).is_none() {
                                continue;
                            }
                            let mut held = None;
                            for (index, card) in project.cards.iter().enumerate() {
                                if card.id.number == row.number {
                                    held = Some(u32::try_from(index).expect("bounded rows"));
                                    break;
                                }
                            }
                            let card = match held {
                                Some(index) => {
                                    let mut card = project.cards.swap_remove(index).expect("held finding");
                                    if ask_claim(&card.row) == ask_claim(row) {
                                        card.row = row.clone();
                                        card.unconfirmed = false;
                                        Some(card)
                                    } else {
                                        None
                                    }
                                }
                                None => None,
                            };
                            let card = if let Some(card) = card {
                                card
                            } else {
                                Card {
                                    id: Id { project: project.project, number: row.number },
                                    row: row.clone(),
                                    mode: Mode::Closed,
                                    area: Box::default(),
                                    why: Box::default(),
                                    why_beyond: 0,
                                    goal: None,
                                    reason: Box::default(),
                                    reason_beyond: 0,
                                    pending: None,
                                    refusal: None,
                                    unconfirmed: false,
                                }
                            };
                            cards.push(card).expect("document rows bounded");
                        }
                        project.cards = cards;
                        project.document = Some(document);
                        project.ended = false;
                    }
                    return true;
                }
                if project.goals_handle == Some(*handle) {
                    let Some(document) = client.document(*handle) else { return true };
                    project.goals_too_large = document.too_large;
                    if project.goals_too_large.is_none() {
                        project.goals = match document.latest {
                            Some(Latest::Jig(c::Delivery::Tasks(rows))) => Some(rows.clone()),
                            Some(Latest::Family(_) | Latest::Jig(_)) | None => None,
                        };
                    }
                    return true;
                }
            }
            if let Told::Ended { handle, .. } = told {
                if project.open_handle == Some(*handle) {
                    project.open_document = None;
                    project.group_too_large = None;
                    project.open_ended = true;
                    return true;
                }
                if *handle == project.handle {
                    project.cards.clear();
                    project.document = None;
                    project.ended = true;
                    project.too_large = None;
                    return true;
                }
                if project.goals_handle == Some(*handle) {
                    project.goals = None;
                    project.goals_too_large = None;
                    return true;
                }
            }
            if let Told::Answered { key, .. } | Told::Pending { key } = told {
                for card in project.cards.iter_mut() {
                    if card.pending != Some(*key) {
                        continue;
                    }
                    if let Some(outcome) = send_outcome(told, client, *key) {
                        finished(card, forge::findings::outcome(outcome, limits).as_ref());
                    }
                    return true;
                }
            }
        }
        false
    }
}
fn finished(card: &mut Card, outcome: Option<&w::Outcome>) {
    card.pending = None;
    card.refusal =
        if let Some(w::Outcome::FindingRefused(refused)) = outcome { Some(refused.reason.clone()) } else { None };
    card.unconfirmed = card.refusal.is_none();
}
pub(super) fn send_outcome<'a>(told: &'a Told, client: &Client, key: Key) -> Option<&'a jig_client::Outcome> {
    if let Told::Answered { outcome, .. } = told {
        Some(outcome)
    } else if let Told::Pending { .. } = told
        && let Some(pending) = client.pending(key)
        && pending.progress == jig_client::Progress::Unknown
    {
        Some(&jig_client::Outcome::Unknown)
    } else {
        None
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Need<'a> {
    Existing(needs::Need<'a>),
    /// An open inbox row whose card has not answered a read.
    Row(&'a c::InboxEntry),
    Finding(&'a Card),
}
fn question(need: Need<'_>) -> Option<crate::question::Parsed> {
    let Need::Existing(needs::Need::Card(card)) = need else { return None };
    match card.question_words()? {
        QuestionWords::Whole(words) => Some(crate::question::parse(words, false)),
        QuestionWords::Reading(_) | QuestionWords::Cut(_) => None,
    }
}

fn ask_claim(row: &w::FindingRow) -> Option<u32> {
    if let Some(ask) = &row.ask { Some(ask.claim) } else { None }
}

fn raised(row: &w::FindingRow) -> Option<needs::Holds> {
    let Some(w::FindingDelivery::Held(w::FindingHeld { task, state, raised: true, .. })) = &row.delivery else {
        return None;
    };
    let blocked = match state {
        w::FindingHoldingState::Delivered => false,
        w::FindingHoldingState::Blocked => true,
        w::FindingHoldingState::Heard(_) | w::FindingHoldingState::Deferred(_) | w::FindingHoldingState::Settled => {
            return None;
        }
    };
    Some(needs::Holds::Raised { task: *task, blocked })
}

/// A finding's holder reason, or another card's reach (client/pages/needs-you.md, 1).
#[must_use]
pub fn why(root: &dyn Root, need: Need<'_>) -> Option<needs::Why> {
    let card = match need {
        Need::Existing(need) => return needs::why(root, need),
        Need::Row(_) => return None,
        Need::Finding(card) => card,
    };
    let document = root.pages().needs().findings().document(card.id.project)?;
    let holds = if let Some(ask) = card.acceptance() {
        needs::Holds::Accept { raised: ask.raised }
    } else if let Some(raised) = raised(&card.row) {
        raised
    } else if let Some(name) = &card.row.area {
        needs::Holds::Area { name: name.clone() }
    } else {
        match super::tell::route(document, None) {
            super::tell::Goes::Triager { holder: super::team::Holder::Party(party), .. }
                if match root.pages().me(root.client()) {
                    Some(me) => me.party.number == party,
                    None => false,
                } =>
            {
                needs::Holds::Triager
            }
            super::tell::Goes::Triager { .. } | super::tell::Goes::Area { .. } | super::tell::Goes::Owners { .. } => {
                needs::Holds::Owner
            }
        }
    };
    Some(needs::Why::Finding { project: card.id.project, holds })
}
/// Findings counted once across the open cards (client/pages/home.md, 1, Counted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    pub high: u32,
    pub medium: u32,
    pub low: u32,
    pub only: bool,
}
#[expect(clippy::derivable_impls, reason = "the step subset writes defaults explicitly")]
impl Default for Counted {
    fn default() -> Self {
        Self { high: 0, medium: 0, low: 0, only: false }
    }
}
impl Counted {
    #[must_use]
    pub fn total(self) -> u32 {
        self.high
            .checked_add(self.medium)
            .expect("counted findings fit")
            .checked_add(self.low)
            .expect("counted findings fit")
    }
    fn add(&mut self, seen: &mut Set<Id>, id: Id, severity: &w::Severity) {
        if !seen.insert(id).expect("open cards' findings fit") {
            return;
        }
        let count = match severity {
            w::Severity::High => &mut self.high,
            w::Severity::Medium => &mut self.medium,
            w::Severity::Low => &mut self.low,
        };
        *count = count.checked_add(1).expect("open cards' findings fit");
    }
}
#[must_use]
pub fn counted(store: &Store, open: &[Need<'_>]) -> Counted {
    let mut counts = Counted { only: !open.is_empty(), ..Counted::default() };
    let capacity = u32::try_from(open.len())
        .expect("open cards fit")
        .checked_mul(crate::question::FINDINGS)
        .expect("open cards' findings fit");
    let mut seen = Set::with_capacity(capacity);
    for need in open {
        match need {
            Need::Finding(card) => counts.add(&mut seen, card.id, &card.row.severity),
            Need::Row(_) => counts.only = false,
            Need::Existing(_) => match store.group(*need) {
                Some(group) => {
                    for row in &group.rows {
                        counts.add(&mut seen, Id { project: group.project, number: row.number }, &row.severity);
                    }
                }
                None => counts.only = false,
            },
        }
    }
    counts
}
impl Need<'_> {
    #[must_use]
    pub fn severity(self, store: &Store) -> Option<w::Severity> {
        match self {
            Self::Finding(card) => Some(card.row.severity.clone()),
            Self::Row(_) => None,
            Self::Existing(_) => match store.group(self) {
                Some(group) => Some(group.severity()),
                None => None,
            },
        }
    }
    #[must_use]
    pub fn same(self, other: Self) -> bool {
        if let Self::Existing(needs::Need::Stock(row)) = self {
            other.key() == Some(NeedKey::Stock(row.project))
        } else {
            self.subject() == other.subject()
        }
    }
    /// The same address identity for a row and its loaded card.
    #[must_use]
    pub fn key(self) -> Option<NeedKey> {
        match self {
            Self::Finding(card) => Some(NeedKey::Finding(card.id)),
            Self::Existing(needs::Need::Approval(row)) => Some(NeedKey::Approval(row.task)),
            Self::Existing(needs::Need::Follow { row, .. }) => {
                Some(NeedKey::Follow { project: row.project, follow: row.follow, after: row.after })
            }
            Self::Existing(needs::Need::Stock(row)) => Some(NeedKey::Stock(row.project)),
            Self::Existing(needs::Need::Card(card)) => object_key(card.object),
            Self::Row(row) => object_key(row.card_key()),
        }
    }
    pub(super) fn subject(self) -> Option<needs::Subject> {
        match self {
            Self::Existing(need) => Some(needs::Subject::Object(need.object()?)),
            Self::Row(row) => Some(needs::Subject::Object(row.card_key())),
            Self::Finding(card) => Some(needs::Subject::Finding(card.id)),
        }
    }
    #[must_use]
    pub fn open(self) -> super::Act {
        match self.subject() {
            Some(needs::Subject::Object(object)) => super::Act::Needs(needs::Act::Open { object }),
            Some(needs::Subject::Finding(id)) => super::Act::Finding(Act::Open { id }),
            None => {
                let Self::Existing(needs::Need::Stock(row)) = self else { unreachable!("only stock has no subject") };
                super::Act::Go { address: crate::Address::Settings { project: row.project } }
            }
        }
    }
    #[must_use]
    pub fn ready(self, root: &dyn Root) -> bool {
        match self {
            Self::Existing(need) => needs::ready(root, need) && root.pages().needs().findings().ready(self),
            Self::Finding(_) => true,
            Self::Row(_) => false,
        }
    }
    fn at(self, inbox: &Inbox) -> Wall {
        match self {
            Self::Finding(card) => card.since(),
            Self::Row(row) => row.at.unwrap_or(Wall::EPOCH),
            Self::Existing(need) => need.at(inbox),
        }
    }
}
pub(super) fn object_key(object: c::ObjectKey) -> Option<NeedKey> {
    let (task, at) = match object {
        c::ObjectKey::Question { task, message } => (task, TaskNeed::Question(message)),
        c::ObjectKey::Words { task, message } => (task, TaskNeed::Words(message)),
        c::ObjectKey::Escalation(task) => (task, TaskNeed::Held),
        c::ObjectKey::PersonTask(task) => (task, TaskNeed::PersonTask),
        c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Task(task), number }) => {
            (task, TaskNeed::Proposal(number))
        }
        c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Party(party), number }) => {
            return Some(NeedKey::PartyProposal { party, number });
        }
        c::ObjectKey::Task(_) | c::ObjectKey::Result(_) | c::ObjectKey::Note { .. } => return None,
    };
    Some(NeedKey::Task { task, at: Some(at) })
}

fn addressed_index(inbox: &Inbox, rows: &[Need<'_>], key: NeedKey) -> Option<usize> {
    let mut found = None;
    // A whole answer can disambiguate a bare task. Between whole answers keep
    // its last identity; never fall through to a different need on that task.
    let resolved = if inbox.whole_needs() { key } else { inbox.bare_key.unwrap_or(key) };
    for (index, need) in rows.iter().enumerate() {
        let Some(candidate) = need.key() else { continue };
        let matches_key = if let NeedKey::Task { task, at: None } = resolved {
            if !inbox.whole_needs() {
                return None;
            }
            if let NeedKey::Task { task: candidate, .. } = candidate { task == candidate } else { false }
        } else {
            resolved == candidate
        };
        if matches_key {
            // A card retained for a pending send is not a live need once its row leaves.
            if let Need::Existing(needs::Need::Card(card)) = need
                && inbox.need_row(card.object).is_none()
            {
                continue;
            }
            if let Some((_, first)) = found
                && first != candidate
            {
                return None;
            }
            found = Some((index, candidate));
        }
    }
    let (index, candidate) = found?;
    if inbox.bare_key.is_none() || inbox.bare_key == Some(candidate) { Some(index) } else { None }
}

impl needs::Session {
    #[must_use]
    pub const fn findings(&self) -> &Store {
        &self.findings
    }
    pub(super) fn finding_count(&self, project: Option<u32>) -> u32 {
        let mut count = 0_u32;
        for held in &self.findings.projects {
            if (project.is_none() || project == Some(held.project)) && held.too_large.is_none() {
                for card in &held.cards {
                    if !self.finding_answered(card.id) {
                        count = count.checked_add(1).expect("finding rows bounded");
                    }
                }
            }
        }
        count
    }
    #[must_use]
    pub fn all<'a>(&'a self, inbox: &'a Inbox, approvals: &'a forge::approvals::Approvals) -> Box<[Need<'a>]> {
        if !inbox.known() && inbox.detail.is_none() {
            return Box::default();
        }
        let existing = self.existing_needs(inbox, approvals);
        let include_findings =
            inbox.filter.goal.is_none() && (inbox.filter.kind.is_none() || inbox.filter.kind == Some(Kind::Finding));
        let mut rows = List::with_capacity(
            existing
                .len()
                .checked_add(inbox.rows.len())
                .expect("needs fit")
                .checked_add(if include_findings { self.finding_count(inbox.filter.project) } else { 0 })
                .expect("needs fit"),
        );
        for need in &existing {
            if let needs::Need::Card(card) = need
                && card.page.is_none()
                && !card.withdraw_unread
            {
                continue;
            }
            rows.push(Need::Existing(*need)).expect("needs fit");
        }
        for row in &inbox.rows {
            if self.answered_here(row.card_key())
                || match inbox.filter.kind {
                    Some(kind) => super::inbox::kind(kind) != Some(row.group()),
                    None => false,
                }
                || match inbox.filter.project {
                    Some(project) => !row.shows_in(project),
                    None => false,
                }
            {
                continue;
            }
            let mut read = false;
            for card in inbox.needs() {
                read |= card.object == row.card_key() && (card.page.is_some() || card.withdraw_unread);
            }
            if !read {
                rows.push(Need::Row(row)).expect("needs rows fit");
            }
        }
        if include_findings {
            for held in &self.findings.projects {
                if (inbox.filter.project.is_none() || inbox.filter.project == Some(held.project))
                    && held.too_large.is_none()
                {
                    for card in &held.cards {
                        if !self.finding_answered(card.id) {
                            rows.push(Need::Finding(card)).expect("needs fit");
                        }
                    }
                }
            }
        }
        // Compute a group's severity once, since it parses the question's words.
        let mut ordered = Map::with_capacity(rows.len());
        for (index, need) in rows.iter().enumerate() {
            let severity = need.severity(&self.findings);
            let rank = match severity {
                Some(w::Severity::High) | None => 0_u8,
                Some(w::Severity::Medium) => 1,
                Some(w::Severity::Low) => 2,
            };
            let later = match need {
                Need::Existing(need) => self.need_later(*need),
                Need::Finding(_) => false,
                Need::Row(row) => self.later(row.card_key()),
            };
            ordered.insert((later, rank, need.at(inbox), index), *need).expect("one key per need");
        }
        rows.clear();
        for (_, need) in &ordered {
            rows.push(*need).expect("ordered needs fit");
        }
        rows.into_boxed()
    }
    /// Every open needs row, plus the approvals, owner notices and findings merged by `all`.
    /// Unread rows concern no known findings (client/pages/home.md, 1, Counted).
    #[must_use]
    pub fn counted(&self, inbox: &Inbox, approvals: &forge::approvals::Approvals) -> super::home::Needs {
        if !inbox.answered(c::InboxReadGroup::Needs) {
            return super::home::Needs::Unknown;
        }
        let open = self.all(inbox, approvals);
        let mut count = 0_u32;
        let mut read = List::with_capacity(u32::try_from(open.len()).expect("open needs fit"));
        for need in &open {
            // Unread rows are counted by the row loop below, not as extra cards.
            if let Need::Row(_) = need {
                continue;
            }
            if let Need::Existing(needs::Need::Card(card)) = need {
                let mut present = false;
                for row in &inbox.rows {
                    present |= row.card_key() == card.object;
                }
                if !present {
                    continue;
                }
            } else {
                count = count.checked_add(1).expect("open needs fit");
            }
            read.push(*need).expect("read needs fit");
        }
        let mut findings = counted(&self.findings, read.as_slice());
        let mut row_count = 0_u32;
        for row in &inbox.rows {
            if self.answered_here(row.card_key())
                || match inbox.filter.kind {
                    Some(kind) => super::inbox::kind(kind) != Some(row.group()),
                    None => false,
                }
                || match inbox.filter.project {
                    Some(project) => !row.shows_in(project),
                    None => false,
                }
            {
                continue;
            }
            row_count = row_count.checked_add(1).expect("open needs fit");
            let mut drawn = false;
            for need in &read {
                if let Need::Existing(needs::Need::Card(card)) = need {
                    drawn |= card.object == row.card_key();
                }
            }
            if !drawn {
                findings.only = false;
            }
        }
        if let Some(total) = inbox.launchpad_total() {
            let outside_window = total.saturating_sub(inbox.rows.len());
            if outside_window > 0 {
                findings.only = false;
            }
            row_count = row_count.checked_add(outside_window).expect("project needs fit");
        }
        count = count.checked_add(row_count).expect("open needs fit");
        super::home::Needs::Count {
            count,
            cut: inbox.cut[0] || approvals.more() > 0 || self.findings.cut_for(inbox.filter),
            findings,
        }
    }
    fn open_index(&self, inbox: &Inbox, rows: &[Need<'_>]) -> Option<usize> {
        if let Some(detail) = inbox.detail {
            return match detail {
                InboxDetail::Need(key) => addressed_index(inbox, rows, key),
                InboxDetail::Decided { .. } | InboxDetail::About { .. } => None,
            };
        }
        let selected = self.selected()?;
        for (index, need) in rows.iter().enumerate() {
            if need.subject() == Some(selected) {
                return Some(index);
            }
        }
        None
    }
    /// The explicitly open need, if still in the merged list.
    #[must_use]
    pub fn open_all<'a>(&'a self, inbox: &'a Inbox, approvals: &'a forge::approvals::Approvals) -> Option<Need<'a>> {
        if inbox.detail.is_none() {
            self.selected()?;
        }
        let rows = self.all(inbox, approvals);
        rows.get(self.open_index(inbox, &rows)?).copied()
    }
    #[must_use]
    pub fn shown_all<'a>(&'a self, inbox: &'a Inbox, approvals: &'a forge::approvals::Approvals) -> Option<Need<'a>> {
        let rows = self.all(inbox, approvals);
        let index = if inbox.detail.is_some() {
            self.open_index(inbox, &rows)?
        } else {
            self.open_index(inbox, &rows).unwrap_or(0)
        };
        rows.get(index).copied()
    }
    pub(super) fn next_open(&self, inbox: &Inbox, approvals: &forge::approvals::Approvals) -> Option<needs::Subject> {
        let rows = self.all(inbox, approvals);
        let next = self.open_index(inbox, &rows)?.checked_add(1).expect("index within needs");
        rows.get(next)?.subject()
    }
    /// Whether this answer advances the addressed card, and its successor before the press.
    pub(super) fn after_answer(
        &self,
        inbox: &Inbox,
        approvals: &forge::approvals::Approvals,
        subject: needs::Subject,
    ) -> Option<crate::Address> {
        let rows = self.all(inbox, approvals);
        let index = self.open_index(inbox, &rows)?;
        if rows.get(index)?.subject() != Some(subject) {
            return None;
        }
        let next = index.checked_add(1).expect("index within needs");
        let key = match rows.get(next) {
            Some(need) => need.key(),
            None => None,
        };
        Some(needs::address_for(inbox.filter, key))
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the dispatcher keeps each finding act with its validation and forge request"
)]
pub(super) fn act(
    pages: &mut Pages,
    env: &Env<Limits>,
    approvals: &forge::approvals::Approvals,
    act: Act,
    out: &mut Queue<Request>,
) {
    let id = match &act {
        Act::Open { id }
        | Act::Show { id, .. }
        | Act::Area { id, .. }
        | Act::Why { id, .. }
        | Act::Goal { id, .. }
        | Act::Reason { id, .. }
        | Act::Hand { id }
        | Act::Route { id }
        | Act::Backlog { id }
        | Act::Drop { id }
        | Act::RejectReason { id, .. }
        | Act::Answer { id, .. } => *id,
    };
    if pages.needs.finding_answered(id) {
        return;
    }
    if let Act::Open { .. } = act {
        needs::select(pages, Some(needs::Subject::Finding(id)));
        if let crate::Address::Inbox { .. } = pages.address {
            return;
        }
        out.push(Request::Show { address: crate::Address::Inbox { filter: Filter::ALL } });
        return;
    }
    let Some(bounds) = forge::wire_limits(&env.limits.forge) else { return };
    let mut goal_valid = false;
    if let Act::Route { .. } | Act::Goal { .. } = &act {
        let task = if let Act::Goal { task, .. } = &act {
            Some(*task)
        } else {
            match pages.needs.findings.card_mut(id) {
                Some(card) => card.goal,
                None => None,
            }
        };
        for row in pages.needs.findings.goals(id) {
            goal_valid |= Some(row.chip.task) == task;
        }
    }
    let mut area_valid = false;
    if let Act::Area { words, .. } = &act {
        for area in pages.needs.findings.areas(id) {
            area_valid |= area.name.as_ref() == words.as_ref();
        }
    }
    let Some(card) = pages.needs.findings.card_mut(id) else { return };
    if card.pending.is_some() {
        return;
    }
    if let Some(ask) = card.acceptance() {
        answer(card, ask.claim, act, &mut pages.serial, env, out);
        return;
    }
    let triage = match act {
        Act::Open { .. }
        | Act::RejectReason { .. }
        | Act::Answer { .. }
        | Act::Show { mode: Mode::Reject { .. }, .. } => return,
        Act::Show { mode, .. } => {
            card.mode = mode;
            return;
        }
        Act::Area { words, .. } => {
            if area_valid {
                card.area = words;
                card.refusal = None;
            }
            return;
        }
        Act::Why { words, .. } => {
            (card.why, card.why_beyond) = super::composer::held(words, 200);
            card.refusal = None;
            return;
        }
        Act::Reason { words, .. } => {
            (card.reason, card.reason_beyond) = super::composer::held(words, 400);
            card.refusal = None;
            return;
        }
        Act::Goal { task, .. } => {
            if goal_valid {
                card.goal = Some(task);
                card.refusal = None;
            }
            return;
        }
        Act::Hand { .. } => {
            if !card.can_hand() {
                return;
            }
            let Ok(hand) = ({
                let value = w::HandFinding {
                    project: id.project,
                    number: id.number,
                    area: card.area.clone(),
                    why: card.why.clone(),
                };
                match value.encode(&bounds) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }) else {
                return;
            };
            send(card, w::Request::HandFinding(hand), &mut pages.serial, env, out);
            return;
        }
        Act::Route { .. } => {
            if !goal_valid {
                return;
            }
            let Some(task) = card.goal else { return };
            let Ok(route) = ({
                let value = w::FindingRoute { task };
                match value.encode(&bounds) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }) else {
                return;
            };
            w::Triage::Route(route)
        }
        Act::Backlog { .. } => {
            let title = card.row.title.clone();
            let request = w::Request::TriageFinding(w::TriageFinding {
                project: id.project,
                number: id.number,
                act: w::Triage::Backlog,
            });
            if let Some(request) = forge::findings::request(id.project, request, env.limits.forge) {
                needs::backlog(pages, env, approvals, id, title, request, out);
            } else {
                pages.needs.say(needs::Toasted::NotSent, env.now);
            }
            return;
        }
        Act::Drop { .. } => {
            if !card.can_drop() {
                return;
            }
            let Ok(drop) = ({
                let value = w::FindingDrop { reason: card.reason.clone() };
                match value.encode(&bounds) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }) else {
                return;
            };
            w::Triage::Drop(drop)
        }
    };
    let Ok(triage) = ({
        let value = w::TriageFinding { project: id.project, number: id.number, act: triage };
        match value.encode(&bounds) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }) else {
        return;
    };
    send(card, w::Request::TriageFinding(triage), &mut pages.serial, env, out);
}
fn answer(card: &mut Card, current: u32, act: Act, serial: &mut u64, env: &Env<Limits>, out: &mut Queue<Request>) {
    if !card.can_answer() {
        return;
    }
    match act {
        Act::Show { mode: Mode::Reject { claim }, .. } if claim == current => {
            card.mode = Mode::Reject { claim };
        }
        Act::RejectReason { claim, words, .. } if claim == current && card.mode == (Mode::Reject { claim }) => {
            (card.reason, card.reason_beyond) = super::composer::held(words, 200);
            card.refusal = None;
        }
        Act::Answer { claim, accept, .. } if claim == current && (accept || card.can_reject()) => {
            let request = w::AnswerFinding {
                project: card.id.project,
                number: card.id.number,
                claim: Some(claim),
                accept,
                why: if accept { None } else { Some(card.reason.clone()) },
            };
            send(card, w::Request::AnswerFinding(request), serial, env, out);
        }
        Act::Open { .. }
        | Act::Show { .. }
        | Act::Area { .. }
        | Act::Why { .. }
        | Act::Goal { .. }
        | Act::Reason { .. }
        | Act::Hand { .. }
        | Act::Route { .. }
        | Act::Backlog { .. }
        | Act::Drop { .. }
        | Act::RejectReason { .. }
        | Act::Answer { .. } => {}
    }
}
fn line(words: &[u8], max: usize) -> bool {
    !words.trim_ascii().is_empty() && words.len() <= max && !words.contains(&b'\n') && !words.contains(&b'\r')
}
fn send(card: &mut Card, request: w::Request, serial: &mut u64, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(request) = forge::findings::request(card.id.project, request, env.limits.forge) else { return };
    *serial = serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: *serial };
    sent(card, key);
    out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
}
fn sent(card: &mut Card, key: Key) {
    card.pending = Some(key);
    card.refusal = None;
    card.unconfirmed = false;
}

// Goal menus follow the shown finding, including the phone's pager.
fn shown_route(root: &dyn Root) -> Option<u32> {
    let pages = root.pages();
    pages.address.inbox_filter()?;
    let inbox = pages.inbox()?;
    let session = pages.needs();
    for held in &session.findings.projects {
        for card in &held.cards {
            if card.mode == Mode::Route {
                let Need::Finding(shown) = session.shown_all(inbox, root.forge().approvals())? else { return None };
                return (shown.mode == Mode::Route).then_some(shown.id.project);
            }
        }
    }
    None
}

fn prioritize_addressed(root: &dyn Root, wanted: &mut List<u32>) {
    let crate::Address::InboxDetail { filter, detail: InboxDetail::Need(NeedKey::Finding(id)) } =
        *root.pages().address()
    else {
        return;
    };
    if wanted.is_empty()
        || wanted.as_slice().contains(&id.project)
        || filter.project.is_some()
        || filter.goal.is_some()
        || (filter.kind.is_some() && filter.kind != Some(Kind::Finding))
    {
        return;
    }
    let Some(me) = root.pages().me(root.client()) else { return };
    for row in &me.projects {
        if row.project == id.project {
            if wanted.len() == PROJECTS {
                wanted.swap_remove(PROJECTS.checked_sub(1).expect("projects are nonempty"));
            }
            wanted.push(id.project).expect("addressed finding fits the project window");
            return;
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the store correlates its person's, open findings' and goal menu watches together"
)]
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let mut wanted = super::decided::wanted(&*root);
    prioritize_addressed(root, &mut wanted);
    let more = match root.pages().me(root.client()) {
        Some(me) => wanted.len() == PROJECTS && me.projects.len() > wanted.len(),
        None => false,
    };
    let background = super::decided::keep_launchpad(&mut wanted, root.pages());
    let capacity = super::decided::WITH_LAUNCHPAD;
    let mut groups = Set::with_capacity(capacity);
    let pages = root.pages();
    for inbox in [pages.inbox(), pages.kept_inbox()].into_iter().flatten() {
        for card in &pages.needs().open(inbox) {
            if let Some(project) = card.project
                && wanted.as_slice().contains(&project)
                && let Some(parsed) = question(Need::Existing(needs::Need::Card(card)))
                && !parsed.findings.is_empty()
            {
                groups.insert(project).expect("open cards' projects fit");
            }
        }
    }
    let route = shown_route(&*root);
    let mut requests = Queue::uncapped();
    let parts = root.parts();
    let pages = parts.pages;
    let mut kept = List::with_capacity(capacity);
    for held in core::mem::replace(&mut pages.needs.findings.projects, List::with_capacity(capacity)).into_boxed() {
        if wanted.as_slice().contains(&held.project) {
            kept.push(held).expect("page projects and launchpad fit");
        } else {
            requests.push(jig_client::Event::Unwatch { handle: held.handle });
            if let Some(handle) = held.open_handle {
                requests.push(jig_client::Event::Unwatch { handle });
            }
            if let Some(handle) = held.goals_handle {
                requests.push(jig_client::Event::Unwatch { handle });
            }
        }
    }
    for project in wanted.into_boxed() {
        let mut present = false;
        for held in &kept {
            present |= held.project == project;
        }
        if !present && let Some(subject) = forge::findings::watch(project, &env.limits.forge) {
            let handle = Handle { asker: Owner::Pages.asker(), number: pages.needs.findings.next };
            pages.needs.findings.next = pages.needs.findings.next.checked_sub(1).expect("finding handles fit");
            kept.push(Watched {
                project,
                handle,
                open_handle: None,
                open_document: None,
                open_ended: false,
                goals_handle: None,
                goals: None,
                document: None,
                ended: false,
                too_large: None,
                group_too_large: None,
                goals_too_large: None,
                cards: List::with_capacity(ROWS),
            })
            .expect("page projects and launchpad fit");
            requests.push(jig_client::Event::Watch { handle, subject });
        }
    }
    pages.needs.findings.projects = kept;
    pages.needs.findings.background = background;
    pages.needs.findings.more = more;
    for held in pages.needs.findings.projects.iter_mut() {
        if groups.contains(&held.project) && held.open_handle.is_none() {
            if let Some(subject) =
                forge::findings::watching(held.project, Some(w::FindingState::New), false, &env.limits.forge)
            {
                let handle = Handle { asker: Owner::Pages.asker(), number: pages.needs.findings.next };
                pages.needs.findings.next = pages.needs.findings.next.checked_sub(1).expect("finding handles fit");
                held.open_handle = Some(handle);
                held.open_ended = false;
                requests.push(jig_client::Event::Watch { handle, subject });
            }
        } else if !groups.contains(&held.project)
            && let Some(handle) = held.open_handle.take()
        {
            held.open_document = None;
            held.group_too_large = None;
            held.open_ended = false;
            requests.push(jig_client::Event::Unwatch { handle });
        }
        let routing = route == Some(held.project);
        if routing && held.goals_handle.is_none() {
            if let Some(document) = parts.client.document(super::me_handle())
                && let Some(Latest::Jig(c::Delivery::Me(me))) = document.latest
                && let Some(query) = super::goals::query(me, held.project)
            {
                let handle = Handle { asker: Owner::Pages.asker(), number: pages.needs.findings.next };
                pages.needs.findings.next = pages.needs.findings.next.checked_sub(1).expect("finding handles fit");
                held.goals_handle = Some(handle);
                requests.push(jig_client::Event::Watch {
                    handle,
                    subject: jig_client::Watchable::Jig(c::Subject::Tasks {
                        query,
                        window: env.limits.client.domain.rows,
                    }),
                });
            }
        } else if !routing && let Some(handle) = held.goals_handle.take() {
            held.goals = None;
            held.goals_too_large = None;
            requests.push(jig_client::Event::Unwatch { handle });
        }
    }
    while let Some(event) = requests.pop() {
        root.request(env, Request::Client(event));
    }
}
