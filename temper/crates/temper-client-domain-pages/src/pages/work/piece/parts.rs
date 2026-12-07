//! Direct ordinary parts and the piece's exact owed-red watches (client/pages/piece.md, 3).
use super::super::{self as work, expand};
use super::{Flight, Need, family, read, timeline, watch};
use crate::pages::{self, Request};
use crate::{Address, Limits, address::TasksView, forge};
use jig_client::{Client, Handle, Latest, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Wall, bytes::copy_of};
use temper_client_domain_forge::delegation;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ending {
    Landed,
    Done,
    SetAside,
    Failed,
    Closed,
    /// A retained ending that no longer supplies its outcome.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub state: Ending,
    pub at: Option<Wall>,
    /// Short, validated Jig commit; typed landing history can refine this fact.
    pub commit: Option<[u8; 7]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub shares: work::Progress,
    pub landed: u32,
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "history evidence is projected through end and landing")]
pub struct Part {
    pub line: c::TaskLine,
    pub reds_owed: Option<u32>,
    pub waiting_on_you: bool,
    pub change: Option<w::ChangePart>,
    outcome: Option<timeline::Outcome>,
}
impl Part {
    #[must_use]
    pub fn address(&self) -> Address {
        address(&self.line, self.change.as_ref())
    }
    #[must_use]
    pub fn end(&self) -> Option<End> {
        let end = base_end(&self.line, self.change.as_ref())?;
        Some(timeline_end(end, self.outcome.as_ref()))
    }
    #[must_use]
    pub fn landing(&self) -> Option<&timeline::Landing> {
        self.outcome.as_ref()?.landing()
    }
    fn on_landing_branch(&self) -> bool {
        match self.landing() {
            Some(timeline::Landing { landing_branch: Some(on_branch), .. }) => *on_branch,
            Some(timeline::Landing { landing_branch: None, .. }) | None => true,
        }
    }
    #[must_use]
    pub fn recipe(&self) -> Option<&[u8]> {
        expand::recipe(&self.line, self.change.as_ref())
    }
    #[must_use]
    pub const fn progress(&self) -> work::Progress {
        let c::OrdinaryDelegates { done, running: live, waiting, total } = self.line.ordinary_delegates;
        work::Progress { total, done, live, waiting }
    }
    #[must_use]
    pub fn state(&self) -> Option<work::RowState> {
        work::row_state(&self.line, self.change.as_ref(), self.waiting_on_you)
    }
    pub(super) fn waiting(&self, me: Option<&c::Me>, needs: &[Need], tree: &[c::TreeRow]) -> bool {
        if line_end(&self.line).is_some() {
            return false;
        }
        let task = self.line.chip.task;
        for need in needs {
            if need.task == task || within(need.task, task, tree) {
                return true;
            }
        }
        let Some(me) = me else { return false };
        if let c::WaitsOn::Party { whom, .. } = self.line.waits_on
            && pages::task::reader(whom, self.line.project, me)
        {
            return true;
        }
        if let Some(wait) = &self.line.wait
            && let c::WaitObject::Question { answerer, .. } = wait.object
        {
            return me.party.number == answerer;
        }
        false
    }
}

fn address(line: &c::TaskLine, part: Option<&w::ChangePart>) -> Address {
    // Any row can carry a ChangePart; a change's step is a fact about the task itself.
    let change_step = if let Some(part) = part { part.step.is_some() } else { false };
    match tasks_address(&line.chip, line.project, line.tracked, line.ordinary_delegates.total != 0, change_step) {
        Some(address) => address,
        None => Address::Work { task: line.chip.task },
    }
}

