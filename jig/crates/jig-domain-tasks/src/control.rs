//! Root-authorized changes to live tasks (domain/tasks/lifecycle-holds.md, section 1 and domain/tasks/changes.md).
//! The child keeps only current state; root owns durable call decisions and
//! commits every emitted save before any worker sees a control outcome.
use crate::compound::Staged;
use crate::domain::{Domain, entrance, publish, record, refused, task_mut};
use crate::{
    Active, Authority, Limits, MessageKind, Party, Phase, Refusal, Request, Spec, Stored, Tries, WakePolicy, Was, Word,
};
use alloc::boxed::Box;
pub use jig_domain_contract::ops::{AddressChange, Amend, Amendment, Cancel, Change, Tracking};
use skein_lib::{Env, Queue, ReplyTo};

pub use jig_domain_contract::procedures::{DependencyPlace, Fail, Release};

/// Shape accepted for a person task's address, as for its creation.
pub(crate) fn valid_address(address: crate::PersonAddress) -> bool {
    match address {
        crate::PersonAddress::Person(person) => person != 0,
        crate::PersonAddress::Role(_) => true,
    }
}

/// Check the owner kind and named revision before any part of the amendment changes.
pub fn address_admit(row: &crate::TaskRecord, addressed: &Option<AddressChange>) -> Result<(), Refusal> {
    match addressed {
        None => Ok(()),
        Some(change) => {
            match row.executor() {
                crate::Executor::Person(_) => {}
                crate::Executor::Agent { .. } | crate::Executor::Procedure { .. } | crate::Executor::Job { .. } => {
                    return Err(Refusal::Executor);
                }
            }
            if !valid_address(change.address) {
                return Err(Refusal::Executor);
            }
            if change.revision != row.revisions.person {
                return Err(Refusal::PersonRevision { revision: row.revisions.person });
            }
            Ok(())
        }
    }
}

/// Instruction replacements belong only to agents and must fit one whole amendment message.
pub fn instruction_admit(
    limits: &Limits,
    executor: crate::Executor,
    instructions: &Option<Box<[u8]>>,
) -> Result<(), Refusal> {
    match instructions {
        None => Ok(()),
        Some(instructions) => {
            if instructions.len() > skein_lib::length::usize_of(limits.message_bytes) {
                return Err(Refusal::Read);
            }
            match executor {
                crate::Executor::Agent { .. } => Ok(()),
                crate::Executor::Procedure { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => {
                    Err(Refusal::Executor)
                }
            }
        }
    }
}

/// A committed plan revision, kept outside the live arena for later reads.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct History {
    pub task: u64,
    pub revision: u64,
    pub by: Party,
    pub change: Change,
    pub reason: Box<[u8]>,
    pub proposal: Option<Box<crate::Proposal>>,
    pub at: skein_lib::Wall,
    pub amendment: Option<Box<AmendmentHistory>>,
}

/// Immutable settings before and after an admitted amendment.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Settings {
    pub tracked: Option<u32>,
    /// Exact person address and holder before or after the amendment.
    pub addressed: Option<crate::PersonAddress>,
    pub taken_by: Option<u64>,
    /// Exact task-owned override; absent means the configured charter default.
    pub instructions: Option<Box<[u8]>>,
    pub spec: Spec,
    pub wake: WakePolicy,
    pub wake_mark: bool,
    pub dependencies: Box<[u64]>,
    pub authority: Authority,
    /// The agent task's LLM choice before or after the amendment.
    pub llm: Option<crate::LlmChoice>,
    pub effort_names: Option<Box<[crate::SavedEffort]>>,
    pub name: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AmendmentHistory {
    pub before: Settings,
    pub after: Settings,
}

fn settings(task: &crate::TaskRecord) -> Settings {
    Settings {
        tracked: task.tracked,
        addressed: match task.executor() {
            crate::Executor::Person(address) => Some(address),
            crate::Executor::Agent { .. } | crate::Executor::Procedure { .. } | crate::Executor::Job { .. } => None,
        },
        taken_by: task.taken_by(),
        instructions: match task.instructions() {
            Some(words) => Some(Box::from(words)),
            None => None,
        },
        spec: task.spec.clone(),
        wake: task.wake,
        wake_mark: task.wake_mark,
        dependencies: task.dependencies.clone(),
        authority: task.authority.clone(),
        llm: task.llm().cloned(),
        effort_names: match task.effort_names() {
            Some(names) => Some(Box::from(names)),
            None => None,
        },
        name: task.name.clone(),
    }
}

/// Attempt and hold history (domain/tasks/lifecycle.md, 12.1 and 12.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AttemptRow {
    pub task: u64,
    pub attempt: u64,
    pub claimed: Option<skein_lib::Wall>,
    pub started: Option<skein_lib::Wall>,
    pub ended: Option<skein_lib::Wall>,
    pub end: Option<crate::EndKind>,
    pub phases: Option<u32>,
    pub sources: Option<RunSources>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OpenAttempt {
    pub attempt: u64,
    pub claimed: Option<skein_lib::Wall>,
    pub started: Option<skein_lib::Wall>,
    pub from: u64,
    pub end: Option<crate::EndKind>,
    pub sources: Option<RunSources>,
    pub guide_limit: u32,
}

pub const BUILD_BYTES: usize = 64;
pub const GUIDE_TEXT_BYTES: usize = 256;
pub const GUIDES: u32 = 64;

/// A guide read from a run's workspace (domain/tasks/lifecycle.md, 12.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Guide {
    pub workspace: Box<str>,
    pub commit: Box<str>,
    pub path: Box<str>,
    pub digest: [u8; 32],
    pub bytes: u32,
    pub whole: bool,
}

/// What a run was told from (domain/tasks/lifecycle.md, 12.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunSources {
    pub build: Box<str>,
    pub settings: u32,
    pub charters: u64,
    pub source: Box<[u8]>,
    pub guides: Option<Box<[Guide]>>,
}

