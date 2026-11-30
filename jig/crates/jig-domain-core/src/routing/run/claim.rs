//! Workspace judgements and the tasks child's claim (domain/engine/preparation.md, 4–5).

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::{Claimed, ClaimedRun, Core, CoreEvent, CoreRecord, Limits, Output, Record, Write, routing::Work};
use alloc::boxed::Box;
use jig_domain_contract::{self as contract, parts};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

#[derive(Hash, Debug)]
pub(crate) struct Pending {
    attempt: u64,
    offered: tasks::Reasons,
    session_end: Option<tasks::SessionEnd>,
    fresh: Option<tasks::Fresh>,
    sources: Option<tasks::ClaimSources>,
    run: ClaimedRun,
    remaining: List<parts::PartRef>,
    refused: bool,
}

impl Pending {
    pub(crate) fn new(
        attempt: u64,
        offered: tasks::Reasons,
        session_end: Option<tasks::SessionEnd>,
        fresh: Option<tasks::Fresh>,
        run: ClaimedRun,
    ) -> Self {
        Self {
            attempt,
            offered,
            session_end,
            fresh,
            sources: None,
            run,
            remaining: List::with_capacity(0),
            refused: false,
        }
    }

    pub(super) fn with_sources(mut self, sources: tasks::ClaimSources) -> Self {
        self.sources = Some(sources);
        self
    }
}

pub(super) fn begin(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    mut claim: Pending,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let workspace = core.brief_workspaces.get(&task).expect("checked workspace");
    claim.remaining = List::with_capacity(u32::try_from(workspace.parts.len()).expect("bounded workspace connectors"));
    let row = core.tasks.task(task).expect("claiming task");
    for &part in &workspace.parts {
        claim.remaining.push(part).expect("counted workspace");
        out.push(Output::Port(Request::Ask(
            contract::Connector(part.connector),
            contract::Ask::Parts(parts::Ask::Claim {
                task,
                attempt: claim.attempt,
                part: part.part,
                requester: row.requester,
                executor: row.executor,
                optional: Box::from(workspace.optional.selected_for(part.connector)),
            }),
        )));
    }
    let ready = claim.remaining.is_empty();
    assert!(core.claiming.insert(task, claim).expect("one claim per task").is_none(), "one pending claim");
    if ready {
        return check(core, env, work, task);
    }
    out
}

pub(crate) fn answered(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    connector: u16,
    (task, attempt, part, taken): (u64, u64, Token, bool),
) -> Queue<Output> {
    let Some(claim) = core.claiming.get_mut(&task) else { return Queue::uncapped() };
    if claim.attempt != attempt {
        return Queue::uncapped();
    }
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
    claim.refused |= !taken;
    if !claim.remaining.is_empty() {
        return Queue::uncapped();
    }
    if claim.refused {
        let mut out = Queue::uncapped();
        assert!(discard(core, task, &mut out), "answered claim is pending");
        work.push(Work::Event(CoreEvent::Tasks(tasks::Event::PreparationPaused { task, reason: failure().reason() })));
        return out;
    }
    check(core, env, work, task)
}

