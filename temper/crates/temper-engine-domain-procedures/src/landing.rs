//! Landing readiness, refusal words and preparation inputs.
use crate::workspace::RunWorkspace;
use alloc::boxed::Box;
use forge::LandingHeadTrailers as HeadTrailers;
use forge::routing::{branch_what, workspace_repository};
use jig_domain_contract::procedures::Delegate;
use jig_domain_core_vocabulary::{authority, tasks};
use jig_domain_link::JobBound;
use skein_lib::{Duration, Env, List};
use temper_engine_domain_boundary::ForgeWorkspace;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::{CHANGE_CODE, prepare};

pub mod forming;

fn changes(forge: &forge::Domain, env: &Env<Limits>, task: u64) -> Box<[u64]> {
    let Some(change) = forge.change(task) else { return Box::new([task]) };
    let Some(repository) = forge.repository(change.repository) else { return Box::new([task]) };
    let graph = dependencies(forge, env, repository.project);
    forge.joined_changes(repository.project, task, &graph)
}

#[must_use]
pub fn dependencies(forge: &forge::Domain, env: &Env<Limits>, project: u32) -> Box<[forge::ChangeDependencies]> {
    forge.forming_dependencies(project, env.limits.forge.changes)
}

/// Joined dependencies permit the forming decision to refuse the whole unit.
/// Jig still orders successful task results (domain/landing.md, 4.1).
#[must_use]
pub fn kept(forge: &forge::Domain, env: &Env<Limits>, task: u64) -> bool {
    let Some(row) = forge.procedure_context(task) else { return false };
    kept_waits(forge, env, task, &row.pending)
}

#[must_use]
pub fn kept_waits(forge: &forge::Domain, env: &Env<Limits>, task: u64, pending: &[u64]) -> bool {
    if pending.is_empty() {
        return false;
    }
    let joined = changes(forge, env, task);
    let formed = forge.landing_of(task).is_some();
    for dependency in pending {
        if joined.contains(dependency) || formed {
            continue;
        }
        return true;
    }
    false
}

#[must_use]
pub fn live(phase: &tasks::Phase, placed: Option<u64>) -> bool {
    match phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) => placed.is_none(),
        tasks::Phase::Held { .. } | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
    }
}

/// Pending dependencies in the task's dependency order (domain/forge/change/questions.md, 1).
#[must_use]
pub fn pending(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    repository: skein_forge::api::Repository,
    base: &[u8],
) -> Box<[forge_change::Pending]> {
    let Some(row) = forge.procedure_context(task) else { return Box::new([]) };
    let mut pending = List::with_capacity(env.limits.tasks.dependencies);
    for dependency in &row.dependencies {
        if !row.pending.contains(dependency) {
            continue;
        }
        let upstream_task = forge.procedure_context(*dependency);
        let kept = if let Some(task) = upstream_task { !task.pending.is_empty() } else { false };
        let kind = match forge.change(*dependency) {
            Some(upstream) if upstream.repository != repository => forge_change::PendingKind::Elsewhere,
            Some(upstream) if upstream.base.as_ref() == base => {
                forge_change::PendingKind::Change { checked: upstream.change.last_checked, kept }
            }
            Some(_) => forge_change::PendingKind::Other,
            None => {
                if let Some(task) = upstream_task
                    && task.executor == (tasks::Executor::Procedure { connector, code: CHANGE_CODE })
                {
                    // A sibling made in the same batch may not have registered its forge row yet.
                    forge_change::PendingKind::Change { checked: None, kept }
                } else {
                    forge_change::PendingKind::Other
                }
            }
        };
        pending.push(forge_change::Pending { task: *dependency, kind }).expect("bounded task dependencies");
    }
    pending.into_boxed()
}

