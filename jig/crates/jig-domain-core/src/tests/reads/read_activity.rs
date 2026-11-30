//! Activity pages retain the one turn supplied beside each line.
use crate::engine::Peer;
use crate::engine::store as engine_store;
use crate::tests::*;
fn line() -> tasks::ActivityLine {
    tasks::ActivityLine {
        task: 1,
        position: 3,
        at: Wall::from_nanos(19),
        line: tasks::Line::Turn { reply: 2, attempt: 1, turn: 2, read: Some(12) },
    }
}
fn turn() -> TurnRecord {
    TurnRecord {
        task: 1,
        attempt: 1,
        turn: 2,
        opens_window: false,
        spent: 17,
        read: Some(12),
        at: Wall::from_nanos(19),
        transcript: Box::new(*b"opaque"),
    }
}
fn size(task: u64, attempt: u64, turn: u32) -> crate::reads::UnjoinedTurn {
    crate::reads::UnjoinedTurn::TooLarge {
        task,
        attempt,
        turn,
        spent: 17,
        read: Some(12),
        at: Wall::from_nanos(19),
        bytes: 8192,
    }
}
fn answer(
    core: &mut Core,
    limits: &Limits,
    related: Option<Record>,
    unjoined: Option<crate::reads::UnjoinedTurn>,
) -> crate::reads::Answer {
    let owner = core.tasks.task(1).expect("visible task").clone();
    let mut row = stored_row(Record::Tasks(tasks::Stored::Activity(line())), Some(owner));
    row.related = related;
    row.unjoined = unjoined;
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(core, limits, 10, crate::reads::Read::Activity { task: 1, before: None })
    else {
        panic!("activity load")
    };
    let answer = loaded_answer(
        core,
        limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None }),
    )
    .expect("one held terminal");
    core.reclaim();
    answer
}
#[test]
fn an_activity_row_keeps_its_turn() {
    let (mut core, limits) = watch_core();
    let cases = [
        ("carried", Some(Record::Core(CoreRecord::Turn(turn()))), None, crate::reads::PageTurn::Carried(turn())),
        (
            "too large",
            None,
            Some(size(1, 1, 2)),
            crate::reads::PageTurn::TooLarge { spent: 17, read: Some(12), at: Wall::from_nanos(19), bytes: 8192 },
        ),
        (
            "unread",
            None,
            Some(crate::reads::UnjoinedTurn::Unread { task: 1, attempt: 1, turn: 2 }),
            crate::reads::PageTurn::Unread,
        ),
    ];
    for (label, related, unjoined, expected) in cases {
        let crate::reads::Answer::Page(page) = answer(&mut core, &limits, related, unjoined) else { panic!("{label}") };
        assert_eq!(
            page.rows.get(0),
            Some(&crate::reads::PageRow::Activity { line: line(), turn: Some(expected) }),
            "{label}"
        );
    }
}
#[test]
fn a_turn_of_another_line_is_unknown() {
    let (core, _) = tree_core();
    for (label, task, attempt, number) in [("task", 2, 1, 2), ("attempt", 1, 2, 2), ("turn", 1, 1, 3)] {
        for (carrier, related, unjoined) in [
            (
                "carried",
                Some(Record::Core(CoreRecord::Turn(TurnRecord { task, attempt, turn: number, ..turn() }))),
                None,
            ),
            ("too large", None, Some(size(task, attempt, number))),
            ("unread", None, Some(crate::reads::UnjoinedTurn::Unread { task, attempt, turn: number })),
        ] {
            let mut row = stored_row(Record::Tasks(tasks::Stored::Activity(line())), None);
            row.related = related;
            row.unjoined = unjoined;
            assert_eq!(
                crate::reads::activity::row(&core, 1, &line(), &row),
                Err(Missing::Unknown),
                "{carrier} {label}"
            );
        }
    }
}

