//! A person's complete milestone script through ctl and the joined engine (client/ctl/milestones.md, 5).
use jig_domain_tasks as tasks;
use temper_client_world::{
    app::{Event, Root},
    fixtures,
    front::{Joint, account_acts as accounts},
};

fn call(front: &mut Joint, root: &mut Root, number: u32, words: &[&[u8]]) -> temper_client_tools::jig::Printed {
    let Event::Call { call, json, .. } = fixtures::call(words) else { unreachable!() };
    accounts::event(front, root, Event::Call { number, call, json, value: None });
    let printed = root.agent().printed(number).expect("ctl call answered");
    assert_eq!(printed.status, 0, "call {number}: {}", String::from_utf8_lossy(&printed.stderr));
    temper_client_tools::jig::Printed {
        file: printed.file.clone(),
        status: printed.status,
        stdout: printed.stdout.clone(),
        stderr: printed.stderr.clone(),
    }
}
#[test]
fn a_milestone_admits_two_goals_with_delegation_room() {
    let (mut front, mut root) = accounts::goal_choice_fixture_with_budgets_on(fixtures::SEED);
    let made = call(
        &mut front,
        &mut root,
        1,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            b"milestone",
            b"Second",
            b"--as-allowed",
            b"--key",
            b"qa-ms-2",
        ],
    );
    let milestone = fixtures::done_task(&made);
    let milestone_arg = milestone.to_string();
    let first = call(
        &mut front,
        &mut root,
        2,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--into",
            milestone_arg.as_bytes(),
            "T1 · first\n\nThe first.".as_bytes(),
            b"--no-deadline",
            b"--budget",
            b"0.10",
            b"--key",
            b"qa-ms2-g1",
        ],
    );
    let first_task = fixtures::done_task(&first);
    assert!(first.stdout.starts_with(format!("done: task {first_task}\nway: milestone (").as_bytes()), "{first:?}");
    let first_arg = first_task.to_string();
    let second = call(
        &mut front,
        &mut root,
        3,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--into",
            milestone_arg.as_bytes(),
            "T2 · second\n\nThe second, no wait.".as_bytes(),
            b"--no-deadline",
            b"--budget",
            b"0.10",
            b"--after",
            first_arg.as_bytes(),
            b"--key",
            b"qa-ms2-g2",
        ],
    );
    let second_task = fixtures::done_task(&second);
    assert!(second.stdout.starts_with(format!("done: task {second_task}\nway: milestone (").as_bytes()), "{second:?}");
    let shown = call(&mut front, &mut root, 4, &[b"milestone", b"show", milestone_arg.as_bytes()]);
    let shown = String::from_utf8(shown.stdout.into_vec()).expect("ctl UTF-8");
    assert!(shown.contains("goals: 0 / 2 done"), "{shown}");
    assert!(
        shown.contains(&format!(
            "  {first_task}  T1 · first  live · party escalation 1 at you · \
             since 1970-01-01 00:00 UTC · passes up at 1970-01-01 01:00 UTC\n"
        )),
        "{shown}"
    );
    assert!(
        shown.contains(&format!(
            "  {second_task}  T2 · second  live · dependency task {first_task} · \
             since 1970-01-01 00:00 UTC · no bound: no deadline\n"
        )),
        "{shown}"
    );
    let first = front.engine.task(first_task).expect("first goal live");
    let second = front.engine.task(second_task).expect("second goal live");
    assert!(first.authority.delegation.tasks > 0);
    assert_eq!(second.authority.delegation.tasks + 1, first.authority.delegation.tasks);
    assert_eq!(second.dependencies.as_ref(), &[first_task]);
}

