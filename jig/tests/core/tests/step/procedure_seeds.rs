//! Deployment procedures spend at the effect (jig/docs/design/domain/authority.md, 6, and jig/docs/design/domain/authority-budgets.md, 1).
use crate::first_support::{effect_kind, open_first, with_effects};
use core::effects::connector;
use jig_core_world::fixtures::{CONNECTOR, PROJECT};
use jig_core_world::{
    test_support::{answer_connector, request_effect_owner, request_seed},
    world::fixture,
};
use jig_domain_authority as authority;
use jig_domain_contract as jig;
use jig_domain_contract::{Up, effects, procedures};
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

const PERSON: u64 = 1;
const PERIOD: u64 = 1;
const PROCEDURE: u32 = 1;
const CHARTER: u32 = 1;
const PERIOD_BUDGET: u64 = 1000; // The core world's configured project spend.
const EFFECT_PRICE: u64 = 3; // The core world's connector effect maximum.
const EFFECT_KIND: u16 = 5;
const PERIOD_FUNDER: tasks::Funder = tasks::Funder::Period { project: PROJECT, period: PERIOD };
const POOL_FUNDER: tasks::Funder = tasks::Funder::Pool { project: PROJECT, person: PERSON, period: PERIOD };
const EXECUTOR: tasks::Executor = tasks::Executor::Procedure { connector: CONNECTOR, code: PROCEDURE };

fn collect(mut out: Queue<core::Request>) -> Vec<core::Request> {
    let mut requests = Vec::new();
    while let Some(request) = out.pop() {
        requests.push(request);
    }
    requests
}

fn period(domain: &mut core::engine::Engine, env: &Env<core::Limits>, period: u64, budget: u64) -> Vec<core::Request> {
    use core::engine::application;
    collect(jig_core_kit::fixtures::step_engine(
        domain,
        env,
        core::Event::Application(application::In::Period { project: PROJECT, period, budget, next: None }),
    ))
}

fn seeded_core() -> (core::engine::Engine, Env<core::Limits>) {
    seeded_with_budgets(core::settings::Budgets::On)
}

fn seeded_with_budgets(budgets: core::settings::Budgets) -> (core::engine::Engine, Env<core::Limits>) {
    let (mut config, limits) = fixture(1900, false);
    config.core.budgets = budgets;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.engine };
    let domain = with_effects(config.core, &env.limits, &[effect_kind(EFFECT_KIND, false)]);
    let domain = open_first(domain, &env);
    (domain, env)
}

fn reserved_period(pool: u64) -> (core::engine::Engine, Env<core::Limits>) {
    reserved_with_budgets(pool, core::settings::Budgets::On)
}

fn reserved_with_budgets(pool: u64, budgets: core::settings::Budgets) -> (core::engine::Engine, Env<core::Limits>) {
    let (mut domain, env) = seeded_with_budgets(budgets);
    period(&mut domain, &env, PERIOD, PERIOD_BUDGET);
    tasks::step(
        &mut test_access::core_mut(&mut domain).tasks,
        &env.with(env.limits.tasks),
        tasks::Event::CarvePool {
            reply_to: ReplyTo::new(Token::new(2)),
            project: PROJECT,
            person: PERSON,
            period: PERIOD,
            budget: pool,
        },
        &mut Queue::uncapped(),
    );
    (domain, env)
}

fn spec() -> tasks::Spec {
    tasks::Spec {
        job: None,
        asks: false,
        words: b"deployment procedure".as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
    }
}

fn admit(
    domain: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    seed: procedures::RepairSeed,
    executor: tasks::Executor,
) -> u64 {
    let number = seed.number();
    let repair = procedures::Repair {
        seed,
        executor,
        spec: spec(),
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        holdings: Box::new([]),
    };
    answer_connector(domain, env, CONNECTOR, Up::Procedures(procedures::Up::Repair(Box::new(repair))));
    number
}

fn procedure(domain: &mut core::engine::Engine, env: &Env<core::Limits>) -> u64 {
    let seed = request_seed(domain, env, CONNECTOR, procedures::SeedAsk::Procedure { project: PROJECT })
        .expect("policy and task number exist");
    admit(domain, env, seed, EXECUTOR)
}

