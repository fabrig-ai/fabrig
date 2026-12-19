//! Step tests for the ordered reads and their gathered parts.
use super::{Address, Answer, Gathered, List, Part, Read, ReplyTo, SeeNotRead, Step, Token, address, person};
use jig_domain_core::{self as core, documents as d, reads::Why, test_access};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_step_kit::see::question_page;

const EXECUTOR: tasks::Executor = tasks::Executor::Procedure { connector: 0, code: 1 };

fn task_query(order: d::QueryOrder, phase: Option<d::PhaseClass>, parent: Option<u64>, tracked: Option<bool>) -> Read {
    Read::Tasks {
        query: d::TaskQuery {
            parts: List::with_capacity(0),
            project: Some(7),
            requester: None,
            root: None,
            parent,
            label: None,
            phase,
            executor: None,
            tracked,
            work_roots: false,
            order,
        },
        live: None,
        ended: None,
    }
}

fn needs_read() -> Read {
    Read::Inbox {
        group: jig_domain_core::reads::Group::Needs,
        filter: jig_domain_core::reads::Filter { project: Some(7), goal: None },
        from: None,
    }
}

fn application_read(subject: u64) -> Read {
    Read::Application {
        scope: people::ApplicationScope::Project(7),
        connector: 3,
        read: Token::new(subject),
        window: d::Window { rows: 0, after: None },
    }
}

/// Bare jig state for the typed documents given to the read planner.
fn task_engine(tracked: Option<u32>) -> (core::engine::Engine, Env<core::Limits>) {
    let limits = temper_engine_domain_limits::core_limits(&temper_engine_step_kit::start::limits());
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let config = jig_test_profile::start_values::core_config(7, 1);
    let mut rows = jig_test_profile::fixtures::seeded_project_rows(&config);
    rows.extend([
        core::Record::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
                login: b"reader".as_slice().into(),
                name: Box::new([]),
            },
        }),
        core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        }),
    ]);
    let mut engine = jig_test_profile::new_engine(config, &env.limits).expect("test engine");
    temper_engine_step_kit::start::start_engine(&mut engine, &env, rows, true);
    let core = test_access::core_mut(&mut engine);

    let authority = temper_engine_step_kit::assignment::held_assignment().run.authority;
    let mut new = temper_engine_step_kit::assignment::funded_task(1, 1, EXECUTOR, authority);
    new.tracked = tracked;
    new.spec.words = b"live goal".as_slice().into();
    let mut out = Queue::uncapped();
    for event in [
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project: 1, period: 1, budget: 100 },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(3)),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([new]),
        },
    ] {
        tasks::step(&mut core.tasks, &env.with(env.limits.tasks), event, &mut out);
        while out.pop().is_some() {}
    }
    assert_eq!(core.tasks.task(1).expect("live task").tracked, tracked);
    (engine, env)
}

fn task_answer(tracked: bool) -> Answer {
    let (engine, env) = task_engine(tracked.then_some(1));
    let core = test_access::core(&engine);
    let document = d::task_from_row(core, &env.limits, 1, core.tasks.task(1).unwrap(), env.wall).unwrap();
    Answer::Document(Box::new(d::Document::Task(Box::new(document))))
}