/// Sources of the prepared run and its workspace's guide count bound.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ClaimSources {
    pub build: Box<str>,
    pub settings: u32,
    pub source: Box<[u8]>,
    pub guide_limit: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Held {
    pub was: Was,
    pub why: crate::Hold,
    pub source: Option<Box<crate::HoldSource>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldRow {
    pub task: u64,
    pub position: u64,
    pub held: Held,
    pub at: skein_lib::Wall,
}

pub(crate) fn history(
    domain: &mut Domain,
    number: u64,
    at: skein_lib::Wall,
    by: Party,
    change: Change,
    reason: &[u8],
    out: &mut Queue<Request>,
) {
    save_history(
        domain,
        History { task: number, revision: 0, by, change, reason: reason.into(), proposal: None, at, amendment: None },
        None,
        out,
    );
}

fn save_history(domain: &mut Domain, mut row: History, llm: Option<Box<crate::DecidedLlm>>, out: &mut Queue<Request>) {
    let task = task_mut(domain, row.task).expect("history task live");
    task.record.revision = task.record.revision.checked_add(1).expect("revision preflighted");
    row.revision = task.record.revision;
    let timeline = match row.change {
        Change::Amended => Some(crate::timeline::TimelineKind::Amended { actor: row.by }),
        Change::Released => Some(crate::timeline::TimelineKind::Released { actor: row.by }),
        Change::Cancelled
        | Change::Moved
        | Change::Proposed
        | Change::ProposalPassed
        | Change::ProposalAccepted
        | Change::ProposalRejected
        | Change::ProposalWithdrawn
        | Change::Concluded
        | Change::Made => None,
    };
    if let Some(kind) = timeline {
        crate::timeline::own(&mut task.record, row.at, kind, out);
    }
    crate::activity::append(
        &mut task.record,
        row.at,
        crate::Line::Decided { revision: row.revision, proposal: None, llm },
        out,
    );
    out.push(Request::Save { record: Stored::History(row) });
}

pub(crate) struct AmendPlan {
    pub(crate) funding: Option<(crate::Funder, u64)>,
    pub(crate) number: u64,
    pub(crate) message: u64,
    pub(crate) amendment: Amendment,
    pub(crate) llm_edit: LlmEdit,
    pub(crate) cadence: Option<crate::CadenceState>,
    pub(crate) binding: Option<crate::CharterBinding>,
    pub(crate) end_rules: Option<crate::SessionEnd>,
    pub(crate) changed: bool,
    pub(crate) person_changed: bool,
    pub(crate) attempt: Option<u64>,
    pub(crate) before: Settings,
    pub(crate) prepared: Option<crate::inbox::Prepared>,
    pub(crate) llm_changed: bool,
    pub(crate) release: Option<ReleasePlan>,
    pub(crate) waiting_on: Box<[u64]>,
    pub(crate) added: Box<[crate::Added]>,
    pub(crate) met: Option<u64>,
}

/// A replacement by meaning; an equal request retains the old choice and its tokens.
pub(crate) enum LlmEdit {
    Keep,
    Clear,
    Set(Box<[crate::SavedEffort]>),
}

impl LlmEdit {
    const fn replaces(&self) -> bool {
        match self {
            Self::Keep => false,
            Self::Clear | Self::Set(_) => true,
        }
    }
}

pub(crate) enum AmendmentOrigin {
    Ordinary,
    Standing(Option<crate::CharterBinding>),
}

#[expect(clippy::too_many_arguments, reason = "amend takes the core's reading and loaded dependency places")]
pub(crate) fn amend(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    change: Amend,
    places: &[DependencyPlace],
    reads_project: bool,
    origin: AmendmentOrigin,
    out: &mut Queue<Request>,
) {
    let number = change.task;
    let mut author = by;
    let binding = if let AmendmentOrigin::Standing(binding) = origin {
        let Some(row) = record(domain, number) else { return refused(to, Some(number), Refusal::Unknown, out) };
        if row.flags.ended_by != crate::EndedBy::Standing
            || !matches_person_requester(by, row.requester)
            || change.amendment.name.is_some()
        {
            return refused(to, Some(number), Refusal::State, out);
        }
        author = Party::Deployment { project: row.project };
        binding
    } else {
        None
    };
    if change.amendment.wake_mark.is_some() && record(domain, number).is_none() {
        match check_ended_mark(domain, &Staged::new(0), env, by, &change, places) {
            Ok(plan) => {
                force_result(domain, env, plan, out);
                out.push(Request::Done { reply_to: to });
            }
            Err(why) => refused(to, Some(number), why, out),
        }
        return;
    }
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    match check_amend_at(domain, &Staged::new(0), env, by, change, places, reads_project, binding) {
        Ok(plan) => {
            let held = if plan.binding.is_some() { Some(crate::settings::before(domain)) } else { None };
            apply_amend(domain, env, author, plan, out);
            if let Some(held) = held {
                crate::settings::released(domain, held, out);
            }
            out.push(Request::Done { reply_to: to });
        }
        Err(problem) => out.push(Request::Refused { reply_to: to, problem: *problem }),
    }
}

fn row_closing(phase: &Phase) -> bool {
    match phase {
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } => true,
        Phase::Waiting
        | Phase::Active(_)
        | Phase::Held { was: Was::Waiting | Was::Active(_), .. }
        | Phase::Ended(_) => false,
    }
}

/// Only an originating requester task may change a mark.
pub fn check_mark_requester(by: Party, requester: Party) -> Result<(), Refusal> {
    match by {
        Party::Task(_) if by == requester => Ok(()),
        Party::Task(_) | Party::Person(_) | Party::Deployment { .. } => Err(Refusal::NotRequester { requester }),
    }
}

pub(crate) struct ForceResult {
    pub(crate) requester: u64,
    message: u64,
}

fn result_message(inbox: &[Word], delegate: u64) -> Option<u64> {
    for word in inbox {
        if word.from == Party::Task(delegate) && word.kind.result().is_some() {
            return Some(word.number);
        }
    }
    None
}

impl Domain {
    /// Whether this delegate's result is still in its requester's inbox.
    #[must_use]
    pub fn has_delegate_result(&self, requester: u64, delegate: u64) -> bool {
        match record(self, requester) {
            Some(row) => result_message(&row.inbox, delegate).is_some(),
            None => false,
        }
    }
}

pub(crate) fn check_ended_mark(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    operation: &Amend,
    places: &[DependencyPlace],
) -> Result<ForceResult, Refusal> {
    if !domain.ready() {
        return Err(Refusal::NotReady);
    }
    if let Some(ended) = place(places, operation.task) {
        check_mark_requester(by, ended.requester)?;
    }
    if !operation.amendment.wake_mark_only() || operation.amendment.wake_mark != Some(true) {
        return Err(Refusal::Unknown);
    }
    let requester = match by {
        Party::Task(task) => task,
        Party::Person(_) | Party::Deployment { .. } => return Err(Refusal::Unknown),
    };
    let row = staged.record(domain, requester).ok_or(Refusal::Unknown)?;
    let message = result_message(row.inbox, operation.task).ok_or(Refusal::Unknown)?;
    if operation.amendment.reason.len() > skein_lib::length::usize_of(env.limits.message_bytes) {
        return Err(Refusal::Read);
    }
    Ok(ForceResult { requester, message })
}

