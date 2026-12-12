//! The live project census (temper/docs/design/client/pages/tasks.md, 1 and 2).
use super::{
    Request, handle,
    live_tasks::{LiveRead, Progress, Received, Window, collect},
    read, unwatch,
};
use crate::{Address, Limits, address::TasksView};
use jig_client::{Client, Handle, Latest, Link, State, Told, Watchable, contract as c};
pub use jig_domain_contract::summary::Phase;
use jig_domain_contract::{
    ops::Active,
    summary::{Stage, classify},
};
use skein_lib::{Duration, Env, List, Map, Queue, Time, Wall};

mod references;
pub(super) use references::question_page;
pub use references::{Piece, dependency, question_number};

const MINUTE: Duration = Duration::from_secs(60);

/// The exact chip, not a row's counts for its subtree, supplies the census stage.
#[must_use]
pub const fn phase(chip: &c::Chip) -> Option<Phase> {
    match chip.executor {
        c::ChipExecutor::Agent { .. } | c::ChipExecutor::Job { .. } => {}
        c::ChipExecutor::Procedure { .. } | c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => {
            return None;
        }
    }
    task_phase(chip)
}

/// Phase of a task detail, including tasks without their own run.
#[must_use]
pub const fn task_phase(chip: &c::Chip) -> Option<Phase> {
    classify(match chip.details.phase {
        c::ChipPhase::Active(run) => Stage::Active(match run {
            c::RunStage::Idle => Active::Idle,
            c::RunStage::Due => Active::Due,
            c::RunStage::Preparing => Active::Preparing,
            c::RunStage::Claimed { attempt } => Active::Claimed { attempt },
            c::RunStage::Running { attempt } => Active::Running { attempt },
            c::RunStage::BackingOff { until } => Active::BackingOff { until },
        }),
        c::ChipPhase::Waiting { .. } => Stage::Waiting,
        c::ChipPhase::Closing(_) => Stage::Closing,
        c::ChipPhase::Held { reason, .. } => Stage::Held { placed: matches_placed(reason) },
        c::ChipPhase::Person { .. } | c::ChipPhase::Ended => Stage::Absent,
    })
}

const fn matches_placed(reason: c::HoldCategory) -> bool {
    match reason {
        c::HoldCategory::Placed { .. } => true,
        c::HoldCategory::Exceeded(_)
        | c::HoldCategory::Failures { .. }
        | c::HoldCategory::Stalled
        | c::HoldCategory::Dependency { .. }
        | c::HoldCategory::Stopped
        | c::HoldCategory::Drift
        | c::HoldCategory::Effects
        | c::HoldCategory::EffectFailed
        | c::HoldCategory::Uncertain { .. }
        | c::HoldCategory::Budget
        | c::HoldCategory::Deadline
        | c::HoldCategory::HoldsWaited
        | c::HoldCategory::Circle
        | c::HoldCategory::Waited
        | c::HoldCategory::ResourceUnavailable
        | c::HoldCategory::ResourceAccess
        | c::HoldCategory::PoolLost { .. }
        | c::HoldCategory::Procedure => false,
    }
}

/// A live agent's supplied kind, else its binding name. Jobs have the single kind `job`.
#[must_use]
pub fn kind<'a>(chip: &'a c::Chip, me: Option<&'a c::Me>) -> Option<&'a [u8]> {
    match &chip.executor {
        c::ChipExecutor::Job { .. } => Some(b"job"),
        c::ChipExecutor::Agent { charter, scope, kind } => {
            if let Some(name) = kind.as_deref().or(scope.as_deref()) {
                return Some(name);
            }
            if let Some(me) = me {
                for name in &me.charters {
                    if name.number == *charter {
                        return Some(&name.name);
                    }
                }
            }
            Some(b"agent")
        }
        c::ChipExecutor::Procedure { .. } | c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => None,
    }
}

/// A wall/monotonic pair sampled at a row's receipt. Views can project any of
/// that row's owner clocks without following subsequent local wall adjustments.
#[derive(Clone, Copy, Debug)]
pub struct RowClock {
    wall: Wall,
    now: Time,
}