fn read_answer(read: &Read, tracked: bool) -> Part {
    if let Read::Task { .. } = read {
        Part::Jig(task_answer(tracked))
    } else if let Read::Inbox { .. } = read {
        Part::Jig(question_page())
    } else if let Read::Question { .. } = read {
        Part::Jig(Answer::None(Why::Unknown))
    } else if let Read::Application { .. } = read {
        Part::Forge(Some(Box::new(temper_engine_domain_forge::Document::Landings(
            temper_engine_domain_forge::LandingsView {
                now: Wall::EPOCH,
                turn_since: None,
                project: 7,
                turn: None,
                landings: Box::new([]),
                refused: Box::new([]),
                refused_more: 0,
            },
        ))))
    } else {
        Part::Jig(Answer::Document(Box::new(d::Document::Chips(List::with_capacity(0)))))
    }
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "one ordinary test table owns each address's read list and pins its keys, order and refusal"
)]
fn person_addresses_choose_each_read_in_order_and_keep_later_refusals() {
    use d::{PhaseClass as P, QueryOrder as O};
    for (line, tracked, reads) in [
        (
            "me",
            false,
            vec![
                Read::Project { project: 7 },
                needs_read(),
                Read::Question { task: 41, message: 9 },
                Read::Question { task: 42, message: 3 },
            ],
        ),
        ("project", false, vec![Read::Project { project: 7 }, task_query(O::Number, Some(P::Held), None, None)]),
        ("goals", false, vec![task_query(O::Priority, None, None, Some(true)), Read::Notes { project: 7, from: None }]),
        (
            "goals ended",
            false,
            vec![task_query(O::Ended, Some(P::Ended), None, Some(true)), Read::Notes { project: 7, from: None }],
        ),
        ("tasks", false, vec![task_query(O::Activity, None, None, None)]),
        ("task 41", false, vec![Read::Task { task: 41 }]),
        (
            "task 41",
            true,
            vec![
                Read::Task { task: 41 },
                Read::ScopedNotes {
                    scope: core::notes::Scope::Goal { project: 7, goal: 41 },
                    description: None,
                    from: None,
                },
            ],
        ),
        (
            "task 41 tree",
            false,
            vec![task_query(O::Number, None, Some(41), None), task_query(O::Number, Some(P::Ended), Some(41), None)],
        ),
        ("task 41 activity", false, vec![Read::Activity { task: 41, before: None }]),
        ("task 41 turn 2.3", false, vec![Read::Turn { task: 41, attempt: 2, turn: 3 }]),
        ("change 41", false, vec![application_read(41)]),
        (
            "changes",
            false,
            vec![
                application_read(temper_engine_domain_forge::changes_subject(7)),
                application_read(temper_engine_domain_forge::landings_subject(7, false)),
            ],
        ),
        (
            "inbox",
            false,
            vec![needs_read(), Read::Question { task: 41, message: 9 }, Read::Question { task: 42, message: 3 }],
        ),
    ] {
        let address = address(line.as_bytes(), 7);
        let mut gathered = Gathered::new(3);
        for (index, read) in reads.iter().enumerate() {
            assert_eq!(person::next(&address, 7, &gathered, None), Step::Read(read.clone()), "{line}, read {index}");
            let answer = read_answer(read, tracked);
            gathered.push(&address, answer);
        }
        assert_eq!(person::next(&address, 7, &gathered, None), Step::Deliver(None), "{line}");
        for (why, expected) in [(Why::Unknown, SeeNotRead::Unknown), (Why::Busy, SeeNotRead::Busy)] {
            let refused = Gathered {
                connector: 3,
                first: Some(Part::Jig(Answer::None(why))),
                second: None,
                words: List::uncapped(),
            };
            assert_eq!(person::next(&address, 7, &refused, None), Step::Deliver(Some(expected)), "{line}");
            if gathered.second.is_some() {
                gathered.second = Some(Part::Jig(Answer::None(why)));
                assert_eq!(person::next(&address, 7, &gathered, None), Step::Deliver(None), "{line}, later {why:?}");
            }
        }
        if line == "task 41 turn 2.3" {
            let sized = Gathered {
                connector: 3,
                first: Some(Part::Jig(Answer::None(Why::TooLarge { bytes: 8192 }))),
                second: None,
                words: List::uncapped(),
            };
            assert_eq!(person::next(&address, 7, &sized, None), Step::Deliver(None), "a turn keeps its size refusal");
        }
        if let Some(Read::Application { .. }) = reads.first() {
            let missing =
                Gathered { connector: 3, first: Some(Part::Forge(None)), second: None, words: List::uncapped() };
            assert_eq!(person::next(&address, 7, &missing, None), Step::Deliver(Some(SeeNotRead::Unknown)), "{line}");
        }
    }
}

