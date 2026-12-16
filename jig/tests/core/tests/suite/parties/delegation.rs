//! A party fills a task without becoming its delegates' requester or funder.
use super::*;
use jig_core_world::stories::offers::world_with_policy;
use jig_domain_authority as a;
use jig_domain_contract::ops;
use skein_lib::Wall;

pub(crate) const G: u64 = FIRST;
pub(crate) const A: u64 = 3;
const B: u64 = 4;
const CLOSE: people::Closer = people::Closer { connector: CONNECTOR, code: PROCEDURE };
const CLOSER_REPORT: &[u8] = b"Milestone T9: x";
const NO_QUESTIONS: &[jig_domain_core::documents::InboxObject] = &[];

fn world(seed: u64) -> World {
    with_role(seed, Some(people::Role::Member), true)
}
fn with_role(seed: u64, role: Option<people::Role>, holder: bool) -> World {
    with_initial(seed, role, holder, None)
}
fn closer_world(seed: u64) -> World {
    gathering_world(seed, Some(people::Role::Member), true, true, None, false, GatheringPlacement::Root)
}
fn with_initial(
    seed: u64,
    role: Option<people::Role>,
    holder: bool,
    initial: Option<fn(people::PartyIntent) -> people::PartyIntent>,
) -> World {
    gathering_world(seed, role, holder, false, initial, false, GatheringPlacement::Root)
}

#[derive(Clone, Copy)]
enum GatheringPlacement {
    Root,
    BeneathChat { depth: u32 },
}

fn gathering_world(
    seed: u64,
    role: Option<people::Role>,
    holder: bool,
    closer: bool,
    initial: Option<fn(people::PartyIntent) -> people::PartyIntent>,
    person_answers: bool,
    placement: GatheringPlacement,
) -> World {
    jig_core_world::stories::offers::world_with_policy_and_initial(
        seed,
        role,
        |limits, rules, policy| {
            limits.engine.people.batch = 2;
            limits.engine.tasks.batch = 2;
            limits.engine.authority.batch = 2;
            limits.engine.tasks.tasks = 16;
            limits.engine.tasks.project_tasks = 16;
            limits.engine.tasks.tree_tasks = 16;
            limits.engine.tasks.delegates = 8;
            if let GatheringPlacement::BeneathChat { depth } = placement {
                limits.engine.tasks.depth = depth;
                limits.engine.fleet.slots = 2;
                if depth == 3 {
                    limits.engine.call_records = 6;
                }
            }
            if !holder {
                limits.engine.authority.roles = 2;
                let mut member = policy.roles[0].clone();
                member.number = MEMBER_ROLE;
                member.decides = a::Proposals(0);
                policy.roles = Box::new([policy.roles[0].clone(), member]);
                policy.escalation_role = None;
            }
            let kinds: Box<[a::Executor]> = if closer {
                const EXECUTOR_KINDS: u32 = 3; // Agent, gathering, and closer.
                limits.engine.authority.executors = EXECUTOR_KINDS;
                limits.engine.tasks.executor_kinds = EXECUTOR_KINDS;
                limits.engine.documents.executors = EXECUTOR_KINDS;
                Box::new([
                    a::Executor::Charter(CHARTER),
                    a::Executor::Procedure(CLOSE.code),
                    a::Executor::Procedure(jig_domain_core::GATHERING),
                ])
            } else {
                Box::new([a::Executor::Charter(CHARTER), a::Executor::Procedure(jig_domain_core::GATHERING)])
            };
            for authority in [&mut rules.ceiling, &mut policy.ceiling] {
                authority.delegation = a::Delegation { kinds: kinds.clone(), tasks: 12, depth: 3 };
            }
            for role in &mut policy.roles {
                role.authority.delegation = a::Delegation { kinds: kinds.clone(), tasks: 10, depth: 3 };
                if role.number == OWNER_ROLE {
                    role.authority.budget.spend = 300;
                }
            }
        },
        initial,
        person_answers,
    )
}

fn gathering() -> people::Member {
    let mut member = people_member(b"gather", 100);
    member.executor =
        people::TaskExecutor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
    member.flags.ended_by = people::EndedBy::Requester;
    member.contract = people::Contract::Report { words: 128 };
    member.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: 5, depth: 1 };
    member
}

fn delegate(world: &mut World, key: u8, task: u64, batch: Box<[people::Member]>) {
    ask_as(
        world,
        world.sign_in.expect("signed in"),
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Delegate { task, batch },
        ),
    );
}

fn made(world: &World, first: u64, last: u64, given: Option<people::Given>) {
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created { first, last, given }))
    );
}

