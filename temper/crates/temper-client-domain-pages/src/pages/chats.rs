//! Chats and their document provenance (temper/docs/design/client/pages/README.md).
//! The live list is completed independently of the bounded closed page.
pub(super) mod copy_start;
mod started;
pub use copy_start::{CopyRefusal, CopyStartAnswer, answer as copy_start_answer};
use started::ClosedStart;

use super::{
    Request,
    ended::EndedRead,
    live_tasks::{LiveList, without_live},
};
use crate::address::ChatsFilter;
use crate::pages::Routing;
use crate::{Address, Limits, owner::Owner};
use alloc::boxed::Box;
use jig_client::contract::{
    self as c, Delivery, EndedGroup, Me, Read, ReadResult, ReadValue, TaskPage, TaskQuery, Text,
};
use jig_client::{Client, Handle, Key, Latest, Readable, Readout, Told, Watchable};
use skein_lib::{List, Map, Queue};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::{self as wire, v1 as w};

/// Ask temper's stock template (temper/docs/design/protocol/configuration/stock.md).
pub const ASKING_TEMPLATE: u32 = 5;

fn project_name(me: &Me, project: u32) -> Option<&[u8]> {
    for row in &me.projects {
        if row.project == project {
            return Some(row.name.bytes());
        }
    }
    None
}

/// The starters on Ask temper (temper/docs/design/client/pages/ask-temper.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    Explain,
    Configure,
}

