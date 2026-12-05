//! Goals and their reports (temper/docs/design/client/pages/README.md, Goals).
mod rows;
pub use rows::{GroupRow, goal, groups};

use super::{
    Request,
    ended::EndedRead,
    live_tasks::{LiveList, without_live},
    report,
};
use crate::{GoalsFilter, Limits, owner::Owner};
use jig_client::{Client, Handle, Latest, Readable, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Set, Wall};
use temper_client_domain_forge::parts;

/// The open project's goal fact, taking held lists (temper/docs/design/client/pages/milestone.md, 1).
#[derive(Debug)]
pub(super) struct HasGoals {
    goals: Fact,
    milestones: Option<Fact>,
}
impl HasGoals {
    pub(super) fn new() -> Self {
        Self { goals: Fact::new(), milestones: None }
    }
    #[expect(clippy::too_many_arguments, reason = "the fact takes both held lists and the client's delivered state")]
    pub(super) fn configure(
        &mut self,
        me: Option<&c::Me>,
        project: Option<u32>,
        goals: Option<&Goals>,
        milestones: Option<&super::milestones::Milestones>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let query = match (me, project) {
            (Some(me), Some(project)) => query(me, project),
            (Some(_), None) | (None, Some(_) | None) => None,
        };
        let list = match goals {
            Some(goals) => Some(goals.has_rows(client).unwrap_or(self.goals.has(client, project.unwrap_or(0)))),
            None => None,
        };
        self.goals.configure(query, list, client, out);
        let offered = match (me, project) {
            (Some(me), Some(project)) => super::milestones::query(me, project).is_some(),
            (Some(_), None) | (None, Some(_) | None) => false,
        };
        if offered && self.milestones.is_none() {
            let live = handle(*next);
            *next = next.checked_add(1).expect("page handles fit");
            let read = handle(*next);
            *next = next.checked_add(1).expect("page handles fit");
            self.milestones = Some(Fact {
                live,
                read,
                milestone: true,
                query: None,
                ended: false,
                borrowed: false,
                until_live: None,
                ended_read: EndedRead::new(),
            });
        }
        if let Some(fact) = &mut self.milestones {
            let query = match (me, project) {
                (Some(me), Some(project)) => super::milestones::query(me, project),
                (Some(_), None) | (None, Some(_) | None) => None,
            };
            let list = match milestones {
                Some(list) => Some(list.has_rows(client).unwrap_or(fact.has(client, project.unwrap_or(0)))),
                None => None,
            };
            fact.configure(query, list, client, out);
        }
    }
    pub(super) fn told(&mut self, told: &Told, client: &Client, out: &mut Queue<Request>) -> bool {
        if self.goals.told(told, client, out) {
            return true;
        }
        match &mut self.milestones {
            Some(fact) => fact.told(told, client, out),
            None => false,
        }
    }
    pub(super) fn has(&self, client: &Client, project: u32) -> bool {
        self.goals.has(client, project)
            || match &self.milestones {
                Some(fact) => fact.has(client, project),
                None => false,
            }
    }
    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        self.goals.leave(out);
        if let Some(fact) = &mut self.milestones {
            fact.leave(out);
        }
    }
}
#[derive(Debug)]
struct Fact {
    query: Option<c::TaskQuery>,
    ended: bool,
    borrowed: bool,
    until_live: Option<bool>,
    live: Handle,
    read: Handle,
    milestone: bool,
    ended_read: EndedRead,
}

