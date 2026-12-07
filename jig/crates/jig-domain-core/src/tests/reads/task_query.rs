//! A task query's live group, its keys, order, window and marks.
use crate::tests::*;
use fixtures::{make_batch, query_fixture, restore};
use jig_domain_contract as contract;

mod work;

const REQUESTER: u64 = 1;
const OTHER_REQUESTER: u64 = 2;
const FIRST: u64 = 1;
const SECOND: u64 = 2;
const THIRD: u64 = 3;
const SIGN_IN: u64 = 10;
const WATCHER: u64 = 30;
const REPLY: u64 = 60;
const CHILD: u64 = 4;
const QUESTION: u64 = 1;
const FIRST_GENERATED: u64 = 100;
fn all() -> TaskQuery {
    TaskQuery {
        parts: List::with_capacity(0),
        project: Some(1),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: QueryOrder::Number,
    }
}
fn queries() -> [TaskQuery; 4] {
    [
        all(),
        TaskQuery { requester: Some(tasks::Party::Person(REQUESTER)), ..all() },
        TaskQuery { phase: Some(PhaseClass::Working), ..all() },
        TaskQuery { order: QueryOrder::Activity, ..all() },
    ]
}

#[test]
fn a_query_by_requester_party_selects_only_their_tasks() {
    let (core, limits) = query_fixture();
    let query = TaskQuery { requester: Some(tasks::Party::Person(REQUESTER)), ..all() };
    let value = lines(&core, &limits, REQUESTER, &query, &Window { rows: 4, after: None }).unwrap();
    assert_eq!(value.lines.len(), 2);
    assert_eq!(value.lines.get(0).unwrap().chip.number, FIRST);
    assert_eq!(value.lines.get(1).unwrap().chip.number, SECOND);
    assert_eq!(value.next, None);
}

#[test]
fn a_query_naming_no_project_admits_only_the_requester_themself() {
    let (core, limits) = query_fixture();
    for (requester, expected) in [
        (None, Ok(())),
        (Some(tasks::Party::Person(OTHER_REQUESTER)), Err(Missing::NotAllowed)),
        (Some(tasks::Party::Deployment { project: 1 }), Err(Missing::Unknown)),
    ] {
        let query = TaskQuery { project: None, requester, ..all() };
        let answer = match lines(&core, &limits, REQUESTER, &query, &window()) {
            Ok(_) => Ok(()),
            Err(why) => Err(why),
        };
        assert_eq!(answer, expected, "{requester:?}");
    }
    let mine = TaskQuery { project: None, requester: Some(tasks::Party::Person(REQUESTER)), ..all() };
    assert_eq!(lines(&core, &limits, REQUESTER, &mine, &window()).unwrap().lines.get(0).unwrap().chip.number, FIRST);
}

#[test]
fn a_window_resumes_after_its_cursors_task() {
    let (core, limits) = query_fixture();
    let first = lines(&core, &limits, REQUESTER, &all(), &window()).unwrap();
    assert_eq!(first.lines.get(0).unwrap().chip.number, FIRST);
    assert_eq!(first.next, Some(Cursor::Number { number: FIRST }));
    let next = lines(&core, &limits, REQUESTER, &all(), &Window { rows: 4, after: first.next }).unwrap();
    assert_eq!(next.lines.len(), 2);
    assert_eq!(next.lines.get(0).unwrap().chip.number, SECOND);
    assert_eq!(next.lines.get(1).unwrap().chip.number, THIRD);
    assert_eq!(next.next, None);
}

fn fixture_rows(core: &Core) -> [tasks::TaskRecord; 3] {
    [FIRST, SECOND, THIRD].map(|task| core.tasks.task(task).expect("query fixture task").clone())
}

fn with_newest_first() -> (Core, Limits) {
    const NEWEST: Wall = Wall::from_nanos(50); // After the fixture's batches at 10 and 20.
    let (mut core, limits) = query_fixture();
    let [mut first, second, third] = fixture_rows(&core);
    first.last_activity = NEWEST;
    restore(&mut core, &limits, Box::new([first, second, third]));
    (core, limits)
}

