//! The root's owner ask step against the real jig admission and waits.
use super::{fresh_procedure_forge, restore_forge, task_change_row, task_event};
use crate::{Decision, Domain, Limits};
use jig_domain_authority as authority;
use jig_domain_contract::ops::WaitKind;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change::{Cause, State};

const PROJECT: u32 = 1;
const TASK: u64 = 20;
const CI: &[u8] = b".temper/ci.toml, which decides the project's gates and tiers";
const HEAD: [u8; 32] =
    [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn fixture(kind: people::Kind) -> (Domain, Env<Limits>) {
    let mut config = crate::tests::resume_fixture::config(7);
    let mut limits = crate::tests::resume_fixture::limits();
    limits.tasks.result_bytes = 128;
    limits.tasks.spec_bytes = 256;
    let kinds = Box::new([authority::Executor::Role(0)]);
    config.core.defaults.rules.ceiling.delegation.kinds = kinds.clone();
    config.core.seed_projects[0].policy.policy.ceiling.delegation.kinds = kinds;
    let (mut domain, env) = crate::tests::resume_fixture::root_with_config_and_limits(config, &limits);
    super::owner_answer::roster(&mut domain, &env, people::Role::Owner, kind);
    task_event(
        &mut domain,
        &env,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: PROJECT, period: 1, budget: 100 },
    );
    let executor =
        tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::super::CHANGE_CODE };
    let mut authority = temper_engine_step_kit::assignment::held_assignment().run.authority;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 4, depth: 2 };
    let parent = crate::tests::funded_task(TASK, PROJECT, executor, authority);
    task_event(
        &mut domain,
        &env,
        crate::tests::plain_task_batch(
            ReplyTo::new(Token::new(2)),
            tasks::Party::Deployment { project: PROJECT },
            Box::new([parent]),
        ),
    );
    let mut row = task_change_row(TASK, Some(42));
    let mut repository = super::adopted(row.repository.forge);
    repository.project = PROJECT;
    row.title = b"Gate the docs tier".as_slice().into();
    row.change.last_head = Some(HEAD);
    row.change.state = State::Queued { head: HEAD, ready_since: env.wall };
    domain.forge.restore_begin(env.wall);
    restore_forge(&mut domain, &env, forge::Stored::Repository(repository));
    // Catch-up starts with no change work; only the routed owner-wait decision is under test.
    fresh_procedure_forge(&mut domain, &env);
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    assert!(domain.tasks().procedure_due(TASK).is_some());
    (domain, env)
}

fn owner_step(domain: &mut Domain, env: &Env<Limits>, copies: u32) -> Decision {
    let mut out = Queue::uncapped();
    for _ in 0..copies {
        out.push(forge::Request::OwnerApproval { task: TASK, head: HEAD, what: CI.into(), until: env.wall });
    }
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    super::super::outputs(domain, env, &mut decision, &mut out);
    crate::route::route_into(domain, env, &mut decision);
    decision
}

fn wait(domain: &mut Domain, env: &Env<Limits>, copies: u32) {
    let decision = owner_step(domain, env, copies);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, true);
}

fn again(domain: &mut Domain, env: &Env<Limits>) {
    task_event(domain, env, tasks::Event::WakeProcedure { task: TASK });
    assert!(domain.tasks().procedure_due(TASK).is_some());
}