/// Bounded refusal names for the sans-I/O domain (temper/docs/design/domain/landing-forming.md, 3).
#[must_use]
pub fn refusal_words(why: Option<tasks::Refusal>) -> &'static [u8] {
    match why {
        Some(tasks::Refusal::Concluded { .. }) => b"Concluded",
        Some(tasks::Refusal::NotStanding) => b"NotStanding",
        Some(tasks::Refusal::NotRequester { .. }) => b"NotRequester",
        Some(tasks::Refusal::TalkOpen { .. }) => b"TalkOpen",
        Some(tasks::Refusal::NoTalk) => b"NoTalk",
        Some(tasks::Refusal::Placed { .. }) => b"Placed",
        Some(tasks::Refusal::HoldOwner { .. }) => b"HoldOwner",
        Some(tasks::Refusal::HoldRevision { .. }) => b"HoldRevision",
        Some(tasks::Refusal::Account { .. }) => b"Account",
        Some(tasks::Refusal::Grace) => b"Grace",
        Some(tasks::Refusal::Goals) => b"Goals",
        Some(tasks::Refusal::Unread { .. }) => b"Unread",
        Some(tasks::Refusal::Unproposable) => b"Unproposable",
        Some(tasks::Refusal::PersonRevision { .. }) => b"PersonRevision",
        Some(tasks::Refusal::ResourceUnavailable) => b"ResourceUnavailable",
        Some(tasks::Refusal::Unreported) => b"Unreported",
        Some(tasks::Refusal::NotReady) => b"NotReady",
        Some(tasks::Refusal::Unknown) => b"Unknown",
        Some(tasks::Refusal::Busy) => b"Busy",
        Some(tasks::Refusal::Duplicate) => b"Duplicate",
        Some(tasks::Refusal::Empty) => b"Empty",
        Some(tasks::Refusal::Batch) => b"Batch",
        Some(tasks::Refusal::Live) => b"Live",
        Some(tasks::Refusal::Project) => b"Project",
        Some(tasks::Refusal::Tree) => b"Tree",
        Some(tasks::Refusal::Depth) => b"Depth",
        Some(tasks::Refusal::Delegates) => b"Delegates",
        Some(tasks::Refusal::Reference) => b"Reference",
        Some(tasks::Refusal::Subscription) => b"Subscription",
        Some(tasks::Refusal::Dependencies) => b"Dependencies",
        Some(tasks::Refusal::Circle { .. }) => b"Circle",
        Some(tasks::Refusal::DependencyEnded { .. }) => b"DependencyEnded",
        Some(tasks::Refusal::Kept) => b"Kept",
        Some(tasks::Refusal::KeptQuestion { .. }) => b"KeptQuestion",
        Some(tasks::Refusal::QuestionAnswered { .. }) => b"QuestionAnswered",
        Some(tasks::Refusal::PersonAnswers { .. }) => b"PersonAnswers",
        Some(tasks::Refusal::Executor) => b"Executor",
        Some(tasks::Refusal::Spec) => b"Spec",
        Some(tasks::Refusal::Contract) => b"Contract",
        Some(tasks::Refusal::Cadence) => b"Cadence",
        Some(tasks::Refusal::AuthorityShape) => b"AuthorityShape",
        Some(tasks::Refusal::Inputs) => b"Inputs",
        Some(tasks::Refusal::State) => b"State",
        Some(tasks::Refusal::Attempt) => b"Attempt",
        Some(tasks::Refusal::LiveDelegates) => b"LiveDelegates",
        Some(tasks::Refusal::Restore) => b"Restore",
        Some(tasks::Refusal::Read) => b"Read",
        Some(tasks::Refusal::Turn) => b"Turn",
        Some(tasks::Refusal::Funding) => b"Funding",
        Some(tasks::Refusal::HoldKind) => b"HoldKind",
        Some(tasks::Refusal::HoldTaken) => b"HoldTaken",
        Some(tasks::Refusal::Holds) => b"Holds",
        Some(tasks::Refusal::Llm { .. }) => b"Llm",
        None => b"unknown",
    }
}

#[must_use]
pub fn preparation(forge: &forge::Domain, context: &tasks::RunContext) -> landing::Preparation {
    let row = forge.landing(context.task);
    let live_child = prepare_delegate_state(context);
    if let Some(row) = row
        && row.landing.round.ending.is_some()
        && live_child.is_some()
    {
        return landing::Preparation::Running;
    }
    let members = match row {
        Some(row) => u32::try_from(row.landing.members.len()).expect("bounded members"),
        None => 0,
    };
    for word in &context.inbox {
        if let tasks::Party::Task(child) = word.from {
            if failure(context, child, &word.kind).is_some()
                || (word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job)
                    && forge::preparation::outcomes(&word.words, members).is_none())
            {
                return landing::Preparation::Failed;
            }
            if word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job)
                && match row {
                    Some(row) => row.landing.round.branch.is_empty(),
                    None => false,
                }
                && prepare::conflict_files(&word.words).is_some()
            {
                return landing::Preparation::Conflict;
            }
            if word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job) {
                return landing::Preparation::Idle;
            }
        }
    }
    if let Some(child) = live_child {
        return match child.phase {
            tasks::Phase::Held { .. } => landing::Preparation::Failed,
            tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Closing(_) => landing::Preparation::Running,
            tasks::Phase::Ended(_) => unreachable!("prepare child is live"),
        };
    }
    if kept_prepare(forge, context.task) { landing::Preparation::Idle } else { landing::Preparation::Absent }
}