pub(crate) fn force_result(domain: &mut Domain, env: &Env<Limits>, plan: ForceResult, out: &mut Queue<Request>) {
    let row = &mut task_mut(domain, plan.requester).expect("result requester live").record;
    for word in &mut row.inbox {
        if word.number == plan.message {
            if !word.forced {
                word.forced = true;
                let word = word.clone();
                publish(domain, env, plan.requester, out);
                match record(domain, plan.requester).expect("result requester live").executor() {
                    crate::Executor::Agent { .. } => {
                        crate::wake::after_message(domain, env, plan.requester, None, word, out);
                    }
                    crate::Executor::Procedure { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => {}
                }
            }
            return;
        }
    }
    unreachable!("force result checked against the current inbox");
}

/// Check the whole dependency list at every mutable phase (domain/tasks/lifecycle-endings.md, 1 and domain/tasks/changes.md).
pub(crate) fn check_amend(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    amendment: Amend,
    places: &[DependencyPlace],
    reads_project: bool,
) -> Result<AmendPlan, Box<crate::Problem>> {
    check_amend_at(domain, staged, env, by, amendment, places, reads_project, None)
}

#[expect(
    clippy::too_many_arguments,
    reason = "standing charter admission shares the ordinary amendment's whole preflight"
)]
fn check_amend_at(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    amendment: Amend,
    places: &[DependencyPlace],
    reads_project: bool,
    binding: Option<crate::CharterBinding>,
) -> Result<AmendPlan, Box<crate::Problem>> {
    let number = amendment.task;
    let mut plan = match check_amend_fields(domain, staged, env, by, amendment, binding) {
        Ok(plan) => plan,
        Err(why) => return Err(Box::new(crate::Problem::new(Some(number), why))),
    };
    let old = staged.record(domain, number).expect("amendment task checked");
    let dependencies = match &plan.amendment.dependencies {
        Some(dependencies) => &**dependencies,
        None => old.dependencies,
    };
    let mut omitted = skein_lib::List::with_capacity(env.limits.dependencies);
    for dependency in old.started_from() {
        if !crate::batch::contains(dependencies, *dependency) {
            omitted.push(*dependency).expect("marks bounded by dependencies");
        }
    }
    if !omitted.is_empty() {
        return Err(Box::new(crate::Problem::naming(Some(number), Refusal::Dependencies, omitted.as_slice())));
    }
    let mut waiting = skein_lib::List::with_capacity(env.limits.dependencies);
    let mut added = skein_lib::List::with_capacity(env.limits.dependencies);
    let mut pending = skein_lib::List::with_capacity(env.limits.dependencies);
    for dependency in dependencies {
        if crate::batch::contains(old.dependencies, *dependency) {
            if crate::batch::contains(old.waiting_on, *dependency) {
                waiting.push(*dependency).expect("dependency bound");
            }
            for entry in old.added {
                if entry.task == *dependency {
                    added.push(entry.clone()).expect("added subset bounded");
                    break;
                }
            }
            continue;
        }
        if record(domain, *dependency).is_none() && place(places, *dependency).is_none() {
            return Err(Box::new(crate::Problem::new(Some(*dependency), Refusal::Unknown)));
        }
        let reaching = Reaching { project: old.project, task: number, dependency: *dependency };
        if !dependency_reached(domain, staged, env, by, reaching, places, reads_project) {
            return Err(Box::new(crate::Problem::naming(Some(number), Refusal::Dependencies, &[*dependency])));
        }
        if record(domain, *dependency).is_some() {
            waiting.push(*dependency).expect("dependency bound");
            pending.push(*dependency).expect("pending adds bounded");
        } else {
            match place(places, *dependency).expect("loaded dependency checked").status {
                crate::Status::Done => {}
                how @ (crate::Status::Failed | crate::Status::Cancelled) => {
                    return Err(Box::new(crate::Problem::naming(
                        Some(number),
                        Refusal::DependencyEnded { how },
                        &[*dependency],
                    )));
                }
            }
        }
        added.push(crate::Added { task: *dependency, at: env.wall, by }).expect("added subset bounded");
    }
    if !old.waiting_on.is_empty() && waiting.is_empty() {
        for dependency in old.waiting_on {
            if !crate::batch::contains(dependencies, *dependency) {
                plan.met = Some(*dependency);
                break;
            }
        }
    }
    plan.waiting_on = waiting.into_boxed();
    plan.added = added.into_boxed();
    if let Err(problem) = crate::waits::check_added(domain, staged, &env.limits, number, pending.as_slice()) {
        return Err(Box::new(problem));
    }
    Ok(plan)
}

#[expect(clippy::manual_find, reason = "step code uses explicit bounded scans without closures")]
pub(crate) fn place(places: &[DependencyPlace], number: u64) -> Option<&DependencyPlace> {
    for row in places {
        if row.number == number {
            return Some(row);
        }
    }
    None
}

struct Reaching {
    project: u32,
    task: u64,
    dependency: u64,
}

/// Live reach stays as for a batch; ended reach follows stored requesters
/// (`domain/tasks/changes.md`).
fn dependency_reached(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    reaching: Reaching,
    places: &[DependencyPlace],
    reads_project: bool,
) -> bool {
    let Reaching { project, task, dependency } = reaching;
    if task == dependency {
        return true;
    }
    match by {
        Party::Person(_) => match record(domain, dependency) {
            Some(row) => row.project == project,
            None => match place(places, dependency) {
                Some(row) => row.project == project,
                None => false,
            },
        },
        Party::Task(amender) => {
            if let Some(row) = record(domain, dependency) {
                return reads_project && row.project == project
                    || below(domain, dependency, amender, env.limits.tasks, Reach::Dependency)
                    || match staged.record(domain, amender) {
                        Some(parent) => {
                            crate::batch::contains(&parent.delegates, dependency)
                                || staged.reference(domain, amender, dependency)
                        }
                        None => false,
                    };
            }
            let Some(parent) = staged.record(domain, amender) else { return false };
            if reads_project
                && let Some(row) = place(places, dependency)
                && row.project == project
            {
                return true;
            }
            if staged.reference(domain, amender, dependency) {
                return true;
            }
            let Some(holder) = record(domain, amender) else { return false };
            let mut next = dependency;
            for _ in 0..=env.limits.depth {
                if record(domain, next).is_some() {
                    return below(domain, next, amender, env.limits.tasks, Reach::Dependency);
                }
                let Some(row) = place(places, next) else { return false };
                if row.project != parent.project || row.root != holder.root || row.depth <= holder.depth {
                    return false;
                }
                match row.requester {
                    Party::Task(requester) => {
                        if requester == amender {
                            return true;
                        }
                        next = requester;
                    }
                    Party::Person(_) | Party::Deployment { .. } => return false,
                }
            }
            false
        }
        Party::Deployment { .. } => false,
    }
}

