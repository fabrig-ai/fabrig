//! Workspace judgements and the tasks child's claim (domain/engine/preparation.md, 4–5).

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::judgements::Subject;
use crate::routing::flight::Flight;
use crate::{Claimed, ClaimedRun, Core, CoreRecord, Limits, Output, Record, Write, routing::Work};
use alloc::boxed::Box;
use jig_domain_contract::{self as contract, parts};
use jig_domain_tasks as tasks;
use skein_lib::{Env, Id, List, Queue, ReplyTo, Token};

#[derive(Hash, Debug)]
pub(crate) struct Pending {
    pub(crate) task: u64,
    attempt: u64,
    offered: tasks::Reasons,
    session_end: Option<tasks::SessionEnd>,
    fresh: Option<tasks::Fresh>,
    sources: Option<tasks::ClaimSources>,
    run: ClaimedRun,
    remaining: List<parts::PartRef>,
}

impl Pending {
    pub(crate) fn new(
        task: u64,
        attempt: u64,
        offered: tasks::Reasons,
        session_end: Option<tasks::SessionEnd>,
        fresh: Option<tasks::Fresh>,
        run: ClaimedRun,
    ) -> Self {
        Self { task, attempt, offered, session_end, fresh, sources: None, run, remaining: List::with_capacity(0) }
    }

    pub(super) fn with_sources(mut self, sources: tasks::ClaimSources) -> Self {
        self.sources = Some(sources);
        self
    }
}

/// The facts that the last judgement must check, apart from the run payload
/// that stays in the slab until the child answers.
struct Check {
    task: u64,
    attempt: u64,
    offered: tasks::Reasons,
    session_end: Option<tasks::SessionEnd>,
    fresh: Option<tasks::Fresh>,
    sources: Option<tasks::ClaimSources>,
    run: RunCheck,
}

enum RunCheck {
    Agent {
        budget: u64,
        accounts: Box<[jig_domain_authority::AccountBinding]>,
        placement: jig_domain_fleet::PlacementConstraint,
    },
    Job {
        kind: jig_domain_link::JobKind,
        grants: Box<[jig_domain_link::Grant]>,
    },
}

impl Pending {
    fn ready(&mut self) -> Check {
        let run = match &self.run {
            ClaimedRun::Agent { assignment, .. } => RunCheck::Agent {
                budget: assignment.run.budget,
                accounts: assignment.run.accounts.clone(),
                placement: assignment.run.placement,
            },
            ClaimedRun::Job { kind, grants, .. } => RunCheck::Job { kind: *kind, grants: grants.clone() },
        };
        Check {
            task: self.task,
            attempt: self.attempt,
            offered: self.offered,
            session_end: self.session_end,
            fresh: self.fresh,
            sources: self.sources.take(),
            run,
        }
    }
}

pub(super) fn begin(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, mut claim: Pending) -> Queue<Output> {
    let task = claim.task;
    let attempt = claim.attempt;
    let workspace = core.preparation.workspace(task).expect("checked workspace");
    claim.remaining = List::with_capacity(u32::try_from(workspace.parts.len()).expect("bounded workspace connectors"));
    for &part in &workspace.parts {
        claim.remaining.push(part).expect("counted workspace");
    }
    let ready = if claim.remaining.is_empty() { Some(claim.ready()) } else { None };
    let request = core.flights.fly(Flight::Claim(Box::new(claim)));
    if let Some(ready) = ready {
        return check(core, env, work, request, ready);
    }
    let mut out = Queue::uncapped();
    let workspace = core.preparation.workspace(task).expect("checked workspace");
    let row = core.tasks.task(task).expect("prepared task");
    for part in &workspace.parts {
        out.push(Output::Port(Request::Ask(
            contract::Connector(part.connector),
            contract::Ask::Parts(parts::Ask::Claim {
                request,
                task,
                attempt,
                part: part.part,
                requester: row.requester,
                executor: row.executor(),
                optional: Box::from(workspace.optional.selected_for(part.connector)),
            }),
        )));
    }
    out
}

pub(crate) fn answered(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    connector: u16,
    (request, part, taken): (Token, Token, bool),
) -> Queue<Output> {
    let Some(Flight::Claim(claim)) = core.flights.get_mut(Id::from_token(request)) else { return Queue::uncapped() };
    let mut found = false;
    for (index, waiting) in claim.remaining.iter().enumerate() {
        if waiting.connector == connector && waiting.part == part {
            claim.remaining.swap_remove(u32::try_from(index).expect("bounded workspace connectors"));
            found = true;
            break;
        }
    }
    if !found {
        return Queue::uncapped();
    }
    core.decision.judgements_mut().answered(connector, Subject::Claim { request, part });
    if !taken {
        let task = claim.task;
        core.decision.judgements_mut().withdraw_claim(request);
        let mut out = Queue::uncapped();
        retire(core, request);
        discard(core, task, &mut out);
        work.push(Work::Tasks(tasks::Event::PreparationPaused { task, reason: failure().reason() }));
        return out;
    }
    if !claim.remaining.is_empty() {
        return Queue::uncapped();
    }
    let ready = claim.ready();
    check(core, env, work, request, ready)
}

fn current(core: &Core, env: &Env<Limits>, task: u64, run: &RunCheck) -> Option<tasks::Reasons> {
    if core.stopping() || core.settling() {
        return None;
    }
    let context = super::parts::preparation_facts(core, core.preparation.context(task)?)?;
    let writes = core.preparation.workspace(task)?.writes.clone();
    let valid = match run {
        RunCheck::Agent { budget, accounts, placement } => match core.run_admission(&context, env.wall, writes) {
            crate::RunAdmission::Allow(allowance) => {
                allowance.spend == *budget
                    && allowance.choice.accounts == *accounts
                    && allowance.choice.placement == *placement
            }
            crate::RunAdmission::Wait(_) | crate::RunAdmission::Hold(_) => false,
        },
        RunCheck::Job { kind, grants } => {
            super::jobs::admission_at(core, &context, (env.now, env.wall), writes).is_ok()
                && core.job_available(task, kind.0)
                && job_grants_current(core, env, task, grants)
        }
    };
    if valid { Some(context.reasons) } else { None }
}