pub(super) fn tasks_address(
    chip: &c::Chip,
    project: u32,
    tracked: Option<u32>,
    has_delegates: bool,
    change_step: bool,
) -> Option<Address> {
    if change_step || tracked.is_some() || has_delegates {
        return None;
    }
    match chip.executor {
        c::ChipExecutor::Procedure { .. } => None,
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Job { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => {
            Some(Address::Tasks { project, task: Some(chip.task), view: TasksView::all(), raw: false })
        }
    }
}

pub(super) fn timeline_end(end: End, evidence: Option<&timeline::Outcome>) -> End {
    if let Ending::Done | Ending::Ended | Ending::Landed = end.state
        && let Some(evidence) = evidence
    {
        return evidence.refine(end);
    }
    end
}

fn base_end(line: &c::TaskLine, change: Option<&w::ChangePart>) -> Option<End> {
    let mut end = line_end(line)?;
    if let Some(change) = change
        && change.goal_branch_landing.is_some()
        && (end.state == Ending::Done || end.state == Ending::Ended)
    {
        end.state = Ending::Landed;
    }
    Some(end)
}

/// The connector reference and the retained result identify an owner; an
/// unclassified older summary gets a keyed check, never an executor-name test.
pub(super) fn forge_history(chip: &c::Chip) -> bool {
    match &chip.details.details.ending {
        Some(c::ChipEnding::Done(c::ResultValue::Change { part, .. })) => return part.connector == wire::FORGE,
        Some(c::ChipEnding::Done(_) | c::ChipEnding::Failed(_) | c::ChipEnding::Cancelled { .. }) | None => {}
    }
    match &chip.details.details.procedure {
        Some(part) => part.connector == wire::FORGE,
        None => true,
    }
}

fn within(mut task: u64, part: u64, tree: &[c::TreeRow]) -> bool {
    // Depth strictly decreases along supplied rows, even in a cut window.
    let mut before = u32::MAX;
    loop {
        let mut parent = None;
        for row in tree {
            if row.chip.task == task && row.depth < before {
                if row.parent == part {
                    return true;
                }
                parent = Some(row.parent);
                before = row.depth;
                break;
            }
        }
        let Some(parent) = parent else { return false };
        task = parent;
    }
}

pub(super) fn progress(parts: &[Part]) -> Progress {
    let mut shares = work::Progress { total: 0, done: 0, live: 0, waiting: 0 };
    let mut landed = 0_u32;
    for part in parts {
        shares.total = shares.total.checked_add(1).expect("ordinary part count fits");
        match part.end() {
            Some(End { state: state @ (Ending::Landed | Ending::Done), .. }) => {
                shares.done = shares.done.checked_add(1).expect("ordinary part count fits");
                if state == Ending::Landed && part.on_landing_branch() {
                    landed = landed.checked_add(1).expect("ordinary part count fits");
                }
            }
            Some(End { state: Ending::SetAside | Ending::Failed | Ending::Closed | Ending::Ended, .. }) => {}
            None => {
                if let Some(state) = part.state() {
                    let share = if state.waits() { &mut shares.waiting } else { &mut shares.live };
                    *share = share.checked_add(1).expect("ordinary part count fits");
                }
            }
        }
    }
    Progress { shares, landed }
}

pub(super) fn task_end(task: &c::Task, retained_at: Option<Wall>) -> Option<End> {
    let chip = &task.chip;
    // Closing and held-while-closing documents can already carry their intended result.
    if chip.details.phase != c::ChipPhase::Ended {
        return None;
    }
    let at = chip.details.details.ended_at.or(retained_at);
    match &task.result {
        Some(c::TaskResult::Document(result)) => {
            let at = result.at.or(at);
            let (state, commit) = match &result.ending {
                c::Ending::Task(ending) => ending_facts(ending, result.value.as_ref()),
                c::Ending::Done => done(result.value.as_ref()),
                c::Ending::Failed { .. } => (Ending::Failed, None),
                c::Ending::Cancelled { .. } | c::Ending::Withdrawn { .. } => (Ending::Closed, None),
                c::Ending::Decided { .. } | c::Ending::Deleted => (Ending::Ended, None),
            };
            Some(End { state, at, commit })
        }
        Some(c::TaskResult::Ending(ending)) => {
            let (state, commit) = ending_facts(ending, None);
            Some(End { state, at, commit })
        }
        None => chip_end(chip, at),
    }
}
pub(super) fn closed_by(chip: &c::Chip) -> Option<u64> {
    if let Some(c::ChipEnding::Cancelled { by: c::Requester::Person(person), .. }) = &chip.details.details.ending {
        Some(*person)
    } else {
        None
    }
}

fn line_end(line: &c::TaskLine) -> Option<End> {
    chip_end(&line.chip, line.ended_at.or(line.chip.details.details.ended_at))
}
fn chip_end(chip: &c::Chip, at: Option<Wall>) -> Option<End> {
    if chip.details.phase != c::ChipPhase::Ended {
        return None;
    }
    let (state, commit) = if let Some(ending) = &chip.details.details.ending {
        ending_facts(ending, None)
    } else {
        let state = match chip.phase {
            c::Phase::Done => Ending::Done,
            c::Phase::Failed => Ending::Failed,
            c::Phase::Cancelled => Ending::Closed,
            c::Phase::Ended => Ending::Ended,
            c::Phase::Due
            | c::Phase::Preparing
            | c::Phase::Claimed
            | c::Phase::Running
            | c::Phase::Idle
            | c::Phase::Waiting
            | c::Phase::Held
            | c::Phase::BackingOff
            | c::Phase::Active
            | c::Phase::Closing => return None,
        };
        (state, None)
    };
    Some(End { state, at, commit })
}
fn ending_facts(ending: &c::ChipEnding, value: Option<&c::ResultValue>) -> (Ending, Option<[u8; 7]>) {
    match ending {
        c::ChipEnding::Done(held) => done(value.or(Some(held))),
        c::ChipEnding::Failed(_) => (Ending::Failed, None),
        c::ChipEnding::Cancelled { .. } => (Ending::Closed, None),
    }
}
fn done(value: Option<&c::ResultValue>) -> (Ending, Option<[u8; 7]>) {
    if let Some(c::ResultValue::Change { kind: 1, words, .. }) = value {
        let commit = match delegation::merge_commit(words.bytes()) {
            Some(commit) => commit.first_chunk().copied(),
            None => None,
        };
        (Ending::Landed, commit)
    } else {
        // Jig's generic report result does not distinguish NoChange from Report.
        (Ending::Done, None)
    }
}

/// The two independently continuable groups each publish only a completed value.
#[derive(Debug)]
struct Group {
    handle: Handle,
    flight: Flight,
    rows: Map<u64, c::TaskLine>,
    across: Map<u64, c::TaskLine>,
    mark: Option<u64>,
    complete: bool,
    whole: bool,
}
impl Group {
    fn new(next: &mut u64) -> Self {
        Self {
            handle: pages::handle(next),
            flight: Flight::Idle,
            rows: Map::uncapped(),
            across: Map::uncapped(),
            mark: None,
            complete: false,
            whole: false,
        }
    }
    fn start(&mut self, query: &c::TaskQuery, ended: bool, out: &mut Queue<Request>) {
        if self.flight.begin() {
            self.page(query, ended, None, out);
        }
    }
    fn page(&self, query: &c::TaskQuery, ended: bool, after: Option<c::Cursor>, out: &mut Queue<Request>) {
        let (live, ended, query) = if ended {
            (None, after, c::TaskQuery { phase: Some(c::PhaseClass::Ended), ..query.clone() })
        } else {
            (after, None, query.clone())
        };
        read(self.handle, c::Read::Tasks { query, live, ended }, out);
    }
    fn answered(&mut self, query: &c::TaskQuery, ended: bool, result: &Readout, out: &mut Queue<Request>) {
        self.whole = false;
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = result {
            let (rows, after, cut, whole) = if ended {
                match &page.ended {
                    c::EndedGroup::Rows { rows, after, cut } => (rows.as_slice(), after, *cut, !cut),
                    c::EndedGroup::None => (&[][..], &None, false, false),
                }
            } else {
                (page.live.as_slice(), &page.live_after, false, true)
            };
            collect(query, &mut self.across, rows);
            if let Some(after) = after {
                self.page(query, ended, Some(after.clone()), out);
                return;
            }
            if cut {
                core::mem::swap(&mut self.across, &mut self.rows);
                for (task, line) in &self.rows {
                    self.across.insert(*task, line.clone()).expect("partial query rows fit");
                }
            }
            self.rows = core::mem::replace(&mut self.across, Map::uncapped());
            self.mark = Some(page.ended_mark);
            self.whole = whole;
        }
        self.across = Map::uncapped();
        self.complete = true;
        if self.flight.finish() {
            self.start(query, ended, out);
        }
    }
}

#[derive(Debug)]
struct Red {
    handle: Handle,
    count: Option<u32>,
}

#[derive(Debug)]
pub(super) struct Parts {
    query: c::TaskQuery,
    watch: Handle,
    head: u64,
    live: Group,
    ended: Group,
    watch_rows: Map<u64, c::TaskLine>,
    live_more: bool,
    received_live: bool,
    watch_mark: u64,
    reds: Map<u64, Red>,
    pub(super) rows: List<Part>,
    pub(super) history: Map<u64, timeline::Subject>,
    pub(super) history_reds: List<timeline::Red>,
}
impl Parts {
    pub(super) fn open(task: &c::Task, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let query = expand::parts_query(task.project, task.chip.task);
        let watch = watch(
            Watchable::Jig(c::Subject::Tasks { query: query.clone(), window: limits.client.domain.rows }),
            next,
            out,
        );
        let mut parts = Self {
            query,
            watch,
            head: task.chip.task,
            live: Group::new(next),
            ended: Group::new(next),
            watch_rows: Map::uncapped(),
            live_more: false,
            received_live: false,
            watch_mark: 0,
            reds: Map::with_capacity(limits.client.domain.handles.min(limits.client.domain.watches)),
            rows: List::uncapped(),
            history: Map::uncapped(),
            history_reds: List::uncapped(),
        };
        parts.ended.start(&parts.query, true, out);
        parts.watch_reds(parts.head, limits, next, out);
        parts
    }
    pub(super) fn project(&self) -> u32 {
        self.query.project.expect("piece queries use the document project")
    }
    pub(super) fn refresh(&mut self, out: &mut Queue<Request>) {
        self.ended.start(&self.query, true, out);
        if self.live_more {
            self.live.start(&self.query, false, out);
        }
    }
    pub(super) fn reds(&self, task: u64) -> Option<u32> {
        self.reds.get(&task)?.count
    }
    pub(super) const fn history_ready(&self) -> bool {
        self.ended.complete && self.received_live && (!self.live_more || self.live.complete)
    }
    /// A head has no part line's lifetime tally. Require a whole answer from
    /// both of the head's existing direct-parts reads before showing its run.
    pub(super) fn no_ordinary_delegates(&self) -> bool {
        if !self.received_live
            || (self.live_more && (!self.live.whole || self.live.flight.active()))
            || !self.ended.whole
            || self.ended.mark.unwrap_or_default() < self.watch_mark
        {
            return false;
        }
        !has_ordinary(&self.watch_rows)
            && (!self.live_more || !has_ordinary(&self.live.rows))
            && !has_ordinary(&self.ended.rows)
    }
    pub(super) fn history_mark(&self, client: &Client, handle: Handle) -> bool {
        if handle == self.watch
            && let Some(document) = client.document(handle)
            && document.too_large.is_none()
            && let Some(Latest::Jig(c::Delivery::Tasks(_))) = document.latest
        {
            return true;
        }
        false
    }
    pub(super) fn apply_history(&mut self, timeline: &timeline::Timeline) {
        for part in self.rows.iter_mut() {
            part.outcome = timeline.outcome(part.line.chip.task).cloned();
        }
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        for handle in [self.watch, self.live.handle, self.ended.handle] {
            pages::unwatch(handle, out);
        }
        for (_, red) in &self.reds {
            pages::unwatch(red.handle, out);
        }
    }
    pub(super) fn told(
        &mut self,
        client: &Client,
        limits: &Limits,
        told: &Told,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        match told {
            Told::Changed { handle } if *handle == self.watch => {
                if let Some(document) = client.document(*handle)
                    && document.too_large.is_none()
                    && let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
                {
                    self.received_live = true;
                    self.watch_rows = Map::uncapped();
                    collect(&self.query, &mut self.watch_rows, tasks.rows.as_slice());
                    self.live_more = tasks.more;
                    if self.live_more {
                        self.live.start(&self.query, false, out);
                    }
                    self.watch_mark = tasks.ended_mark;
                    if !self.ended.flight.active() && self.watch_mark > self.ended.mark.unwrap_or_default() {
                        self.ended.start(&self.query, true, out);
                    }
                }
            }
            Told::Page { handle, page } if *handle == self.live.handle && self.live.flight.active() => {
                self.live.answered(&self.query, false, page, out);
            }
            Told::Page { handle, page } if *handle == self.ended.handle && self.ended.flight.active() => {
                self.ended.answered(&self.query, true, page, out);
                if !self.ended.flight.active()
                    && let Some(mark) = self.ended.mark
                    && mark < self.watch_mark
                    && let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(_))) = page
                {
                    self.ended.start(&self.query, true, out);
                }
            }
            Told::Changed { handle } => return self.red_told(client, *handle, limits),
            Told::Ended { handle, .. } if *handle == self.watch => {
                if !self.received_live {
                    self.received_live = true;
                    self.live_more = true;
                    self.live.start(&self.query, false, out);
                }
            }
            Told::Ended { .. }
            | Told::Page { .. }
            | Told::Text { .. }
            | Told::Link { .. }
            | Told::Answered { .. }
            | Told::Pending { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => return false,
        }
        self.join(limits, next, out);
        true
    }
    fn watch_reds(&mut self, task: u64, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) {
        if self.reds.len() < self.reds.capacity()
            && !self.reds.contains_key(&task)
            && let Some(bounds) = forge::wire_limits(&limits.forge)
            && let Some(subject) = forge::findings::filtered_watching(
                self.project(),
                w::FindingsFilter::Piece(w::FindingsPiece { task }),
                &bounds,
            )
        {
            let handle = watch(subject, next, out);
            self.reds.insert(task, Red { handle, count: None }).expect("one red watch per displayed task");
        }
    }
    fn red_told(&mut self, client: &Client, handle: Handle, limits: &Limits) -> bool {
        let project = self.project();
        for (task, owned) in &self.reds {
            if owned.handle != handle {
                continue;
            }
            let task = *task;
            if let Some(record) = family(client, handle)
                && let Some(document) = forge::findings::document(record, &limits.forge)
                && document.project == project
            {
                let count = Some(document.reds_owed);
                if task == self.head {
                    self.history_reds.clear();
                    for row in &document.rows {
                        if row.kind == w::FindingKind::Red {
                            let cleared = match &row.cleared {
                                Some(clearing) => Some(Wall::from_nanos(clearing.at)),
                                None => None,
                            };
                            self.history_reds
                                .push(timeline::Red {
                                    number: row.number,
                                    at: Wall::from_nanos(row.at),
                                    tests: row.tests,
                                    cleared,
                                })
                                .expect("subset of the filtered findings");
                        }
                    }
                }
                self.reds.get_mut(&task).expect("owned red watch").count = count;
                for row in self.rows.iter_mut() {
                    if row.line.chip.task == task {
                        row.reds_owed = count;
                        break;
                    }
                }
            }
            return true;
        }
        false
    }
    fn join(&mut self, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) {
        let mut joined = Map::uncapped();
        for (task, line) in &self.ended.rows {
            joined.insert(*task, line).expect("ended rows fit");
        }
        if self.live_more {
            for (task, line) in &self.live.rows {
                joined.insert(*task, line).expect("paged live rows fit");
            }
        }
        for (task, line) in &self.watch_rows {
            joined.insert(*task, line).expect("watched live rows fit");
        }
        let mut rows = List::with_capacity(joined.len());
        let mut history = Map::with_capacity(joined.len());
        for (task, line) in &joined {
            if line.closer {
                continue;
            }
            let change = temper_client_domain_forge::parts::change(line);
            let end = base_end(line, change.as_ref());
            let title = timeline::Title {
                title: copy_of(line.chip.title.bytes()),
                address: Some(address(line, change.as_ref())),
            };
            let forge = forge_part(line, change.as_ref());
            history
                .insert(*task, timeline::Subject { title, forge, end, closed_by: closed_by(&line.chip) })
                .expect("ordinary direct subjects fit");
            // Only a person's close stays in Parts; the subject above remains in the timeline.
            if cancelled(&line.chip) && closed_by(&line.chip).is_none() {
                continue;
            }
            rows.push(Part {
                line: (*line).clone(),
                reds_owed: self.reds(*task),
                waiting_on_you: false,
                change,
                outcome: None,
            })
            .expect("one ordinary part per joined row");
        }
        self.rows = rows;
        self.history = history;
        // Release disappearing watches before reserving watches for new parts.
        let mut removed = List::uncapped();
        for (task, red) in &self.reds {
            if *task != self.head && !has_part(&self.rows, *task) {
                pages::unwatch(red.handle, out);
                removed.push(*task).expect("removed red subjects fit");
            }
        }
        for task in &removed {
            self.reds.remove(task);
        }
        for index in 0..self.rows.len() {
            let task = self.rows.get(index).expect("displayed part").line.chip.task;
            self.watch_reds(task, limits, next, out);
        }
    }
}