#[expect(clippy::too_many_lines, reason = "whole amendment preflight remains together")]
fn check_amend_fields(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    amendment: Amend,
    binding: Option<crate::CharterBinding>,
) -> Result<AmendPlan, Refusal> {
    let Amend { task: number, message, stop_run, amendment, funder } = amendment;
    let mut amendment = *amendment;
    if !domain.ready() {
        return Err(Refusal::NotReady);
    }
    if record(domain, number).is_none() {
        return Err(Refusal::Unknown);
    }
    let old = staged.record(domain, number).ok_or(Refusal::Unknown)?;
    if amendment.wake_mark.is_some() {
        check_mark_requester(by, old.requester)?;
    }
    if !allowed(domain, number, by, env.limits.tasks) {
        return Err(Refusal::Reference);
    }
    if let Some(name) = &amendment.name {
        if !matches_person_requester(by, old.requester) {
            return Err(Refusal::NotStanding);
        }
        if jig_domain_contract::ops::task_name_rule(name) != Ok(None) {
            return Err(Refusal::Spec);
        }
    }
    let cadence = match amendment.cadence {
        Some(cadence) => {
            match by {
                Party::Person(_) if cadence.fits(old.flags.ended_by) => {}
                Party::Person(_) | Party::Task(_) | Party::Deployment { .. } => return Err(Refusal::Cadence),
            }
            if old.cadence.is_none() && !crate::inbox::room_staged(domain, staged, &env.limits, number, 1, 0) {
                return Err(Refusal::Busy);
            }
            Some(crate::CadenceState { cadence, last_turn: env.wall })
        }
        None => None,
    };
    if crate::batch::matches_job(old.executor) && !amendment.wake_mark_only() {
        return Err(Refusal::Executor);
    }
    if let Some(Tracking::Tracked { .. }) = amendment.tracked
        && old.tracked.is_none()
        && let Err(why) = staged.goals(domain, old.project, &env.limits)
    {
        return Err(why);
    }
    let releasing = match old.phase {
        Phase::Held { .. } => amendment.release == Some(old.revisions.hold),
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    };
    if releasing {
        match old.phase {
            Phase::Held { why: crate::Hold::Uncertain { .. }, .. } => {
                return Err(Refusal::AuthorityShape);
            }
            Phase::Held { .. } | Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {}
        }
        if old.revision.checked_add(2).is_none() {
            return Err(Refusal::State);
        }
    }
    let mutable = match old.phase {
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => true,
        Phase::Held { was: Was::Closing(crate::Closing { ending: crate::Ending::Done(_), .. }), .. } => {
            funder.is_none() && drops_failed_dependencies(domain, old.dependencies, &amendment)
        }
        Phase::Closing(_)
        | Phase::Held {
            was:
                Was::Closing(crate::Closing {
                    ending: crate::Ending::Failed { .. } | crate::Ending::Cancelled { .. }, ..
                }),
            ..
        }
        | Phase::Ended(_) => false,
    };
    if !(mutable || amendment.wake_mark_only() && row_closing(&old.phase)) {
        return Err(Refusal::State);
    }
    if old.revision == u64::MAX || message == 0 || message <= old.last_message {
        return Err(Refusal::Read);
    }
    if amendment.reason.len() > skein_lib::length::usize_of(env.limits.message_bytes) {
        return Err(Refusal::Read);
    }
    Staged::address(&old, amendment.addressed.as_ref())?;
    instruction_admit(&env.limits, old.executor, &amendment.instructions)?;
    if let Some(spec) = &amendment.spec
        && (!crate::batch::valid_spec(&env.limits, spec) || !spec.inputs.is_empty() || spec.asks != old.spec.asks)
    {
        return Err(Refusal::Spec);
    }
    if let Some(wake) = &amendment.wake
        && !crate::wake::valid(wake)
    {
        return Err(Refusal::Spec);
    }
    if let Some(dependencies) = &amendment.dependencies {
        if crate::gathering::executor(old.executor) && !dependencies.is_empty() {
            return Err(Refusal::Contract);
        }
        if dependencies.len() > skein_lib::length::usize_of(env.limits.dependencies) {
            return Err(Refusal::Dependencies);
        }
        for (at, dependency) in dependencies.iter().enumerate() {
            for earlier in dependencies.iter().take(at) {
                if earlier == dependency {
                    return Err(Refusal::Dependencies);
                }
            }
        }
    }
    if let Some(authority) = &amendment.authority {
        if !crate::batch::valid_authority(&env.limits, authority) {
            return Err(Refusal::AuthorityShape);
        }
        if funder.unwrap_or(old.funder) == old.funder && !staged.can_resize(domain, number, authority.budget.spend) {
            return Err(Refusal::Funding);
        }
    } else if stop_run {
        return Err(Refusal::State);
    }
    if let Some(choice) = &mut amendment.llm
        && choice.named_later().is_none()
    {
        choice.later = None;
    }
    let llm_edit = check_llm(domain, &old, &amendment, binding.as_ref())?;
    let funding = match funder {
        Some(destination) if destination != old.funder => {
            let budget = match &amendment.authority {
                Some(authority) => authority.budget.spend,
                None => old.numbers.budget,
            };
            crate::funders::refunding::check(domain, staged, number, destination, budget, None)?;
            Some((destination, budget))
        }
        Some(_) | None => None,
    };
    let spec_changed = match &amendment.spec {
        Some(spec) => spec != old.spec,
        None => false,
    };
    let dependencies_changed = match &amendment.dependencies {
        Some(dependencies) => dependencies.as_ref() != old.dependencies,
        None => false,
    };
    let instructions_changed = match &amendment.instructions {
        Some(instructions) => old.instructions != Some(instructions.as_ref()),
        None => false,
    };
    let end_rules = if old.flags.ended_by == crate::EndedBy::Standing
        && (binding.is_some() || instructions_changed || matches_new_words(amendment.spec.as_ref(), old.spec))
    {
        Some(crate::SessionEnd::Rules)
    } else {
        None
    };
    let changed = binding.is_some()
        || cadence.is_some()
        || spec_changed
        || instructions_changed
        || dependencies_changed
        || match &amendment.wake {
            Some(wake) => *wake != old.wake,
            None => false,
        }
        || match &amendment.authority {
            Some(authority) => authority != old.authority,
            None => false,
        }
        || match &amendment.llm {
            Some(llm) => llm_edit.replaces() || crate::llm::replaces_account(old.kept_account, llm),
            None => false,
        };
    let address_changed = match amendment.addressed {
        Some(change) => {
            old.executor != crate::Executor::Person(change.address) || old.taken_by.is_some() || old.person_offered
        }
        None => false,
    };
    if !address_changed {
        amendment.addressed = None;
    }
    let person_changed = match old.executor {
        crate::Executor::Person(_) => spec_changed || dependencies_changed || address_changed,
        crate::Executor::Agent { .. } | crate::Executor::Procedure { .. } | crate::Executor::Job { .. } => false,
    };
    if (changed && old.revisions.spec == u64::MAX) || (person_changed && old.revisions.person == u64::MAX) {
        return Err(Refusal::State);
    }
    let attempt = if stop_run { crate::run::run_attempt(&old.phase) } else { None };
    let llm_changed = old.flags.conversation && crate::run::run_attempt(&old.phase).is_some() && llm_edit.replaces();
    let name_only = amendment.name.is_some()
        && amendment.spec_fields_omitted()
        && amendment.tracked.is_none()
        && amendment.release.is_none();
    let llm_only = old.flags.conversation
        && amendment.llm.is_some()
        && amendment.tracked.is_none()
        && amendment.addressed.is_none()
        && amendment.instructions.is_none()
        && amendment.release.is_none()
        && amendment.spec.is_none()
        && amendment.wake.is_none()
        && amendment.dependencies.is_none()
        && amendment.authority.is_none();
    let next_revision = old.revision.checked_add(1).expect("revision preflighted");
    let word = Word {
        forced: false,
        number: message,
        from: by,
        kind: MessageKind::Amendment { revision: next_revision },
        words: match &amendment.instructions {
            Some(instructions) => instructions.clone(),
            None => amendment.reason.clone(),
        },
        at: env.wall,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    };
    let before = old.settings();
    let release = if releasing {
        Some(check_release_with_authority(
            domain,
            staged,
            env,
            by,
            Release { task: number, revision: None, again: None, message: None },
            amendment.authority.as_ref(),
        )?)
    } else {
        None
    };
    let prepared = if name_only || llm_only || amendment.wake_mark_only() {
        None
    } else {
        Some(
            crate::inbox::prepare_staged(domain, staged, &env.limits, number, word, crate::inbox::Admission::Merged)
                .expect("authenticated amendment has a merged inbox slot"),
        )
    };
    if let Some((_, budget)) = funding
        && let Some(authority) = &mut amendment.authority
    {
        let spent = crate::funders::total(old.numbers).expect("refunding checked spend");
        authority.budget.spend = budget.saturating_sub(spent);
    }
    Ok(AmendPlan {
        funding,
        number,
        message,
        amendment,
        llm_edit,
        cadence,
        binding,
        end_rules,
        changed,
        person_changed,
        attempt,
        before,
        prepared,
        llm_changed,
        release,
        waiting_on: Box::new([]),
        added: Box::new([]),
        met: None,
    })
}

fn matches_new_words(spec: Option<&Spec>, old: &Spec) -> bool {
    match spec {
        Some(spec) => spec.words != old.words,
        None => false,
    }
}

fn matches_person_requester(by: Party, requester: Party) -> bool {
    match by {
        Party::Person(_) => by == requester,
        Party::Task(_) | Party::Deployment { .. } => false,
    }
}

/// A held success can drop its failed prerequisites without changing the saved closing.
fn drops_failed_dependencies(domain: &Domain, before: &[u64], amendment: &Amendment) -> bool {
    let Some(mut remaining) = amendment.dependencies.as_deref() else { return false };
    if remaining.len() >= before.len()
        || amendment.tracked.is_some()
        || amendment.addressed.is_some()
        || amendment.instructions.is_some()
        || amendment.spec.is_some()
        || amendment.wake.is_some()
        || amendment.authority.is_some()
        || amendment.llm.is_some()
        || amendment.name.is_some()
        || amendment.cadence.is_some()
    {
        return false;
    }
    for &dependency in before {
        match remaining.split_first() {
            Some((&next, rest)) if next == dependency => remaining = rest,
            Some(_) | None => {
                if !ended_unsuccessfully(domain, dependency) {
                    return false;
                }
            }
        }
    }
    remaining.is_empty()
}

