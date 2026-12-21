use super::{CONNECTOR, SHA1, forge, restore, two_forges};
use crate::landing::{forming, preparation};
use jig_domain_contract::procedures::RepairSeed;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List};
use temper_engine_domain_limits::Limits;
use temper_engine_step_kit::{
    change_row::change_row,
    project_charters::owned_repository,
    task_rows::{self, Tasks},
};

pub(super) fn turn_landing() -> (forge::Domain, Env<Limits>, forge::LandingRow, Tasks) {
    let (mut forge, env) = two_forges();
    let mut change = change_row(Some(7));
    change.repository = owned_repository(1).provider;
    restore(&mut forge, &env, forge::Stored::Change(Box::new(change)));
    let member = forge.forming_member(7, env.limits.forge.gates).expect("adopted member");
    let jig = task_rows::live_procedure(&env, 2, CONNECTOR, forming::LANDING_CODE);
    let task = jig.task(2).expect("landing task");
    let seed = RepairSeed {
        number: task.number,
        project: task.project,
        funder: task.funder,
        opens: (None, None),
        authority: task.authority.clone(),
        budget: task.numbers.budget,
    };
    let formed = forming::seeded(
        &forge,
        CONNECTOR,
        &env,
        forming::Form {
            task: 7,
            project: seed.project,
            members: List::from_boxed(Box::new([member])),
            words: List::from_boxed(b"Land Change".as_slice().into()),
            branch: b"main".as_slice().into(),
            mode: forming::Mode::Pull,
        },
        seed,
        None,
        jig_domain_contract::settings::Budgets::On,
    )
    .expect("a seeded landing row");
    (forge, env, formed.row, jig)
}

#[test]
fn a_prepare_intent_and_an_earlier_suffix_are_not_an_admitted_job() {
    use temper_engine_domain_forge_landing::Preparation;
    let (mut forge, env, mut row, jig) = turn_landing();
    let task = row.landing.task;
    let context = jig.run_context(task).expect("landing context");
    row.landing.preparation = 1;
    row.landing.members[0].asked = Some(1);
    let mut second = row.landing.members[0].clone();
    second.change = 8;
    row.landing.members = Box::new([row.landing.members[0].clone(), second]);
    let check = |forge: &mut forge::Domain, row: &forge::LandingRow, expected| {
        assert_eq!(read_preparation(forge, &env, row, &context), expected);
    };
    check(&mut forge, &row, Preparation::Absent);
    row.job = Some(forge::history::JobRecord {
        step: forge::history::JobStep {
            task: 100,
            attempt: 1,
            job: forge::history::Job::Prepare,
            outcome: Some(forge::history::JobOutcome::Done),
            head: None,
        },
        round: 1,
        members: Box::new([0, 1]),
        head: None,
        written: true,
    });
    assert!(jig.task(100).is_none(), "ended jobs need no live delegate");
    check(&mut forge, &row, Preparation::Absent);
    row.landing.round.failure = br#"{"combined":[{"member":2,"by":"merge"}]}"#.as_slice().into();
    check(&mut forge, &row, Preparation::Idle);
    row.landing.members[0].candidate = Some(SHA1);
    check(&mut forge, &row, Preparation::Absent);
    row.job.as_mut().expect("admitted job").members = Box::new([1]);
    check(&mut forge, &row, Preparation::Idle);
    row.landing.preparation = 2;
    check(&mut forge, &row, Preparation::Absent);
}

fn unprepared_round() -> (forge::Domain, Env<Limits>, forge::LandingRow, Tasks) {
    use forge::history::{Job, JobOutcome, JobRecord, JobStep};
    let (forge, env, mut row, jig) = turn_landing();
    row.landing.preparation = 1;
    row.landing.members[0].asked = Some(1);
    let mut second = row.landing.members[0].clone();
    second.change = 8;
    row.landing.members = Box::new([row.landing.members[0].clone(), second]);
    row.job = Some(JobRecord {
        step: JobStep { task: 100, attempt: 1, job: Job::Prepare, outcome: Some(JobOutcome::Done), head: None },
        round: 1,
        members: Box::new([0, 1]),
        head: None,
        written: true,
    });
    (forge, env, row, jig)
}

fn read_preparation(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    row: &forge::LandingRow,
    context: &tasks::RunContext,
) -> temper_engine_domain_forge_landing::Preparation {
    restore(forge, env, forge::Stored::Landing(row.clone()));
    preparation(forge, context)
}

