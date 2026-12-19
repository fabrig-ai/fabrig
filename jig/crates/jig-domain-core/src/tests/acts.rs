//! Offers and the authenticated entrance share their current authority facts.

pub(in crate::tests) mod conversations;
pub(in crate::tests) mod decision_effects;
pub(in crate::tests) mod escalation;
pub(in crate::tests) mod kind_order;
pub(in crate::tests) mod proposals;
pub(in crate::tests) mod tracking;

mod classifiers;
mod widening;
mod widening_funds;

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::{
    acts as offers,
    acts::{Act, Admission, Beyond, Bounds},
    routing::party::dispatch::Control,
    tests::*,
};
use jig_domain_contract::ops;

fn creator() -> crate::acts::bounds::Creator {
    crate::acts::bounds::Creator { project: 1, person: 1, role: people::Role::Owner }
}

fn policy_holder(numbers: &[u32]) -> offers::Recipient {
    let mut roles = List::with_capacity(u32::try_from(numbers.len()).unwrap());
    for number in numbers {
        roles.push(*number).unwrap();
    }
    offers::Recipient::Roles { project: 1, roles }
}

fn holding(core: &mut Core, limits: &Limits, role: people::Role) {
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Roles { project: 1, holdings: Box::new([people::Holding { person: 1, role }]) },
        &mut out,
    );
}

fn policy(core: &mut Core, accept: bool, period: u64) {
    let mut value = core.authority.policy(1).unwrap().clone();
    value.roles[0].decides = if accept { authority::Proposals::ALL } else { authority::Proposals(16) };
    value.roles[0].period_spend = period;
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy: value }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Changed { project: 1 }));
}

#[test]
fn a_goal_within_its_offer_is_direct_and_a_supported_goal_beyond_it_is_proposed() {
    let (core, limits) = core();
    let Admission::Bounded { within: Bounds::Create { budget, pool_left, charters, .. }, beyond } =
        fixtures::creating(&core, &limits, 1, 1)
    else {
        panic!("bounded goal")
    };
    assert_eq!((budget, pool_left), (500, 500));
    assert_eq!(charters.as_slice(), &[1]);
    assert_eq!(beyond, Beyond::Proposed { to: policy_holder(&[0]) });
    let started = crate::acts::bounds::create_start(
        &core,
        creator(),
        tasks::Executor::Agent { charter: 1 },
        budget,
        None,
        limits.tasks.tree_tasks,
    )
    .unwrap();
    assert_eq!(started.authority.budget.spend, budget);
    assert_eq!(
        crate::acts::bounds::create_start(
            &core,
            creator(),
            tasks::Executor::Agent { charter: 1 },
            budget + 1,
            None,
            limits.tasks.tree_tasks
        )
        .unwrap_err(),
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 501, left: 500 },
            proposable: Some(people::Accepter::Role(0))
        }
    );
    assert_eq!(
        crate::acts::bounds::create_start(
            &core,
            creator(),
            tasks::Executor::Agent { charter: 2 },
            budget,
            None,
            limits.tasks.tree_tasks
        )
        .unwrap_err(),
        people::Refusal::NotOffered
    );
}

#[test]
fn a_goal_without_an_accepting_role_reports_the_same_refusal_in_its_bound_and_admission() {
    let (mut core, limits) = core();
    policy(&mut core, false, 500);
    let Admission::Bounded { beyond: Beyond::Refused(why), .. } = fixtures::creating(&core, &limits, 1, 1) else {
        panic!("unproposable bound")
    };
    assert_eq!(
        why,
        people::Refusal::Authority { lacking: people::Lack::Approver, proposable: Some(people::Accepter::Nobody) }
    );
    assert_eq!(
        crate::acts::bounds::create_start(
            &core,
            creator(),
            tasks::Executor::Agent { charter: 1 },
            501,
            None,
            limits.tasks.tree_tasks
        )
        .unwrap_err(),
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 501, left: 500 },
            proposable: Some(people::Accepter::Nobody)
        }
    );
    let started = crate::acts::bounds::create_start(
        &core,
        creator(),
        tasks::Executor::Agent { charter: 1 },
        100,
        None,
        limits.tasks.tree_tasks,
    )
    .unwrap();
    assert_eq!(started.authority.budget.spend, 100);
}

#[test]
fn a_policy_proposal_names_every_eligible_role_without_choosing_one_holder() {
    let (mut core, mut limits) = core();
    limits.authority.roles = 3;
    let mut policy = core.authority.policy(1).unwrap().clone();
    let mut second = policy.roles[0].clone();
    second.number = 4;
    let mut third = second.clone();
    third.number = 5;
    third.decides = authority::Proposals(16);
    policy.roles = Box::new([policy.roles[0].clone(), second, third]);
    core.authority = authority::Domain::new(core.authority.rules().clone(), limits.authority).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    let Admission::Bounded { beyond, .. } = fixtures::creating(&core, &limits, 1, 1) else { panic!("bounded goal") };
    assert_eq!(beyond, Beyond::Proposed { to: policy_holder(&[0, 4]) });
    assert_eq!(
        crate::acts::bounds::create_start(
            &core,
            creator(),
            tasks::Executor::Agent { charter: 1 },
            501,
            None,
            limits.tasks.tree_tasks
        )
        .unwrap_err(),
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 501, left: 500 },
            proposable: Some(people::Accepter::Role(0))
        }
    );
}

#[test]
fn an_amendment_uses_live_pool_and_remaining_task_facts_and_preserves_narrowing() {
    let (mut core, limits) = core();
    policy(&mut core, true, 1000);
    make_task(&mut core, &limits, 1);
    send_task(
        &mut core,
        &limits,
        tasks::Event::CarvePool {
            reply_to: ReplyTo::new(Token::new(2)),
            project: 1,
            person: 1,
            period: 1,
            budget: 600,
        },
    );
    let Admission::Bounded { within: Bounds::Amend { budget_left, authority, ceiling, .. }, beyond } =
        offers::admit(&core, &limits, 1, Act::Amend, &Subject::Task { task: 1 }, Wall::EPOCH)
    else {
        panic!("bounded amendment")
    };
    assert_eq!(budget_left, 400);
    assert_eq!(authority.ceiling.spend, 500);
    assert_eq!(ceiling.ceiling.spend, core.authority.policy(1).unwrap().ceiling.budget.spend);
    assert_eq!(authority.tasks, core.authority.role(1, 0).unwrap().authority.delegation.tasks);
    assert_eq!(beyond, Beyond::Proposed { to: policy_holder(&[0]) });
    let mut after = core.tasks.task(1).unwrap().authority.clone();
    after.budget.spend = 550;
    let mut change = tasks::Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: Some(after),
        llm: None,
        release: None,
        reason: Box::new([]),
    };
    assert_eq!(
        core.amend_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 1 },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Err(people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 550, left: 500 },
            proposable: Some(people::Accepter::Role(0))
        })
    );
    policy(&mut core, false, 1000);
    let Admission::Bounded { beyond: Beyond::Refused(why), .. } =
        offers::admit(&core, &limits, 1, Act::Amend, &Subject::Task { task: 1 }, Wall::EPOCH)
    else {
        panic!("unproposable amendment")
    };

    assert_eq!(
        why,
        people::Refusal::Authority { lacking: people::Lack::Approver, proposable: Some(people::Accepter::Nobody) }
    );
    assert_eq!(
        core.amend_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 1 },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Err(people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 550, left: 500 },
            proposable: Some(people::Accepter::Nobody)
        })
    );
    change.authority.as_mut().unwrap().budget.spend = 90;
    assert_eq!(
        core.amend_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 1 },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Ok(true)
    );
}

