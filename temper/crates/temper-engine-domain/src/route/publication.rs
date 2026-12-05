//! Route the forge's keyed standalone Save (temper/docs/design/domain/forge/change/written.md, 4).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge, forge_route, people, tasks, work};
use crate::wire::{Answer as WorkerAnswer, Asking};
use alloc::boxed::Box;
use jig_domain_contract::{Up, procedures, requests};
use jig_domain_core::{self as core, ProcedureStep, StepEnd};
use skein_forge::api::{Answer, Error, Read};
use skein_lib::{Queue, ReplyTo, Token};
use temper_engine_domain_procedures::publication::{self, Admission, Completion, Observation, Outcome, Start};
pub(crate) use temper_engine_domain_procedures::publication::{Flights, Proposed};

fn config(domain: &Domain) -> publication::Config {
    publication::Config { connector: domain.config.forge_connector, bound: domain.config.publish_kind }
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    project: u32,
    parameter: Box<[u8]>,
    facts: &requests::PartyFacts,
) {
    let work::Admission { request, token, retention } = admission;
    let files = publication::files(&parameter);
    let mut out = Queue::uncapped();
    let (repository, member) = match publication::member(
        &domain.forge,
        config(domain),
        env,
        project,
        parameter,
        facts.creating_offer.as_deref(),
    ) {
        Ok(value) => value,
        Err(why) => {
            domain.forge.opening(
                &crate::translate::environment_forge(env),
                request,
                token,
                retention,
                Some(forge::ApplicationOutcome::CoreRefused(why)),
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
            return;
        }
    };
    let ready = domain.forge.ways_opening(
        &crate::translate::environment_forge(env),
        request,
        token,
        retention,
        (repository, files),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        let intent = requests::PartyIntent::one(
            requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        );
        super::forge_up(domain, Up::Requests(requests::Up::Part { request, intent }));
    }
}

pub(super) fn restored(domain: &mut Domain) {
    for task in publication::restored(&domain.forge, domain.config.forge_connector) {
        wake(domain, task);
    }
}

pub(super) fn wake(domain: &mut Domain, task: u64) {
    super::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
}

pub(super) fn reply_pending(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    to: Token,
) -> bool {
    if let Some(forge::ApplicationOutcome::WaysWriting(row)) = domain.forge.application_outcome(token)
        && row.problem.is_none()
    {
        if !domain.publishing.wait(token, to) {
            super::emit(
                decision,
                &env.limits,
                Delivery::WebReply {
                    to: ReplyTo::new(to),
                    reply: people::Reply::Outcome(people::Outcome::Again(people::Again::Busy)),
                },
            );
        }
        return true;
    }
    false
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    context: &tasks::RunContext,
    step: u64,
) {
    let next = match publication::starting(&domain.forge, config(domain), &env.limits, context) {
        Start::Step(next) => next,
        Start::Finish(completion) => {
            finish(domain, env, decision, completion);
            ProcedureStep::new(StepEnd::Wait)
        }
        Start::Read { token, row, which, read: call } => {
            if !read(domain, &row, which, call) {
                finish(domain, env, decision, publication::unread(token, row, which));
            }
            ProcedureStep::new(StepEnd::Wait)
        }
    };
    domain.work.push(super::procedure_step(
        domain.config.forge_connector,
        context.task,
        step,
        forge::PUBLISH_WAYS_CODE,
        next,
    ));
}

fn read(domain: &mut Domain, row: &forge::WaysWriting, which: Observation, read: Read) -> bool {
    if domain.publishing.reading(row.task) {
        return true;
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else { return false };
    let Some(owner) = forge::root_read(serial) else { return false };
    if !domain.publishing.begin_read(owner, row.task, which) {
        return false;
    }
    domain.next_effect_owner = serial;
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
        owner,
        repository: row.repository,
        read,
    })));
    true
}

pub(super) fn take_read(domain: &mut Domain, owner: Token) -> Option<(u64, Observation)> {
    domain.publishing.take_read(owner)
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (task, which): (u64, Observation),
    result: Result<Answer, Error>,
) {
    if let Some(outcome) = publication::answered(&domain.forge, task, which, result) {
        apply(domain, env, decision, outcome);
    }
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, child: u64) {
    if let Some((token, row)) = publication::made(&domain.forge, task, child) {
        save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(row));
    }
}

pub(super) fn refused(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    if let Some(completion) = publication::refused(&domain.forge, task) {
        finish(domain, env, decision, completion);
    }
}

pub(super) fn ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    context: &tasks::RunContext,
    proposal: Proposed<'_>,
) -> WorkerAnswer {
    match publication::admit(&domain.forge, domain.config.forge_connector, &env.limits, asking, context, proposal) {
        Some(Admission::Repeat) => WorkerAnswer::PublicationAdmitted,
        Some(Admission::Keep { token, row }) => {
            save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(row));
            WorkerAnswer::PublicationAdmitted
        }
        None => {
            WorkerAnswer::Unadmitted { words: b"the Save did not authorize this branch creation".as_slice().into() }
        }
    }
}

pub(super) fn saved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &core::Record) {
    if let Some(outcome) = publication::saved(&domain.forge, domain.config.forge_connector, record) {
        apply(domain, env, decision, outcome);
    }
}

fn apply(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, outcome: Outcome) {
    match outcome {
        Outcome::Keep { token, row } => {
            let task = row.task;
            save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row)));
            wake(domain, task);
        }
        Outcome::Finish(completion) => finish(domain, env, decision, completion),
        Outcome::Reconcile { token, row } => uncertain(domain, env, decision, token, row),
    }
}

fn uncertain(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    mut row: forge::WaysWriting,
) {
    let target = row.target.as_mut().expect("an admitted target needs reconciliation");
    target.settling = true;
    let branch = target.branch.clone();
    let job = target.job.expect("the proposal is fenced to a job");
    if let Some(context) = domain.forge.procedure_context(row.task) {
        super::forge_procedure(
            domain,
            procedures::Up::Control {
                reply: crate::domain::internal(u64::MAX),
                by: tasks::Party::Deployment { project: context.project },
                control: procedures::Control::Cancel(tasks::Cancel {
                    task: job,
                    reason: Box::new([]),
                    grace: None,
                    message: None,
                }),
            },
        );
    }
    save(domain, env, decision, token, forge::ApplicationOutcome::WaysWriting(Box::new(row.clone())));
    if !read(domain, &row, Observation::Reconcile, Read::Branch { branch }) {
        finish(domain, env, decision, publication::unread(token, row, Observation::Reconcile));
    }
}

fn finish(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, completion: Completion) {
    let Completion { token, task, repository, outcome } = completion;
    save(domain, env, decision, token, outcome);
    reply(domain, env, decision, token);
    wake(domain, task);
    if let Some(next) = domain.forge.first_ways_write(repository) {
        wake(domain, next);
    }
}

fn save(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    outcome: forge::ApplicationOutcome,
) {
    let mut out = Queue::uncapped();
    let record = domain.forge.save_ways_write(token, outcome).expect("the Save's durable application row");
    out.push(forge::Request::Save { record, release: None, read_afresh: None });
    forge_route::outputs(domain, env, decision, &mut out);
}

fn reply(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, token: Token) {
    if let Some(to) = domain.publishing.take_waiter(token) {
        super::emit(
            decision,
            &env.limits,
            Delivery::Application { to, outcome: super::applications::answer(domain, token) },
        );
    }
}