fn current(core: &Core, env: &Env<Limits>, task: u64, run: &ClaimedRun) -> Option<tasks::Reasons> {
    if core.stopping || core.settling {
        return None;
    }
    let context = super::parts::preparation_facts(core, core.contexts.get(&task)?)?;
    let writes = core.brief_workspaces.get(&task)?.writes.clone();
    let valid = match run {
        ClaimedRun::Agent { assignment, .. } => match core.run_admission(&context, env.wall, writes) {
            crate::RunAdmission::Allow(allowance) => {
                allowance.spend == assignment.run.budget
                    && allowance.choice.accounts == assignment.run.accounts
                    && allowance.choice.placement == assignment.run.placement
            }
            crate::RunAdmission::Wait(_) | crate::RunAdmission::Hold(_) => false,
        },
        ClaimedRun::Job { kind, grants, .. } => {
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

fn check(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    let claim = core.claiming.get(&task).expect("pending claim");
    let Some(reasons) = current(core, env, task, &claim.run) else {
        drop(core.claiming.remove(&task));
        let mut out = super::preparation::wait_for_preparation(core, work, task);
        core.restore_replaced_proof(task, &mut out);
        return out;
    };
    let proof = core.proofs.get(&task).expect("prepared claim proof");
    let turned = core.tasks.task(task).expect("current preparation").ever_turned;
    let budget = match &claim.run {
        ClaimedRun::Agent { assignment, .. } => assignment.run.budget,
        ClaimedRun::Job { .. } => 0,
    };
    let writes =
        core::mem::replace(&mut core.brief_workspaces.get_mut(&task).expect("prepared workspace").holds, Box::new([]));
    drop(core.contexts.remove(&task));
    work.push(Work::Event(CoreEvent::Tasks(tasks::Event::Claim {
        session_end: claim.session_end,
        offered: claim.offered,
        reasons,
        account: match proof.accounts.first() {
            Some(binding) => Some(binding.account),
            None => None,
        },
        reply_to: ReplyTo::new(Token::new(task)),
        task,
        attempt: claim.attempt,
        resumed: proof.conversation != claim.attempt && turned,
        fresh: claim.fresh,
        budget,
        writes,
        sources: claim.sources.clone(),
    })));
    Queue::uncapped()
}

/// The same durable worker claims must fit at a cold start, even if their
/// fleet handoff trails their commit.
pub(crate) fn fits(core: &Core, task: u64, attempt: u64) -> bool {
    if let Some(claim) = core.claiming.get(&task)
        && claim.attempt == attempt
        && !core.workers_in_process
        && core.proofs.get(&task).expect("prepared claim proof").host == jig_domain_fleet::HostKind::Worker
    {
        let mut held = 0_u32;
        for (number, proof) in &core.proofs {
            if proof.host == jig_domain_fleet::HostKind::Worker
                && let Some(row) = core.tasks.task(*number)
                && tasks::run_attempt(&row.phase).is_some()
            {
                held = held.checked_add(1).expect("bounded live tasks");
            }
        }
        return held < core.restart_attempts;
    }
    true
}

pub(crate) fn discard(core: &mut Core, task: u64, out: &mut Queue<Output>) -> bool {
    if core.claiming.remove(&task).is_some() {
        super::preparation::clear_failed_preparation(core, task, out);
        core.restore_replaced_proof(task, out);
        return true;
    }
    false
}

pub(crate) fn failure() -> jig_domain_brief::GatherFailure {
    jig_domain_brief::GatherFailure {
        fate: jig_domain_brief::GatherFate::Capacity,
        section: b"claim",
        words: Box::from(b"refused".as_slice()),
    }
}

pub(crate) fn refused(core: &mut Core, work: &mut Queue<Work>, task: u64) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if discard(core, task, &mut out) {
        let event = super::preparation::preparation_failure(task, failure(), &mut out);
        work.push(Work::Event(CoreEvent::Tasks(event)));
    }
    out
}

pub(crate) fn done(core: &mut Core, task: u64, out: &mut Queue<Output>) {
    let Some(Pending { attempt, mut run, .. }) = core.claiming.remove(&task) else { return };
    if let Some(previous) = core.replaced.remove(&task) {
        crate::runs::proofs::tell_dropped(&previous, out);
    }
    let proof = core.proofs.get(&task).expect("claim proof pre-reserved");
    out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
    let _attempt = core.preparation_attempts.remove(&task);
    let workspace = core.brief_workspaces.remove(&task).expect("claimed workspace");
    if let ClaimedRun::Agent { assignment, settled_parts, unrendered, .. } = &mut run {
        if core.tasks.quiet_wake(task).is_some() {
            for word in &assignment.messages {
                if !tasks::own_timer(task, word) {
                    core.tasks.break_quiet_wake(task, attempt);
                    break;
                }
            }
        }
        assignment.brief = super::briefs::take_complete(core, task);
        assignment.answered = core.settled_calls(task, attempt);
        *settled_parts = core.settled_parts(&assignment.answered);
        *unrendered = core.unrendered_calls(task, attempt);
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
                executor: row.executor,
                optional: Box::from(workspace.optional.selected_for(part.connector)),
            }),
        )));
    }
    out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Claimed(Box::new(Claimed {
        task,
        attempt,
        project: row.project,
        workspace: workspace.parts,
        requester: row.requester,
        run,
    }))))));
}