fn job_grants_current(core: &Core, env: &Env<Limits>, task: u64, grants: &[jig_domain_link::Grant]) -> bool {
    for number in core.run_credentials(task) {
        let Some(grant) = core.accounts.credential_grant(*number, env.now) else { return false };
        if !grants.contains(&grant) {
            return false;
        }
    }
    true
}

fn check(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, request: Token, ready: Check) -> Queue<Output> {
    let Check { task, attempt, offered, session_end, fresh, sources, run } = ready;
    let Some(reasons) = current(core, env, task, &run) else {
        retire(core, request);
        let mut out = super::preparation::wait_for_preparation(core, work, task);
        core.restore_replaced_proof(task, &mut out);
        return out;
    };
    let proof = core.runs.proof(task).expect("prepared claim proof");
    let turned = core.tasks.task(task).expect("current preparation").ever_turned();
    let budget = match run {
        RunCheck::Agent { budget, .. } => budget,
        RunCheck::Job { .. } => 0,
    };
    let writes =
        core::mem::replace(&mut core.preparation.workspace_mut(task).expect("prepared workspace").holds, Box::new([]));
    core.preparation.discard_context(task);
    work.push(Work::Tasks(tasks::Event::Claim {
        session_end,
        offered,
        reasons,
        account: match proof.accounts.first() {
            Some(binding) => Some(binding.account),
            None => None,
        },
        reply_to: ReplyTo::new(request),
        task,
        attempt,
        resumed: proof.conversation != attempt && turned,
        fresh,
        budget,
        writes,
        sources,
    }));
    Queue::uncapped()
}

/// The same durable worker claims must fit at a cold start, even if their
/// fleet handoff trails their commit.
pub(crate) fn fits(core: &Core, request: Token, task: u64, attempt: u64) -> bool {
    if let Some(Flight::Claim(claim)) = core.flights.get(Id::from_token(request))
        && claim.task == task
        && claim.attempt == attempt
        && !core.config.workers_in_process()
        && core.runs.proof(task).expect("prepared claim proof").host == jig_domain_fleet::HostKind::Worker
    {
        let mut held = 0_u32;
        for (number, proof) in core.runs.claims() {
            if proof.host == jig_domain_fleet::HostKind::Worker
                && let Some(row) = core.tasks.task(*number)
                && tasks::run_attempt(&row.phase).is_some()
            {
                held = held.checked_add(1).expect("bounded live tasks");
            }
        }
        return held < core.config.restart_attempts();
    }
    true
}

// The caller already found this claim by its id.
fn retire(core: &mut Core, request: Token) {
    core.flights.reclaim(Id::from_token(request));
}

pub(crate) fn discard(core: &mut Core, task: u64, out: &mut Queue<Output>) {
    super::preparation::clear_failed_preparation(core, task, out);
    core.restore_replaced_proof(task, out);
}

pub(crate) fn failure() -> jig_domain_brief::GatherFailure {
    jig_domain_brief::GatherFailure {
        fate: jig_domain_brief::GatherFate::Capacity,
        section: b"claim",
        words: Box::from(b"refused".as_slice()),
    }
}

pub(crate) fn no_room(core: &mut Core, work: &mut Queue<Work>, request: Token, task: u64) -> Queue<Output> {
    let mut out = Queue::uncapped();
    retire(core, request);
    discard(core, task, &mut out);
    let event = super::preparation::preparation_failure(task, failure(), &mut out);
    work.push(Work::Tasks(event));
    out
}

pub(crate) fn done(core: &mut Core, Pending { task, attempt, mut run, .. }: Pending, out: &mut Queue<Output>) {
    if let Some(previous) = core.runs.take_replaced(task) {
        crate::runs::proofs::tell_dropped(&previous, out);
    }
    let proof = core.runs.proof(task).expect("claim proof pre-reserved");
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
    core.preparation.discard_attempt(task);
    let workspace = core.preparation.take_workspace(task).expect("claimed workspace");
    if let ClaimedRun::Agent { assignment, settled_parts, unrendered, .. } = &mut run {
        core.remember_prepared_models(task, &assignment.run.policy);
        if core.tasks.quiet_wake(task).is_some() {
            for word in &assignment.messages {
                if !tasks::own_timer(task, word) {
                    core.tasks.break_quiet_wake(task, attempt);
                    break;
                }
            }
        }
        assignment.brief = super::briefs::take_complete(core, task, !assignment.transcript.is_empty());
        assignment.answered = core.settled_calls(task, attempt);
        *settled_parts = core.calls.settled_parts(&assignment.answered);
        *unrendered = core.calls.unrendered_calls(task, attempt);
    }
    let row = core.tasks.task(task).expect("claimed task");
    for part in &workspace.parts {
        out.push(Output::Port(Request::Ask(
            contract::Connector(part.connector),
            contract::Ask::Parts(parts::Ask::Claimed {
                task,
                attempt,
                part: part.part,
                requester: row.requester,
                executor: row.executor(),
                optional: Box::from(workspace.optional.selected_for(part.connector)),
            }),
        )));
    }
    out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Claimed(Box::new(Claimed {
        task,
        attempt,
        project: row.project,
        workspace: workspace.parts,
        in_work: core.tasks.work(task).is_some(),
        requester: row.requester,
        run,
    }))))));
}
