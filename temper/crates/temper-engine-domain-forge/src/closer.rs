//! Durable goal closer progress and fresh containment (temper/docs/design/domain/forge/branches-closer.md, 1).
use crate::domain::{outage, read_line};
use crate::writes::{Operation, Sender, WriteState};
use crate::{Domain, DotGoal, Key, Limits, Name, Request, Stored, dot_goal};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, Repository};
use skein_lib::{Duration, Env, List, Map, Queue, Token, Wall, bytes};
use temper_client_protocol_wire::v1::GoalClosing;
use temper_engine_domain_forge_change::Status;
use temper_engine_domain_forge_closer::{AcceptanceStands, LandingCheck, Step, relay::Stands};
pub use temper_engine_domain_forge_vocabulary::closer::*;

#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) rows: Map<u64, CloserRow>,
    pub(crate) projects: Map<u64, u32>,
    pub(crate) reads: Map<Token, Reading>,
    pub(crate) selection_reads: Map<Token, (u64, Repository)>,
    pub(crate) branch_waits: Map<u64, Name>,
    checked: Map<u64, (u64, Result<LandingCheck, Error>)>,
    backoffs: Map<u64, Duration>,
    pub(crate) progress: Map<u64, Progress>,
    roots: Option<Box<Map<Repository, Roots>>>,
}
#[derive(Hash, Debug)]
pub(crate) struct Progress {
    pub(crate) since: Wall,
    pub(crate) wait: Option<Wait>,
    expired: Option<Expired>,
}

#[derive(Hash, Debug)]
enum Expired {
    Relay(Box<[u8]>),
    Forge(Box<[u8]>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldAnswer {
    pub(crate) question: u64,
    pub(crate) since: Wall,
    pub(crate) step: Step,
}

#[derive(Hash, Debug)]
pub(crate) enum Wait {
    Landing { forge: u16, read: Box<[u8]>, last: Option<LastAnswer> },
    Reporting { forge: u16, read: ReportRead, last: Option<Error> },
    Making { forge: u16 },
    OperatorHold,
}

impl Wait {
    pub(crate) fn forge(&self) -> Option<u16> {
        match self {
            Self::Landing { forge, .. } | Self::Reporting { forge, .. } | Self::Making { forge } => Some(*forge),
            Self::OperatorHold => None,
        }
    }
}

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) enum LastAnswer {
    NotThereYet,
    Refused(Error),
}

#[derive(Hash, Debug)]
pub(crate) enum ReportRead {
    Pull(u64),
    Checks,
    Job,
}

#[derive(Hash, Debug)]
pub(crate) struct Reading {
    pub(crate) task: u64,
    step: u64,
    repository: Repository,
    base_branch: Box<[u8]>,
    branch: Box<[u8]>,
    own_plan: bool,
    repair: Option<Commit>,
    read: Box<[u8]>,
    prior: Option<Coverage>,
    stage: Stage,
}
#[derive(Hash, Debug)]
enum Stage {
    Branch,
    Base { head: Commit, ancestor: Commit },
    Contains { tips: Tips, ancestor: Commit },
    Compare { tips: Tips, before: Commit },
    PriorContains { tips: Tips, source: Commit },
    ListHead(Tips),
    ListBase { tips: Tips, head: dot_goal::Probe },
}

#[derive(Clone, Copy, Hash, Debug)]
struct Tips {
    head: Commit,
    base: Commit,
}

#[derive(Hash, Debug)]
struct Roots {
    tips: Tips,
    head: bool,
    base: bool,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Coverage {
    source: Commit,
    merge: Commit,
}
impl State {
    pub(crate) fn raise(&mut self, tasks: u32, repositories: u32) {
        self.rows.raise(tasks);
        self.projects.raise(tasks);
        self.reads.raise(tasks);
        self.selection_reads.raise(tasks);
        self.branch_waits.raise(tasks);
        self.checked.raise(tasks);
        self.backoffs.raise(tasks);
        self.progress.raise(tasks);
        if let Some(roots) = &mut self.roots {
            roots.raise(repositories);
        }
    }
    pub(crate) fn new(tasks: u32) -> Self {
        Self {
            rows: Map::with_capacity(tasks),
            projects: Map::with_capacity(tasks),
            reads: Map::with_capacity(tasks),
            selection_reads: Map::with_capacity(tasks),
            branch_waits: Map::with_capacity(tasks),
            checked: Map::with_capacity(tasks),
            backoffs: Map::with_capacity(tasks),
            progress: Map::with_capacity(tasks),
            roots: None,
        }
    }
}
impl Domain {
    /// The root supplies the closer's project, so an outage edge can find its adopted home.
    pub fn bind_closer_project(&mut self, task: u64, project: u32) {
        self.closing.projects.insert(task, project).expect("one project per live closer task");
    }

    #[must_use]
    pub fn closer(&self, task: u64) -> Option<&CloserRow> {
        self.closing.rows.get(&task)
    }

