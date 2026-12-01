//! The effects port keeps each charter holder current, not a task roster.

use super::*;

const FIRST: u64 = 2;
const SECOND: u64 = 3;
const OTHER_CHARTER: u32 = 1;

const LABEL: u32 = 12;
const OTHER_LABEL: u32 = 27;

type Notice = (Connector, u32, u32, u32, Option<u64>);

fn notices(out: &Queue<Request>) -> List<Notice> {
    let mut notices = List::with_capacity(out.len());
    for row in out {
        if let Request::Ask(
            connector,
            contract::Ask::Effects(effects::Ask::CharterHolder { project, charter, label, task }),
        ) = row
        {
            notices.push((*connector, *project, *charter, *label, *task)).unwrap();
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

fn make_row(engine: &Engine, funder: tasks::Funder, number: u64, charter: u32, label: u32) -> tasks::New {
    let mut row = crate::tests::new_row(&engine.core, number, funder, None);
    let tasks::Funder::Period { project, .. } = funder else { panic!("a fixture period") };
    row.project = project;
    row.executor = tasks::Executor::Agent { charter };
    row.label = label;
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
fn charter_holder_notices_select_the_lowest_live_task_even_when_not_standing() {
    let (mut engine, env, _) = local_project_engine(Box::new([]));
    let funder = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let first = make_row(&engine, funder, FIRST, STANDING_CHARTER, LABEL);
    let mut second = make_row(&engine, funder, SECOND, STANDING_CHARTER, LABEL);
    second.flags.ended_by = tasks::EndedBy::Standing;
    let made = make(&mut engine, &env, Box::new([second, first]));
    assert_eq!(notices(&made).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, LABEL, Some(FIRST))]);

    let held = decide(&mut engine, &env, tasks::Event::HoldTask { task: SECOND, why: tasks::Hold::Budget });
    assert_eq!(notices(&held).as_slice(), &[]);
    let first = cancel(&mut engine, &env, FIRST);
    assert_eq!(notices(&first).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, LABEL, Some(SECOND))]);
    let second = cancel(&mut engine, &env, SECOND);
    assert_eq!(notices(&second).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, LABEL, None)]);

    let mut out = Queue::uncapped();
    engine::finish(&mut engine, &env, &mut out);
    assert!(notices(&out).is_empty(), "finishing again does not repeat the notice");
}

#[test]
fn charter_holder_notices_are_scoped_by_project_charter_and_label() {
    const ELSEWHERE: u64 = 4;
    const OTHER: u64 = 5;
    let (mut engine, env, _) = local_project_engine(Box::new([]));
    let local = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let elsewhere = open_period(&mut engine.core, &env, PROJECT);
    for (funder, number, project, charter, label) in [
        (local, FIRST, LOCAL_PROJECT, STANDING_CHARTER, LABEL),
        (local, SECOND, LOCAL_PROJECT, STANDING_CHARTER, OTHER_LABEL),
        (elsewhere, ELSEWHERE, PROJECT, STANDING_CHARTER, LABEL),
        (local, OTHER, LOCAL_PROJECT, OTHER_CHARTER, LABEL),
    ] {
        let row = make_row(&engine, funder, number, charter, label);
        let out = make(&mut engine, &env, Box::new([row]));
        assert_eq!(notices(&out).as_slice(), &[(DECLARER, project, charter, label, Some(number))]);
    }
    let ended = cancel(&mut engine, &env, SECOND);
    assert_eq!(notices(&ended).as_slice(), &[(DECLARER, LOCAL_PROJECT, STANDING_CHARTER, OTHER_LABEL, None)]);
}