#[test]
fn goals_leave_milestones_out_of_live_and_ended_rows() {
    use jig_domain_core::reads::{EndedGroup, TaskPage};
    let (engine, env) = task_engine(None);
    let core = test_access::core(&engine);
    let number = 1_u64;
    let row = core.tasks.task(number).unwrap();
    let mut goal = d::task_line(core, &env.limits, 1, row, None).unwrap();
    goal.tracked = Some(1);
    let mut milestone = goal.clone();
    milestone.chip.number = number.checked_add(1).unwrap();
    milestone.chip.details.executor = tasks::Executor::Procedure { connector: u16::MAX, code: 2 };
    for address in [Address::Goals { ended: false }, Address::Goals { ended: true }, Address::Tasks] {
        let mut gathered = Gathered::new(3);
        let rows = List::from_boxed(Box::new([milestone.clone(), goal.clone()]));
        gathered.push(
            &address,
            Part::Jig(Answer::Tasks(Box::new(TaskPage {
                ended_mark: 0,
                live: rows.clone(),
                live_next: None,
                ended: EndedGroup::Rows { rows, next: None, cut: false },
            }))),
        );
        let Some(Part::Jig(Answer::Tasks(page))) = gathered.first else { panic!("task page") };
        let expected = if address == Address::Tasks { 2 } else { 1 };
        assert_eq!(page.live.len(), expected);
        let EndedGroup::Rows { rows, .. } = page.ended else { panic!("ended rows") };
        assert_eq!(rows.len(), expected);
        if expected == 1 {
            assert_eq!(page.live.get(0), Some(&goal));
            assert_eq!(rows.get(0), Some(&goal));
        }
    }
}

fn page_forge() -> temper_engine_domain_forge::Domain {
    temper_engine_domain_forge::Domain::new(
        &temper_engine_step_kit::start::limits().forge,
        7,
        temper_engine_domain_forge::Config {
            namespace: b"see-pages".as_slice().into(),
            writers: Box::new([]),
            push: None,
        },
        &[],
        &temper_limits_fixtures::start_forge::configured_forges(),
        false,
    )
    .unwrap()
}

#[test]
fn a_tasks_page_must_name_this_address_and_its_exact_query() {
    use super::{Access, Flight, FlightRender, SeeAnswer, Start, start};
    use jig_domain_core::reads::{Cursor, Filter, Group, Scope, Standing};
    use jig_domain_tasks::Party;
    use temper_engine_domain_boundary::{SeeGroup, SeePage};
    let forge = page_forge();
    let Read::Tasks { query, .. } = task_query(d::QueryOrder::Activity, None, None, None) else {
        panic!("a task query")
    };
    let current = Cursor::Live {
        scope: Scope::Tasks { query: query.clone() },
        after: d::Cursor::Number { number: 41 },
        store_after: None,
    };
    let inbox = Scope::Inbox { group: Group::Needs, filter: Filter { project: Some(7), goal: None } };
    for (line, group, cursor, valid) in [
        (b"tasks".as_slice(), SeeGroup::Live, current.clone(), true),
        (b"settings", SeeGroup::Live, current.clone(), false),
        (b"tasks", SeeGroup::Ended, current, false),
        (b"tasks", SeeGroup::Live, Cursor::Store { scope: inbox, after: None }, false),
        (
            b"tasks",
            SeeGroup::Live,
            Cursor::Live {
                scope: Scope::Tasks { query: d::TaskQuery { project: Some(8), ..query.clone() } },
                after: d::Cursor::Number { number: 41 },
                store_after: None,
            },
            false,
        ),
        (
            b"tasks",
            SeeGroup::Live,
            Cursor::Live {
                scope: Scope::Tasks { query: d::TaskQuery { tracked: Some(true), ..query.clone() } },
                after: d::Cursor::Number { number: 41 },
                store_after: None,
            },
            false,
        ),
    ] {
        let mut flight = Flight::new(
            temper_engine_domain_store::CallKey { task: 30, attempt: 1, completion: 2, position: 0 },
            b"page".as_slice().into(),
            b"see".as_slice().into(),
            FlightRender::Plain,
        );
        flight.project = Some(7);
        flight.requester = Some(Party::Person(1));
        flight.see_access = Access::ProjectTasks;
        let page = SeePage { group, cursor: cursor.clone() };
        let start = start(&forge, 3, &mut flight, line.into(), 0, Some(page));
        if valid {
            let Start::Core { standing, read } = start else { panic!("expected a requester read: {start:?}") };
            assert_eq!(standing, Standing::Requester);
            assert_eq!(read, Read::Tasks { query: query.clone(), live: Some(cursor), ended: None });
        } else {
            let Start::Answer { answer, .. } = start else { panic!("refuse before a read: {start:?}") };
            assert_eq!(answer, SeeAnswer::Unknown);
        }
    }
}