#[test]
fn one_step_links_an_approval_without_delegation_to_owners() {
    let (mut domain, mut env) = fixture(people::Kind::Person);
    let since = Wall::from_nanos(123);
    env.wall = since;
    wait(&mut domain, &env, 2);
    let row = domain.forge.change(TASK).unwrap();
    let ask = row.owner_ask.expect("the creating decision links the ask");
    let child = domain.tasks().task(ask.task).unwrap();
    assert_eq!((ask.revision, ask.head, ask.since), (child.revisions.person, HEAD, since));
    assert_eq!(child.requester, tasks::Party::Task(TASK));
    assert_eq!(child.executor, tasks::Executor::Person(tasks::PersonAddress::Role(0)));
    assert_eq!(child.numbers.budget, 0);
    assert_eq!(child.spec.words.as_ref(), b"Approve this change's landing as an owner?\n\n\"Gate the docs tier\" touches .temper/ci.toml, which decides the project's gates and tiers. Its head is 0123456789ab, pull request #42.");
    let tasks::Contract::Approval { state, part } = &child.contract else { panic!("the ask requires approval") };
    assert_eq!(
        state.as_ref(),
        skein_lib::bytes::concat(&[
            b"t-owner1\0",
            &PROJECT.to_be_bytes(),
            &row.repository.forge.to_be_bytes(),
            &row.repository.repository.to_be_bytes(),
            &TASK.to_be_bytes(),
            &HEAD,
        ])
        .as_ref()
    );
    assert_eq!(
        *part,
        tasks::Part {
            connector: domain.config.forge_connector,
            kind: tasks::PartKind::Procedure,
            key: tasks::PartKey::Number(TASK)
        }
    );
    let waits = domain.core().waits(TASK);
    assert_eq!(waits.own.len(), 2);
    assert_eq!(waits.own.get(0).unwrap().kind, WaitKind::SignOff);
    assert_eq!(waits.own.get(1).unwrap().kind, WaitKind::Delegate);
    again(&mut domain, &env);
    env.wall = Wall::from_nanos(124);
    wait(&mut domain, &env, 1);
    assert_eq!(domain.forge.change(TASK).unwrap().owner_ask, Some(ask));
    assert_eq!(domain.tasks().task(TASK).unwrap().delegates.as_ref(), [ask.task]);
}

#[test]
fn a_live_approval_is_relinked_instead_of_making_another() {
    let (mut domain, mut env) = fixture(people::Kind::Person);
    wait(&mut domain, &env, 1);
    let mut row = domain.forge.change(TASK).unwrap().clone();
    let original = row.owner_ask.take().unwrap();
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    assert!(domain.forge.change(TASK).unwrap().owner_ask.is_none());
    again(&mut domain, &env);
    env.wall = Wall::from_nanos(124);
    wait(&mut domain, &env, 1);
    assert_eq!(domain.forge.change(TASK).unwrap().owner_ask, Some(forge::OwnerAsk { since: env.wall, ..original }));
    assert_eq!(domain.tasks().task(TASK).unwrap().delegates.as_ref(), [original.task]);
}

#[test]
fn an_owner_service_cannot_keep_an_ask_open() {
    for already_asked in [false, true] {
        let kind = if already_asked { people::Kind::Person } else { people::Kind::Service };
        let (mut domain, env) = fixture(kind);
        let mut ask = None;
        if already_asked {
            wait(&mut domain, &env, 1);
            ask = domain.forge.change(TASK).unwrap().owner_ask;
            assert!(ask.is_some());
            super::owner_answer::roster(&mut domain, &env, people::Role::Maintainer, people::Kind::Person);
            again(&mut domain, &env);
        }
        let decision = owner_step(&mut domain, &env, 1);
        let row = domain.forge.change(TASK).unwrap();
        assert!(row.owner_ask.is_none());
        let State::Held { hold, .. } = &row.change.state else { panic!("missing person holds the change") };
        assert_eq!(hold.cause, Cause::Failed);
        let name = domain.core().project_name(PROJECT).unwrap();
        let words = skein_lib::bytes::concat(&[
            b"no person owns project ",
            name.as_bytes(),
            b", so no one can sign this change's landing, which touches ",
            CI,
            b"; make a person its owner, then release",
        ]);
        assert_eq!(hold.words, words);
        assert!(domain.tasks().task(TASK).unwrap().delegates.is_empty());
        if let Some(ask) = ask {
            let phase = &decision.ended_task(ask.task).expect("the hold decision cancels the ask").phase;
            let tasks::Phase::Ended(tasks::Ending::Cancelled { reason, .. }) = phase else {
                panic!("the ask must end by cancellation, not by an answer")
            };
            assert_eq!(reason.as_ref(), b"no person owns the project");
        }
        crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, true);
    }
}