#[must_use]
pub fn prepare_child(forge: &forge::Domain, landing: u64) -> Option<&jig_domain_contract::ops::DelegateState> {
    prepare_delegate_state(forge.procedure_context(landing)?)
}

fn prepare_delegate_state(task: &tasks::RunContext) -> Option<&jig_domain_contract::ops::DelegateState> {
    for child in task.delegates.iter().rev() {
        if child.executor == (tasks::Executor::Job { kind: forge::PREPARE_KIND }) {
            match child.phase {
                tasks::Phase::Held { .. }
                | tasks::Phase::Active(_)
                | tasks::Phase::Waiting
                | tasks::Phase::Closing(_) => {
                    return Some(child);
                }
                tasks::Phase::Ended(_) => {}
            }
        }
    }
    None
}

fn kept_prepare(forge: &forge::Domain, task: u64) -> bool {
    let Some(row) = forge.landing(task) else { return false };
    let Some(job) = &row.job else { return false };
    if job.round != row.landing.preparation || job.step.job != forge::history::Job::Prepare {
        return false;
    }
    if let Some(context) = forge.procedure_context(task)
        && let Some(phase) = delegate_phase(context, job.step.task)
    {
        match phase {
            tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                return false;
            }
            tasks::Phase::Ended(_) => {}
        }
    }
    match job.step.outcome {
        Some(
            forge::history::JobOutcome::Lost
            | forge::history::JobOutcome::Cancelled
            | forge::history::JobOutcome::Timeout
            | forge::history::JobOutcome::Failed { .. },
        ) => return false,
        Some(forge::history::JobOutcome::Done | forge::history::JobOutcome::Conflict) | None => {}
    }
    let mut admitted = job.members.iter();
    for (index, member) in row.landing.members.iter().enumerate() {
        if member.left.is_none()
            && member.landed.is_none()
            && member.candidate.is_none()
            && admitted.next().copied() != Some(u16::try_from(index).expect("bounded members"))
        {
            return false;
        }
    }
    if admitted.next().is_some() {
        return false;
    }
    let members = u32::try_from(row.landing.members.len()).expect("bounded members");
    let Some(outcomes) = forge::preparation::outcomes(&row.landing.round.failure, members) else { return false };
    for outcome in &outcomes {
        if job.members.contains(&outcome.member) {
            return true;
        }
    }
    false
}

pub fn prepare_delegate(
    forge: &forge::Domain,
    prepare_kind: Option<JobBound>,
    env: &Env<Limits>,
    task: u64,
    head_trailers: &[HeadTrailers],
) -> Result<Delegate, &'static [u8]> {
    let bound = prepare_kind.ok_or(b"prepare job kind 1 is not declared".as_slice())?;
    let request = prepare::request(forge, task, env.limits.forge.landing_members, head_trailers)
        .ok_or(b"landing round or repository cannot form its prepare request".as_slice())?;
    let context = forge.procedure_context(task).ok_or(b"landing task has no delegation context".as_slice())?;
    let spec = prepare::spec(&request, bound.spec)
        .ok_or(b"prepare specification exceeds its declared spec bytes".as_slice())?;
    Ok(job_delegate(context, forge::PREPARE_KIND, bound.result, prepare_job_spec(spec, &env.limits.forge)))
}

fn job_delegate(context: &tasks::RunContext, kind: u32, result: u32, job: tasks::JobSpec) -> Delegate {
    let mut authority = context.authority.clone();
    authority.tools.0 = 0;
    authority.budget.spend = 0;
    authority.delegation.kinds = Box::new([]);
    authority.delegation.tasks = 0;
    authority.delegation.depth = 0;
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind },
        spec: tasks::Spec {
            job: Some(Box::new(job)),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: result },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_core_vocabulary::people::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    }
}

