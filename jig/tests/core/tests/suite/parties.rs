use jig_core_world::fixtures::{
    CONNECTOR, PARTY, PROJECT, ask_as, deadlines::decide, deadlines::propose, inbox_objects as inbox, live_row, refusal,
};
use jig_core_world::world::Setup;
const OWNER_ROLE: u32 = 0;
use jig_core_world::stories::offers::no_holder_fixture;
use jig_core_world::stories::offers::world_with;
use jig_core_world::world::World;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_profile::fixtures::people_member;
use jig_test_profile::fixtures::proposal_object;
const FIRST: u64 = 2;
const LAST: u64 = 3;
const CREATE_REQUEST: u8 = 31;
const PROPOSE_REQUEST: u8 = 32;
const DECIDE_REQUEST: u8 = 33;
const WITHDRAW_REQUEST: u8 = 34;
const GOAL_REQUEST: u8 = 32;
const AMEND_REQUEST: u8 = 35;
const REJECTED_AT: skein_lib::Wall = skein_lib::Wall::from_nanos(92_000_000);
const WITHDRAWN_AT: skein_lib::Wall = skein_lib::Wall::from_nanos(91_000_000);
fn batch_world(seed: u64) -> World {
    batch_world_with(seed, None)
}

fn batch_world_with(seed: u64, initial: Option<fn(people::PartyIntent) -> people::PartyIntent>) -> World {
    jig_core_world::stories::offers::world_with_policy_and_initial(
        seed,
        Some(people::Role::Member),
        |limits, _, _| {
            limits.engine.tasks.batch = 2;
            limits.engine.authority.batch = 2;
            limits.engine.people.batch = 2;
            limits.engine.tasks.dependencies = 3;
            limits.engine.tasks.tasks = 8;
            limits.engine.tasks.project_tasks = 8;
        },
        initial,
        false,
    )
}
fn create(world: &mut World, batch: Box<[people::Member]>) {
    ask_as(
        world,
        world.sign_in.expect("member signed in"),
        CREATE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
}
#[test]
fn a_partys_batch_of_two_agents_tasks_is_made_as_their_roots() {
    let mut world = batch_world(301);
    let mut first = people_member(b"gather the facts", 20);
    first.tracked = Some(3);
    first.label = 41;
    let mut second = people_member(b"write the summary", 30);
    second.label = 42;
    second.dependencies = Box::new([people::Dependency::Batch(0)]);
    create(&mut world, Box::new([first, second]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created { first: FIRST, last: LAST, given: None }))
    );
    let first = live_row(&world, FIRST);
    assert_eq!(first.requester, tasks::Party::Person(PARTY));
    assert_eq!((first.tracked, first.label, first.numbers.budget), (Some(3), 41, 20));
    assert_eq!(first.flags, tasks::Flags::PLAIN);
    let second = live_row(&world, LAST);
    assert_eq!((second.label, second.dependencies.as_ref()), (42, [FIRST].as_slice()));
    assert_eq!(second.funder, tasks::Funder::Pool { project: PROJECT, person: PARTY, period: 1 });
}
#[test]
fn a_partys_batch_with_a_dependency_circle_is_refused_naming_its_tasks_in_order() {
    let mut world = batch_world(302);
    let mut first = people_member(b"first", 20);
    first.dependencies = Box::new([people::Dependency::Batch(1)]);
    let mut second = people_member(b"second", 20);
    second.dependencies = Box::new([people::Dependency::Batch(0)]);
    create(&mut world, Box::new([first, second]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Circle {
            tasks: Box::new([FIRST, LAST]),
            cut: false
        })))
    );
    assert_eq!(
        world
            .store
            .rows
            .keys()
            .filter(|key| matches!(key, jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_)))))
            .count(),
        1
    );
}
#[test]
fn a_partys_batch_is_refused_while_nobody_holds_its_escalations() {
    let (configuration, limits) = no_holder_fixture(303);
    let mut world = World::new(Setup { seed: 303, configuration: Some(configuration), limits, ..Setup::default() });
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]),
        },
    )));
    create(&mut world, Box::new([people_member(b"first", 20)]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::NoEscalationHolder)))
    );
}
#[test]
fn a_partys_batch_beyond_their_pool_is_refused_naming_the_budget() {
    let mut world = batch_world(304);
    create(&mut world, Box::new([people_member(b"costly", 101)]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 101, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE))
        })))
    );
}
#[test]
fn a_partys_batch_naming_an_unknown_charter_is_not_offered() {
    let mut world = batch_world(305);
    let mut task = people_member(b"first", 20);
    task.executor = people::TaskExecutor::Agent { charter: 99 };
    create(&mut world, Box::new([task]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::NotOffered)))
    );
}

const MEMBER_ROLE: u32 = 2;
const PROCEDURE: u32 = 1;
const CHARTER: u32 = 1;
const OTHER_PARTY: u64 = 3;
const CHAT: u64 = 1;
const SECOND_MEMBER: u32 = 1;
const FIRST_MEMBER: u32 = 0;
const INBOX_REQUEST: u64 = 8301;
const PARAMETER: u32 = 13;
const WRITE_KIND: u16 = 5;

fn finish(world: &mut World) {
    jig_core_world::fixtures::finish_chat(world, 0, b"");
}