#[test]
fn the_tail_hashes_only_matching_live_rows_in_order() {
    // In activity order, the other requester's working third row comes before the waiting second.
    const THIRD_AND_SECOND: &[u8] = b"\x03\0\0\0\0\0\0\0\0\x02\0\0\0\0\0\0\0\x01";
    const SECOND_ONLY: &[u8] = b"\x02\0\0\0\0\0\0\0\x01";
    let (core, limits) = with_newest_first();
    for (requester, tail) in [(None, THIRD_AND_SECOND), (Some(tasks::Party::Person(REQUESTER)), SECOND_ONLY)] {
        let query = TaskQuery { requester, order: QueryOrder::Activity, ..all() };
        let value = lines(&core, &limits, REQUESTER, &query, &window()).unwrap();
        assert_eq!(value.live_tail, Some(skein_lib::sha256::digest(tail)), "{requester:?}");
    }
}

#[test]
fn only_cut_project_queries_have_a_live_tail() {
    const FIXTURE_ROWS: u32 = 3;
    let (core, limits) = query_fixture();
    for (project, window, more) in
        [(Some(1), Window { rows: FIXTURE_ROWS, after: None }, false), (None, window(), true)]
    {
        let query = TaskQuery { project, ..all() };
        let value = lines(&core, &limits, REQUESTER, &query, &window).unwrap();
        assert_eq!((value.next.is_some(), value.live_tail), (more, None), "{project:?}");
    }
}

#[test]
fn an_omitted_phase_change_needs_no_task_line() {
    let (mut core, limits) = query_fixture();
    let query = all();
    let [first, mut second, third] = fixture_rows(&core);
    // Making this row's line would need a conversation position the fixture hasn't registered.
    second.flags.conversation = true;
    restore(&mut core, &limits, Box::new([first.clone(), second.clone(), third.clone()]));
    let before = lines(&core, &limits, REQUESTER, &query, &window()).unwrap();
    second.phase = tasks::Phase::Held { was: tasks::Was::Waiting, why: tasks::Hold::Budget, source: None };
    restore(&mut core, &limits, Box::new([first, second, third]));
    let after = lines(&core, &limits, REQUESTER, &query, &window()).unwrap();
    assert_ne!(before.live_tail.expect("first cut"), after.live_tail.expect("changed cut"));
}

#[test]
fn last_activity_order_puts_the_latest_first() {
    let (core, limits) = with_newest_first();
    let query = TaskQuery { order: QueryOrder::Activity, ..all() };
    let value = lines(&core, &limits, REQUESTER, &query, &Window { rows: 4, after: None }).unwrap();
    assert_eq!(value.lines.get(0).unwrap().chip.number, FIRST);
    assert_eq!(value.lines.get(1).unwrap().chip.number, THIRD);
    assert_eq!(value.lines.get(2).unwrap().chip.number, SECOND);
}

#[test]
fn priority_order_puts_tracked_tasks_first_by_priority() {
    let (mut core, limits) = query_fixture();
    let mut first = core.tasks.task(FIRST).unwrap().clone();
    first.tracked = Some(8);
    let second = core.tasks.task(SECOND).unwrap().clone();
    let mut third = core.tasks.task(THIRD).unwrap().clone();
    third.tracked = Some(2);
    restore(&mut core, &limits, Box::new([first, second, third]));
    let query = TaskQuery { order: QueryOrder::Priority, ..all() };
    let value = lines(&core, &limits, REQUESTER, &query, &Window { rows: 4, after: None }).unwrap();
    assert_eq!(value.lines.get(0).unwrap().chip.number, THIRD);
    assert_eq!(value.lines.get(1).unwrap().chip.number, FIRST);
    assert_eq!(value.lines.get(2).unwrap().chip.number, SECOND);
}

#[test]
fn a_task_in_another_project_does_not_mark_the_query() {
    let (mut core, limits) = query_fixture();
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: Token::new(WATCHER),
            sign_in: SIGN_IN,
            subject: Watched::Query { query: all() },
            window: window(),
        }),
    );
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(WATCHER) }),
    );
    let mut unrelated = core.tasks.task(THIRD).unwrap().clone();
    unrelated.project = 2;
    let first = core.tasks.task(FIRST).unwrap().clone();
    let second = core.tasks.task(SECOND).unwrap().clone();
    restore(&mut core, &limits, Box::new([first, second, unrelated]));
    core.touch_task_number(&limits, THIRD);
    assert!(core.watches.subject_marks().is_empty());
}