#[test]
fn a_tree_page_reads_its_group_first_and_the_other_group_afresh() {
    use super::{Flight, FlightRender, PersonStep, SeeAnswer, Start, person_answer, person_named, start};
    use jig_domain_core::reads::{Cursor, EndedGroup, Position, Scope, Standing, TaskPage};
    use jig_domain_tasks::{Key, Party};
    use temper_engine_domain_boundary::{HostDelivery, SeeGroup, SeePage};
    use temper_engine_domain_see::SeeRead;
    let forge = page_forge();
    let live_first = task_query(d::QueryOrder::Number, None, Some(5), None);
    let ended_first = task_query(d::QueryOrder::Number, Some(d::PhaseClass::Ended), Some(5), None);
    let task_page = |mark| {
        Answer::Tasks(Box::new(TaskPage {
            ended_mark: mark,
            live: List::uncapped(),
            live_next: None,
            ended: EndedGroup::None,
        }))
    };
    for (group, selected, fresh) in
        [(SeeGroup::Live, &live_first, &ended_first), (SeeGroup::Ended, &ended_first, &live_first)]
    {
        let Read::Tasks { query, .. } = selected else { panic!("a tree query") };
        let scope = Scope::Tasks { query: query.clone() };
        let (cursor, live, ended) = if group == SeeGroup::Live {
            let cursor = Cursor::Live { scope, after: d::Cursor::Number { number: 12 }, store_after: None };
            (cursor.clone(), Some(cursor), None)
        } else {
            let cursor = Cursor::Store { scope, after: Some(Position::Owner(core::Key::Tasks(Key::Summary(22)))) };
            (cursor.clone(), None, Some(cursor))
        };
        let key = temper_engine_domain_store::CallKey { task: 30, attempt: 1, completion: 2, position: 0 };
        let mut flight = Flight::new(key, b"page".as_slice().into(), b"see".as_slice().into(), FlightRender::Plain);
        flight.project = Some(7);
        flight.requester = Some(Party::Person(1));
        let page = SeePage { group, cursor };
        let next = start(&forge, 3, &mut flight, b"task 5 tree".as_slice().into(), 0, Some(page.clone()));
        let Start::Core { standing, read } = next else { panic!("expected a requester read: {next:?}") };
        assert_eq!(standing, Standing::Requester);
        assert_eq!(read, Read::Tasks { query: query.clone(), live, ended });
        let reply = || ReplyTo::new(Token::new(1));
        let (first_mark, second_mark) = if group == SeeGroup::Live { (1, 2) } else { (2, 1) };
        let next = person_answer(&mut flight, reply(), Part::Jig(task_page(first_mark)));
        let PersonStep::Read { key: actual, read } = next else { panic!("expected the other group: {next:?}") };
        assert_eq!(actual, key);
        assert_eq!(&read, fresh);
        let next = person_answer(&mut flight, reply(), Part::Jig(task_page(second_mark)));
        let PersonStep::Names { party: 1, project: 7 } = next else { panic!("expected a names read: {next:?}") };
        let delivery = person_named(&forge, 3, &mut flight, reply(), Answer::None(Why::Unknown), None);
        let HostDelivery::See { answer, page: actual, .. } = *delivery else { panic!("expected a see answer") };
        assert_eq!(actual, Some(page));
        let SeeAnswer::Person(value) = *answer else { panic!("expected a person answer") };
        assert_eq!(value.read, SeeRead::Tree { number: 5, live: task_page(1), ended: task_page(2) });
    }
}

