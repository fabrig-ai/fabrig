//! Home's status procedure and its agent (temper/docs/design/domain/forge/attention.md, 3).
use super::{Box, Domain, Env, Limits, ProcedureStep, RunWorkspace, STATUS_CODE, StepEnd, Work, forge, tasks};
use jig_domain_contract::ops::Why;
use jig_domain_contract::procedures;

use temper_engine_domain_views::status;

mod roles;
pub(crate) use roles::{Reading, indexed as notes_indexed, recalled as notes_recalled, refused as notes_refused};

#[expect(clippy::too_many_arguments, reason = "carry the status request's party through the existing root plumbing")]
pub(super) fn start_status_run(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    party: u64,
    since: skein_lib::Wall,
    words: Box<[u8]>,
    findings: &[u8],
    signers: &[u64],
) {
    let words = status::words(
        domain.engine.core(),
        &domain.forge,
        &crate::core_limits(&env.limits),
        project,
        since,
        &words,
        findings,
        signers,
    );
    roles::start(domain, env, project, party, words);
}

pub(crate) fn admission(domain: &Domain, project: u32, party: u64, task: u64) -> forge::Event {
    // Repair drains the funding opens and Make before the queued StatusTask.
    match domain.engine.core().tasks.task(task) {
        Some(_) => forge::Event::StatusTask { project, party, task },
        None => forge::Event::StatusRefused { project, party },
    }
}

fn start_task(domain: &mut Domain, env: &Env<Limits>, project: u32, party: u64, words: skein_lib::List<u8>) {
    super::super::seeds::forge(
        domain,
        env,
        procedures::SeedAsk::Pool { project, person: party },
        super::SeedDraft::Status { project, party, words },
    );
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    party: u64,
    words: &[u8],
    seed: Option<Box<procedures::RepairSeed>>,
) -> bool {
    let Some(seed) = seed else {
        domain.work.push(Work::Forge(forge::Event::StatusRefused { project, party }));
        return false;
    };
    let task = seed.number();
    let words = forge::text::fit(words, skein_lib::usize_of(env.limits.tasks.spec_bytes), b"...");
    crate::route::forge_procedure(
        domain,
        procedures::Up::Repair(Box::new(procedures::Repair {
            seed: *seed,
            executor: tasks::Executor::Procedure { connector: domain.config.forge_connector, code: STATUS_CODE },
            spec: tasks::Spec { job: None, asks: false, words, parameters: Box::new([]), inputs: Box::new([]) },
            contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
            holdings: Box::new([]),
        })),
    );
    domain.work.push(Work::Forge(forge::Event::StatusTask { project, party, task }));
    true
}

pub(crate) fn start_status_step(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) {
    let task = context.task;
    let Some(row) = domain.engine.core().tasks.task(task) else { return };
    let offered = domain.engine.core().tasks.procedure_offered(task).unwrap_or(0);
    for word in &row.inbox {
        if word.number > offered {
            continue;
        }
        if let tasks::Party::Task(_) = word.from {
            match &word.kind {
                tasks::MessageKind::Result(tasks::ResultKind::Report) => {
                    let (sentence, _) = forge::status_paragraphs(&word.words);
                    let report = if sentence.is_empty() { None } else { Some(word.words.clone()) };
                    finish(domain, task, report);
                    return;
                }
                tasks::MessageKind::Result(tasks::ResultKind::Failed | tasks::ResultKind::Cancelled) => {
                    finish(domain, task, None);
                    return;
                }
                tasks::MessageKind::Result(
                    tasks::ResultKind::Job
                    | tasks::ResultKind::Approved { .. }
                    | tasks::ResultKind::NoChange
                    | tasks::ResultKind::Verdict { .. }
                    | tasks::ResultKind::Change { .. },
                )
                | tasks::MessageKind::Escalation { .. }
                | tasks::MessageKind::Proposal { .. }
                | tasks::MessageKind::PersonStalled { .. }
                | tasks::MessageKind::ProposalDecision { .. }
                | tasks::MessageKind::SettingsDecision { .. }
                | tasks::MessageKind::Words
                | tasks::MessageKind::EffectNotMade { .. }
                | tasks::MessageKind::Amendment { .. }
                | tasks::MessageKind::FinishRequested { .. }
                | tasks::MessageKind::Question
                | tasks::MessageKind::Answer { .. }
                | tasks::MessageKind::Notice { .. }
                | tasks::MessageKind::Timer { .. }
                | tasks::MessageKind::News { .. }
                | tasks::MessageKind::Met { .. }
                | tasks::MessageKind::QuestionEnded { .. }
                | tasks::MessageKind::DeferralMet { .. }
                | tasks::MessageKind::QuestionReminder { .. }
                | tasks::MessageKind::PassedQuestion { .. }
                | tasks::MessageKind::PassedAnswer { .. }
                | tasks::MessageKind::QuestionAnswered { .. }
                | tasks::MessageKind::QuestionOwed
                | tasks::MessageKind::NothingAwaited => {}
            }
        }
    }
    let delegated = !row.delegates.is_empty() || row.ended_delegates != tasks::Endings::ZERO;
    let mut decision = ProcedureStep::new(StepEnd::Wait);
    if !delegated {
        let Some(delegate) = delegate(domain, env, task) else {
            finish(domain, task, None);
            return;
        };
        super::append_ops(&mut decision, Box::new([super::create(delegate)]));
    }
    step(domain, task, decision);
}