#[test]
fn an_observers_core_role_refusals_match_their_offers() {
    let (mut core, limits) = core();
    holding(&mut core, &limits, people::Role::Observer);
    let project = Subject::Project { project: 1 };
    let expected = people::Refusal::Role { held: Some(people::Role::Observer) };
    for act in [Act::Reorder, Act::Adopt, Act::ChangePolicy, Act::SetRoles, Act::MakeService, Act::SetPool] {
        assert_eq!(offers::admit(&core, &limits, 1, act, &project, Wall::EPOCH), Admission::Refused(expected.clone()));
    }
    core.people = people::Domain::new(&limits.people, Box::new([]), 2, Box::new([]));
    core.people.start_restore(Wall::EPOCH);
    let mut child = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    people::step(
        &mut core.people,
        &env,
        people::Event::Restore {
            record: people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                    login: b"owner".as_slice().into(),
                    name: b"A Person".as_slice().into(),
                },
            },
        },
        &mut child,
    );
    people::step(
        &mut core.people,
        &env,
        people::Event::Restore {
            record: people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Observer }]),
            },
        },
        &mut child,
    );
    people::step(
        &mut core.people,
        &env,
        people::Event::Restore {
            record: people::Stored::SignIn {
                number: 9,
                person: 1,
                expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()),
            },
        },
        &mut child,
    );
    finish_people(&mut core.people, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people });
    for (index, ask) in [
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::SetPool { person: 1, budget: 1 },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::SetRoles { holdings: Box::new([]) },
        ),
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::MakeService { name: b"service".as_slice().into(), role: people::Role::Member },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            offers::request(
                &core,
                &limits,
                1,
                1,
                Some(people::Role::Observer),
                ask.clone().single().unwrap(),
                Wall::EPOCH
            ),
            Err(expected.clone())
        );
        let key = [u8::try_from(index).unwrap(); 16];
        let outcome = people::Outcome::refused(expected.clone());
        for replay in [false, true] {
            let out = step(
                &mut core,
                &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
                CoreEvent::Act {
                    act: Box::new({
                        let intent = ask.clone();
                        ops::Act {
                            by: ops::Actor::Party { reply: ReplyTo::new(Token::new(77)), sign_in: 9, key },
                            scope: intent.scope,
                            ops: intent.ops,
                            compound: intent.compound,
                        }
                    }),
                    carrying: None,
                    models: Box::new([]),
                },
            );
            let mut replied = false;
            let mut saved = 0;
            for row in &out {
                match row {
                    Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
                    Output::Port(Request::Held(held)) => {
                        if let Peer::Party(crate::engine::party::Out::Reply { reply, .. }) = held {
                            replied |= *reply == people::Reply::Outcome(outcome.clone());
                        }
                    }
                    Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Answer {
                        outcome: value,
                        ..
                    })))) => {
                        assert_eq!(*value, outcome);
                        saved += 1;
                    }
                    Output::Port(Request::Write(Write::Save(Record::Tasks(_)))) => panic!("refused act wrote a task"),
                    Output::Port(Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Now(_))
                    | Output::Host(_) => {}
                }
            }
            assert!(replied, "index {index}, replay {replay}: {out:?}");
            assert_eq!(saved, usize::from(!replay));
            core.reclaim();
        }
    }
}

#[test]
fn a_maintainer_word_uses_the_trusted_entrance_and_keeps_its_actor() {
    let (mut core, limits) = make_tree();
    holding(&mut core, &limits, people::Role::Maintainer);
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Message, &Subject::Task { task: 2 }, Wall::EPOCH),
        Admission::Allowed
    );
    let event = core
        .person_message(
            &limits,
            PersonMessage {
                request: Token::new(77),
                person: 1,
                project: 1,
                task: 2,
                question: None,
                words: b"maintainer word".as_slice().into(),
                at: Wall::EPOCH,
            },
        )
        .unwrap();
    let mut out = Queue::uncapped();
    tasks::step(&mut core.tasks, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks }, event, &mut out);
    let mut sent = false;
    for row in &out {
        if let tasks::Request::Sent { .. } = row {
            sent = true;
        }
    }
    assert!(sent, "{out:?}");
    let word = core.tasks.task(2).unwrap().inbox.last().unwrap();
    assert_eq!(word.from, tasks::Party::Person(1));
    assert_eq!(word.words.as_ref(), b"maintainer word");
    assert_eq!(word.kind, tasks::MessageKind::Words);
}

const PROCEDURE_TASK: u64 = 1;
const PROCEDURE_QUESTION: u64 = 3;

fn procedure_with_question(direct_answers: bool) -> (Core, Limits) {
    let (mut core, limits) = if direct_answers {
        tree_core_with_declarations(Box::new([]), Box::new([]), &[], &[], &[], limits().brief, |config, _| {
            config.person_answers = true;
        })
    } else {
        tree_core()
    };
    let funder = tasks::Funder::Period { project: 1, period: 1 };
    let task = new_row(&core, PROCEDURE_TASK, funder, None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([task]));
    let mut row = core.tasks.task(PROCEDURE_TASK).expect("task row").clone();
    row.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 1, code: 1 });
    row.phase = tasks::Phase::Active(tasks::Active::Idle);
    row.last_message = PROCEDURE_QUESTION;
    let line = row.activity.checked_add(1).expect("one question line");
    row.activity = line;
    row.questions = Box::new([tasks::QuestionCredit {
        number: PROCEDURE_QUESTION,
        answerer: row.requester,
        asked: row.requester,
        line,
        offer: None,
        passed: None,
    }]);
    row.question_lines = Box::new([tasks::QuestionLine {
        message: PROCEDURE_QUESTION,
        line,
        answer: None,
        resolution: None,
        holding: None,
    }]);
    let ledger = *core.tasks.funding(funder).expect("fixture funds");
    fixtures::restore(&mut core, &limits, Box::new([row]));
    send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    assert!(core.remember_question(&tasks::ActivityLine {
        task: PROCEDURE_TASK,
        position: line,
        at: Wall::EPOCH,
        line: tasks::Line::Words {
            message: PROCEDURE_QUESTION,
            by: tasks::Party::Task(PROCEDURE_TASK),
            kind: tasks::MessageKind::Question,
            words: b"Which form?".as_slice().into(),
        },
    }));
    core.counters.deployment.messages = PROCEDURE_QUESTION;
    sign_in(&mut core, &limits);
    (core, limits)
}

#[test]
fn words_to_a_procedure_task_are_not_offered_whatever_its_phase() {
    let subject = Subject::Task { task: PROCEDURE_TASK };
    let scope = jig_domain_contract::requests::ApplicationScope::Project(1);
    for phase in [tasks::Phase::Waiting, tasks::Phase::Active(tasks::Active::Idle)] {
        let (mut core, limits) = tree_core();
        sign_in(&mut core, &limits);
        let funder = tasks::Funder::Period { project: 1, period: 1 };
        let task = new_row(&core, PROCEDURE_TASK, funder, None);
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([task]));
        let mut row = core.tasks.task(PROCEDURE_TASK).expect("task row").clone();
        row.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 1, code: 1 });
        row.phase = phase.clone();
        fixtures::restore(&mut core, &limits, Box::new([row]));
        assert_eq!(
            offers::admit(&core, &limits, 1, Act::Message, &subject, Wall::EPOCH),
            Admission::Refused(people::Refusal::NotOffered),
            "{phase:?}"
        );
        assert_eq!(
            ask_now(
                &mut core,
                &limits,
                1,
                jig_domain_people::PartyIntent::one(
                    scope,
                    ops::Op::Message {
                        task: PROCEDURE_TASK,
                        words: b"Keep the heading.".as_slice().into(),
                        kind: ops::MessageKind::Words,
                    },
                )
            ),
            people::Outcome::refused(people::Refusal::NotOffered),
            "{phase:?}"
        );
        assert!(core.tasks.task(PROCEDURE_TASK).expect("task row").inbox.is_empty(), "{phase:?}");
    }
}

#[test]
fn a_procedures_requester_can_answer_only_its_open_question_with_direct_answers_on() {
    const MESSAGE_BYTES: u32 = 106_462;
    let subject = Subject::Question { task: PROCEDURE_TASK, message: PROCEDURE_QUESTION };
    let target = Subject::Task { task: PROCEDURE_TASK };
    let scope = jig_domain_contract::requests::ApplicationScope::Project(1);
    for direct_answers in [false, true] {
        let (mut core, mut limits) = procedure_with_question(direct_answers);
        limits.people.words = MESSAGE_BYTES;
        limits.tasks.message_bytes = MESSAGE_BYTES;
        limits.tasks.inbox_bytes = MESSAGE_BYTES;
        people::step(
            &mut core.people,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
            people::Event::Roles {
                project: 1,
                holdings: Box::new([
                    people::Holding { person: 1, role: people::Role::Owner },
                    people::Holding { person: 2, role: people::Role::Maintainer },
                ]),
            },
            &mut Queue::uncapped(),
        );
        let refusal = Admission::Refused(people::Refusal::NotOffered);
        assert_eq!(offers::admit(&core, &limits, 1, Act::Message, &target, Wall::EPOCH), refusal);
        assert_eq!(
            offers::admit(&core, &limits, 2, Act::Answer, &subject, Wall::EPOCH),
            Admission::Refused(people::Refusal::Unknown),
        );
        let expected = if direct_answers { Admission::Allowed } else { refusal };
        assert_eq!(offers::admit(&core, &limits, 1, Act::Answer, &subject, Wall::EPOCH), expected);
        let mut words = skein_lib::bytes::zeroed(100_000);
        words.fill(b'a');
        let request = |kind| {
            jig_domain_people::PartyIntent::one(
                scope,
                ops::Op::Message { task: PROCEDURE_TASK, words: words.clone(), kind },
            )
        };
        assert_eq!(
            ask_now(&mut core, &limits, 1, request(ops::MessageKind::Words)),
            people::Outcome::refused(people::Refusal::NotOffered)
        );
        let outcome =
            ask_now(&mut core, &limits, 2, request(ops::MessageKind::Answer { question: PROCEDURE_QUESTION }));
        if direct_answers {
            let people::Outcome::QuestionAnswered { task: PROCEDURE_TASK, question: PROCEDURE_QUESTION, message } =
                outcome
            else {
                panic!("procedure question not answered: {outcome:?}")
            };
            let row = core.tasks.task(PROCEDURE_TASK).expect("procedure remains live");
            assert!(row.questions.is_empty());
            let [word] = row.inbox.as_ref() else { panic!("one answer word: {:?}", row.inbox) };
            assert_eq!(
                (word.number, word.from, word.words.as_ref()),
                (message, tasks::Party::Person(1), words.as_ref())
            );
        } else {
            assert_eq!(outcome, people::Outcome::refused(people::Refusal::NotOffered));
        }
    }
}