#[test]
fn a_party_delegates_beneath_gatherings_and_agents_with_task_funding_and_party_history() {
    for agent in [false, true] {
        let mut world = world(370 + u64::from(agent));
        let mut parent = gathering();
        if agent {
            parent.executor = people::TaskExecutor::Agent { charter: CHARTER };
            parent.flags = people::Flags::PLAIN;
        }
        create(&mut world, Box::new([parent]));
        made(&world, G, G, None);
        let reserved = pool_reserved(&world, PARTY);
        let mut second = people_member(b"second", 20);
        second.dependencies = Box::new([people::Dependency::Batch(0)]);
        delegate(&mut world, 90, G, Box::new([people_member(b"first", 30), second]));
        made(&world, A, B, None);
        assert_eq!(pool_reserved(&world, PARTY), reserved);
        assert_eq!(live_row(&world, G).numbers.reserved, 50);
        for number in [A, B] {
            let row = live_row(&world, number);
            assert_eq!(
                (row.requester, row.funder, row.root, row.depth),
                (tasks::Party::Task(G), tasks::Funder::Task(G), G, 1)
            );
            assert!(world.store.rows.values().any(|row| matches!(row, jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::History(history))) if history.task == number && history.by == tasks::Party::Person(PARTY) && history.change == tasks::Change::Made)));
        }
        assert_eq!(live_row(&world, B).waiting_on.as_ref(), &[A]);
    }
}

#[test]
fn a_party_delegate_is_within_the_tasks_remaining_budget_slots_depth_and_deadline() {
    for case in 0..4 {
        let mut world = world(372 + case);
        let mut parent = gathering();
        if case == 1 {
            parent.authority.delegation.tasks = 1;
        }
        if case == 2 {
            parent.authority.delegation.depth = 0;
        }
        if case == 3 {
            parent.authority.deadline = Some(Wall::from_nanos(1_000_000_000));
        }
        create(&mut world, Box::new([parent]));
        made(&world, G, G, None);
        if case == 0 {
            delegate(&mut world, 89, G, Box::new([people_member(b"reserved", 30)]));
            made(&world, A, A, None);
        }
        let mut first = people_member(b"first", if case == 0 { 50 } else { 10 });
        if case == 3 {
            first.authority.deadline = Some(Wall::from_nanos(2_000_000_000));
        }
        let batch: Box<[people::Member]> =
            if case == 3 { Box::new([first]) } else { Box::new([first, people_member(b"second", 30)]) };
        delegate(&mut world, 91, G, batch);
        let lacking = match case {
            0 => people::Lack::Budget { needs: 80, left: 70 },
            1 => people::Lack::Tasks { left: 1 },
            2 => people::Lack::Depth { most: 0 },
            3 => people::Lack::Deadline,
            _ => unreachable!(),
        };
        refusal(&world, people::Refusal::Authority { lacking, proposable: None });
        assert_eq!(live_row(&world, G).numbers.reserved, if case == 0 { 30 } else { 0 });
        assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Live(if case == 0 { B } else { A }))));
    }
}

#[test]
fn delegate_as_allowed_uses_the_tasks_remaining_after_named_amounts() {
    let mut world = world(376);
    create(&mut world, Box::new([gathering()]));
    delegate(&mut world, 92, G, Box::new([people_member(b"reserved", 30)]));
    made(&world, A, A, None);
    let mut rest = people_member(b"rest", 999);
    rest.budget = people::Budget::AsAllowed { cap: None };
    delegate(&mut world, 93, G, Box::new([people_member(b"named", 20), rest]));
    made(&world, B, 5, Some(people::Given { task: 5, amount: 50 }));
    assert_eq!(live_row(&world, G).numbers.reserved, 100);
    assert_eq!(live_row(&world, 5).numbers.budget, 50);
    let mut capped = with_role(387, Some(people::Role::Maintainer), true);
    let maintainer = capped.sign_in.expect("maintainer");
    let owner = owner(&mut capped);
    let mut parent = gathering();
    parent.authority.spend = 200;
    ask_as(
        &mut capped,
        owner,
        114,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([parent])) },
        ),
    );
    made(&capped, G, G, None);
    capped.sign_in = Some(maintainer);
    let mut member = people_member(b"role cap", 999);
    member.budget = people::Budget::AsAllowed { cap: None };
    delegate(&mut capped, 115, G, Box::new([member.clone()]));
    made(&capped, A, A, Some(people::Given { task: A, amount: 100 }));
    member.budget = people::Budget::AsAllowed { cap: Some(17) };
    delegate(&mut capped, 116, G, Box::new([member]));
    made(&capped, B, B, Some(people::Given { task: B, amount: 17 }));
}