fn push_delegate(
    forge: &forge::Domain,
    kind: Option<JobBound>,
    task: u64,
    candidate: skein_forge::api::Commit,
    base: skein_forge::api::Commit,
) -> Result<Delegate, &'static [u8]> {
    use forge::jobs::{self, Land, LandRequest};
    let bound = kind.ok_or(b"land job kind 10 is not declared".as_slice())?;
    let row = forge.landing(task).ok_or(b"the landing is absent".as_slice())?;
    let context = forge.procedure_context(task).ok_or(b"the landing has no delegation context".as_slice())?;
    let request = LandRequest {
        branch: row.landing.branch.clone(),
        tip: base,
        land: Land::Commit(temper_protocol_worker_wire::v1::Commit { commit: candidate }),
    };
    let bytes =
        jobs::land(bound.spec, &request).ok_or(b"land specification exceeds its declared spec bytes".as_slice())?;
    let job = tasks::JobSpec { bytes, deadline: bound.deadline, worker: None };
    Ok(job_delegate(context, forge::LAND_KIND, bound.result, job))
}

#[expect(clippy::manual_find, reason = "step code scans live delegates without a closure")]
fn land_child(context: &tasks::RunContext) -> Option<&jig_domain_contract::ops::DelegateState> {
    for child in &context.delegates {
        if child.executor == (tasks::Executor::Job { kind: forge::LAND_KIND }) {
            return Some(child);
        }
    }
    None
}

fn heard_push(row: &forge::LandingRow, context: &tasks::RunContext) -> forge::PushHearing {
    use forge::{LandingPush, PushHearing, jobs::LandAnswer};
    if !row.direct || row.landing.round.merges == 0 || row.landing.round.ending.is_some() {
        return PushHearing::Absent;
    }
    let Some(prefix) = proved_prefix(row) else { return PushHearing::Absent };
    if row.push.is_some() {
        return PushHearing::Absent;
    }
    if let Some(child) = land_child(context) {
        if let tasks::Phase::Held { why, .. } = child.phase {
            let mut reason = b"land job held".as_slice();
            for word in &context.inbox {
                if word.from == tasks::Party::Task(child.task)
                    && word.kind
                        == (tasks::MessageKind::Escalation { task: child.task, revision: child.revisions.hold })
                    && !word.words.is_empty()
                {
                    reason = &word.words;
                    break;
                }
            }
            let words = forge::text::fit(reason, forge::LANDING_PUSH_WORDS, b"...");
            let answer = if why == tasks::Hold::Failures(tasks::Class::Lost) {
                LandingPush::Lost(words)
            } else {
                LandingPush::Failed(words)
            };
            return PushHearing::Answer(answer);
        }
        return PushHearing::Running;
    }
    for word in &context.inbox {
        if let tasks::Party::Task(_) = word.from
            && word.kind == tasks::MessageKind::Result(tasks::ResultKind::Job)
        {
            let answer = match forge::jobs::landed(&word.words) {
                LandAnswer::Landed { commit } if prefix == commit => LandingPush::Landed,
                LandAnswer::Stale { .. } => LandingPush::Stale,
                LandAnswer::Landed { .. } | LandAnswer::Conflict { .. } | LandAnswer::Invalid => {
                    LandingPush::Failed(Box::from(b"invalid land job result".as_slice()))
                }
            };
            return PushHearing::Answer(answer);
        }
    }
    PushHearing::Absent
}

fn proved_prefix(row: &forge::LandingRow) -> Option<skein_forge::api::Commit> {
    row.landing.members.get(usize::from(landing::top(&row.landing)?))?.candidate
}

fn prepare_job_spec(bytes: Box<[u8]>, limits: &forge::Limits) -> tasks::JobSpec {
    const MIN_PREPARE_SECONDS: u32 = 600;
    tasks::JobSpec {
        bytes,
        deadline: Duration::from_secs(u64::from(limits.hook_ceiling_seconds().max(MIN_PREPARE_SECONDS))),
        worker: None,
    }
}