#[test]
fn offered_person_handoffs_and_answers_reach_the_child_and_change_the_offer() {
    let (mut core, mut limits) = make_tree();
    admit_person_reports(&mut limits);
    let mut row = new_row(&core, 5, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.executor = tasks::Executor::Person(tasks::PersonAddress::Role(0));
    row.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(80)),
            creator: tasks::Party::Person(1),
            batch: Box::new([row]),
        },
    );
    let subject = Subject::PersonTask { task: 5 };
    assert_eq!(offers::admit(&core, &limits, 1, Act::Take, &subject, Wall::EPOCH), Admission::Allowed);
    let event = core
        .person_task(
            crate::routing::party::dispatch::Party {
                request: Token::new(81),
                person: 1,
                project: 1,
                role: Some(people::Role::Owner),
            },
            person_task::Action::Take { task: 5 },
        )
        .unwrap();
    send_task(&mut core, &limits, event);
    assert_eq!(person_task_flight(&mut core, Token::new(81)), Some(PersonTaskRoute::Take(5)));
    assert_eq!(core.tasks.task(5).unwrap().taken_by(), Some(1));
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Take, &subject, Wall::EPOCH),
        Admission::Refused(people::Refusal::NotWaiting)
    );
    holding(&mut core, &limits, people::Role::Observer);
    assert_eq!(offers::admit(&core, &limits, 1, Act::HandBack, &subject, Wall::EPOCH), Admission::Allowed);
    let event = core
        .person_task(
            crate::routing::party::dispatch::Party {
                request: Token::new(82),
                person: 1,
                project: 1,
                role: Some(people::Role::Observer),
            },
            person_task::Action::HandBack { task: 5 },
        )
        .unwrap();
    send_task(&mut core, &limits, event);
    assert_eq!(person_task_flight(&mut core, Token::new(82)), Some(PersonTaskRoute::HandBack(5)));
    assert_eq!(core.tasks.task(5).unwrap().taken_by(), None);
    holding(&mut core, &limits, people::Role::Owner);
    let why = people::Refusal::NotWaiting;
    assert_eq!(offers::admit(&core, &limits, 1, Act::Answer, &subject, Wall::EPOCH), Admission::Refused(why.clone()));
    let answer = person_task::Action::Answer {
        task: 5,
        revision: core.tasks.task(5).unwrap().revisions.person,
        result: people::PersonResult::Report { words: b"done".as_slice().into() },
    };
    assert_eq!(
        core.person_task(
            crate::routing::party::dispatch::Party {
                request: Token::new(83),
                person: 1,
                project: 1,
                role: Some(people::Role::Owner)
            },
            answer.clone()
        ),
        Err(why)
    );
    let event = core
        .person_task(
            crate::routing::party::dispatch::Party {
                request: Token::new(84),
                person: 1,
                project: 1,
                role: Some(people::Role::Owner),
            },
            person_task::Action::Take { task: 5 },
        )
        .unwrap();
    send_task(&mut core, &limits, event);
    assert_eq!(person_task_flight(&mut core, Token::new(84)), Some(PersonTaskRoute::Take(5)));
    assert_eq!(offers::admit(&core, &limits, 1, Act::Answer, &subject, Wall::EPOCH), Admission::Allowed);
    let event = core
        .person_task(
            crate::routing::party::dispatch::Party {
                request: Token::new(85),
                person: 1,
                project: 1,
                role: Some(people::Role::Owner),
            },
            answer,
        )
        .unwrap();
    send_task(&mut core, &limits, event);
    assert_eq!(person_task_flight(&mut core, Token::new(85)), Some(PersonTaskRoute::Answer(5)));
    let actor = core.tasks.task(5).unwrap().person_answer().unwrap();
    assert_eq!(actor.by, 1);
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Answer, &subject, Wall::EPOCH),
        Admission::Refused(people::Refusal::Ended { how: people::Ending::Decided { by: 1, at: actor.at } })
    );
}

#[test]
fn a_named_person_can_answer_without_project_membership() {
    let (mut core, mut limits) = make_tree();
    admit_person_reports(&mut limits);
    let mut row = new_row(&core, 5, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
    row.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(86)),
            creator: tasks::Party::Person(1),
            batch: Box::new([row]),
        },
    );
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Roles { project: 1, holdings: Box::new([]) },
        &mut out,
    );
    assert_eq!(core.people.role(1, 1), None);
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Answer, &Subject::PersonTask { task: 5 }, Wall::EPOCH),
        Admission::Allowed
    );
    let answer = person_task::Action::Answer {
        task: 5,
        revision: core.tasks.task(5).unwrap().revisions.person,
        result: people::PersonResult::Report { words: b"done".as_slice().into() },
    };
    let event = core
        .person_task(
            crate::routing::party::dispatch::Party { request: Token::new(87), person: 1, project: 1, role: None },
            answer,
        )
        .unwrap();
    send_task(&mut core, &limits, event);
    assert_eq!(person_task_flight(&mut core, Token::new(87)), Some(PersonTaskRoute::Answer(5)));
    assert_eq!(core.tasks.task(5).unwrap().person_answer().unwrap().by, 1);
}

#[test]
fn task_controls_owner_changes_priorities_and_note_scopes_share_their_judges() {
    let (mut core, limits) = make_tree();
    let mut given = core.authority.role(1, 0).unwrap().authority.clone();
    given.delegation.tasks = 3;
    given.delegation.depth = 2;
    set_role_authority(&mut core.authority, given);
    for (act, control, number) in [
        (Act::Stop, Control::Stop, 2),
        (Act::Cancel, Control::Cancel { reason_len: b"done".len(), grace: None }, 2),
        (Act::Release, Control::Release { again: None }, 3),
    ] {
        assert_eq!(
            offers::admit(&core, &limits, 1, act, &Subject::Task { task: number }, Wall::EPOCH),
            Admission::Allowed
        );
        assert_eq!(
            core.control_admit(
                compound::PartyTask { person: 1, project: 1, role: Some(people::Role::Owner), task: number },
                control,
                &limits.tasks,
                &tasks::CompoundAdmission::new(&core.tasks, 0)
            ),
            Ok(number)
        );
    }
    let why = people::Refusal::Authority {
        lacking: people::Lack::Tasks { left: 3 },
        proposable: Some(people::Accepter::Role(0)),
    };
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Move, &Subject::Task { task: 2 }, Wall::EPOCH),
        Admission::Refused(why.clone())
    );
    assert_eq!(
        core.move_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 2 },
            limits.tasks.tree_tasks,
            limits.tasks.depth,
            &tasks::CompoundAdmission::new(&core.tasks, 0)
        ),
        Err(why)
    );
    assert_eq!(
        offers::admit(&core, &limits, 1, Act::Reorder, &Subject::Project { project: 1 }, Wall::EPOCH),
        Admission::Allowed
    );
    for act in [Act::Adopt, Act::ChangePolicy, Act::SetRoles, Act::MakeService, Act::SetPool] {
        assert_eq!(
            offers::admit(&core, &limits, 1, act, &Subject::Project { project: 1 }, Wall::EPOCH),
            Admission::Allowed
        );
        assert_eq!(core.role_allowed(1, 1, limits.tasks.tree_tasks), Ok(()));
    }
    let why = people::Refusal::Authority { lacking: people::Lack::Shape, proposable: None };
    for act in [Act::EditNote, Act::DeleteNote] {
        assert_eq!(offers::note(&core, 1, 1, &people::NoteScope::Project, act), Err(why.clone()));
    }
    let mut rules = core.authority.rules().clone();
    rules.ceiling.notes = authority::Scopes(2);
    let mut policy = core.authority.policy(1).unwrap().clone();
    policy.ceiling.notes = authority::Scopes(2);
    policy.roles[0].authority.notes = authority::Scopes(2);
    core.authority = authority::Domain::new(rules, limits.authority).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    for act in [Act::EditNote, Act::DeleteNote] {
        assert_eq!(offers::note(&core, 1, 1, &people::NoteScope::Project, act), Ok(()));
    }
    holding(&mut core, &limits, people::Role::Observer);
    let why = people::Refusal::Role { held: Some(people::Role::Observer) };
    for act in [Act::EditNote, Act::DeleteNote] {
        assert_eq!(offers::note(&core, 1, 1, &people::NoteScope::Project, act), Err(why.clone()));
    }
}