impl Question {
    /// The person's first message, used in the hint as well as the request.
    #[must_use]
    pub fn message(self, project: &[u8]) -> Box<[u8]> {
        match self {
            Self::Explain => b"Briefly, how does temper work, from my ask to main?".as_slice().into(),
            Self::Configure => skein_lib::bytes::concat(&[
                b"What can I configure through you, and what is set in ",
                project,
                b"'s .temper/ files instead?",
            ]),
        }
    }
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the configured query is private watch bookkeeping")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "pagination, delivery and independent read answers are separate facts"
)]
pub struct Chats {
    pub filter: ChatsFilter,
    pub live: Handle,
    pub closed: Handle,
    pub documents: Map<u64, c::DocumentText>,
    attention: Map<u64, w::Attention>,
    pub goals: Handle,
    goal_tasks: List<u64>,
    window: u32,
    pub words: Box<[u8]>,
    pub beyond: u64,
    pub start: Option<Key>,
    pub page: Option<TaskPage>,
    pub refusal: Option<jig_client::shapes::NotOffered>,
    pub outcome: Option<jig_client::Outcome>,
    pub copy_refusal: Option<CopyRefusal>,
    starting_copy: bool,
    pub(crate) opening: Option<u64>,
    keep_words: bool,
    pub(super) live_list: LiveList,
    filtered_closed: Option<List<c::TaskLine>>,
    first: bool,
    ended_read: EndedRead,
    closed_start: Option<ClosedStart>,
    page_delivered: bool,
    page_answered: bool,
}
impl Chats {
    #[must_use]
    pub fn new(first: u64) -> Self {
        Self {
            filter: ChatsFilter::All,
            live: handle(first),
            closed: handle(first.checked_add(1).expect("page handles fit")),
            documents: Map::with_capacity(0),
            attention: Map::with_capacity(0),
            goals: handle(first.checked_add(2).expect("page handles fit")),
            goal_tasks: List::with_capacity(0),
            window: 0,
            words: Box::default(),
            beyond: 0,
            start: None,
            page: None,
            refusal: None,
            outcome: None,
            copy_refusal: None,
            starting_copy: false,
            opening: None,
            keep_words: false,
            live_list: LiveList::new(None),
            filtered_closed: None,
            first: true,
            ended_read: EndedRead::new(),
            closed_start: None,
            page_delivered: false,
            page_answered: false,
        }
    }
    // A launchpad keeps the lists, not a start's ability to navigate after leaving.
    pub(super) fn leave_composer(&mut self) {
        self.start = None;
        self.opening = None;
        self.starting_copy = false;
        self.words = Box::default();
        self.beyond = 0;
        self.refusal = None;
        self.outcome = None;
        self.copy_refusal = None;
    }
    pub fn leave(&mut self, out: &mut Queue<Request>) -> u64 {
        self.live_list.end(out);
        self.stop_start_check(out);
        for handle in [self.live, self.closed, self.goals] {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
        self.goals.number.checked_add(1).expect("page handles fit")
    }
    pub fn configure(&mut self, me: Option<&Me>, project: Option<u32>, limits: &Limits, out: &mut Queue<Request>) {
        let query = match (me, project) {
            (Some(me), Some(project)) => query(me, project),
            (Some(_), None) | (None, Some(_) | None) => None,
        };
        if self.live_list.query == query {
            return;
        }
        if self.live_list.query.is_some() {
            self.leave(out);
        }
        self.live_list = LiveList::new(query.clone());
        self.window = limits.client.domain.rows;
        self.goal_tasks = List::with_capacity(0);
        self.documents = Map::uncapped();
        self.attention = Map::uncapped();
        self.page = None;
        self.filtered_closed = None;
        self.page_delivered = false;
        self.page_answered = false;
        self.first = true;
        self.ended_read = EndedRead::new();
        if let Some(query) = query {
            out.push(Request::Client(jig_client::Event::Watch {
                handle: self.live,
                subject: Watchable::Jig(c::Subject::Tasks { query, window: limits.client.domain.rows }),
            }));
            self.read(None, out);
        }
    }
    pub(crate) fn reconcile(&mut self, client: &Client) -> bool {
        if !self.live_list.take_reprojection() {
            return false;
        }
        let mut documents = Map::uncapped();
        let mut attention = Map::uncapped();
        let live = self.live_list.lines(client, self.live);
        self.filtered_closed = without_live(self.raw_closed(), live);
        let closed = self.closed_rows();
        for lines in [live, closed] {
            for line in lines {
                let task = line.chip.task;
                let fact = match parts::chat_change(line) {
                    Some(part) => part.attention,
                    None => self.attention.get(&task).cloned(),
                };
                if let Some(fact) = fact {
                    attention.insert(task, fact).expect("live and closed chat rows fit");
                }
                let document = match parts::chat(line) {
                    Some(part) => match part.document {
                        Some(document) => {
                            Some(c::DocumentText::complete(Text::new(document, 512).expect("chat part document bound")))
                        }
                        None => None,
                    },
                    None => self.documents.get(&line.chip.task).cloned(),
                };
                if let Some(document) = document {
                    documents.insert(line.chip.task, document).expect("live and closed chat rows fit");
                }
            }
        }
        self.documents = documents;
        self.attention = attention;
        true
    }
    pub(super) fn attention(&self, task: u64) -> Option<&w::Attention> {
        self.attention.get(&task)
    }
    pub(crate) fn close_goals(&mut self, out: &mut Queue<Request>) {
        if !self.goal_tasks.is_empty() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle: self.goals }));
            self.goal_tasks = List::with_capacity(0);
        }
    }
    /// The newest goal this person started from a row, breaking clock ties by goal number.
    #[must_use]
    pub fn goal_from(forge: &crate::forge::Side, project: u32, task: u64) -> Option<u64> {
        let mut newest = None;
        for (goal, at) in forge.goals_from(project, task) {
            if match newest {
                Some(prior) => (at, goal) > prior,
                None => true,
            } {
                newest = Some((at, goal));
            }
        }
        match newest {
            Some((_, goal)) => Some(goal),
            None => None,
        }
    }
    pub(crate) fn goal_watch(
        &mut self,
        client: &Client,
        forge: &crate::forge::Side,
        rows: u32,
        out: &mut Queue<Request>,
    ) {
        let Some(query) = &self.live_list.query else { return };
        let Some(project) = query.project else { return };
        let mut tasks = List::with_capacity(rows);
        let live = self.live_list.lines(client, self.live);
        let closed = self.closed_rows();
        // The newest rows across both windows share one chips window.
        let mut previous = None;
        for _ in 0..rows {
            let mut next: Option<(skein_lib::Wall, u64)> = None;
            for lines in [live, closed] {
                for line in lines {
                    let key = (line.ended_at.unwrap_or(line.last_activity), line.chip.task);
                    if let Some(prior) = previous
                        && !newer(prior, key)
                    {
                        continue;
                    }
                    if let Some(chosen) = next
                        && !newer(key, chosen)
                    {
                        continue;
                    }
                    next = Some(key);
                }
            }
            let Some(key) = next else { break };
            previous = Some(key);
            if let Some(goal) = Self::goal_from(forge, project, key.1)
                && !tasks.as_slice().contains(&goal)
            {
                tasks.push(goal).expect("one goal per selected row");
            }
        }
        if tasks == self.goal_tasks {
            return;
        }
        if !self.goal_tasks.is_empty() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle: self.goals }));
        }
        if !tasks.is_empty() {
            out.push(Request::Client(jig_client::Event::Watch {
                handle: self.goals,
                subject: Watchable::Jig(c::Subject::Chips { tasks: tasks.clone() }),
            }));
        }
        self.goal_tasks = tasks;
    }
    #[must_use]
    pub fn goal_chip<'a>(&self, client: &'a Client, goal: u64) -> Option<&'a c::Chip> {
        let document = client.document(self.goals)?;
        if document.state == jig_client::State::Ended {
            return None;
        }
        if let Some(Latest::Jig(Delivery::Chips(chips))) = document.latest {
            for chip in chips {
                if chip.task == goal {
                    return Some(chip);
                }
            }
        }
        None
    }
    fn read(&mut self, ended: Option<c::Cursor>, out: &mut Queue<Request>) {
        if let Some(query) = &self.live_list.query {
            self.ended_read.start();
            out.push(Request::Client(jig_client::Event::Read {
                handle: self.closed,
                read: Readable::Jig(Read::Tasks {
                    query: TaskQuery {
                        phase: Some(c::PhaseClass::Ended),
                        order: c::QueryOrder::Ended,
                        ..query.clone()
                    },
                    live: None,
                    ended,
                }),
            }));
        }
    }
    pub fn older(&mut self, out: &mut Queue<Request>) {
        if let Some(page) = &self.page
            && let EndedGroup::Rows { after: Some(after), .. } = &page.ended
        {
            self.first = false;
            self.read(Some(after.clone()), out);
        }
    }
    pub fn write(&mut self, words: Box<[u8]>, limits: &Limits) {
        (self.words, self.beyond) = super::composer::held(words, limits.client.domain.long_text);
    }
    #[expect(clippy::too_many_arguments, reason = "the account document supplies the preview’s default account")]
    pub(crate) fn ask_chat(
        &mut self,
        me: Option<&Me>,
        project: u32,
        question: Option<Question>,
        choice: &super::choice::Draft,
        accounts: Option<&c::Accounts>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if self.start.is_some() {
            return;
        }
        let Some(me) = me else { return };
        let (words, beyond) = match question {
            Some(question) => {
                let Some(name) = project_name(me, project) else { return };
                (question.message(name), 0)
            }
            None => (self.words.clone(), self.beyond),
        };
        if super::composer::over(&words, beyond, me.words_bytes) > 0 {
            return;
        }
        if words.is_empty() || !choice.valid(me) || jig_client::shapes::template(me, project, ASKING_TEMPLATE).is_none()
        {
            return;
        }
        let Ok(words) = Text::new(words, u32::MAX) else { return };
        let ask = jig_client::shapes::chat_from(me, project, ASKING_TEMPLATE, words);
        self.copy_refusal = None;
        match ask {
            Ok(mut ask) => {
                if let c::Ask::Create { tasks, .. } = &mut ask
                    && let Some(task) = tasks.get_mut(0)
                {
                    task.llm = choice.start_choice(me, project, ASKING_TEMPLATE, accounts);
                }
                *serial = serial.checked_add(1).expect("page keys fit");
                let key = Key { asker: Owner::Pages.asker(), number: *serial };
                self.start = Some(key);
                self.keep_words = question.is_some();
                self.refusal = None;
                self.outcome = None;
                out.push(Request::Client(jig_client::Event::Send {
                    key,
                    name: None,
                    request: jig_client::Ask::Jig(Box::new(ask)),
                }));
            }
            Err(why) => self.refusal = Some(why),
        }
    }
    pub fn told(&mut self, told: Told, client: &Client, address: &Address, out: &mut Queue<Request>) -> bool {
        match told {
            Told::Changed { handle } if handle == self.live => {
                self.live_list.changed(client, self.live, out);
                if self.first && self.ended_read.changed(client, self.live) {
                    self.read(None, out);
                }
                true
            }
            Told::Page { handle, page: Readout::Jig(ReadResult::Value(ReadValue::Tasks(page))) }
                if handle == self.closed =>
            {
                self.page_delivered = true;
                self.page_answered = true;
                let again = self.ended_read.answered(if self.first { Some(page.ended_mark) } else { None });
                self.page = Some(*page);
                self.live_list.ended_rows_changed();
                if again {
                    self.read(None, out);
                }
                true
            }
            Told::Page { handle, .. } if handle == self.closed => {
                self.ended_read.answered(None);
                self.page_delivered = true;
                self.page_answered = true;
                true
            }
            Told::Ended { handle, .. } if handle == self.closed => {
                self.ended_read.answered(None);
                self.page_delivered = true;
                self.page_answered = true;
                true
            }
            Told::Ended { handle, .. } if handle == self.live => {
                // Home counts a refused watch as delivered, even when no handle was admitted.
                self.live_list.end(out);
                true
            }
            Told::Changed { handle } | Told::Ended { handle, .. } if handle == self.goals => true,
            Told::Pending { key } if Some(key) == self.start => true,
            Told::Answered { key, outcome } if Some(key) == self.start => {
                if let jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(value))) = &outcome {
                    if let c::Outcome::Document(c::DocumentOutcome::Created { first, .. }) = value {
                        self.opening = Some(*first);
                        show_chat(*first, address, out);
                        if !self.keep_words {
                            self.words = Box::default();
                            self.beyond = 0;
                        }
                    } else if let c::Outcome::Made { what: c::Made::Tasks { tasks } } = value
                        && let Some(task) = tasks.get(0)
                    {
                        self.opening = Some(*task);
                        show_chat(*task, address, out);
                        if !self.keep_words {
                            self.words = Box::default();
                            self.beyond = 0;
                        }
                    }
                }
                self.outcome = Some(outcome);
                self.start = None;
                true
            }
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Changed { .. }
            | Told::Text { .. }
            | Told::Ended { .. }
            | Told::Page { .. } => false,
        }
    }
    /// Both chat lists have answered, including refused or failed answers (client/pages/work.md, 1).
    #[must_use]
    pub fn known(&self, client: &Client) -> bool {
        self.live_list.query.is_none() || (self.page_answered && self.live_answered(client))
    }
    pub(super) fn delivered(&self, client: &Client, project: u32) -> bool {
        let Some(query) = &self.live_list.query else { return false };
        query.project == Some(project) && self.page_delivered && self.live_answered(client)
    }
    // The start waits for the watch, not its live traversal or closed page.
    pub(super) fn first_window(&self, client: &Client) -> super::launchpad::ReadState {
        use super::launchpad::ReadState;
        if self.live_list.query.is_none() {
            return ReadState::Answered;
        }
        let Some(document) = client.document(self.live) else {
            return if self.live_list.ended() { ReadState::Failed } else { ReadState::Out };
        };
        if document.too_large.is_some() || document.state == jig_client::State::Ended {
            return ReadState::Failed;
        }
        match document.latest {
            Some(Latest::Jig(Delivery::Tasks(_))) => ReadState::Answered,
            Some(Latest::Jig(_) | Latest::Family(_)) | None => ReadState::Out,
        }
    }
    // The tab draws and counts only complete rows. A cut first window can
    // release the start wait without supplying those rows.
    pub(super) fn launchpad_read(&self, client: &Client) -> super::launchpad::ReadState {
        use super::launchpad::ReadState;
        let first = self.first_window(client);
        if first != ReadState::Answered || self.live_list.query.is_none() || self.live_list.held().is_some() {
            return first;
        }
        if self.live_list.walk_failed() { ReadState::Failed } else { ReadState::Out }
    }

    fn live_answered(&self, client: &Client) -> bool {
        self.live_list.answered() || self.too_large(client).is_some()
    }
    pub(super) fn chat_counts(&self, client: &Client, me: Option<&Me>, project: u32) -> bool {
        let Some(query) = &self.live_list.query else { return false };
        if query.project != Some(project) {
            return false;
        }
        let mut asking = false;
        if let Some(live) = self.active_live(client) {
            count_rows(live.as_slice(), me, project, &mut asking);
        }
        if let Some(page) = &self.page {
            count_rows(page.live.as_slice(), me, project, &mut asking);
            count_rows(self.raw_closed(), me, project, &mut asking);
        }
        asking
    }
    /// The person's newest Ask temper chat in the project, not closed
    /// (temper/docs/design/client/pages/README.md, Settings).
    #[must_use]
    pub fn open_asking(&self, client: &Client, me: Option<&Me>, project: u32) -> Option<u64> {
        let query = self.live_list.query.as_ref()?;
        if query.project != Some(project) {
            return None;
        }
        let me = me?;
        let mut newest = None;
        if let Some(live) = self.active_live(client) {
            newest_asking(live.as_slice(), me, project, &mut newest);
        }
        if let Some(page) = &self.page {
            newest_asking(page.live.as_slice(), me, project, &mut newest);
        }
        newest
    }
    pub(super) fn active_live(&self, client: &Client) -> Option<&List<c::TaskLine>> {
        if client.document(self.live)?.state == jig_client::State::Ended {
            return None;
        }
        self.live(client)
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.live)?.too_large
    }
    #[must_use]
    pub fn live(&self, client: &Client) -> Option<&List<c::TaskLine>> {
        self.live_list.rows(client, self.live)
    }
    #[must_use]
    pub fn closed_rows(&self) -> &[c::TaskLine] {
        match &self.filtered_closed {
            Some(rows) => rows.as_slice(),
            None => self.raw_closed(),
        }
    }
    fn raw_closed(&self) -> &[c::TaskLine] {
        if let Some(page) = &self.page
            && let EndedGroup::Rows { rows, .. } = &page.ended
        {
            return rows.as_slice();
        }
        &[]
    }
    #[must_use]
    pub fn more_closed(&self) -> bool {
        if let Some(page) = &self.page
            && let EndedGroup::Rows { after, .. } = &page.ended
        {
            return after.is_some();
        }
        false
    }
}