#[must_use]
pub fn prepare_workspace(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    project: u32,
) -> Option<RunWorkspace> {
    let request = prepare::request(forge, task, env.limits.forge.landing_members, &[])?;
    let row = forge.landing(task)?;
    let member = row.landing.members.first()?;
    let provider =
        skein_forge::api::Repository { forge: member.repository.forge, repository: member.repository.repository };
    forge.procedure_context(task)?;
    let repository = forge.repository(provider)?;
    if repository.name != request.repository {
        return None;
    }
    let mut branches = List::with_capacity(u32::try_from(request.members.len()).ok()?);
    for member in &request.members {
        branches.push(member.prefix.clone()).ok()?;
    }
    // Start from the request's immutable commit. Its members supply the writable prefixes.
    let item = forge.prepare_item(provider, branches.as_slice().first()?.clone(), request.from, task)?;
    let mut size = item.bytes;
    for branch in &branches {
        size = size.checked_add(skein_lib::len_u64(branch.len()))?;
    }
    let mut checkout = workspace_repository(item, None, Box::new([]))?;
    checkout.prefixes = branches.into_boxed();
    checkout.save = None;
    let workspace = ForgeWorkspace {
        files: None,
        documents: None,
        rerun: crate::workspace::rerun_bound(forge, project),
        hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
        repositories: Box::new([checkout]),
    };
    let mut writes = List::with_capacity(env.limits.forge.landing_members);
    let mut names = List::with_capacity(env.limits.forge.landing_members);
    for member in &request.members {
        let what = branch_what(&member.prefix, env.limits.forge.name_bytes)?;
        let name = forge::Name { forge: provider.forge, repository: provider.repository, what };
        let effect = crate::workspace::workspace_effect(connector, &env.limits, repository, &name.what)?;
        writes.push(authority::Write { held: authority::Writer::Ancestor, effect }).ok()?;
        names.push(name).ok()?;
    }
    Some(RunWorkspace {
        size: u32::try_from(size).ok()?,
        workspace,
        workstream: task,
        writes: writes.into_boxed(),
        names: names.into_boxed(),
        designs: Box::new([]),
        own_holds: Box::new([]),
    })
}

#[must_use]
pub fn failure(context: &tasks::RunContext, child: u64, kind: &tasks::MessageKind) -> Option<tasks::Class> {
    let task = delegate_state(context, child)?;
    if *kind != (tasks::MessageKind::Escalation { task: child, revision: task.revisions.hold }) {
        return None;
    }
    match task.phase {
        tasks::Phase::Held { why: tasks::Hold::Failures(class), .. } => Some(class),
        tasks::Phase::Held { .. }
        | tasks::Phase::Active(_)
        | tasks::Phase::Closing(_)
        | tasks::Phase::Waiting
        | tasks::Phase::Ended(_) => None,
    }
}

#[must_use]
pub fn delegate_phase(row: &tasks::RunContext, task: u64) -> Option<&tasks::Phase> {
    Some(&delegate_state(row, task)?.phase)
}

#[expect(clippy::manual_find, reason = "step code scans the admitted delegates without a closure")]
pub(crate) fn delegate_state(row: &tasks::RunContext, task: u64) -> Option<&jig_domain_contract::ops::DelegateState> {
    for child in &row.delegates {
        if child.task == task {
            return Some(child);
        }
    }
    None
}

use forge::routing::append;
use jig_domain_contract::procedures::{ProcedureStep, StepEnd};
use jig_domain_contract::{Connector, Up, procedures, topics};
use skein_lib::{Map, Queue, ReplyTo, Token, Wall};
use temper_engine_domain_boundary::routing::{Work, procedure_step, route_procedure};
/// The live phases that withdraw a landing's wake (domain/landing-liveness.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unavailable {
    Held,
    Closing,
}

impl Unavailable {
    #[must_use]
    pub const fn of(phase: &tasks::Phase) -> Option<Self> {
        match phase {
            tasks::Phase::Held { .. } => Some(Self::Held),
            tasks::Phase::Closing(_) => Some(Self::Closing),
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Ended(_) => None,
        }
    }
}

/// The landing routes keep one formation and the last unavailable phase for each live task.
#[derive(Hash, Debug)]
pub struct Flights {
    unavailable: Map<u64, Unavailable>,
    forming: Option<(u64, Option<tasks::Refusal>)>,
    judged: Option<Wall>,
}

impl Flights {
    #[must_use]
    pub fn new(tasks: u32) -> Self {
        Self { unavailable: Map::with_capacity(tasks), forming: None, judged: None }
    }