fn person_world(seed: u64) -> World {
    person_world_with_procedure(seed, PROCEDURE)
}
fn person_world_with_procedure(seed: u64, procedure: u32) -> World {
    person_world_with_procedure_role(seed, procedure, people::Role::Member)
}
fn person_world_with_procedure_role(seed: u64, procedure: u32, role: people::Role) -> World {
    jig_core_world::stories::offers::world_with_policy(seed, Some(role), |limits, rules, policy| {
        jig_test_profile::admit_person_reports(limits, 2);
        limits.engine.people.batch = 2;
        limits.engine.tasks.batch = 2;
        limits.engine.authority.batch = 2;
        limits.engine.tasks.tasks = 8;
        limits.engine.tasks.project_tasks = 8;
        limits.engine.tasks.executor_kinds = 3;
        limits.engine.authority.executors = 3;
        limits.engine.documents.executors = 3;
        let kinds: Box<[jig_domain_authority::Executor]> = Box::new([
            jig_domain_authority::Executor::Charter(CHARTER),
            jig_domain_authority::Executor::Procedure(procedure),
            jig_domain_authority::Executor::Role(MEMBER_ROLE),
        ]);
        rules.ceiling.delegation.kinds.clone_from(&kinds);
        policy.ceiling.delegation.kinds.clone_from(&kinds);
        for role in &mut policy.roles {
            role.authority.delegation.kinds.clone_from(&kinds);
        }
    })
}
fn other_party(world: &mut World, role: people::Role) {
    jig_core_world::fixtures::second_party(world, b"second-party", role);
}
fn person_inbox(world: &mut World) -> Vec<u64> {
    use jig_domain_core::{documents, reads};
    jig_core_world::reads::ask(
        world,
        INBOX_REQUEST,
        reads::Read::Inbox {
            group: reads::Group::PersonTasks,
            filter: reads::Filter { project: Some(PROJECT), goal: None },
            from: None,
        },
    );
    let reads::Answer::Page(page) = jig_core_world::reads::latest(world) else { panic!("person-task page") };
    page.rows
        .iter()
        .map(|row| {
            let reads::PageRow::Inbox(entry) = row else { panic!("inbox row") };
            let documents::TaskLink::Live(chip) = &entry.task else { panic!("live person task") };
            chip.number
        })
        .collect()
}
#[test]
fn a_partys_batch_of_an_agents_task_and_a_person_task_is_made() {
    let mut world = person_world(306);
    let agent = people_member(b"collect", 20);
    let mut person = people_member(b"check", 20);
    person.executor = people::TaskExecutor::Person(people::PersonAddress::Role(MEMBER_ROLE));
    person.contract = people::Contract::Report { words: jig_domain_tasks::REPORT_FLOOR };
    person.dependencies = Box::new([people::Dependency::Batch(FIRST_MEMBER)]);
    create(&mut world, Box::new([agent, person]));
    assert_eq!(live_row(&world, LAST).dependencies.as_ref(), &[FIRST]);
    assert_eq!(live_row(&world, LAST).person_wait(), None);
    assert_eq!(person_inbox(&mut world), Vec::<u64>::new());
    finish(&mut world);
    assert_eq!(world.assigned.as_ref().expect("batch agent").task, FIRST);
    finish(&mut world);
    assert_eq!(live_row(&world, LAST).executor(), tasks::Executor::Person(tasks::PersonAddress::Role(MEMBER_ROLE)));
    assert_eq!(person_inbox(&mut world), vec![LAST]);
}
#[test]
fn a_budget_as_allowed_beside_named_amounts_is_named_in_the_answer() {
    let mut world = batch_world(307);
    let mut allowed = people_member(b"remaining", 999);
    allowed.budget = people::Budget::AsAllowed { cap: None };
    create(&mut world, Box::new([people_member(b"named", 30), allowed]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created {
            first: FIRST,
            last: LAST,
            given: Some(people::Given { task: LAST, amount: 70 })
        }))
    );
    assert_eq!(live_row(&world, LAST).numbers.budget, 70);
}
#[test]
fn a_budget_as_allowed_that_comes_to_nothing_is_refused() {
    let mut world = batch_world(308);
    let mut allowed = people_member(b"remaining", 0);
    allowed.budget = people::Budget::AsAllowed { cap: None };
    create(&mut world, Box::new([people_member(b"all", 100), allowed]));
    refusal(
        &world,
        people::Refusal::Authority { lacking: people::Lack::Budget { needs: 101, left: 100 }, proposable: None },
    );
}
#[test]
fn budgets_off_admits_a_named_overdraft_and_as_allowed_resolves_to_zero() {
    use jig_domain_core::settings::Budgets;
    let mut world = batch_world(308);
    let signed = world.sign_in.expect("deployment owner signed in");
    ask_as(
        &mut world,
        signed,
        48,
        people::PartyIntent::one(
            people::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::SetBudgets { budgets: Budgets::Off },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::BudgetsSet { budgets: Budgets::Off }))
    );
    let mut allowed = people_member(b"remaining", 0);
    allowed.budget = people::Budget::AsAllowed { cap: None };
    let (funder, before) = world.domain.core().person_pool(PROJECT, PARTY);
    let named = before.budget + 1;
    create(&mut world, Box::new([people_member(b"overdrawn", named), allowed]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created {
            first: FIRST,
            last: LAST,
            given: Some(people::Given { task: LAST, amount: 0 }),
        }))
    );
    assert_eq!(live_row(&world, FIRST).numbers.budget, named);
    assert_eq!(live_row(&world, LAST).numbers.budget, 0);
    assert_eq!(live_row(&world, FIRST).funder, funder);
    let pool = world.domain.core().tasks.funding(funder).expect("creator's pool");
    assert_eq!(pool.numbers.reserved, before.reserved + named);
    assert!(pool.numbers.reserved > pool.numbers.budget);
}

