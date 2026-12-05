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
            assert_eq!(person::next(&address, 7, &gathered), Step::Read(read.clone()), "{line}, read {index}");
            let answer = read_answer(read, tracked);
            gathered.push(&address, answer);
        }
        assert_eq!(person::next(&address, 7, &gathered), Step::Deliver(None), "{line}");
        for (why, expected) in [(Why::Unknown, SeeNotRead::Unknown), (Why::Busy, SeeNotRead::Busy)] {
            let refused = Gathered {
                connector: 3,
                first: Some(Part::Jig(Answer::None(why))),
                second: None,
                words: List::uncapped(),
            };
            assert_eq!(person::next(&address, 7, &refused), Step::Deliver(Some(expected)), "{line}");
            if gathered.second.is_some() {
                gathered.second = Some(Part::Jig(Answer::None(why)));
                assert_eq!(person::next(&address, 7, &gathered), Step::Deliver(None), "{line}, later {why:?}");
            }
        }
        if line == "task 41 turn 2.3" {
            let sized = Gathered {
                connector: 3,
                first: Some(Part::Jig(Answer::None(Why::TooLarge { bytes: 8192 }))),
                second: None,
                words: List::uncapped(),
            };
            assert_eq!(person::next(&address, 7, &sized), Step::Deliver(None), "a turn keeps its size refusal");
        }
        if let Some(Read::Application { .. }) = reads.first() {
            let missing =
                Gathered { connector: 3, first: Some(Part::Forge(None)), second: None, words: List::uncapped() };
            assert_eq!(person::next(&address, 7, &missing), Step::Deliver(Some(SeeNotRead::Unknown)), "{line}");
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