    pub fn restore_phase(&mut self, task: u64, phase: Unavailable) {
        self.unavailable.insert(task, phase).expect("one phase per restored live task");
    }

    pub fn begin(&mut self, number: u64) {
        self.forming = Some((number, None));
    }

    pub fn refused(&mut self, number: u64, why: tasks::Refusal) {
        if let Some((forming, reason)) = &mut self.forming
            && *forming == number
        {
            *reason = Some(why);
        }
    }

    pub fn completed(&mut self) -> Option<(u64, Option<tasks::Refusal>)> {
        self.forming.take()
    }

    pub fn judged(&mut self, wall: Wall) {
        self.judged = Some(wall);
    }
}

/// A saved task lifecycle can end a candidate's wait or release its parent
/// by delivering the parent's final gate result.
pub fn cohort_saved(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    task: &tasks::TaskRecord,
    out: &mut Queue<forge::Request>,
) {
    if let Some(change) = forge.change(task.number)
        && change.settling
        && (!live(&task.phase, task.placed) || kept_waits(forge, env, task.number, &task.waiting_on))
    {
        forge.set_settling(task.number, false, out);
    }
    if let tasks::Phase::Ended(_) = task.phase
        && let tasks::Party::Task(owner) = task.requester
        && let Some(row) = forge.change(owner)
        && let Some((child, forge_change::Delegate::Gate { number, head })) = row.delegate
        && child == task.number
    {
        release(forge, env, owner, Some((number, head)), out);
    }
}

pub fn release(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    task: u64,
    gate: Option<(u64, skein_forge::api::Commit)>,
    out: &mut Queue<forge::Request>,
) {
    let Some(row) = forge.change(task) else { return };
    let Some(owner) = forge.procedure_context(task) else { return };
    if live(&owner.phase, owner.placed)
        && forge::gates_settled(forge, row, gate, env.limits.forge.change_policy.gates)
        && !kept(forge, env, task)
    {
        forge.set_settling(task, true, out);
    }
}

pub fn wake_member(forge: &forge::Domain, connector_number: u16, work: &mut Queue<Work>, change: u64) {
    if let Some(task) = forge.landing_of(change) {
        route_procedure(work, connector_number, procedures::Up::Wake { task });
    }
}

pub fn lifecycle_saved(
    flights: &mut Flights,
    forge: &forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    task: &tasks::TaskRecord,
) {
    let ended = match task.phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => false,
    };
    let changed = match Unavailable::of(&task.phase) {
        Some(phase) => {
            let previous = flights.unavailable.insert(task.number, phase).expect("one phase per live task");
            previous != Some(phase)
        }
        None => {
            flights.unavailable.remove(&task.number);
            ended
        }
    };
    if !changed {
        return;
    }
    wake_member(forge, connector_number, work, task.number);
    if task.executor() == (tasks::Executor::Job { kind: forge::LAND_KIND })
        && let tasks::Party::Task(owner) = task.requester
        && forge.landing(owner).is_some()
    {
        route_procedure(work, connector_number, procedures::Up::Wake { task: owner });
    }
    if task.executor() == (tasks::Executor::Job { kind: forge::PREPARE_KIND })
        && let tasks::Party::Task(owner) = task.requester
        && forge.landing(owner).is_some()
    {
        let affected = match prepare_child(forge, owner) {
            Some(child) => child.task == task.number,
            // Jig removes an ended delegate before routing the terminal save.
            None => ended,
        };
        if affected {
            route_procedure(work, connector_number, procedures::Up::Wake { task: owner });
        }
    }
}

/// Retry an idle train from its stored time, not from the current queue window.
#[must_use]
pub fn refusal_deadline(flights: &Flights, forge: &forge::Domain) -> Option<Wall> {
    if forge.landing_held() {
        return None;
    }
    forge.forming_retry_after(flights.judged)
}

