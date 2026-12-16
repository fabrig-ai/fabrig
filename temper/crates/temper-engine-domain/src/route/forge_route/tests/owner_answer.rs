//! The root admits the role on a linked owner ask, while jig admits the answer.
use super::{restore_forge, task_change_row, task_event, two_forges};
use crate::{Decision, Domain, Limits};
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use temper_engine_domain_forge as forge;

const PROJECT: u32 = 1;
const CHANGE: u64 = 20;
const ASK: u64 = 21;
const PERSON: u64 = 1;
const SIGN_IN: u64 = 10;
const HEAD: [u8; 32] = [9; 32];
const STATE: &[u8] = b"the change at its requested head";

pub(super) fn roster(domain: &mut Domain, env: &Env<Limits>, role: people::Role, kind: people::Kind) {
    let provider = match kind {
        people::Kind::Person => 3,
        people::Kind::Service => 1,
    };
    crate::tests::restore_people(
        domain,
        env,
        [
            people::Stored::Person {
                number: PERSON,
                identity: people::Identity {
                    key: people::IdentityKey { provider, subject: b"ask answerer".as_slice().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn { number: SIGN_IN, person: PERSON, expires: Wall::from_nanos(u64::MAX) },
            people::Stored::Roles { project: PROJECT, holdings: Box::new([people::Holding { person: PERSON, role }]) },
        ],
        None,
    );
    assert_eq!(jig_domain_core::test_access::core(&domain.engine).people.role(PERSON, PROJECT), Some(role));
    assert_eq!(jig_domain_core::test_access::core(&domain.engine).people.kind(PERSON), Some(kind));
}

fn fixture(linked: bool) -> (Domain, Env<Limits>) {
    let (mut domain, mut env) = two_forges();
    env.limits.tasks.result_bytes = 64;
    roster(&mut domain, &env, people::Role::Owner, people::Kind::Person);
    task_event(
        &mut domain,
        &env,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: PROJECT, period: 1, budget: 100 },
    );
    let procedure = tasks::Executor::Procedure { connector: 0, code: 1 };
    let (source, _, task) = crate::tests::live_task(None, procedure);
    let authority = jig_domain_core::test_access::core(&source.engine).tasks.task(task).unwrap().authority.clone();
    let parent = crate::tests::funded_task(CHANGE, PROJECT, procedure, authority.clone());
    task_event(
        &mut domain,
        &env,
        crate::tests::plain_task_batch(
            ReplyTo::new(Token::new(1)),
            tasks::Party::Deployment { project: PROJECT },
            Box::new([parent]),
        ),
    );
    let mut ask =
        crate::tests::funded_task(ASK, PROJECT, tasks::Executor::Person(tasks::PersonAddress::Role(0)), authority);
    ask.contract = tasks::Contract::Approval {
        state: STATE.into(),
        part: tasks::Part { connector: 1, kind: tasks::PartKind::Resource, key: tasks::PartKey::Number(CHANGE) },
    };
    task_event(
        &mut domain,
        &env,
        crate::tests::plain_task_batch(ReplyTo::new(Token::new(2)), tasks::Party::Task(CHANGE), Box::new([ask])),
    );
    let mut row = task_change_row(CHANGE, Some(1));
    let mut repository = domain.forge.repository(row.repository).unwrap().clone();
    repository.project = PROJECT;
    restore_forge(&mut domain, &env, forge::Stored::Repository(repository));
    row.change.last_head = Some(HEAD);
    if linked {
        let revision = jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().revisions.person;
        row.owner_ask = Some(forge::OwnerAsk { task: ASK, revision, head: HEAD, since: env.wall });
    }
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    super::fresh_procedure_forge(&mut domain, &env);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).is_some());
    (domain, env)
}

fn take() -> Op {
    Op::TakePerson { task: ASK }
}

fn answer(domain: &Domain, result: people::PersonResult) -> Op {
    Op::AnswerPerson {
        task: ASK,
        revision: jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().revisions.person,
        result,
    }
}

fn approve(domain: &Domain) -> Op {
    answer(domain, people::PersonResult::Approved { state: STATE.into(), words: None })
}

fn act(domain: &mut Domain, env: &Env<Limits>, key: u8, op: Op, refused: bool) {
    let by = Actor::Party { sign_in: SIGN_IN, key: [key; 16], reply: ReplyTo::new(Token::new(u64::from(key))) };
    let act = Act::one(by, ApplicationScope::Project(PROJECT), op);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::party_act(domain, env, &mut decision, Box::new(act), None, Box::new([]), Box::new([]));
    if refused {
        assert!(domain.work.is_empty(), "refused before reaching jig");
        crate::tests::accept_step(domain, env, decision);
        let mut out = Queue::uncapped();
        crate::release(domain, env, &mut out);
        for request in &out {
            if let crate::Request::Party(crate::PartyRequest::Deliver(crate::Delivery::WebReply {
                reply: people::Reply::Refused(people::Refusal::Unknown),
                ..
            })) = request
            {
                return;
            }
        }
        panic!("the root refuses as jig does for a task not addressed to this party");
    }
    assert!(!domain.work.is_empty(), "not refused by the root");
    crate::route::route_into(domain, env, &mut decision);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, true);
}

