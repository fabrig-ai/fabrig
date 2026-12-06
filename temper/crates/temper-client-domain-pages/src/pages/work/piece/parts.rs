//! Direct ordinary parts and the piece's exact owed-red watches (client/pages/piece.md, 3).
use super::{Flight, Need, family, read, watch};
use crate::pages::{self, Request};
use crate::{Address, Limits, forge};
use jig_client::{Client, Handle, Latest, Readout, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Wall};
use temper_client_domain_forge::delegation;
use temper_client_protocol_wire::v1 as w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub done: u32,
    pub running: u32,
    pub waiting: u32,
    pub total: u32,
    pub landed: u32,
}

#[derive(Debug)]
pub struct Part {
    pub line: c::TaskLine,
    pub reds_owed: Option<u32>,
    pub waiting_on_you: bool,
    pub change: Option<w::ChangePart>,
}
impl Part {
    #[must_use]
    pub const fn address(&self) -> Address {
        let task = self.line.chip.task;
        if self.line.tracked.is_some() || self.line.ordinary_delegates.total != 0 {
            Address::Work { task }
        } else {
            Address::Task { task }
        }
    }
    #[must_use]
    pub fn end(&self) -> Option<End> {
        let mut end = line_end(&self.line)?;
        if let Some(change) = &self.change
            && change.goal_branch_landing.is_some()
            && (end.state == Ending::Done || end.state == Ending::Ended)
        {
            end.state = Ending::Landed;
        }
        Some(end)
    }
    #[must_use]
    pub fn recipe(&self) -> Option<&[u8]> {
        if let Some(recipe) = &self.line.recipe {
            return Some(recipe);
        }
        self.change.as_ref()?.recipe.as_deref()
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
    let mut progress = Progress { done: 0, running: 0, waiting: 0, landed: 0, total: 0 };
    for part in parts {
        progress.total = progress.total.checked_add(1).expect("ordinary part count fits");
        match part.end() {
            Some(End { state: state @ (Ending::Landed | Ending::Done | Ending::SetAside), .. }) => {
                progress.done = progress.done.checked_add(1).expect("ordinary part count fits");
                if state == Ending::Landed {
                    progress.landed = progress.landed.checked_add(1).expect("ordinary part count fits");
                }
            }
            Some(End { state: Ending::Failed | Ending::Closed | Ending::Ended, .. }) => {}
            None => match part.line.chip.phase {
                c::Phase::Due | c::Phase::Preparing | c::Phase::Claimed | c::Phase::Running => {
                    progress.running = progress.running.checked_add(1).expect("ordinary part count fits");
                }
                c::Phase::Idle
                | c::Phase::Waiting
                | c::Phase::Held
                | c::Phase::BackingOff
                | c::Phase::Active
                | c::Phase::Closing
                | c::Phase::Ended
                | c::Phase::Done
                | c::Phase::Failed
                | c::Phase::Cancelled => {
                    progress.waiting = progress.waiting.checked_add(1).expect("ordinary part count fits");
                }
            },
        }
    }
    progress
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
}
impl Group {
    fn new(next: &mut u64) -> Self {
        Self {
            handle: pages::handle(next),
            flight: Flight::Idle,
            rows: Map::uncapped(),
            across: Map::uncapped(),
            mark: None,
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
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = result {
            let (rows, after, cut) = if ended {
                match &page.ended {
                    c::EndedGroup::Rows { rows, after, cut } => (rows.as_slice(), after, *cut),
                    c::EndedGroup::None => (&[][..], &None, false),
                }
            } else {
                (page.live.as_slice(), &page.live_after, false)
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
        }
        self.across = Map::uncapped();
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
    watch_mark: u64,
    reds: Map<u64, Red>,
    pub(super) rows: List<Part>,
}
impl Parts {
    pub(super) fn open(task: &c::Task, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let query = super::super::expand::parts_query(task.project, task.chip.task);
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
            watch_mark: 0,
            reds: Map::with_capacity(limits.client.domain.handles.min(limits.client.domain.watches)),
            rows: List::uncapped(),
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
        for (task, line) in &joined {
            if line.closer || line.chip.phase == c::Phase::Cancelled {
                continue;
            }
            if let Some(c::ChipEnding::Cancelled { .. }) = &line.chip.details.details.ending {
                continue;
            }
            rows.push(Part {
                line: (*line).clone(),
                reds_owed: self.reds(*task),
                waiting_on_you: false,
                change: temper_client_domain_forge::parts::change(line),
            })
            .expect("one ordinary part per joined row");
        }
        self.rows = rows;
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