#[expect(clippy::too_many_arguments, reason = "the landing step carries the job declaration and head trailers")]
pub fn landing_decision(
    forge: &mut forge::Domain,
    connector_number: u16,
    job_kind: Option<JobBound>,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
    choice: landing::Decision,
    head_trailers: &[HeadTrailers],
) {
    let Some((connector, code, step)) = forge.offered_step(task) else {
        route_procedure(work, connector_number, procedures::Up::Wake { task });
        return;
    };
    if connector != connector_number || code != 3 {
        return;
    }
    forge.offered_landing(task);
    let waiting = ProcedureStep::new(StepEnd::Wait);
    let (mut decision, wake) = match choice {
        landing::Decision::Wait { until, on: _ } => {
            forge.wait_landing(&env.with(forge::Limits { waits: env.limits.waits, ..env.limits.forge }), task, until);
            (waiting, false)
        }
        landing::Decision::Finish => {
            let words = forge.landing_result_words(task, env.limits.tasks.result_bytes);
            (ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { raised: Box::new([]), words })), false)
        }
        landing::Decision::Cancel | landing::Decision::End(_) => {
            let reason = if let landing::Decision::End(cause) = choice {
                forge.landing_stuck_words(task, cause).expect("ending landing")
            } else {
                Box::new([])
            };
            route_procedure(
                work,
                connector_number,
                procedures::Up::Control {
                    reply: ReplyTo::new(Token::new(u64::MAX)),
                    by: tasks::Party::Deployment { project: forge.landing(task).expect("landing").landing.project },
                    control: procedures::Control::Cancel(tasks::Cancel { task, reason, grace: None, message: None }),
                },
            );
            (waiting, false)
        }
        landing::Decision::Prepare { .. } => {
            let decision = match prepare_delegate(forge, job_kind, env, task, head_trailers) {
                Ok(delegate) => delegate_job(delegate),
                Err(reason) => {
                    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
                    append(&mut words, b"prepare job: ");
                    append(&mut words, reason);
                    crate::hold_words::recovery(forge, task, &mut words);
                    hold(forge, connector_number, env, task, words.into_boxed())
                }
            };
            (decision, false)
        }
        landing::Decision::Push { candidate, base, .. } => {
            let decision = match push_delegate(forge, job_kind, task, candidate, base) {
                Ok(delegate) => {
                    forge.wait_landing(
                        &env.with(forge::Limits { waits: env.limits.waits, ..env.limits.forge }),
                        task,
                        None,
                    );
                    delegate_job(delegate)
                }
                Err(reason) => {
                    let branch = &forge.landing(task).expect("landing with a turn").landing.branch;
                    hold(forge, connector_number, env, task, forge::push_words(candidate, branch, reason))
                }
            };
            (decision, false)
        }
        landing::Decision::Hold(_) => {
            let words = forge.landing_hold_words(task).unwrap_or(Box::from(b"prepare job: failed".as_slice()));
            (hold(forge, connector_number, env, task, words), false)
        }
        landing::Decision::None
        | landing::Decision::Open
        | landing::Decision::Close
        | landing::Decision::Delete { .. }
        | landing::Decision::Record { .. }
        | landing::Decision::Landed { .. }
        | landing::Decision::Leave { .. }
        | landing::Decision::Judge { .. }
        | landing::Decision::Resolve { .. }
        | landing::Decision::Key { .. }
        | landing::Decision::Dispatch { .. }
        | landing::Decision::Retry { .. }
        | landing::Decision::Post { .. }
        | landing::Decision::Repair { .. }
        | landing::Decision::Proved
        | landing::Decision::Merge { .. }
        | landing::Decision::Stale => (waiting, true),
    };
    retire_land_job(forge, task, choice, &mut decision);
    work.push(procedure_step(connector, task, step, code, decision));
    if let landing::Decision::Finish | landing::Decision::Cancel | landing::Decision::End(_) = choice {
        wake_train_ready(forge, connector_number, work, env, task);
    } else if wake {
        route_procedure(work, connector_number, procedures::Up::Wake { task });
    }
}

fn delegate_job(delegate: Delegate) -> ProcedureStep {
    ProcedureStep {
        card: None,
        ops: Box::new([jig_domain_contract::ops::Op::Create {
            batch: jig_domain_contract::ops::Batch::Tasks(Box::new([delegate])),
        }]),
        ..ProcedureStep::new(StepEnd::Wait)
    }
}