fn forge_part(line: &c::TaskLine, change: Option<&w::ChangePart>) -> bool {
    if let Some(change) = change
        && change.goal_branch_landing.is_some()
    {
        return true;
    }
    if let Some(c::RowPart::Nothing) = line.parts.get(0) {
        return false;
    }
    forge_history(&line.chip)
}

fn cancelled(chip: &c::Chip) -> bool {
    if let Some(c::ChipEnding::Cancelled { .. }) = &chip.details.details.ending {
        true
    } else {
        chip.phase == c::Phase::Cancelled
    }
}

fn has_ordinary(rows: &Map<u64, c::TaskLine>) -> bool {
    for (_, line) in rows {
        if !line.closer && (line.chip.details.phase != c::ChipPhase::Ended || !cancelled(&line.chip)) {
            return true;
        }
    }
    false
}

fn has_part(rows: &List<Part>, task: u64) -> bool {
    for part in rows {
        if part.line.chip.task == task {
            return true;
        }
    }
    false
}
fn collect(query: &c::TaskQuery, into: &mut Map<u64, c::TaskLine>, rows: &[c::TaskLine]) {
    let Some(parent) = query.parent else { return };
    for line in rows {
        if Some(line.project) == query.project && line.requester == c::Requester::Task(parent) {
            into.insert(line.chip.task, line.clone()).expect("one summary per task number");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixtures as f;
    use temper_fixtures::tool_documents::task_line;

    #[test]
    fn joined_titles_take_the_project_from_the_part_line() {
        const PART: u64 = 105;
        const OTHER_PROJECT: u32 = 2;
        const TITLE_BYTES: u32 = 32;
        let piece = f::chat::task();
        let mut line = task_line(f::chat::task(), TITLE_BYTES);
        line.project = OTHER_PROJECT;
        line.requester = c::Requester::Task(piece.chip.task);
        line.chip.task = PART;
        line.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: None };
        let limits = f::limits();
        let mut next = 0;
        let mut out = Queue::uncapped();
        let mut parts = Parts::open(&piece, &limits, &mut next, &mut out);
        // Jig's project-scoped query cannot deliver this row; test the join's choice of scope directly.
        parts.watch_rows.insert(PART, line).unwrap();
        parts.join(&limits, &mut next, &mut out);
        let expected = Address::Tasks { project: OTHER_PROJECT, task: Some(PART), view: TasksView::all(), raw: false };
        assert_eq!(parts.rows.get(0).expect("joined part").address(), expected);
        assert_eq!(parts.history.get(&PART).expect("joined title").title.address, Some(expected));
    }
}