    /// The closer whose live Land change cannot land at this head yet.
    pub(crate) fn acceptance_wait(&self, change: &crate::ChangeRow, head: Option<Commit>) -> Option<u64> {
        for (task, row) in &self.closing.rows {
            if row.done || row.closer.landing != Some(change.task) {
                continue;
            }
            if row.closer.acceptance.allows(head) || self.milestone(row.goal).is_some() {
                return None;
            }
            if let Some(context) = self.procedure_context(*task)
                && let Some(subject) = context.lineage.first()
                && subject.task == row.goal
                && jig_domain_core_vocabulary::tasks::gathering::executor(subject.executor)
            {
                return None;
            }
            return Some(*task);
        }
        None
    }

    /// A red at the current head of a goal's own change into its branch or
    /// its closer's Land change, not a settlement or catch-up.
    #[must_use]
    pub fn failed_goal_change(&self, repository: Repository, goals: &[u64]) -> Option<(u64, u64, Commit)> {
        for (_, closer) in &self.closing.rows {
            if closer.done || !goals.contains(&closer.goal) {
                continue;
            }
            for &task in &closer.landing_changes {
                if let Some(row) = self.change(task)
                    && row.repository == repository
                    && let Some(ci) = self.change_ci(task)
                    && ci.status == Status::Failed
                {
                    return Some((closer.goal, task, ci.head));
                }
            }
        }
        for (task, row) in self.changes() {
            if row.repository == repository
                && row.close.is_none()
                && row.catch_up.is_none()
                && let Some(goal) = row.goal
                && goals.contains(&goal)
                && let Some(ci) = self.change_ci(*task)
                && ci.status == Status::Failed
                && let Some(what) = crate::routing::branch_what(&row.base, self.landing.limits.name_bytes)
                && self.goal_branch_holder(&Name { forge: repository.forge, repository: repository.repository, what })
                    == Some(goal)
            {
                return Some((goal, *task, ci.head));
            }
        }
        None
    }

    /// The kept head is a candidate for an unchanged close only if it is the repair's creation commit.
    #[must_use]
    pub fn unchanged_repair_head(&self, project: u32, goal: u64, branch: &Name) -> Option<Commit> {
        let hold = self.hold(branch)?;
        if hold.task != goal
            || hold.drift.is_some()
            || hold.writer.is_some()
            || !hold.design_writers.is_empty()
            || hold.beside.is_some()
        {
            return None;
        }
        let writes = self.writes.get(branch)?;
        let head = writes.head?;
        let creation = writes.entries.first()?;
        if creation.order != 1
            || creation.state != WriteState::Confirmed
            || creation.operation != (Operation::Create { after: head })
            || head == [0; 32]
        {
            return None;
        }
        if let Sender::Entry { task, .. } = creation.sender {
            if task != goal {
                return None;
            }
        } else {
            return None;
        }
        for entry in &writes.entries {
            if entry.state.unsettled() {
                return None;
            }
        }
        for (_, finding) in self.findings(project) {
            if let Some(repair) = &finding.repair
                && repair.goal == goal
                && repair.made
                && repair.until.is_some()
            {
                return Some(head);
            }
        }
        None
    }

    /// The goal row's closing figure (temper/docs/design/client/forge/parts.md, 3).
    #[must_use]
    pub fn goal_closing(&self, goal: u64) -> GoalClosing {
        for (_, row) in &self.closing.rows {
            if row.goal == goal && !row.done {
                let mut step = None;
                if let Some(task) = land_change(row)
                    && let Some(change) = self.change(task)
                    && let Some(repository) = self.repository(change.repository)
                    && let Some(queues) = self.queue_status.get(&repository.project)
                {
                    step = queues.home.get(&task);
                }
                return goal_closing(row, step);
            }
        }
        GoalClosing::None
    }

    /// The step bound was met; the route submits the ordinary procedure hold.
    #[must_use]
    pub fn closer_stall_words(&self, task: u64) -> Option<&[u8]> {
        match self.closing.progress.get(&task)?.expired.as_ref()? {
            Expired::Relay(words) | Expired::Forge(words) => Some(words),
        }
    }

    /// An expired relay must not admit another relay step while taking its hold.
    #[must_use]
    pub fn closer_relay_stalled(&self, task: u64) -> bool {
        if let Some(progress) = self.closing.progress.get(&task)
            && let Some(Expired::Relay(_)) = progress.expired
        {
            return true;
        }
        false
    }

    /// A delegate's end advances the closer before it next reads containment, even if its row is unchanged.
    pub fn closer_delegate_ended(&mut self, task: u64, child: u64, at: Wall) {
        let Some(row) = self.closer(task) else { return };
        let running = match row.closer.running {
            Some(running) => Some(running.change),
            None => None,
        };
        if (running == Some(child) || row.closer.landing == Some(child)) && self.closing.progress.contains_key(&task) {
            advance(self, task, at);
            crate::waits::changed(self, task);
        }
    }

    /// A newly offered step after a release starts a fresh wait, even if its row is unchanged.
    pub fn release_closer_wait(&mut self, task: u64, since: Wall) {
        if self.closer(task).is_some() {
            idle(self, task);
            advance(self, task, since);
            self.closing.progress.get_mut(&task).expect("released closer clock").expired = None;
        }
    }

    /// New work during an offered step can invalidate its containment answer.
    pub fn discard_closer_answer(&mut self, task: u64) {
        self.closing.checked.remove(&task);
    }

