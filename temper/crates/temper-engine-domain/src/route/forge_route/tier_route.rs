//! Deployment-started tier run tasks (temper/docs/design/domain/after-landing-runs.md, 2, temper/docs/design/domain/after-landing-storage.md, 1).
use super::{AFTER_LANDING_CODE, Box, Domain, Env, Limits, Work, entry_numbers, forge, tasks};
use jig_domain_contract::procedures;
use skein_forge::api::{Commit, Repository};
use temper_engine_domain_procedures::tier;

pub(super) fn start_tier_run(
    domain: &mut Domain,
    env: &Env<Limits>,
    repository: Repository,
    tier: Box<[u8]>,
    number: u64,
    tip: Commit,
) {
    let Some(adopted) = domain.forge.repository(repository) else {
        refuse(domain, repository, tier, number);
        return;
    };
    let project = adopted.project;
    let Some(words) = domain.forge.tier_specification(repository, &tier, number, tip) else {
        refuse(domain, repository, tier, number);
        return;
    };
    super::super::seeds::forge(
        domain,
        env,
        procedures::SeedAsk::Procedure { project },
        super::SeedDraft::Tier(Draft { repository, tier, number, tip, words }),
    );
}

fn refuse(domain: &mut Domain, repository: Repository, tier: Box<[u8]>, number: u64) {
    domain.work.push(Work::Forge(forge::Event::TierRefused { repository, tier, number }));
}

pub(in crate::route) struct Draft {
    repository: Repository,
    tier: Box<[u8]>,
    number: u64,
    tip: Commit,
    words: Box<[u8]>,
}

impl Draft {
    pub(super) fn seeded(
        self,
        domain: &mut Domain,
        env: &Env<Limits>,
        seed: Option<Box<procedures::RepairSeed>>,
    ) -> bool {
        let Self { repository, tier, number, tip, words } = self;
        let Some(seed) = seed else {
            refuse(domain, repository, tier, number);
            return false;
        };
        let task = seed.number();
        crate::route::forge_procedure(
            domain,
            procedures::Up::Repair(Box::new(procedures::Repair {
                seed: *seed,
                executor: tasks::Executor::Procedure {
                    connector: domain.config.forge_connector,
                    code: AFTER_LANDING_CODE,
                },
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words,
                    parameters: Box::new([
                        tasks::Parameter::Resource {
                            name: 1,
                            connector: domain.config.forge_connector,
                            resource: forge::tag(repository.forge, repository.repository),
                        },
                        tasks::Parameter::Bytes { name: 8, value: super::commit_text(&tip) },
                        tasks::Parameter::Bytes { name: 10, value: tier.clone() },
                        tasks::Parameter::Number { name: 11, value: number },
                    ]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
                holdings: Box::new([]),
            })),
        );
        domain.work.push(Work::Forge(forge::Event::TierTask { repository, tier, number, task }));
        true
    }
}

pub(crate) fn start_tier_step(domain: &mut Domain, env: &Env<Limits>, context: &tasks::RunContext) {
    let task = context.task;
    let released = context.due_reason == jig_domain_contract::ops::DueReason::Released;
    if !released && tier::projection_needed(&domain.forge, task, env.limits.tasks.spec_bytes) {
        tier_decision(domain, env, task, forge::TierDecision::Wait { until: Some(env.wall) }, None);
        return;
    }
    let heard = forge::TierHeard { released, message_bytes: env.limits.tasks.message_bytes };
    entry_numbers::take(domain, env, entry_numbers::Take::Tier { task, heard });
}

pub(super) fn tier_decision(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    choice: forge::TierDecision,
    projection: Option<forge::TierProjection>,
) {
    tier::tier_decision(
        &mut domain.forge,
        domain.config.forge_connector,
        &mut domain.work,
        env,
        task,
        choice,
        projection,
    );
}