/// A forge that holds one repository of project 1 on `forge.example:3847`, and the user `writer` as temper's own.
fn inventory_forge(writer: u64) -> (temper_engine_domain_forge::Domain, Env<temper_engine_domain_forge::Limits>) {
    use temper_engine_domain_forge as forge;
    let limits = temper_engine_step_kit::start::limits().forge;
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let config = forge::Config {
        namespace: b"inventory".as_slice().into(),
        writers: Box::new([skein_forge_client::Writer { forge: 1, author: writer }]),
        push: None,
    };
    let forges = temper_limits_fixtures::start_forge::configured_forges();
    let mut domain = forge::Domain::new(&env.limits, 7, config, &[], &forges, false).unwrap();
    domain.restore_begin(env.wall);
    let repository = forge::Repository {
        project: 1,
        host: b"forge.example:3847".as_slice().into(),
        ..temper_engine_step_kit::project_charters::owned_repository(1)
    };
    let record = forge::Stored::Repository(repository);
    forge::step(&mut domain, &env, forge::Event::Restore { record }, &mut Queue::uncapped());
    (domain, env)
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test compares the rows it collects and matches the answer it reads"
)]
fn an_inventory_lists_the_people_of_its_project_and_not_its_services() {
    use crate::calls::{Flight, FlightRender};
    use jig_domain_core_vocabulary::engine::host::{SettingsFacts, SettingsInventory, SettingsMember};
    use temper_engine_domain_forge::user_key;
    let member = |person, role, kind, login: &[u8], key| SettingsMember {
        person,
        role,
        kind,
        identity: people::Identity { key, login: login.into(), name: b"A display name".as_slice().into() },
    };
    let facts = || {
        let unknown = people::IdentityKey { provider: 1, subject: Box::new([3]) };
        SettingsFacts::Inventory(SettingsInventory {
            project: 1,
            members: Box::new([
                member(1, people::Role::Owner, people::Kind::Person, b"owner", user_key(1, 7)),
                member(2, people::Role::Member, people::Kind::Service, b"deployment-service", user_key(1, 9)),
                member(4, people::Role::Member, people::Kind::Person, b"member", user_key(1, 8)),
                member(5, people::Role::Member, people::Kind::Person, b"", user_key(1, 1)),
                member(6, people::Role::Maintainer, people::Kind::Person, b"", unknown),
            ]),
            payer: None,
            models: Box::new([]),
        })
    };
    let (forge, _env) = inventory_forge(1);
    // Whoever the chat's task was requested by is told so of their own row, and of no other.
    for requester in [1, 4] {
        let key = temper_engine_domain_store::CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
        let render = FlightRender::Settings { see: None, from: 0, requested: None, asked: None };
        let mut flight = Flight::new(key, b"call".as_slice().into(), b"settings".as_slice().into(), render);
        flight.requester = Some(jig_domain_contract::ops::Party::Person(requester));
        let delivery = crate::host_reads::settings(
            &forge,
            &flight,
            ReplyTo::new(Token::new(5)),
            Box::new(core::SettingsAnswer::Unknown),
            Some(Box::new(facts())),
        );
        let temper_engine_domain_boundary::HostDelivery::Settings { people: told, .. } = delivery else {
            panic!("an inventory's delivery")
        };
        let rows: Vec<_> = told.iter().map(|person| (person.person, person.you, person.login.to_vec())).collect();
        assert_eq!(
            rows,
            [
                (1, requester == 1, b"owner".to_vec()),
                (4, requester == 4, b"member".to_vec()),
                (5, false, b"".to_vec()),
                (6, false, b"".to_vec()),
            ],
            "the service is not a person of the project; {requester} asks"
        );
        // Each is known on the repository's forge as the forge knows them: its own writer is flagged.
        let forges: Vec<_> = told
            .iter()
            .map(|person| person.forges.iter().map(|forge| (forge.user, forge.writer)).collect::<Vec<_>>())
            .collect();
        assert_eq!(
            forges,
            [vec![(Some(7), false)], vec![(Some(8), false)], vec![(Some(1), true)], vec![(None, false)]]
        );
    }
}