#[test]
fn delegate_reaches_as_the_party_and_judges_ended_dependencies() {
    for how in [None, Some(tasks::Status::Done), Some(tasks::Status::Failed)] {
        let mut world = with_initial(377, Some(people::Role::Member), true, Some(crate::parking::as_report));
        create(&mut world, Box::new([gathering()]));
        if let Some(how) = how {
            end_prerequisite(&mut world, how);
        }
        let mut dependent = depending(&[CHAT]);
        if how == Some(tasks::Status::Done) {
            dependent.inputs = Box::new([CHAT]);
        }
        delegate(&mut world, 94, G, Box::new([dependent]));
        if how == Some(tasks::Status::Failed) {
            refusal(&world, people::Refusal::Dependency { dependency: CHAT, how: people::DependencyStatus::Failed });
        } else {
            made(&world, A, A, None);
            assert_eq!(live_row(&world, A).dependencies.as_ref(), &[CHAT]);
            let waits: &[u64] = if how.is_none() { &[CHAT] } else { &[] };
            assert_eq!(live_row(&world, A).waiting_on.as_ref(), waits);
        }
    }
}

#[test]
fn a_task_document_counts_tasks_left_between_party_delegates() {
    use jig_domain_core::{documents, reads};
    let mut world = world(379);
    let mut parent = gathering();
    parent.authority.delegation.depth = 2;
    create(&mut world, Box::new([parent]));
    made(&world, G, G, None);
    for (key, left, next_tasks) in [(120, 5, 4), (121, 4, 3), (122, 3, 3)] {
        jig_core_world::reads::ask(&mut world, u64::from(key), reads::Read::Task { task: G });
        let reads::Answer::Document(document) = jig_core_world::reads::latest(&world) else {
            panic!("task document answer")
        };
        let documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
        assert_eq!(document.tasks_left, left);
        let mut child = people_member(b"delegate", 10);
        child.authority.delegation =
            people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: next_tasks, depth: 1 };
        delegate(&mut world, key, G, Box::new([child]));
        if key == 122 {
            refusal(&world, people::Refusal::Authority { lacking: people::Lack::Tasks { left: 3 }, proposable: None });
        } else {
            let task = if key == 120 { A } else { B };
            made(&world, task, task, None);
        }
    }
}

#[test]
fn a_party_fills_then_concludes_a_gathering_and_its_two_delegates_end_it() {
    let mut world = world(378);
    create(&mut world, Box::new([gathering()]));
    delegate(&mut world, 95, G, Box::new([people_member(b"first", 30)]));
    let mut second = people_member(b"second", 20);
    second.dependencies = Box::new([people::Dependency::Existing(A)]);
    delegate(&mut world, 96, G, Box::new([second]));
    made(&world, B, B, None);
    let sign_in = world.sign_in.expect("signed in");
    ask_as(
        &mut world,
        sign_in,
        97,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Conclude { task: G },
        ),
    );
    let at = live_row(&world, G).concluded().expect("concluded").at;
    delegate(&mut world, 98, G, Box::new([people_member(b"too late", 1)]));
    refusal(&world, people::Refusal::Concluded { at });
    finish(&mut world); // the pre-existing chat frees the worker
    assert_eq!(world.assigned.as_ref().expect("first").task, A);
    finish(&mut world);
    assert_eq!(world.assigned.as_ref().expect("second").task, B);
    finish(&mut world);
    let jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))) =
        world.store.rows.get(&task_key(tasks::Key::Ended(G))).expect("ended gathering")
    else {
        panic!("ended row")
    };
    assert_eq!(
        row.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: b"Concluded: 2 done, 0 failed, 0 cancelled.".as_slice().into()
        }))
    );
}

fn with_closer() -> people::Member {
    let mut parent = gathering();
    parent.flags.ended_by = people::EndedBy::Closer(CLOSE);
    parent
}

#[test]
fn a_party_cannot_name_a_closer_its_gathering_cannot_delegate() {
    let mut world = closer_world(394);
    create(&mut world, Box::new([with_closer()]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::TaskKind {
                executor: Some(people::TaskExecutor::Procedure { connector: CLOSE.connector, code: CLOSE.code }),
            },
            proposable: None,
        },
    );
}