fn step(
    domain: &mut core::engine::Engine,
    env: &Env<core::Limits>,
    task: u64,
    decision: core::ProcedureStep,
) -> Vec<core::Request> {
    let (_, _, step) = test_access::core(domain).tasks.procedure_due(task).expect("procedure is due");
    collect(jig_core_world::test_support::answer_connector(
        domain,
        env,
        CONNECTOR,
        Up::Procedures(jig::procedures::Up::Step { task, step, code: PROCEDURE, decision }),
    ))
}

fn numbers(domain: &core::Core, funder: tasks::Funder) -> tasks::Numbers {
    domain.tasks.funding(funder).expect("opened funding source").numbers
}

#[test]
fn a_procedure_task_with_no_agent_is_made_while_the_period_is_reserved_whole() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let before = [numbers(test_access::core(&domain), PERIOD_FUNDER), numbers(test_access::core(&domain), POOL_FUNDER)];
    let task = procedure(&mut domain, &env);
    let row = test_access::core(&domain).tasks.task(task).expect("zero-budget procedure admitted");
    assert_eq!(row.numbers, tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 });
    assert_eq!(row.authority.budget.spend, 0);
    assert_eq!(row.requester, tasks::Party::Deployment { project: PROJECT });
    assert_eq!(row.funder, PERIOD_FUNDER);
    assert_eq!(row.executor(), EXECUTOR);
    step(&mut domain, &env, task, core::ProcedureStep::new(core::StepEnd::Wait));
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("waiting procedure").attempt, 1);
    drop(answer_connector(&mut domain, &env, CONNECTOR, Up::Procedures(procedures::Up::Wake { task })));
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() };
    step(&mut domain, &env, task, core::ProcedureStep::new(core::StepEnd::Result(result.clone())));
    drop(answer_connector(&mut domain, &env, CONNECTOR, Up::Effects(effects::Up::Closed { task })));
    let ended = collect(answer_connector(&mut domain, &env, CONNECTOR, Up::Effects(effects::Up::Released { task })));
    assert!(ended.iter().any(|request| matches!(request,
        core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::Ended(row))))
            if row.number == task && row.phase == tasks::Phase::Ended(tasks::Ending::Done(result.clone()))
    )));
    assert_eq!(
        [numbers(test_access::core(&domain), PERIOD_FUNDER), numbers(test_access::core(&domain), POOL_FUNDER)],
        before
    );
    assert_eq!(before[0], tasks::Numbers { budget: PERIOD_BUDGET, spent: 0, spent_below: 0, reserved: PERIOD_BUDGET });
}

#[test]
fn a_repair_that_runs_an_agent_still_waits_for_unreserved_spend() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    assert!(request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Repair { project: PROJECT }).is_none());
}

#[test]
fn a_repair_with_unreserved_spend_keeps_its_funded_budget() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET - EFFECT_PRICE);
    let seed = request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Repair { project: PROJECT })
        .expect("unreserved spend funds a repair");
    let task = admit(&mut domain, &env, seed, EXECUTOR);
    let row = test_access::core(&domain).tasks.task(task).expect("funded repair admitted");
    assert_eq!(row.numbers.budget, EFFECT_PRICE);
    assert_eq!(row.authority.budget.spend, EFFECT_PRICE);
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER).reserved, PERIOD_BUDGET);
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let made = effect(&mut domain, &env, task);
    assert!(
        made.iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("funded repair").numbers.spent, EFFECT_PRICE);
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER), before);
}