    #[must_use]
    pub fn closer_checked(&self, task: u64, step: u64) -> Option<&Result<LandingCheck, Error>> {
        let (checked_step, result) = self.closing.checked.get(&task)?;
        if *checked_step == step { Some(result) } else { None }
    }
}
fn land_change(row: &CloserRow) -> Option<u64> {
    if let Some(running) = row.closer.running
        && running.step == Step::Land
    {
        return Some(running.change);
    }
    row.closer.landing
}

fn goal_closing(row: &CloserRow, land: Option<&GoalClosing>) -> GoalClosing {
    if land == Some(&GoalClosing::Resolving) {
        return GoalClosing::Resolving;
    }
    let running = match row.closer.running {
        Some(running) => Some(running.step),
        None => None,
    };
    for step in [running, row.making, row.closer.retry] {
        if let Some(Step::Close | Step::CatchUp) = step {
            return GoalClosing::Closing;
        }
    }
    if land == Some(&GoalClosing::Landing) { GoalClosing::Landing } else { GoalClosing::Closing }
}

/// The home queue may change without a save of the closer or its Land delegate.
pub(crate) fn home_queue_changed(
    d: &Domain,
    before: Option<&crate::status::HomeQueue>,
    after: &crate::status::HomeQueue,
    out: &mut Queue<Request>,
) {
    for (_, row) in &d.closing.rows {
        if row.done {
            continue;
        }
        let Some(change) = land_change(row) else { continue };
        let old = match before {
            Some(before) => before.get(&change),
            None => None,
        };
        if goal_closing(row, old) != goal_closing(row, after.get(&change)) {
            mark_parts(d, row.task, row.goal, out);
        }
    }
}

fn mark_parts(d: &Domain, task: u64, goal: u64, out: &mut Queue<Request>) {
    out.push(Request::PartMarked { task: goal });
    // The closer's requester lineage comes from jig while the tasks are live.
    if let Some(context) = d.procedure_context(task)
        && let Some(requester) = context.lineage.first()
        && requester.task == goal
        && let Some(parent) = context.lineage.get(1)
        && jig_domain_core_vocabulary::tasks::gathering::executor(parent.executor)
    {
        out.push(Request::PartMarked { task: parent.task });
    }
}

pub(crate) fn save(d: &mut Domain, env: &Env<Limits>, row: CloserRow, out: &mut Queue<Request>) {
    let task = row.task;
    let goal = row.goal;
    let closing = d.goal_closing(goal);
    let prior = d.closer(task);
    let repair_before = close_repair_key(d, task);
    if let Some(prior) = prior
        && prior.closer.acceptance.stands == AcceptanceStands::Held
        && row.closer.acceptance.stands == AcceptanceStands::Released
    {
        return_findings(d, &row, out);
    }
    let changed_acceptance = if let Some(prior) = prior
        && !row.done
        && row.closer.acceptance != prior.closer.acceptance
    {
        row.closer.landing
    } else {
        None
    };
    if row.done {
        ended(d, task);
    } else if prior != Some(&row) {
        let previous = match prior {
            Some(row) => row.closer.running,
            None => None,
        };
        let delegated = row.closer.running.is_some() && previous != row.closer.running;
        advance(d, task, env.wall);
        if row.making.is_some() || row.closer.hold.is_some() || delegated {
            idle(d, task);
        }
    }
    d.closing.rows.insert(task, row.clone()).expect("closer is bounded by tasks");
    out.push(Request::Save { record: Stored::Closer(row), release: None, read_afresh: None });
    if let Some(landing) = changed_acceptance {
        crate::waits::changed(d, landing);
        if let Some(change) = d.change(landing)
            && !change.frozen()
            && d.acceptance_wait(change, change.change.last_head).is_none()
        {
            crate::domain::wake_once(out, landing);
            if let Some(turn) = d.landing_of(landing) {
                crate::domain::wake_once(out, turn);
            }
        }
    }
    if d.goal_closing(goal) != closing || close_repair_key(d, task) != repair_before {
        mark_parts(d, task, goal, out);
    }
    crate::waits::changed(d, task);
}

fn return_findings(d: &Domain, row: &CloserRow, out: &mut Queue<Request>) {
    let project = *d.closing.projects.get(&row.task).expect("a closer taking a release is bound to its project");
    let why = bytes::concat(&[b"goal ", skein_lib::Decimal::of(row.goal).as_bytes(), b" landed without it"]);
    for &number in &row.closer.acceptance.left {
        if let Some(finding) = d.finding(project, number)
            && crate::findings::acceptance::routed_to(finding, row.goal)
        {
            let mut finding = finding.clone();
            finding.state = crate::FindingState::New;
            finding.goal = None;
            finding.why = Some(why.clone());
            finding.hander = None;
            if let Some(repair) = &mut finding.repair {
                repair.until = None;
                repair.judging = None;
            }
            out.push(Request::ReturnFinding(finding));
        }
    }
}

fn close_repair_key(d: &Domain, task: u64) -> Option<(u64, Wall)> {
    let repair = d.close_repair(task)?;
    Some((repair.task, repair.since))
}

pub(crate) fn restored(d: &mut Domain, since: Wall, row: &CloserRow) {
    if !row.done {
        advance(d, row.task, since);
    }
}

pub(crate) fn ended(d: &mut Domain, task: u64) {
    d.closing.projects.remove(&task);
    if d.closing.progress.remove(&task).is_some() {
        idle(d, task);
    }
}

// The goal's closing projection has settled before its connector state is forgotten.
pub(crate) fn forget(d: &mut Domain, goal: u64, out: &mut Queue<Request>) {
    let mut tasks = List::with_capacity(d.closing.rows.len());
    for (task, row) in &d.closing.rows {
        if row.goal == goal && row.done {
            tasks.push(*task).expect("bounded closer rows");
        }
    }
    for task in &tasks {
        ended(d, *task);
        d.closing.rows.remove(task);
        crate::waits::forget(d, *task);
        out.push(Request::Erase { key: Key::Closer(*task) });
    }
}
fn idle(d: &mut Domain, task: u64) {
    set_idle(d, task);
    d.closing.checked.remove(&task);
    d.closing.backoffs.remove(&task);
    d.offered_change(task);
    let mut owners = List::with_capacity(d.closing.reads.len());
    for (owner, reading) in &d.closing.reads {
        if reading.task == task {
            owners.push(*owner).expect("bounded closer reads");
        }
    }
    for owner in &owners {
        d.closing.reads.remove(owner);
        d.read_line.leave(read_line::Waiter::Closer(*owner));
        outage::forget_read(d, *owner);
    }
    let mut owners = List::with_capacity(d.closing.selection_reads.len());
    for (owner, reading) in &d.closing.selection_reads {
        if reading.0 == task {
            owners.push(*owner).expect("bounded selection reads");
        }
    }
    for owner in &owners {
        d.closing.selection_reads.remove(owner);
        outage::forget_read(d, *owner);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "a fresh check carries the procedure step, repository, branch and purpose"
)]
pub(crate) fn check(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    repository: Repository,
    branch: Box<[u8]>,
    base_branch: Box<[u8]>,
    repair: Option<Commit>,
    out: &mut Queue<Request>,
) {
    for (_, reading) in &d.closing.reads {
        if reading.task == task {
            return;
        }
    }
    if d.closer_stall_words(task).is_some() || !d.closing.progress.contains_key(&task) {
        return;
    }
    d.offered_change(task);
    d.closing.branch_waits.remove(&task);
    if d.landing_held() {
        set_wait(d, task, Wait::OperatorHold);
    } else if !same_landing_wait(d, task, repository.forge) {
        set_wait(d, task, Wait::Landing { forge: repository.forge, read: branch_words(&branch), last: None });
    }
    let Some(sequence) = d.sequence.checked_add(1) else { return };
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 62));
    let own_plan = d.dot_goal(&crate::branch_name(repository, &branch)) == DotGoal::Goal;
    let read = Read::Branch { branch: branch.clone() };
    let reading = Reading {
        task,
        step,
        repository,
        base_branch,
        read: branch_words(&branch),
        branch,
        own_plan,
        repair,
        prior: None,
        stage: Stage::Branch,
    };
    ask(d, env, owner, reading, read, out);
}