#[test]
fn a_partys_gathering_ends_with_its_procedures_result() {
    use jig_domain_contract as jig;
    use jig_domain_core as core;
    let mut world = closer_world(395);
    world.hold_procedures = true;
    let mut parent = with_closer();
    parent.authority.delegation.kinds =
        Box::new([people::Executor::Charter(CHARTER), people::Executor::Procedure(CLOSE.code)]);
    create(&mut world, Box::new([parent]));
    made(&world, G, G, None);
    delegate(&mut world, 130, G, Box::new([people_member(b"joined work", 10)]));
    let sign_in = world.sign_in.expect("signed in");
    ask_as(
        &mut world,
        sign_in,
        131,
        jig_domain_people::PartyIntent::one(
            jig::requests::ApplicationScope::Project(PROJECT),
            ops::Op::Conclude { task: G },
        ),
    );
    finish(&mut world); // the pre-existing chat frees the worker
    finish(&mut world);
    let closer = live_row(&world, G).closer.expect("live closer");
    let query = core::documents::TaskQuery {
        project: Some(PROJECT),
        requester: None,
        ..jig_test_profile::fixtures::own_tasks()
    };
    jig_core_world::reads::ask(&mut world, 132, core::reads::Read::Tasks { query, live: None, ended: None });
    let core::reads::Answer::Tasks(page) = jig_core_world::reads::latest(&world) else { panic!("task page") };
    let line = page.live.iter().find(|line| line.chip.number == G).expect("gathering line");
    assert_eq!((line.delegates_done, line.delegates_total), (1, 1));

    let &(step, connector, code, _) = world.procedure_inputs.last().expect("procedure input");
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: CLOSER_REPORT.into() };
    world.send(jig_test_domain::Event::connector_up(
        connector,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: closer,
            step,
            code: u32::from(code),
            decision: core::ProcedureStep::new(core::StepEnd::Result(result.clone())),
        }),
    ));
    let jig_test_domain::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) =
        world.store.rows.get(&task_key(tasks::Key::Ended(G))).expect("ended gathering")
    else {
        panic!("ended gathering row")
    };
    assert_eq!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(result)));
}

pub(crate) fn question_world(seed: u64, person_answers: bool) -> World {
    let mut world =
        gathering_world(seed, Some(people::Role::Member), true, false, None, person_answers, GatheringPlacement::Root);
    let mut parent = gathering();
    parent.authority.tools = jig_domain_core::ToolFamilies::JIG.message.0;
    create(&mut world, Box::new([parent]));
    let mut child = people_member(b"ask", 30);
    child.authority.tools = jig_domain_core::ToolFamilies::JIG.message.0;
    delegate(&mut world, 117, G, Box::new([child]));
    made(&world, A, A, None);
    world
}

fn gathering_question(world: &mut World) -> u64 {
    use jig_domain_core as core;
    use skein_lib::{ReplyTo, Token};
    assert_eq!(world.assigned.as_ref().expect("delegate run").task, A);
    let attempt = world.assigned.as_ref().expect("delegate run").attempt;
    world.send(world.run_act(
        core::CallKey { task: A, attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(40_001)),
        ops::Op::Message { task: G, kind: tasks::MessageKind::Question, words: b"proceed?".as_slice().into() },
        None,
    ));
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = world.answers.last() else {
        panic!("question admitted: {:?}", world.answers.last())
    };
    *message
}

pub(crate) fn answer_gathering_question(world: &mut World, sign_in: u64, question: u64, words: &[u8]) {
    ask_as(
        world,
        sign_in,
        118,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            ops::Op::Message { task: G, words: words.into(), kind: tasks::MessageKind::Answer { question } },
        ),
    );
}

#[test]
fn a_gatherings_delegate_asks_its_person_and_hears_the_answer_from_its_requester() {
    use jig_domain_core::{documents, reads};
    let mut world = question_world(388, true);
    finish(&mut world);
    let question = gathering_question(&mut world);
    assert_eq!(live_row(&world, A).questions[0].answerer, tasks::Party::Person(PARTY));
    assert!(live_row(&world, G).inbox.is_empty(), "the gathering keeps no question");
    let sign_in = world.sign_in.expect("signed in");
    assert_eq!(
        inbox(&mut world, sign_in, reads::Group::Questions),
        vec![documents::InboxObject::Question { message: question }]
    );
    jig_core_world::reads::ask(&mut world, 911, reads::Read::Question { task: G, message: question });
    let reads::Answer::Document(frame) = jig_core_world::reads::latest(&world) else { panic!("live question") };
    let documents::Document::Question(document) = frame.as_ref() else { panic!("question document") };
    assert_eq!(document.from, tasks::Party::Task(A));
    assert_eq!(document.words.bytes.as_ref(), b"proceed?");
    answer_gathering_question(&mut world, sign_in, question, b"proceed");
    assert!(live_row(&world, A).questions.is_empty(), "answer: {:?}", world.people_answers.last());
    assert!(live_row(&world, A).inbox.iter().any(|word| word.from == tasks::Party::Task(G)
        && word.kind == tasks::MessageKind::Answer { question }
        && word.words.as_ref() == b"proceed"));
    assert!(live_row(&world, G).inbox.is_empty(), "the gathering keeps no answer notice");
    assert_eq!(live_row(&world, G).question_lines[0].answer.expect("retained answer").task, A);
    assert_eq!(inbox(&mut world, sign_in, reads::Group::Questions).as_slice(), NO_QUESTIONS);
}

pub(crate) fn deployment_gathering(seed: u64) -> World {
    let mut world = question_world(seed, true);
    // A deployment-owned gathering is a restored fixture, not a person's Create.
    let mut row = live_row(&world, G).clone();
    row.requester = tasks::Party::Deployment { project: PROJECT };
    crate::passed_messages::seed_row(&mut world, row);
    world.restart(seed, false);
    crate::run_helpers::hello(&mut world);
    world
}