#[test]
fn a_prepare_that_ended_without_an_answer_is_absent_even_with_a_kept_report() {
    use forge::history::{JobFailure, JobOutcome};
    use temper_engine_domain_forge_landing::Preparation;
    let (mut forge, env, mut row, jig) = unprepared_round();
    let context = jig.run_context(row.landing.task).expect("landing context");
    assert!(jig.task(100).is_none());
    for outcome in
        [JobOutcome::Lost, JobOutcome::Cancelled, JobOutcome::Timeout, JobOutcome::Failed { class: JobFailure::Run }]
    {
        row.job.as_mut().unwrap().step.outcome = Some(outcome);
        for report in [b"".as_slice(), br#"{"combined":[{"member":1,"by":"merge"}]}"#] {
            row.landing.round.failure = report.into();
            assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Absent, "{outcome:?}");
        }
    }
}

#[test]
fn an_ended_prepares_record_needs_an_answer_kept_for_its_suffix() {
    use forge::history::JobOutcome;
    use temper_engine_domain_forge_landing::Preparation;
    let (mut forge, env, mut row, jig) = unprepared_round();
    let context = jig.run_context(row.landing.task).expect("landing context");
    for outcome in [Some(JobOutcome::Done), Some(JobOutcome::Conflict), None] {
        row.job.as_mut().unwrap().step.outcome = outcome;
        for (report, expected) in [
            (b"".as_slice(), Preparation::Absent),
            (b"job failed".as_slice(), Preparation::Absent),
            (br#"{"combined":[{"member":1,"by":"merge"}]}"#.as_slice(), Preparation::Idle),
            (br#"{"conflicts":[{"member":2,"with":"member","files":["code"]}]}"#.as_slice(), Preparation::Idle),
        ] {
            row.landing.round.failure = report.into();
            assert_eq!(read_preparation(&mut forge, &env, &row, &context), expected, "{outcome:?}");
        }
    }
    row.landing.members[0].candidate = Some(SHA1);
    row.job.as_mut().unwrap().members = Box::new([1]);
    row.landing.round.failure = br#"{"combined":[{"member":1,"by":"merge"}]}"#.as_slice().into();
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Absent);
}

#[test]
fn each_refusal_of_a_kept_prepare_reads_absent() {
    use forge::{LandingRow, history::Job};
    use temper_engine_domain_forge_landing::{Leave, Preparation};
    type Case = (&'static str, fn(&mut LandingRow), Preparation);
    let (mut forge, env, mut row, jig) = unprepared_round();
    let context = jig.run_context(row.landing.task).expect("landing context");
    row.landing.round.failure = br#"{"combined":[{"member":1,"by":"merge"}]}"#.as_slice().into();
    let cases: [Case; 6] = [
        ("kept", |_| {}, Preparation::Idle),
        ("an earlier round", |row| row.job.as_mut().unwrap().round = 0, Preparation::Absent),
        ("a merge job", |row| row.job.as_mut().unwrap().step.job = Job::Merge, Preparation::Absent),
        ("a member since left", |row| row.landing.members[1].left = Some(Leave::Cancelled), Preparation::Absent),
        ("a member since landed", |row| row.landing.members[0].landed = Some(SHA1), Preparation::Absent),
        (
            "a report for no job member",
            |row| {
                row.landing.members[1].candidate = Some(SHA1);
                row.job.as_mut().unwrap().members = Box::new([0]);
                row.landing.round.failure = br#"{"combined":[{"member":2,"by":"merge"}]}"#.as_slice().into();
            },
            Preparation::Absent,
        ),
    ];
    for (case, change, expected) in cases {
        let mut row = row.clone();
        change(&mut row);
        assert_eq!(read_preparation(&mut forge, &env, &row, &context), expected, "{case}");
    }
}

fn prepare_child(forge: &mut forge::Domain, jig: &mut Tasks, env: &Env<Limits>, task: u64, phase: tasks::Phase) {
    let mut parent = jig.task(task).unwrap().clone();
    parent.delegates = Box::new([100]);
    let mut child = parent.clone();
    child.number = 100;
    child.requester = tasks::Party::Task(task);
    child.delegates = Box::new([]);
    child.part = tasks::ExecutorPart::new(tasks::Executor::Job { kind: forge::PREPARE_KIND });
    child.spec.words = Box::new([]);
    child.spec.parameters = Box::new([]);
    child.spec.inputs = Box::new([]);
    child.spec.asks = false;
    child.spec.job = Some(Box::new(tasks::JobSpec {
        bytes: Box::new([]),
        deadline: skein_lib::Duration::from_secs(10),
        worker: None,
    }));
    child.contract = tasks::Contract::Job { bytes: env.limits.tasks.result_bytes };
    child.phase = phase.clone();
    *jig = task_rows::empty(&env.limits, 101);
    let out = task_rows::restore_live(jig, env, Box::new([parent, child]));
    task_rows::tell_procedure(forge, jig, CONNECTOR, task);
    assert!(jig.task(100).is_some(), "{phase:?}: {out:?}");
}

#[test]
fn a_prepare_inbox_answer_precedes_a_live_child_without_a_record() {
    use temper_engine_domain_forge_landing::Preparation;
    let (mut forge, env, mut row, mut jig) = unprepared_round();
    row.job = None;
    let mut context = jig.run_context(row.landing.task).expect("landing context");
    context.inbox = Box::new([tasks::Word {
        forced: false,
        number: 1,
        from: tasks::Party::Task(100),
        kind: tasks::MessageKind::Result(tasks::ResultKind::Job),
        words: br#"{"combined":[{"member":1,"by":"merge"}]}"#.as_slice().into(),
        at: env.wall,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }]);
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Idle);
    prepare_child(&mut forge, &mut jig, &env, row.landing.task, tasks::Phase::Active(tasks::Active::Due));
    context.delegates = jig.run_context(context.task).unwrap().delegates;
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Idle);
    context.inbox[0].words = b"unreadable report".as_slice().into();
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Failed);
    context.inbox[0].words = br#"{"conflicts":[{"member":1,"with":"branch","files":["code"]}]}"#.as_slice().into();
    row.landing.round.branch = Box::new([]);
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Conflict);
    let revision = jig.task(100).unwrap().revisions.hold;
    prepare_child(
        &mut forge,
        &mut jig,
        &env,
        row.landing.task,
        tasks::Phase::Held {
            was: tasks::Was::Active(tasks::Active::Due),
            why: tasks::Hold::Failures(tasks::Class::Run),
            source: None,
        },
    );
    context.delegates = jig.run_context(context.task).unwrap().delegates;
    context.inbox[0].kind = tasks::MessageKind::Escalation { task: 100, revision };
    assert_eq!(read_preparation(&mut forge, &env, &row, &context), Preparation::Failed);
}