#[expect(clippy::too_many_lines, reason = "a single match advances the stages of the pinned landing check")]
pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let Some(mut reading) = d.closing.reads.remove(&owner) else { return };
    let refused = result.as_ref().err().copied();
    if refused == Some(Error::Busy) && !d.stopping && plan_read(&reading.stage, env).is_some() {
        let waiter = read_line::Waiter::Closer(owner);
        if d.read_line.retry_at(waiter).is_none() {
            read_result(d, &reading, refused);
        }
        d.closing.reads.insert(owner, reading).expect("the same pinned check waits for admission");
        read_line::join(d, waiter, env.now, out);
        return;
    }
    let next = match core::mem::replace(&mut reading.stage, Stage::Branch) {
        Stage::Branch => {
            let Ok(Answer::Commit(head)) = result else {
                unknown(d, env, reading, refused, out);
                return;
            };
            let ancestor = if let Some(expected) = reading.repair {
                if head != expected {
                    not_unchanged(d, env, reading, out);
                    return;
                }
                head
            } else {
                covered(d, &mut reading, head)
            };
            reading.stage = Stage::Base { head, ancestor };
            reading.read = branch_words(&reading.base_branch);
            Read::Branch { branch: reading.base_branch.clone() }
        }
        Stage::Base { head, ancestor } => {
            let Ok(Answer::Commit(base)) = result else {
                unknown(d, env, reading, refused, out);
                return;
            };
            crate::domain::child(
                d,
                env,
                skein_forge_client::Event::Hint {
                    hint: skein_forge::api::Hint {
                        repository: reading.repository,
                        change: skein_forge::api::Change::Branch(reading.base_branch.clone()),
                        key: None,
                    },
                },
                out,
            );
            if reading.repair.is_some() && base == [0; 32] {
                not_unchanged(d, env, reading, out);
                return;
            }
            if ancestor == base {
                contained(d, env, reading, head, out);
                return;
            }
            reading.stage = Stage::Contains { tips: Tips { head, base }, ancestor };
            reading.read = contains_words(&reading.base_branch, base, ancestor);
            Read::Commits { before: base, after: ancestor, page: 1 }
        }
        Stage::Contains { tips, ancestor } => {
            match crate::domain::ancestry_status(result) {
                Status::Passed => {
                    contained(d, env, reading, tips.head, out);
                    return;
                }
                Status::Failed => {}
                Status::Unknown | Status::Pending => {
                    unknown(d, env, reading, refused, out);
                    return;
                }
            }
            if reading.repair.is_some() {
                not_unchanged(d, env, reading, out);
                return;
            }
            if !reading.own_plan {
                finish(d, env, reading, Ok(LandingCheck::HeldBranch { head: tips.head }), out);
                return;
            }
            // The base no longer contains the recorded merge for this exact tip.
            // Do not use it to excuse another landing in this check.
            if ancestor != tips.head {
                reading.prior = None;
            }
            compare(&mut reading, tips, tips.base)
        }
        Stage::Compare { tips, before } => {
            let Ok(Answer::Compare { before: found_before, after, files, changed, behind, .. }) = result else {
                unknown(d, env, reading, refused, out);
                return;
            };
            if found_before != before || after != tips.head {
                unknown(d, env, reading, None, out);
                return;
            }
            if (before == tips.base || behind == 0)
                && changed != 0
                && changed == skein_lib::len_u64(files.len())
                && only_plan(&files)
            {
                finish(d, env, reading, Ok(LandingCheck::OnlyPlan { head: tips.head }), out);
                return;
            }
            // A squash's merge is not a parent of the source, so comparing to main can
            // name content already landed. Only compare to a prior source if main still
            // contains that landing's merge.
            if before == tips.base
                && let Some(prior) = reading.prior
                && prior.source != tips.head
                && prior.source != tips.base
            {
                if prior.merge == tips.base {
                    compare(&mut reading, tips, prior.source)
                } else {
                    reading.stage = Stage::PriorContains { tips, source: prior.source };
                    reading.read = contains_words(&reading.base_branch, tips.base, prior.merge);
                    Read::Commits { before: tips.base, after: prior.merge, page: 1 }
                }
            } else {
                list_head(&mut reading, tips, env.limits.client.answer_bytes)
            }
        }
        Stage::PriorContains { tips, source } => match crate::domain::ancestry_status(result) {
            Status::Passed => compare(&mut reading, tips, source),
            Status::Failed => list_head(&mut reading, tips, env.limits.client.answer_bytes),
            Status::Unknown | Status::Pending => {
                unknown(d, env, reading, refused, out);
                return;
            }
        },
        Stage::ListHead(tips) => {
            let Some(head) = dot_goal::result(tips.head, &result) else {
                unknown(d, env, reading, refused, out);
                return;
            };
            reading.stage = Stage::ListBase { tips, head };
            reading.read = listing_words(tips.base);
            dot_goal::read_bounded(tips.base, env.limits.client.answer_bytes)
        }
        Stage::ListBase { tips, head } => {
            let Some(base) = dot_goal::result(tips.base, &result) else {
                unknown(d, env, reading, refused, out);
                return;
            };
            let roots = Roots { tips, head: head != dot_goal::Probe::None, base: base != dot_goal::Probe::None };
            remember_roots(d, reading.repository, roots);
            let checked = match head {
                dot_goal::Probe::Holds { files, others } => LandingCheck::Prepared { head: tips.head, files, others },
                dot_goal::Probe::None => match base {
                    dot_goal::Probe::None => LandingCheck::HeldBranch { head: tips.head },
                    dot_goal::Probe::Holds { .. } => {
                        LandingCheck::Prepared { head: tips.head, files: Box::new([]), others: 0 }
                    }
                },
            };
            finish(d, env, reading, Ok(checked), out);
            return;
        }
    };
    ask(d, env, owner, reading, next, out);
}