fn retire_land_job(forge: &forge::Domain, task: u64, choice: landing::Decision, decision: &mut ProcedureStep) {
    if let Some(row) = forge.landing(task)
        && row.direct
        && (row.landing.round.ending.is_some()
            || choice == landing::Decision::Hold(landing::Hold::Turn)
            || choice == landing::Decision::Finish)
        && let Some(context) = forge.procedure_context(task)
        && let Some(child) = land_child(context)
    {
        if choice == landing::Decision::Finish {
            decision.end = StepEnd::Wait;
        }
        let count = u32::try_from(decision.ops.len()).expect("bounded procedure ops");
        let mut ops = List::with_capacity(count.saturating_add(1));
        for op in core::mem::replace(&mut decision.ops, Box::new([])) {
            ops.push(op).expect("landing step ops");
        }
        ops.push(jig_domain_contract::ops::Op::Cancel {
            task: child.task,
            reason: Box::from(b"the turn no longer waits for this push".as_slice()),
            grace: None,
        })
        .expect("one cancelled land job");
        decision.ops = ops.into_boxed();
    }
}

fn wake_train_ready(
    forge: &mut forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
) {
    for change in forge.waiting_after_landing(task, env.limits.forge.changes) {
        route_procedure(work, connector_number, procedures::Up::Wake { task: change });
    }
}

pub fn tell(
    forge: &forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
    member: u16,
    step: forge::LandingNews,
) {
    let Some((change, words)) = forge.landing_news_words(task, member, step) else { return };
    // Each member hears the same hold, even when they share a goal.
    let each = step == forge::LandingNews::Held;
    tell_member(forge, connector_number, work, env, change, &words, each);
}

pub fn tell_change(
    forge: &forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    change: u64,
    words: &[u8],
) {
    tell_member(forge, connector_number, work, env, change, words, false);
}

fn tell_member(
    forge: &forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    change: u64,
    words: &[u8],
    each: bool,
) {
    let Some(row) = forge.change(change) else { return };
    let Some(goal) = row.goal else { return };
    let words = forge::text::fit(words, skein_lib::usize_of(env.limits.tasks.message_bytes), b"...");
    work.push(Work::Connector(
        Connector(connector_number),
        Up::Topics(topics::Up::News {
            task: goal,
            subscription: 0,
            topic: 0,
            class: tasks::NewsClass::Kept,
            each,
            words,
        }),
    ));
}

#[expect(clippy::match_like_matches_macro, reason = "the foundation requires explicit matching")]
pub fn start_landing_step(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
) -> Option<forge::LandingHeard> {
    if forge.landing_held() {
        if let Some((connector, code, step)) = forge.offered_step(context.task) {
            work.push(procedure_step(connector, context.task, step, code, ProcedureStep::new(StepEnd::Wait)));
        }
        return None;
    }
    let task = context.task;
    let row = forge.landing(task)?;
    let released = if let landing::Phase::Held { .. } = row.landing.phase { true } else { false };
    let mut held = List::with_capacity(env.limits.forge.landing_members);
    let mut ended = List::with_capacity(env.limits.forge.landing_members);
    for member in &row.landing.members {
        if member.left.is_some() || member.landed.is_some() {
            continue;
        }
        if let Some(task) = forge.procedure_context(member.change) {
            match &task.phase {
                tasks::Phase::Held { .. } => {
                    held.push(forge::HeldMember { change: member.change, party: task.placed_person })
                        .expect("bounded members");
                }
                tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => {
                    ended.push(member.change).expect("bounded members");
                }
                tasks::Phase::Waiting | tasks::Phase::Active(_) => {}
            }
        } else {
            ended.push(member.change).expect("bounded members");
        }
    }
    let graph = dependencies(forge, env, row.landing.project);
    let push = heard_push(row, context);
    let prepare_inbox = if row.direct && row.landing.round.merges != 0 { [].as_slice() } else { &context.inbox };
    let heard = forge::LandingHeard {
        push,
        job: None,
        outcomes: prepare::outcomes(prepare_inbox, env.limits.forge.landing_members),
        dependencies: graph,
        held: held.into_boxed(),
        ended: ended.into_boxed(),
        failure: prepare::failure(prepare_inbox),
        preparation: Some(if row.direct && row.landing.round.merges != 0 {
            landing::Preparation::Idle
        } else {
            preparation(forge, context)
        }),
        released,
        cancelled: false,
        kept: Box::new([]),
    };
    Some(heard)
}

fn hold(forge: &forge::Domain, connector: u16, env: &Env<Limits>, task: u64, words: Box<[u8]>) -> ProcedureStep {
    crate::delegates::hold_decision(forge, connector, env, task, tasks::Hold::Procedure, words)
}

#[cfg(test)]
mod tests;