impl Fact {
    fn new() -> Self {
        Self {
            query: None,
            ended: false,
            borrowed: false,
            until_live: None,
            milestone: false,
            ended_read: EndedRead::new(),
            live: handle(u64::MAX.checked_sub(1).expect("reserved goal watch handle")),
            read: handle(u64::MAX.checked_sub(2).expect("reserved goal read handle")),
        }
    }
    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        if self.query.take().is_some() && !self.borrowed {
            for handle in [self.live, self.read] {
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            }
        }
        self.ended = false;
        self.borrowed = false;
        self.until_live = None;
        self.ended_read = EndedRead::new();
    }
    fn configure(&mut self, next: Option<c::TaskQuery>, list: Option<bool>, client: &Client, out: &mut Queue<Request>) {
        let retained = match &next {
            Some(query) if self.query == next => self.has(client, query.project.unwrap_or(0)),
            Some(_) | None => false,
        };
        if self.query == next && self.borrowed == list.is_some() {
            if let Some(has) = list {
                self.ended = has;
            }
            return;
        }
        self.leave(out);
        self.query.clone_from(&next);
        if let Some(has) = list {
            self.borrowed = true;
            self.ended = has;
        } else if let Some(query) = next {
            self.until_live = Some(retained);
            out.push(Request::Client(jig_client::Event::Watch {
                handle: self.live,
                subject: Watchable::Jig(c::Subject::Tasks { query, window: 1 }),
            }));
            self.read_ended(out);
        }
    }
    fn read_ended(&mut self, out: &mut Queue<Request>) {
        if !self.borrowed
            && let Some(query) = &self.query
        {
            self.ended_read.start();
            out.push(Request::Client(jig_client::Event::Read {
                handle: self.read,
                read: Readable::Jig(c::Read::Tasks {
                    query: c::TaskQuery {
                        phase: Some(c::PhaseClass::Ended),
                        order: c::QueryOrder::Ended,
                        ..query.clone()
                    },
                    live: None,
                    ended: None,
                }),
            }));
        }
    }
    pub(super) fn told(&mut self, told: &Told, client: &Client, out: &mut Queue<Request>) -> bool {
        match told {
            Told::Page { handle, page } if *handle == self.read && !self.borrowed => {
                if self.query.is_some() {
                    let mut mark = None;
                    if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page {
                        mark = Some(page.ended_mark);
                        self.ended = match &page.ended {
                            c::EndedGroup::Rows { rows, .. } => !rows.is_empty(),
                            c::EndedGroup::None => false,
                        };
                    }
                    if self.ended_read.answered(mark) && self.milestone {
                        self.read_ended(out);
                    }
                }
                true
            }
            Told::Changed { handle } if *handle == self.live && !self.borrowed => {
                self.until_live = None;
                if self.milestone && self.ended_read.changed(client, self.live) {
                    self.read_ended(out);
                }
                true
            }
            Told::Ended { handle, .. } => *handle == self.live,
            Told::Changed { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Page { .. } => false,
        }
    }
    pub(super) fn has(&self, client: &Client, project: u32) -> bool {
        let Some(query) = &self.query else { return false };
        if query.project != Some(project) {
            return false;
        }
        if self.ended {
            return true;
        }
        if self.borrowed {
            return false;
        }
        if let Some(previous) = self.until_live {
            return previous;
        }
        if let Some(document) = client.document(self.live)
            && document.state != jig_client::State::Ended
            && let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
        {
            return !tasks.rows.is_empty();
        }
        false
    }
}

#[derive(Debug)]
struct Row {
    milestone: Option<u64>,
    report: Option<report::Report>,
    attention: Option<temper_client_protocol_wire::v1::Attention>,
    closing: temper_client_protocol_wire::v1::GoalClosing,
    reds_owed: u32,
    live_tasks: Option<u32>,
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "handles and filter are public; read bookkeeping belongs to the page")]
pub struct Goals {
    pub filter: GoalsFilter,
    pub live: Handle,
    pub ended: Handle,
    pub(super) live_list: LiveList,
    reader: Option<u64>,
    filtered_ended: Option<List<c::TaskLine>>,
    page: Option<c::TaskPage>,
    first: bool,
    ended_read: EndedRead,
    page_answered: bool,
    ended_count: Map<u64, ()>,
    needs_answered: bool,
    selection: Option<List<c::InboxSelection>>,
    // One decoded projection per task still in the live or held ended list.
    rows: Map<u64, Row>,
}