fn remember_roots(d: &mut Domain, repository: Repository, roots: Roots) {
    if d.closing.roots.is_none() {
        d.closing.roots = Some(Box::new(Map::with_capacity(d.repositories.capacity())));
    }
    d.closing
        .roots
        .as_mut()
        .expect("the first pair initializes the table")
        .insert(repository, roots)
        .expect("one pinned pair per adopted repository");
}

/// Reuse a decisive close probe only at the exact repository and commit that answered it.
/// Closing still reads both tips afresh, and a restart keeps neither observation.
pub(crate) fn goal_root(d: &Domain, repository: Repository, commit: Commit) -> Option<bool> {
    let roots = d.closing.roots.as_ref()?.get(&repository)?;
    if roots.tips.head == commit {
        Some(roots.head)
    } else if roots.tips.base == commit {
        Some(roots.base)
    } else {
        None
    }
}

fn only_plan(files: &[Box<[u8]>]) -> bool {
    for path in files {
        if !path.starts_with(b".goal/") {
            return false;
        }
    }
    true
}

fn compare(reading: &mut Reading, tips: Tips, before: Commit) -> Read {
    reading.stage = Stage::Compare { tips, before };
    let before_text = crate::commit::commit_text(&before);
    let after_text = crate::commit::commit_text(&tips.head);
    reading.read = bytes::concat(&[b"the comparison of ", prefix(&before_text), b" and ", prefix(&after_text)]);
    Read::Compare { before, after: tips.head }
}