#[test]
fn a_deployments_gathering_refuses_its_delegates_unread_words_and_question() {
    use jig_domain_core::{self as core, reads};
    let mut world = deployment_gathering(389);
    let before = (live_row(&world, G).clone(), live_row(&world, A).clone());
    for (position, kind, question) in [(0, tasks::MessageKind::Words, false), (1, tasks::MessageKind::Question, true)] {
        crate::passed_messages::send(&mut world, G, position, kind, b"proceed");
        assert_eq!(
            world.answers.last().expect("the delegate's answer").2,
            core::CallPart::MessageRefused(tasks::Problem::new(Some(G), tasks::Refusal::Unread { question }))
        );
        assert_eq!((live_row(&world, G), live_row(&world, A)), (&before.0, &before.1));
    }
    let sign_in = world.sign_in.expect("signed in");
    assert_eq!(inbox(&mut world, sign_in, reads::Group::Questions).as_slice(), NO_QUESTIONS);
    other_party(&mut world, people::Role::Member);
    let other = world.sign_in.expect("second party signed in");
    assert_eq!(inbox(&mut world, other, reads::Group::Questions).as_slice(), NO_QUESTIONS);
}

#[test]
fn a_delegate_checks_the_partys_role_and_names_its_missing_executor_without_a_proposal() {
    for role in [people::Role::Member, people::Role::Observer] {
        let mut world = world_with_policy(379, Some(role), |_, _, policy| {
            policy.roles.iter_mut().find(|r| r.number == role.number()).expect("role").authority.delegation.kinds =
                Box::new([a::Executor::Procedure(PROCEDURE)]);
        });
        delegate(&mut world, 99, CHAT, Box::new([people_member(b"agent", 10)]));
        let why = if role == people::Role::Observer {
            people::Refusal::Role { held: Some(role) }
        } else {
            people::Refusal::Authority {
                lacking: people::Lack::TaskKind { executor: Some(people::TaskExecutor::Agent { charter: CHARTER }) },
                proposable: None,
            }
        };
        refusal(&world, why);
    }
}

#[test]
fn delegate_has_task_act_reach_and_refuses_ended_and_person_creators() {
    for maintainer in [false, true] {
        let role = if maintainer { people::Role::Maintainer } else { people::Role::Member };
        let mut world = with_role(380, Some(role), true);
        create(&mut world, Box::new([gathering()]));
        other_party(&mut world, role);
        delegate(&mut world, 100, G, Box::new([people_member(b"child", 10)]));
        if maintainer {
            made(&world, A, A, None);
        } else {
            refusal(&world, people::Refusal::Unknown);
        }
    }
    let mut world = world(381);
    create(&mut world, Box::new([gathering()]));
    let sign_in = world.sign_in.expect("signed in");
    ask_as(
        &mut world,
        sign_in,
        101,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Conclude { task: G },
        ),
    );
    delegate(&mut world, 102, G, Box::new([people_member(b"ended", 10)]));
    assert!(matches!(
        world.people_answers.last(),
        Some(people::Reply::Outcome(people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(people::Refusal::Ended { how: people::Ending::Done, .. })
        })))
    ));
    let mut below = self::world(386);
    create(&mut below, Box::new([gathering()]));
    delegate(&mut below, 110, G, Box::new([people_member(b"ended delegate", 10)]));
    finish(&mut below);
    finish(&mut below);
    for root_ended in [false, true] {
        if root_ended {
            let sign_in = below.sign_in.expect("signed in");
            ask_as(
                &mut below,
                sign_in,
                111,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::Conclude { task: G },
                ),
            );
        }
        delegate(&mut below, if root_ended { 113 } else { 112 }, A, Box::new([people_member(b"too late", 1)]));
        assert!(matches!(
            below.people_answers.last(),
            Some(people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                at: None,
                why: people::Why::Refusal(people::Refusal::Ended { how: people::Ending::Done, .. })
            })))
        ));
    }
    let mut world = person_world(382);
    let mut person = people_member(b"person", 10);
    person.executor = people::TaskExecutor::Person(people::PersonAddress::Role(MEMBER_ROLE));
    person.contract = people::Contract::Report { words: jig_domain_tasks::REPORT_FLOOR };
    create(&mut world, Box::new([person]));
    delegate(&mut world, 103, G, Box::new([people_member(b"child", 10)]));
    refusal(
        &world,
        people::Refusal::Authority { lacking: people::Lack::TaskKind { executor: None }, proposable: None },
    );
}

