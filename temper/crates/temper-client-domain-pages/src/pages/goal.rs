//! A goal's reads and pure page facts (temper/docs/design/client/pages/goal.md, 2).
mod specification;
use super::{Request, delegation, goals, report, task};
use crate::{Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Readable, Readout, Told, contract as c};
use skein_lib::{Map, Queue, Time, Wall, bytes};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::v1 as w;

/// A goal's direct delegates, cancelled ones left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub done: u32,
    pub total: u32,
}

/// What a goal's page reads beside its task page's own.
#[derive(Debug)]
#[expect(
    clippy::partial_pub_fields,
    reason = "the view reads the report, line and reds; read bookkeeping belongs to the page"
)]
pub struct Goal {
    pub report: Option<report::Report>,
    pub line: Option<c::TaskLine>,
    part: Option<w::GoalPart>,
    pub draft: (Option<Box<[u8]>>, Option<u64>),
    pub reds: Box<[w::FindingRow]>,
    pub reds_cut: bool,
    findings_handle: Option<Handle>,
    forge_limits: forge::Limits,
    requester: Option<super::inbox::TaskRead>,
    specification: Option<specification::Specification>,
    spec_revision: c::Revision,
    text_bound: u32,
    report_handle: Handle,
    line_handle: Handle,
    project: u32,
    number: u64,
    query: c::TaskQuery,
    activity: Wall,
    changed: Wall,
    report_at: Option<Wall>,
    reporting: Option<Wall>,
    line_at: Option<(Wall, Wall)>,
    searching: Option<(Wall, Wall)>,
    pages: u32,
    ended_group: bool,
}
impl Goal {
    pub(super) fn new(task: &c::Task, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let text_bound = limits.client.domain.long_text;
        let findings_handle =
            if let Some(subject) = forge::findings::goal_watching(task.project, task.chip.task, &limits.forge) {
                let handle = handle(*next);
                *next = next.checked_add(1).expect("goal handles fit");
                out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
                Some(handle)
            } else {
                None
            };
        let report_handle = handle(*next);
        *next = next.checked_add(1).expect("goal handles fit");
        let line_handle = handle(*next);
        *next = next.checked_add(1).expect("goal handles fit");
        let mut goal = Self {
            draft: provenance(task),
            requester: requester(task, next, out),
            specification: specification::Specification::new(task, text_bound, next, out),
            spec_revision: task.spec_revision,
            text_bound,
            report: None,
            line: None,
            part: None,
            reds: Box::default(),
            reds_cut: false,
            findings_handle,
            forge_limits: limits.forge,
            report_handle,
            line_handle,
            project: task.project,
            number: task.chip.task,
            query: own_line_query(task),
            activity: task.last_activity,
            changed: task.changed,
            report_at: None,
            reporting: None,
            line_at: None,
            searching: None,
            pages: 0,
            ended_group: false,
        };
        goal.reconcile(out);
        goal
    }
    pub(super) fn changed(&mut self, task: &c::Task, next: &mut u64, out: &mut Queue<Request>) {
        if self.spec_revision != task.spec_revision {
            if let Some(specification) = self.specification.take() {
                specification.leave(out);
            }
            self.draft = provenance(task);
            self.specification = specification::Specification::new(task, self.text_bound, next, out);
            self.spec_revision = task.spec_revision;
        }
        let number = match task.requester {
            c::Requester::Task(number) => Some(number),
            c::Requester::Person(_) | c::Requester::Deployment { .. } => None,
        };
        let held = match &self.requester {
            Some(read) => Some(read.number),
            None => None,
        };
        if held != number {
            if let Some(read) = self.requester.take() {
                read.leave(out);
            }
            self.requester = requester(task, next, out);
        }
        self.activity = task.last_activity;
        self.changed = task.changed;
        self.query = own_line_query(task);
        self.reconcile(out);
    }
    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let Some(specification) = &mut self.specification {
            specification.fire(now, out);
        }
    }
    pub(super) const fn next_deadline(&self) -> Option<Time> {
        match &self.specification {
            Some(specification) => specification.next_deadline(),
            None => None,
        }
    }
    fn reconcile(&mut self, out: &mut Queue<Request>) {
        if self.reporting.is_none() && self.report_at != Some(self.activity) {
            self.reporting = Some(self.activity);
            read(self.report_handle, report::read(self.project, self.number), out);
        }
        if self.searching.is_none() && self.line_at != Some((self.changed, self.activity)) {
            self.searching = Some((self.changed, self.activity));
            self.pages = 0;
            self.ended_group = false;
            self.line = None;
            self.read_line(None, None, out);
        }
    }
    fn read_line(&mut self, live: Option<c::Cursor>, ended: Option<c::Cursor>, out: &mut Queue<Request>) {
        self.pages = self.pages.checked_add(1).expect("at most eight goal pages");
        read(self.line_handle, c::Read::Tasks { query: self.query.clone(), live, ended }, out);
    }
    pub(super) fn told(&mut self, now: Time, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
        if let Some(requester) = &mut self.requester
            && requester.told(told)
        {
            return true;
        }
        if let Some(specification) = &mut self.specification
            && specification.told(now, client, told, &mut self.draft, out)
        {
            return true;
        }
        match told {
            Told::Changed { handle } if Some(*handle) == self.findings_handle => {
                if let Some(document) = client.document(*handle)
                    && let Some(Latest::Family(record)) = document.latest
                    && let Some(document) = forge::findings::document(record, &self.forge_limits)
                    && document.project == self.project
                {
                    self.reds = forge::findings::uncleared_first(document.rows.as_slice());
                    self.reds_cut = document.cut;
                }
                true
            }
            Told::Page { handle, page } if *handle == self.report_handle => {
                if let Some(at) = self.reporting.take() {
                    self.report_at = Some(at);
                    self.report = match page {
                        Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(page))) => {
                            match report::newest(&page.rows) {
                                Some(note) => Some(report::parse(note)),
                                None => None,
                            }
                        }
                        Readout::Jig(c::ReadResult::Value(_) | c::ReadResult::None(_))
                        | Readout::Family { .. }
                        | Readout::NotServed { .. }
                        | Readout::Limit => None,
                    };
                    self.reconcile(out);
                }
                true
            }
            Told::Page { handle, page } if *handle == self.line_handle => {
                if let Some(at) = self.searching {
                    if at == (self.changed, self.activity)
                        && let Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page))) = page
                    {
                        let ended = match &page.ended {
                            c::EndedGroup::Rows { rows, .. } => rows.as_slice(),
                            c::EndedGroup::None => &[],
                        };
                        for row in page.live.iter().chain(ended) {
                            if row.chip.task == self.number {
                                if let Some(part) = parts::goal(row) {
                                    self.part = Some(part);
                                }
                                self.line = Some(row.clone());
                                break;
                            }
                        }
                        if self.line.is_none() && self.pages < 8 {
                            if !self.ended_group
                                && let Some(after) = &page.live_after
                            {
                                self.read_line(Some(after.clone()), None, out);
                                return true;
                            }
                            if let c::EndedGroup::Rows { after: Some(after), .. } = &page.ended {
                                self.ended_group = true;
                                self.read_line(None, Some(after.clone()), out);
                                return true;
                            }
                        }
                    }
                    self.line_at = self.searching.take();
                    self.reconcile(out);
                }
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
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(specification) = &self.specification {
            specification.leave(out);
        }
        if let Some(requester) = &self.requester {
            requester.leave(out);
        }
        if let Some(handle) = self.findings_handle {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
        for handle in [self.report_handle, self.line_handle] {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
    #[must_use]
    pub fn requester_chat(&self, me: Option<&c::Me>) -> Option<u64> {
        let requester = self.requester.as_ref()?;
        let task = requester.document.as_deref()?;
        let template = jig_client::shapes::template(me?, task.project, jig_client::shapes::CHAT)?;
        if task.label == template.label { Some(requester.number) } else { None }
    }
    /// Whether the last decoded goal part says this goal holds its own branch.
    #[must_use]
    pub fn holds_branch(&self) -> bool {
        match &self.part {
            Some(part) => part.own_branch,
            None => false,
        }
    }
    #[must_use]
    pub fn counts(&self, task: &c::Task, ended: Option<&c::TaskPage>) -> Counts {
        if let Some(line) = &self.line {
            return Counts { done: line.delegates_done, total: line.delegates_total };
        }
        let mut counts = Counts { done: 0, total: task.chip.details.details.live_delegates };
        if let Some(page) = ended
            && let c::EndedGroup::Rows { rows, .. } = &page.ended
        {
            for row in rows {
                match line(&row.chip, false) {
                    Some(Line::Landed | Line::Done) => {
                        counts.done = counts.done.checked_add(1).expect("delegate count fits");
                        counts.total = counts.total.checked_add(1).expect("delegate count fits");
                    }
                    None => {}
                    Some(
                        Line::Running
                        | Line::WaitsOn(_)
                        | Line::WaitsOnTasks(_)
                        | Line::WaitsOnYou
                        | Line::WaitsOnResources
                        | Line::Held
                        | Line::Failed
                        | Line::Waits,
                    ) => counts.total = counts.total.checked_add(1).expect("delegate count fits"),
                }
            }
        }
        counts
    }
    #[must_use]
    pub fn state(&self, task: &c::Task, ended: Option<&c::TaskPage>, needs: bool) -> goals::State {
        goals::state(&task.chip, needs, self.report.is_some(), self.counts(task, ended).total)
    }
}
fn requester(task: &c::Task, next: &mut u64, out: &mut Queue<Request>) -> Option<super::inbox::TaskRead> {
    let c::Requester::Task(number) = task.requester else { return None };
    if let Some(lineage) = temper_client_domain_forge::milestones::lineage(task)
        && lineage.milestone.task == number
        && lineage.goal.task == task.chip.task
    {
        return None;
    }
    Some(super::inbox::TaskRead::new(number, next, out))
}
fn provenance(task: &c::Task) -> (Option<Box<[u8]>>, Option<u64>) {
    if task.spec.specification.words.cut { (None, None) } else { draft_of(task.spec.specification.words.bytes()) }
}
fn handle(number: u64) -> Handle {
    Handle { asker: Owner::Pages.asker(), number }
}
fn read(handle: Handle, read: c::Read, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(read) }));
}