/// A new choice is checked as a batch's is, against the task's resulting authority; a kept one
/// again when the amendment changes the authority's models (domain/tasks/changes.md). It is for
/// the next run: the run in flight keeps its own models.
fn check_llm(
    domain: &Domain,
    old: &crate::CompoundTask<'_>,
    amendment: &Amendment,
    binding: Option<&crate::CharterBinding>,
) -> Result<LlmEdit, Refusal> {
    use crate::llm::{ChoiceSource, check};

    let authority = amendment.authority.as_ref().unwrap_or(old.authority);
    let (executor, revision) = match binding {
        Some(binding) => (crate::Executor::Agent { charter: binding.charter }, domain.newest()),
        None => (old.executor, old.settings.task),
    };
    if let Some(choice) = &amendment.llm {
        check(domain, executor, revision, authority, Some(choice), ChoiceSource::Fresh)?;
        let crate::Executor::Agent { .. } = executor else { return Ok(LlmEdit::Keep) };
        if !choice.names_member_or_account() {
            return if old.llm.is_some() { Ok(LlmEdit::Clear) } else { Ok(LlmEdit::Keep) };
        }
        let names = crate::llm::bind(domain, choice);
        if let (Some(kept), Some(kept_names)) = (old.llm, old.effort_names)
            && crate::llm::same_choice(kept, kept_names, choice, &names)
        {
            return Ok(LlmEdit::Keep);
        }
        return Ok(LlmEdit::Set(names));
    }
    if binding.is_some() || authority.models != old.authority.models || old.llm.is_none() {
        check(domain, executor, revision, authority, old.llm, ChoiceSource::Kept(old.effort_names))?;
    }
    Ok(LlmEdit::Keep)
}

#[expect(clippy::too_many_lines, reason = "one committed amendment applies its fields, queue transition and history")]
pub(crate) fn apply_amend(
    domain: &mut Domain,
    env: &Env<Limits>,
    by: Party,
    plan: AmendPlan,
    out: &mut Queue<Request>,
) {
    let AmendPlan {
        funding,
        number,
        message,
        mut amendment,
        llm_edit,
        cadence,
        binding,
        end_rules,
        changed,
        person_changed,
        attempt,
        before,
        prepared,
        llm_changed,
        release,
        waiting_on,
        added,
        met,
    } = plan;
    if amendment.wake_mark_only() {
        let task = task_mut(domain, number).expect("mark amendment target live");
        task.record.wake_mark = amendment.wake_mark.expect("mark-only amendment");
        let after = settings(&task.record);
        save_history(
            domain,
            History {
                task: number,
                revision: 0,
                by,
                change: Change::Amended,
                reason: amendment.reason,
                proposal: None,
                at: env.wall,
                amendment: Some(Box::new(AmendmentHistory { before, after })),
            },
            None,
            out,
        );
        publish(domain, env, number, out);
        return;
    }
    if let Some((destination, budget)) = funding {
        crate::funders::refunding::apply(domain, env, number, destination, budget, out);
        if let Some(authority) = &mut amendment.authority {
            authority.budget.spend = record(domain, number).expect("amendment live").numbers.budget;
        }
    }
    if let Some(authority) = &amendment.authority
        && authority.budget.spend != record(domain, number).expect("amendment task live").numbers.budget
    {
        crate::funders::resize(domain, env, number, authority.budget.spend, out);
    }
    let was_kept = crate::run::ends::kept(domain, number).blocks_claims();
    let was_queued = crate::holds::queued(domain, record(domain, number).expect("amendment task live"));
    let question = crate::run::ends::question_at(domain, number);
    let newest = domain.newest();
    let moved = if let Some(binding) = binding {
        let row = record(domain, number).expect("standing task live");
        let (project, previous) = (row.project, row.charters);
        let revision = domain.newest_project_charters(project);
        let task = task_mut(domain, number).expect("standing task live");
        crate::settings_moves::advance(&mut task.record, newest, env, out);
        task.record.charters = revision;
        let agent = task.record.agent_mut().expect("standing task is an agent");
        agent.charter = binding.charter;
        agent.scope = Some(binding.scope);
        Some((project, previous, revision))
    } else {
        None
    };
    let task = task_mut(domain, number).expect("amendment task live");
    if let Some(end) = end_rules
        && moved.is_none()
    {
        crate::session::end(&mut task.record, env.wall, end, out);
    }
    if let Some(tracked) = amendment.tracked {
        task.record.tracked = match tracked {
            Tracking::Tracked { priority } => Some(priority),
            Tracking::Untracked => None,
        };
    }
    if let Some(change) = amendment.addressed {
        crate::person::readdress(task, env, change.address);
    }
    if let Some(instructions) = amendment.instructions {
        if task.record.flags.ended_by != crate::EndedBy::Standing {
            crate::session::end(&mut task.record, env.wall, crate::SessionEnd::Rules, out);
        }
        task.record.agent_mut().expect("instructions admitted for an agent").instructions = Some(instructions);
    }
    if let Some(cadence) = cadence {
        task.record.agent_mut().expect("cadence admitted for a standing agent").cadence = Some(cadence);
    }
    let replaced_choice = llm_edit.replaces();
    if let Some(llm) = amendment.llm
        && let Some(agent) = task.record.agent_mut()
    {
        if crate::llm::replaces_account(agent.kept_account, &llm) {
            agent.kept_account = None;
        }
        match llm_edit {
            LlmEdit::Keep => {}
            LlmEdit::Clear => {
                agent.llm = None;
                agent.effort_names = None;
            }
            LlmEdit::Set(names) => {
                agent.llm = Some(llm);
                agent.effort_names = Some(names);
            }
        }
        agent.llm_changed |= llm_changed;
    }
    if let Some(name) = amendment.name {
        task.record.name = Some(name);
    }
    if let Some(spec) = amendment.spec {
        task.record.spec = spec;
    }
    if let Some(wake) = amendment.wake {
        task.record.wake = wake;
    }
    if let Some(mark) = amendment.wake_mark {
        task.record.wake_mark = mark;
    }
    if let Some(dependencies) = amendment.dependencies {
        task.record.dependencies = dependencies;
    }
    task.record.waiting_on = waiting_on;
    task.record.added = added;
    if let Some(authority) = amendment.authority {
        task.record.authority = authority;
    }
    if changed {
        task.record.revisions.spec = task.record.revisions.spec.checked_add(1).expect("spec revision preflighted");
    }
    if person_changed {
        task.record.revisions.person =
            task.record.revisions.person.checked_add(1).expect("person revision preflighted");
    }
    task.record.last_message = message;
    let wake = if let Some(prepared) = prepared {
        task.record.inbox = prepared.inbox;
        crate::activity::message(&mut task.record, &prepared.activity_word, env.limits.inbox_messages, out);
        Some((prepared.previous, prepared.word))
    } else {
        None
    };
    if attempt.is_some() {
        task.record.run_mut().expect("amendment stops a hosted attempt").narrowing = true;
        task.record.due_reason = crate::Why::Narrowed;
    }
    task.record.phase = crate::run::ends::for_question(&task.record, question)
        .amended(task.record.executor(), task.record.phase.clone());
    if let Some((project, previous, revision)) = moved
        && previous != revision
    {
        crate::project_charters::forget(domain, project, previous, out);
        crate::project_charters::retain(domain, project, revision);
    }
    let queued = crate::holds::queued(domain, record(domain, number).expect("amendment task live"));
    if was_queued && !queued {
        crate::holds::leave(domain, number);
    }
    let row = record(domain, number).expect("amendment task live");
    let after = settings(row);
    let llm = if replaced_choice { Some(crate::llm::decided_choice(domain, row)) } else { None };
    save_history(
        domain,
        History {
            task: number,
            revision: 0,
            by,
            change: Change::Amended,
            reason: amendment.reason,
            proposal: None,
            at: env.wall,
            amendment: Some(Box::new(AmendmentHistory { before, after })),
        },
        llm,
        out,
    );
    crate::closing::prune_stubs(domain, env, out);
    if !was_queued && queued {
        crate::holds::back(domain, env, number, out);
    } else {
        publish(domain, env, number, out);
    }
    if let Some(attempt) = attempt {
        out.push(Request::Stop { task: number, attempt });
    } else if let Some((previous, word)) = wake {
        crate::wake::received(domain, env, number, previous, word, out);
    }
    if was_kept && let Some(dependency) = met {
        out.push(Request::MetDue { task: number, dependency, removed: true, by });
    }
    if let Some(release) = release {
        apply_release(domain, env, by, release, out);
    }
    if cadence.is_some() {
        crate::cadence::arm(domain, env, number);
    }
    crate::closer::take_available(domain, env, number, out);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Control,
    Dependency,
}