pub(super) fn sign_in(core: &mut Core, limits: &Limits) {
    let identity = core.people.identity(1).unwrap().clone();
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(100)),
            person: 1,
            sign_in: 9,
            identity,
            kind: people::Kind::Person,
        },
        &mut out,
    );
    assert_eq!(core.people.person(9, Time::ZERO, Wall::EPOCH), Some(1));
}

pub(super) fn amend_task(
    core: &mut Core,
    limits: &Limits,
    key: u8,
    task: u64,
    amendment: people::Amendment,
) -> people::Outcome {
    let row = core.tasks.task(task).expect("amendment target");
    ask_now(
        core,
        limits,
        key,
        people::PartyIntent::one(
            contract::requests::ApplicationScope::Project(row.project),
            ops::Op::Amend {
                task,
                revision: row.revisions.spec,
                change: ops::Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
    )
}

pub(super) fn ask_now(core: &mut Core, limits: &Limits, key: u8, ask: people::PartyIntent) -> people::Outcome {
    let (outcome, _) = ask_with_outputs(core, limits, key, ask);
    outcome
}

pub(super) fn ask_with_outputs(
    core: &mut Core,
    limits: &Limits,
    key: u8,
    ask: people::PartyIntent,
) -> (people::Outcome, Queue<Output>) {
    let out = ask_outputs(core, limits, key, ask);
    let people::Reply::Outcome(outcome) = reply_in(&out) else { panic!("one terminal keyed outcome") };
    (outcome, out)
}

fn ask_reply(core: &mut Core, limits: &Limits, key: u8, ask: people::PartyIntent) -> people::Reply {
    reply_in(&ask_outputs(core, limits, key, ask))
}

fn ask_outputs(core: &mut Core, limits: &Limits, key: u8, ask: people::PartyIntent) -> Queue<Output> {
    step(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        CoreEvent::Act {
            act: Box::new({
                let intent = ask;
                ops::Act {
                    by: ops::Actor::Party { reply: ReplyTo::new(Token::new(101)), sign_in: 9, key: [key; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
        },
    )
}

fn reply_in(out: &Queue<Output>) -> people::Reply {
    for row in out {
        if let Output::Port(Request::Held(held)) = row
            && let Peer::Party(crate::engine::party::Out::Reply { reply, .. }) = held
        {
            return reply.clone();
        }
    }
    panic!("one terminal keyed reply: {out:?}");
}

#[test]
fn offered_proposal_decisions_are_made_at_the_named_holder_and_another_holder_is_refused() {
    for (act, choice, expected) in [
        (Act::Accept, people::ProposalDecision::Accept, people::ProposalChoice::Accepted),
        (
            Act::Reject,
            people::ProposalDecision::Reject { reason: b"no".as_slice().into() },
            people::ProposalChoice::Rejected,
        ),
        (Act::PassUp, people::ProposalDecision::Pass, people::ProposalChoice::Passed),
    ] {
        let (mut core, limits) = make_tree();
        sign_in(&mut core, &limits);
        let mut next = new_row(&core, 5, tasks::Funder::Task(1), None);
        next.authority.delegation.tasks = 1;
        next.authority.delegation.depth = 1;
        send_task(
            &mut core,
            &limits,
            tasks::Event::Propose {
                reply_to: ReplyTo::new(Token::new(102)),
                proposal: tasks::Proposal {
                    number: 10,
                    proposer: 2,
                    project: 1,
                    action: tasks::ProposalAction::Batch(Box::new([next])),
                    reason: b"room".as_slice().into(),
                    as_holder: true,
                    state: tasks::ProposalState::Pending {
                        holder: tasks::ProposalHolder::Person(1),
                        since: Wall::EPOCH,
                        holding: None,
                    },
                },
            },
        );
        let object = Subject::Proposal { proposer: Proposer::Task(2), number: 10 };
        assert_eq!(offers::admit(&core, &limits, 1, act, &object, Wall::EPOCH), Admission::Allowed);
        assert_eq!(
            offers::admit(&core, &limits, 2, act, &object, Wall::EPOCH),
            Admission::Refused(people::Refusal::NotWaiting)
        );
        assert_eq!(
            ask_now(
                &mut core,
                &limits,
                1,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    ops::Op::DecideProposal {
                        proposer: Proposer::Task(2),
                        proposal: 10,
                        decision: choice,
                        running: None
                    }
                )
            ),
            people::Outcome::ProposalDecided {
                proposer: Proposer::Task(2),
                proposal: 10,
                by: 1,
                at: Wall::EPOCH,
                choice: expected,
                repeated: false,
            }
        );
    }
}

fn adopted_move_task() -> (Core, Limits) {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    let mut row = new_row(&core, 5, tasks::Funder::Task(1), None);
    row.authority.delegation.tasks = 1;
    row.authority.delegation.depth = 1;
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: tasks::Party::Task(1),
            batch: Box::new([row]),
        },
    );
    let object = Subject::Task { task: 5 };
    assert_eq!(offers::admit(&core, &limits, 1, Act::Move, &object, Wall::EPOCH), Admission::Allowed);
    assert_eq!(
        ask_now(
            &mut core,
            &limits,
            1,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::Move { task: 5, reason: b"take responsibility".as_slice().into() }
            )
        ),
        people::Outcome::Moved { task: 5 }
    );
    (core, limits)
}

#[test]
fn a_move_offer_tracks_requester_changes_after_adoption() {
    let (core, limits) = adopted_move_task();
    let object = Subject::Task { task: 5 };
    assert_eq!(core.tasks.task(5).unwrap().requester, tasks::Party::Person(1));
    assert!(!core.tasks.takeover_state(5, 1));
    let why = people::Refusal::NotOffered;
    assert_eq!(offers::admit(&core, &limits, 1, Act::Move, &object, Wall::EPOCH), Admission::Refused(why.clone()));
    assert_eq!(
        core.move_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 5 },
            limits.tasks.tree_tasks,
            limits.tasks.depth,
            &tasks::CompoundAdmission::new(&core.tasks, 0)
        ),
        Err(why)
    );
}

/// An owner's pool change under one key is made once: the same key again returns the saved answer and carves
/// nothing, and a new key resizes the pool and the period's reservation with it.
#[test]
fn an_owner_changes_a_pool_once_with_a_key() {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    let pool = tasks::Funder::Pool { project: 1, person: 1, period: core.period(1) };
    let period = tasks::Funder::Period { project: 1, period: core.period(1) };
    let set = |budget| {
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::SetPool { person: 1, budget },
        )
    };
    let numbers = |core: &Core, funder| match core.tasks.funding(funder) {
        Some(row) => Some(row.numbers),
        None => None,
    };
    let before = numbers(&core, period).expect("the open period").reserved;
    let first = ask_now(&mut core, &limits, 44, set(300));
    assert_eq!(first, people::Outcome::PoolSet { project: 1, person: 1 });
    assert_eq!(numbers(&core, pool).expect("the pool").budget, 300);
    assert_eq!(numbers(&core, period).expect("the period").reserved, before + 300);
    assert_eq!(ask_now(&mut core, &limits, 44, set(300)), first, "the saved answer replays");
    assert_eq!(numbers(&core, period).expect("the period").reserved, before + 300, "it carves nothing again");
    ask_now(&mut core, &limits, 45, set(250));
    assert_eq!(numbers(&core, pool).expect("the pool").budget, 250);
    assert_eq!(numbers(&core, period).expect("the period").reserved, before + 250);
}

/// A person who cannot fund the task from their own pool is refused the move, naming the budget the task needs
/// against what the pool has left; the task is untouched.
#[test]
fn a_move_the_new_funder_cannot_cover_is_refused_naming_what_it_lacks() {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    policy(&mut core, true, 9);
    let mut row = new_row(&core, 5, tasks::Funder::Task(1), None);
    row.authority.delegation.tasks = 1;
    row.authority.delegation.depth = 1;
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: tasks::Party::Task(1),
            batch: Box::new([row]),
        },
    );
    let before = core.tasks.task(5).unwrap().clone();
    assert_eq!(
        ask_now(
            &mut core,
            &limits,
            1,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::Move { task: 5, reason: b"out of room".as_slice().into() }
            )
        ),
        people::Outcome::refused(people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 10, left: 9 },
            proposable: Some(people::Accepter::Role(0))
        })
    );
    assert_eq!(core.tasks.task(5).unwrap(), &before);
}