impl RowClock {
    pub(super) const fn new(wall: Wall, now: Time) -> Self {
        Self { wall, now }
    }

    #[must_use]
    pub const fn wall_at(self, now: Time) -> Wall {
        Wall::from_nanos(self.wall.as_nanos().saturating_add(now.saturating_since(self.now).as_nanos()))
    }

    #[must_use]
    pub const fn age(self, since: Wall, now: Time) -> Duration {
        Duration::from_nanos(self.wall_at(now).as_nanos().saturating_sub(since.as_nanos()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsState {
    Pending,
    /// A cut window (or the previous traversal) while a complete replacement is due.
    CatchingUp,
    Current,
    /// No new usable answer. Previously authorized rows may still be available.
    Unavailable,
}

#[derive(Debug)]
pub struct Tasks {
    project: u32,
    work: Option<u64>,
    now: Time,
    age_due: Option<Time>,
    reader: Option<u64>,
    online: bool,
    summary_watch: Option<Handle>,
    list_watch: Option<Handle>,
    summary: Option<c::ProjectSummary>,
    summary_unavailable: bool,
    window: Option<Window>,
    census: Option<Census>,
    references: references::References,
    live: LiveRead,
    unavailable: bool,
}

#[derive(Debug)]
struct Census {
    rows: List<c::TaskLine>,
    index: Map<u64, (u32, RowClock)>,
    other: Map<u64, references::Related>,
    complete: bool,
}

impl Census {
    fn new(rows: Map<u64, Received>, complete: bool) -> Self {
        let mut rows = rows;
        let mut census = Self { rows: List::uncapped(), index: Map::uncapped(), other: Map::uncapped(), complete };
        while let Some((&number, _)) = rows.first() {
            let Received { row, clock } = rows.remove(&number).expect("first row is present");
            if phase(&row.chip).is_some() && row.ended_at.is_none() {
                let offset = census.rows.len();
                census.rows.push(row).expect("census rows fit");
                let _: Option<(u32, RowClock)> = census.index.insert(number, (offset, clock)).expect("row indexes fit");
            } else {
                let facts = references::Related::from_line(row);
                drop(census.other.insert(number, facts).expect("live references fit"));
            }
        }
        census
    }

    fn row(&self, number: u64) -> Option<&c::TaskLine> {
        let (offset, _) = self.index.get(&number)?;
        self.rows.get(*offset)
    }
}

impl Tasks {
    pub(super) fn new(project: u32) -> Self {
        Self {
            project,
            work: None,
            now: Time::ZERO,
            age_due: None,
            reader: None,
            online: false,
            summary_watch: None,
            list_watch: None,
            summary: None,
            summary_unavailable: false,
            window: None,
            census: None,
            references: references::References::new(),
            live: LiveRead::new(),
            unavailable: false,
        }
    }

    pub(super) fn for_work(project: u32, task: u64) -> Self {
        let mut reader = Self::new(project);
        reader.work = Some(task);
        reader
    }

    /// Only the selected task's descendants, and its nearest live conversation among its requesters.
    #[must_use]
    pub fn in_work(&self, row: &c::TaskLine) -> bool {
        let Some(work) = self.work else { return false };
        self.references.in_work(self.census.as_ref(), work, row)
    }

    /// Work context stops at the opened piece, not an ancestor above it.
    #[must_use]
    pub fn below_work(&self, row: &c::TaskLine) -> Option<&c::Chip> {
        let work = self.work?;
        self.references.below_work(self.census.as_ref(), work, row)
    }

    pub(super) const fn project(&self) -> u32 {
        self.project
    }

    #[must_use]
    pub const fn now(&self) -> Time {
        self.now
    }

    pub(super) const fn next_age(&self) -> Option<Time> {
        self.age_due
    }

    pub(super) fn advance_ages(&mut self, now: Time) -> bool {
        self.now = now;
        if let Some(at) = self.age_due
            && at <= now
        {
            self.age_due = None;
            self.schedule_ages();
            return true;
        }
        false
    }

    fn schedule_ages(&mut self) {
        if let Some(rows) = self.rows()
            && !rows.is_empty()
        {
            if self.age_due.is_none() {
                let next = self.now.saturating_add(MINUTE);
                self.age_due = (next > self.now).then_some(next);
            }
        } else {
            self.age_due = None;
        }
    }

    /// Worker rows in task number order, before applying the addressed picks.
    #[must_use]
    pub fn rows(&self) -> Option<&[c::TaskLine]> {
        Some(self.census.as_ref()?.rows.as_slice())
    }

    /// Counts by kind are only whole when the held rows are complete.
    #[must_use]
    pub const fn complete(&self) -> bool {
        match &self.census {
            Some(census) => census.complete,
            None => false,
        }
    }

    #[must_use]
    pub const fn summary(&self) -> Option<&c::ProjectSummary> {
        self.summary.as_ref()
    }

    #[must_use]
    pub const fn summary_unavailable(&self) -> bool {
        self.summary_unavailable
    }

    #[must_use]
    pub const fn rows_state(&self) -> RowsState {
        if self.unavailable {
            RowsState::Unavailable
        } else if self.live.pending() {
            RowsState::CatchingUp
        } else {
            match &self.census {
                Some(census) if census.complete => RowsState::Current,
                Some(_) => RowsState::CatchingUp,
                None => RowsState::Pending,
            }
        }
    }

    #[must_use]
    pub fn row_clock(&self, task: u64) -> Option<RowClock> {
        let (_, clock) = self.census.as_ref()?.index.get(&task)?;
        Some(*clock)
    }

    /// A readable task referenced by the census, live when present in the list.
    #[must_use]
    pub fn related_task(&self, task: u64) -> Option<&c::Chip> {
        Some(self.references.task(self.census.as_ref(), task)?.chip())
    }

    /// The authorized words of this row's question, when supplied.
    #[must_use]
    pub fn question(&self, task: u64, message: u64) -> Option<&c::DocumentText> {
        self.references.question(task, message)
    }

    /// The closest piece of work in the row or selected document's requester chain, excluding the task itself.
    #[must_use]
    pub fn in_piece(&self, task: u64) -> Option<&c::Chip> {
        self.references.in_piece(self.census.as_ref(), task)
    }

    /// The job's nearest requester goal, or its nearest other piece of work.
    #[must_use]
    pub fn job_piece(&self, task: u64) -> Option<(Piece, &c::Chip)> {
        self.references.job_piece(self.census.as_ref(), task)
    }

    pub(super) fn select(&mut self, task: Option<&c::Task>, next: &mut u64, out: &mut Queue<Request>) {
        if self.references.select(task) {
            self.refresh_references(next, out);
        }
    }

    pub(super) fn configure(&mut self, env: &Env<Limits>, client: &Client, next: &mut u64, out: &mut Queue<Request>) {
        self.now = env.now;
        let reconnected = !self.online;
        self.online = client.link().state == Link::Live;
        if !self.online {
            return;
        }
        let Some(me) = super::accounts::current_me(client) else { return };
        if self.reader != Some(me.party.number) {
            if self.reader.is_some() {
                self.reset(out);
                self.online = true;
            }
            self.reader = Some(me.party.number);
            self.summary_watch = Some(watch(c::Subject::Summary { project: self.project }, next, out));
            self.list_watch = Some(watch(
                c::Subject::Tasks { query: query(self.project), window: env.limits.client.domain.rows },
                next,
                out,
            ));
        }
        if self.references.labels(self.project, me) || reconnected {
            self.refresh_references(next, out);
        }
        self.fire(env.now, next, out);
    }

    pub(super) fn reset(&mut self, out: &mut Queue<Request>) {
        self.leave(out);
        let work = self.work;
        *self = Self::new(self.project);
        self.work = work;
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        if let Some(handle) = self.summary_watch.take() {
            unwatch(handle, out);
        }
        if let Some(handle) = self.list_watch.take() {
            unwatch(handle, out);
        }
        self.live.cancel(out);
        self.references.leave(out);
    }

    fn dirty(&mut self) {
        if let Some(window) = &self.window
            && window.more
        {
            self.live.schedule();
        }
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.live.next_deadline(self.online)
    }

    pub(super) fn fire(&mut self, now: Time, next: &mut u64, out: &mut Queue<Request>) {
        self.live.fire(now, self.online, &query(self.project), next, out);
    }

    pub(super) fn told(
        &mut self,
        told: &Told,
        env: &Env<Limits>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        self.online = client.link().state == Link::Live;
        self.now = env.now;
        let clock = RowClock::new(env.wall, env.now);
        match told {
            Told::Changed { handle } if Some(*handle) == self.summary_watch => {
                if let Some(document) = client.document(*handle)
                    && document.state == State::Live
                {
                    self.summary_unavailable = document.too_large.is_some();
                    if !self.summary_unavailable
                        && let Some(Latest::Jig(c::Delivery::Summary(summary))) = document.latest
                        && self.summary.as_ref() != Some(summary)
                    {
                        self.summary = Some(summary.clone());
                        self.dirty();
                    }
                }
            }
            Told::Changed { handle } if Some(*handle) == self.list_watch => {
                if let Some(document) = client.document(*handle)
                    && document.state == State::Live
                {
                    if document.too_large.is_some() {
                        self.unavailable = true;
                        self.live.cancel(out);
                        self.window = None;
                    } else if let Some(Latest::Jig(c::Delivery::Tasks(window))) = document.latest {
                        self.accept_window(window, clock, next, out);
                    }
                }
            }
            Told::Ended { handle, .. } if Some(*handle) == self.summary_watch => {
                unwatch(*handle, out);
                self.summary_watch = None;
                self.summary = None;
                self.summary_unavailable = true;
            }
            Told::Ended { handle, .. } if Some(*handle) == self.list_watch => {
                unwatch(*handle, out);
                self.list_watch = None;
                self.live.cancel(out);
                self.window = None;
                self.census = None;
                self.refresh_references(next, out);
                self.age_due = None;
                self.unavailable = true;
            }
            Told::Page { handle, page } => {
                if let Some(progress) = self.live.accept(*handle, page, &query(self.project), clock, next, out) {
                    match progress {
                        Progress::Pending => {}
                        Progress::Whole(rows) => {
                            self.census = Some(Census::new(rows, true));
                            self.schedule_ages();
                            self.unavailable = false;
                            self.refresh_references(next, out);
                        }
                        Progress::Unavailable => self.unavailable = true,
                    }
                } else if self.references.accept(*handle, page, self.project) {
                    self.refresh_references(next, out);
                } else {
                    return false;
                }
            }
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. } => return false,
        }
        // A watch or the last page can make a traversal immediately due.
        self.fire(env.now, next, out);
        true
    }

    fn accept_window(&mut self, window: &c::Tasks, clock: RowClock, next: &mut u64, out: &mut Queue<Request>) {
        let seen = Window::of(window);
        if self.window == Some(seen) {
            return;
        }
        self.window = Some(seen);
        self.unavailable = false;
        if !window.more {
            self.live.cancel(out);
        }
        let complete = match &self.census {
            Some(census) => census.complete,
            None => false,
        };
        if !window.more || !complete {
            let mut rows = Map::uncapped();
            collect(&mut rows, Some(self.project), &window.rows, clock);
            self.census = Some(Census::new(rows, !window.more));
            self.schedule_ages();
            self.refresh_references(next, out);
        }
        self.dirty();
    }

    fn refresh_references(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        self.references.refresh(self.census.as_ref(), self.work, self.online, next, out);
    }
}

#[must_use]
pub fn detail_address(project: u32, task: u64) -> Address {
    Address::Tasks { project, task: Some(task), view: TasksView::all(), raw: false }
}

fn query(project: u32) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(project),
        phase: None,
        work_roots: false,
        order: c::QueryOrder::Number,
        requester: None,
        root: None,
        parent: None,
        label: None,
        executor: None,
        tracked: None,
        parts: List::with_capacity(0),
    }
}

fn watch(subject: c::Subject, next: &mut u64, out: &mut Queue<Request>) -> Handle {
    let handle = handle(next);
    out.push(Request::Client(jig_client::Event::Watch { handle, subject: Watchable::Jig(subject) }));
    handle
}