#[test]
fn a_batch_where_two_tasks_give_as_allowed_is_not_well_formed() {
    let mut world = batch_world(309);
    let mut allowed = people_member(b"remaining", 0);
    allowed.budget = people::Budget::AsAllowed { cap: None };
    create(&mut world, Box::new([allowed.clone(), allowed]));
    refusal(&world, people::Refusal::NotWellFormed { at: SECOND_MEMBER, why: people::Malformed::AsAllowedTwice });
}
#[test]
fn a_partys_batch_with_a_conversation_on_a_procedure_is_not_well_formed() {
    let mut world = batch_world(310);
    let mut procedure = people_member(b"procedure", 10);
    procedure.executor = people::TaskExecutor::Procedure { connector: CONNECTOR, code: PROCEDURE };
    procedure.flags.conversation = true;
    create(&mut world, Box::new([procedure]));
    refusal(&world, people::Refusal::NotWellFormed { at: FIRST_MEMBER, why: people::Malformed::Conversation });
}
#[test]
fn a_partys_procedure_task_is_offered_and_its_parameters_reach_its_connector() {
    let mut world = batch_world(311);
    world.hold_procedures = true;
    let mut procedure = people_member(b"procedure", 10);
    procedure.executor = people::TaskExecutor::Procedure { connector: CONNECTOR, code: PROCEDURE };
    let parameters = Box::new([people::Parameter::Number { name: PARAMETER, value: 19 }]);
    procedure.parameters = parameters;
    create(&mut world, Box::new([procedure]));
    let (_, connector, code, context) = world.procedure_inputs.last().expect("procedure delivered");
    assert_eq!(
        (*connector, *code, context.task),
        (CONNECTOR, u16::try_from(PROCEDURE).expect("procedure fits u16"), FIRST)
    );
    assert_eq!(context.spec.parameters.as_ref(), &[tasks::Parameter::Number { name: PARAMETER, value: 19 }]);
}
#[test]
fn a_member_whose_charter_the_role_lacks_is_refused_naming_it() {
    let mut world =
        jig_core_world::stories::offers::world_with_policy(312, Some(people::Role::Member), |_, _, policy| {
            policy
                .roles
                .iter_mut()
                .find(|role| role.number == MEMBER_ROLE)
                .expect("member")
                .authority
                .delegation
                .kinds = Box::new([jig_domain_authority::Executor::Procedure(PROCEDURE)]);
        });
    create(&mut world, Box::new([people_member(b"agent", 10)]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::TaskKind { executor: Some(people::TaskExecutor::Agent { charter: CHARTER }) },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
}
#[test]
fn a_members_dependency_outside_their_tree_is_unknown() {
    let mut world = batch_world(313);
    other_party(&mut world, people::Role::Member);
    let mut task = people_member(b"dependent", 10);
    task.dependencies = Box::new([people::Dependency::Existing(CHAT)]);
    create(&mut world, Box::new([task]));
    refusal(&world, people::Refusal::Unknown);
}
#[test]
fn a_members_input_outside_their_tree_is_unknown() {
    let mut world = batch_world(314);
    finish(&mut world);
    other_party(&mut world, people::Role::Member);
    let mut task = people_member(b"input", 10);
    task.inputs = Box::new([CHAT]);
    create(&mut world, Box::new([task]));
    refusal(&world, people::Refusal::Unknown);
}
#[test]
fn a_maintainers_dependency_on_any_project_task_is_made() {
    let mut world = world_with(315, Some(people::Role::Maintainer), |limits| {
        limits.engine.tasks.tasks = 8;
        limits.engine.tasks.project_tasks = 8;
    });
    other_party(&mut world, people::Role::Maintainer);
    let mut task = people_member(b"dependent", 0);
    task.dependencies = Box::new([people::Dependency::Existing(CHAT)]);
    create(&mut world, Box::new([task]));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created { first: FIRST, last: FIRST, given: None }))
    );
    assert_eq!(live_row(&world, FIRST).dependencies.as_ref(), &[CHAT]);
    assert_eq!(live_row(&world, FIRST).requester, tasks::Party::Person(OTHER_PARTY));
}
fn create_at(world: &mut World, key: u8, batch: Box<[people::Member]>) {
    ask_as(
        world,
        world.sign_in.expect("party signed in"),
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
}

fn depending(dependencies: &[u64]) -> people::Member {
    let mut member = people_member(b"dependent", 10);
    member.dependencies = dependencies.iter().copied().map(people::Dependency::Existing).collect();
    member
}

fn ended_batch_world(seed: u64) -> World {
    let mut world = batch_world(seed);
    crate::parking::finish_and_close(&mut world, 0, b"", 59);
    create(&mut world, Box::new([people_member(b"prerequisite", 10)]));
    assert_eq!(world.assigned.as_ref().expect("prerequisite assigned").task, FIRST);
    jig_core_world::fixtures::finish_chat(&mut world, 0, b"prerequisite");
    assert!(world.store.rows.contains_key(&task_key(tasks::Key::Ended(FIRST))));
    world
}

fn task_key(key: tasks::Key) -> jig_test_domain::Key {
    jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(key))
}

fn resume_ended_load(world: &mut World) -> u64 {
    let mut pending = world.pending_ended_loads.take().expect("loads paused");
    assert_eq!(pending.len(), 1);
    let load = pending.pop().expect("one load");
    let jig_domain_core::engine::store::Out::Load {
        range: jig_domain_core::engine::store::Range::Record(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))),
        ..
    } = &load
    else {
        panic!("ended row load")
    };
    let task = *task;
    world.store.ask(jig_test_store::StoreOut::Engine(load));
    world.drain();
    task
}