/// A proposal waiting at its proposer's requester task is rechecked when a person takes the proposer over: its
/// decision now waits at that person.
#[test]
fn moving_a_proposer_rechecks_its_proposals_decision_holder() {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    let mut next = new_row(&core, 5, tasks::Funder::Task(2), None);
    next.authority.delegation.tasks = 1;
    next.authority.delegation.depth = 1;
    send_task(
        &mut core,
        &limits,
        tasks::Event::Propose {
            reply_to: ReplyTo::new(Token::new(102)),
            proposal: tasks::Proposal {
                number: 10,
                proposer: 2,
                project: 1,
                action: tasks::ProposalAction::Batch(Box::new([next])),
                reason: b"need help".as_slice().into(),
                as_holder: false,
                state: tasks::ProposalState::Pending {
                    holder: tasks::ProposalHolder::Task(1),
                    since: Wall::EPOCH,
                    holding: None,
                },
            },
        },
    );
    let holder = |core: &Core| match core.tasks.proposal(2, 10).expect("the proposal").state {
        tasks::ProposalState::Pending { holder, .. } => holder,
        tasks::ProposalState::Accepted { .. }
        | tasks::ProposalState::Rejected { .. }
        | tasks::ProposalState::Withdrawn => {
            panic!("still pending")
        }
    };
    assert_eq!(holder(&core), tasks::ProposalHolder::Task(1));
    assert_eq!(
        ask_now(
            &mut core,
            &limits,
            1,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::Move { task: 2, reason: b"adopt proposal".as_slice().into() }
            )
        ),
        people::Outcome::Moved { task: 2 }
    );
    assert_eq!(holder(&core), tasks::ProposalHolder::Person(1));
}

#[test]
fn a_requesters_move_preserves_closing_and_ended_cancellation_facts() {
    const TASK: u64 = 5;
    const REQUESTER: u64 = 1;
    const PROJECT: u32 = 1;
    let (mut core, limits) = adopted_move_task();
    let ending = tasks::Ending::Cancelled {
        reason: b"done enough".as_slice().into(),
        result: None,
        by: tasks::Party::Person(REQUESTER),
        at: Wall::from_nanos(19),
    };
    for (phase, ended_at) in [
        (tasks::Phase::Closing(tasks::Closing { stage: tasks::Stage::Effects, ending: ending.clone() }), None),
        (tasks::Phase::Ended(ending), Some(Wall::from_nanos(19))),
    ] {
        let mut row = core.tasks.task(TASK).unwrap().clone();
        row.phase = phase;
        row.ended_at = ended_at;
        fixtures::restore(&mut core, &limits, Box::new([row]));
        let why = people::Refusal::Ended {
            how: people::Ending::Cancelled { by: people::Party::Person(REQUESTER), at: Wall::from_nanos(19) },
        };
        assert_eq!(
            offers::admit(&core, &limits, REQUESTER, Act::Move, &Subject::Task { task: TASK }, Wall::EPOCH),
            Admission::Refused(why.clone())
        );
        assert_eq!(
            core.move_admit(
                compound::PartyTask {
                    person: REQUESTER,
                    role: Some(people::Role::Owner),
                    project: PROJECT,
                    task: TASK
                },
                limits.tasks.tree_tasks,
                limits.tasks.depth,
                &tasks::CompoundAdmission::new(&core.tasks, 0)
            ),
            Err(why)
        );
    }
}

#[test]
fn procedure_goal_bounds_and_admission_keep_exact_executor_and_authority_facts() {
    let (mut core, limits) = core();
    let executor = tasks::Executor::Procedure { connector: 2, code: 1 };
    let Admission::Bounded { within: Bounds::Create { procedures, .. }, .. } = fixtures::creating(&core, &limits, 1, 1)
    else {
        panic!("goal facts")
    };
    assert_eq!(
        procedures.as_slice(),
        &[offers::CreateProcedure { connector: 1, code: 1 }, offers::CreateProcedure { connector: 2, code: 1 },]
    );
    let admitted =
        crate::acts::bounds::create_start(&core, creator(), executor, 100, None, limits.tasks.tree_tasks).unwrap();
    assert_eq!(admitted.authority.budget.spend, 100);
    assert_eq!(admitted.authority.tools, authority::Tools(0));
    assert_eq!(admitted.authority.grants, core.authority.role(1, 0).unwrap().authority.grants);
    assert_eq!(
        admitted.authority.delegation,
        core.creating_authority(1, 1, people::Role::Owner, limits.tasks.tree_tasks).delegation
    );
    assert_eq!(
        crate::acts::bounds::create_start(&core, creator(), executor, 501, None, limits.tasks.tree_tasks).unwrap_err(),
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 501, left: 500 },
            proposable: Some(people::Accepter::Role(0))
        }
    );
    assert_eq!(
        crate::acts::bounds::create_start(
            &core,
            creator(),
            tasks::Executor::Procedure { connector: 3, code: 1 },
            100,
            None,
            limits.tasks.tree_tasks
        )
        .unwrap_err(),
        people::Refusal::NotOffered
    );
    crate::acts::bounds::create_start(
        &core,
        creator(),
        tasks::Executor::Procedure { connector: 1, code: u32::MAX },
        100,
        None,
        limits.tasks.tree_tasks,
    )
    .unwrap_err();
    let mut changed = core.authority.policy(1).unwrap().clone();
    changed.roles[0].authority.delegation.kinds = Box::new([authority::Executor::Charter(1)]);
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy: changed }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Changed { project: 1 }));
    crate::acts::bounds::create_start(&core, creator(), executor, 100, None, limits.tasks.tree_tasks).unwrap_err();
    let Admission::Bounded { within: Bounds::Create { procedures, .. }, .. } = fixtures::creating(&core, &limits, 1, 1)
    else {
        panic!("changed goal facts")
    };
    assert!(procedures.is_empty(), "current authority removes every direct procedure choice");
}

#[test]
fn charter_goal_bounds_refuse_an_incomplete_executor_list() {
    let (mut core, mut limits) = core();
    limits.tasks.charters = 8;
    limits.authority.executors = 6;
    limits.documents.executors = 6;
    limits.documents.lines = 3;
    let numbers = [1, 2, 4, 5, 6, 7];
    let kinds = numbers.map(authority::Executor::Charter);
    let mut defaults = config(1).defaults;
    defaults.charters = numbers
        .map(|number| {
            let mut charter = core.settings.current().charter(1).unwrap().clone();
            charter.number = number;
            charter
        })
        .into();
    *core.settings.current_mut() = crate::settings::Current::new(defaults, &limits, &[]);
    let mut rules = core.authority.rules().clone();
    rules.ceiling.delegation.kinds = kinds.into();
    let mut policy = core.authority.policy(1).unwrap().clone();
    policy.ceiling.delegation.kinds = kinds.into();
    policy.roles[0].authority.delegation.kinds = kinds.into();
    core.authority = authority::Domain::new(rules, limits.authority).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    assert_eq!(
        fixtures::creating(&core, &limits, 1, 1),
        Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority })
    );
    limits.documents.lines = 8;
    let Admission::Bounded { within: Bounds::Create { charters, procedures, .. }, .. } =
        fixtures::creating(&core, &limits, 1, 1)
    else {
        panic!("complete goal facts")
    };
    assert_eq!(charters.as_slice(), &numbers);
    assert!(procedures.is_empty(), "charter overflow is independent of procedures");
    crate::acts::bounds::create_start(
        &core,
        creator(),
        tasks::Executor::Agent { charter: 5 },
        100,
        None,
        limits.tasks.tree_tasks,
    )
    .unwrap();
}

#[test]
fn procedure_goal_bounds_refuse_an_incomplete_executor_list() {
    let (core, mut limits) = core();
    limits.documents.lines = 1;
    assert_eq!(
        fixtures::creating(&core, &limits, 1, 1),
        Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority })
    );
    let executor = tasks::Executor::Procedure { connector: 2, code: 1 };
    assert!(
        crate::acts::bounds::create_start(&core, creator(), executor, 100, None, limits.tasks.tree_tasks).is_ok(),
        "document receiving bound does not alter owner admission"
    );
}

fn keyed_proposal(core: &mut Core, limits: &Limits, key: u8, proposer: Proposer) -> Queue<Output> {
    step(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(101)), sign_in: 9, key: [key; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::DecideProposal {
                    proposer,
                    proposal: 10,
                    decision: people::ProposalDecision::Reject { reason: b"no".as_slice().into() },
                    running: None,
                },
            )),
            carrying: None,
            models: Box::new([]),
        },
    )
}

fn proposal_answer(out: &Queue<Output>) -> people::Outcome {
    for row in out {
        if let Output::Port(Request::Held(held)) = row
            && let Peer::Party(crate::engine::party::Out::Reply { reply: people::Reply::Outcome(outcome), .. }) = held
        {
            return outcome.clone();
        }
    }
    panic!("one terminal keyed outcome: {out:?}");
}