fn list_head(reading: &mut Reading, tips: Tips, bound: u32) -> Read {
    reading.stage = Stage::ListHead(tips);
    reading.read = listing_words(tips.head);
    dot_goal::read_bounded(tips.head, bound)
}

fn plan_read(stage: &Stage, env: &Env<Limits>) -> Option<Read> {
    match stage {
        Stage::Compare { tips, before } => Some(Read::Compare { before: *before, after: tips.head }),
        Stage::ListHead(tips) => Some(dot_goal::read_bounded(tips.head, env.limits.client.answer_bytes)),
        Stage::ListBase { tips, .. } => Some(dot_goal::read_bounded(tips.base, env.limits.client.answer_bytes)),
        Stage::Branch | Stage::Base { .. } | Stage::Contains { .. } | Stage::PriorContains { .. } => None,
    }
}

pub(crate) fn ask_plan_read(d: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let Some(reading) = d.closing.reads.get(&owner) else { return };
    let Some(read) = plan_read(&reading.stage, env) else { return };
    let repository = reading.repository;
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

fn listing_words(head: Commit) -> Box<[u8]> {
    bytes::concat(&[b".goal at ", prefix(&crate::commit::commit_text(&head))])
}

fn prefix(commit: &[u8]) -> &[u8] {
    commit.get(..12).expect("commit prefix")
}

fn ask(d: &mut Domain, env: &Env<Limits>, owner: Token, reading: Reading, read: Read, out: &mut Queue<Request>) {
    let repository = reading.repository;
    // Keep the last answer across retries until another answer arrives.
    if let Some(progress) = d.closing.progress.get_mut(&reading.task)
        && let Some(Wait::Landing { read, last: None, .. }) = &mut progress.wait
    {
        read.clone_from(&reading.read);
    }
    d.closing.reads.insert(owner, reading).expect("one fresh check per closer");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

fn contained(d: &mut Domain, env: &Env<Limits>, reading: Reading, head: Commit, out: &mut Queue<Request>) {
    let checked = match reading.repair {
        Some(head) => LandingCheck::Repair { unchanged: Some(head) },
        None => LandingCheck::Contained { head },
    };
    finish(d, env, reading, Ok(checked), out);
}

fn not_unchanged(d: &mut Domain, env: &Env<Limits>, reading: Reading, out: &mut Queue<Request>) {
    finish(d, env, reading, Ok(LandingCheck::Repair { unchanged: None }), out);
}

fn unknown(d: &mut Domain, env: &Env<Limits>, reading: Reading, error: Option<Error>, out: &mut Queue<Request>) {
    if reading.repair.is_some() {
        // The extra read cannot decide this repair. Leave the normal close to judge it.
        not_unchanged(d, env, reading, out);
        return;
    }
    read_result(d, &reading, error);
    finish(d, env, reading, Err(error.unwrap_or(Error::InvalidAnswer)), out);
}

fn finish(
    d: &mut Domain,
    env: &Env<Limits>,
    reading: Reading,
    result: Result<LandingCheck, Error>,
    out: &mut Queue<Request>,
) {
    finish_wait(d, env, reading.task, result.is_err());
    d.closing.checked.insert(reading.task, (reading.step, result)).expect("one answer per closer");
    out.push(Request::CloserChecked { task: reading.task });
}

fn finish_wait(d: &mut Domain, env: &Env<Limits>, task: u64, retry: bool) {
    if retry {
        let wait = match d.closing.backoffs.get(&task) {
            Some(previous) => Duration::from_nanos(previous.as_nanos().saturating_mul(2)),
            None => env.limits.client.backoff,
        };
        let wait = core::cmp::min(wait, env.limits.client.poll_max);
        d.closing.backoffs.insert(task, wait).expect("one wait per closer");
        let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(wait.as_nanos()));
        d.wait_change(env, task, Some(until));
    } else {
        d.closing.backoffs.remove(&task);
        set_idle(d, task);
    }
}

// A squash's merge proves coverage of the head it landed (temper/docs/design/domain/forge/branches-closer.md, 1).
fn covered(d: &Domain, reading: &mut Reading, head: Commit) -> Commit {
    let Some(closer) = d.closing.rows.get(&reading.task) else { return head };
    if let Some(landing) = closer.closer.landing
        && let Some(row) = d.change(landing)
        && row.source.is_none()
        && row.change.last_head == Some(head)
        && let Some(merge) = crate::domain::landed_commit(&row.change.state)
    {
        return merge;
    }
    let mut exact = None;
    for (_, row) in &d.changes {
        if row.repository != reading.repository
            || row.goal != Some(closer.goal)
            || row.source.as_deref() != Some(reading.branch.as_ref())
            || row.base != reading.base_branch
        {
            continue;
        }
        if let Some(source) = row.source_head
            && let Some(merge) = crate::domain::landed_commit(&row.change.state)
        {
            reading.prior = Some(Coverage { source, merge });
            if source == head {
                exact = Some(merge);
            }
        }
    }
    exact.unwrap_or(head)
}

// Selection reads are safe while the closer is kept: they make no forge effect.
pub(crate) fn read_selection(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    repository: Repository,
    out: &mut Queue<Request>,
) {
    for (_, reading) in &d.closing.selection_reads {
        if reading.0 == task {
            return;
        }
    }
    if d.closer_stall_words(task).is_some() {
        return;
    }
    let Some(row) = d.closing.rows.get(&task) else { return };
    let Some(read) = temper_engine_domain_forge_closer::selection_read(&row.closer) else { return };
    d.closing.branch_waits.remove(&task);
    d.sequence = d.sequence.checked_add(1).expect("closer read sequence");
    let owner = Token::new(d.sequence | (1_u64 << 62));
    d.closing.selection_reads.insert(owner, (task, repository)).expect("one selection read per closer");
    set_wait(d, task, Wait::Reporting { forge: repository.forge, read: report_read(&read), last: None });
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn selection_answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let Some((task, repository)) = d.closing.selection_reads.remove(&owner) else { return };
    if !d.repositories.contains_key(&repository) {
        return;
    }
    let Some(mut row) = d.closing.rows.get(&task).cloned() else { return };
    if row.done {
        return;
    }
    temper_engine_domain_forge_closer::selection_answer(&mut row.closer, result);
    let read = temper_engine_domain_forge_closer::selection_read(&row.closer);
    save(d, env, row, out);
    match read {
        Some(read) => {
            set_wait(d, task, Wait::Reporting { forge: repository.forge, read: report_read(&read), last: None });
        }
        None => set_idle(d, task),
    }
    out.push(Request::CloserChecked { task });
}

pub(crate) fn release_repository(d: &mut Domain, repository: Repository) {
    if let Some(roots) = &mut d.closing.roots {
        roots.remove(&repository);
    }
    let mut tasks = List::with_capacity(d.closing.branch_waits.len());
    for (task, name) in &d.closing.branch_waits {
        if name.forge == repository.forge && name.repository == repository.repository {
            tasks.push(*task).expect("bounded closer waits");
        }
    }
    for task in &tasks {
        set_idle(d, *task);
    }
    let mut keys = List::with_capacity(d.closing.reads.len());
    for (key, row) in &d.closing.reads {
        if row.repository == repository {
            keys.push(*key).expect("bounded closing.reads");
        }
    }
    for key in keys.into_boxed() {
        let task = d.closing.reads.get(&key).expect("collected closing.reads").task;
        idle(d, task);
    }
    let mut keys = List::with_capacity(d.closing.selection_reads.len());
    for (key, row) in &d.closing.selection_reads {
        if row.1 == repository {
            keys.push(*key).expect("bounded closing.selection_reads");
        }
    }
    for key in keys.into_boxed() {
        let (task, _) = d.closing.selection_reads.remove(&key).expect("collected closing.selection_reads");
        set_idle(d, task);
    }
}

fn advance(d: &mut Domain, task: u64, since: Wall) {
    if let Some(progress) = d.closing.progress.get_mut(&task) {
        progress.since = since;
    } else {
        d.closing.progress.insert(task, Progress { since, wait: None, expired: None }).expect("one clock per closer");
    }
}

fn set_wait(d: &mut Domain, task: u64, wait: Wait) {
    if let Some(progress) = d.closing.progress.get_mut(&task)
        && progress.expired.is_none()
    {
        progress.wait = Some(wait);
        crate::waits::changed(d, task);
    }
}

pub(crate) fn set_idle(d: &mut Domain, task: u64) {
    d.closing.branch_waits.remove(&task);
    if let Some(progress) = d.closing.progress.get_mut(&task) {
        progress.wait = None;
    }
    crate::waits::changed(d, task);
}

pub(crate) fn park(d: &mut Domain, task: u64, wait: CloserPark, out: &mut Queue<Request>) {
    match wait {
        CloserPark::DelegateOrHeld => idle(d, task),
        CloserPark::Making(name) => {
            if d.goal_branch_waiting(&name) {
                let forge = name.forge;
                d.closing.branch_waits.insert(task, name).expect("one branch wait per closer");
                set_wait(d, task, Wait::Making { forge });
            } else {
                set_idle(d, task);
                out.push(Request::WakeProcedure { task });
            }
        }
        CloserPark::OperatorHold => {
            idle(d, task);
            set_wait(d, task, Wait::OperatorHold);
        }
    }
}

fn same_landing_wait(d: &Domain, task: u64, forge: u16) -> bool {
    let Some(progress) = d.closing.progress.get(&task) else { return false };
    match &progress.wait {
        Some(Wait::Landing { forge: previous, .. }) => *previous == forge,
        Some(Wait::Reporting { .. } | Wait::Making { .. } | Wait::OperatorHold) | None => false,
    }
}

fn branch_words(branch: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"branch ", branch])
}

