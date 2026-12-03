//! Session state for what needs the person (temper/docs/design/client/pages/README.md, temper/docs/design/client/root.md, 1.6).
use super::{
    Pages, Request, findings,
    inbox::{Card, Inbox},
};
use crate::pages::Root;
use crate::{Address, Limits, acts, address::Filter, forge, forge::approvals::Approvals, owner::Owner};
use alloc::boxed::Box;
use jig_client::{
    Client, Handle, Key, Latest, Outcome, State, Told,
    contract::{self, ActKind, ObjectKey, ReadValue, Text},
};
use skein_lib::{Duration, Env, List, Map, Queue, Time, Wall};

pub const HOLD: Duration = Duration::from_secs(5);
pub const TOAST: Duration = Duration::from_millis(4500);
pub const ANSWERED_ON_NEEDS: Duration = Duration::from_secs(600);
pub const ANSWERED_ON_HOME: Duration = Duration::from_secs(120);
/// Session memory holds at most 64 answered lines, Later marks and refusals each.
const CAPACITY: u32 = 64;
const LAUNCHPAD_ROWS: usize = 5;

/// One open card of Needs you: an inbox card, an approval or a follow's owner ask
/// (temper/docs/design/client/pages/needs-you.md, 1.2).
#[derive(Clone, Copy, Debug)]
pub enum Need<'a> {
    Card(&'a Card),
    Approval(&'a forge::approvals::Row),
    Follow { row: &'a forge::approvals::FollowNeed, key_task: u64 },
}
impl Need<'_> {
    /// The card's object, or `ObjectKey::Task` of the change or follow.
    #[must_use]
    pub fn object(self) -> ObjectKey {
        match self {
            Self::Card(card) => card.object,
            Self::Approval(row) => ObjectKey::Task(row.task),
            Self::Follow { key_task, .. } => ObjectKey::Task(key_task),
        }
    }
    #[must_use]
    pub const fn project(self) -> Option<u32> {
        match self {
            Self::Card(card) => card.project,
            Self::Approval(row) => Some(row.project),
            Self::Follow { row, .. } => Some(row.project),
        }
    }
    pub(super) fn at(self, inbox: &Inbox) -> Wall {
        let card = match self {
            Self::Approval(row) => return row.since,
            Self::Follow { row, .. } => return row.since,
            Self::Card(card) => card,
        };
        let since = if let Some(ReadValue::Question(row)) = &card.page {
            Some(row.since)
        } else if let Some(ReadValue::PersonTask(row)) = &card.page {
            row.since
        } else if let Some(ReadValue::Proposal(row)) = &card.page {
            Some(row.waiting.since)
        } else if let Some(ReadValue::Escalation(row)) = &card.page
            && let Some(hold) = &row.task.hold
        {
            hold.hold_wait_since
        } else {
            None
        };
        match since {
            Some(since) => since,
            None => match inbox.need_row(card.object) {
                Some(row) => row.at.unwrap_or(Wall::EPOCH),
                None => Wall::EPOCH,
            },
        }
    }
}
// The launchpad only needs a prefix of the same stable order, without allocating per frame.
enum Selection<'a> {
    All(List<Need<'a>>),
    Listed([Option<(Need<'a>, (bool, Wall))>; LAUNCHPAD_ROWS]),
}
impl<'a> Selection<'a> {
    fn add(&mut self, session: &Session, inbox: &Inbox, need: Need<'a>) {
        match self {
            Self::All(needs) => needs.push(need).expect("open needs fit"),
            Self::Listed(needs) => {
                let mut next = (need, session.order(inbox, need));
                let mut placed = false;
                for slot in needs {
                    if let Some(held) = slot {
                        if placed || next.1 < held.1 {
                            core::mem::swap(&mut next, held);
                            placed = true;
                        }
                    } else {
                        *slot = Some(next);
                        return;
                    }
                }
            }
        }
    }
}

// Only a live or held follow gets an ask. If a delivery doesn't name its task,
// the ended change can still identify the card, but it does not offer Later.
fn follow_key(row: &forge::approvals::FollowNeed) -> Option<u64> {
    row.task.or(row.change)
}

fn forge_count(approvals: &Approvals, project: Option<u32>) -> u32 {
    let mut count = 0_u32;
    for row in approvals.rows() {
        if project.is_none() || project == Some(row.project) {
            count = count.checked_add(1).expect("approval rows fit");
        }
    }
    for row in approvals.follows() {
        if (project.is_none() || project == Some(row.project)) && follow_key(row).is_some() {
            count = count.checked_add(1).expect("follow asks fit");
        }
    }
    count
}

/// Why a need reached the person (temper/docs/design/client/pages/README.md, Needs you, Why it reached you).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Reach { project: u32, reach: temper_protocol_reaches::Reach },
    Direct,
    Proposal,
    Held,
    Funds,
    Finding { project: u32, holds: Holds },
}
/// How a finding came to the person (client/pages/needs-you.md, 1, Why it reached you).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holds {
    Area { name: Box<[u8]> },
    Triager,
    Owner,
    Raised { task: u64, blocked: bool },
}
fn asking(card: &Card) -> Option<(Option<u64>, Option<Wall>)> {
    if let Some(ReadValue::Question(question)) = &card.page {
        let task = match question.from {
            Some(contract::Requester::Task(task)) => task,
            Some(contract::Requester::Person(_) | contract::Requester::Deployment { .. }) | None => question.task.task,
        };
        return Some((Some(task), Some(question.since)));
    }
    if let Some(ReadValue::PersonTask(task)) = &card.page
        && crate::question::in_words(task)
    {
        let requester = match task.requester {
            contract::Requester::Task(task) => Some(task),
            contract::Requester::Person(_) | contract::Requester::Deployment { .. } => None,
        };
        return Some((requester, task.since));
    }
    None
}
/// None where the need has no line, or its document does not say.
#[must_use]
pub fn why(root: &dyn Root, need: Need<'_>) -> Option<Why> {
    let Need::Card(card) = need else { return None };
    if let Some((task, since)) = asking(card) {
        let project = card.project?;
        let super::decided::Document::Delivered(document) = root.pages().decisions(project) else { return None };
        let mut newest: Option<&temper_client_protocol_wire::v1::Asked> = None;
        for row in &document.asked {
            if Some(row.task) == task
                && match since {
                    Some(at) => row.at <= at.as_nanos(),
                    None => true,
                }
                && match newest {
                    Some(at) => row.at > at.at,
                    None => true,
                }
            {
                newest = Some(row);
            }
        }
        if let Some(row) = newest
            && let Some(reach) = temper_protocol_reaches::reach_from(&row.reach)
            && !reach.decided()
        {
            return Some(Why::Reach { project, reach });
        }
        return if document.cut { None } else { Some(Why::Direct) };
    }
    match card.group {
        contract::InboxGroup::Proposals => Some(Why::Proposal),
        contract::InboxGroup::Escalations => {
            if let Some(ReadValue::Escalation(held)) = &card.page
                && let Some(hold) = &held.task.hold
                && hold.reason == contract::HoldCategory::Budget
            {
                return Some(Why::Funds);
            }
            Some(Why::Held)
        }
        contract::InboxGroup::Words
        | contract::InboxGroup::Questions
        | contract::InboxGroup::PersonTasks
        | contract::InboxGroup::Results
        | contract::InboxGroup::Replies => None,
    }
}
/// False while a question's project's `decided` document is watched and not yet delivered.
#[must_use]
pub fn ready(root: &dyn Root, need: Need<'_>) -> bool {
    let Need::Card(card) = need else { return true };
    if (asking(card).is_some() || card.group == contract::InboxGroup::Questions)
        && let Some(project) = card.project
        && let super::decided::Document::Unknown = root.pages().decisions(project)
    {
        return false;
    }
    true
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Choose { object: ObjectKey, words: Box<[u8]> },
    OpenReply { object: ObjectKey },
    CancelReply,
    Dismiss,
    SendReply { object: ObjectKey },
    Later { object: ObjectKey },
    Undo { subject: Subject },
    Open { object: ObjectKey },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    Choice(Box<[u8]>),
    Reply(Box<[u8]>),
    Backlog,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Object(ObjectKey),
    Finding(findings::Id),
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::partial_pub_fields,
    reason = "the line is public; its held send and correlation are session bookkeeping"
)]
pub struct Answered {
    pub subject: Subject,
    pub project: u32,
    pub title: Box<[u8]>,
    pub label: Label,
    pub at: Wall,
    held: Option<(jig_client::Ask, Time)>,
    key: Option<Key>,
    report_bound: Option<u32>,
}
impl Answered {
    fn new(subject: Subject, project: u32, title: Box<[u8]>, label: Label, report_bound: Option<u32>) -> Self {
        Self { subject, project, title, label, at: Wall::EPOCH, held: None, key: None, report_bound }
    }
    #[must_use]
    pub const fn held(&self) -> bool {
        self.held.is_some()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Toasted {
    TellFiled {
        project: u32,
        goes: Option<super::tell::Goes>,
    },
    AreaHanded {
        title: Box<[u8]>,
        revision: u32,
    },
    AreasGivenBack {
        revision: u32,
    },
    AreasProposed,
    /// A way's act answered: its name and revision (client/pages/settings.md, 2).
    Way {
        name: Box<[u8]>,
        revision: u32,
        kept: bool,
    },
    AwayOn {
        project: u32,
        until: Option<Wall>,
    },
    StopApplied,
    StopProposed,
    KeptAsking,
    KeepAskingRefused,
    AwayOff,
    AwayRefused,
    AwayAll {
        on: bool,
        changed: u32,
        sent: u32,
    },
    Overturned,
    OverturnEnded,
    OverturnAlready,
    Answered {
        subject: Subject,
        label: Label,
    },
    AnswerRefused {
        object: ObjectKey,
        title: Box<[u8]>,
        outcome: Outcome,
    },
    Later,
    NotSent,
    Paused,
    Resumed,
    LeftTalk,
    Proposed {
        to: contract::Recipient,
    },
    Refused {
        outcome: Outcome,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    pub count: u32,
    /// The document was cut: the view says "N+".
    pub cut: bool,
}
#[expect(clippy::derivable_impls, reason = "the programming model uses explicit Default implementations")]
impl Default for Count {
    fn default() -> Self {
        Self { count: 0, cut: false }
    }
}
/// The standing inbox watch, outside the increasing page handle namespace.
#[must_use]
pub fn handle() -> Handle {
    Handle { asker: Owner::Pages.asker(), number: u64::MAX.checked_sub(3).expect("reserved needs handle") }
}
/// The needs watch shared by Home and Work (temper/docs/design/client/pages/needs-you-state.md, 1).
#[derive(Debug)]
pub(super) struct Project {
    pub(super) number: u32,
    pub(super) handle: Handle,
    pub(super) ended: bool,
    pub(super) parts: Map<contract::InboxCursor, temper_client_protocol_wire::v1::NeedPart>,
}
impl Project {
    pub(super) fn open(number: u32, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("project needs handle fits");
        let mut parts = List::with_capacity(1);
        parts
            .push(temper_client_domain_forge::parts::asks(temper_client_protocol_wire::NEED_PART))
            .expect("one need part");
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: jig_client::Watchable::Jig(contract::Subject::Inbox {
                window: limits.client.domain.rows,
                project: Some(number),
                parts,
            }),
        }));
        Self { number, handle, ended: false, parts: Map::with_capacity(limits.client.domain.rows) }
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        out.push(Request::Client(jig_client::Event::Unwatch { handle: self.handle }));
    }
    pub(super) fn latest<'a>(&self, client: &'a Client) -> Option<&'a contract::Inbox> {
        let Some(Latest::Jig(contract::Delivery::Inbox(inbox))) = client.document(self.handle)?.latest else {
            return None;
        };
        Some(inbox)
    }
    pub(super) fn receive(&mut self, inbox: &contract::Inbox) {
        let mut parts = Map::with_capacity(self.parts.capacity());
        for row in &inbox.needs {
            let old = self.parts.remove(&row.cursor);
            if let Some(part) = temper_client_domain_forge::parts::need(row).or(old) {
                parts.insert(row.cursor, part).expect("parts bounded by the watch's rows");
            }
        }
        self.parts = parts;
    }
}
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the reply's excess count is drawn beside its card's words")]
pub struct Session {
    watching: bool,
    pub(super) project: Option<Project>,
    answered: List<Answered>,
    later: List<ObjectKey>,
    refused: List<(ObjectKey, Outcome)>,
    pub(super) at: Option<ObjectKey>,
    pub(super) findings: findings::Store,
    reply: Option<ObjectKey>,
    pub reply_beyond: u64,
    toast: Option<(Toasted, Time)>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            watching: false,
            project: None,
            answered: List::with_capacity(CAPACITY),
            later: List::with_capacity(CAPACITY),
            refused: List::with_capacity(CAPACITY),
            at: None,
            findings: findings::Store::new(),
            reply: None,
            reply_beyond: 0,
            toast: None,
        }
    }
}
impl Session {
    pub(crate) fn say(&mut self, toasted: Toasted, now: Time) {
        self.toast = Some((toasted, now.saturating_add(TOAST)));
    }
    pub(super) fn configure(&mut self, showing: bool, limits: &Limits, out: &mut Queue<Request>) {
        if showing && !self.watching {
            self.watching = true;
            out.push(Request::Client(jig_client::Event::Watch {
                handle: handle(),
                subject: jig_client::Watchable::Jig(contract::Subject::Inbox {
                    window: limits.client.domain.rows,
                    project: None,
                    parts: List::with_capacity(0),
                }),
            }));
        } else if !showing && self.watching {
            self.watching = false;
            out.push(Request::Client(jig_client::Event::Unwatch { handle: handle() }));
        }
    }
    /// The rail's count with the project's approvals and follow asks; cut where either document is.
    #[must_use]
    pub fn count(&self, client: &Client, approvals: &Approvals, project: u32) -> Count {
        let Some(document) = client.document(handle()) else { return Count::default() };
        if !self.watching || document.state == State::Ended {
            return Count::default();
        }
        let Some(Latest::Jig(contract::Delivery::Inbox(inbox))) = document.latest else { return Count::default() };
        let mut count = 0_u32;
        for row in &inbox.needs {
            if row.shows_in(project) && !self.answered_here(row.card_key()) {
                count = count.checked_add(1).expect("inbox rows fit");
            }
        }
        count = count.checked_add(forge_count(approvals, Some(project))).expect("needs fit");
        Count {
            count: count.checked_add(self.finding_count(Some(project))).expect("needs fit"),
            cut: (inbox.next.is_some() && inbox.updates.is_empty())
                || approvals.more() > 0
                || self.findings.cut(Some(project)),
        }
    }
    /// On Home the project's watch gives the full count, without reading cards left off its window.
    pub(super) fn project_count(&self, client: &Client, approvals: &Approvals, project: u32) -> Option<Count> {
        let held = self.project.as_ref()?;
        if held.number != project {
            return None;
        }
        let inbox = held.latest(client)?;
        let mut count = inbox.cached_needs.max(inbox.needs.len());
        for row in &inbox.needs {
            if self.answered_here(row.card_key()) {
                count = count.saturating_sub(1);
            }
        }
        Some(Count {
            count: count
                .saturating_add(forge_count(approvals, Some(project)))
                .saturating_add(self.finding_count(Some(project))),
            cut: approvals.more() > 0 || self.findings.cut(Some(project)),
        })
    }
    /// The rail's count across projects, including approvals and follow asks.
    #[must_use]
    pub fn count_across(&self, client: &Client, approvals: &Approvals) -> Count {
        let Some(document) = client.document(handle()) else { return Count::default() };
        if !self.watching || document.state == State::Ended {
            return Count::default();
        }
        let Some(Latest::Jig(contract::Delivery::Inbox(inbox))) = document.latest else { return Count::default() };
        let mut count = 0_u32;
        for row in &inbox.needs {
            if !self.answered_here(row.card_key()) {
                count = count.checked_add(1).expect("inbox rows fit");
            }
        }
        count = count.checked_add(forge_count(approvals, None)).expect("needs fit");
        Count {
            count: count.checked_add(self.finding_count(None)).expect("needs fit"),
            cut: (inbox.next.is_some() && inbox.updates.is_empty()) || approvals.more() > 0 || self.findings.cut(None),
        }
    }
    #[must_use]
    pub fn open<'a>(&self, inbox: &'a Inbox) -> Box<[&'a Card]> {
        let mut cards = List::with_capacity(inbox.cards.len());
        for later in [false, true] {
            for card in inbox.needs() {
                if !self.answered_here(card.object) && self.later(card.object) == later {
                    cards.push(card).expect("inbox cards fit");
                }
            }
        }
        cards.into_boxed()
    }
    /// The open cards merged oldest first, with Later last; empty until the inbox is known.
    #[must_use]
    pub fn needs<'a>(&self, inbox: &'a Inbox, approvals: &'a Approvals) -> Box<[Need<'a>]> {
        let needs = self.existing_needs(inbox, approvals);
        let mut ordered = Map::with_capacity(needs.len());
        for (index, need) in needs.iter().enumerate() {
            ordered.insert((self.order(inbox, *need), index), *need).expect("one key per need");
        }
        let mut open = List::with_capacity(needs.len());
        for (_, need) in &ordered {
            open.push(*need).expect("ordered needs fit");
        }
        open.into_boxed()
    }
    fn order(&self, inbox: &Inbox, need: Need<'_>) -> (bool, Wall) {
        (self.later(need.object()), need.at(inbox))
    }
    pub(super) fn launchpad_answered(&self, inbox: &Inbox, approvals: &Approvals) -> bool {
        for card in inbox.needs() {
            if !self.answered_here(card.object) && card.page.is_none() {
                return false;
            }
        }
        for entry in self.launchpad_needs(inbox, approvals) {
            if let Some(Need::Card(card)) = entry
                && !card.task_answered()
            {
                return false;
            }
        }
        true
    }
    pub(super) fn launchpad_needs<'a>(
        &self,
        inbox: &'a Inbox,
        approvals: &'a Approvals,
    ) -> [Option<Need<'a>>; LAUNCHPAD_ROWS] {
        let mut selected = Selection::Listed([None; LAUNCHPAD_ROWS]);
        self.select(inbox, approvals, &mut selected);
        let Selection::Listed(listed) = selected else { unreachable!("select preserves its mode") };
        let mut needs = [None; LAUNCHPAD_ROWS];
        for (need, entry) in needs.iter_mut().zip(listed) {
            if let Some((listed, _)) = entry {
                *need = Some(listed);
            }
        }
        needs
    }
    pub(super) fn existing_needs<'a>(&self, inbox: &'a Inbox, approvals: &'a Approvals) -> List<Need<'a>> {
        if !inbox.known() {
            return List::with_capacity(0);
        }
        let capacity = inbox
            .cards
            .len()
            .checked_add(u32::try_from(approvals.rows().len()).expect("approval rows fit"))
            .expect("inbox and approvals fit")
            .checked_add(u32::try_from(approvals.follows().len()).expect("follow asks fit"))
            .expect("inbox, approvals and follow asks fit");
        let mut selected = Selection::All(List::with_capacity(capacity));
        self.select(inbox, approvals, &mut selected);
        let Selection::All(needs) = selected else { unreachable!("select preserves its mode") };
        needs
    }
    fn select<'a>(&self, inbox: &'a Inbox, approvals: &'a Approvals, selected: &mut Selection<'a>) {
        for card in inbox.needs() {
            if !self.answered_here(card.object) {
                selected.add(self, inbox, Need::Card(card));
            }
        }
        for row in approvals.rows() {
            if inbox.filter.kind.is_none()
                && (inbox.filter.project.is_none() || inbox.filter.project == Some(row.project))
                && inbox.takes_goal(row.goal)
            {
                selected.add(self, inbox, Need::Approval(row));
            }
        }
        if inbox.filter.kind.is_none() && inbox.filter.goal.is_none() {
            for row in approvals.follows() {
                if (inbox.filter.project.is_none() || inbox.filter.project == Some(row.project))
                    && let Some(key_task) = follow_key(row)
                {
                    selected.add(self, inbox, Need::Follow { row, key_task });
                }
            }
        }
    }
    /// The shown one among the merged open cards of Needs you.
    #[must_use]
    pub fn shown<'a>(&self, inbox: &'a Inbox, approvals: &'a Approvals) -> Option<Need<'a>> {
        let open = self.needs(inbox, approvals);
        for need in &open {
            if Some(need.object()) == self.at {
                return Some(*need);
            }
        }
        open.first().copied()
    }
    pub(crate) fn answered_here(&self, object: ObjectKey) -> bool {
        self.line(Subject::Object(object)).is_some()
    }
    pub(super) fn finding_answered(&self, id: findings::Id) -> bool {
        self.line(Subject::Finding(id)).is_some()
    }
    #[must_use]
    pub fn later(&self, object: ObjectKey) -> bool {
        self.later.as_slice().contains(&object)
    }
    #[must_use]
    pub fn replying(&self, object: ObjectKey) -> bool {
        self.reply == Some(object)
    }
    #[must_use]
    pub fn held(&self, subject: Subject) -> bool {
        match self.line(subject) {
            Some(line) => line.held(),
            None => false,
        }
    }
    #[expect(clippy::manual_find, reason = "the step subset uses explicit bounded traversal without closures")]
    fn line(&self, subject: Subject) -> Option<&Answered> {
        for line in &self.answered {
            if line.subject == subject {
                return Some(line);
            }
        }
        None
    }
    #[must_use]
    pub fn refused(&self, object: ObjectKey) -> Option<&Outcome> {
        for (item, outcome) in &self.refused {
            if *item == object {
                return Some(outcome);
            }
        }
        None
    }
    #[must_use]
    pub fn answered(&self, now: Wall, window: Duration, project: Option<u32>) -> Box<[&Answered]> {
        let mut lines = List::with_capacity(CAPACITY);
        for line in &self.answered {
            if now.as_nanos().saturating_sub(line.at.as_nanos()) < window.as_nanos()
                && (project.is_none() || project == Some(line.project))
            {
                lines.push(line).expect("session lines fit");
            }
        }
        lines.into_boxed()
    }
    #[must_use]
    pub fn toast(&self) -> Option<&Toasted> {
        match &self.toast {
            Some((toast, _)) => Some(toast),
            None => None,
        }
    }
    pub(super) fn next_deadline(&self) -> Option<Time> {
        let mut next = match &self.toast {
            Some((_, deadline)) => Some(*deadline),
            None => None,
        };
        for line in &self.answered {
            if let Some((_, deadline)) = &line.held {
                next = skein_lib::earliest(next, Some(*deadline));
            }
        }
        next
    }
    pub(super) fn went(&mut self, before: &Address, after: &Address, returned: bool) {
        if returned || before != after {
            self.reply = None;
            self.reply_beyond = 0;
        }
        match after {
            Address::AllHome | Address::Inbox { .. } => {}
            Address::NewChat { .. }
            | Address::Work { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::Chats { .. }
            | Address::Told
            | Address::Remembered
            | Address::Members
            | Address::Limits
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Welcome { .. }
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Home { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Role { .. }
            | Address::Rule { .. }
            | Address::Repositories { .. }
            | Address::Settings { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => self.at = None,
        }
    }
    fn cleared(&mut self, object: ObjectKey) {
        clear_refused(self, object);
        if self.at == Some(object) {
            self.at = None;
        }
        if self.reply == Some(object) {
            self.reply = None;
            self.reply_beyond = 0;
        }
    }
    fn remember_refusal(&mut self, object: ObjectKey, outcome: Outcome) {
        clear_refused(self, object);
        if self.refused.room() == 0 {
            remove_refused(&mut self.refused, 0);
        }
        self.refused.push((object, outcome)).expect("room for refusal");
    }
    pub(super) fn told(&mut self, told: &Told, client: &Client, now: Time, limits: forge::Limits) -> bool {
        let key = match told {
            Told::Answered { key, .. } | Told::Pending { key } => *key,
            Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Changed { .. }
            | Told::Text { .. }
            | Told::Ended { .. }
            | Told::Page { .. } => return self.findings.told(told, client, limits),
        };
        for index in 0..self.answered.len() {
            let line = self.answered.get_mut(index).expect("bounded line");
            if line.key != Some(key) {
                continue;
            }
            match line.subject {
                Subject::Object(object) => {
                    let Told::Answered { outcome, .. } = told else { return false };
                    if done(outcome) {
                        line.key = None;
                    } else {
                        let line = remove_answered(&mut self.answered, index);
                        let outcome = answer_refusal(outcome, line.report_bound);
                        self.remember_refusal(object, outcome.clone());
                        self.say(Toasted::AnswerRefused { object, title: short_answer(&line.title), outcome }, now);
                    }
                }
                Subject::Finding(id) => {
                    let Some(outcome) = findings::send_outcome(told, client, key) else { return true };
                    if self.findings.backlog_answered(id, outcome, limits) {
                        line.key = None;
                    } else {
                        remove_answered(&mut self.answered, index);
                    }
                }
            }
            return true;
        }
        self.findings.told(told, client, limits)
    }
}
// A contract refusal does not carry its bound. The answered card held the contract for this revision.
fn answer_refusal(outcome: &Outcome, report_bound: Option<u32>) -> Outcome {
    if let Some(limit) = report_bound
        && let Outcome::Answered(jig_client::Answered::Jig(contract::Answer::Refused {
            refusal:
                contract::Refusal::Limit { which: contract::Limit::Admission { which: contract::AdmissionLimit::Contract } },
            at,
        })) = outcome
    {
        return words_limit(limit, *at);
    }
    outcome.clone()
}
fn words_limit(limit: u32, at: Option<u32>) -> Outcome {
    Outcome::Answered(jig_client::Answered::Jig(contract::Answer::Refused {
        refusal: contract::Refusal::Limit { which: contract::Limit::Words { limit } },
        at,
    }))
}
fn done(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Answered(answer) => match answer {
            jig_client::Answered::Jig(answer) => match answer {
                contract::Answer::Done(_) => true,
                contract::Answer::Refused { .. } => false,
            },
            jig_client::Answered::Family(_) => false,
        },
        Outcome::NotKept
        | Outcome::Unknown
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Lost => false,
    }
}
/// Stable removal keeps answered lines in insertion order.
fn remove_answered(list: &mut List<Answered>, index: u32) -> Answered {
    let item = list.get(index).expect("existing item").clone();
    let end = list.len().checked_sub(1).expect("nonempty list");
    for slot in index..end {
        let next = list.get(slot.checked_add(1).expect("bounded slot")).expect("next item").clone();
        *list.get_mut(slot).expect("existing slot") = next;
    }
    list.truncate(end);
    item
}
fn remove_later(list: &mut List<ObjectKey>, index: u32) -> ObjectKey {
    let item = *list.get(index).expect("existing item");
    let end = list.len().checked_sub(1).expect("nonempty list");
    for slot in index..end {
        let next = *list.get(slot.checked_add(1).expect("bounded slot")).expect("next item");
        *list.get_mut(slot).expect("existing slot") = next;
    }
    list.truncate(end);
    item
}
fn remove_refused(list: &mut List<(ObjectKey, Outcome)>, index: u32) -> (ObjectKey, Outcome) {
    let item = list.get(index).expect("existing item").clone();
    let end = list.len().checked_sub(1).expect("nonempty list");
    for slot in index..end {
        let next = list.get(slot.checked_add(1).expect("bounded slot")).expect("next item").clone();
        *list.get_mut(slot).expect("existing slot") = next;
    }
    list.truncate(end);
    item
}
fn clear_refused(session: &mut Session, object: ObjectKey) {
    for index in 0..session.refused.len() {
        if session.refused.get(index).expect("bounded refusal").0 == object {
            remove_refused(&mut session.refused, index);
            return;
        }
    }
}
fn clear_later(session: &mut Session, object: ObjectKey) {
    for index in 0..session.later.len() {
        if session.later.get(index) == Some(&object) {
            remove_later(&mut session.later, index);
            return;
        }
    }
}
#[expect(clippy::manual_find, reason = "the step subset uses explicit bounded traversal without closures")]
fn card_mut(pages: &mut Pages, object: ObjectKey) -> Option<&mut Card> {
    for card in pages.inbox.as_mut()?.cards.iter_mut() {
        if card.object == object {
            return Some(card);
        }
    }
    None
}
pub(crate) fn write_reply(pages: &mut Pages, object: ObjectKey, words: Box<[u8]>, hold: u32) {
    let (words, beyond) = super::composer::held(words, hold);
    let Ok(words) = Text::new(words, hold) else { return };
    if let Some(card) = card_mut(pages, object) {
        card.words = Some(words);
        pages.needs.reply_beyond = beyond;
    }
}
pub(crate) fn open_reply(pages: &mut Pages, object: ObjectKey) {
    if answerable(pages, object).is_some() && pages.needs.reply != Some(object) {
        pages.needs.reply = Some(object);
        pages.needs.reply_beyond = 0;
    }
}
/// Whether the card takes a held answer in words.
#[must_use]
pub fn answers_in_words(card: &Card) -> bool {
    if let Some(page) = &card.page {
        return words_title(page).is_some();
    }
    false
}
fn report_bound(card: &Card) -> Option<u32> {
    let Some(ReadValue::PersonTask(task)) = &card.page else { return None };
    if let contract::TaskContractDocument::Report { words } = task.contract {
        return Some(words);
    }
    None
}
/// Count the reply's excess against both the person's allowance and the card's report contract.
#[must_use]
pub fn reply_excess(pages: &Pages, client: &Client, card: &Card) -> u64 {
    let Some(words) = &card.words else { return 0 };
    let report = report_bound(card);
    let bound = match pages.me(client) {
        Some(me) => report.unwrap_or(me.words_bytes).min(me.words_bytes),
        None => match report {
            Some(bound) => bound,
            None => return 0,
        },
    };
    let beyond = if pages.needs.replying(card.object) { pages.needs.reply_beyond } else { 0 };
    super::composer::over(words.bytes(), beyond, bound)
}
fn words_title(page: &ReadValue) -> Option<&contract::DocumentText> {
    match page {
        ReadValue::Question(question) => Some(&question.task.title),
        ReadValue::PersonTask(task) => {
            if crate::question::in_words(task) {
                Some(&task.task.title)
            } else {
                None
            }
        }
        ReadValue::Task(_)
        | ReadValue::Proposal(_)
        | ReadValue::Escalation(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Project(_)
        | ReadValue::Ended(_)
        | ReadValue::Me(_)
        | ReadValue::Result(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Turn(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Words(_)
        | ReadValue::Deployment(_) => None,
    }
}
fn question_on(object: ObjectKey, words: Text, revision: Option<contract::Revision>) -> Option<contract::AnswerOn> {
    match object {
        ObjectKey::Question { task, message } => Some(contract::AnswerOn::Question { task, message, words }),
        ObjectKey::PersonTask(task) => {
            Some(contract::AnswerOn::Person { task, revision: revision?, answer: contract::PersonAnswer::Words(words) })
        }
        ObjectKey::Task(_)
        | ObjectKey::Proposal(_)
        | ObjectKey::Escalation(_)
        | ObjectKey::Result(_)
        | ObjectKey::Words { .. }
        | ObjectKey::Note { .. } => None,
    }
}
fn answerable(pages: &Pages, object: ObjectKey) -> Option<&Card> {
    for card in &pages.inbox.as_ref()?.cards {
        if card.object == object && card.key.is_none() && card.project.is_some() && !pages.needs.answered_here(object) {
            let page = card.page.as_ref()?;
            words_title(page)?;
            match object {
                ObjectKey::Words { .. } | ObjectKey::Question { .. } | ObjectKey::PersonTask(_) => {}
                ObjectKey::Task(_)
                | ObjectKey::Proposal(_)
                | ObjectKey::Escalation(_)
                | ObjectKey::Result(_)
                | ObjectKey::Note { .. } => return None,
            }
            if acts::allowed(page, ActKind::Answer) {
                return Some(card);
            }
        }
    }
    None
}
fn short_answer(words: &[u8]) -> Box<[u8]> {
    let mut characters = 0_u32;
    let mut end = 0;
    for (index, byte) in words.iter().enumerate() {
        if *byte & 0xc0 != 0x80 {
            if characters == 57 {
                end = index;
            }
            characters = characters.checked_add(1).expect("cue characters fit");
        }
    }
    if characters <= 60 {
        return Box::from(words);
    }
    let mut cut = List::with_capacity(u32::try_from(end).expect("cue fits").checked_add(3).expect("ellipsis fits"));
    for byte in words.get(..end).expect("character boundary").iter().chain("…".as_bytes()) {
        cut.push(*byte).expect("cut fits");
    }
    cut.into_boxed()
}
fn make_room(session: &mut Session) -> bool {
    if session.answered.room() > 0 {
        return true;
    }
    for index in 0..session.answered.len() {
        if session.answered.get(index).expect("bounded line").held.is_none() {
            remove_answered(&mut session.answered, index);
            return true;
        }
    }
    false
}
fn answer(pages: &mut Pages, env: &Env<Limits>, client: &Client, object: ObjectKey, words: Box<[u8]>, reply: bool) {
    let Some(card) = answerable(pages, object) else { return };
    let report = report_bound(card);
    let bound = if reply {
        if pages.me(client).is_none() || reply_excess(pages, client, card) > 0 {
            return;
        }
        env.limits.client.domain.long_text
    } else {
        if let Some(limit) = report
            && skein_lib::len_u64(words.len()) > u64::from(limit)
        {
            open_reply(pages, object);
            pages.needs.remember_refusal(object, words_limit(limit, None));
            return;
        }
        temper_client_protocol_wire::CUE_BYTES
    };
    let Some(page) = &card.page else { return };
    let Some(title) = words_title(page) else { return };
    let project = card.project.expect("answerable project");
    let title = title.bytes().into();
    let revision = acts::revision(page);
    let Ok(words) = Text::new(words, bound) else {
        pages.needs.say(Toasted::NotSent, env.now);
        return;
    };
    let label = if reply { Label::Reply(short_answer(words.bytes())) } else { Label::Choice(Box::from(words.bytes())) };
    let on = question_on(object, words, revision).expect("only questions and person tasks in words are held");
    let request = jig_client::Ask::Jig(Box::new(contract::Ask::Answer { project, on }));
    let line = Answered::new(Subject::Object(object), project, title, label, report);
    if !hold(&mut pages.needs, env, line, request) {
        return;
    }
    pages.needs.cleared(object);
    clear_later(&mut pages.needs, object);
    if reply && let Some(card) = card_mut(pages, object) {
        card.words = None;
    }
}
pub(super) fn backlog(
    session: &mut Session,
    env: &Env<Limits>,
    id: findings::Id,
    title: Box<[u8]>,
    request: jig_client::Ask,
) {
    let line = Answered::new(Subject::Finding(id), id.project, title, Label::Backlog, None);
    hold(session, env, line, request);
}
fn hold(session: &mut Session, env: &Env<Limits>, mut line: Answered, request: jig_client::Ask) -> bool {
    if !make_room(session) {
        session.say(Toasted::NotSent, env.now);
        return false;
    }
    let deadline = env.now.saturating_add(HOLD);
    let toast_deadline = if line.label == Label::Backlog { deadline } else { env.now.saturating_add(TOAST) };
    let toast = Toasted::Answered { subject: line.subject, label: line.label.clone() };
    line.at = env.wall;
    line.held = Some((request, deadline));
    session.answered.push(line).expect("room for answer");
    session.toast = Some((toast, toast_deadline));
    true
}
fn undoable(session: &Session, subject: Subject, now: Time) -> Option<u32> {
    for index in 0..session.answered.len() {
        let line = session.answered.get(index).expect("bounded line");
        if line.subject == subject
            && let Some((_, deadline)) = &line.held
            && now < *deadline
        {
            return Some(index);
        }
    }
    None
}
/// A Home row's At and a press on Needs you use the same card read.
pub(super) fn read_at(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Address::Inbox { .. } = pages.address
        && let Some(object) = pages.needs.at
        && let Some(inbox) = &mut pages.inbox
    {
        inbox.next = inbox.next.max(pages.next);
        inbox.open(object, out);
        pages.next = pages.next.max(inbox.next);
    }
}
#[expect(
    clippy::too_many_lines,
    reason = "the Needs acts share one exhaustive dispatch, including session toast variants"
)]
pub(crate) fn act(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    approvals: &Approvals,
    act: Act,
    out: &mut Queue<Request>,
) {
    let closing = match &act {
        Act::Choose { object, .. }
        | Act::SendReply { object }
        | Act::Later { object }
        | Act::Undo { subject: Subject::Object(object) } => Some(*object),
        Act::Open { object } => {
            if let Some(open) = &pages.stop_asking
                && open.object() != *object
            {
                pages.stop_asking = None;
            }
            None
        }
        Act::OpenReply { .. } | Act::CancelReply | Act::Dismiss | Act::Undo { subject: Subject::Finding(_) } => None,
    };
    if let Some(object) = closing
        && let Some(open) = &pages.stop_asking
        && open.object() == object
    {
        pages.stop_asking = None;
    }
    match act {
        Act::Choose { object, words } => answer(pages, env, client, object, words, false),
        Act::OpenReply { object } => open_reply(pages, object),
        Act::Dismiss => pages.needs.toast = None,
        Act::CancelReply => {
            if let Some(object) = pages.needs.reply.take()
                && let Some(card) = card_mut(pages, object)
            {
                card.words = None;
            }
            pages.needs.reply_beyond = 0;
        }
        Act::SendReply { object } => {
            let Some(card) = answerable(pages, object) else { return };
            let Some(words) = &card.words else { return };
            let words = words.bytes().trim_ascii();
            if !words.is_empty() {
                answer(pages, env, client, object, Box::from(words), true);
            }
        }
        Act::Later { object } => {
            let Some(inbox) = &pages.inbox else { return };
            let mut open = false;
            for need in &pages.needs.needs(inbox, approvals) {
                if need.object() == object {
                    open = true;
                }
            }
            if !open {
                return;
            }
            if !pages.needs.later(object) {
                if pages.needs.later.room() == 0 {
                    remove_later(&mut pages.needs.later, 0);
                }
                pages.needs.later.push(object).expect("room for Later");
            }
            pages.needs.cleared(object);
            pages.needs.toast = Some((Toasted::Later, env.now.saturating_add(TOAST)));
        }
        Act::Undo { subject } => {
            let Some(index) = undoable(&pages.needs, subject, env.now) else { return };
            let line = remove_answered(&mut pages.needs.answered, index);
            if let (Subject::Object(object), Label::Reply(_), Some((jig_client::Ask::Jig(request), _))) =
                (subject, line.label, line.held)
                && let contract::Ask::Answer { on, .. } = *request
                && let contract::AnswerOn::Question { words, .. }
                | contract::AnswerOn::Person { answer: contract::PersonAnswer::Words(words), .. } = on
                && let Some(card) = card_mut(pages, object)
            {
                card.words = Some(words);
            }
            if let Some((Toasted::Answered { subject: toasted, .. }, _)) = &pages.needs.toast
                && *toasted == subject
            {
                pages.needs.toast = None;
            }
        }
        Act::Open { object } => {
            pages.needs.findings.shown = None;
            pages.needs.at = Some(object);
            match pages.address {
                Address::Inbox { .. } => {
                    read_at(pages, out);
                    return;
                }
                Address::Home { .. }
                | Address::Team { .. }
                | Address::AllHome
                | Address::NewChat { .. }
                | Address::Goals { .. }
                | Address::Waits { .. }
                | Address::Chats { .. }
                | Address::Changes { .. }
                | Address::Work { .. }
                | Address::Told
                | Address::Remembered
                | Address::Members
                | Address::Limits
                | Address::Accounts
                | Address::Forges
                | Address::ConnectForge { .. }
                | Address::ConnectModel { .. }
                | Address::Welcome { .. }
                | Address::Chat { .. }
                | Address::Talk { .. }
                | Address::Task { .. }
                | Address::Models { .. }
                | Address::Builders { .. }
                | Address::Role { .. }
                | Address::Rule { .. }
                | Address::Repositories { .. }
                | Address::Settings { .. }
                | Address::Ask { .. }
                | Address::Tell { .. }
                | Address::Adopt { .. } => {}
            }
            let project = match pages.address {
                Address::Home { project } => Some(project),
                Address::AllHome
                | Address::Inbox { .. }
                | Address::NewChat { .. }
                | Address::Work { .. }
                | Address::Goals { .. }
                | Address::Waits { .. }
                | Address::Chats { .. }
                | Address::Changes { .. }
                | Address::Team { .. }
                | Address::Told
                | Address::Remembered
                | Address::Members
                | Address::Limits
                | Address::Accounts
                | Address::Forges
                | Address::ConnectForge { .. }
                | Address::ConnectModel { .. }
                | Address::Welcome { .. }
                | Address::Chat { .. }
                | Address::Talk { .. }
                | Address::Task { .. }
                | Address::Models { .. }
                | Address::Builders { .. }
                | Address::Role { .. }
                | Address::Rule { .. }
                | Address::Repositories { .. }
                | Address::Settings { .. }
                | Address::Ask { .. }
                | Address::Tell { .. }
                | Address::Adopt { .. } => None,
            };
            out.push(Request::Show { address: Address::Inbox { filter: Filter { project, ..Filter::ALL } } });
        }
    }
}
pub(super) fn fire(pages: &mut Pages, env: &Env<Limits>, out: &mut Queue<Request>) -> bool {
    let mut changed = false;
    if let Some((_, deadline)) = &pages.needs.toast
        && env.now >= *deadline
    {
        pages.needs.toast = None;
        changed = true;
    }
    for line in pages.needs.answered.iter_mut() {
        if let Some((_, deadline)) = &line.held
            && env.now >= *deadline
        {
            changed = true;
            let (request, _) = line.held.take().expect("due answer");
            pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
            let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
            line.key = Some(key);
            if let Subject::Finding(id) = line.subject {
                pages.needs.findings.sent(id, key);
            }
            out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
        }
    }
    changed
}