#[test]
fn a_partys_new_task_loads_its_done_dependency_without_waiting_and_restores_it() {
    const SEED: u64 = 345;
    let mut world = ended_batch_world(SEED);
    assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Stub(FIRST))));
    world.pending_ended_loads = Some(Vec::new());
    let answers = world.people_answers.len();
    create_at(&mut world, 201, Box::new([depending(&[FIRST])]));
    assert_eq!(
        world.people_answers.len(),
        answers,
        "no admission before the row returns: {:?}; loads {:?}",
        world.people_answers.last(),
        world.pending_ended_loads
    );
    assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Live(LAST))));
    assert_eq!(resume_ended_load(&mut world), FIRST);
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created { first: LAST, last: LAST, given: None }))
    );
    let row = live_row(&world, LAST);
    assert_eq!(row.dependencies.as_ref(), [FIRST]);
    assert!(row.waiting_on.is_empty());
    assert!(matches!(row.phase, tasks::Phase::Active(_)));
    assert!(world.store.rows.contains_key(&task_key(tasks::Key::Stub(FIRST))));
    let assignment = world.assigned.as_ref().expect("dependent assigned immediately");
    assert_eq!(assignment.task, LAST);
    let text = assignment
        .brief
        .iter()
        .find_map(|section| match section {
            jig_domain_brief::GatherPlaced::Core { kind: jig_domain_brief::Core::Results, text } => Some(text),
            _ => None,
        })
        .expect("dependency results in brief");
    assert!(text.windows(b"prerequisite".len()).any(|part| part == b"prerequisite"));
    world.restart_with(jig_core_world::stories::offers::member_configuration(SEED));
    assert_eq!(live_row(&world, LAST).dependencies.as_ref(), [FIRST]);
    assert!(live_row(&world, LAST).waiting_on.is_empty());
    assert!(world.store.rows.contains_key(&task_key(tasks::Key::Stub(FIRST))));
    world.close();
}

fn end_prerequisite(world: &mut World, how: tasks::Status) {
    match how {
        tasks::Status::Done => jig_core_world::fixtures::finish_chat(world, 0, b"done"),
        tasks::Status::Failed => world.end(
            tasks::End::Finished {
                result: tasks::TaskResult::Failure { reason: b"failed".as_slice().into() },
                cancel_delegates: false,
            },
            0,
        ),
        tasks::Status::Cancelled => {
            let task = world.assigned.as_ref().expect("prerequisite assigned").task;
            ask_as(
                world,
                world.sign_in.expect("party signed in"),
                202,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::Cancel { task, reason: b"withdrawn".as_slice().into(), grace: None },
                ),
            );
            finish(world);
        }
    }
}

#[test]
fn a_partys_new_batch_refuses_a_failed_or_cancelled_dependency_without_making_any_task() {
    for how in [tasks::Status::Failed, tasks::Status::Cancelled] {
        let mut world = batch_world(346);
        finish(&mut world);
        create(&mut world, Box::new([people_member(b"prerequisite", 10)]));
        end_prerequisite(&mut world, how);
        assert!(world.store.rows.contains_key(&task_key(tasks::Key::Ended(FIRST))));
        create_at(&mut world, 203, Box::new([people_member(b"independent", 10), depending(&[FIRST])]));
        refusal(
            &world,
            people::Refusal::Dependency {
                dependency: FIRST,
                how: if how == tasks::Status::Failed {
                    people::DependencyStatus::Failed
                } else {
                    people::DependencyStatus::Cancelled
                },
            },
        );
        assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Live(LAST))));
        world.close();
    }
}

#[test]
fn a_partys_ended_dependency_is_reached_on_its_stored_place_not_its_stub() {
    for role in [people::Role::Member, people::Role::Maintainer] {
        let mut world = world_with(347, Some(role), |limits| {
            limits.engine.tasks.tasks = 8;
            limits.engine.tasks.project_tasks = 8;
        });
        finish(&mut world);
        create(&mut world, Box::new([people_member(b"prerequisite", 10)]));
        finish(&mut world);
        other_party(&mut world, role);
        create_at(&mut world, 204, Box::new([depending(&[FIRST])]));
        if role == people::Role::Member {
            refusal(&world, people::Refusal::Unknown);
        } else {
            assert_eq!(live_row(&world, LAST).dependencies.as_ref(), [FIRST]);
            assert!(live_row(&world, LAST).waiting_on.is_empty());
            // The retained stub is not evidence when the store no longer has the row.
            let ended = world.erase(task_key(tasks::Key::Ended(FIRST))).expect("ended row erased");
            create_at(&mut world, 205, Box::new([depending(&[FIRST])]));
            refusal(&world, people::Refusal::Unknown);
            // End the fixture's store hole before the restart oracle checks
            // result indexes that also name this row.
            world.seed(Box::new([ended]));
        }
        world.close();
    }
}

#[test]
fn a_partys_new_batch_cannot_reach_an_ended_dependency_in_another_project() {
    let (configuration, limits) = jig_core_world::fixtures::two_projects(350);
    let mut world = World::new(Setup { seed: 350, configuration: Some(configuration), limits, ..Setup::default() });
    finish(&mut world);
    let sign_in = world.sign_in.expect("owner signed in");
    ask_as(
        &mut world,
        sign_in,
        210,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(2),
            jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::People(Box::new([depending(&[CHAT])])),
            },
        ),
    );
    refusal(&world, people::Refusal::Unknown);
    world.close();
}

#[test]
fn a_partys_batch_rechecks_dependencies_that_end_while_an_ended_row_loads() {
    for how in [tasks::Status::Done, tasks::Status::Failed] {
        let mut world = ended_batch_world(348);
        create_at(&mut world, 206, Box::new([people_member(b"live prerequisite", 10)]));
        assert_eq!(world.assigned.as_ref().expect("live prerequisite").task, LAST);
        world.pending_ended_loads = Some(Vec::new());
        create_at(&mut world, 207, Box::new([depending(&[FIRST, LAST])]));
        assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Live(4))));
        end_prerequisite(&mut world, how);
        assert_eq!(resume_ended_load(&mut world), FIRST);
        if how == tasks::Status::Failed {
            refusal(&world, people::Refusal::Dependency { dependency: LAST, how: people::DependencyStatus::Failed });
            assert!(!world.store.rows.contains_key(&task_key(tasks::Key::Live(4))));
        } else {
            assert_eq!(
                world.people_answers.last(),
                Some(&people::Reply::Outcome(people::Outcome::Created { first: 4, last: 4, given: None })),
                "the dependency ending done during the read must also be loaded"
            );
            assert_eq!(live_row(&world, 4).dependencies.as_ref(), [FIRST, LAST]);
            assert!(live_row(&world, 4).waiting_on.is_empty());
            assert!(matches!(live_row(&world, 4).phase, tasks::Phase::Active(_)));
        }
        world.close();
    }
}