fn contains_words(base: &[u8], at: Commit, head: Commit) -> Box<[u8]> {
    let at = crate::commit::commit_text(&at);
    let head = crate::commit::commit_text(&head);
    bytes::concat(&[b"whether ", base, b" at ", prefix(&at), b" holds the goal's tip ", prefix(&head)])
}

fn read_result(d: &mut Domain, reading: &Reading, error: Option<Error>) {
    if d.landing_held() {
        return;
    }
    let last = match error {
        Some(error) => LastAnswer::Refused(error),
        None => LastAnswer::NotThereYet,
    };
    set_wait(
        d,
        reading.task,
        Wait::Landing { forge: reading.repository.forge, read: reading.read.clone(), last: Some(last) },
    );
}

// Shared forge outages can retain a read without sending it back to its owner.
pub(crate) fn selection_unavailable(d: &mut Domain, owner: Token, error: Error) {
    if let Some((task, _)) = d.closing.selection_reads.get(&owner)
        && let Some(progress) = d.closing.progress.get_mut(task)
        && let Some(Wait::Reporting { last, .. }) = &mut progress.wait
    {
        *last = Some(error);
    }
}

fn report_read(read: &Read) -> ReportRead {
    if let Read::Pull { number, .. } = read {
        ReportRead::Pull(*number)
    } else if let Read::Checks { .. } = read {
        ReportRead::Checks
    } else {
        let Read::Job { .. } = read else { unreachable!("a report reads pulls, checks or jobs") };
        ReportRead::Job
    }
}