#[test]
fn a_zero_budget_procedure_cannot_delegate_a_run_that_spends() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let mut given = test_access::core(&domain).tasks.task(task).expect("procedure").authority.clone();
    given.budget.spend = EFFECT_PRICE;
    given.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let member = core::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Agent { charter: CHARTER },
        spec: spec(),
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        authority: given,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    };
    let context = test_access::core(&domain).tasks.delegation(task).expect("procedure delegation");
    let mut findings = Queue::uncapped();
    let mut authority = test_access::core(&domain).authority.policy(PROJECT).expect("policy").ceiling.clone();
    authority.budget.spend = EFFECT_PRICE;
    authority.delegation = authority::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let checked = test_access::core(&domain).connector_batch_admit(
        PROJECT,
        &context.authority,
        context.numbers,
        context.tasks_left,
        Box::new([authority::Delegate {
            executor: authority::Executor::Charter(CHARTER),
            authority,
            symbolic: Box::new([]),
        }]),
        &mut findings,
    );
    assert_ne!(checked.answer, authority::Answer::Allow);
    assert!(
        std::iter::from_fn(|| findings.pop())
            .any(|finding| matches!(finding, authority::Finding::Spend { source: authority::Source::Task }))
    );
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let requests = step(
        &mut domain,
        &env,
        task,
        core::ProcedureStep {
            card: None,
            ops: Box::new([jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::Tasks(Box::new([member])),
            }]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    );
    assert!(requests.iter().any(|request| matches!(
        request,
        core::Request::Ask(_, jig::Ask::Procedures(jig::procedures::Ask::StepRefused { .. }))
    )));
    assert!(test_access::core(&domain).tasks.task(task).expect("procedure").delegates.is_empty());
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER), before);
}

#[test]
fn a_procedure_seed_cannot_admit_an_agent_executor() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let seed = request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Procedure { project: PROJECT })
        .expect("procedure seed");
    let task = admit(&mut domain, &env, seed, tasks::Executor::Agent { charter: CHARTER });
    assert!(test_access::core(&domain).tasks.task(task).is_none());
}

fn description() -> connector::EffectDescription {
    connector::EffectDescription {
        connector: CONNECTOR,
        purpose: 19,

        effect: authority::Effect {
            connector: CONNECTOR,
            kind: EFFECT_KIND,
            name: authority::Name { segments: Box::new([Box::from([1]), Box::from([1])]) },
            state: [13; 32],
            price: Some(EFFECT_PRICE),
            access: authority::EffectAccess::Owned,
            additional: Box::new([]),
            guards: Box::new([]),
        },
    }
}

fn effect(domain: &mut core::engine::Engine, env: &Env<core::Limits>, task: u64) -> Vec<core::Request> {
    let (_, _, step) = test_access::core(domain).tasks.procedure_due(task).expect("effect's procedure is due");
    let owner = request_effect_owner(domain, env, CONNECTOR);
    drop(answer_connector(
        domain,
        env,
        CONNECTOR,
        Up::Effects(effects::Up::Start { owner, origin: core::EffectOrigin::Procedure { task, step, entry: None } }),
    ));
    collect(answer_connector(
        domain,
        env,
        CONNECTOR,
        Up::Effects(effects::Up::Described { owner, description: Box::new(description()) }),
    ))
}

#[test]
fn a_zero_budget_procedures_priced_effect_waits_then_spends_only_the_unreserved_period() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let before = [numbers(test_access::core(&domain), PERIOD_FUNDER), numbers(test_access::core(&domain), POOL_FUNDER)];
    let waiting = effect(&mut domain, &env, task);
    assert!(waiting.iter().any(|request| matches!(
        request,
        core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Drop { answer: authority::Answer::Wait, .. }))
    )));
    assert!(
        !waiting
            .iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. })))),
        "{waiting:?}"
    );
    assert_eq!(
        [numbers(test_access::core(&domain), PERIOD_FUNDER), numbers(test_access::core(&domain), POOL_FUNDER)],
        before
    );
    // Free exactly the effect's price; the people's remaining reservation stays intact.
    tasks::step(
        &mut test_access::core_mut(&mut domain).tasks,
        &env.with(env.limits.tasks),
        tasks::Event::ResizePool {
            reply_to: ReplyTo::new(Token::new(3)),
            project: PROJECT,
            person: PERSON,
            period: PERIOD,
            budget: PERIOD_BUDGET - EFFECT_PRICE,
        },
        &mut Queue::uncapped(),
    );
    drop(answer_connector(&mut domain, &env, CONNECTOR, Up::Procedures(procedures::Up::Wake { task })));
    let made = effect(&mut domain, &env, task);
    assert!(
        made.iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. })))),
        "{made:?}"
    );
    assert_eq!(
        numbers(test_access::core(&domain), PERIOD_FUNDER),
        tasks::Numbers {
            budget: PERIOD_BUDGET,
            spent: EFFECT_PRICE,
            spent_below: 0,
            reserved: PERIOD_BUDGET - EFFECT_PRICE,
        }
    );
    assert_eq!(
        numbers(test_access::core(&domain), POOL_FUNDER),
        tasks::Numbers { budget: PERIOD_BUDGET - EFFECT_PRICE, spent: 0, spent_below: 0, reserved: 0 }
    );
    assert_eq!(
        test_access::core(&domain).tasks.task(task).expect("procedure").numbers,
        tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 }
    );
    assert!(
        made.iter().any(|request| matches!(request,
            core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::Ledger(row))))
                if row.funder == PERIOD_FUNDER && row.numbers.spent == EFFECT_PRICE
        )),
        "the effect's decision saves its period charge"
    );
}

