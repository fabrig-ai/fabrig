//! Findings that give questions context or supply routing metadata (client/pages/needs-you.md, 1).
use super::{
    Request,
    inbox::{Inbox, QuestionWords},
    needs,
};
use crate::pages::{Root, Routing};
use crate::{
    Limits,
    address::{InboxDetail, NeedKey, TaskNeed},
    forge,
    owner::Owner,
};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Told, contract as c};
use skein_lib::{Env, List, Map, Queue, Set, Wall};
use temper_client_protocol_wire::v1 as w;

/// The file provenance for this task in its project's findings document.
#[expect(clippy::manual_find, reason = "the step subset spells out the task lookup without a closure")]
pub(super) fn role_from(held: &w::HeldRoles, task: u64) -> Option<&w::RoleFrom> {
    for role in &held.roles {
        if role.task == task {
            return Some(role);
        }
    }
    None
}

/// The path of a role file, shared by Team and the task page.
#[must_use]
pub fn role_file_path(name: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b".temper/roles/", name, b".toml"])
}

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
#[derive(Debug)]
struct Watched {
    project: u32,
    metadata_handle: Option<Handle>,
    open_handle: Option<Handle>,
    open_document: Option<w::Findings>,
    open_ended: bool,
    document: Option<w::Findings>,
    ended: bool,
    too_large: Option<jig_client::TooLarge>,
    group_too_large: Option<jig_client::TooLarge>,
}
#[derive(Debug)]
pub struct Store {
    projects: List<Watched>,
    background: Option<u32>,
    // Session watches count down below the four fixed handles; page-local reads grow up.
    next: u64,
}
impl Store {
    pub(super) fn new() -> Self {
        Self::starting_at(u64::MAX.checked_sub(4).expect("reserved findings handles"))
    }
    pub(super) fn starting_at(next: u64) -> Self {
        Self { projects: List::with_capacity(super::decided::WITH_LAUNCHPAD), background: None, next }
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
                    return held.open_handle.is_none()
                        || held.open_document.is_some()
                        || held.open_ended
                        || held.group_too_large.is_some();
                }
            }
        }
        true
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
    pub(super) fn told(&mut self, told: &Told, client: &Client, limits: forge::Limits) -> bool {
        let handle = match told {
            Told::Changed { handle } | Told::Ended { handle, .. } => *handle,
            Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Page { .. }
            | Told::Answered { .. }
            | Told::Pending { .. } => return false,
        };
        for held in self.projects.iter_mut() {
            let (document, ended, too_large) = if held.open_handle == Some(handle) {
                (&mut held.open_document, &mut held.open_ended, &mut held.group_too_large)
            } else if held.metadata_handle == Some(handle) {
                (&mut held.document, &mut held.ended, &mut held.too_large)
            } else {
                continue;
            };
            if let Told::Ended { .. } = told {
                *document = None;
                *ended = true;
                *too_large = None;
            } else if let Some(read) = client.document(handle) {
                *too_large = read.too_large;
                *ended = read.state == jig_client::State::Ended;
                if *ended || too_large.is_some() {
                    *document = None;
                } else if let Some(Latest::Family(record)) = read.latest
                    && let Some(delivered) = forge::findings::document(record, &limits)
                    && delivered.project == held.project
                {
                    *document = Some(delivered);
                }
            }
            return true;
        }
        false
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Need<'a> {
    Existing(needs::Need<'a>),
    /// An open inbox row whose card has not answered a read.
    Row(&'a c::InboxEntry),
}
fn question(need: Need<'_>) -> Option<crate::question::Parsed> {
    let Need::Existing(needs::Need::Card(card)) = need else { return None };
    match card.question_words()? {
        QuestionWords::Whole(words) => Some(crate::question::parse(words, false)),
        QuestionWords::Reading(_) | QuestionWords::Cut(_) => None,
    }
}

impl Need<'_> {
    #[must_use]
    pub fn why(self, root: &dyn Root) -> Option<needs::Why> {
        match self {
            Self::Existing(need) => needs::why(root, need),
            Self::Row(_) => None,
        }
    }
    #[must_use]
    pub fn severity(self, store: &Store) -> Option<w::Severity> {
        match self {
            Self::Row(_) => None,
            Self::Existing(_) => match store.group(self) {
                Some(group) => Some(group.severity()),
                None => None,
            },
        }
    }
    #[must_use]
    pub fn same(self, other: Self) -> bool {
        match self {
            Self::Existing(needs::Need::Stock(row)) => other.key() == Some(NeedKey::Stock(row.project)),
            Self::Existing(needs::Need::RoleFile(row)) => {
                let Self::Existing(needs::Need::RoleFile(other)) = other else { return false };
                row.project == other.project && row.path == other.path
            }
            Self::Existing(needs::Need::Card(_) | needs::Need::Approval(_) | needs::Need::Follow { .. })
            | Self::Row(_) => self.subject() == other.subject(),
        }
    }
    /// The same address identity for a row and its loaded card.
    #[must_use]
    pub fn key(self) -> Option<NeedKey> {
        match self {
            Self::Existing(needs::Need::Approval(row)) => Some(NeedKey::Approval(row.task)),
            Self::Existing(needs::Need::Follow { row, .. }) => {
                Some(NeedKey::Follow { project: row.project, follow: row.follow, after: row.after })
            }
            Self::Existing(needs::Need::Stock(row)) => Some(NeedKey::Stock(row.project)),
            Self::Existing(needs::Need::RoleFile(_)) => None,
            Self::Existing(needs::Need::Card(card)) => object_key(card.object),
            Self::Row(row) => object_key(row.card_key()),
        }
    }
    pub(super) fn subject(self) -> Option<needs::Subject> {
        match self {
            Self::Existing(need) => Some(needs::Subject::Object(need.object()?)),
            Self::Row(row) => Some(needs::Subject::Object(row.card_key())),
        }
    }
    #[must_use]
    pub fn open(self) -> super::Act {
        if let Self::Existing(needs::Need::RoleFile(row)) = self {
            return super::Act::Go {
                address: crate::Address::Inbox {
                    filter: crate::address::Filter { project: Some(row.project), ..crate::address::Filter::ALL },
                },
            };
        }
        match self.subject() {
            Some(needs::Subject::Object(object)) => super::Act::Needs(needs::Act::Open { object }),
            None => {
                let Self::Existing(needs::Need::Stock(row)) = self else {
                    unreachable!("only stock has no subject here")
                };
                super::Act::Go { address: crate::Address::Settings { project: row.project } }
            }
        }
    }
    #[must_use]
    pub fn ready(self, root: &dyn Root) -> bool {
        match self {
            Self::Existing(need) => needs::ready(root, need) && root.pages().needs().findings().ready(self),
            Self::Row(_) => false,
        }
    }
    fn at(self, inbox: &Inbox) -> Wall {
        match self {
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
    #[must_use]
    pub fn all<'a>(&'a self, inbox: &'a Inbox, approvals: &'a forge::approvals::Approvals) -> Box<[Need<'a>]> {
        if !inbox.known() && inbox.detail.is_none() {
            return Box::default();
        }
        let existing = self.existing_needs(inbox, approvals);
        let mut rows = List::with_capacity(existing.len().checked_add(inbox.rows.len()).expect("needs fit"));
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
            if !self.counts_row(inbox, row) {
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
        for row in rows.get(next..)? {
            if let Need::Existing(needs::Need::RoleFile(_)) = row {
                continue;
            }
            return row.subject();
        }
        None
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
        for row in rows.get(next..)? {
            if let Need::Existing(needs::Need::RoleFile(_)) = row {
                continue;
            }
            return Some(needs::address_for(inbox.filter, row.key()));
        }
        Some(needs::address_for(inbox.filter, None))
    }
}

pub(super) fn leave(store: &Store, out: &mut Queue<Request>) -> u64 {
    for row in &store.projects {
        for handle in [row.metadata_handle, row.open_handle].into_iter().flatten() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
    store.next
}

/// Hold open findings only for questions that name them, and a separate read
/// for the existing Tell, Talk and launchpad Team surfaces' routing metadata.
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let mut wanted = super::decided::wanted(&*root);
    let pages = root.pages();
    let metadata = if let crate::Address::Talk { project, .. } | crate::Address::Tell { project } = *pages.address() {
        Some(project)
    } else if let crate::Address::Home { project } = *pages.address()
        && pages.on_launchpad()
    {
        Some(project)
    } else if let Some(filter) = pages.address().inbox_filter() {
        filter.project
    } else {
        None
    };
    let kept_project = pages.kept_project();
    let background = super::decided::keep_launchpad(&mut wanted, pages);
    let capacity = super::decided::WITH_LAUNCHPAD;
    let mut groups = Set::with_capacity(capacity);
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
    let store = &mut root.pages_mut().needs.findings;
    store.background = background;
    let mut requests = Queue::uncapped();
    let old = core::mem::replace(&mut store.projects, List::with_capacity(capacity));
    for mut held in old.into_boxed() {
        if wanted.as_slice().contains(&held.project) {
            if metadata != Some(held.project)
                && kept_project != Some(held.project)
                && let Some(handle) = held.metadata_handle.take()
            {
                requests.push(jig_client::Event::Unwatch { handle });
                held.document = None;
                held.too_large = None;
                held.ended = false;
            }
            store.projects.push(held).expect("page projects and launchpad fit");
        } else {
            for handle in [held.metadata_handle, held.open_handle].into_iter().flatten() {
                requests.push(jig_client::Event::Unwatch { handle });
            }
        }
    }
    for project in wanted.into_boxed() {
        let mut present = false;
        for held in &store.projects {
            present |= held.project == project;
        }
        if !present {
            store
                .projects
                .push(Watched {
                    project,
                    metadata_handle: None,
                    open_handle: None,
                    open_document: None,
                    open_ended: false,
                    document: None,
                    ended: false,
                    too_large: None,
                    group_too_large: None,
                })
                .expect("page projects and launchpad fit");
        }
    }
    for held in store.projects.iter_mut() {
        if (metadata == Some(held.project) || kept_project == Some(held.project))
            && held.metadata_handle.is_none()
            && let Some(subject) = forge::findings::watch(held.project, &env.limits.forge)
        {
            held.metadata_handle = Some(watch(&mut store.next, subject, &mut requests));
        }
        if groups.contains(&held.project) {
            if held.open_handle.is_none()
                && let Some(subject) =
                    forge::findings::watching(held.project, Some(w::FindingState::New), false, &env.limits.forge)
            {
                held.open_handle = Some(watch(&mut store.next, subject, &mut requests));
            }
        } else if let Some(handle) = held.open_handle.take() {
            held.open_document = None;
            held.group_too_large = None;
            held.open_ended = false;
            requests.push(jig_client::Event::Unwatch { handle });
        }
    }
    while let Some(event) = requests.pop() {
        root.request(env, Request::Client(event));
    }
}

fn watch(next: &mut u64, subject: jig_client::Watchable, out: &mut Queue<jig_client::Event>) -> Handle {
    let handle = Handle { asker: Owner::Pages.asker(), number: *next };
    *next = next.checked_sub(1).expect("finding handles fit");
    out.push(jig_client::Event::Watch { handle, subject });
    handle
}
