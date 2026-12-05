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

#[expect(clippy::manual_map, reason = "the fixture copies the project name into its admitted settings facts")]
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
    let mut settings = crate::tests::settings_facts(&domain);
    for project in &mut settings.projects {
        project.name = match jig_domain_core::test_access::core(&domain.engine).project_name(project.number) {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
    }
    domain.work_settings.revision(&settings);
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
    let context = jig_domain_core::test_access::core(&domain.engine).tasks.task_context(TASK).unwrap();
    domain.forge.keep_procedure_context(context);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.procedure_due(TASK).is_some());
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
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.procedure_due(TASK).is_some());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the assertion selects the new child in Jig’s notice")]
fn one_step_links_an_approval_without_delegation_to_owners() {
    let (mut domain, mut env) = fixture(people::Kind::Person);
    let since = Wall::from_nanos(123);
    env.wall = since;
    wait(&mut domain, &env, 2);
    let row = domain.forge.change(TASK).unwrap();
    let ask = row.owner_ask.expect("the creating decision links the ask");
    let child = jig_domain_core::test_access::core(&domain.engine).tasks.task(ask.task).unwrap();
    assert_eq!((ask.revision, ask.head, ask.since), (child.revisions.person, HEAD, since));
    let context = domain.forge.procedure_context(TASK).expect("Jig's moved procedure context");
    let told = context.delegates.iter().find(|row| row.task == ask.task).expect("Jig told the new delegate");
    assert_eq!(ask.revision, told.revisions.person);
    assert_eq!(child.requester, tasks::Party::Task(TASK));
    assert_eq!(child.executor(), tasks::Executor::Person(tasks::PersonAddress::Role(0)));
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
    let waits = jig_domain_core::test_access::core(&domain.engine).waits(TASK);
    assert_eq!(waits.own.len(), 2);
    assert_eq!(waits.own.get(0).unwrap().kind, WaitKind::SignOff);
    assert_eq!(waits.own.get(1).unwrap().kind, WaitKind::Delegate);
    again(&mut domain, &env);
    env.wall = Wall::from_nanos(124);
    wait(&mut domain, &env, 1);
    assert_eq!(domain.forge.change(TASK).unwrap().owner_ask, Some(ask));
    assert_eq!(
        jig_domain_core::test_access::core(&domain.engine).tasks.task(TASK).unwrap().delegates.as_ref(),
        [ask.task]
    );
}

#[test]
fn linking_an_approval_replaces_the_pending_role_only_wait() {
    use jig_domain_contract::{
        ops::{AtBound, Thing, WaitObject},
        procedures::{Reported, ReportedBound},
    };
    use skein_lib::List;
    use temper_client_protocol_wire::waits::{CHANGE_QUEUED, THING_OWNER_SIGN_OFF, THING_ROLE, THING_TASK};

    let (mut domain, env) = fixture(people::Kind::Person);
    let sign_off = Thing { what: THING_OWNER_SIGN_OFF, number: u64::from(PROJECT), owner: None };
    // One forge step asks for approval and reports a shortfall before the ask has a task number.
    let mut out = Queue::uncapped();
    out.push(forge::Request::OwnerApproval { task: TASK, head: HEAD, what: CI.into(), until: env.wall });
    out.push(forge::Request::Waits {
        task: TASK,
        waits: List::from_boxed(Box::new([Reported {
            kind: WaitKind::SignOff,
            object: WaitObject::Procedure {
                step: CHANGE_QUEUED,
                things: List::from_boxed(Box::new([sign_off, Thing { what: THING_ROLE, number: 0, owner: None }])),
            },
            since: env.wall,
            bound: ReportedBound::Figure(AtBound::Overdue),
        }])),
    });
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    super::super::outputs(&mut domain, &env, &mut decision, &mut out);
    crate::route::route_into(&mut domain, &env, &mut decision);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, true);

    let ask = domain.forge.change(TASK).unwrap().owner_ask.expect("the ask was linked");
    let waits = jig_domain_core::test_access::core(&domain.engine).waits(TASK);
    let wait = waits.own.get(0).expect("the sign-off wait");
    assert_eq!(wait.kind, WaitKind::SignOff);
    assert_eq!(
        wait.object,
        WaitObject::Procedure {
            step: CHANGE_QUEUED,
            things: List::from_boxed(Box::new([sign_off, Thing { what: THING_TASK, number: ask.task, owner: None }])),
        }
    );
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
    assert_eq!(
        jig_domain_core::test_access::core(&domain.engine).tasks.task(TASK).unwrap().delegates.as_ref(),
        [original.task]
    );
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
        let name = jig_domain_core::test_access::core(&domain.engine).project_name(PROJECT).unwrap();
        let words = skein_lib::bytes::concat(&[
            b"no person owns project ",
            name.as_bytes(),
            b", so no one can sign this change's landing, which touches ",
            CI,
            b"; make a person its owner, then release",
        ]);
        assert_eq!(hold.words, words);
        assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(TASK).unwrap().delegates.is_empty());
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

#[test]
fn a_closed_owner_approval_is_not_cancelled_again() {
    let (mut domain, env) = fixture(people::Kind::Person);
    wait(&mut domain, &env, 1);
    let ask = domain.forge.change(TASK).unwrap().owner_ask.unwrap();
    super::super::owner_ask::cancel(&mut domain, &env, TASK, ask.task, b"head moved");
    assert!(!domain.work.is_empty(), "the open delegate can be cancelled");
    let mut terminal = domain.forge.procedure_context(TASK).unwrap().clone();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_into(&mut domain, &env, &mut decision);
    crate::tests::accept_step(&mut domain, &env, decision);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ask.task).is_none());
    super::super::owner_ask::cancel(&mut domain, &env, TASK, ask.task, b"head moved again");
    assert!(domain.work.is_empty(), "no cancellation of an ended delegate");
    let child = terminal.delegates.first_mut().expect("the approval's last notice");
    assert_eq!(child.task, ask.task);
    child.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::new([]) });
    domain.forge.keep_procedure_context(Box::new(terminal));
    super::super::owner_ask::cancel(&mut domain, &env, TASK, ask.task, b"head moved again");
    assert!(domain.work.is_empty(), "a named terminal delegate also cannot be cancelled");
}