#[test]
fn a_partys_mixed_batch_waits_only_on_live_and_batch_dependencies() {
    let mut world = ended_batch_world(349);
    create_at(&mut world, 208, Box::new([people_member(b"live prerequisite", 10)]));
    let first = depending(&[FIRST, LAST]);
    let mut second = depending(&[FIRST]);
    second.dependencies = Box::new([people::Dependency::Existing(FIRST), people::Dependency::Batch(0)]);
    create_at(&mut world, 209, Box::new([first, second]));
    assert_eq!(live_row(&world, 4).dependencies.as_ref(), [FIRST, LAST]);
    assert_eq!(live_row(&world, 4).waiting_on.as_ref(), [LAST]);
    assert_eq!(live_row(&world, 5).dependencies.as_ref(), [FIRST, 4]);
    assert_eq!(live_row(&world, 5).waiting_on.as_ref(), [4]);
    finish(&mut world);
    assert!(live_row(&world, 4).waiting_on.is_empty());
    world.close();
}

#[test]
fn a_named_resource_is_narrowed_to_the_new_tasks_number() {
    let mut world = batch_world(316);
    let mut task = people_member(b"named", 10);
    task.named = Box::new([people::Grant {
        connector: CONNECTOR,
        kind: WRITE_KIND,
        pattern: people::Pattern { segments: Box::new([]), last: people::Last::Open(b"new-".as_slice().into()) },
    }]);
    create(&mut world, Box::new([task]));
    assert_eq!(
        live_row(&world, FIRST).authority.grants.as_ref(),
        &[tasks::Grant {
            connector: CONNECTOR,
            kind: WRITE_KIND,
            pattern: tasks::Pattern { segments: Box::new([]), last: tasks::Last::Exact(b"new-2".as_slice().into()) }
        }]
    );
}
#[test]
fn a_partys_ended_input_is_loaded_and_kept_as_a_stub() {
    let mut world = batch_world_with(317, Some(crate::parking::as_report));
    finish(&mut world);
    let mut task = people_member(b"input", 10);
    task.inputs = Box::new([CHAT]);
    world.pending_ended_loads = Some(Vec::new());
    create(&mut world, Box::new([task]));
    assert_eq!(resume_ended_load(&mut world), CHAT);
    assert_eq!(live_row(&world, FIRST).spec.inputs.as_ref(), &[CHAT]);
    let key = jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Stub(CHAT)));
    assert_eq!(
        world.store.rows.get(&key),
        Some(&jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Stub(tasks::Stub {
            task: CHAT,
            phase: tasks::Status::Done,
            result: skein_lib::Token::new(CHAT)
        }))))
    );
}

#[test]
fn a_partys_batch_beyond_their_role_is_refused_naming_who_may_accept() {
    let mut world = batch_world(320);
    create(&mut world, Box::new([people_member(b"beyond role", 150)]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
    assert!(
        !world
            .store
            .rows
            .contains_key(&jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(FIRST))))
    );
}
#[test]
fn a_partys_batch_beyond_the_project_ceiling_says_nobody_could_accept() {
    let mut world =
        jig_core_world::stories::offers::world_with_policy(321, Some(people::Role::Member), |_, _, policy| {
            policy.ceiling.budget.spend = 120;
            for role in &mut policy.roles {
                role.authority.budget.spend = role.authority.budget.spend.min(120);
            }
        });
    create(&mut world, Box::new([people_member(b"beyond project", 150)]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Nobody),
        },
    );
}
#[test]
fn a_partys_batch_no_role_may_accept_says_nobody() {
    let (configuration, limits) = jig_core_world::stories::offers::no_acceptor_fixture(322);
    let mut world = World::new(Setup { seed: 322, configuration: Some(configuration), limits, ..Setup::default() });
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]),
        },
    )));
    create(&mut world, Box::new([people_member(b"nobody accepts", 150)]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Nobody),
        },
    );
}

fn owner(world: &mut World) -> u64 {
    jig_core_world::fixtures::second_party(world, b"second-party", people::Role::Owner)
}
fn withdraw(world: &mut World, sign_in: u64, proposal: u64) {
    ask_as(
        world,
        sign_in,
        WITHDRAW_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Withdraw { proposal },
        ),
    );
}

#[test]
fn a_partys_batch_beyond_their_role_is_proposed_and_accepted() {
    let mut world = batch_world(330);
    let member_sign_in = world.sign_in.expect("member signed in");
    create(&mut world, Box::new([people_member(b"beyond role", 150)]));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
    let owner_sign_in = owner(&mut world);
    let proposal = propose(&mut world, member_sign_in, PROPOSE_REQUEST, Box::new([people_member(b"beyond role", 150)]));
    assert!(
        inbox(&mut world, owner_sign_in, jig_domain_core::reads::Group::Proposals).contains(&proposal_object(proposal))
    );
    decide(&mut world, owner_sign_in, DECIDE_REQUEST, proposal, people::ProposalDecision::Accept);
    let task = live_row(&world, FIRST);
    assert_eq!(
        (task.requester, task.funder, task.numbers.budget),
        (tasks::Party::Person(PARTY), tasks::Funder::Pool { project: PROJECT, person: OTHER_PARTY, period: 1 }, 150)
    );
    assert!(
        inbox(&mut world, member_sign_in, jig_domain_core::reads::Group::Updates).contains(&proposal_object(proposal))
    );
}