/// The goal's own query keys, ordered by task number.
#[must_use]
pub fn own_line_query(task: &c::Task) -> c::TaskQuery {
    c::TaskQuery { parts: goals::query_parts(), ..own_line_keys(task) }
}

pub(super) fn own_line_keys(task: &c::Task) -> c::TaskQuery {
    c::TaskQuery {
        parts: skein_lib::List::with_capacity(0),
        project: Some(task.project),
        requester: Some(task.requester),
        label: Some(task.label),
        tracked: Some(true),
        work_roots: false,
        order: c::QueryOrder::Number,
        root: None,
        parent: None,
        phase: None,
        executor: None,
    }
}

/// The draft's path and chat's number, each by a line's start alone.
#[must_use]
pub fn draft_of(words: &[u8]) -> (Option<Box<[u8]>>, Option<u64>) {
    let draft = match temper_client_protocol_wire::goal_draft(words) {
        Some(path) => Some(bytes::copy_of(path)),
        None => None,
    };
    (draft, temper_client_protocol_wire::goal_chat(words))
}
/// Whether the goal's words hold the exact asking line (client/pages/goal.md, 2).
#[must_use]
pub fn always_asks(words: &[u8]) -> bool {
    let mut start = 0;
    for end in 0..=words.len() {
        if end != words.len() && words.get(end) != Some(&b'\n') {
            continue;
        }
        let line = words.get(start..end).expect("line boundaries are within the words");
        if line == b"Asks: always" {
            return true;
        }
        start = end.saturating_add(1);
    }
    false
}
/// A path's last segment.
#[must_use]
pub fn file_of(path: &[u8]) -> &[u8] {
    let mut start = 0;
    for (at, byte) in path.iter().enumerate() {
        if *byte == b'/' {
            start = at.checked_add(1).expect("slash lies within the path");
        }
    }
    path.get(start..).expect("the last segment starts within the path")
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Running,
    WaitsOn(u64),
    WaitsOnTasks(u32),
    WaitsOnYou,
    WaitsOnResources,
    Held,
    Failed,
    Waits,
    Landed,
    Done,
}
/// The goal page reads its tree; Work reads a project-parent query.
#[derive(Debug)]
pub enum DelegateSource<'a> {
    Tree(&'a [c::TreeRow]),
    Tasks { project: u32, rows: &'a [c::TaskLine] },
}

/// One row in the two sources' shared direct-delegate selection.
#[derive(Debug)]
pub struct Delegate<'a> {
    pub chip: &'a c::Chip,
    pub ended: Option<Wall>,
    pub task_line: Option<&'a c::TaskLine>,
}