#[test]
fn an_ending_round_waits_for_its_held_prepare_until_the_child_is_gone() {
    use temper_engine_domain_forge_landing::{Preparation, RoundEnd};
    let (mut forge, env, mut row, mut jig) = unprepared_round();
    let task = row.landing.task;
    let absent = jig.run_context(task).expect("landing with no live prepare");
    prepare_child(
        &mut forge,
        &mut jig,
        &env,
        task,
        tasks::Phase::Held {
            was: tasks::Was::Active(tasks::Active::Due),
            why: tasks::Hold::Failures(tasks::Class::Run),
            source: None,
        },
    );
    let held = jig.run_context(task).expect("landing with a held prepare");
    for (ending, context, expected) in [
        (None, &held, Preparation::Failed),
        (Some(RoundEnd::Stale), &held, Preparation::Running),
        (Some(RoundEnd::Stale), &absent, Preparation::Absent),
    ] {
        row.landing.round.ending = ending;
        assert_eq!(read_preparation(&mut forge, &env, &row, context), expected, "round ending: {ending:?}");
    }
}

#[test]
fn a_live_prepare_counts_whatever_round_asked_it() {
    use temper_engine_domain_forge_landing::Preparation;
    for (phase, expected) in [
        (tasks::Phase::Active(tasks::Active::Due), Preparation::Running),
        (
            tasks::Phase::Active(tasks::Active::BackingOff { until: skein_lib::Wall::from_nanos(100) }),
            Preparation::Running,
        ),
        (tasks::Phase::Active(tasks::Active::Running { attempt: 1 }), Preparation::Running),
        (tasks::Phase::Waiting, Preparation::Running),
        (
            tasks::Phase::Closing(tasks::Closing {
                stage: tasks::Stage::Effects,
                ending: tasks::Ending::Failed { reason: Box::new([]) },
            }),
            Preparation::Running,
        ),
        (
            tasks::Phase::Held {
                was: tasks::Was::Active(tasks::Active::Due),
                why: tasks::Hold::Failures(tasks::Class::Run),
                source: None,
            },
            Preparation::Failed,
        ),
    ] {
        let (mut forge, env, mut row, mut jig) = unprepared_round();
        row.job.as_mut().unwrap().round = 0;
        prepare_child(&mut forge, &mut jig, &env, row.landing.task, phase.clone());
        let context = jig.run_context(row.landing.task).expect("landing context");
        assert_eq!(read_preparation(&mut forge, &env, &row, &context), expected, "{phase:?}");
    }
}