#[test]
fn a_task_and_a_party_with_identical_proposal_numbers_are_decided_separately() {
    for party_first in [false, true] {
        let (mut core, limits) = make_tree();
        sign_in(&mut core, &limits);
        let next = new_row(&core, 5, tasks::Funder::Task(1), None);
        send_task(
            &mut core,
            &limits,
            tasks::Event::Propose {
                reply_to: ReplyTo::new(Token::new(102)),
                proposal: tasks::Proposal {
                    number: 10,
                    proposer: 1,
                    project: 1,
                    action: tasks::ProposalAction::Batch(Box::new([next])),
                    reason: b"task work".as_slice().into(),
                    as_holder: true,
                    state: tasks::ProposalState::Pending {
                        holder: tasks::ProposalHolder::Person(1),
                        since: Wall::EPOCH,
                        holding: None,
                    },
                },
            },
        );
        let goal = new_row(&core, 5, tasks::Funder::Pool { project: 1, person: 1, period: 1 }, Some(4));
        send_task(
            &mut core,
            &limits,
            tasks::Event::ProposePerson {
                reply_to: ReplyTo::new(Token::new(103)),
                proposal: tasks::PersonProposal {
                    number: 10,
                    proposer: 1,
                    project: 1,
                    action: tasks::PersonAction::Batch(Box::new([goal])),
                    reason: Box::from(b"proposed batch".as_slice()),
                    state: tasks::PersonProposalState::Pending { since: Wall::EPOCH },
                },
            },
        );
        assert!(core.tasks.proposal(1, 10).is_some(), "task proposal admitted");
        assert!(core.tasks.person_proposal(1, 10).is_some(), "party proposal admitted");
        let task = Proposer::Task(1);
        let party = Proposer::Party(1);
        let order = if party_first { [party, task] } else { [task, party] };
        let mut archives = alloc::collections::BTreeMap::new();
        for (position, proposer) in order.into_iter().enumerate() {
            let out = keyed_proposal(&mut core, &limits, u8::try_from(position + 1).unwrap(), proposer);
            assert_eq!(
                proposal_answer(&out),
                people::Outcome::ProposalDecided {
                    proposer,
                    proposal: 10,
                    by: 1,
                    at: Wall::EPOCH,
                    choice: people::ProposalChoice::Rejected,
                    repeated: false,
                }
            );
            for request in &out {
                if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::ProposalDecision(row))))) =
                    request
                {
                    let key = CoreKey::ProposalDecision { proposer: row.proposer, proposal: row.proposal };
                    assert!(archives.insert(key, *row).is_none(), "makers retain separate immutable histories");
                }
            }
            if position == 0 {
                match proposer {
                    Proposer::Task(_) => assert_eq!(
                        core.tasks.person_proposal(1, 10).unwrap().state,
                        tasks::PersonProposalState::Pending { since: Wall::EPOCH }
                    ),
                    Proposer::Party(_) => assert_eq!(
                        core.tasks.proposal(1, 10).unwrap().state,
                        tasks::ProposalState::Pending {
                            holder: tasks::ProposalHolder::Person(1),
                            since: Wall::EPOCH,
                            holding: None
                        }
                    ),
                }
            }
        }
        assert_eq!(archives.len(), 2);
        assert_eq!(
            archives[&CoreKey::ProposalDecision { proposer: Proposer::Task(1), proposal: 10 }].choice,
            people::ProposalChoice::Rejected
        );
        assert_eq!(
            archives[&CoreKey::ProposalDecision { proposer: Proposer::Party(1), proposal: 10 }].choice,
            people::ProposalChoice::Rejected
        );
    }
}

#[test]
fn an_ended_proposal_decision_requires_the_exact_maker() {
    for proposer in [Proposer::Task(1), Proposer::Party(1)] {
        for other_store in [false, true] {
            let (mut core, limits) = make_tree();
            sign_in(&mut core, &limits);
            // Allocate the ended decider and proposal through their real deployment families.
            assert_eq!(fresh(&mut core.counters, Family::Person), Some(1));
            for _ in 0_u8..10 {
                fresh(&mut core.counters, Family::Message).unwrap();
            }
            let out = keyed_proposal(&mut core, &limits, 1, proposer);
            let mut named_request = None;
            for output in &out {
                if let Output::Port(Request::Held(held)) = output
                    && let Peer::Store(engine_store::Out::Load {
                        load: request,
                        range:
                            engine_store::Range::Record(Key::Core(CoreKey::ProposalDecision { proposer: named, proposal })),
                    }) = held
                {
                    assert_eq!((*named, *proposal), (proposer, 10));
                    assert!(named_request.replace(*request).is_none(), "one exact ended load");
                }
            }
            let request = named_request.expect("only the named absent store falls back to history");
            let maker = match proposer {
                Proposer::Task(number) => {
                    if other_store {
                        Proposer::Party(number)
                    } else {
                        Proposer::Task(number)
                    }
                }
                Proposer::Party(number) => {
                    if other_store {
                        Proposer::Task(number)
                    } else {
                        Proposer::Party(number)
                    }
                }
            };
            let row = ProposalDecisionRecord {
                project: 1,
                proposer: maker,
                proposal: 10,
                kind: tasks::ProposalKind::Batch,
                by: 1,
                at: Wall::from_nanos(2_000_000_000),
                choice: people::ProposalChoice::Rejected,
                created: None,
            };
            let out = crate::routing::step_store(
                &mut core,
                &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
                point_answer(request, Some(Record::Core(CoreRecord::ProposalDecision(row))), false),
            );
            assert_eq!(
                proposal_answer(&out),
                if other_store {
                    people::Outcome::refused(people::Refusal::Unknown)
                } else {
                    people::Outcome::ProposalDecided {
                        proposer,
                        proposal: 10,
                        by: 1,
                        at: row.at,
                        choice: row.choice,
                        repeated: true,
                    }
                }
            );
        }
    }
}

#[test]
fn a_procedure_repeat_is_refused_before_authority_and_its_uncertain_effect_keeps_its_choice() {
    let (mut core, limits) = tree_core();
    let connector = core.config.connectors()[0];
    let mut new = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    new.executor = tasks::Executor::Procedure { connector, code: u32::MAX };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: tasks::Party::Person(1),
            batch: Box::new([new]),
        },
    );
    send_task(&mut core, &limits, tasks::Event::HoldTask { task: 1, why: tasks::Hold::Procedure });
    let mut procedure = core.tasks.task(1).expect("procedure made").clone();
    let ask = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Release { task: 1, revision: procedure.revisions.hold, again: Some(true) },
    );
    let refusal = people::Refusal::NotOffered;
    assert_eq!(
        core.control_admit(
            compound::PartyTask { person: 1, project: 1, role: None, task: 1 },
            Control::Release { again: Some(true) },
            &limits.tasks,
            &tasks::CompoundAdmission::new(&core.tasks, 0)
        ),
        Err(refusal.clone())
    );
    assert_eq!(offers::request(&core, &limits, 1, 1, None, ask.single().unwrap(), Wall::EPOCH), Err(refusal));
    assert_eq!(revisions::release_run(&procedure, None), Ok(()));
    let tasks::Phase::Held { why, .. } = &mut procedure.phase else { panic!("held fixture") };
    *why = tasks::Hold::Uncertain { entry: 1 };
    assert_eq!(revisions::release_run(&procedure, Some(true)), Ok(()));
    assert_eq!(revisions::release_run(&procedure, Some(false)), Ok(()));
    procedure.part = tasks::ExecutorPart::new(tasks::Executor::Agent { charter: 1 });
    assert_eq!(revisions::release_run(&procedure, Some(true)), Ok(()));
}

fn measure_task(
    core: &mut Core,
    limits: &Limits,
    requester: tasks::Party,
    executor: tasks::Executor,
    why: tasks::Hold,
) -> u64 {
    let funder = match requester {
        tasks::Party::Person(_) => tasks::Funder::Period { project: 1, period: 1 },
        tasks::Party::Task(task) => tasks::Funder::Task(task),
        tasks::Party::Deployment { .. } => panic!("a test requester"),
    };
    let mut new = new_row(core, 7, funder, None);
    new.executor = executor;
    send_task(
        core,
        limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: requester,
            batch: Box::new([new]),
        },
    );
    send_task(core, limits, tasks::Event::HoldTask { task: 7, why });
    core.tasks.task(7).expect("held task").revisions.hold
}

