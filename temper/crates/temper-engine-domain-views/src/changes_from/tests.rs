use super::*;
use skein_lib::Wall;

const PROJECT: u32 = 5;
const GOAL: u64 = 10;
const FIRST: u64 = 101;
const SECOND: u64 = 102;
const THIRD: u64 = 103;
const GOAL_TITLE: &[u8] = b"A tracked goal";

fn batch_row(task: u64) -> forge::ChangesQueued {
    forge::ChangesQueued {
        task,
        title: b"A change".as_slice().into(),
        ready_since: Wall::EPOCH,
        checks_since: None,
        goal: None,
        chat: None,
        milestone: None,
    }
}

fn panel() -> forge::ChangesView {
    forge::ChangesView {
        project: PROJECT,
        landing: b"main".as_slice().into(),
        queues: Box::new([forge::ChangesQueue {
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            changes: Box::new([]),
            way: temper_engine_domain_forge_change::Way::Turn,
            in_flight: Some(forge::TrainLanding {
                goal: None,
                chat: None,
                milestone: None,
                task: 61,
                member: FIRST,
                round: 1,
                step: forge::LandingStep::Proving,
                probe: None,
                title: b"First in flight".as_slice().into(),
                ready_since: Wall::EPOCH,
                members: 3,
                since: Wall::EPOCH,
            }),
            waiting: 0,
            home: true,
            batch: Box::new([batch_row(SECOND), batch_row(THIRD)]),
        }]),
        more: 0,
        landed: Box::new([]),
        landed_more: 0,
        landed_default: Box::new([]),
        landed_default_more: 0,
        landed_signoffs: None,
        catching_up: None,
        attending: Box::new([]),
        attending_more: 0,
    }
}

#[test]
fn tasks_requests_provenance_for_each_named_batch_member() {
    assert_eq!(tasks(&panel()).as_slice(), &[SECOND, THIRD, FIRST]);
}

#[test]
fn fill_names_the_goal_of_a_batch_member() {
    let mut rows = Map::with_capacity(2);
    let goal = forge::ChangeFrom { task: GOAL, title: GOAL_TITLE.into() };
    for (name, requester, tracked) in [
        (goal.clone(), tasks::Party::Deployment { project: PROJECT }, true),
        (
            forge::ChangeFrom { task: SECOND, title: b"Under the goal".as_slice().into() },
            tasks::Party::Task(GOAL),
            false,
        ),
    ] {
        rows.insert(
            name.task,
            TaskRow {
                name,
                project: PROJECT,
                requester,
                executor: tasks::Executor::Agent { charter: 1 },
                tracked,
                work: GOAL,
                piece: tracked,
                ended: None,
            },
        )
        .unwrap();
    }
    let mut view = panel();
    fill(&rows, &[], &List::with_capacity(0), 1, &mut view);
    assert_eq!(view.queues[0].batch[0].goal.as_ref(), Some(&goal));
}
