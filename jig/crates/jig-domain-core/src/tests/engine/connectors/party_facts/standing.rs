//! The effects port keeps the selected standing task current, not a task roster.

use super::*;

const FIRST: u64 = 2;
const SECOND: u64 = 3;
const OTHER_CHARTER: u32 = 1;

type Notice = (Connector, u32, u32, Option<u64>);

fn notices(out: &Queue<Request>) -> List<Notice> {
    let mut notices = List::with_capacity(out.len());
    for row in out {
        if let Request::Ask(connector, contract::Ask::Effects(effects::Ask::StandingTask { project, charter, task })) =
            row
        {
            notices.push((*connector, *project, *charter, *task)).unwrap();
        }
    }
    notices
}

fn decide(engine: &mut Engine, env: &Env<Limits>, event: tasks::Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::core_event(&mut engine.core, env, CoreEvent::Tasks(event), &mut out);
    engine::finish(engine, env, &mut out);
    out
}

fn make_row(engine: &Engine, funder: tasks::Funder, number: u64, charter: u32, ended_by: tasks::EndedBy) -> tasks::New {
    let mut row = crate::tests::new_row(&engine.core, number, funder, None);
    let tasks::Funder::Period { project, .. } = funder else { panic!("a fixture period") };
    row.project = project;
    row.executor = tasks::Executor::Agent { charter };
    row.flags.ended_by = ended_by;
    row
}

fn make(engine: &mut Engine, env: &Env<Limits>, rows: Box<[tasks::New]>) -> Queue<Request> {
    let mut numbers = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for row in &rows {
        numbers.push(row.number).unwrap();
    }
    let out = decide(
        engine,
        env,
        tasks::Event::Make {
            reply_to: ReplyTo::new(OWNER),
            creator: tasks::Party::Person(PROJECT_OWNER),
            maker: None,
            reads_project: false,
            places: Box::new([]),
            batch: rows,
        },
    );
    for &number in &numbers {
        assert!(engine.core.tasks.task(number).is_some(), "made task {number}: {out:?}");
    }
    out
}

fn cancel(engine: &mut Engine, env: &Env<Limits>, task: u64) -> Queue<Request> {
    decide(
        engine,
        env,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(OWNER),
            by: tasks::Party::Person(PROJECT_OWNER),
            operation: tasks::Cancel { task, reason: Box::new([]), grace: None, message: None },
        },
    )
}

#[test]
fn standing_task_notices_select_the_lowest_and_replace_it_on_cancel() {
    let (mut engine, env, _) = local_project_engine(Box::new([]));
    let funder = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let rows = [SECOND, FIRST].map(|task| make_row(&engine, funder, task, STANDING_CHARTER, tasks::EndedBy::Standing));
    let made = make(&mut engine, &env, Box::new(rows));
    assert_eq!(notices(&made).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, Some(FIRST))]);

    let held = decide(&mut engine, &env, tasks::Event::Hold { task: SECOND, why: tasks::Hold::Budget });
    assert_eq!(notices(&held).as_slice(), &[]);
    let first = cancel(&mut engine, &env, FIRST);
    assert_eq!(notices(&first).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, Some(SECOND))]);
    let second = cancel(&mut engine, &env, SECOND);
    assert_eq!(notices(&second).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, None)]);

    let mut out = Queue::uncapped();
    engine::finish(&mut engine, &env, &mut out);
    assert!(notices(&out).is_empty(), "finishing again does not repeat the notice");
}

#[test]
fn standing_task_notices_are_scoped_by_project_charter_and_ending() {
    const ELSEWHERE: u64 = 4;
    const OTHER: u64 = 5;
    let (mut engine, env, _) = local_project_engine(Box::new([]));
    let local = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let elsewhere = open_period(&mut engine.core, &env, PROJECT);
    for (funder, number, charter, ending, expected) in [
        (local, FIRST, STANDING_CHARTER, tasks::EndedBy::Result, None),
        (local, SECOND, STANDING_CHARTER, tasks::EndedBy::Standing, Some((LOCAL_PROJECT, STANDING_CHARTER))),
        (elsewhere, ELSEWHERE, STANDING_CHARTER, tasks::EndedBy::Standing, Some((PROJECT, STANDING_CHARTER))),
        (local, OTHER, OTHER_CHARTER, tasks::EndedBy::Standing, Some((LOCAL_PROJECT, OTHER_CHARTER))),
    ] {
        let row = make_row(&engine, funder, number, charter, ending);
        let out = make(&mut engine, &env, Box::new([row]));
        if let Some((project, charter)) = expected {
            assert_eq!(notices(&out).as_slice(), &[(DECLARER, project, charter, Some(number))]);
        } else {
            assert!(notices(&out).is_empty(), "a non-standing task has no notice: {out:?}");
        }
    }
}
