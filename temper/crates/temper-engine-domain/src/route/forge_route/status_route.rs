//! Home's status procedure and its agent (temper/docs/design/domain/forge/attention.md, 3).
use super::{Box, Domain, Env, Limits, RunWorkspace, STATUS_CODE, Work, forge, tasks};
use jig_domain_contract::ops::Why;
use jig_domain_contract::procedures;
use temper_engine_domain_procedures::status;

mod roles;
pub(crate) use roles::{
    answered as read_answered, indexed as notes_indexed, recalled as notes_recalled, refused as notes_refused,
};

#[expect(clippy::match_like_matches_macro, reason = "step code tests the executor without matches!")]
pub(crate) fn status_agent(executor: tasks::Executor) -> bool {
    if let tasks::Executor::Agent { charter: super::STATUS_CHARTER } = executor { true } else { false }
}

pub(super) fn start_status_run(
    domain: &mut Domain,
    project: u32,
    party: u64,
    words: Box<[u8]>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
) {
    roles::start(domain, project, party, words, findings, signers);
}

pub(crate) fn admission(domain: &Domain, project: u32, party: u64, task: u64) -> forge::Event {
    status::admission(&domain.forge, project, party, task)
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
    let budgets = domain.deployment().budgets;
    status::start_status_step(&domain.forge, &mut domain.work, env, context, budgets);
}

pub(crate) fn step_made(domain: &mut Domain, procedure: u64, first: Option<u64>, no_account: &[u64]) {
    // The status step creates just one delegate, its agent.
    let Some(agent) = first else { return };
    if !no_account.contains(&agent) {
        return;
    }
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

fn finish_offered(domain: &mut Domain, task: u64, offer: (u16, u32, u64), report: Option<Box<[u8]>>) {
    status::finish_offered(&mut domain.work, task, offer, report);
}

pub(crate) fn refused(
    domain: &mut Domain,
    (task, step): (u64, u64),
    offer: Option<(u16, u32, u64)>,
    why: &Why,
) -> bool {
    let Some(offer @ (connector, code, offered)) = offer else { return false };
    if connector != domain.config.forge_connector || code != STATUS_CODE || offered != step {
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
            // The refused batch did not take its step. Answer the same fence without that batch.
            finish_offered(domain, task, offer, None);
            true
        }
    }
}

pub(super) fn workspace(domain: &Domain, project: u32, task: u64) -> RunWorkspace {
    status::workspace(&domain.forge, project, task)
}