pub(crate) fn bound(d: &Domain, progress: &Progress, figure: Duration) -> Option<Wall> {
    outage::wall_bound(d, progress.wait.as_ref()?.forge()?, progress.since, figure)
}

pub(crate) fn relay_wait(d: &Domain, task: u64, progress: &Progress, figure: Duration) -> Option<(HeldAnswer, Wall)> {
    let row = d.closer(task)?;
    if row.done || row.closer.hold.is_some() || progress.expired.is_some() {
        return None;
    }
    // Only the standing question can have an answer; queued questions are not yet asked.
    let open = row.relay.open.as_ref()?;
    let Stands::Asked { question, answer: Some(_), held: Some(held) } = open.stands else { return None };
    let answer = HeldAnswer { question, since: held.since, step: open.step };
    let at = crate::waits::relay_answer::bound(d, held.since, progress.since, figure);
    Some((answer, at))
}

fn next_bound(d: &Domain, task: u64, progress: &Progress, figure: Duration) -> Option<(Wall, Option<HeldAnswer>)> {
    let forge = bound(d, progress, figure);
    if let Some((answer, at)) = relay_wait(d, task, progress, figure)
        && at <= forge.unwrap_or(Wall::from_nanos(u64::MAX))
    {
        return Some((at, Some(answer)));
    }
    Some((forge?, None))
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    let mut first: Option<Wall> = None;
    for (task, progress) in &d.closing.progress {
        if let Some((at, _)) = next_bound(d, *task, progress, d.landing.limits.waits.step) {
            first = Some(match first {
                Some(first) => first.min(at),
                None => at,
            });
        }
    }
    first
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut expired = List::with_capacity(d.closing.progress.len());
    let figure = env.limits.waits.step;
    for (task, progress) in &d.closing.progress {
        if let Some((at, answer)) = next_bound(d, *task, progress, figure)
            && at <= env.wall
        {
            expired.push((*task, answer)).expect("one expiry per closer");
        }
    }
    for (task, answer) in expired.into_boxed() {
        let expiry = if let Some(answer) = answer {
            let step = match answer.step {
                Step::Close | Step::CatchUp => b"closing",
                Step::Land => b"landing",
            };
            Expired::Relay(crate::waits::relay_answer::stall_words(step, figure, answer.question))
        } else {
            let wait =
                d.closing.progress.get_mut(&task).expect("collected closer").wait.take().expect("collected wait");
            Expired::Forge(stall_words(d, task, figure, wait))
        };
        idle(d, task);
        d.closing.progress.get_mut(&task).expect("collected closer").expired = Some(expiry);
        out.push(Request::CloserChecked { task });
    }
}

fn stall_words(d: &Domain, task: u64, figure: Duration, wait: Wait) -> Box<[u8]> {
    match wait {
        Wait::Landing { read, last, .. } => {
            let last = match last {
                Some(LastAnswer::Refused(error)) => crate::effect_words::error_words(error),
                Some(LastAnswer::NotThereYet) => Box::from(b"not there yet".as_slice()),
                None => Box::from(b"no answer".as_slice()),
            };
            crate::waits::stalled_words(b"landing", figure, &read, Some(&last))
        }
        Wait::Reporting { read, last, .. } => {
            let what = match read {
                ReportRead::Pull(number) => {
                    bytes::concat(&[b"pull request #", skein_lib::Decimal::of(number).as_bytes()])
                }
                ReportRead::Checks => Box::from(b"checks".as_slice()),
                ReportRead::Job => Box::from(b"a job log".as_slice()),
            };
            let last = crate::waits::read_answer(last);
            crate::waits::stalled_words(b"reporting", figure, &what, Some(&last))
        }
        Wait::Making { .. } => {
            let answer = match d.closing.branch_waits.get(&task) {
                Some(name) => match crate::domain::goal_branch::last_answer(d, name) {
                    Some(error) => Some(crate::effect_words::error_words(error)),
                    None => None,
                },
                None => None,
            };
            crate::waits::stalled_words(
                b"its goal branch's making",
                figure,
                b"its goal branch to be made",
                answer.as_deref(),
            )
        }
        Wait::OperatorHold => unreachable!("the operator's hold has no bound"),
    }
}