fn query(me: &Me, project: u32) -> Option<TaskQuery> {
    let template = jig_client::shapes::template(me, project, jig_client::shapes::CHAT)?;
    Some(TaskQuery {
        parts: List::from_boxed(Box::new([parts::asks(wire::CHAT_PART), parts::asks(wire::CHANGE_PART)])),
        project: Some(project),
        requester: Some(c::Requester::Person(me.party.number)),
        root: None,
        parent: None,
        label: Some(template.label),
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: c::QueryOrder::Activity,
    })
}

fn handle(number: u64) -> Handle {
    Handle { asker: Owner::Pages.asker(), number }
}

/// A chat of template 5's charter (temper/docs/design/client/pages/README.md, To begin).
#[must_use]
pub fn asking(me: &Me, project: u32, executor: &c::ChipExecutor) -> bool {
    let Some(template) = jig_client::shapes::template(me, project, ASKING_TEMPLATE) else { return false };
    let charter = match executor {
        c::ChipExecutor::Agent { charter, .. } => *charter,
        c::ChipExecutor::Job { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => return false,
    };
    template.executor == c::TemplateExecutor::Charter(charter)
}

fn count_rows(rows: &[c::TaskLine], me: Option<&Me>, project: u32, found: &mut bool) {
    for row in rows {
        if row.project == project {
            let asking = match me {
                Some(me) => asking(me, project, &row.chip.executor),
                None => false,
            };
            *found |= asking;
        }
    }
}

fn show_chat(task: u64, from: &Address, out: &mut Queue<Request>) {
    let address = Address::Chat { task };
    out.push(if let Address::NewChat = from { Request::Replace { address } } else { Request::Show { address } });
}

fn newest_asking(rows: &[c::TaskLine], me: &Me, project: u32, newest: &mut Option<u64>) {
    for row in rows {
        if row.project == project
            && asking(me, project, &row.chip.executor)
            && row.ended_at.is_none()
            && !ended(&row.chip)
        {
            *newest = Some(match *newest {
                Some(task) => task.max(row.chip.task),
                None => row.chip.task,
            });
        }
    }
}

/// A chat whose phase or phase facts have ended (temper/docs/design/client/pages/README.md).
#[must_use]
pub fn ended(chip: &c::Chip) -> bool {
    use c::{ChipPhase, ChipPhaseFacts, Phase};
    if let Phase::Done | Phase::Ended | Phase::Failed | Phase::Cancelled = chip.phase {
        return true;
    }
    if let ChipPhaseFacts { phase: ChipPhase::Ended, .. } = chip.details.as_ref() {
        return true;
    }
    false
}

pub(super) fn newer(a: (skein_lib::Wall, u64), b: (skein_lib::Wall, u64)) -> bool {
    a.0 > b.0 || (a.0 == b.0 && a.1 < b.1)
}

pub(crate) fn refresh(root: &mut dyn Routing, out: &mut Queue<Request>) {
    let parts = root.parts();
    if let Address::Chats { .. } = parts.pages.address
        && let Some(chats) = &mut parts.pages.chats
    {
        chats.goal_watch(parts.client, parts.forge, chats.window, out);
    }
}