#[test]
fn deleting_a_project_cleans_accepted_party_batches_and_amendments() {
    for amendment in [false, true] {
        let mut world = batch_world(330);
        let member = world.sign_in.expect("member signed in");
        let owner = owner(&mut world);
        world.sign_in = Some(member);
        let proposal = if amendment {
            create(&mut world, Box::new([people_member(b"work", 20)]));
            propose_amendment(&mut world, member)
        } else {
            propose(&mut world, member, PROPOSE_REQUEST, Box::new([people_member(b"beyond role", 150)]))
        };
        decide(&mut world, owner, DECIDE_REQUEST, proposal, people::ProposalDecision::Accept);
        let mut configuration = jig_core_world::stories::offers::member_configuration(330);
        configuration.core.grants =
            Box::new([people::ActGrant { connector: CONNECTOR, may: Box::new([people::ActKind::RemoveProject]) }]);
        world.restart_with(configuration);
        world.send(jig_test_domain::Event::Engine(jig_domain_core::Event::Application(
            jig_core_world::fixtures::deployment_event(
                CONNECTOR,
                [71; 16],
                skein_lib::ReplyTo::new(skein_lib::Token::new(71)),
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::RemoveProject { grace: None },
            ),
        )));
        super::deletion::finish(&mut world);
        assert!(!world.store.rows.values().any(|row| matches!(row,
            jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row)))
            if row.project == PROJECT)));
    }
}
#[test]
fn another_partys_proposal_rejected_reaches_that_party() {
    let mut world = batch_world(331);
    let member_sign_in = world.sign_in.expect("member");
    let owner_sign_in = owner(&mut world);
    let proposal = propose(&mut world, member_sign_in, PROPOSE_REQUEST, Box::new([people_member(b"batch", 150)]));
    decide(
        &mut world,
        owner_sign_in,
        DECIDE_REQUEST,
        proposal,
        people::ProposalDecision::Reject { reason: b"later".as_slice().into() },
    );
    assert!(
        inbox(&mut world, member_sign_in, jig_domain_core::reads::Group::Updates).contains(&proposal_object(proposal))
    );
}
#[test]
fn a_party_withdrawing_their_proposal_is_answered_withdrawn() {
    let mut world = batch_world(332);
    let sign_in = world.sign_in.expect("member");
    let proposal = propose(&mut world, sign_in, PROPOSE_REQUEST, Box::new([people_member(b"batch", 150)]));
    withdraw(&mut world, sign_in, proposal);
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::Withdrawn { proposal })));
    assert!(inbox(&mut world, sign_in, jig_domain_core::reads::Group::Updates).contains(&proposal_object(proposal)));
}
#[test]
fn a_proposed_batch_giving_as_allowed_is_not_well_formed() {
    let mut world = batch_world(333);
    let mut batch = people_member(b"batch", 150);
    batch.budget = people::Budget::AsAllowed { cap: None };
    let sign_in = world.sign_in.expect("member");
    ask_as(
        &mut world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"fund it".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new(
                    [batch],
                ))),
            },
        ),
    );
    refusal(&world, people::Refusal::NotWellFormed { at: FIRST_MEMBER, why: people::Malformed::ProposedAsAllowed });
}
#[test]
fn a_proposal_no_role_may_accept_is_refused_at_admission() {
    let (configuration, limits) = jig_core_world::stories::offers::no_acceptor_fixture(334);
    let mut world = World::new(Setup { seed: 334, configuration: Some(configuration), limits, ..Setup::default() });
    let sign_in = world.sign_in.expect("party");
    ask_as(
        &mut world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"fund it".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new(
                    [people_member(b"batch", 150)],
                ))),
            },
        ),
    );
    refusal(
        &world,
        people::Refusal::Authority { lacking: people::Lack::Approver, proposable: Some(people::Accepter::Nobody) },
    );
}
#[test]
fn a_proposal_beyond_the_project_ceiling_is_refused_naming_nobody() {
    let mut world =
        jig_core_world::stories::offers::world_with_policy(335, Some(people::Role::Member), |_, _, policy| {
            policy.ceiling.budget.spend = 120;
            for role in &mut policy.roles {
                role.authority.budget.spend = role.authority.budget.spend.min(120);
            }
        });
    let sign_in = world.sign_in.expect("member");
    ask_as(
        &mut world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"fund it".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new(
                    [people_member(b"batch", 150)],
                ))),
            },
        ),
    );
    refusal(
        &world,
        people::Refusal::Authority { lacking: people::Lack::Shape, proposable: Some(people::Accepter::Nobody) },
    );
}
#[test]
fn a_proposed_batch_is_refused_while_nobody_holds_its_escalations() {
    let (configuration, limits) = no_holder_fixture(336);
    let mut world = World::new(Setup { seed: 336, configuration: Some(configuration), limits, ..Setup::default() });
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]),
        },
    )));
    let sign_in = world.sign_in.expect("member");
    ask_as(
        &mut world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"fund it".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new(
                    [people_member(b"batch", 150)],
                ))),
            },
        ),
    );
    refusal(&world, people::Refusal::NoEscalationHolder);
}
#[test]
fn an_observers_propose_is_refused_by_role() {
    let mut world = world_with(337, Some(people::Role::Observer), |_| {});
    let sign_in = world.sign_in.expect("observer");
    ask_as(
        &mut world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"fund it".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(Box::new(
                    [people_member(b"batch", 150)],
                ))),
            },
        ),
    );
    refusal(&world, people::Refusal::Role { held: Some(people::Role::Observer) });
}
#[test]
fn withdrawing_a_proposal_decided_first_says_by_whom_and_how() {
    let mut world = batch_world(338);
    let member_sign_in = world.sign_in.expect("member");
    let owner_sign_in = owner(&mut world);
    let proposal = propose(&mut world, member_sign_in, PROPOSE_REQUEST, Box::new([people_member(b"batch", 150)]));
    let at = REJECTED_AT;
    world.set_clock(world.clocks().0, at);
    decide(
        &mut world,
        owner_sign_in,
        DECIDE_REQUEST,
        proposal,
        people::ProposalDecision::Reject { reason: b"later".as_slice().into() },
    );
    withdraw(&mut world, member_sign_in, proposal);
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::ProposalDecided {
            proposer: people::Proposer::Party(PARTY),
            proposal,
            by: OTHER_PARTY,
            at,
            choice: people::ProposalChoice::Rejected,
            repeated: true,
        }))
    );
}
struct Withdrawn {
    world: World,
    owner: u64,
    proposal: u64,
    at: skein_lib::Wall,
}
fn withdrawn() -> Withdrawn {
    let mut world = batch_world(339);
    let member_sign_in = world.sign_in.expect("member");
    let owner = owner(&mut world);
    let proposal = propose(&mut world, member_sign_in, PROPOSE_REQUEST, Box::new([people_member(b"batch", 150)]));
    let at = WITHDRAWN_AT;
    world.set_clock(world.clocks().0, at);
    withdraw(&mut world, member_sign_in, proposal);
    Withdrawn { world, owner, proposal, at }
}
fn assert_withdrawn(value: &mut Withdrawn) {
    decide(&mut value.world, value.owner, DECIDE_REQUEST, value.proposal, people::ProposalDecision::Accept);
    assert_eq!(
        value.world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::ProposalDecided {
            proposer: people::Proposer::Party(PARTY),
            proposal: value.proposal,
            by: PARTY,
            at: value.at,
            choice: people::ProposalChoice::Withdrawn,
            repeated: true,
        }))
    );
}
#[test]
fn deciding_a_withdrawn_proposal_answers_it_was_withdrawn() {
    assert_withdrawn(&mut withdrawn());
}
#[test]
fn deciding_a_withdrawn_proposal_after_restart_answers_it_was_withdrawn() {
    let mut value = withdrawn();
    value.world.restart_with(jig_core_world::stories::offers::member_configuration(339));
    assert_withdrawn(&mut value);
}
#[test]
fn a_goal_beyond_the_pool_is_refused_naming_who_may_accept() {
    let mut world = batch_world(340);
    let sign_in = world.sign_in.expect("member");
    ask_as(&mut world, sign_in, GOAL_REQUEST, jig_core_world::stories::offers::goal(150));
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
}