#[test]
fn companion_settings_read_by_number_up_to_the_numbers_bound_and_no_further() {
    use crate::calls::{Flight, FlightRender};
    use jig_domain_core::SettingsAnswer;
    use jig_domain_core::settings::Setting;
    use jig_domain_core_vocabulary::engine::host::SettingsFacts;
    let newest = 2;
    let bound = jig_domain_core_vocabulary::people::NUMBERS;
    let (forge, _env) = inventory_forge(1);
    // Charter words (kind 9) and a template's goal (kind 11), asked at a number and a revision; a number the
    // deployment may have is read, kept or not, and no other.
    for kind in [9, 11] {
        for (number, revision, read) in [
            (1, 0, true),
            (bound / 2 + 1, 0, true),
            (bound, 0, true),
            (bound + 1, 0, false),
            (0, 0, false),
            (1, newest, true),
            (1, 1, false),
        ] {
            let setting = Setting::Application { kind, scope: 0, number };
            let key = temper_engine_domain_store::CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
            let render =
                FlightRender::Settings { see: None, from: 0, requested: None, asked: Some((setting, revision)) };
            let flight = Flight::new(key, b"call".as_slice().into(), b"settings".as_slice().into(), render);
            let delivery = crate::host_reads::settings(
                &forge,
                &flight,
                ReplyTo::new(Token::new(5)),
                Box::new(SettingsAnswer::Unknown),
                Some(Box::new(SettingsFacts::Setting { project: 1, head: newest, scope_exists: false })),
            );
            let temper_engine_domain_boundary::HostDelivery::Settings { answer, .. } = delivery else {
                panic!("a settings read's delivery")
            };
            let found = if let SettingsAnswer::Setting(document) = &*answer {
                document.setting == setting && document.revision == newest
            } else {
                false
            };
            assert_eq!(found, read, "kind {kind} number {number} at revision {revision}: {answer:?}");
        }
    }
}

#[test]
fn a_kept_companion_setting_is_read_as_kept_and_another_is_read_as_none_kept() {
    use crate::calls::{Flight, FlightRender};
    use jig_domain_core::SettingsAnswer;
    use jig_domain_core::settings::Setting;
    use jig_domain_core_vocabulary::engine::host::SettingsFacts;
    use temper_engine_domain_forge::settings::{Asked, Edit, SizedValue, TemplateGoal, Value};
    let (mut forge, env) = inventory_forge(1);
    let goal = SizedValue { value: Value::Goal(TemplateGoal { design: true, close_out: true }), size: 2 };
    let words = SizedValue { value: Value::CharterWords(b"Reviews each change".as_slice().into()), size: 19 };
    let kept = |kind, number, value: &SizedValue| Asked { kind, scope: 0, number, edit: Edit::Set(value.clone()) };
    forge.keep_settings(&env, 2, None, &[kept(11, 4, &goal), kept(9, 4, &words)], &mut Queue::uncapped());
    let read = |kind, number| {
        let setting = Setting::Application { kind, scope: 0, number };
        let key = temper_engine_domain_store::CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
        let render = FlightRender::Settings { see: None, from: 0, requested: None, asked: Some((setting, 0)) };
        let flight = Flight::new(key, b"call".as_slice().into(), b"settings".as_slice().into(), render);
        let facts = SettingsFacts::Setting { project: 1, head: 2, scope_exists: false };
        let delivery = crate::host_reads::settings(
            &forge,
            &flight,
            ReplyTo::new(Token::new(5)),
            Box::new(SettingsAnswer::Unknown),
            Some(Box::new(facts)),
        );
        let temper_engine_domain_boundary::HostDelivery::Settings { application, .. } = delivery else {
            panic!("a settings read's delivery")
        };
        application
    };
    assert_eq!(read(11, 4), Some(goal));
    assert_eq!(read(9, 4), Some(words));
    assert_eq!(read(11, 5), None, "another number keeps none");
    assert_eq!(read(9, 5), None);
}

#[expect(clippy::disallowed_methods, reason = "the fixture boxes an optional address in one closure")]
/// A settings read's delivery, from a flight asking `asked` (and `see` the address, when it is a `see`).
fn settings_delivery(
    forge: &temper_engine_domain_forge::Domain,
    see: Option<&[u8]>,
    asked: (jig_domain_core::settings::Setting, u32),
    answer: jig_domain_core::SettingsAnswer,
    facts: jig_domain_core_vocabulary::engine::host::SettingsFacts,
) -> temper_engine_domain_boundary::HostDelivery {
    use crate::calls::{Flight, FlightRender, SeeFlight, SeeReading};
    let key = temper_engine_domain_store::CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
    let see = see.map(|line| Box::new(SeeFlight { line: line.into(), page: None, reading: SeeReading::Settings }));
    let render = FlightRender::Settings { see, from: 0, requested: None, asked: Some(asked) };
    let flight = Flight::new(key, b"call".as_slice().into(), b"settings".as_slice().into(), render);
    crate::host_reads::settings(forge, &flight, ReplyTo::new(Token::new(5)), Box::new(answer), Some(Box::new(facts)))
}