/// Merge by task number with the watch taking precedence over the ended read.
#[must_use]
pub fn delegates<'a>(parent: u64, ended: &'a [c::TaskLine], live: DelegateSource<'a>) -> Map<u64, Delegate<'a>> {
    let mut selected = Map::uncapped();
    for row in ended {
        if let DelegateSource::Tasks { project, .. } = live
            && !direct(row, project, parent)
        {
            continue;
        }
        add_delegate(&mut selected, row);
    }
    match live {
        DelegateSource::Tree(rows) => {
            for row in rows {
                if row.parent == parent {
                    selected
                        .insert(
                            row.chip.task,
                            Delegate { chip: &row.chip, ended: row.chip.details.details.ended_at, task_line: None },
                        )
                        .expect("direct tree delegates fit");
                }
            }
        }
        DelegateSource::Tasks { project, rows } => {
            for row in rows {
                if direct(row, project, parent) {
                    add_delegate(&mut selected, row);
                }
            }
        }
    }
    selected
}

fn direct(row: &c::TaskLine, project: u32, parent: u64) -> bool {
    row.project == project && row.requester == c::Requester::Task(parent)
}

fn add_delegate<'a>(selected: &mut Map<u64, Delegate<'a>>, row: &'a c::TaskLine) {
    selected
        .insert(row.chip.task, Delegate { chip: &row.chip, ended: row.ended_at, task_line: Some(row) })
        .expect("delivered delegates fit");
}