fn widening() -> people::Amendment {
    let mut amendment = jig_test_profile::fixtures::person_unchanged(b"more work");
    amendment.authority = Some(people_member(b"work", 150).authority);
    amendment
}
fn propose_amendment(world: &mut World, sign_in: u64) -> u64 {
    let revision = live_row(world, FIRST).revisions.spec;
    ask_as(
        world,
        sign_in,
        PROPOSE_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Propose {
                reason: b"please widen".as_slice().into(),
                as_holder: false,
                proposed: jig_domain_contract::ops::Proposed::Amend {
                    task: FIRST,
                    revision,
                    amendment: Box::new(widening()),
                },
            },
        ),
    );
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, to: OWNER_ROLE })) =
        world.people_answers.last()
    else {
        panic!("amendment proposed: {:?}", world.people_answers.last())
    };
    *proposal
}
#[test]
fn a_widening_amendment_beyond_the_role_is_refused_naming_who_may_accept() {
    let mut world = batch_world(347);
    create(&mut world, Box::new([people_member(b"work", 20)]));
    let sign_in = world.sign_in.expect("member signed in");
    let revision = live_row(&world, FIRST).revisions.spec;
    ask_as(
        &mut world,
        sign_in,
        AMEND_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Amend {
                task: FIRST,
                revision,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(widening()), release: None },
            },
        ),
    );
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
    assert_eq!(live_row(&world, FIRST).numbers.budget, 20);
    assert_eq!(live_row(&world, FIRST).proposal, None);
}
#[test]
fn a_rejected_amendment_proposal_reaches_the_party_not_the_task() {
    let mut world = batch_world(348);
    create(&mut world, Box::new([people_member(b"work", 20)]));
    let member_sign_in = world.sign_in.expect("member signed in");
    let owner_sign_in = owner(&mut world);
    let proposal = propose_amendment(&mut world, member_sign_in);
    world.set_clock(skein_lib::Time::ZERO, REJECTED_AT);
    decide(
        &mut world,
        owner_sign_in,
        DECIDE_REQUEST,
        proposal,
        people::ProposalDecision::Reject { reason: b"not now".as_slice().into() },
    );
    assert!(
        inbox(&mut world, member_sign_in, jig_domain_core::reads::Group::Updates).contains(&proposal_object(proposal))
    );
    assert_eq!(live_row(&world, FIRST).proposal, None);
    let jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::DecidedProposal(row))) = &world
        .store
        .rows[&jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::DecidedProposal(proposal)))]
    else {
        panic!("decided proposal")
    };
    assert_eq!(row.proposer, PARTY);
    assert_eq!(
        row.state,
        tasks::PersonProposalState::Rejected {
            by: tasks::Party::Person(OTHER_PARTY),
            reason: b"not now".as_slice().into(),
            message: 2,
            at: REJECTED_AT
        }
    );
}