#[test]
fn budgets_off_charges_a_zero_budget_procedures_effect_to_a_fully_reserved_period() {
    let (mut domain, env) = reserved_with_budgets(PERIOD_BUDGET, core::settings::Budgets::Off);
    let task = procedure(&mut domain, &env);
    let made = effect(&mut domain, &env, task);
    assert!(
        made.iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. })))),
        "{made:?}"
    );
    assert_eq!(
        numbers(test_access::core(&domain), PERIOD_FUNDER),
        tasks::Numbers { budget: PERIOD_BUDGET, spent: EFFECT_PRICE, spent_below: 0, reserved: PERIOD_BUDGET }
    );
    assert_eq!(
        numbers(test_access::core(&domain), POOL_FUNDER),
        tasks::Numbers { budget: PERIOD_BUDGET, spent: 0, spent_below: 0, reserved: 0 }
    );
}

#[test]
fn budgets_off_charges_a_priced_effect_past_the_tasks_budget() {
    let short = EFFECT_PRICE - 1;
    let (mut domain, env) = reserved_with_budgets(PERIOD_BUDGET - short, core::settings::Budgets::Off);
    let seed = request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Repair { project: PROJECT })
        .expect("the repair still takes the unreserved amount");
    let task = admit(&mut domain, &env, seed, EXECUTOR);
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let made = effect(&mut domain, &env, task);
    assert!(
        made.iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. })))),
        "{made:?}"
    );
    let row = test_access::core(&domain).tasks.task(task).expect("repair");
    assert_eq!(row.numbers, tasks::Numbers { budget: short, spent: EFFECT_PRICE, spent_below: 0, reserved: 0 });
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER), before);
}

#[test]
fn a_procedure_opens_its_period_without_reserving_any_spend() {
    let (mut domain, env) = seeded_core();
    let task = procedure(&mut domain, &env);
    let initial = tasks::Funder::Period { project: PROJECT, period: 0 };
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("admitted procedure").funder, initial);
    assert_eq!(
        numbers(test_access::core(&domain), initial),
        tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 }
    );
}

#[test]
fn a_procedure_seed_needs_a_project_policy() {
    const UNKNOWN_PROJECT: u32 = 2; // Only project 1 is configured.
    let (mut domain, env) = seeded_core();
    assert!(
        request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Procedure { project: UNKNOWN_PROJECT })
            .is_none()
    );
}

#[test]
fn a_procedure_seed_needs_an_unused_task_number() {
    let (mut domain, env) = seeded_core();
    let mut deployment = test_access::core(&domain).counters.deployment();
    deployment.tasks = u64::MAX;
    test_access::core_mut(&mut domain).counters = core::Counters::new(deployment);
    assert!(request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Procedure { project: PROJECT }).is_none());
}

#[test]
fn a_priced_procedure_effect_waits_when_one_unit_is_missing() {
    const SHORT_BY: u64 = 1; // The unavailable side of the effect's exact price.
    let (mut domain, env) = reserved_period(PERIOD_BUDGET - EFFECT_PRICE + SHORT_BY);
    let task = procedure(&mut domain, &env);
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let requests = effect(&mut domain, &env, task);
    assert!(requests.iter().any(|request| matches!(
        request,
        core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Drop { answer: authority::Answer::Wait, .. }))
    )));
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER), before);
}