/// A delegate's words, cancelled delegates left out; first match wins.
#[must_use]
pub fn line(chip: &c::Chip, yours: bool) -> Option<Line> {
    match &chip.details.phase {
        c::ChipPhase::Ended => {
            return match &chip.details.details.ending {
                Some(c::ChipEnding::Done(value)) => Some(match value {
                    c::ResultValue::Change { kind: 1, .. } => Line::Landed,
                    c::ResultValue::Report(_)
                    | c::ResultValue::OwnerVerdict { .. }
                    | c::ResultValue::Verdict { .. }
                    | c::ResultValue::Connector { .. }
                    | c::ResultValue::Change { .. }
                    | c::ResultValue::Choice { .. }
                    | c::ResultValue::Approved { .. }
                    | c::ResultValue::Failure(_)
                    | c::ResultValue::Words(_) => Line::Done,
                }),
                Some(c::ChipEnding::Failed(_)) => Some(Line::Failed),
                Some(c::ChipEnding::Cancelled { .. }) => None,
                None => Some(Line::Waits),
            };
        }
        c::ChipPhase::Active(_)
        | c::ChipPhase::Waiting { .. }
        | c::ChipPhase::Person { .. }
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Held { .. } => {}
    }
    if chip.phase == c::Phase::Running {
        return Some(Line::Running);
    }
    if yours {
        return Some(Line::WaitsOnYou);
    }
    if chip.phase == c::Phase::Held {
        return Some(Line::Held);
    }
    Some(match task::row_state(chip) {
        task::State::WaitingFor(task) => Line::WaitsOn(task),
        task::State::WaitingForTasks { count, .. } => Line::WaitsOnTasks(count),
        task::State::WaitingForHoldings => Line::WaitsOnResources,
        task::State::Phase(_)
        | task::State::WaitingForDelegates(_)
        | task::State::WaitingForYou
        | task::State::WaitingForParty(_)
        | task::State::WaitingForQuestion(_)
        | task::State::WaitingForNews
        | task::State::Running
        | task::State::Writing
        | task::State::Tool(_)
        | task::State::Paused
        | task::State::Ended(_) => Line::Waits,
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    Planning { draft: Option<Box<[u8]>> },
    Closed,
    Landed { first_line: Option<Box<[u8]>> },
    Failed { reason: Box<[u8]> },
    Tasks(Counts),
    Waits(goals::Wait),
    WaitsForRoom,
}
#[must_use]
pub fn fallback(state: goals::State, task: &c::Task, counts: Counts) -> Fallback {
    match state {
        goals::State::Landed => Fallback::Landed {
            first_line: match said(task) {
                Some(words) => Some(bytes::copy_of(first_line(words))),
                None => None,
            },
        },
        goals::State::Closed => Fallback::Closed,
        goals::State::Failed => Fallback::Failed { reason: bytes::copy_of(said(task).unwrap_or_default()) },
        goals::State::Waits(wait) => Fallback::Waits(wait),
        goals::State::WaitsForRoom => Fallback::WaitsForRoom,
        goals::State::Planning => planning(task),
        goals::State::Needs { .. } | goals::State::Paused | goals::State::Running => {
            if counts.total == 0 {
                planning(task)
            } else {
                Fallback::Tasks(counts)
            }
        }
    }
}
/// The first line of a task title or a report.
#[must_use]
pub fn first_line(words: &[u8]) -> &[u8] {
    match bytes::find(words, b"\n") {
        Some(end) => words.get(..end).expect("newline lies within the result"),
        None => words,
    }
}
fn planning(task: &c::Task) -> Fallback {
    let (draft, _) = draft_of(task.spec.specification.words.bytes.bytes());
    Fallback::Planning {
        draft: match draft {
            Some(path) => Some(bytes::copy_of(file_of(&path))),
            None => None,
        },
    }
}
fn said(task: &c::Task) -> Option<&[u8]> {
    match delegation::facts(task).said {
        Some(delegation::Said::Words(words) | delegation::Said::Merge(words)) => Some(words),
        None => None,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Landed(Option<Wall>),
    Closed,
    Failed,
    Whole { total: u32 },
    Each,
}
#[must_use]
pub fn landing(state: goals::State, own_branch: bool, ended_at: Option<Wall>, counts: Counts) -> Landing {
    match state {
        goals::State::Landed => Landing::Landed(ended_at),
        goals::State::Closed => Landing::Closed,
        goals::State::Failed => Landing::Failed,
        goals::State::Needs { .. }
        | goals::State::Paused
        | goals::State::Waits(_)
        | goals::State::WaitsForRoom
        | goals::State::Planning
        | goals::State::Running => {
            if own_branch {
                Landing::Whole { total: counts.total }
            } else {
                Landing::Each
            }
        }
    }
}