fn pool_reserved(world: &World, person: u64) -> u64 {
    let source = tasks::Funder::Pool { project: PROJECT, person, period: 1 };
    let key = jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(source)));
    let jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(row))) =
        &world.store.rows[&key]
    else {
        panic!("pool ledger")
    };
    row.numbers.reserved
}
#[test]
fn a_partys_widening_amendment_is_proposed_by_the_party_and_accepted() {
    use jig_domain_core::{documents, reads};
    let mut world = batch_world(352);
    create(&mut world, Box::new([people_member(b"work", 20)]));
    let member_sign_in = world.sign_in.expect("member signed in");
    let revision = live_row(&world, FIRST).revisions.spec;
    ask_as(
        &mut world,
        member_sign_in,
        AMEND_REQUEST,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Amend {
                task: FIRST,
                revision,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(widening()), release: None },
            },
        ),
    );
    refusal(
        &world,
        people::Refusal::Authority {
            lacking: people::Lack::Budget { needs: 150, left: 100 },
            proposable: Some(people::Accepter::Role(OWNER_ROLE)),
        },
    );
    let owner_sign_in = owner(&mut world);
    let proposal = propose_amendment(&mut world, member_sign_in);
    world.sign_in = Some(owner_sign_in);
    jig_core_world::reads::ask(
        &mut world,
        9100,
        reads::Read::Proposal { proposer: documents::Proposer::Party(PARTY), proposal },
    );
    let reads::Answer::Document(value) = jig_core_world::reads::latest(&world) else { panic!("proposal document") };
    let documents::Document::Proposal(row) = value.as_ref() else { panic!("party proposal") };
    assert_eq!(row.proposer, documents::Proposer::Party(PARTY));
    assert!(matches!(row.action, documents::ProposalAction::Amend { .. }));
    assert_eq!(pool_reserved(&world, PARTY), 320);
    decide(&mut world, owner_sign_in, DECIDE_REQUEST, proposal, people::ProposalDecision::Accept);
    let task = live_row(&world, FIRST);
    assert_eq!(
        (task.requester, task.funder, task.authority.budget.spend, task.numbers.budget),
        (
            tasks::Party::Person(PARTY),
            tasks::Funder::Pool { project: PROJECT, person: OTHER_PARTY, period: 1 },
            150,
            150
        )
    );
    assert_eq!((pool_reserved(&world, PARTY), pool_reserved(&world, OTHER_PARTY)), (300, 150));
    assert!(inbox(&mut world, member_sign_in, reads::Group::Updates).contains(&proposal_object(proposal)));
}

#[test]
fn a_partys_gathering_is_created_and_concluded_with_cancel_tree_reach() {
    for case in 0..4 {
        let mut world = person_world_with_procedure_role(
            360 + case,
            jig_domain_core::GATHERING,
            if case == 2 { people::Role::Maintainer } else { people::Role::Member },
        );
        let mut member = people_member(b"gather the work", 20);
        member.executor =
            people::TaskExecutor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
        member.flags.ended_by = people::EndedBy::Requester;
        create(&mut world, Box::new([member]));
        assert_eq!(
            world.people_answers.last(),
            Some(&people::Reply::Outcome(people::Outcome::Created { first: FIRST, last: FIRST, given: None }))
        );
        assert!(world.procedure_inputs.is_empty(), "the gathering never asks a connector to step");
        assert_eq!(live_row(&world, FIRST).concluded(), None);
        if case == 1 {
            other_party(&mut world, people::Role::Member);
        }
        if case == 2 {
            other_party(&mut world, people::Role::Maintainer);
        }
        let sign_in = world.sign_in.expect("signed in");
        let target = if case == 3 { CHAT } else { FIRST };
        ask_as(
            &mut world,
            sign_in,
            81,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Conclude { task: target },
            ),
        );
        match case {
            1 => refusal(&world, people::Refusal::Unknown),
            3 => refusal(&world, people::Refusal::NotWellFormed { at: 0, why: people::Malformed::EndedBy }),
            0 | 2 => {
                assert_eq!(
                    world.people_answers.last(),
                    Some(&people::Reply::Outcome(people::Outcome::Concluded { task: FIRST }))
                );
                ask_as(
                    &mut world,
                    sign_in,
                    82,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                        jig_domain_contract::ops::Op::Conclude { task: FIRST },
                    ),
                );
                assert!(matches!(
                    world.people_answers.last(),
                    Some(people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                        at: None,
                        why: people::Why::Refusal(people::Refusal::Ended { .. })
                    })))
                ));
            }
            _ => unreachable!(),
        }
    }
}

pub(super) mod delegation;

pub(crate) mod words;

#[test]
fn a_widening_cannot_take_a_task_name_to_a_proposal() {
    use jig_domain_contract::ops::{Amending, Op, Proposed};
    use jig_domain_core as core;
    use jig_test_domain as root;

    let mut world = batch_world(1125);
    create(&mut world, Box::new([people_member(b"work", 20)]));
    let sign_in = world.sign_in.expect("member signed in");
    let before = live_row(&world, FIRST).clone();
    let revision = before.revisions.spec;
    let mut amendment = widening();
    amendment.name = Some(b"Away mode".as_slice().into());

    for (key, op) in [
        (
            AMEND_REQUEST,
            Op::Amend {
                task: FIRST,
                revision,
                change: Amending::People { amendment: Box::new(amendment.clone()), release: None },
            },
        ),
        (
            PROPOSE_REQUEST,
            Op::Propose {
                proposed: Proposed::Amend { task: FIRST, revision, amendment: Box::new(amendment) },
                reason: b"please widen".as_slice().into(),
                as_holder: false,
            },
        ),
    ] {
        ask_as(&mut world, sign_in, key, crate::operations::task_op(op));
        refusal(&world, people::Refusal::NotOffered);
        assert_eq!(live_row(&world, FIRST), &before);
        assert!(
            !world
                .store
                .rows
                .keys()
                .any(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::PersonProposal(_)))))
        );
    }
}