#[test]
fn measure_lifts_the_named_hold_and_replays_only_the_kept_answer() {
    let (mut core, limits) = tree_core();
    sign_in(&mut core, &limits);
    let executor = tasks::Executor::Procedure { connector: core.config.connectors()[0], code: u32::MAX };
    measure_task(&mut core, &limits, tasks::Party::Person(1), executor, tasks::Hold::Procedure);
    for _ in 0_u8..2 {
        send_task(
            &mut core,
            &limits,
            tasks::Event::Release {
                reply_to: ReplyTo::new(Token::new(120)),
                by: tasks::Party::Person(1),
                operation: tasks::Release { task: 7, revision: None, again: None, message: None },
            },
        );
        send_task(&mut core, &limits, tasks::Event::HoldTask { task: 7, why: tasks::Hold::Procedure });
    }
    let before = core.tasks.task(7).unwrap().clone();
    assert_eq!(before.revisions.hold, 3);
    let stale = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Measure { task: 7, revision: 2 },
    );
    assert_eq!(
        ask_now(&mut core, &limits, 3, stale),
        people::Outcome::refused(people::Refusal::Moved {
            now: people::Moved::Hold { revision: 3, reason: people::HoldReason::Procedure },
        })
    );
    assert_eq!(core.tasks.task(7).unwrap(), &before);
    let measure = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Measure { task: 7, revision: 3 },
    );
    assert_eq!(ask_now(&mut core, &limits, 4, measure.clone()), people::Outcome::Released { task: 7 });
    let due = core.tasks.task(7).unwrap();
    assert_eq!(due.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(due.due_reason, tasks::Why::Measured);
    assert_eq!(due.revisions.hold, 3);
    send_task(&mut core, &limits, tasks::Event::HoldTask { task: 7, why: tasks::Hold::Procedure });
    let held_again = core.tasks.task(7).unwrap().clone();
    assert_eq!(held_again.revisions.hold, 4);
    assert_eq!(ask_now(&mut core, &limits, 4, measure), people::Outcome::Released { task: 7 });
    let changed = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Measure { task: 7, revision: 4 },
    );
    assert_eq!(ask_reply(&mut core, &limits, 4, changed), people::Reply::Refused(people::Refusal::KeyConflict));
    assert_eq!(core.tasks.task(7).unwrap(), &held_again);
}

#[test]
fn measure_is_not_offered_on_placed_uncertain_or_nonprocedure_holds() {
    for (executor, why, placed) in [
        (tasks::Executor::Agent { charter: 1 }, tasks::Hold::Stopped, false),
        (tasks::Executor::Procedure { connector: 1, code: u32::MAX }, tasks::Hold::Uncertain { entry: 6 }, false),
        (tasks::Executor::Procedure { connector: 1, code: u32::MAX }, tasks::Hold::Procedure, true),
    ] {
        let (mut core, limits) = tree_core();
        sign_in(&mut core, &limits);
        let revision = measure_task(&mut core, &limits, tasks::Party::Person(1), executor, why);
        if placed {
            send_task(
                &mut core,
                &limits,
                tasks::Event::Place {
                    reply_to: ReplyTo::new(Token::new(121)),
                    hold: tasks::PlacedHold {
                        number: 9,
                        project: 1,
                        owner: tasks::Owner::Party { person: 1 },
                        scope: tasks::Scope::Subtree { task: 7 },
                        mode: tasks::Mode::Stop,
                        reason: Box::from(b"pause".as_slice()),
                        revision: 1,
                        placed_at: 0,
                        lifted: false,
                        exempt: Box::new([]),
                    },
                },
            );
            assert!(core.tasks.placed_on(7).is_some());
        }
        let before = core.tasks.task(7).unwrap().clone();
        let ask = jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Measure { task: 7, revision },
        );
        assert_eq!(ask_now(&mut core, &limits, 5, ask), people::Outcome::refused(people::Refusal::NotOffered));
        assert_eq!(core.tasks.task(7).unwrap(), &before);
    }
}

#[test]
fn measure_accepts_the_waiting_escalation_holder_without_release_standing() {
    let (mut core, limits) = tree_core();
    sign_in(&mut core, &limits);
    let executor = tasks::Executor::Procedure { connector: core.config.connectors()[0], code: u32::MAX };
    let revision = measure_task(&mut core, &limits, tasks::Party::Person(2), executor, tasks::Hold::Procedure);
    let mut policy = core.authority.policy(1).unwrap().clone();
    let mut decider = policy.roles[0].clone();
    decider.number = 5;
    decider.decides = authority::Proposals(16);
    decider.requests = authority::Requests(4);
    policy.roles = Box::new([policy.roles[0].clone(), decider]);
    policy.escalation_role = Some(5);
    let mut bounds = *core.authority.limits();
    bounds.roles = 2;
    core.authority = authority::Domain::new(core.authority.rules().clone(), bounds).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    holding(&mut core, &limits, people::Role::Policy { role: 5 });
    let ask = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::Measure { task: 7, revision },
    );
    assert_eq!(ask_now(&mut core, &limits, 2, ask.clone()), people::Outcome::refused(people::Refusal::Unknown));
    send_task(
        &mut core,
        &limits,
        tasks::Event::RoutedEscalation {
            task: 7,
            revision,
            holder: tasks::EscalationHolder::Role { project: 1, role: 5 },
            entry: 1,
        },
    );
    assert_eq!(ask_now(&mut core, &limits, 3, ask), people::Outcome::Released { task: 7 });
    let row = core.tasks.task(7).unwrap();
    assert_eq!(row.due_reason, tasks::Why::Measured);
    assert_eq!(row.escalation, tasks::Escalation::Unheld { revision });
}

#[test]
fn a_run_measures_only_a_delegate_at_the_seen_hold_revision() {
    let (mut core, limits) = tree_core();
    core.calls.reset_decisions_for_test(3);
    let mut run = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    run.authority.tools = tasks::Tools(core.settings.configured().tools.control.0);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(120)),
            creator: tasks::Party::Person(1),
            batch: Box::new([run]),
        },
    );
    let executor = tasks::Executor::Procedure { connector: core.config.connectors()[0], code: u32::MAX };
    let revision = measure_task(&mut core, &limits, tasks::Party::Task(1), executor, tasks::Hold::Procedure);
    core.runs.seed_proof(1, RunProof::claimed(1, 1, 1, None, fleet::HostKind::Engine));
    for (completion, target, seen) in [(1, 1, revision), (2, 7, revision.checked_add(1).unwrap()), (3, 7, revision)] {
        let key = CallKey { task: 1, attempt: 1, completion, position: 0 };
        let out = watch_outputs(
            &mut core,
            &limits,
            CoreEvent::run_act(
                key,
                ReplyTo::new(Token::new(91)),
                1,
                ops::Op::Measure { task: target, revision: seen },
                None,
            ),
        );
        let mut part = None;
        for row in &out {
            if let Output::Port(Request::Held(held)) = row
                && let Peer::Hosting(Assemble::Answer { key: answered, part: answer, .. }) = held
                && *answered == key
            {
                assert!(part.replace(answer.clone()).is_none());
            }
        }
        let expected = match completion {
            1 => CallPart::ControlRefused(tasks::Problem::new(Some(1), tasks::Refusal::Reference)),
            2 => CallPart::Moved {
                task: 7,
                now: people::Moved::Hold { revision, reason: people::HoldReason::Procedure },
            },
            3 => CallPart::Revised { task: 7, revision: core.tasks.task(7).unwrap().revisions.spec },
            _ => unreachable!("one of the three calls"),
        };
        assert_eq!(part, Some(expected), "{out:?}");
    }
    assert_eq!(core.tasks.task(7).unwrap().due_reason, tasks::Why::Measured);
}

#[test]
fn a_runs_spec_amendment_keeps_its_targets_parameters_unless_it_names_them() {
    const TARGET: u64 = 7;
    let kept = tasks::Parameter::Number { name: 14, value: 2 };
    let named = tasks::Parameter::Number { name: 14, value: 3 };
    // The host decodes an amendment that omits its parameters as keeping them (`keep`); one that names them,
    // even none, replaces what the target holds.
    let cases: [(bool, &[tasks::Parameter], &[tasks::Parameter]); 3] = [
        (true, &[], core::slice::from_ref(&kept)),
        (false, &[], &[]),
        (false, core::slice::from_ref(&named), core::slice::from_ref(&named)),
    ];
    for (keep, supplied, expected) in cases {
        let (mut core, limits) = tree_core();
        core.calls.reset_decisions_for_test(3);
        let mut run = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
        run.authority.tools = tasks::Tools(core.settings.configured().tools.control.0);
        let mut target = new_row(&core, TARGET, tasks::Funder::Task(1), None);
        target.spec.parameters = Box::new([kept.clone()]);
        for (creator, row) in [(tasks::Party::Person(1), run), (tasks::Party::Task(1), target)] {
            send_task(
                &mut core,
                &limits,
                tasks::Event::Make {
                    reads_project: false,
                    maker: None,
                    places: Box::new([]),
                    reply_to: ReplyTo::new(Token::new(120)),
                    creator,
                    batch: Box::new([row]),
                },
            );
        }
        core.runs.seed_proof(1, RunProof::claimed(1, 1, 1, None, fleet::HostKind::Engine));
        let before = core.tasks.task(TARGET).expect("the run's delegate").clone();
        let words: Box<[u8]> = b"Widen the close-out scope.".as_slice().into();
        let amendment = tasks::Amendment {
            spec: Some(tasks::Spec { words: words.clone(), parameters: supplied.into(), ..before.spec.clone() }),
            ..fixtures::unchanged(b"Clarify scope.")
        };
        let key = CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
        let change = ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: keep };
        let op = ops::Op::Amend { task: TARGET, revision: before.revisions.spec, change };
        watch_outputs(&mut core, &limits, CoreEvent::run_act(key, ReplyTo::new(Token::new(91)), 1, op, None));
        let after = core.tasks.task(TARGET).expect("the amended delegate");
        assert_eq!(after.spec.words, words, "keep {keep}");
        assert_eq!(
            after.revisions.spec,
            before.revisions.spec.checked_add(1).expect("fixture revision"),
            "keep {keep}"
        );
        assert_eq!(after.spec.parameters.as_ref(), expected, "keep {keep}");
    }
}