#[test]
fn delegate_rejects_dependencies_and_inputs_outside_the_partys_tree() {
    for input in [false, true] {
        let mut world = world(383);
        create(&mut world, Box::new([gathering()]));
        let original = world.sign_in.expect("original party");
        other_party(&mut world, people::Role::Member);
        create_at(&mut world, 104, Box::new([people_member(b"outside", 10)]));
        made(&world, A, A, None);
        if input {
            finish(&mut world);
            finish(&mut world);
        }
        world.sign_in = Some(original);
        let mut member = people_member(b"consumer", 10);
        if input {
            member.inputs = Box::new([A]);
        } else {
            member.dependencies = Box::new([people::Dependency::Existing(A)]);
        }
        delegate(&mut world, 105, G, Box::new([member]));
        refusal(&world, people::Refusal::Unknown);
    }
}

#[test]
fn delegate_needs_no_escalation_holder_and_refuses_a_task_requested_conversation() {
    let mut world = with_role(384, None, false);
    create(&mut world, Box::new([gathering()]));
    made(&world, G, G, None);
    let sign_in = world.sign_in.expect("signed in");
    ask_as(
        &mut world,
        sign_in,
        106,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]),
            },
        ),
    );
    delegate(&mut world, 107, G, Box::new([people_member(b"no holder needed", 10)]));
    made(&world, A, A, None);
    let mut conversation = people_member(b"conversation", 10);
    conversation.flags.conversation = true;
    delegate(&mut world, 108, G, Box::new([conversation]));
    refusal(&world, people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Conversation });
    let mut requester = people_member(b"requester ended", 10);
    requester.flags.ended_by = people::EndedBy::Requester;
    delegate(&mut world, 109, G, Box::new([requester]));
    refusal(&world, people::Refusal::NotWellFormed { at: 0, why: people::Malformed::EndedBy });
}

#[test]
fn a_gatherings_question_passes_from_its_person_at_eight_hours() {
    const PARTY_SPAN: skein_lib::Duration = skein_lib::Duration::from_secs(8 * 3600);
    const ESCALATION_ROLE: u32 = 0; // The plan fixture's policy.
    let mut world = question_world(391, true);
    finish(&mut world);
    let (now, wall) = world.clocks();
    world.set_clock(now, wall);
    let question = gathering_question(&mut world);
    let bound = Wall::from_nanos(wall.as_nanos() + PARTY_SPAN.as_nanos());
    world.fire_due(now.saturating_add(PARTY_SPAN), bound);
    let row = live_row(&world, A);
    assert_eq!(row.questions[0].number, question);
    assert_eq!(
        row.questions[0].offer,
        Some(tasks::QuestionOffer {
            holder: tasks::EscalationHolder::Role { project: PROJECT, role: ESCALATION_ROLE },
            since: bound,
            relay: None,
            holding: None,
            context: None,
        })
    );
}

fn chat_with_no_delegation(mut intent: people::PartyIntent) -> people::PartyIntent {
    let op = intent.ops.get_mut(0).expect("initial chat create");
    let ops::Op::Create { batch: ops::Batch::People(batch) } = op else { panic!("chat fixture") };
    batch[0].authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    batch[0].authority.deadline = None;
    batch[0].authority.spend = 10;
    batch[0].budget = people::Budget::Named;
    intent
}