#[test]
fn a_zero_budget_agent_or_person_seed_cannot_make_a_task_or_open_a_period() {
    for executor in
        [tasks::Executor::Agent { charter: CHARTER }, tasks::Executor::Person(tasks::PersonAddress::Person(PERSON))]
    {
        let (mut domain, env) = seeded_core();
        let seed = request_seed(&mut domain, &env, CONNECTOR, procedures::SeedAsk::Procedure { project: PROJECT })
            .expect("procedure seed");
        let task = admit(&mut domain, &env, seed, executor);
        assert!(test_access::core(&domain).tasks.task(task).is_none());
        assert!(
            test_access::core(&domain).tasks.funding(tasks::Funder::Period { project: PROJECT, period: 0 }).is_none()
        );
    }
}

#[test]
fn a_procedures_effect_checks_both_price_ceilings_before_period_funds() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let mut description = description();
    description.effect.price = Some(PERIOD_BUDGET + 1);
    let mut findings = Queue::uncapped();
    assert_eq!(
        test_access::core(&domain).connector_effect_admit(task, &description, env.wall, &[], &mut findings),
        authority::Answer::Refuse
    );
    let findings: Vec<_> = std::iter::from_fn(|| findings.pop()).collect();
    for source in [authority::Source::Project, authority::Source::Deployment] {
        assert!(findings.contains(&authority::Finding::Price { source }), "{findings:?}");
    }
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("procedure").authority.budget.spend, 0);
}

#[test]
fn a_procedures_effect_still_needs_a_grant_while_period_funds_are_short() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let mut description = description();
    description.effect.kind = EFFECT_KIND + 1;
    let mut findings = Queue::uncapped();
    assert_eq!(
        test_access::core(&domain).connector_effect_admit(task, &description, env.wall, &[], &mut findings),
        authority::Answer::Refuse
    );
    let findings: Vec<_> = std::iter::from_fn(|| findings.pop()).collect();
    for source in [authority::Source::Task, authority::Source::Project, authority::Source::Deployment] {
        assert!(findings.contains(&authority::Finding::Grant { source }), "{findings:?}");
    }
}

#[test]
fn an_unpriced_procedure_effect_needs_no_unreserved_period_spend() {
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let mut description = description();
    description.effect.price = None;
    let mut findings = Queue::uncapped();
    assert_eq!(
        test_access::core(&domain).connector_effect_admit(task, &description, env.wall, &[], &mut findings),
        authority::Answer::Allow
    );
    assert!(findings.is_empty());
    assert_eq!(numbers(test_access::core(&domain), PERIOD_FUNDER), before);
}

#[test]
fn a_procedures_priced_effect_uses_the_current_period() {
    const NEXT_PERIOD: u64 = PERIOD + 1;
    let (mut domain, env) = reserved_period(PERIOD_BUDGET);
    let task = procedure(&mut domain, &env);
    let before = numbers(test_access::core(&domain), PERIOD_FUNDER);
    let opened = period(&mut domain, &env, NEXT_PERIOD, EFFECT_PRICE);
    assert!(opened.iter().any(|request| matches!(request,
        core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::ClosedLedger(row))))
            if row.funder == PERIOD_FUNDER && row.numbers.spent == before.spent
    )));
    assert!(test_access::core(&domain).tasks.funding(PERIOD_FUNDER).is_none());
    let made = effect(&mut domain, &env, task);
    assert!(
        made.iter()
            .any(|request| matches!(request, core::Request::Ask(_, jig::Ask::Effects(jig::effects::Ask::Keep { .. }))))
    );
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("procedure").funder, PERIOD_FUNDER);
    assert_eq!(
        numbers(test_access::core(&domain), tasks::Funder::Period { project: PROJECT, period: NEXT_PERIOD }).spent,
        EFFECT_PRICE
    );
    assert_eq!(test_access::core(&domain).tasks.task(task).expect("procedure").numbers.spent, 0);
}
