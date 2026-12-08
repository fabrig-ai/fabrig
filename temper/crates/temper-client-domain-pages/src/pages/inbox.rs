//! The inbox keeps cards through refreshes (temper/docs/design/client/pages/README.md).
mod launchpad;
mod provenance;
mod tasks;
pub mod whole;
use super::{
    Request,
    activity::{self, Asking},
};
use crate::{
    Address, Limits,
    address::{Filter, InboxDetail, Kind, NeedKey},
    owner::Owner,
};
use alloc::boxed::Box;
use jig_client::{
    Client, Handle, Latest, Readable, Readout, Told, Watchable,
    contract::{self, Delivery, InboxGroup, InboxReadGroup, ObjectKey, Read, ReadResult, ReadValue},
};
pub use launchpad::LaunchpadCard;
use skein_lib::{List, Queue, Set, Time};
pub use tasks::TaskRead;
use whole::Whole;

const ROWS: u32 = 64;
#[derive(Clone, Debug)]
pub struct Card {
    pub launchpad: Option<LaunchpadCard>,
    pub object: ObjectKey,
    pub group: InboxGroup,
    pub project: Option<u32>,
    pub position: Option<u64>,
    pub unread: Option<contract::Count>,
    pub handle: Handle,
    pub page: Option<ReadValue>,
    /// A refused proposal read still lets its signed-in maker withdraw by key.
    pub withdraw_unread: bool,
    pub whole: Option<Whole>,
    pub task: Option<TaskRead>,
    pub words: Option<contract::Text>,
    pub key: Option<jig_client::Key>,
    pub outcome: Option<jig_client::Outcome>,
}
/// The card's wait; task-page decision facts carry no wait.
#[must_use]
pub fn waiting_since(page: &ReadValue) -> Option<skein_lib::Wall> {
    match page {
        ReadValue::Proposal(proposal) => Some(proposal.waiting.since),

        ReadValue::Words(words) => Some(words.at),
        ReadValue::Question(question) => Some(question.since),

        ReadValue::Escalation(escalation) => match escalation.task.hold.as_ref() {
            Some(hold) => hold.hold_wait_since,
            None => None,
        },

        ReadValue::PersonTask(task) => task.since,
        ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Project(_)
        | ReadValue::Ended(_)
        | ReadValue::Me(_)
        | ReadValue::Turn(_)
        | ReadValue::Task(_)
        | ReadValue::Result(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Timeline(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => None,
    }
}

/// What a card's question reads (temper/docs/design/client/pages/README.md, Whole, Cut).
#[derive(Debug)]
pub enum QuestionWords<'a> {
    Whole(&'a [u8]),
    Reading(&'a [u8]),
    Cut(&'a [u8]),
}
impl Card {
    fn empty(
        object: ObjectKey,
        group: InboxGroup,
        project: Option<u32>,
        position: Option<u64>,
        unread: Option<contract::Count>,
        handle: Handle,
    ) -> Self {
        Self {
            object,
            group,
            project,
            position,
            unread,
            handle,
            page: None,
            launchpad: None,
            withdraw_unread: false,
            whole: None,
            task: None,
            words: None,
            key: None,
            outcome: None,
        }
    }
    /// The short-card facts of an inbox row; the extent of its read is up to the caller.
    pub(super) fn from_row(row: &contract::InboxEntry, handle: Handle) -> Self {
        let mut card = Self::empty(
            row.card_key(),
            row.group(),
            row.project,
            position(row.object),
            unread(row.reply.as_deref()),
            handle,
        );
        card.page = match &row.card {
            Some(contract::Card::Question(page)) => Some(ReadValue::Question(page.clone())),
            Some(contract::Card::Words(page)) => Some(ReadValue::Words(page.clone())),
            Some(contract::Card::Proposal(page)) => Some(ReadValue::Proposal(page.clone())),
            Some(contract::Card::Escalation(page)) => Some(ReadValue::Escalation(page.clone())),
            Some(contract::Card::PersonTask(page)) => Some(ReadValue::PersonTask(page.clone())),
            Some(contract::Card::Result(page)) => Some(ReadValue::Result(page.clone())),
            Some(contract::Card::LeftOff) | None => None,
        };
        card
    }
    #[must_use]
    pub fn withdrawn(&self) -> bool {
        if let Some(jig_client::Outcome::Answered(jig_client::Answered::Jig(contract::Answer::Done(
            contract::Outcome::Document(contract::DocumentOutcome::Withdrawn { .. }),
        )))) = &self.outcome
        {
            return true;
        }
        false
    }
    pub(crate) fn receive(&mut self, page: Readout, source: &Client) {
        if let Some(origin) = &mut self.launchpad {
            origin.failed = if let Readout::Jig(ReadResult::Value(_)) = &page {
                false
            } else {
                !super::launchpad::interrupted(&page)
            };
        }
        self.withdraw_unread = false;
        match page {
            Readout::Jig(ReadResult::Value(value)) => self.page = Some(value),
            Readout::Jig(ReadResult::None(contract::ReadNone::Refused | contract::ReadNone::Malformed)) => {
                self.page = None;
                if let ObjectKey::Proposal(contract::ProposalKey { proposer: contract::Proposer::Party(maker), .. }) =
                    self.object
                    && let Some(me) = super::accounts::current_me(source)
                {
                    self.withdraw_unread = me.party.number == maker;
                }
            }
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {}
        }
    }
    /// The task named by the from line; proposals deliberately name none.
    #[must_use]
    pub fn source(&self) -> Option<u64> {
        if let Some(ReadValue::PersonTask(task)) = &self.page
            && crate::question::in_words(task)
            && let contract::Requester::Task(requester) = task.requester
        {
            if let Some(origin) = &self.launchpad
                && let Some(source) = origin.requester()
            {
                return Some(source);
            }
            return Some(requester);
        }
        match self.object {
            ObjectKey::Proposal(_) | ObjectKey::Note { .. } => None,
            ObjectKey::Task(task)
            | ObjectKey::Escalation(task)
            | ObjectKey::PersonTask(task)
            | ObjectKey::Result(task)
            | ObjectKey::Words { task, .. }
            | ObjectKey::Question { task, .. } => Some(task),
        }
    }
    #[must_use]
    pub fn document(&self) -> Option<&contract::Task> {
        let source = self.source()?;
        match &self.page {
            Some(ReadValue::Task(task)) if task.chip.task == source => return Some(task),
            Some(ReadValue::Escalation(held)) if held.task.chip.task == source => return Some(&held.task),
            Some(_) | None => {}
        }
        self.task.as_ref()?.document.as_deref()
    }
    pub(super) fn task_answered(&self) -> bool {
        let Some(source) = self.source() else { return true };
        if let Some(task) = self.document()
            && task.chip.task == source
        {
            return true;
        }
        if let Some(read) = &self.task {
            return read.number == source && read.answered();
        }
        false
    }
    pub(super) fn card_failed(&self) -> bool {
        self.page.is_none() && if let Some(origin) = &self.launchpad { origin.failed } else { false }
    }
    pub(super) fn task_failed(&self) -> bool {
        let Some(source) = self.source() else { return false };
        if let Some(task) = self.document()
            && task.chip.task == source
        {
            return false;
        }
        if let Some(read) = &self.task { read.number == source && read.failed() } else { false }
    }
    #[must_use]
    pub fn question_words(&self) -> Option<QuestionWords<'_>> {
        if let Some(ReadValue::Question(question)) = &self.page {
            return Some(if question.words.cut {
                QuestionWords::Cut(question.words.bytes())
            } else {
                QuestionWords::Whole(question.words.bytes())
            });
        }
        if let Some(ReadValue::PersonTask(task)) = &self.page
            && crate::question::in_words(task)
        {
            let words = &task.spec.specification.words;
            if !words.cut {
                return Some(QuestionWords::Whole(words.bytes()));
            }
            if let Some(whole) = &self.whole {
                if let Some(words) = whole.words() {
                    return Some(QuestionWords::Whole(words));
                }
                if whole.reading {
                    return Some(QuestionWords::Reading(words.bytes()));
                }
            }
            return Some(QuestionWords::Cut(words.bytes()));
        }
        None
    }
}
/// A referenced question, separate from the open Needs you cards and their acts.
#[derive(Debug)]
pub enum About {
    Reading(Handle),
    Shown(Box<contract::Question>),
    Unavailable,
}
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "refresh bookkeeping is private to the page")]
pub struct Inbox {
    pub filter: Filter,
    pub(super) detail: Option<InboxDetail>,
    pub about: Option<About>,
    asker: Option<tasks::Asker>,
    provenance: Option<provenance::Read>,
    pub(super) bare_key: Option<NeedKey>,
    needs_current: bool,
    pub entries: Handle,
    pub cards: List<Card>,
    /// Needs' rows through the last page, bounded independently of the cards.
    pub rows: List<contract::InboxEntry>,
    needs_page: Option<Box<contract::InboxPage>>,
    needs_asking: Asking,
    /// The needs read's supplied ancestry, retained for milestone bands.
    pub selection: Option<List<contract::InboxSelection>>,
    /// Incomplete source documents, for needs and updates respectively.
    pub cut: [bool; 2],
    answered: [bool; 2],
    known: bool,
    previous: List<Card>,
    pending: Set<Handle>,
    /// The filtered reads' answers, applied together when both have answered.
    arrived: [Option<Box<contract::InboxPage>>; 2],
    pub queries: [Handle; 2],
    pub next: u64,
    pub window: u32,
    pub goal: Option<TaskRead>,
    pub milestone: Option<Box<super::milestones::MilestoneRead>>,
    long_text: u32,
    launchpad: bool,
    launchpad_total: Option<u32>,
}
fn client(out: &mut Queue<Request>, event: jig_client::Event) {
    out.push(Request::Client(event));
}
/// Inbox's sixteen cards share the read pool with Home's other facts (client/pages/README.md).
#[must_use]
pub fn card_capacity(reads: u32) -> u32 {
    reads.min(16)
}
impl Inbox {
    pub(super) fn new(filter: Filter, first: u64, limits: &Limits, out: &mut Queue<Request>) -> Self {
        let mut inbox = Self::empty(filter, first, limits, false);
        if let Some(goal) = filter.goal {
            inbox.goal = Some(TaskRead::new(goal, &mut inbox.next, out));
        }
        client(
            out,
            jig_client::Event::Watch {
                handle: inbox.entries,
                subject: Watchable::Jig(contract::Subject::Inbox {
                    window: inbox.window,
                    project: None,
                    parts: super::needs::part_asks(),
                }),
            },
        );
        inbox
    }
    fn empty(filter: Filter, first: u64, limits: &Limits, launchpad: bool) -> Self {
        let cards = if launchpad { limits.client.domain.rows } else { card_capacity(limits.client.domain.reads) };
        Self {
            filter,
            detail: None,
            about: None,
            asker: None,
            provenance: None,
            bare_key: None,
            needs_current: false,
            long_text: limits.client.domain.long_text,
            cut: [false; 2],
            entries: handle(first),
            queries: [
                handle(first.checked_add(1).expect("inbox handles fit")),
                handle(first.checked_add(2).expect("inbox handles fit")),
            ],
            next: first.checked_add(3).expect("inbox handles fit"),
            window: if launchpad { cards } else { limits.client.domain.rows.min((cards / 2).max(1)) },
            cards: List::with_capacity(cards),
            rows: List::with_capacity(if launchpad { cards } else { ROWS }),
            needs_page: None,
            needs_asking: Asking::new(),
            selection: None,
            previous: List::with_capacity(cards),
            arrived: [None, None],
            answered: [false; 2],
            known: false,
            goal: None,
            milestone: None,
            pending: Set::with_capacity(limits.client.domain.reads.max(cards).checked_add(2).expect("inbox reads fit")),
            launchpad,
            launchpad_total: None,
        }
    }
    fn allocate(&mut self) -> Handle {
        let next = handle(self.next);
        self.next = self.next.checked_add(1).expect("inbox handles fit");
        next
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) -> u64 {
        if !self.launchpad {
            for handle in [self.entries, self.queries[0], self.queries[1]] {
                client(out, jig_client::Event::Unwatch { handle });
            }
        }
        if let Some(About::Reading(handle)) = self.about {
            client(out, jig_client::Event::Unwatch { handle });
        }
        if let Some(asker) = &self.asker {
            asker.leave(out);
        }
        if let Some(read) = &self.provenance {
            read.leave(out);
        }
        for card in &self.cards {
            release_card(card, out);
        }
        if let Some(goal) = &self.goal {
            goal.leave(out);
        }
        if let Some(milestone) = &self.milestone {
            milestone.leave(out);
        }
        self.next
    }
    pub(super) fn configure(&mut self, client: &Client, limits: &Limits, out: &mut Queue<Request>) {
        if let Some(goal) = &self.goal
            && let Some(task) = &goal.document
            && temper_client_domain_forge::milestones::is(&task.chip)
            && self.milestone.is_none()
        {
            self.milestone =
                Some(Box::new(super::milestones::MilestoneRead::new(task.project, task.chip.task, &mut self.next)));
        }
        if let Some(milestone) = &mut self.milestone {
            milestone.configure_goals(client, limits, out);
        }
    }
    pub(super) fn configure_detail(&mut self, client: &Client, out: &mut Queue<Request>) {
        self.configure_provenance(client, out);
        self.configure_asker(client, out);
    }

    fn addressed_person_task(&self) -> Option<(u64, u32)> {
        let Some(InboxDetail::Need(key)) = self.detail else { return None };
        let NeedKey::Task { task, at: Some(crate::address::TaskNeed::PersonTask) } = self.bare_key.unwrap_or(key)
        else {
            return None;
        };
        for card in &self.cards {
            if card.object == ObjectKey::PersonTask(task) {
                return Some((task, card.project?));
            }
        }
        None
    }

    // Only the addressed card gets an independent part read, and only where
    // neither its row nor the watch already supplies it.
    fn configure_provenance(&mut self, source: &Client, out: &mut Queue<Request>) {
        let wanted = self.addressed_person_task();
        let missing = if let Some((task, project)) = wanted {
            self.row_part(source, ObjectKey::PersonTask(task), Some(project)).is_none()
        } else {
            false
        };
        if let Some(read) = &self.provenance {
            if wanted == Some(read.target()) && (missing || read.settled()) {
                return;
            }
            read.leave(out);
            self.provenance = None;
        }
        if let Some((task, project)) = wanted
            && missing
        {
            self.provenance = Some(provenance::Read::new(task, project, self.allocate(), out));
        }
    }

    fn addressed_asker(&self, client: &Client) -> Option<(u32, u64)> {
        let (task, project) = self.addressed_person_task()?;
        let part = self.need_part(client, ObjectKey::PersonTask(task), Some(project))?;
        Some((project, part.card?.asker))
    }

    fn configure_asker(&mut self, client: &Client, out: &mut Queue<Request>) {
        let wanted = self.addressed_asker(client);
        if let Some(asker) = &self.asker {
            if wanted == Some(asker.target()) {
                return;
            }
            asker.leave(out);
            self.asker = None;
        }
        if let Some((project, task)) = wanted {
            self.asker = Some(tasks::Asker::new(project, task, self.allocate(), out));
        }
    }

    /// The addressed card's visible asker, read through the ordinary task service.
    #[must_use]
    pub fn card_asker(&self, task: u64, project: Option<u32>) -> Option<&contract::Task> {
        let asker = self.asker.as_ref()?;
        if asker.target() == (project?, task) { asker.document() } else { None }
    }

    pub(super) fn need_part(
        &self,
        client: &Client,
        object: ObjectKey,
        project: Option<u32>,
    ) -> Option<temper_client_protocol_wire::v1::NeedPart> {
        if let Some(part) = self.row_part(client, object, project) {
            return Some(part);
        }
        let read = self.provenance.as_ref()?;
        let (task, scope) = read.target();
        if ObjectKey::PersonTask(task) == object && Some(scope) == project {
            return Some(read.part()?.clone());
        }
        None
    }

    fn row_part(
        &self,
        client: &Client,
        object: ObjectKey,
        project: Option<u32>,
    ) -> Option<temper_client_protocol_wire::v1::NeedPart> {
        if let Some(row) = self.need_row(object)
            && row.project == project
            && let Some(part) = temper_client_domain_forge::parts::need(row)
        {
            return Some(part);
        }
        let Latest::Jig(Delivery::Inbox(watched)) = client.document(self.entries)?.latest? else { return None };
        for row in &watched.needs {
            if row.card_key() == object && row.project == project {
                return temper_client_domain_forge::parts::need(row);
            }
        }
        None
    }

    #[must_use]
    pub fn takes_goal(&self, goal: Option<u64>) -> bool {
        if self.filter.goal.is_none() || self.filter.goal == goal {
            return true;
        }
        if let Some(milestone) = &self.milestone {
            for line in &milestone.goals {
                if Some(line.chip.task) == goal {
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn goal_selection_known(&self, client: &Client) -> bool {
        match &self.milestone {
            Some(milestone) => milestone.known(client),
            None => match &self.goal {
                Some(goal) => goal.answered(),
                None => self.filter.goal.is_none(),
            },
        }
    }
    pub(super) fn detail_at(&mut self, address: &Address, out: &mut Queue<Request>) {
        if let Some(read) = self.provenance.take() {
            read.leave(out);
        }
        if let Some(asker) = self.asker.take() {
            asker.leave(out);
        }
        if let Some(About::Reading(handle)) = self.about.take() {
            client(out, jig_client::Event::Unwatch { handle });
        }
        self.detail = if let Address::InboxDetail { detail, .. } = address { Some(*detail) } else { None };
        self.bare_key = None;
        if let Some(InboxDetail::About { asker, question }) = self.detail {
            let handle = self.allocate();
            self.about = Some(About::Reading(handle));
            client(
                out,
                jig_client::Event::Read {
                    handle,
                    read: Readable::Jig(Read::Question { task: asker, message: question }),
                },
            );
        }
    }
    pub(super) const fn whole_needs(&self) -> bool {
        self.needs_current && !*self.cut.first().expect("needs section")
    }
    fn refresh(&mut self, source: &Client, out: &mut Queue<Request>) {
        self.needs_current = false;
        self.arrived = [None, None];
        self.needs_page = None;
        self.needs_asking = Asking::new();
        if self.filter.project.is_some() || self.filter.goal.is_some() {
            for group in [InboxReadGroup::Needs, InboxReadGroup::Updates] {
                if self.filter.kind.is_some() && group == InboxReadGroup::Updates {
                    continue;
                }
                self.read_section(group, None, out);
            }
            return;
        }
        let mut read_needs = false;
        let latest = match source.document(self.entries) {
            Some(document) => document.latest,
            None => None,
        };
        if let Some(Latest::Jig(Delivery::Inbox(inbox))) = latest {
            read_needs = inbox.next.is_some() && inbox.updates.is_empty();
            if !read_needs {
                let mut rows = List::with_capacity(ROWS);
                let mut cut = false;
                for row in &inbox.needs {
                    if rows.len() == rows.capacity() {
                        cut = true;
                        break;
                    }
                    rows.push(row.clone()).expect("needs rows bounded");
                }
                self.arrived[0] =
                    Some(Box::new(contract::InboxPage { rows, selection: None, before: None, after: None, cut }));
            }
            if self.filter.kind.is_none() {
                self.arrived[1] = Some(Box::new(contract::InboxPage {
                    rows: inbox.updates.clone(),
                    selection: None,
                    before: None,
                    after: None,
                    cut: inbox.next.is_some(),
                }));
            }
        }
        if read_needs {
            self.read_section(InboxReadGroup::Needs, None, out);
        } else {
            self.apply(out);
        }
    }
    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let Some(at) = self.needs_asking.next_deadline()
            && at <= now
        {
            self.pending.insert(self.queries[0]).expect("inbox query reads fit");
            self.needs_asking.fire(now, self.queries[0], out);
        }
        if let Some(read) = &mut self.provenance {
            read.fire(now, out);
        }
        if let Some(asker) = &mut self.asker {
            asker.fire(now, out);
        }
    }
    pub(super) const fn next_deadline(&self) -> Option<Time> {
        let provenance = match &self.provenance {
            Some(read) => read.next_deadline(),
            None => None,
        };
        let asker = match &self.asker {
            Some(asker) => asker.next_deadline(),
            None => None,
        };
        activity::earliest(self.needs_asking.next_deadline(), activity::earliest(provenance, asker))
    }
    fn read_section(&mut self, group: InboxReadGroup, after: Option<contract::Cursor>, out: &mut Queue<Request>) {
        let handle = match group {
            InboxReadGroup::Needs => self.queries[0],
            InboxReadGroup::Updates => self.queries[1],
        };
        self.pending.insert(handle).expect("inbox query reads fit");
        let first_needs = group == InboxReadGroup::Needs && after.is_none();
        let read = Read::Inbox {
            group,
            project: self.filter.project,
            kind: match self.filter.kind {
                Some(value) => Some(kind(value)),
                None => None,
            },
            goal: self.filter.goal,
            after,
        };
        if first_needs {
            self.needs_asking.ask(handle, read, out);
        } else {
            client(out, jig_client::Event::Read { handle, read: Readable::Jig(read) });
        }
    }
    /// Stage one needs chain; only its terminal answer replaces the visible rows.
    fn needs_answer(&mut self, source: &Client, now: Time, page: Readout, out: &mut Queue<Request>) -> bool {
        if let Readout::Jig(ReadResult::Value(ReadValue::Inbox(page))) = page {
            if self.needs_page.is_none() {
                self.needs_page = Some(Box::new(contract::InboxPage {
                    rows: List::with_capacity(ROWS),
                    selection: None,
                    before: None,
                    after: None,
                    cut: false,
                }));
            }
            let staged = self.needs_page.as_mut().expect("needs chain started");
            if staged.selection.is_none() {
                staged.selection.clone_from(&page.selection);
            } else if let (Some(held), Some(selection)) = (&mut staged.selection, &page.selection) {
                let mut joined = List::with_capacity(ROWS);
                for row in held.iter().chain(selection.iter()) {
                    if joined.len() < joined.capacity() {
                        joined.push(row.clone()).expect("selection bounded");
                    }
                }
                *held = joined;
            }
            let mut overflow = false;
            for row in &page.rows {
                if staged.rows.len() == staged.rows.capacity() {
                    overflow = true;
                    break;
                }
                staged.rows.push(row.clone()).expect("needs rows bounded");
            }
            staged.cut |= page.cut || overflow || (staged.rows.len() == ROWS && page.after.is_some());
            if page.after.is_some() && staged.rows.len() < staged.rows.capacity() {
                self.read_section(InboxReadGroup::Needs, page.after, out);
                return false;
            }
            self.needs_asking.answered();
        } else {
            self.needs_page = None;
            if activity::read_end(source, &page).transient() {
                self.needs_asking.ended(now);
            } else {
                self.needs_asking.answered();
            }
        }
        self.arrived[0] = self.needs_page.take();
        true
    }
    fn release_previous(&mut self, out: &mut Queue<Request>) {
        for card in &self.previous {
            if let Some(task) = &card.task {
                let mut kept = false;
                for current in &self.cards {
                    if let Some(read) = &current.task {
                        kept |= read.handle == task.handle;
                    }
                }
                if !kept {
                    task.leave(out);
                }
            }
        }
        self.previous.clear();
    }
    fn withdrawn_and_gone(&self, card: &Card) -> bool {
        if !card.withdrawn() {
            return false;
        }
        for row in &self.rows {
            if row.card_key() == card.object {
                return false;
            }
        }
        true
    }
    /// A watch may remove the entry before the withdrawing ask answers.
    pub(super) fn discard_withdrawn(&mut self, out: &mut Queue<Request>) {
        let mut removed = false;
        for card in &self.cards {
            removed |= self.withdrawn_and_gone(card);
        }
        if !removed {
            return;
        }
        let mut previous = List::with_capacity(self.cards.capacity());
        core::mem::swap(&mut self.cards, &mut previous);
        for card in previous.into_boxed() {
            if self.withdrawn_and_gone(&card) {
                client(out, jig_client::Event::Unwatch { handle: card.handle });
                self.pending.remove(&card.handle);
            } else {
                self.cards.push(card).expect("retained cards fit");
            }
        }
    }
    fn replace(&mut self, out: &mut Queue<Request>) {
        for card in self.cards.iter_mut() {
            client(out, jig_client::Event::Unwatch { handle: card.handle });
            if let Some(whole) = &mut card.whole {
                whole.reading = false;
                client(out, jig_client::Event::Unwatch { handle: whole.handle });
            }
        }
        self.pending = Set::with_capacity(self.pending.capacity());
        self.previous.clear();
        core::mem::swap(&mut self.cards, &mut self.previous);
        // A send still awaiting confirmation keeps its Pending card.
        for old in &self.previous {
            if old.key.is_some() && !old.withdrawn() {
                self.cards.push(old.clone()).expect("previous cards fit");
            }
        }
    }
    fn apply(&mut self, out: &mut Queue<Request>) {
        self.replace(out);
        for index in 0..2 {
            if let Some(page) = self.arrived.get_mut(index).expect("inbox section").take() {
                if index == 0 {
                    self.needs_current = true;
                    self.selection.clone_from(&page.selection);
                    self.rows.clone_from(&page.rows);
                }
                *self.answered.get_mut(index).expect("inbox section") = true;
                *self.cut.get_mut(index).expect("inbox section") = page.cut;
                if index == 0 {
                    self.add_needs(&page.rows, out);
                } else {
                    for row in &page.rows {
                        self.add(row, out);
                    }
                }
            } else {
                for old_index in 0..self.previous.len() {
                    let old = self.previous.get(old_index).expect("bounded card");
                    let updates = old.group == InboxGroup::Replies || old.group == InboxGroup::Results;
                    if usize::from(updates) == index {
                        self.add_card(old.object, old.group, old.project, old.position, old.unread, out);
                    }
                }
            }
        }
        self.release_previous(out);
    }
    fn add_needs(&mut self, rows: &List<contract::InboxEntry>, out: &mut Queue<Request>) {
        let addressed = match self.detail {
            Some(InboxDetail::Need(key)) => Self::detail_row(rows, self.bare_key.unwrap_or(key)),
            Some(InboxDetail::Decided { .. } | InboxDetail::About { .. }) | None => None,
        };
        for row in rows {
            if let Some(selected) = addressed {
                // Keep the address's one slot through refresh, so the carried card
                // and its reply survive until the refreshing read has answered.
                let mut slots = self.window;
                for card in self.needs() {
                    slots = slots.saturating_sub(1);
                    if card.object == selected.card_key() {
                        slots = 0;
                        break;
                    }
                }
                if slots == 1 {
                    self.add(selected, out);
                }
            }
            self.add(row, out);
        }
    }
    #[expect(clippy::manual_find, reason = "the step subset does not use closures")]
    fn detail_row(rows: &List<contract::InboxEntry>, key: NeedKey) -> Option<&contract::InboxEntry> {
        for row in rows {
            if super::findings::object_key(row.card_key()) == Some(key) {
                return Some(row);
            }
        }
        None
    }
    fn add(&mut self, row: &contract::InboxEntry, out: &mut Queue<Request>) {
        if let Some(filter) = self.filter.project
            && !row.shows_in(filter)
        {
            return;
        }
        self.add_card(
            row.card_key(),
            row.group(),
            row.project,
            position(row.object),
            unread(row.reply.as_deref()),
            out,
        );
    }
    fn add_card(
        &mut self,
        object: ObjectKey,
        group: InboxGroup,
        project: Option<u32>,
        position: Option<u64>,
        unread: Option<contract::Count>,
        out: &mut Queue<Request>,
    ) {
        if self.cards.len() == self.cards.capacity() {
            return;
        }
        let section = InboxReadGroup::of(group);
        let mut count = 0_u32;
        for card in &self.cards {
            if InboxReadGroup::of(card.group) == section {
                count = count.checked_add(1).expect("bounded cards");
            }
        }
        if section == InboxReadGroup::Needs && count >= self.window {
            return;
        }
        if let Some(filter) = self.filter.kind
            && kind(filter) != group
        {
            return;
        }
        for card in &self.cards {
            if card.object == object {
                return;
            }
        }
        let Some(read) = object_read(object) else { return };
        let handle = self.allocate();
        self.cards.push(Card::empty(object, group, project, position, unread, handle)).expect("inbox cards bounded");
        for index in 0..self.previous.len() {
            let old = self.previous.get_mut(index).expect("bounded card");
            if old.object == object {
                let index = self.cards.len().checked_sub(1).expect("new card");
                let card = self.cards.get_mut(index).expect("new card");
                card.page = old.page.take();
                card.withdraw_unread = old.withdraw_unread;
                card.whole = old.whole.take();
                card.task = old.task.take();
                card.words = old.words.take();
                card.key = old.key;
                card.outcome = old.outcome.take();
                break;
            }
        }
        self.pending.insert(handle).expect("inbox card reads fit");
        client(out, jig_client::Event::Read { handle, read: Readable::Jig(read) });
        let index = self.cards.len().checked_sub(1).expect("new card");
        self.read_whole(index, out);
        self.read_task(index, out);
    }
    /// Read a needs row on demand, reusing the last needs card's place.
    pub(super) fn open(&mut self, object: ObjectKey, out: &mut Queue<Request>) {
        if self.launchpad {
            return;
        }
        for card in &self.cards {
            if card.object == object {
                return;
            }
        }
        let mut requested = None;
        let mut last = None;
        for row in &self.rows {
            if row.card_key() == object {
                requested = Some(row.clone());
            }
            for (index, card) in self.cards.iter().enumerate() {
                if card.object == row.card_key() {
                    last = Some(index);
                }
            }
        }
        let Some(row) = requested else { return };
        if let Some(last) = last {
            let mut previous = List::with_capacity(self.cards.capacity());
            core::mem::swap(&mut self.cards, &mut previous);
            for (index, card) in previous.into_boxed().into_iter().enumerate() {
                if index == last {
                    client(out, jig_client::Event::Unwatch { handle: card.handle });
                    self.pending.remove(&card.handle);
                    if let Some(whole) = &card.whole {
                        client(out, jig_client::Event::Unwatch { handle: whole.handle });
                    }
                    self.previous.push(card).expect("one replaced needs card");
                } else {
                    self.cards.push(card).expect("kept cards fit");
                }
            }
        }
        self.add(&row, out);
        self.release_previous(out);
    }
    pub(super) fn launchpad_tasks(&mut self, shown: &[Option<Handle>], out: &mut Queue<Request>) {
        // Free the reads of cards that dropped out before opening their replacements.
        for card in self.cards.iter_mut() {
            if let Some(task) = &card.task
                && (card.source() != Some(task.number) || !shown.contains(&Some(card.handle)))
                && let Some(task) = card.task.take()
            {
                task.leave(out);
            }
        }
        for index in 0..self.cards.len() {
            let card = self.cards.get(index).expect("bounded card index");
            if shown.contains(&Some(card.handle)) {
                self.read_task(index, out);
            }
        }
    }
    fn read_task(&mut self, index: u32, out: &mut Queue<Request>) {
        let card = self.cards.get_mut(index).expect("bounded card index");
        let Some(source) = card.source() else { return };
        if card.document().is_some() || card.task.is_some() {
            return;
        }
        // A person task in words names its requester only after the card has arrived.
        if card.page.is_none() {
            return;
        }
        card.task = Some(TaskRead::new(source, &mut self.next, out));
    }
    fn read_whole(&mut self, index: u32, out: &mut Queue<Request>) {
        let card = self.cards.get_mut(index).expect("bounded card index");
        let Some(ReadValue::PersonTask(task)) = &card.page else { return };
        if !crate::question::in_words(task) || !task.spec.specification.words.cut {
            return;
        }
        if let Some(whole) = &card.whole
            && (whole.reading || whole.words().is_some())
        {
            return;
        }
        let handle = handle(self.next);
        self.next = self.next.checked_add(1).expect("inbox handles fit");
        card.whole = Some(Whole::start(task.task.task, contract::TaskTextField::Specification, handle, out));
    }
    /// Whether this section's read has answered with its value since the page opened
    /// (temper/docs/design/client/pages/README.md).
    #[must_use]
    pub const fn answered(&self, group: InboxReadGroup) -> bool {
        match group {
            InboxReadGroup::Needs => *self.answered.first().expect("needs section"),
            InboxReadGroup::Updates => *self.answered.last().expect("updates section"),
        }
    }
    /// The needs' read has answered and every card read it sent has: what the cards say
    /// stands, through each later refresh, until the next answer changes it.
    #[must_use]
    pub const fn known(&self) -> bool {
        self.known
    }
    /// The entries watch's refusal, whether or not its first document arrived.
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.entries)?.too_large
    }
    pub(super) fn needs_answered(&self, client: &Client) -> bool {
        let Some(document) = client.document(self.entries) else { return false };
        if document.too_large.is_some() {
            return true;
        }
        if let Some(Latest::Jig(Delivery::Inbox(_))) = document.latest {
            return document.state != jig_client::State::Ended && self.known();
        }
        false
    }
    pub(super) fn told(
        &mut self,
        source: &Client,
        now: Time,
        told: Told,
        limits: &Limits,
        out: &mut Queue<Request>,
    ) -> bool {
        if let Some(InboxDetail::About { asker, question }) = self.detail
            && let Some(About::Reading(waiting)) = self.about
        {
            if let Told::Page { handle, page } = &told
                && *handle == waiting
            {
                self.about = Some(match super::tasks::question_page(page, asker, question) {
                    Some(question) => About::Shown(Box::new(question.clone())),
                    None => About::Unavailable,
                });
                return true;
            }
            if let Told::Ended { handle, .. } = &told
                && *handle == waiting
            {
                self.about = Some(About::Unavailable);
                return true;
            }
        }
        if let Some(read) = &mut self.provenance
            && read.told(source, now, &told)
        {
            return true;
        }
        if let Some(asker) = &mut self.asker
            && asker.told(source, now, &told)
        {
            return true;
        }
        if let Some(milestone) = &mut self.milestone
            && milestone.told(&told, source, limits, out)
        {
            return true;
        }
        if let Some(goal) = &mut self.goal
            && goal.told(&told)
        {
            return true;
        }
        for card in self.cards.iter_mut() {
            if let Some(task) = &mut card.task
                && task.told(&told)
            {
                return true;
            }
        }
        let changed = self.receive(source, now, told, out);
        self.known |= self.answered(InboxReadGroup::Needs) && self.delivered(source);
        changed
    }
    fn receive(&mut self, source: &Client, now: Time, told: Told, out: &mut Queue<Request>) -> bool {
        if !self.launchpad
            && let Told::Changed { handle } = &told
            && *handle == self.entries
        {
            if self.too_large(source).is_none() {
                self.refresh(source, out);
            } else {
                self.needs_current = false;
            }
            return true;
        }
        if let Told::Ended { handle, .. } = &told
            && *handle == self.entries
        {
            self.needs_current = false;
        }
        if let Told::Ended { handle, .. } = &told
            && self.queries.contains(handle)
        {
            self.pending.remove(handle);
            if *handle == self.queries[0] {
                self.needs_page = None;
                self.needs_asking.answered();
            }
            if !self.pending.contains(&self.queries[0]) && !self.pending.contains(&self.queries[1]) {
                self.apply(out);
            }
            return true;
        }
        if self.launchpad
            && let Told::Ended { handle, .. } = &told
        {
            for card in self.cards.iter_mut() {
                if let Some(whole) = &mut card.whole
                    && whole.handle == *handle
                {
                    whole.reading = false;
                    return true;
                }
            }
            if self.pending.remove(handle) {
                for card in self.cards.iter_mut() {
                    if card.handle == *handle
                        && let Some(origin) = &mut card.launchpad
                    {
                        origin.failed = true;
                    }
                }
                return true;
            }
            return false;
        }
        let Told::Page { handle, page } = told else { return false };
        for card in self.cards.iter_mut() {
            if let Some(whole) = &mut card.whole
                && whole.handle == handle
                && let ObjectKey::PersonTask(task) = card.object
            {
                whole.told(task, self.long_text, page, out);
                return true;
            }
        }
        let answered = self.pending.remove(&handle);
        if self.queries.contains(&handle) {
            if handle == self.queries[0] {
                if !self.needs_answer(source, now, page, out) {
                    return true;
                }
            } else if let Readout::Jig(ReadResult::Value(ReadValue::Inbox(page))) = page {
                self.arrived[1] = Some(page);
            }
            if !self.pending.contains(&self.queries[0]) && !self.pending.contains(&self.queries[1]) {
                self.apply(out);
            }
        } else {
            for index in 0..self.cards.len() {
                let card = self.cards.get_mut(index).expect("bounded card index");
                if card.handle == handle && (!self.launchpad || answered) {
                    card.receive(page, source);
                    self.read_whole(index, out);
                    if !self.launchpad {
                        self.read_task(index, out);
                    }
                    return true;
                }
            }
            return answered;
        }
        true
    }
    /// The party's row for a need, whether or not its card is read.
    #[must_use]
    #[expect(clippy::manual_find, reason = "the step subset does not use closures")]
    pub fn need_row(&self, object: ObjectKey) -> Option<&contract::InboxEntry> {
        for row in &self.rows {
            if row.card_key() == object {
                return Some(row);
            }
        }
        None
    }
    /// The needs' groups in the inbox's order (temper/docs/design/client/pages/README.md, Home).
    #[expect(clippy::disallowed_methods, reason = "Home's contract exposes a filtered iterator over the inbox's cards")]
    pub fn needs(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(|card| match card.group {
            InboxGroup::Words
            | InboxGroup::Proposals
            | InboxGroup::Questions
            | InboxGroup::Escalations
            | InboxGroup::PersonTasks => true,
            InboxGroup::Results | InboxGroup::Replies => false,
        })
    }
    /// The entries have arrived and every read sent by this refresh has answered.
    #[must_use]
    pub fn delivered(&self, client: &Client) -> bool {
        let Some(document) = client.document(self.entries) else { return false };
        document.latest.is_some() && self.pending.is_empty()
    }
    #[must_use]
    pub fn results_through(&self) -> Option<u64> {
        let mut through = None;
        for card in &self.cards {
            if card.group == InboxGroup::Results {
                through = through.max(card.position);
            }
        }
        through
    }
}
pub(super) fn object_read(object: ObjectKey) -> Option<Read> {
    Some(match object {
        ObjectKey::Task(task) => Read::Task { task },
        ObjectKey::Proposal(proposal) => Read::Proposal { proposal },
        ObjectKey::Escalation(task) => Read::Escalation { task },
        ObjectKey::Words { task, message } => Read::Words { task, message },
        ObjectKey::Question { task, message } => Read::Question { task, message },
        ObjectKey::PersonTask(task) => Read::PersonTask { task },
        ObjectKey::Result(task) => Read::Result { task },
        ObjectKey::Note { .. } => return None,
    })
}
fn release_card(card: &Card, out: &mut Queue<Request>) {
    if match &card.launchpad {
        Some(card) => card.requested(),
        None => true,
    } {
        client(out, jig_client::Event::Unwatch { handle: card.handle });
    }
    if let Some(task) = &card.task {
        task.leave(out);
    }
    if let Some(whole) = &card.whole {
        client(out, jig_client::Event::Unwatch { handle: whole.handle });
    }
}
#[must_use]
pub const fn kind(kind: Kind) -> InboxGroup {
    match kind {
        Kind::Proposal => InboxGroup::Proposals,
        Kind::Question => InboxGroup::Questions,
        Kind::Held => InboxGroup::Escalations,
        Kind::PersonTask => InboxGroup::PersonTasks,
    }
}
fn handle(number: u64) -> Handle {
    Handle { asker: Owner::Pages.asker(), number }
}
fn position(object: contract::InboxObject) -> Option<u64> {
    if let contract::InboxObject::Result { position } = object { Some(position) } else { None }
}

fn unread(reply: Option<&contract::TaskLine>) -> Option<contract::Count> {
    match reply {
        Some(line) => match &line.conversation {
            Some(conversation) => Some(conversation.unread),
            None => None,
        },
        None => None,
    }
}