fn person_task_flight(core: &mut Core, token: Token) -> Option<PersonTaskRoute> {
    let mut found = None;
    for (id, flight) in core.flights.iter() {
        if let flight::Flight::PersonTask { request, .. } = flight
            && *request == token
        {
            found = Some(id);
            break;
        }
    }
    let flight::Flight::PersonTask { route, .. } = core.flights.land_task(found?.token())? else { return None };
    Some(route)
}

#[test]
fn a_party_can_replace_a_tasks_lifetime_allowance_within_its_roles_authority() {
    let (mut core, limits) = core();
    policy(&mut core, true, 1000);
    make_task(&mut core, &limits, 1);
    send_task(
        &mut core,
        &limits,
        tasks::Event::CarvePool {
            reply_to: ReplyTo::new(Token::new(2)),
            project: 1,
            person: 1,
            period: 1,
            budget: 600,
        },
    );
    let mut after = core.tasks.task(1).unwrap().authority.clone();
    after.delegation.tasks = core.authority.role(1, 0).unwrap().authority.delegation.tasks;
    assert!(after.delegation.tasks > core.tasks.delegation(1).unwrap().tasks_left);
    let mut change = tasks::Amendment { authority: Some(after), ..fixtures::unchanged(b"") };
    assert_eq!(
        core.amend_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 1 },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Ok(false)
    );
    change.authority.as_mut().unwrap().delegation.tasks += 1;
    assert_eq!(
        core.amend_admit(
            compound::PartyTask { person: 1, role: Some(people::Role::Owner), project: 1, task: 1 },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Err(people::Refusal::Authority {
            lacking: people::Lack::Tasks { left: core.authority.role(1, 0).unwrap().authority.delegation.tasks },
            proposable: Some(people::Accepter::Role(0)),
        })
    );
}

#[test]
fn person_task_and_escalation_gets_share_the_engine_load_room() {
    use crate::engine::{self, Engine, Event, Peer, Request};
    const MISSING: u64 = 12;
    const REVISION: u64 = 3;
    let (mut core, mut limits) = make_tree();
    sign_in(&mut core, &limits);
    limits.load_slots = 1;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut engine = Engine::from_core(core);
    let mut out = Queue::uncapped();
    let escalation = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::DecideEscalation { task: MISSING, revision: REVISION, decision: people::EscalationDecision::Pass },
    );
    for (key, ask) in [
        (
            1,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::TakePerson { task: MISSING },
            ),
        ),
        (2, escalation.clone()),
    ] {
        step_core_for_test(&mut engine, &env, point_ask(key, ask), &mut out);
    }
    let Some(Request::Held(Peer::Store(engine_store::Out::Load { load, range }))) = out.pop() else {
        panic!("held ended person task load")
    };
    assert_eq!(range, engine_store::Range::Record(Key::Tasks(tasks::Key::Ended(MISSING))));
    assert_point_reply(&mut out, people::Reply::Again(people::Again::Busy));
    engine::step(&mut engine, &env, Event::Store(point_answer(load, None, false)), &mut out);
    let missing = people::Reply::Outcome(people::Outcome::refused(people::Refusal::Unknown));
    assert_point_reply(&mut out, missing.clone());
    engine.core.reclaim();
    step_core_for_test(&mut engine, &env, point_ask(3, escalation), &mut out);
    let Some(Request::Held(Peer::Store(engine_store::Out::Load { load, range }))) = out.pop() else {
        panic!("held escalation decision load")
    };
    assert_eq!(
        range,
        engine_store::Range::Record(Key::Core(CoreKey::EscalationDecision { task: MISSING, revision: REVISION }))
    );
    assert!(out.is_empty());
    // A row of the wrong family is a miss, not an escalation.
    let wrong_family =
        Record::Tasks(tasks::Stored::Ended(Box::new(fixtures::ended_report(MISSING, tasks::Party::Person(1)))));
    engine::step(&mut engine, &env, Event::Store(point_answer(load, Some(wrong_family), false)), &mut out);
    assert_point_reply(&mut out, missing);
}

fn point_ask(key: u8, ask: jig_domain_people::PartyIntent) -> CoreEvent {
    CoreEvent::Act {
        act: Box::new({
            let intent = ask;
            ops::Act {
                by: ops::Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: 9, key: [key; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
    }
}

fn assert_point_reply(out: &mut Queue<Request>, expected: people::Reply) {
    use crate::engine::{Peer, Request, party};
    let mut replies = List::with_capacity(1);
    while let Some(output) = out.pop() {
        match output {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Held(Peer::Party(party::Out::Reply { reply, .. })) => replies.push(reply).unwrap(),
            Request::Held(_) => panic!("answer {expected:?} must not issue another load"),
            Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) => {}
            Request::Now(_) => panic!("only port writes and no start are driven"),
        }
    }
    assert_eq!(replies.as_slice(), [expected]);
}

#[test]
fn a_persons_amendment_changes_a_live_tasks_words_and_is_recorded_as_theirs() {
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    let task = 2;
    let revision = core.tasks.task(task).expect("live task").revisions.spec;
    let mut amendment = fixtures::person_unchanged(b"new context");
    amendment.spec = Some(people::Spec {
        words: b"revised goal".as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
        asks: false,
    });
    let (outcome, out) = ask_with_outputs(
        &mut core,
        &limits,
        215,
        people::PartyIntent::one(
            contract::requests::ApplicationScope::Project(1),
            ops::Op::Amend {
                task,
                revision,
                change: ops::Amending::People { amendment: Box::new(amendment), release: None },
            },
        ),
    );
    assert_eq!(outcome, people::Outcome::Amended { task, released: false });
    let amended = core.tasks.task(task).expect("amended task");
    assert_eq!(amended.spec.words.as_ref(), b"revised goal");
    assert!(amended.revisions.spec > revision, "the amendment is a new specification revision");
    let mut history = 0_u32;
    for request in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::History(row))))) = request
            && row.task == task
            && row.change == tasks::Change::Amended
        {
            assert_eq!(row.by, tasks::Party::Person(1));
            history += 1_u32;
        }
    }
    assert_eq!(history, 1_u32, "one history line says who amended it: {out:?}");
}

/// A project whose person holds a role that may create and accept and amend or cancel nothing of others', with a
/// task of their own (5) and a task of another's (6).
fn requesters_core() -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    sign_in(&mut core, &limits);
    let mut policy = core.authority.policy(1).unwrap().clone();
    let mut narrow = policy.roles[0].clone();
    narrow.number = 5;
    narrow.requests = authority::Requests(1 | 4);
    policy.roles = Box::new([policy.roles[0].clone(), narrow]);
    let mut bounds = *core.authority.limits();
    bounds.roles = 2;
    core.authority = authority::Domain::new(core.authority.rules().clone(), bounds).unwrap();
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    holding(&mut core, &limits, people::Role::Policy { role: 5 });
    for (task, creator) in [(5, 1), (6, 2)] {
        let row = new_row(&core, task, tasks::Funder::Period { project: 1, period: 1 }, None);
        send_task(
            &mut core,
            &limits,
            tasks::Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: ReplyTo::new(Token::new(120)),
                creator: tasks::Party::Person(creator),
                batch: Box::new([row]),
            },
        );
    }
    (core, limits)
}

#[test]
fn a_requester_amends_and_cancels_their_own_task_without_the_roles_amend_and_cancel_bits() {
    let unknown = people::Reply::Outcome(people::Outcome::refused(people::Refusal::Unknown));
    for (task, amends, expected) in [
        (5, true, people::Reply::Outcome(people::Outcome::Amended { task: 5, released: false })),
        (5, false, people::Reply::Outcome(people::Outcome::Cancelled { task: 5 })),
        (6, true, unknown.clone()),
        (6, false, unknown),
    ] {
        let (mut core, limits) = requesters_core();
        let op = if amends {
            ops::Op::Amend {
                task,
                revision: core.tasks.task(task).unwrap().revisions.spec,
                change: ops::Amending::People {
                    amendment: Box::new(fixtures::person_unchanged(b"requester decides")),
                    release: None,
                },
            }
        } else {
            ops::Op::Cancel { task, reason: b"requester closes".as_slice().into(), grace: None }
        };
        let ask = people::PartyIntent::one(contract::requests::ApplicationScope::Project(1), op);
        assert_eq!(ask_reply(&mut core, &limits, 47, ask), expected, "task {task}, amending: {amends}");
    }
}