#[test]
fn only_the_application_starts_a_single_party_funded_work_beneath_a_chat() {
    use super::super::application_delegates::{party_part, party_recipe, party_work};
    let mut world = with_initial(740, Some(people::Role::Member), true, Some(chat_with_no_delegation));
    let before = live_row(&world, CHAT).numbers;
    let mut work = people_member(b"start work", 0);
    work.budget = people::Budget::AsAllowed { cap: None };
    let start = party_recipe(b"start", &work);
    party_work(&mut work, b"hand-it-over", Box::new([start]));
    delegate(&mut world, 140, CHAT, Box::new([work.clone()]));
    assert!(matches!(world.people_answers.last(), Some(people::Reply::Refused(people::Refusal::Recipe { .. }))));
    let malformed = party_part(
        &mut world,
        141,
        0,
        ops::Op::Delegate { task: CHAT, batch: Box::new([work.clone(), people_member(b"extra", 0)]) },
    );
    assert!(matches!(malformed.party_refusal(), Some(people::Refusal::Recipe { .. })), "{malformed:?}");
    let mut beyond_role = work.clone();
    beyond_role.budget = people::Budget::Named;
    beyond_role.authority.spend = 101;
    let too_large = party_part(&mut world, 142, 0, ops::Op::Delegate { task: CHAT, batch: Box::new([beyond_role]) });
    assert!(
        matches!(
            too_large.party_refusal(),
            Some(people::Refusal::Authority { lacking: people::Lack::Budget { needs: 101, left: 100 }, .. })
        ),
        "{too_large:?}"
    );
    assert!(live_row(&world, CHAT).delegates.is_empty());
    let (pool, old) = world.domain.core().person_pool(PROJECT, PARTY);
    let outcome = party_part(&mut world, 143, 0, ops::Op::Delegate { task: CHAT, batch: Box::new([work.clone()]) });
    assert_eq!(
        outcome,
        people::Outcome::Created { first: G, last: G, given: Some(people::Given { task: G, amount: 100 }) }
    );
    assert_eq!(live_row(&world, CHAT).numbers, before);
    assert_eq!(live_row(&world, CHAT).made, 2);
    let (_, after) = world.domain.core().person_pool(PROJECT, PARTY);
    assert_eq!(after.reserved, old.reserved + 100);
    let row = live_row(&world, G);
    assert_eq!(
        (row.work, row.recipe.as_deref(), row.requester, row.funder),
        (G, Some(b"start".as_slice()), tasks::Party::Task(CHAT), pool)
    );
    let parent = world.assignments[0];
    let child =
        jig_core_world::fixtures::member(&world, tasks::Executor::Agent { charter: CHARTER }, b"run delegation");
    world.send(world.run_act(
        jig_domain_core::CallKey { task: parent.0, attempt: parent.1, completion: 1, position: 0 },
        skein_lib::ReplyTo::new(skein_lib::Token::new(40_101)),
        ops::Op::Create { batch: ops::Batch::Tasks(Box::new([child])) },
        None,
    ));
    assert!(
        matches!(world.answers.last(), Some((_, _, jig_domain_core::CallPart::DelegationDenied { .. }))),
        "{:?}",
        world.answers.last()
    );
    let signed = world.sign_in.expect("member signed in");
    let owner = owner(&mut world);
    ask_as(
        &mut world,
        owner,
        144,
        people::PartyIntent::one(
            people::ApplicationScope::Project(PROJECT),
            ops::Op::SetPool { person: PARTY, budget: after.reserved + 7 },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PoolSet { person: PARTY, project: PROJECT }))
    );
    world.sign_in = Some(signed);
    work.budget = people::Budget::Named;
    work.authority.spend = 8;
    let unaffordable = party_part(&mut world, 145, 1, ops::Op::Delegate { task: CHAT, batch: Box::new([work]) });
    assert!(
        matches!(
            unaffordable.party_refusal(),
            Some(people::Refusal::Authority { lacking: people::Lack::Budget { needs: 8, left: 7 }, .. })
        ),
        "{unaffordable:?}"
    );
    assert_eq!(live_row(&world, CHAT).delegates.as_ref(), &[G]);
}