fn failure(owner: Box<tasks::TaskRecord>, why: crate::reads::TurnFailure) -> engine_store::Answer {
    engine_store::Answer::Failed(engine_store::Failure::TurnProblem { task: 1, attempt: 1, turn: 2, owner, why })
}
fn turn_load(core: &mut Core, limits: &Limits) -> Token {
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(core, limits, 10, crate::reads::Read::Turn { task: 1, attempt: 1, turn: 2 })
    else {
        panic!("turn load")
    };
    load
}
#[test]
fn an_invisible_turns_failure_is_unknown() {
    for why in [crate::reads::TurnFailure::Malformed, crate::reads::TurnFailure::TooLarge { bytes: 8192 }] {
        let (mut core, limits) = watch_core();
        let mut owner = Box::new(core.tasks.task(1).expect("owner").clone());
        owner.project = 2;
        let load = turn_load(&mut core, &limits);
        assert_eq!(
            loaded_answer(&mut core, &limits, load, failure(owner, why)),
            Some(crate::reads::Answer::None(crate::reads::Why::Unknown)),
            "{why:?}"
        );
    }
}
#[test]
fn a_turn_failure_rechecks_its_sign_in() {
    let (mut core, limits) = watch_core();
    let owner = Box::new(core.tasks.task(1).expect("owner").clone());
    let load = turn_load(&mut core, &limits);
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::SignOut { sign_in: 10, reply_to: ReplyTo::new(Token::new(91)) }),
    );
    assert_eq!(
        loaded_answer(&mut core, &limits, load, failure(owner, crate::reads::TurnFailure::Malformed)),
        Some(crate::reads::Answer::None(crate::reads::Why::SignedOut))
    );
}
#[test]
fn a_mismatched_turn_failure_is_unknown() {
    for (label, task, attempt, turn) in [("task", 2, 1, 2), ("attempt", 1, 2, 2), ("turn", 1, 1, 3)] {
        let (mut core, limits) = watch_core();
        let owner = Box::new(core.tasks.task(1).expect("owner").clone());
        let load = turn_load(&mut core, &limits);
        let result = engine_store::Answer::Failed(engine_store::Failure::TurnProblem {
            task,
            attempt,
            turn,
            owner,
            why: crate::reads::TurnFailure::Malformed,
        });
        assert_eq!(
            loaded_answer(&mut core, &limits, load, result),
            Some(crate::reads::Answer::None(crate::reads::Why::Unknown)),
            "{label}"
        );
    }
}
#[test]
fn a_visible_turn_failure_keeps_its_reason_within_its_bound() {
    for (why, expected, tiny) in [
        (crate::reads::TurnFailure::Malformed, crate::reads::Why::Malformed, false),
        (crate::reads::TurnFailure::TooLarge { bytes: 8192 }, crate::reads::Why::TooLarge { bytes: 8192 }, false),
        (crate::reads::TurnFailure::Malformed, crate::reads::Why::Busy, true),
    ] {
        let (mut core, mut limits) = watch_core();
        if tiny {
            limits.load_bytes = 1;
        }
        let owner = Box::new(core.tasks.task(1).expect("owner").clone());
        let load = turn_load(&mut core, &limits);
        assert_eq!(
            loaded_answer(&mut core, &limits, load, failure(owner, why)),
            Some(crate::reads::Answer::None(expected)),
            "{why:?} tiny={tiny}"
        );
        assert_eq!(
            loaded_answer(&mut core, &limits, load, engine_store::Answer::Failed(engine_store::Failure::Busy)),
            None
        );
    }
}

#[test]
fn earlier_beside_a_line_reads_as_a_cursor_there_does() {
    use crate::reads::{Cursor, Position, Read, Scope, Side};
    let task = 1;
    let position = 3;
    let after = Position::Owner(Key::Tasks(tasks::Key::Activity { task, position }));
    let queries = [
        Read::Activity {
            task,
            before: Some(Cursor::Store { scope: Scope::Activity { task }, after: Some(after.clone()) }),
        },
        Read::ActivityBeside { task, position, side: Side::Earlier },
    ];
    let mut answers = [None, None];
    for (query, answer) in queries.into_iter().zip(&mut answers) {
        let (mut core, limits) = watch_core();
        let owner = core.tasks.task(task).unwrap().clone();
        let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) =
            read_start(&mut core, &limits, 10, query)
        else {
            panic!("activity load")
        };
        assert_eq!(range.scope, Scope::Activity { task });
        assert_eq!(range.after, Some(after.clone()));
        assert!(range.backwards);
        let mut earlier = line();
        earlier.position = 2;
        let row = stored_row(Record::Tasks(tasks::Stored::Activity(earlier)), Some(owner));
        *answer = loaded_answer(
            &mut core,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None }),
        );
    }
    assert_eq!(answers.first(), answers.last());
    let Some(Some(crate::reads::Answer::Page(page))) = answers.first() else { panic!("activity page") };
    assert_eq!(page.rows.len(), 1);
}

#[test]
fn later_beside_a_line_loads_the_forward_range() {
    use crate::reads::{Position, Read, Scope, Side};
    let (mut core, limits) = watch_core();
    let task = 1;
    let position = 3;
    let Peer::Store(engine_store::Out::Load { range: engine_store::Range::Read(range), .. }) =
        read_start(&mut core, &limits, 10, Read::ActivityBeside { task, position, side: Side::Later })
    else {
        panic!("activity load")
    };
    assert_eq!(range.scope, Scope::Activity { task });
    assert_eq!(range.after, Some(Position::Owner(Key::Tasks(tasks::Key::Activity { task, position }))));
    assert!(!range.backwards);
}

#[test]
fn beside_a_line_of_an_invisible_task_is_unknown() {
    use crate::reads::{Answer, Read, Side, Why};
    for side in [Side::Earlier, Side::Later] {
        let (mut core, limits) = watch_core();
        watch_outputs(
            &mut core,
            &limits,
            CoreEvent::People(people::Event::Roles { project: 1, holdings: Box::new([]) }),
        );
        let Peer::Party(crate::engine::party::Out::Read { answer, .. }) =
            read_start(&mut core, &limits, 10, Read::ActivityBeside { task: 1, position: 3, side })
        else {
            panic!("invisible activity must not load")
        };
        assert_eq!(answer, Answer::None(Why::Unknown));
    }
}