#[test]
fn a_forge_value_joins_the_core_document_only_at_the_newest_revision() {
    use jig_domain_core::SettingsAnswer;
    use jig_domain_core::reads::SettingDocument;
    use jig_domain_core::settings::Setting;
    use jig_domain_core_vocabulary::engine::host::SettingsFacts;
    use temper_engine_domain_forge::settings::{Asked, Edit, SizedValue, Value};
    const NEWEST: u32 = 2;
    let (mut forge, env) = inventory_forge(1);
    let rule = SizedValue { size: 0, value: Value::Charter(7) };
    let setting = Setting::Application { kind: 3, scope: 0, number: 1 };
    forge.keep_settings(
        &env,
        u64::from(NEWEST),
        None,
        &[Asked { kind: 3, scope: 0, number: 1, edit: Edit::Set(rule.clone()) }],
        &mut Queue::uncapped(),
    );
    // The core answers the document of the revision asked; a revision it holds but the newest has no forge value.
    for (revision, expected) in [(NEWEST, Some(rule)), (1, None)] {
        let document = SettingDocument {
            project: None,
            overlay: None,
            setting,
            revision,
            value: None,
            application: None,
            proposed: None,
        };
        let delivery = settings_delivery(
            &forge,
            None,
            (setting, revision),
            SettingsAnswer::Setting(document),
            SettingsFacts::Setting { project: 1, head: NEWEST, scope_exists: false },
        );
        let temper_engine_domain_boundary::HostDelivery::Settings { application, .. } = delivery else {
            panic!("a settings read's delivery")
        };
        assert_eq!(application, expected, "revision {revision}");
    }
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "the read answers its rule, or no setting, or the test fails")]
fn a_project_landing_rule_read_answers_the_home_files_rule_at_the_files_commit() {
    use jig_domain_core::SettingsAnswer;
    use jig_domain_core::settings::Setting;
    use jig_domain_core_vocabulary::engine::host::SettingsFacts;
    use temper_engine_domain_boundary::HostDelivery;
    use temper_engine_domain_forge as forge;
    use temper_engine_forge_world::{REPO, World};
    const PROJECT: u32 = 5;
    const FILE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\nenforce = true\nci = true\nup_to_date = false\n";
    let mut world = World::new(21);
    world.adopt();
    world.store_before_restart(forge::Stored::DotTemperRevision(forge::DotTemperRevision {
        project: PROJECT,
        number: 1,
        home: REPO,
        commit: Some([1; 32]),
        method: true,
        delivery_hook: false,
        files: Box::new([forge::DotTemperFile { path: b".temper/landing.toml".as_slice().into(), bytes: FILE.into() }]),
        roles: Box::default(),
        observed: 1,
        refused: None,
    }));
    world.restart();
    let line = b"settings landing-rule 1 project".as_slice();
    // The file's one rule is rule 1; a number past the file's list is no setting. The file replaces the stock.
    for (number, found) in [(1, true), (2, false)] {
        let asked = (Setting::Application { kind: 2, scope: PROJECT, number }, 0);
        let facts = SettingsFacts::Setting { project: PROJECT, head: 1, scope_exists: true };
        let delivery = settings_delivery(world.domain(), Some(line), asked, SettingsAnswer::Unknown, facts);
        let HostDelivery::See { answer, .. } = delivery else { panic!("a see delivery") };
        match *answer {
            temper_engine_domain_see::SeeAnswer::LandingRule { rule, commit } => {
                assert!(found, "rule {number}");
                assert_eq!(commit, [1; 32]);
                assert_eq!(rule.scope, PROJECT);
                assert_eq!(rule.number, 1);
                let forge::GateLast::Open(prefix) = &rule.rule.pattern.last else { panic!("an open pattern") };
                assert!(prefix.is_empty());
                assert_eq!(rule.rule.pattern.segments.as_ref(), &[Box::from(b"branch".as_slice())]);
            }
            temper_engine_domain_see::SeeAnswer::NotRead(SeeNotRead::NoSetting) => assert!(!found, "rule {number}"),
            other => panic!("rule {number}: {other:?}"),
        }
    }
}