pub(crate) fn steering_world(seed: u64) -> (World, u64) {
    use super::super::application_delegates::{party_part, party_recipe, party_work};
    let mut world = gathering_world(
        seed,
        None,
        true,
        false,
        Some(chat_with_no_delegation),
        false,
        GatheringPlacement::BeneathChat { depth: 3 },
    );
    let mut parent = gathering();
    parent.authority.delegation.depth = 2;
    let mut first = people_member(b"first delegate", 30);
    first.recipe = Some(b"join".as_slice().into());
    let mut second = first.clone();
    second.words = b"second delegate".as_slice().into();
    first.authority.delegation =
        people::Delegation { kinds: Box::new([people::Executor::Charter(CHARTER)]), tasks: 1, depth: 1 };
    let join = party_recipe(b"join", &first);
    let check = people_member(b"deeper work", 10);
    let mut start = party_recipe(b"start", &parent);
    start.gathers.clone_from(&first.recipe);
    party_work(&mut parent, b"collect", Box::new([start, join]));
    assert_eq!(
        party_part(&mut world, 146, 0, ops::Op::Delegate { task: CHAT, batch: Box::new([parent]) }),
        people::Outcome::Created { first: G, last: G, given: None },
    );
    assert_eq!(
        party_part(&mut world, 147, 1, ops::Op::Delegate { task: G, batch: Box::new([first, second]) }),
        people::Outcome::Created { first: A, last: B, given: None },
    );
    let x = B + 1;
    assert_eq!(
        party_part(&mut world, 148, 2, ops::Op::Delegate { task: A, batch: Box::new([check]) }),
        people::Outcome::Created { first: x, last: x, given: None },
    );
    (world, x)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one durable story follows the gathering, its delegate, and their conversation"
)]
fn a_gathering_beneath_a_chat_passes_its_delegates_questions_proposals_and_holds() {
    use super::super::application_delegates::{party_part, party_recipe, party_work};
    use jig_domain_core::{self as core, documents, reads};
    use skein_lib::{ReplyTo, Token};
    let mut world = gathering_world(
        741,
        None,
        true,
        false,
        Some(chat_with_no_delegation),
        true,
        GatheringPlacement::BeneathChat { depth: 2 },
    );

    let mut parent = gathering();
    delegate(&mut world, 145, CHAT, Box::new([parent.clone()]));
    assert!(
        world
            .people_answers
            .last()
            .is_some_and(|reply| matches!(reply, people::Reply::Outcome(outcome) if outcome.party_refusal().is_some()))
    );
    assert!(live_row(&world, CHAT).delegates.is_empty());
    parent.authority.tools = core::ToolFamilies::JIG.message.0 | core::ToolFamilies::JIG.propose.0;
    let mut child = people_member(b"ask", 30);
    child.authority.tools = parent.authority.tools;
    child.recipe = Some(b"join".as_slice().into());
    let mut start = party_recipe(b"start", &parent);
    start.gathers = child.recipe.clone();
    party_work(&mut parent, b"collect", Box::new([start, party_recipe(b"join", &child)]));
    let outcome = party_part(&mut world, 146, 0, ops::Op::Delegate { task: CHAT, batch: Box::new([parent]) });
    assert_eq!(outcome, people::Outcome::Created { first: G, last: G, given: None });
    let funder = live_row(&world, G).funder;
    assert!(matches!(funder, tasks::Funder::Pool { person: PARTY, .. }));
    let joined = party_part(&mut world, 147, 1, ops::Op::Delegate { task: G, batch: Box::new([child]) });
    assert_eq!(joined, people::Outcome::Created { first: A, last: A, given: None });
    assert_eq!((live_row(&world, A).work, live_row(&world, A).funder), (G, tasks::Funder::Task(G)));
    let question = gathering_question(&mut world);
    assert_eq!(
        world.domain.core().tasks.waiting_effect_problem(A).map(|problem| problem.why),
        Some(tasks::Refusal::KeptQuestion { question })
    );
    assert!(live_row(&world, G).question_lines.is_empty());
    assert!(live_row(&world, G).inbox.is_empty());
    assert_eq!(live_row(&world, CHAT).question_lines.last().expect("question waiting at the chat").message, question);
    let sign_in = world.sign_in.expect("signed in");
    assert_eq!(
        inbox(&mut world, sign_in, reads::Group::Questions),
        vec![documents::InboxObject::Question { message: question }]
    );
    let chat_attempt = world.assignments.iter().rev().find(|(task, _)| *task == CHAT).expect("chat run").1;
    world.send(world.run_act(
        core::CallKey { task: CHAT, attempt: chat_attempt, completion: 1, position: 0 },
        ReplyTo::new(Token::new(40_102)),
        ops::Op::Message {
            task: A,
            kind: tasks::MessageKind::Answer { question },
            words: b"from chat".as_slice().into(),
        },
        None,
    ));
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::MessageRefused(problem)))
        if problem.why == tasks::Refusal::PersonAnswers { question }));
    assert_eq!(live_row(&world, A).questions[0].number, question);
    ask_as(
        &mut world,
        sign_in,
        148,
        people::PartyIntent::one(
            people::ApplicationScope::Project(PROJECT),
            ops::Op::Message {
                task: CHAT,
                kind: tasks::MessageKind::Answer { question },
                words: b"from person".as_slice().into(),
            },
        ),
    );
    assert!(matches!(
        world.people_answers.last(),
        Some(people::Reply::Outcome(people::Outcome::QuestionAnswered { .. }))
    ));
    let row = live_row(&world, A);
    assert!(row.questions.is_empty());
    assert!(row.inbox.iter().any(|word| word.from == tasks::Party::Task(G)
        && word.kind == (tasks::MessageKind::Answer { question })
        && word.words.as_ref() == b"from person"
        && word.eligible));

    let proposal = tasks::ProposalAction::Widen { task: A, authority: live_row(&world, A).authority.clone() };
    let env = world.env();
    assert_eq!(
        world.domain.core().proposal_holder(&env.limits.engine, A, &proposal, false, None, env.wall),
        Some(tasks::ProposalHolder::Person(PARTY)),
    );
    world.send(jig_test_domain::Event::connector_up(
        CONNECTOR,
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            task: A,
            why: tasks::Hold::Drift,
            source: None,
            fence: None,
        }),
    ));
    let escalation = &live_row(&world, A).escalation;
    assert!(
        matches!(escalation, tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Person(PARTY), .. }),
        "{escalation:?}"
    );

    world.restart_current();
    assert!(world.domain.ready(), "restart: {:?}", world.domain.start_failure());

    let row = live_row(&world, G);
    assert_eq!((row.work, row.funder, row.requester), (G, funder, tasks::Party::Task(CHAT)));
    assert_eq!(world.domain.core().work(G).expect("restored work").name.as_ref(), b"collect");
    ask_as(
        &mut world,
        sign_in,
        149,
        people::PartyIntent::one(people::ApplicationScope::Project(PROJECT), ops::Op::Conclude { task: G }),
    );
    assert!(live_row(&world, G).concluded().is_some_and(|concluded| concluded.by == PARTY));
    assert_eq!(live_row(&world, G).delegates.as_ref(), &[A]);
}