#[test]
fn a_second_as_allowed_goal_cannot_use_an_empty_gathering_budget() {
    let (mut front, mut root) = accounts::goal_choice_fixture_with_budgets_on(fixtures::SEED);
    let made = call(
        &mut front,
        &mut root,
        1,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            b"milestone",
            b"--as-allowed",
            b"Store shape",
            b"--key",
            b"store-shape",
        ],
    );
    let milestone = fixtures::done_task(&made);
    let milestone_arg = milestone.to_string();
    let first = call(
        &mut front,
        &mut root,
        2,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--into",
            milestone_arg.as_bytes(),
            b"--as-allowed",
            "T1 · first\n\nThe first.".as_bytes(),
            b"--key",
            b"first",
        ],
    );
    let goal = fixtures::done_task(&first);
    assert!(first.stdout.starts_with(format!("done: task {goal}\nway: milestone (").as_bytes()), "{first:?}");
    let Event::Call { call, json, .. } = fixtures::call(&[
        b"work",
        b"start",
        b"--project",
        b"1",
        b"--into",
        milestone_arg.as_bytes(),
        b"--as-allowed",
        "T2 · second\n\nThe second, no wait.".as_bytes(),
        b"--key",
        b"second",
    ]) else {
        unreachable!()
    };
    accounts::event(&mut front, &mut root, Event::Call { number: 3, call, json, value: None });
    let refused = root.agent().printed(3).expect("second goal answered");
    assert_eq!(refused.status, 1, "{refused:?}");
    assert!(refused.stdout.is_empty());
    assert_eq!(refused.stderr.as_ref(), b"temper ctl: work start: Authority missing\n");
    let gathering = front.engine.task(milestone).expect("gathering still live");
    assert_eq!(gathering.delegates.as_ref(), &[goal]);
}

#[test]
fn a_person_fills_and_concludes_a_milestone_with_a_waiting_goal() {
    let (mut front, mut root) = accounts::goal_choice_fixture_with_budgets_on(fixtures::SEED);
    let made = call(
        &mut front,
        &mut root,
        1,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            b"milestone",
            b"--budget",
            b"4.00",
            b"Store shape",
            b"--key",
            b"store-shape",
        ],
    );
    let milestone = fixtures::done_task(&made);
    let milestone_arg = milestone.to_string();
    let first = call(
        &mut front,
        &mut root,
        2,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--budget",
            b"0.10",
            b"--no-deadline",
            b"--into",
            milestone_arg.as_bytes(),
            b"S1 Draft the layout",
            b"--key",
            b"draft-layout",
        ],
    );
    let first = fixtures::done_task(&first);
    let first_arg = first.to_string();
    let second = call(
        &mut front,
        &mut root,
        3,
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--budget",
            b"0.10",
            b"--no-deadline",
            b"--into",
            milestone_arg.as_bytes(),
            b"--after",
            first_arg.as_bytes(),
            b"S2 Check the layout",
            b"--key",
            b"check-layout",
        ],
    );
    let second = fixtures::done_task(&second);
    let whole = call(&mut front, &mut root, 4, &[b"milestone", b"whole", milestone_arg.as_bytes(), b"--key", b"whole"]);
    assert_eq!(whole.stdout.as_ref(), format!("done: task {milestone}, whole\n").as_bytes());
    let concluded = front.engine.task(milestone).expect("milestone live").concluded();
    let replay =
        call(&mut front, &mut root, 5, &[b"milestone", b"whole", milestone_arg.as_bytes(), b"--key", b"whole"]);
    assert_eq!(replay.stdout, whole.stdout);
    assert_eq!(
        front.engine.task(milestone).expect("milestone live").concluded(),
        concluded,
        "the key keeps the first conclusion"
    );
    let shown = call(&mut front, &mut root, 6, &[b"milestone", b"show", milestone_arg.as_bytes()]);
    let shown = String::from_utf8(shown.stdout.into_vec()).expect("ctl UTF-8");
    assert!(shown.starts_with(&format!("milestone {milestone} · Store shape · whole since ")), "{shown}");
    assert!(shown.contains("goals: 0 / 2 done · 0 failed · 0 closed · 2 live · 0 reds owed\n"), "{shown}");
    let expected_goals = format!(
        "goals:\n  {first}  S1 Draft the layout  live · party escalation 1 at you · \
         since 1970-01-01 00:00 UTC · passes up at 1970-01-01 01:00 UTC\n  \
         {second}  S2 Check the layout  live · dependency task {first} · \
         since 1970-01-01 00:00 UTC · no bound: no deadline\n"
    );
    assert!(shown.contains(&expected_goals), "{shown}");
    for goal in [first, second] {
        let task = front.engine.task(goal).expect("goal live");
        assert_eq!((task.requester, task.funder), (tasks::Party::Task(milestone), tasks::Funder::Task(milestone)));
    }
    let waiting = front.engine.task(second).expect("waiting goal");
    assert!(matches!(waiting.phase, tasks::Phase::Waiting));
    assert_eq!(waiting.dependencies.as_ref(), &[first]);
}