pub(crate) fn check_account(domain: &mut Domain, procedure: u64) {
    let Some(row) = domain.engine.core().tasks.task(procedure) else { return };
    let Some(delegate) = row.delegates.first() else { return };
    let Err(jig_domain_core::RunWait::Account { account: None, .. }) = domain.engine.core().run_choice(*delegate)
    else {
        return;
    };
    let Some((party, project)) = domain.forge.status_owner(procedure) else { return };
    domain.work.push(Work::Forge(forge::Event::StatusRefused { project, party }));
    crate::route::forge_procedure(
        domain,
        procedures::Up::Control {
            reply: skein_lib::ReplyTo::new(skein_lib::Token::new(procedure)),
            by: tasks::Party::Deployment { project },
            control: procedures::Control::Cancel(tasks::Cancel {
                task: procedure,
                reason: b"no account pays for the person's brief".as_slice().into(),
                grace: None,
                message: None,
            }),
        },
    );
}

fn delegate(domain: &Domain, env: &Env<Limits>, task: u64) -> Option<super::super::Delegate> {
    let context = domain.engine.core().tasks.delegation(task)?;
    let mut authority = super::child_authority(&context)?;
    authority.tools = tasks::Tools(0);
    authority.grants = Box::new([]);
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    Some(super::super::Delegate {
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: tasks::Executor::Agent { charter: super::STATUS_CHARTER },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: domain.engine.core().tasks.task(task)?.spec.words.clone(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: super::people::Budget::Named,
    })
}

fn step(domain: &mut Domain, task: u64, decision: ProcedureStep) {
    let Some((connector, code, step)) = domain.engine.core().tasks.procedure_due(task) else { return };
    domain.work.push(super::super::procedure_step(connector, task, step, code, decision));
}
fn finish(domain: &mut Domain, task: u64, report: Option<Box<[u8]>>) {
    domain.work.push(Work::Forge(forge::Event::StatusHeard { task, report }));
    step(domain, task, ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { words: Box::new([]) })));
}

pub(crate) fn refused(domain: &mut Domain, task: u64, why: &Why) -> bool {
    let Some((connector, code, _)) = domain.engine.core().tasks.procedure_due(task) else { return false };
    if connector != domain.config.forge_connector || code != STATUS_CODE {
        return false;
    }
    match why {
        Why::Moved { .. } => false,
        Why::Denied { .. }
        | Why::Problem(_)
        | Why::Refusal(_)
        | Why::Note(_)
        | Why::HoldOwner { .. }
        | Why::Again { .. }
        | Why::Unavailable => {
            finish(domain, task, None);
            true
        }
    }
}

pub(super) fn workspace(domain: &Domain, context: &tasks::RunContext) -> RunWorkspace {
    RunWorkspace {
        size: 0,
        workspace: super::ForgeWorkspace {
            hook_timeout_max_seconds: super::hook_timeout_max_seconds(domain, context.project),
            ..super::ForgeWorkspace::default()
        },
        workstream: context.task,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }
}