impl Goals {
    #[must_use]
    pub fn new(first: u64) -> Self {
        Self {
            filter: GoalsFilter::All,
            live: handle(first),
            ended: handle(first.checked_add(1).expect("page handles fit")),
            live_list: LiveList::new(None),
            reader: None,
            filtered_ended: None,
            page: None,
            first: true,
            ended_read: EndedRead::new(),
            page_answered: false,
            ended_count: Map::uncapped(),
            needs_answered: false,
            selection: None,
            rows: Map::uncapped(),
        }
    }
    pub fn leave(&mut self, out: &mut Queue<Request>) -> u64 {
        self.live_list.end(out);
        for handle in [self.live, self.ended] {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
        self.ended.number.checked_add(1).expect("page handles fit")
    }
    pub fn configure(
        &mut self,
        me: Option<&c::Me>,
        project: u32,
        client: &Client,
        limits: &Limits,
        out: &mut Queue<Request>,
    ) {
        let next = match me {
            Some(me) => query(me, project),
            None => None,
        };
        let reader = match me {
            Some(me) => Some(me.party.number),
            None => None,
        };
        if self.live_list.query != next || self.reader != reader {
            if self.live_list.query.is_some() {
                self.leave(out);
            }
            self.reader = reader;
            self.live_list = LiveList::new(next.clone());
            self.page = None;
            self.filtered_ended = None;
            self.page_answered = false;
            self.ended_read = EndedRead::new();
            self.first = true;
            self.ended_count = Map::uncapped();
            self.selection = None;
            self.needs_answered = false;
            self.rows = Map::uncapped();
            if let Some(query) = next {
                out.push(Request::Client(jig_client::Event::Watch {
                    handle: self.live,
                    subject: Watchable::Jig(c::Subject::Tasks { query, window: limits.client.domain.rows }),
                }));
                self.read(None, out);
            }
        }
        if self.live_list.query.is_none() {
            return;
        }
        self.reconcile(client);
    }
    fn read(&mut self, ended: Option<c::Cursor>, out: &mut Queue<Request>) {
        if let Some(query) = &self.live_list.query {
            self.ended_read.start();
            out.push(Request::Client(jig_client::Event::Read {
                handle: self.ended,
                read: Readable::Jig(c::Read::Tasks {
                    query: c::TaskQuery {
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
    pub(super) fn project_needs(&mut self, ended: bool, refused: bool, inbox: Option<&c::Inbox>) {
        self.needs_answered = ended || refused || inbox.is_some();
        let Some(inbox) = inbox else {
            self.selection = None;
            return;
        };
        let Some(selection) = &inbox.selection else {
            self.selection = None;
            return;
        };
        if inbox.needs.is_empty() {
            self.selection = None;
            return;
        }
        // The watch supplies selection for both needs and updates. Only need cursors count here.
        let mut cursors = Set::with_capacity(inbox.needs.len());
        for row in &inbox.needs {
            cursors.insert(row.cursor).expect("one cursor per need row");
        }
        let mut needs = List::with_capacity(selection.len());
        for row in selection {
            if cursors.contains(&row.cursor) {
                needs.push(row.clone()).expect("at most one copy per selection row");
            }
        }
        self.selection = Some(needs);
    }
    pub(crate) fn older(&mut self, out: &mut Queue<Request>) {
        if !self.ended_read.reading()
            && let Some(page) = &self.page
            && let c::EndedGroup::Rows { after: Some(after), .. } = &page.ended
        {
            let after = after.clone();
            self.first = false;
            self.read(Some(after), out);
        }
    }
    pub(crate) fn told(&mut self, told: Told, client: &Client, out: &mut Queue<Request>) -> bool {
        match told {
            Told::Changed { handle } if handle == self.live => {
                self.live_list.changed(client, self.live, out);
                if self.first && self.ended_read.changed(client, self.live) {
                    self.read(None, out);
                }
                true
            }
            Told::Page { handle, page } if handle == self.ended => {
                self.page_answered = true;
                let mut mark = None;
                if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page {
                    if self.first {
                        mark = Some(page.ended_mark);
                    }
                    if self.first {
                        self.ended_count = Map::uncapped();
                    }
                    if let c::EndedGroup::Rows { rows, .. } = &page.ended {
                        for row in rows {
                            self.ended_count.insert(row.chip.task, ()).expect("ended goal numbers fit");
                        }
                    }
                    self.page = Some(*page);
                    self.live_list.ended_rows_changed();
                }
                if self.ended_read.answered(mark) {
                    self.read(None, out);
                }
                true
            }
            Told::Ended { handle, .. } if handle == self.ended => {
                self.page_answered = true;
                self.ended_read.answered(None);
                true
            }
            Told::Ended { handle, .. } if handle == self.live => {
                self.live_list.end(out);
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
    fn reconcile(&mut self, client: &Client) {
        if !self.live_list.take_reprojection() {
            return;
        }
        let mut rows = Map::uncapped();
        let mut previous = core::mem::replace(&mut self.rows, Map::uncapped());
        let live = self.live_list.lines(client, self.live);
        self.filtered_ended = without_live(self.raw_ended(), live);
        for lines in [live, self.ended()] {
            for line in lines {
                let Some(part) = parts::goal(line) else {
                    if let Some(row) = previous.remove(&line.chip.task) {
                        rows.insert(line.chip.task, row).expect("held goal rows fit");
                    }
                    continue;
                };

                let milestone = part.milestone;
                let reds_owed = part.reds_owed();
                let report = match part.report {
                    Some(report) => Some(report::Report {
                        headline: report.headline,
                        at: Some(Wall::from_nanos(report.at)),
                        paragraphs: List::with_capacity(0),
                        left: None,
                        risk: None,
                        decided: List::with_capacity(0),
                    }),
                    None => None,
                };
                rows.insert(
                    line.chip.task,
                    Row {
                        milestone,
                        report,
                        attention: part.attention,
                        closing: part.closing,
                        reds_owed,
                        live_tasks: part.live_tasks,
                    },
                )
                .expect("live and ended goal rows fit");
            }
        }
        self.rows = rows;
    }
    /// Both goal lists have answered, including refused or failed answers (client/pages/work.md, 1).
    #[must_use]
    pub fn known(&self, client: &Client) -> bool {
        self.live_list.query.is_none()
            || (self.page_answered && (self.live_list.answered() || self.too_large(client).is_some()))
    }
    pub(super) fn usable(&self, client: &Client) -> bool {
        self.live_list.query.is_none() || (self.live(client).is_some() && self.ended_read.usable(client, self.live))
    }
    /// The project's needs watch has delivered or been refused.
    #[must_use]
    pub const fn needs_known(&self) -> bool {
        self.needs_answered
    }
    /// Goals' rows and counts wait for their state and milestone placement facts.
    #[must_use]
    pub fn shown(&self, client: &Client, milestones: &super::milestones::Milestones) -> bool {
        self.known(client) && self.needs_known() && milestones.known(client)
    }
    pub(super) fn has_rows(&self, client: &Client) -> Option<bool> {
        // The rail only needs existence; a nonempty head proves it even before the walk.
        if !self.ended_count.is_empty() {
            return Some(true);
        }
        if let Some(document) = client.document(self.live)
            && let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
        {
            return Some(!tasks.rows.is_empty());
        }
        if self.page_answered { Some(false) } else { None }
    }
    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.live)?.too_large
    }
    #[must_use]
    pub(super) fn live_tasks(&self, task: u64) -> Option<u32> {
        self.rows.get(&task)?.live_tasks
    }
    #[must_use]
    pub fn live(&self, client: &Client) -> Option<&List<c::TaskLine>> {
        self.live_list.rows(client, self.live)
    }
    #[must_use]
    pub fn ended(&self) -> &[c::TaskLine] {
        match &self.filtered_ended {
            Some(rows) => rows.as_slice(),
            None => self.raw_ended(),
        }
    }
    fn raw_ended(&self) -> &[c::TaskLine] {
        match &self.page {
            Some(page) => match &page.ended {
                c::EndedGroup::Rows { rows, .. } => rows.as_slice(),
                c::EndedGroup::None => &[],
            },
            None => &[],
        }
    }
    #[must_use]
    pub fn more(&self) -> bool {
        match &self.page {
            Some(page) => match &page.ended {
                c::EndedGroup::Rows { after, .. } => after.is_some(),
                c::EndedGroup::None => false,
            },
            None => false,
        }
    }
    #[must_use]
    pub fn count(&self, client: &Client) -> u32 {
        let mut count = self.ended_count.len();
        if let Some(live) = self.live(client) {
            for row in live {
                if self.ended_count.get(&row.chip.task).is_none() {
                    count = count.checked_add(1).expect("goal count fits");
                }
            }
        }
        count
    }
    #[must_use]
    pub fn unread(&self) -> bool {
        self.more()
    }
    #[must_use]
    pub fn report(&self, task: u64) -> Option<&report::Report> {
        self.rows.get(&task)?.report.as_ref()
    }
    pub(super) fn attention(&self, task: u64) -> Option<&temper_client_protocol_wire::v1::Attention> {
        self.rows.get(&task)?.attention.as_ref()
    }
    pub(super) fn closing(&self, task: u64) -> Option<&temper_client_protocol_wire::v1::GoalClosing> {
        Some(&self.rows.get(&task)?.closing)
    }
    pub(super) fn reds_owed(&self, task: u64) -> u32 {
        if let Some(row) = self.rows.get(&task) { row.reds_owed } else { 0 }
    }
    /// None means no part has decoded; Some(None) is a decoded absence.
    #[must_use]
    pub fn membership(&self, task: u64) -> Option<Option<u64>> {
        Some(self.rows.get(&task)?.milestone)
    }
    /// The first selection goal is the need's own task; the rest are its ancestors (client/pages/work.md, 1).
    #[must_use]
    pub fn needs_own(&self, task: u64) -> bool {
        if let Some(selection) = &self.selection {
            for row in selection {
                if row.goals.as_slice().first() == Some(&task) {
                    return true;
                }
            }
        }
        false
    }
    #[must_use]
    pub fn needs_person(&self, task: u64) -> bool {
        if let Some(selection) = &self.selection {
            for row in selection {
                if row.goals.as_slice().contains(&task) {
                    return true;
                }
            }
        }
        false
    }
}
fn handle(number: u64) -> Handle {
    Handle { asker: Owner::Pages.asker(), number }
}

pub(super) fn query_parts() -> List<c::PartAsk> {
    let mut parts = List::with_capacity(1);
    parts.push(parts::asks(temper_client_protocol_wire::GOAL_PART)).expect("one goal part");
    parts
}

/// The project's goal template supplies the label (temper/docs/design/client/pages/README.md).
#[must_use]
pub fn query(me: &c::Me, project: u32) -> Option<c::TaskQuery> {
    Some(c::TaskQuery {
        parts: query_parts(),
        project: Some(project),
        label: Some(jig_client::shapes::template(me, project, jig_client::shapes::GOAL)?.label),
        tracked: Some(true),
        work_roots: false,
        order: c::QueryOrder::Priority,
        requester: None,
        root: None,
        parent: None,
        phase: None,
        executor: None,
    })
}
/// A chip's listed wait (temper/docs/design/client/pages/work.md, 1, Goals).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    pub first: u64,
    pub second: Option<u64>,
    pub count: u32,
    pub more: bool,
}

pub use temper_client_protocol_wire::goals::id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Needs { funds: bool },
    Paused,
    Waits(Wait),
    WaitsForRoom,
    Planning,
    Running,
    Landed,
    Closed,
    Failed,
}
/// First match wins (temper/docs/design/client/pages/work.md, 1, Goals).
#[must_use]
pub fn state(chip: &c::Chip, needs: bool, report: bool, delegates_total: u32) -> State {
    match &chip.details.phase {
        c::ChipPhase::Ended => {
            return match &chip.details.details.ending {
                Some(c::ChipEnding::Done(_)) => State::Landed,
                Some(c::ChipEnding::Cancelled { .. }) => State::Closed,
                Some(c::ChipEnding::Failed(_)) | None => State::Failed,
            };
        }
        c::ChipPhase::Held { reason: c::HoldCategory::Exceeded(_), .. } if needs => {
            return State::Needs { funds: true };
        }
        c::ChipPhase::Waiting { .. }
        | c::ChipPhase::Active(_)
        | c::ChipPhase::Person { .. }
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Held { .. }
            if needs =>
        {
            return State::Needs { funds: false };
        }
        c::ChipPhase::Held { .. } => {
            if let Some(hold) = &chip.details.details.hold
                && let Some(placed) = &hold.placed
                && placed.mode == c::HoldMode::Stop
                && placed.scope == (c::HoldScope::Subtree { task: chip.task })
                && !placed.lifted
            {
                return State::Paused;
            }
        }
        c::ChipPhase::Waiting { dependencies, more, holds } => {
            if !dependencies.is_empty() || *more {
                return State::Waits(Wait {
                    first: dependencies.as_slice().first().copied().unwrap_or_default(),
                    second: dependencies.get(1).copied(),
                    count: dependencies.len(),
                    more: *more,
                });
            }
            if *holds {
                return State::WaitsForRoom;
            }
        }
        c::ChipPhase::Active(_) | c::ChipPhase::Person { .. } | c::ChipPhase::Closing(_) => {}
    }
    if !report && delegates_total == 0 { State::Planning } else { State::Running }
}
/// The address's filter selects a goal's state (temper/docs/design/client/pages/README.md).
#[must_use]
pub fn shown(filter: GoalsFilter, state: State) -> bool {
    match filter {
        GoalsFilter::All => true,
        GoalsFilter::Needs => match state {
            State::Needs { .. } => true,
            State::Paused
            | State::Waits(_)
            | State::WaitsForRoom
            | State::Planning
            | State::Running
            | State::Landed
            | State::Closed
            | State::Failed => false,
        },
        GoalsFilter::Live => match state {
            State::Paused | State::Waits(_) | State::WaitsForRoom | State::Planning | State::Running => true,
            State::Needs { .. } | State::Landed | State::Closed | State::Failed => false,
        },
        GoalsFilter::Ended => match state {
            State::Landed | State::Closed | State::Failed => true,
            State::Needs { .. }
            | State::Paused
            | State::Waits(_)
            | State::WaitsForRoom
            | State::Planning
            | State::Running => false,
        },
    }
}
