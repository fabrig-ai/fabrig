//! The live project census (temper/docs/design/client/pages/tasks.md, 1 and 2).
use super::Request;
use crate::{Limits, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Link, Readable, Readout, State, Told, Watchable, contract as c};
pub use jig_domain_contract::summary::Phase;
use jig_domain_contract::{
    ops::Active,
    summary::{Stage, classify},
};
use skein_lib::{Duration, Env, List, Map, Queue, Time, Wall};

mod references;
pub use references::{Piece, dependency, question_number};

const PACE: Duration = Duration::from_secs(2);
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

/// Kind name as counted by the summary. Jobs always have the single kind `job`.
#[must_use]
pub fn kind<'a>(chip: &'a c::Chip, me: Option<&'a c::Me>) -> Option<&'a [u8]> {
    match &chip.executor {
        c::ChipExecutor::Job { .. } => Some(b"job"),
        c::ChipExecutor::Agent { charter, scope } => {
            if let Some(scope) = scope {
                return Some(scope);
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
    filter: Option<Box<[u8]>>,
    stuck_focus: Option<u64>,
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
    traversal: Option<Traversal>,
    due: Option<Time>,
    next_start: Time,
    unavailable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    more: bool,
    digest: [u8; 32],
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
                let facts = references::Related { chip: row.chip, label: row.label, requester: row.requester };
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

#[derive(Debug)]
struct Received {
    row: c::TaskLine,
    clock: RowClock,
}

#[derive(Debug)]
struct Traversal {
    handle: Handle,
    phase: c::PhaseClass,
    cursor: Option<c::Cursor>,
    rows: Map<u64, Received>,
}

impl Tasks {
    pub(super) fn new(project: u32) -> Self {
        Self {
            project,
            filter: None,
            stuck_focus: None,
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
            traversal: None,
            due: None,
            next_start: Time::ZERO,
            unavailable: false,
        }
    }

    pub(super) const fn project(&self) -> u32 {
        self.project
    }

    pub(super) fn set_filter(&mut self, kind: Option<Box<[u8]>>) {
        self.filter = kind;
        self.stuck_focus = None;
    }

    pub(super) fn show_stuck(&mut self, me: Option<&c::Me>, count: u64) {
        if let Some(filter) = self.filter() {
            let mut shown = false;
            if let Some(rows) = self.rows() {
                for row in rows {
                    if phase(&row.chip) == Some(Phase::Stuck) && kind(&row.chip, me) == Some(filter) {
                        shown = true;
                        break;
                    }
                }
            }
            if !shown {
                self.filter = None;
            }
        }
        self.stuck_focus = Some(count);
    }

    #[must_use]
    pub const fn stuck_focus(&self) -> Option<u64> {
        self.stuck_focus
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

    /// Worker rows in task number order, before applying the kind filter.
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
    pub fn filter(&self) -> Option<&[u8]> {
        self.filter.as_deref()
    }

    #[must_use]
    pub const fn rows_state(&self) -> RowsState {
        if self.unavailable {
            RowsState::Unavailable
        } else if self.traversal.is_some() || self.due.is_some() {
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
        let census = self.census.as_ref()?;
        Some(self.references.task(census, task)?.chip())
    }

    /// The authorized words of this row's question, when supplied.
    #[must_use]
    pub fn question(&self, task: u64, message: u64) -> Option<&c::DocumentText> {
        self.references.question(task, message)
    }

    /// The closest piece of work in the row's requester chain, excluding the row itself.
    #[must_use]
    pub fn in_piece(&self, task: u64) -> Option<(Piece, &c::Chip)> {
        self.references.in_piece(self.census.as_ref()?, task)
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
                c::Subject::Tasks { query: query(self.project, None), window: env.limits.client.domain.rows },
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
        *self = Self::new(self.project);
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        if let Some(handle) = self.summary_watch.take() {
            unwatch(handle, out);
        }
        if let Some(handle) = self.list_watch.take() {
            unwatch(handle, out);
        }
        self.cancel_traversal(out);
        self.references.leave(out);
    }

    fn cancel_traversal(&mut self, out: &mut Queue<Request>) {
        if let Some(traversal) = self.traversal.take() {
            unwatch(traversal.handle, out);
        }
        self.due = None;
    }

    fn dirty(&mut self) {
        if let Some(window) = &self.window
            && window.more
        {
            self.due = Some(self.next_start);
        }
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        if self.online && self.traversal.is_none() { self.due } else { None }
    }

    pub(super) fn fire(&mut self, now: Time, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(at) = self.next_deadline()
            && at <= now
        {
            self.due = None;
            self.next_start = now.saturating_add(PACE);
            self.traversal = Some(Traversal {
                handle: read_tasks(self.project, c::PhaseClass::Working, None, next, out),
                phase: c::PhaseClass::Working,
                cursor: None,
                rows: Map::uncapped(),
            });
        }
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
        let clock = RowClock { wall: env.wall, now: env.now };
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
                        self.cancel_traversal(out);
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
                self.cancel_traversal(out);
                self.references.leave(out);
                self.window = None;
                self.census = None;
                self.age_due = None;
                self.unavailable = true;
            }
            Told::Page { handle, page } => {
                if let Some(read) = &self.traversal
                    && read.handle == *handle
                {
                    self.accept_page(page, clock, next, out);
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
        let seen = Window { more: window.more, digest: skein_lib::state_digest(&window.rows) };
        if self.window == Some(seen) {
            return;
        }
        self.window = Some(seen);
        self.unavailable = false;
        if !window.more {
            self.cancel_traversal(out);
        }
        let complete = match &self.census {
            Some(census) => census.complete,
            None => false,
        };
        if !window.more || !complete {
            let mut rows = Map::uncapped();
            collect(&mut rows, self.project, &window.rows, clock);
            self.census = Some(Census::new(rows, !window.more));
            self.schedule_ages();
            self.refresh_references(next, out);
        }
        self.dirty();
    }

    fn accept_page(&mut self, page: &Readout, clock: RowClock, next: &mut u64, out: &mut Queue<Request>) {
        let mut read = self.traversal.take().expect("only the traversal's handle reaches its page");
        let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page else {
            self.unavailable = true;
            if let Readout::Jig(c::ReadResult::None(why)) = page
                && retry(*why, read.cursor.is_some())
            {
                self.dirty();
            }
            return;
        };
        collect(&mut read.rows, self.project, &page.live, clock);
        let advance = if let Some(after) = &page.live_after {
            // A non-advancing continuation cannot complete the census.
            if read.cursor.as_ref() == Some(after) {
                self.unavailable = true;
                self.dirty();
                return;
            }
            Some((read.phase, Some(after.clone())))
        } else {
            match next_phase(read.phase) {
                Some(phase) => Some((phase, None)),
                None => None,
            }
        };
        if let Some((phase, after)) = advance {
            read.handle = read_tasks(self.project, phase, after.clone(), next, out);
            read.phase = phase;
            read.cursor = after;
            self.traversal = Some(read);
        } else {
            self.census = Some(Census::new(read.rows, true));
            self.schedule_ages();
            self.unavailable = false;
            self.refresh_references(next, out);
        }
    }

    fn refresh_references(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(census) = &self.census
            && census.complete
        {
            self.references.refresh(census, self.online, next, out);
        }
    }
}

fn retry(why: c::ReadNone, continuing: bool) -> bool {
    match why {
        c::ReadNone::Unknown | c::ReadNone::Malformed => continuing,
        c::ReadNone::Busy | c::ReadNone::Unreachable => true,
        c::ReadNone::TooLarge { .. }
        | c::ReadNone::TooLinked { .. }
        | c::ReadNone::Gone
        | c::ReadNone::Refused
        | c::ReadNone::SignedOut => false,
    }
}

fn collect(rows: &mut Map<u64, Received>, project: u32, lines: &List<c::TaskLine>, clock: RowClock) {
    for row in lines {
        if row.project == project {
            drop(rows.insert(row.chip.task, Received { row: row.clone(), clock }).expect("census rows fit"));
        }
    }
}

// Jig has no union of live phase keys. Explicit phases on reads skip the ended
// index; the unfiltered watch can still supply all phases in one delivery.
const fn next_phase(phase: c::PhaseClass) -> Option<c::PhaseClass> {
    match phase {
        c::PhaseClass::Working => Some(c::PhaseClass::Waiting),
        c::PhaseClass::Waiting => Some(c::PhaseClass::Held),
        c::PhaseClass::Held => Some(c::PhaseClass::Closing),
        c::PhaseClass::Closing | c::PhaseClass::Ended => None,
    }
}

fn query(project: u32, phase: Option<c::PhaseClass>) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(project),
        phase,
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

pub(super) fn handle(next: &mut u64) -> Handle {
    let handle = Handle { asker: Owner::Pages.asker(), number: *next };
    *next = next.checked_add(1).expect("page handles fit");
    handle
}

fn watch(subject: c::Subject, next: &mut u64, out: &mut Queue<Request>) -> Handle {
    let handle = handle(next);
    out.push(Request::Client(jig_client::Event::Watch { handle, subject: Watchable::Jig(subject) }));
    handle
}

fn read_tasks(
    project: u32,
    phase: c::PhaseClass,
    live: Option<c::Cursor>,
    next: &mut u64,
    out: &mut Queue<Request>,
) -> Handle {
    read(c::Read::Tasks { query: query(project, Some(phase)), live, ended: None }, next, out)
}

fn read(read: c::Read, next: &mut u64, out: &mut Queue<Request>) -> Handle {
    let handle = handle(next);
    out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(read) }));
    handle
}

fn unwatch(handle: Handle, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
}