#[test]
fn a_delegates_question_marks_a_query_listing_its_parent() {
    let (mut core, limits) = query_fixture();
    let child = new_row(&core, CHILD, tasks::Funder::Task(FIRST), None);
    make_batch(&mut core, &limits, tasks::Party::Task(FIRST), Box::new([child]));
    finish_watch_outputs(&mut core, &limits);
    let query = TaskQuery { tracked: Some(true), ..all() };
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: Token::new(WATCHER),
            sign_in: SIGN_IN,
            subject: Watched::Query { query },
            window: window(),
        }),
    );
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Delivered { watcher: Token::new(WATCHER) }),
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(Token::new(REPLY)),
            project: 1,
            operation: tasks::Message {
                task: CHILD,
                word: tasks::Word {
                    forced: false,
                    number: QUESTION,
                    from: tasks::Party::Task(FIRST),
                    kind: tasks::MessageKind::Question,
                    words: Box::from(&b"what next?"[..]),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        },
    );
    core.touch_task_number(&limits, CHILD);
    let binding = core.flights.named_watch(Token::new(WATCHER)).unwrap();
    assert!(core.watches.subject_marks().contains(&binding.subject));
}

fn generated_event(core: &Core, draw: u64, iteration: u64) -> CoreEvent {
    let task = match core.tasks.view_tasks().as_ref().first() {
        Some(row) => row.number,
        None => FIRST,
    };
    let reply_to = ReplyTo::new(Token::new(REPLY));
    match draw {
        0 => CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: reply_to, sign_in: SIGN_IN, key: [u8::try_from(iteration).unwrap(); 16] },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                ops::Op::Create { batch: ops::Batch::People(Box::new([fixtures::member(b"new task", 100)])) },
            )),
            carrying: None,
            models: Box::new([]),
        },
        1 => CoreEvent::Tasks(tasks::Event::Amend {
            reads_project: false,
            operation: tasks::Amend {
                funder: None,
                task,
                message: FIRST_GENERATED.checked_add(iteration).unwrap(),
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None,
                    spec: Some(tasks::Spec {
                        job: None,
                        asks: false,
                        words: Box::from(&b"changed task"[..]),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    }),
                    addressed: None,
                    instructions: None,
                    release: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: Box::new([]),
                }),
            },
            places: Box::new([]),
            reply_to,
            by: tasks::Party::Person(REQUESTER),
        }),
        2 => CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to,
            by: tasks::Party::Person(REQUESTER),
            operation: tasks::Cancel { task, reason: Box::new([]), grace: None, message: None },
        }),
        3 => CoreEvent::Tasks(tasks::Event::EffectsSettled { task }),
        _ => unreachable!("four generated operations"),
    }
}

#[test]
fn generated_commits_mark_each_query_whose_lines_change() {
    let (mut core, mut limits) = tree_core();
    let (auth, auth_limits) = watch_core();
    core.people = auth.people;
    limits.people = auth_limits.people;
    finish_watch_outputs(&mut core, &limits);
    for (offset, query) in queries().into_iter().enumerate() {
        let watcher = Token::new(WATCHER + u64::try_from(offset).unwrap());
        watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Party(crate::engine::party::In::Watch {
                watcher,
                sign_in: SIGN_IN,
                subject: Watched::Query { query },
                window: window(),
            }),
        );
        watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Delivered { watcher }));
    }
    let mut rng = skein_lib::Rng::new(5);
    for iteration in 0..32 {
        let before = queries().map(|query| lines(&core, &limits, REQUESTER, &query, &window()).unwrap());
        let draw = rng.below(4);
        let event = generated_event(&core, draw, iteration);
        let ending =
            if let CoreEvent::Tasks(tasks::Event::EffectsSettled { task }) = &event { Some(*task) } else { None };
        watch_outputs(&mut core, &limits, event);
        if let Some(task) = ending {
            watch_connector_outputs(
                &mut core,
                &limits,
                1,
                contract::Up::Effects(contract::effects::Up::Released { task }),
            );
        }
        for (offset, query) in queries().iter().enumerate() {
            let after = lines(&core, &limits, REQUESTER, query, &window()).unwrap();
            if before[offset] != after {
                let watcher = Token::new(WATCHER + u64::try_from(offset).unwrap());
                let binding = core.flights.named_watch(watcher).unwrap();
                assert!(core.watches.subject_marks().contains(&binding.subject), "commit {iteration}, query {query:?}");
            }
        }
        finish_watch_outputs(&mut core, &limits);
        for offset in 0..queries().len() {
            watch_outputs(
                &mut core,
                &limits,
                CoreEvent::Party(crate::engine::party::In::Delivered {
                    watcher: Token::new(WATCHER + u64::try_from(offset).unwrap()),
                }),
            );
        }
    }
}