// A dependency names a wait, not a control target, and keeps the full ancestry walk.
fn below(domain: &Domain, mut number: u64, ancestor: u64, bound: u32, reach: Reach) -> bool {
    for distance in 0..bound {
        let Some(task) = record(domain, number) else { return false };
        if number == ancestor {
            return true;
        }
        if reach == Reach::Control && distance > 1 && crate::gathering::executor(task.executor()) {
            return false;
        }
        match task.requester {
            Party::Task(parent) => number = parent,
            Party::Person(_) | Party::Deployment { .. } => return false,
        }
    }
    false
}

pub(crate) fn allowed(domain: &Domain, number: u64, by: Party, bound: u32) -> bool {
    match by {
        Party::Task(task) => task != number && below(domain, number, task, bound, Reach::Control),
        Party::Person(person) => person != 0,
        Party::Deployment { .. } => false,
    }
}

impl Domain {
    /// For an admitted task control target, the gathering whose authority and funds
    /// a widening through it uses (jig/docs/design/domain/tasks/gatherings.md, 6).
    #[must_use]
    pub fn amendment_gathering(&self, task: u64, by: u64) -> Option<&crate::TaskRecord> {
        let gathering = crate::gathering::requester(self, task)?;
        if gathering.number == by { None } else { Some(gathering) }
    }

    /// Whether the run's task has control standing over this live task.
    #[must_use]
    pub fn may_control_task(&self, task: u64, by: u64, bound: u32) -> bool {
        allowed(self, task, Party::Task(by), bound)
    }
}

fn control_entrance(
    domain: &Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    number: u64,
    cancelling: bool,
    revision: Option<u64>,
) -> Result<ReplyTo, (ReplyTo, Refusal)> {
    let to = match entrance(domain, to, number) {
        Err((to, Refusal::Unknown)) if revision.is_some() => return Err((to, Refusal::HoldRevision { revision: 0 })),
        entrance => entrance?,
    };
    let task = record(domain, number).expect("control entrance checked task");
    let permitted = match by {
        Party::Deployment { project } => task.project == project,
        Party::Task(_) | Party::Person(_) => allowed(domain, number, by, env.limits.tasks),
    };
    if !permitted {
        return Err((to, Refusal::Reference));
    }
    if let Err(why) = release_revision(&task.phase, task.revisions.hold, revision) {
        return Err((to, why));
    }
    if !cancelling
        && let Party::Deployment { .. } = by
        && !own_hold(task)
        && !connector_resource_hold(task)
    {
        return Err((to, Refusal::Reference));
    }
    Ok(to)
}

// A connector can lift an unavailable resource account, but not a placed hold
// (`jig/docs/design/domain/tasks/changes.md`, *Who may*).
fn connector_resource_hold(task: &crate::TaskRecord) -> bool {
    if task.placed.is_some() {
        return false;
    }
    if let Phase::Held { why: crate::Hold::ResourceUnavailable, source: Some(source), .. } = &task.phase
        && let crate::HoldSource::Account { .. } = source.as_ref()
    {
        return true;
    }
    false
}

// A procedure's own hold, which its connector may find gone (jig/docs/design/domain/tasks/changes.md).
fn own_hold(task: &crate::TaskRecord) -> bool {
    match task.executor() {
        crate::Executor::Procedure { .. } => {}
        crate::Executor::Agent { .. } | crate::Executor::Job { .. } | crate::Executor::Person(_) => return false,
    }
    if task.placed.is_some() {
        return false;
    }
    match task.phase {
        Phase::Held { why, .. } => match why {
            crate::Hold::Procedure | crate::Hold::EffectFailed | crate::Hold::Stalled | crate::Hold::Budget => true,
            crate::Hold::Exceeded(_)
            | crate::Hold::Failures(_)
            | crate::Hold::Dependency(_)
            | crate::Hold::Stopped
            | crate::Hold::Placed { .. }
            | crate::Hold::Drift
            | crate::Hold::Effects
            | crate::Hold::Uncertain { .. }
            | crate::Hold::Deadline
            | crate::Hold::HoldsWaited
            | crate::Hold::ResourceUnavailable
            | crate::Hold::ResourceAccess
            | crate::Hold::PoolLost { .. }
            | crate::Hold::Circle
            | crate::Hold::Waited => false,
        },
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    }
}

