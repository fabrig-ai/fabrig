use super::{forge, landed_answer, tasks};
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_domain_boundary::wire::Answer;
use temper_engine_step_kit::{change_row::change_row, goal_hold, project_charters::owned_repository, start};

fn fixture() -> (forge::Domain, Env<forge::Limits>, tasks::RunContext) {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: start::limits().forge };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut domain = forge::Domain::new(&env.limits, 7, config, &[], &[], false).expect("bounded forge fixture");
    domain.restore_begin(env.wall);
    restore_forge(&mut domain, &env, forge::Stored::Repository(owned_repository(3)));
    (domain, env, goal_hold::holder(Box::new([])))
}

fn restore_forge(domain: &mut forge::Domain, env: &Env<forge::Limits>, record: forge::Stored) {
    forge::step(domain, env, forge::Event::Restore { record }, &mut Queue::uncapped());
}

fn task_change_row(task: u64, pull: Option<u64>) -> forge::ChangeRow {
    let mut row = change_row(pull);
    row.task = task;
    row.change.task = task;
    row
}

#[test]
fn landed_reads_require_a_recorded_head_and_keep_landed_verification_states() {
    use temper_engine_domain_forge_change as change;
    let (mut domain, env, mut context) = fixture();
    let attempt = 2;
    context.phase = tasks::Phase::Active(tasks::Active::Running { attempt });
    let task = context.task;
    let head = [37; 32];
    assert_eq!(landed_answer(&domain, &context, attempt, &head), Answer::Unlanded);
    let dependency = 78;
    let mut asking = task_change_row(task, None);
    asking.change.early = change::Early::Spent(Box::new([change::StartedFrom { task: dependency, head }]));
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(asking)));
    assert_eq!(landed_answer(&domain, &context, attempt, &head), Answer::Unlanded, "missing dependency row");
    for (state, expected) in [
        (change::State::Producing { requested: true }, Answer::Unlanded),
        (
            change::State::Held {
                was: Box::new(change::State::Producing { requested: true }),
                hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
            },
            Answer::Unlanded,
        ),
        (change::State::NoChange { words: Box::new([]) }, Answer::Unlanded),
        (change::State::Ended, Answer::Unlanded),
        (change::State::Red { merge: [38; 32], since: Wall::EPOCH }, Answer::Landed),
        (change::State::Cleared { merge: [38; 32] }, Answer::Landed),
        (change::State::Uncleared { merge: [38; 32] }, Answer::Landed),
    ] {
        let mut row = task_change_row(dependency, None);
        row.change.state = state;
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        assert_eq!(landed_answer(&domain, &context, attempt, &head), expected);
    }
    let asking = task_change_row(task, None);
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(asking)));
    assert_eq!(landed_answer(&domain, &context, attempt, &head), Answer::Unlanded, "no early start");
}

#[test]
fn a_landed_ask_cannot_use_the_context_of_a_newer_attempt() {
    use temper_engine_domain_forge_change as change;
    let (mut domain, env, mut context) = fixture();
    let head = [37; 32];
    let dependency = 78;
    let mut asking = task_change_row(context.task, None);
    asking.change.early = change::Early::Started(Box::new([change::StartedFrom { task: dependency, head }]));
    let mut upstream = task_change_row(dependency, None);
    upstream.change.state = change::State::Landed { merge: [38; 32], since: Wall::EPOCH };
    for row in [asking, upstream] {
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    }
    context.phase = tasks::Phase::Active(tasks::Active::Running { attempt: 2 });
    assert_eq!(landed_answer(&domain, &context, 2, &head), Answer::Landed);
    assert_eq!(landed_answer(&domain, &context, 1, &head), Answer::Unlanded);
    context.phase = tasks::Phase::Active(tasks::Active::Idle);
    assert_eq!(landed_answer(&domain, &context, 2, &head), Answer::Unlanded);
}