#[test]
fn a_direct_approval_refuses_both_a_service_and_a_person_of_another_role() {
    let (mut domain, env) = fixture(true);
    let mut row = domain.forge.change(CHANGE).unwrap().clone();
    row.direct = true;
    let ask = row.owner_ask.take().unwrap();
    let key = forge::ApprovalKey { scope: PROJECT, rule: 2, role: people::Role::Maintainer.number() };
    row.direct_approvals = Some(Box::new(forge::DirectApprovals {
        head: HEAD,
        asks: Box::new([forge::RuleApprovalAsk { key, ask }]),
        ..forge::DirectApprovals::default()
    }));
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    for (role, kind, key) in
        [(people::Role::Maintainer, people::Kind::Service, 1), (people::Role::Owner, people::Kind::Person, 3)]
    {
        roster(&mut domain, &env, role, kind);
        act(&mut domain, &env, key, take(), true);
        let op = approve(&domain);
        act(&mut domain, &env, key + 1, op, true);
    }
}

#[test]
fn a_linked_ask_screens_take_and_answer_against_the_current_person_owner() {
    let (mut domain, mut env) = fixture(true);
    roster(&mut domain, &env, people::Role::Maintainer, people::Kind::Person);
    act(&mut domain, &env, 1, take(), true);
    let op = approve(&domain);
    act(&mut domain, &env, 2, op, true);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().taken_by().is_none());

    roster(&mut domain, &env, people::Role::Owner, people::Kind::Service);
    act(&mut domain, &env, 3, take(), true);
    let op = approve(&domain);
    act(&mut domain, &env, 4, op, true);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().taken_by().is_none());

    // Jig offers the stalled ask to a maintainer, who still cannot take or answer it.
    let wait = jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().person_wait().unwrap();
    env.wall = wait.deadline;
    env.now = Time::from_nanos(wait.deadline.as_nanos());
    let holder = tasks::PersonAddress::Role(people::Role::Maintainer.number());
    task_event(
        &mut domain,
        &env,
        tasks::Event::PersonStallNotice { task: ASK, message: Some(31), offer: Some(holder) },
    );
    assert_eq!(
        jig_domain_core::test_access::core(&domain.engine)
            .tasks
            .task(ASK)
            .unwrap()
            .person_wait()
            .unwrap()
            .offer
            .unwrap()
            .holder,
        holder
    );
    roster(&mut domain, &env, people::Role::Maintainer, people::Kind::Person);
    act(&mut domain, &env, 5, take(), true);
    let op = approve(&domain);
    act(&mut domain, &env, 6, op, true);

    roster(&mut domain, &env, people::Role::Owner, people::Kind::Person);
    act(&mut domain, &env, 7, take(), false);
    assert_eq!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().taken_by(), Some(PERSON));
    roster(&mut domain, &env, people::Role::Maintainer, people::Kind::Person);
    let op = approve(&domain);
    act(&mut domain, &env, 8, op, true);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().person_answer().is_none());

    roster(&mut domain, &env, people::Role::Owner, people::Kind::Person);
    let op = approve(&domain);
    act(&mut domain, &env, 9, op, false);
    let row = domain.forge.change(CHANGE).unwrap();
    assert!(row.owner_ask.is_none());
    let signed = forge::SignOff { person: PERSON, head: HEAD, at: env.wall };
    assert_eq!(row.owner_signed, Some(signed));
    let eligible = |domain: &Domain| {
        let roster = jig_domain_core::test_access::project_roster(&domain.engine, PROJECT);
        super::super::effect_routes::owner_sign_off(domain.forge.change(CHANGE).unwrap(), &roster)
    };
    assert_eq!(eligible(&domain), Some(signed));
    roster(&mut domain, &env, people::Role::Maintainer, people::Kind::Person);
    assert_eq!(eligible(&domain), None, "the answer remains recorded but the signer has lost the role");
    roster(&mut domain, &env, people::Role::Owner, people::Kind::Service);
    assert_eq!(eligible(&domain), None, "an owner service does not count");
}

#[test]
fn a_role_holding_service_can_still_take_and_answer_an_unlinked_person_task() {
    let (mut domain, env) = fixture(false);
    roster(&mut domain, &env, people::Role::Owner, people::Kind::Service);
    act(&mut domain, &env, 11, take(), false);
    assert_eq!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).unwrap().taken_by(), Some(PERSON));
    let op = approve(&domain);
    act(&mut domain, &env, 12, op, false);
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(ASK).is_none());
    assert!(domain.forge.change(CHANGE).unwrap().owner_signed.is_none());
}

#[test]
fn jig_supplies_the_words_for_an_owner_who_declines_without_them() {
    let (mut domain, env) = fixture(true);
    act(&mut domain, &env, 13, take(), false);
    let op = answer(&domain, people::PersonResult::Failure { reason: Box::new([]) });
    act(&mut domain, &env, 14, op, false);
    let row = domain.forge.change(CHANGE).unwrap();
    assert_eq!(row.owner_words.as_deref(), Some(b"Its person declared failure without a reason.".as_slice()));
    assert!(row.owner_ask.is_none());
}