pub(crate) fn cancel(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    operation: Cancel,
    out: &mut Queue<Request>,
) {
    let number = operation.task;
    let to = match control_entrance(domain, env, to, by, number, true, None) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    match check_cancel(domain, &Staged::new(0), env, by, operation) {
        Ok(plan) => apply_cancel(domain, env, by, plan, out),
        Err(problem) => return out.push(Request::Refused { reply_to: to, problem: *problem }),
    }
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn fail(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    operation: Fail,
    out: &mut Queue<Request>,
) {
    let number = operation.task;
    let to = match control_entrance(domain, env, to, by, number, true, None) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    match by {
        Party::Person(_) => return refused(to, Some(number), Refusal::Reference, out),
        Party::Deployment { .. } | Party::Task(_) => {}
    }
    let row = record(domain, number).expect("control entrance checked task");
    if !crate::grace::mutable(&row.phase) {
        return refused(to, Some(number), Refusal::State, out);
    }
    let reason = crate::failed::bounded(&[&operation.reason], &env.limits);
    let ending = crate::Ending::Failed { reason: reason.clone() };
    crate::closing::end_tree(domain, env, number, by, &reason, Some(ending), out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn release(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    operation: Release,
    out: &mut Queue<Request>,
) {
    release_with_reason(domain, env, to, by, operation, crate::Why::Released, out);
}

pub(crate) fn measure(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    task: u64,
    out: &mut Queue<Request>,
) {
    let operation = Release { task, revision: None, again: None, message: None };
    release_with_reason(domain, env, to, by, operation, crate::Why::Measured, out);
}

fn release_with_reason(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: Party,
    operation: Release,
    reason: crate::Why,
    out: &mut Queue<Request>,
) {
    let number = operation.task;
    let to = match control_entrance(domain, env, to, by, number, false, operation.revision) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    if reason == crate::Why::Measured
        && !record(domain, number).expect("control entrance checked task").offers_measure()
    {
        return refused(to, Some(number), Refusal::State, out);
    }
    match check_release(domain, &Staged::new(0), env, by, operation) {
        Ok(mut plan) => {
            plan.why = reason;
            apply_release(domain, env, by, plan, out);
        }
        Err(why) => {
            let problem = release_problem(domain, &Staged::new(0), &env.limits, number, by, why);
            if why == Refusal::Busy {
                let capacity = match problem.capacity {
                    Some(capacity) => capacity,
                    None => crate::Capacity {
                        project: Some(record(domain, number).expect("release task live").project),
                        by,
                        action: crate::CapacityAction::Release,
                        cause: crate::capacity::inbox(number, &env.limits),
                    },
                };
                domain.remember_capacity(env.wall, capacity);
            }
            return out.push(Request::Refused { reply_to: to, problem });
        }
    }
    out.push(Request::Done { reply_to: to });
}

impl crate::TaskRecord {
    /// Whether a hold on this task may be measured instead of released.
    #[must_use]
    pub fn offers_measure(&self) -> bool {
        if self.placed.is_some() {
            return false;
        }
        match self.executor() {
            crate::Executor::Procedure { .. } => {}
            crate::Executor::Agent { .. } | crate::Executor::Job { .. } | crate::Executor::Person(_) => return false,
        }
        match self.phase {
            Phase::Held { why: crate::Hold::Placed { .. } | crate::Hold::Uncertain { .. }, .. } => false,
            Phase::Held { .. } | Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => true,
        }
    }
}

pub(crate) struct ReleasePlan {
    pub(crate) why: crate::Why,
    pub(crate) placed: Option<Box<crate::placed::ReleaseChanges>>,
    pub(crate) number: u64,
    pub(crate) entry: Option<u64>,
    pub(crate) again: Option<bool>,
    pub(crate) notice: Option<crate::inbox::Prepared>,
    pub(crate) next: Phase,
}

pub(crate) fn check_release(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    operation: Release,
) -> Result<ReleasePlan, Refusal> {
    check_release_with_authority(domain, staged, env, by, operation, None)
}

fn release_revision(phase: &Phase, current: u64, revision: Option<u64>) -> Result<(), Refusal> {
    let Some(expected) = revision else { return Ok(()) };
    match phase {
        Phase::Held { .. } if current == expected => Ok(()),
        Phase::Held { .. } => Err(Refusal::HoldRevision { revision: current }),
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {
            Err(Refusal::HoldRevision { revision: 0 })
        }
    }
}

fn check_release_with_authority(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    operation: Release,
    authority: Option<&Authority>,
) -> Result<ReleasePlan, Refusal> {
    let Release { task: number, revision, again, message } = operation;
    let task = staged.record(domain, number).ok_or(Refusal::Unknown)?;
    release_revision(&task.phase, task.revisions.hold, revision)?;
    if task.revision == u64::MAX {
        return Err(Refusal::State);
    }
    let placed = crate::placed::check_release(domain, staged, &env.limits, number, by)?;
    let entry = match task.phase {
        Phase::Held { why: crate::Hold::Uncertain { entry }, .. } => Some(entry),
        Phase::Held { .. } | Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
    };
    if entry.is_some() != again.is_some() {
        return Err(Refusal::AuthorityShape);
    }
    let notice = if again == Some(false) {
        let Some(message) = message else { return Err(Refusal::AuthorityShape) };
        if message == 0 || message <= task.last_message {
            return Err(Refusal::Read);
        }
        let word = Word {
            forced: false,
            number: message,
            from: by,
            kind: MessageKind::EffectNotMade { entry: entry.expect("uncertain choice preflighted") },
            words: Box::new([]),
            at: env.wall,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        };
        let Some(prepared) =
            crate::inbox::prepare_staged(domain, staged, &env.limits, number, word, crate::inbox::Admission::Refusable)
        else {
            return Err(Refusal::Busy);
        };
        Some(prepared)
    } else {
        if message.is_some() {
            return Err(Refusal::AuthorityShape);
        }
        None
    };
    let next = released_phase(&task, env.wall, authority)?;
    Ok(ReleasePlan { why: crate::Why::Released, placed, number, entry, again, notice, next })
}

fn released_phase(
    task: &crate::compound::CompoundTask<'_>,
    wall: skein_lib::Wall,
    authority: Option<&Authority>,
) -> Result<Phase, Refusal> {
    Ok(match &task.phase {
        Phase::Held { was: Was::Waiting, .. } => Phase::Waiting,
        Phase::Held { was: Was::Active(Active::Idle), why: crate::Hold::Waited, source: Some(source) }
            if let crate::HoldSource::Wait { .. } | crate::HoldSource::Account { .. } = source.as_ref() =>
        {
            Phase::Active(Active::Idle)
        }
        // If the deadline still has passed, the bound alarm holds the fresh wait
        // again with its words. Otherwise the release makes the task due.
        Phase::Held { was: Was::Active(Active::Idle), why: crate::Hold::Deadline, source: Some(source) }
            if let crate::HoldSource::Wait { .. } = source.as_ref() =>
        {
            let authority = authority.unwrap_or(task.authority);
            match crate::domain::moved_deadline(task.base, authority.budget.deadline, wall) {
                Some(at) if at <= wall => Phase::Active(Active::Idle),
                Some(_) | None => Phase::Active(Active::Due),
            }
        }
        Phase::Held {
            was: Was::Active(Active::Idle | Active::Due | Active::Preparing | Active::BackingOff { .. }),
            ..
        } => Phase::Active(Active::Due),
        Phase::Held { was: Was::Closing(closing), .. } => Phase::Closing(closing.clone()),
        Phase::Held { was: Was::Active(active @ (Active::Claimed { .. } | Active::Running { .. })), .. } => {
            Phase::Active(*active)
        }
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {
            return Err(Refusal::State);
        }
    })
}

pub(crate) fn release_budget_holds(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut held = skein_lib::List::with_capacity(domain.names.len());
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("live name");
        if let Phase::Held { why: crate::Hold::Budget, .. } = task.phase {
            held.push(*number).expect("bounded live tasks");
        }
    }
    let staged = Staged::new(0);
    for &number in &held {
        let Some(row) = staged.record(domain, number) else { continue };
        if row.revision == u64::MAX || !matches_budget(&row.phase) {
            continue;
        }
        let next = released_phase(&row, env.wall, None).expect("held task can be released");
        apply_release(
            domain,
            env,
            Party::Deployment { project: row.project },
            ReleasePlan {
                why: crate::Why::Released,
                placed: None,
                number,
                entry: None,
                again: None,
                notice: None,
                next,
            },
            out,
        );
    }
}

fn matches_budget(phase: &Phase) -> bool {
    match phase {
        Phase::Held { why: crate::Hold::Budget, .. } => true,
        Phase::Held { .. } | Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    }
}

pub(crate) fn apply_release(
    domain: &mut Domain,
    env: &Env<Limits>,
    by: Party,
    plan: ReleasePlan,
    out: &mut Queue<Request>,
) {
    let ReleasePlan { why, placed, number, entry, again, notice, next } = plan;
    let mut held = None;
    if let Some(changes) = placed {
        held = Some(changes.hold.number);
        crate::placed::apply_changes(domain, env, *changes, Some(number), by, out);
    }
    if let Some(entry) = entry {
        out.push(Request::ResolveUncertain {
            task: number,
            entry,
            again: again.expect("uncertain choice preflighted"),
        });
    }
    let question = crate::run::ends::question_at(domain, number);
    let task = task_mut(domain, number).expect("entrance found live task");
    if let Some(agent) = task.record.agent_mut() {
        agent.news_wait = None;
    }
    task.quiet_wake = None;
    if let Some(notice) = notice {
        task.record.last_message = notice.word.number;
        task.record.inbox = notice.inbox;
        crate::activity::message(&mut task.record, &notice.activity_word, env.limits.inbox_messages, out);
        crate::context::messaged(domain, number, &notice.word, out);
    }
    let task = task_mut(domain, number).expect("released task still live");
    let circle = match task.record.phase {
        Phase::Held { why: crate::Hold::Circle, .. } => true,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => false,
    };
    let keeps_place = crate::holds::kept_place(&task.record);
    if let Some(run) = task.record.run_mut() {
        run.narrowing |= crate::run::run_attempt(&next).is_some();
        run.tries = Tries::NONE;
        run.refusals = 0;
    }
    task.record.phase = crate::run::ends::for_question(&task.record, question).amended(task.record.executor(), next);
    task.record.due_reason = why;
    if task.record.phase == Phase::Waiting && !circle && !keeps_place {
        task.record.hold_wait_since = None;
        task.record.hold_bound_since = None;
    }
    history(domain, number, env.wall, by, Change::Released, &[], out);
    publish(domain, env, number, out);
    return_to_waits(domain, env, number, out);
    crate::gathering::settle(domain, env, number, out);
    if let Some(held) = held {
        crate::placed::prune(domain, held, out);
    }
}

/// Admission projects the same return judgement without changing the committed index.
pub(crate) fn returned_phase(
    domain: &Domain,
    staged: &Staged,
    limits: &Limits,
    number: u64,
    phase: Phase,
    dependencies: &[u64],
    pending: &[u64],
) -> Phase {
    if let Some(task) = failed_dependency(domain, &phase, dependencies) {
        return Phase::Held { was: crate::run::was(phase), why: crate::Hold::Dependency(task), source: None };
    }
    match crate::waits::check_waits(domain, staged, limits, number, &phase, pending) {
        Ok(()) => phase,
        Err(problem) => {
            let Refusal::Circle { cut } = problem.why else { unreachable!("return judges circles") };
            Phase::Held {
                was: crate::run::was(phase),
                why: crate::Hold::Circle,
                source: Some(Box::new(crate::HoldSource::Circle(crate::Circle {
                    tasks: problem.blocked_by.expect("circle names its tasks"),
                    cut,
                }))),
            }
        }
    }
}

/// Judge ended prerequisites in list order. A task may settle failed or cancelled, but
/// it ends done after its dependencies (domain/tasks/lifecycle.md, 1 and 7, and
/// domain/tasks/lifecycle-holds.md, 1).
#[expect(clippy::manual_find, reason = "step code scans dependencies without closures")]
pub(crate) fn failed_dependency(domain: &Domain, phase: &Phase, dependencies: &[u64]) -> Option<u64> {
    match phase {
        Phase::Closing(closing) | Phase::Held { was: Was::Closing(closing), .. } => match closing.ending {
            crate::Ending::Done(_) => {}
            crate::Ending::Failed { .. } | crate::Ending::Cancelled { .. } => return None,
        },
        Phase::Waiting
        | Phase::Active(_)
        | Phase::Held { was: Was::Waiting | Was::Active(_), .. }
        | Phase::Ended(_) => {}
    }
    for &dependency in dependencies {
        if ended_unsuccessfully(domain, dependency) {
            return Some(dependency);
        }
    }
    None
}

fn ended_unsuccessfully(domain: &Domain, dependency: u64) -> bool {
    let Some(stub) = domain.stub(dependency) else { return false };
    match stub.phase {
        crate::Status::Failed | crate::Status::Cancelled => true,
        crate::Status::Done => false,
    }
}

/// Rejudge a release before resuming it (domain/tasks/lifecycle-holds.md, 1, and domain/tasks/holds.md, 7).
pub(crate) fn return_to_waits(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let row = record(domain, number).expect("released task");
    if let Some(task) = failed_dependency(domain, &row.phase, &row.dependencies) {
        crate::run::hold(domain, env, number, crate::Hold::Dependency(task), out);
        return;
    }
    if let Err(problem) = crate::waits::check_return(domain, &Staged::new(0), &env.limits, number) {
        crate::waits::hold_circle(domain, env, number, problem, out);
    } else if crate::holds::queued(domain, record(domain, number).expect("released task")) {
        crate::holds::back(domain, env, number, out);
    }
    if record(domain, number).expect("released task live").phase == Phase::Active(Active::Due) {
        crate::domain::activate(domain, number, out);
    }
    match &record(domain, number).expect("released task live").phase {
        Phase::Closing(closing) => match closing.stage {
            crate::Stage::Effects => out.push(Request::Close { task: number, ending: closing.ending.clone() }),
            crate::Stage::Releases => {
                out.push(Request::Release { task: number, ending: closing.ending.clone() });
            }
            crate::Stage::Run { .. } | crate::Stage::Delegates | crate::Stage::Settled => {}
        },
        Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Ended(_) => {}
    }
}

pub(crate) struct CancelPlan {
    pub(crate) number: u64,
    pub(crate) reason: Box<[u8]>,
    pub(crate) finish: Option<crate::grace::FinishPlan>,
    pub(crate) selected: Box<[u64]>,
    pub(crate) by: Party,
    pub(crate) at: skein_lib::Wall,
}

impl CancelPlan {
    pub(crate) fn closing(&self) -> Option<&[u64]> {
        match &self.finish {
            None => Some(&self.selected),
            Some(crate::grace::FinishPlan::Cancel { selected, .. }) => Some(selected),
            Some(
                crate::grace::FinishPlan::Sooner { .. }
                | crate::grace::FinishPlan::Word { .. }
                | crate::grace::FinishPlan::Unchanged,
            ) => None,
        }
    }
}

pub(crate) fn check_cancel(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    cancel: Cancel,
) -> Result<CancelPlan, Box<crate::Problem>> {
    let Cancel { task: number, reason, grace, message } = cancel;
    let mut problem = Box::new(crate::Problem {
        task: Some(number),
        why: Refusal::Read,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    });
    if grace.is_some() != message.is_some() {
        return Err(problem);
    }
    if let Some(span) = grace
        && span > env.limits.grace
    {
        problem.why = Refusal::Grace;
        return Err(problem);
    }
    if reason.len() > skein_lib::length::usize_of(env.limits.result_bytes) {
        return Err(problem);
    }
    let mut selected = skein_lib::List::with_capacity(env.limits.tasks);
    for (child, _) in &domain.names {
        if staged.descendant(domain, *child, number, env.limits.tasks) {
            if staged.record(domain, *child).expect("live child").revision == u64::MAX {
                problem.task = Some(*child);
                problem.why = Refusal::State;
                return Err(problem);
            }
            selected.push(*child).expect("live subtree bound");
        }
    }
    let finish = if let Some(span) = grace {
        let finish = crate::grace::Finish {
            number,
            by,
            until: skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(span.as_nanos())),
            message: message.expect("grace message checked"),
        };
        match crate::grace::check_finish(domain, staged, env, finish, &reason, &reason) {
            Ok(plan) => Some(plan),
            Err(why) => {
                problem.why = why;
                return Err(problem);
            }
        }
    } else {
        None
    };
    Ok(CancelPlan { number, reason, finish, selected: selected.into_boxed(), by, at: env.wall })
}

pub(crate) fn apply_cancel(
    domain: &mut Domain,
    env: &Env<Limits>,
    by: Party,
    plan: CancelPlan,
    out: &mut Queue<Request>,
) {
    let CancelPlan { number, reason, finish, selected, by: _, at: _ } = plan;
    if let Some(finish) = finish {
        crate::grace::apply_finish(domain, env, finish, out);
    } else {
        crate::grace::cancel_selected(domain, env, number, by, &reason, selected, out);
    }
}

pub(crate) fn release_problem(
    domain: &Domain,
    staged: &Staged,
    limits: &Limits,
    number: u64,
    by: Party,
    why: Refusal,
) -> crate::Problem {
    if why == Refusal::Busy
        && let Some(row) = staged.record(domain, number)
        && let Some(identity) = row.placed
        && let Some(hold) = staged.placed_hold(domain, identity)
        && !hold.lifted
        && hold.scope != (crate::Scope::Subtree { task: number })
        && hold.exempt.len() >= skein_lib::length::usize_of(limits.exemptions)
    {
        return crate::Problem::capacity(
            Some(number),
            why,
            crate::Capacity {
                project: Some(row.project),
                by,
                action: crate::CapacityAction::Release,
                cause: crate::CapacityCause::Exemptions { limit: limits.exemptions },
            },
        );
    }
    crate::Problem::new(Some(number), why)
}
