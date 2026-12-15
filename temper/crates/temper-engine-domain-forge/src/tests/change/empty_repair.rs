//! Fresh reads and forge capability for empty repairs (change/repairs.md).
use super::*;
use skein_forge::api::{
    Answer, Check, Ci, CommitMessage, Conclusion, Error, JobAttempt, Op, Read, Run, RunState, Status, Write,
};
use temper_engine_domain_forge_change as change;

const REPAIR: u64 = 52;
const ATTEMPT: JobAttempt = JobAttempt { head: fixtures::HEAD, run: 7, job: 41, attempt: 1 };
const UNCHECKED: &[u8] = b"its red at 030303030303 stands: repair task 52 changed nothing, and the same content can't be checked again: no failed check names a job the forge can run again; amend this change to ask a fresh repair, or cancel it";

fn checked(kind: Kind, late: bool, no_change: bool) -> (Domain, change::Decision, u32) {
    let (d, decision, branches, _) =
        checked_repair(kind, late, no_change, false, change::Repair::Ci, None, Some(ATTEMPT));
    (d, decision, branches)
}

fn ci_check(context: &[u8], check: Check, job: Option<JobAttempt>) -> Status {
    Status { at: Time::ZERO, context: context.into(), check, description: Box::new([]), url: Box::new([]), job }
}

fn connected(kind: Kind) -> Domain {
    let mut d = fixtures::connected_domain();
    d.configured.get_mut(&1).expect("forge configuration").kind = kind;
    let mut repository = adopted();
    repository.protection = ci_protection(false);
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    standing::without_standing_gate(&mut d, 5);
    d
}

type RepairedHead = Option<([u8; 32], [u8; 32])>;

fn checked_repair(
    kind: Kind,
    late: bool,
    no_change: bool,
    flake: bool,
    why: change::Repair,
    advanced: Option<[u8; 32]>,
    job: Option<JobAttempt>,
) -> (Domain, change::Decision, u32, RepairedHead) {
    let mut d = connected(kind);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.pull = Some(1);
    row.effect = change::EffectResult::None;
    row.change.state = change::State::Repairing { requested: true, why: why.clone() };
    row.change.last_head = Some(fixtures::HEAD);
    row.change.repairs = 1;
    row.repair_tasks = Box::new([REPAIR]);
    row.delegate = Some((REPAIR, change::Delegate::Repair(why)));
    row.delegate_head = row.change.last_head;
    row.delegate_status = change::Status::Pending;
    outputs(&mut d, Event::Change { row });
    if !late {
        if flake {
            verdict_terminal(&mut d, 52, b"test a::t x passed again");
        } else {
            producer_terminal(&mut d, no_change);
        }
    }
    fixtures::step_change(&mut d);
    let mut branches = 0_u32;
    let mut repair_head = None;
    for _ in 0_u32..30 {
        let (call, op) = fixtures::next_call(&mut d);
        let terminal =
            late && matches!(op, Op::Read(Read::Checks { commit }) if commit == fixtures::HEAD) && branches == 1;
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                if branch.as_ref() == b"main" {
                    Answer::Commit(fixtures::BASE)
                } else {
                    branches = branches.saturating_add(1);
                    Answer::Commit(if branches > 1 { advanced.unwrap_or(fixtures::HEAD) } else { fixtures::HEAD })
                }
            }
            Op::Read(Read::Pull { .. }) => Answer::Pull(skein_forge::api::Pull {
                commit: if branches > 1 { advanced.unwrap_or(fixtures::HEAD) } else { fixtures::HEAD },
                ci: Ci::Failed,
                ..fixtures::open_pull()
            }),
            Op::Read(Read::Checks { commit }) if commit == fixtures::HEAD => {
                Answer::Checks(Box::new([ci_check(b"ci/test", Check::Failed, job)]))
            }
            Op::Read(Read::Checks { .. }) => fixtures::checks(Check::Passed),
            Op::Read(Read::Run { .. }) => Answer::Run(fixtures::failed_run(job.expect("a named job"), Some(1))),
            Op::Read(Read::Commits { before, .. }) => Answer::Commits {
                commits: if before == fixtures::HEAD {
                    Box::new([])
                } else {
                    Box::new([CommitMessage {
                        time: 0,
                        id: fixtures::HEAD,
                        parents: Box::new([]),
                        message: Box::new([]),
                    }])
                },
                more: false,
            },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, files: Box::new([]), changed: 0 }
            }
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected {other:?}"),
        };
        if terminal {
            if let Some(advanced) = advanced {
                let name = run_branch(b"51");
                fixtures::admit_push(&mut d, &name, REPAIR, 1, Some(fixtures::HEAD), advanced);
            }
            if flake {
                verdict_terminal(&mut d, 52, b"test a::t x passed again");
            } else {
                producer_terminal(&mut d, no_change);
            }
        }
        let answered = fixtures::answer(&mut d, call, Ok(answer));
        for request in &answered {
            if let Request::CiRepairHead { task: fixtures::CHANGE, from, head } = request {
                repair_head = Some((*from, *head));
            }
        }
        if let Some(decision) = decision(&d, &answered) {
            return (d, decision, branches, repair_head);
        }
    }
    panic!("empty repair decided")
}

#[test]
fn empty_repairs_rerun_read_jobs_only_on_a_forge_that_writes_reruns() {
    for (kind, no_change, job) in [
        (Kind::Forgejo, true, Some(ATTEMPT)),
        (Kind::GitHub, true, Some(ATTEMPT)),
        (Kind::Forgejo, false, Some(ATTEMPT)),
        (Kind::GitHub, false, Some(ATTEMPT)),
        (Kind::Forgejo, true, None),
    ] {
        let (d, decision, _, _) = checked_repair(kind, false, no_change, false, change::Repair::Ci, None, job);
        let row = d.change(fixtures::CHANGE).expect("change");
        assert!(row.delegate_words.is_none());
        assert!(
            row.result
                .repairs
                .bytes
                .ends_with(b"successful repair task 52: changed nothing (no change): Nothing applies")
        );
        if kind == Kind::Forgejo && job.is_some() {
            assert_eq!(decision, change::Decision::Effect(change::Effect::Rerun { head: fixtures::HEAD }));
            assert_eq!(row.change.state, change::State::Checking { head: fixtures::HEAD });
            assert_eq!(row.change.repairs, 1);
            assert_eq!(
                d.entries.get(&row.pending.expect("entry")).expect("entry").entry.effect.write,
                Write::Rerun { attempt: ATTEMPT }
            );
            assert_eq!(
                row.effect_account.as_ref().expect("account").words.as_ref(),
                b"ran job 41 of ci/test again at 030303030303: a repair changed nothing"
            );
            assert_eq!(row.ci_recheck, Some(CiRecheck { job: ATTEMPT, taken: None, semantic: false }));
        } else {
            assert_eq!(decision, change::Decision::Hold(change::Cause::RedStands));
            assert_eq!(row.change.repairs, 1);
            assert_eq!(row.change.updates, 0);
            assert!(row.pending.is_none());
            assert!(row.ci_recheck.is_none());
            assert_eq!(row.producer_failure.as_deref(), Some(UNCHECKED));
        }
    }
}

#[test]
fn rerun_job_prefers_runner_then_requires_a_read_job_at_this_head() {
    let attempt = JobAttempt { head: fixtures::HEAD, run: 7, job: 41, attempt: 1 };
    let check = Status {
        at: Time::ZERO,
        context: b"ci/test".as_slice().into(),
        check: Check::Failed,
        description: Box::new([]),
        url: Box::new([]),
        job: Some(attempt),
    };
    let mut failed = change_ci::Failed::new(Box::new([
        check.clone(),
        Status { job: Some(JobAttempt { job: 42, ..attempt }), ..check.clone() },
    ]));
    assert_eq!(failed.next(fixtures::HEAD), Some(Read::Run { run: 7 }));
    assert_eq!(failed.job(fixtures::HEAD), None, "an unread job cannot run again");
    let mut run = fixtures::failed_run(attempt, Some(1));
    let runner = fixtures::failed_run(JobAttempt { job: 42, ..attempt }, Some(0));
    run.jobs =
        Box::new([run.jobs.first().expect("workflow job").clone(), runner.jobs.first().expect("runner job").clone()]);
    failed.read(7, Ok(Answer::Run(run)));
    assert_eq!(failed.job(fixtures::HEAD), Some(JobAttempt { job: 42, ..attempt }));
    for mismatch in 0_u32..5 {
        let mut failed = change_ci::Failed::new(Box::new([check.clone()]));
        assert_eq!(failed.next(fixtures::HEAD), Some(Read::Run { run: 7 }));
        let mut run = fixtures::failed_run(attempt, Some(1));
        match mismatch {
            0 => {}
            1 => run.commit = fixtures::BASE,
            2 => run.id = 8,
            3 => run.jobs.first_mut().expect("job").id = 42,
            4 => run.jobs.first_mut().expect("job").attempt = 2,
            _ => unreachable!("five identity cases"),
        }
        failed.read(7, Ok(Answer::Run(run)));
        assert_eq!(failed.job(fixtures::HEAD), if mismatch == 0 { Some(attempt) } else { None });
        assert_eq!(failed.job(fixtures::BASE), None, "a pin at another head cannot run again");
    }
}

#[test]
fn a_repair_terminal_during_ci_gathering_reads_its_branch_after_the_end() {
    let (_, decision, branches) = checked(Kind::Forgejo, true, true);
    assert_eq!(decision, change::Decision::Effect(change::Effect::Rerun { head: fixtures::HEAD }));
    assert_eq!(branches, 2, "the empty-repair decision uses a branch read after its terminal");
}

#[test]
fn a_flake_terminal_during_gathering_uses_the_post_terminal_branch() {
    let advanced = [9; 32];
    let why = change::Repair::LandingAt { gate: 0, candidate: fixtures::HEAD, settled: None, below: None };
    let (d, decision, branches, _) =
        checked_repair(Kind::Forgejo, true, false, true, why, Some(advanced), Some(ATTEMPT));
    assert_eq!(branches, 2, "flake verdicts require a branch read sent after the end");
    assert_eq!(d.change(fixtures::CHANGE).unwrap().change.last_head, Some(advanced));
    assert!(!matches!(decision, change::Decision::Hold(_)));
}

#[test]
fn a_review_repair_delivery_during_gathering_reads_its_branch_after_the_end() {
    for why in [change::Repair::Gate(1), change::Repair::Review { head: fixtures::HEAD }] {
        let advanced = [9; 32];
        let (d, decision, branches, _) =
            checked_repair(Kind::Forgejo, true, false, false, why.clone(), Some(advanced), Some(ATTEMPT));
        assert_eq!(branches, 2, "{why:?}: a delivery needs a branch read after its terminal");
        assert_eq!(d.change(fixtures::CHANGE).expect("delivered change").change.last_head, Some(advanced));
        assert_ne!(decision, change::Decision::Hold(change::Cause::Failed));
    }
}

#[test]
fn a_ci_repair_names_the_failed_and_repaired_heads() {
    const REPAIRED_HEAD: [u8; 32] = [9; 32];
    for (why, expected) in [
        (change::Repair::Ci, Some((fixtures::HEAD, REPAIRED_HEAD))),
        (change::Repair::Review { head: fixtures::HEAD }, None),
    ] {
        let (_, _, _, evidence) =
            checked_repair(Kind::Forgejo, true, false, false, why, Some(REPAIRED_HEAD), Some(ATTEMPT));
        assert_eq!(evidence, expected);
    }
}

// Read the hot row written by the deciding step, not just the live projection.
fn decision(d: &Domain, requests: &[Request]) -> Option<change::Decision> {
    let mut decided = None;
    let mut kept = None;
    for request in requests {
        if let Request::ChangeDecision { decision, .. } = request {
            decided = Some(decision.clone());
        } else if let Request::ReplayJudgement { replay, .. } = request {
            decided = Some(change::Decision::ReplayJudgement(*replay));
        }
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request
            && row.task == fixtures::CHANGE
        {
            kept = Some(row);
        }
    }
    let decision = decided?;
    if let Some(saved) = kept {
        assert_eq!(saved.ci_recheck, d.change(fixtures::CHANGE).unwrap().ci_recheck);
    } else {
        assert!(d.change(fixtures::CHANGE).unwrap().ci_recheck.is_none(), "the deciding step saves the recheck");
    }
    Some(decision)
}

fn restored(d: &Domain) -> Domain {
    let mut next = connected(Kind::Forgejo);
    let (cold, hot) = d.change(fixtures::CHANGE).unwrap().clone().split();
    outputs(&mut next, Event::Restore { record: Stored::ChangeCold(Box::new(cold)) });
    outputs(&mut next, Event::Restore { record: Stored::ChangeHot(Box::new(hot)) });
    outputs(&mut next, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut next, Event::CatchUp);
    next
}

fn settle_rerun(d: &mut Domain, attempt: JobAttempt, result: Result<Answer, Error>) {
    let entry = d.change(fixtures::CHANGE).unwrap().pending.expect("kept rerun");
    outputs(d, Event::Committed { entry });
    let (mut call, mut op) = fixtures::next_call(d);
    if let Op::Read(Read::Items { .. }) = op {
        fixtures::answer(d, call, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
        (call, op) = fixtures::next_call(d);
    }
    assert_eq!(op, Op::Write(Write::Rerun { attempt }));
    fixtures::answer(d, call, result);
    assert!(d.change(fixtures::CHANGE).unwrap().pending.is_none());
}

fn read_ci(d: &mut Domain, head: [u8; 32], ci: Ci, checks: &[Status], run: &Run) -> change::Decision {
    read_ci_step(d, fixtures::change_step(), head, ci, checks, run)
}

fn read_ci_step(
    d: &mut Domain,
    event: Event,
    head: [u8; 32],
    ci: Ci,
    checks: &[Status],
    run: &Run,
) -> change::Decision {
    let mut answered = outputs(d, event);
    for _ in 0_u32..24 {
        if let Some(decision) = decision(d, &answered) {
            return decision;
        }
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { head })
            }
            Op::Read(Read::Pull { .. }) => {
                Answer::Pull(skein_forge::api::Pull { commit: head, ci, ..fixtures::open_pull() })
            }
            Op::Read(Read::Checks { commit }) if commit == head => Answer::Checks(checks.into()),
            Op::Read(Read::Checks { .. }) => fixtures::checks(Check::Passed),
            Op::Read(Read::Run { run: id }) if id == ATTEMPT.run => Answer::Run(run.clone()),
            Op::Read(Read::Commits { before, .. }) => Answer::Commits {
                commits: if before == head {
                    Box::new([])
                } else {
                    Box::new([CommitMessage { time: 0, id: head, parents: Box::new([]), message: Box::new([]) }])
                },
                more: false,
            },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, files: Box::new([]), changed: 0 }
            }
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected {other:?}"),
        };
        answered = fixtures::answer(d, call, Ok(answer));
    }
    panic!("CI recheck decided")
}

#[test]
fn a_restarted_recheck_waits_for_its_later_ended_attempt_then_holds_and_releases() {
    let (mut d, _, _) = checked(Kind::Forgejo, false, true);
    settle_rerun(&mut d, ATTEMPT, Ok(Answer::Done));
    let mut d = restored(&d);
    let later = JobAttempt { attempt: 2, ..ATTEMPT };
    let old = fixtures::failed_run(ATTEMPT, Some(1));
    let ended = fixtures::failed_run(later, Some(1));
    let mut running = ended.clone();
    running.jobs[0].state = RunState::Running;
    let wrong = fixtures::failed_run(JobAttempt { job: 42, ..later }, Some(1));
    for (link, run) in [(ATTEMPT, &old), (ATTEMPT, &ended), (later, &running), (later, &wrong)] {
        let checks = [ci_check(b"ci/test", Check::Failed, Some(link))];
        let decision = read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, run);
        assert!(matches!(decision, change::Decision::Wait { until: Some(_) }), "{link:?}: {decision:?}");
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.change.state, change::State::Checking { head: fixtures::HEAD });
        assert_eq!(row.ci_recheck, Some(CiRecheck { job: ATTEMPT, taken: None, semantic: false }));
        assert_eq!((row.change.repairs, row.change.updates), (1, 0));
        assert!(row.pending.is_none(), "no second write after restart");
    }
    let checks = [
        ci_check(b"ci/test", Check::Failed, Some(later)),
        ci_check(b"ci/lint", Check::Failed, None),
        ci_check(b"ci/build", Check::Passed, None),
    ];
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::Hold(change::Cause::RedStands)
    );
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.ci_recheck, Some(CiRecheck { job: ATTEMPT, taken: Some(2), semantic: false }));
    assert_eq!(
        row.change.state,
        change::State::Held {
            was: Box::new(change::State::Repairing { requested: false, why: change::Repair::Ci }),
            hold: change::Hold {
                judged: Some(change::Judged { head: fixtures::HEAD, spec: row.spec_revision }),
                ..change::Hold::new(change::Cause::RedStands, env().wall)
            },
        }
    );
    assert_eq!(row.change.repairs, 1);
    let original = row.producer_failure.clone();
    assert_eq!(row.producer_failure.as_deref(), Some(b"its red at 030303030303 stands: repair task 52 changed nothing, and the same content failed again: ci/test, ci/lint; amend this change to ask a fresh repair, measure it again, or cancel it".as_slice()));

    let mut released = restored(&d);
    let release = TaskRelease { revision: 3, at: env().wall, measure: false };
    outputs(&mut released, Event::ReleaseChange { task: fixtures::CHANGE, release: Some(release.clone()) });
    let mut released = restored(&released);
    assert!(outputs(&mut released, Event::ReleaseChange { task: fixtures::CHANGE, release: Some(release) }).is_empty());
    assert_eq!(
        read_ci(&mut released, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::ReplayJudgement(change::Replay::RedStands { head: fixtures::HEAD })
    );
    let row = released.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    assert!(row.pending.is_none());
    assert_eq!(row.ci_recheck, Some(CiRecheck { job: ATTEMPT, taken: Some(2), semantic: false }));
    let change::State::Held { hold, .. } = &row.change.state else { panic!("red stands again") };
    assert_eq!(hold.cause, change::Cause::RedStands);
    assert_eq!(hold.judged, Some(change::Judged { head: fixtures::HEAD, spec: row.spec_revision }));
    assert!(hold.words.is_empty());
    assert_eq!(row.producer_failure, original);

    let passed = [ci_check(b"ci/test", Check::Passed, Some(later))];
    let mut green = ended;
    green.conclusion = Some(Conclusion::Success);
    green.jobs[0].conclusion = Some(Conclusion::Success);
    assert_eq!(read_ci(&mut d, fixtures::HEAD, Ci::Passed, &passed, &green), change::Decision::EndHold);
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    assert!(row.producer_failure.is_none());
    assert!(!matches!(row.change.state, change::State::Held { .. }));
}

#[test]
fn a_measured_release_rechecks_once_across_restart_and_judges_its_new_failures() {
    let (mut d, _, _) = checked(Kind::Forgejo, false, true);
    settle_rerun(&mut d, ATTEMPT, Ok(Answer::Done));
    let second = JobAttempt { attempt: 2, ..ATTEMPT };
    let checks = [ci_check(b"ci/old", Check::Failed, Some(second))];
    let ended = fixtures::failed_run(second, Some(1));
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::Hold(change::Cause::RedStands)
    );

    let release = TaskRelease { revision: 3, at: env().wall, measure: true };
    outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: Some(release.clone()) });
    let mut d = restored(&d);
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::Effect(change::Effect::Rerun { head: fixtures::HEAD })
    );
    settle_rerun(&mut d, second, Ok(Answer::Done));
    let mut d = restored(&d);
    assert!(outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: Some(release) }).is_empty());
    assert!(matches!(read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended), change::Decision::Wait { .. }));
    assert_eq!(
        d.change(fixtures::CHANGE).unwrap().ci_recheck,
        Some(CiRecheck { job: second, taken: None, semantic: false })
    );

    let third = JobAttempt { attempt: 3, ..ATTEMPT };
    let fresh = [ci_check(b"ci/new", Check::Failed, Some(third))];
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &fresh, &fixtures::failed_run(third, Some(1))),
        change::Decision::Hold(change::Cause::RedStands)
    );
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.ci_recheck, Some(CiRecheck { job: second, taken: Some(3), semantic: false }));
    assert!(row.pending.is_none());
    assert_eq!(row.change.repairs, 1);
    assert!(skein_lib::bytes::find(row.producer_failure.as_ref().unwrap(), b"failed again: ci/new;").is_some());
}

#[test]
fn a_semantic_recheck_keeps_its_reason_for_an_amended_release_after_restart() {
    let (mut d, _, _, _) =
        checked_repair(Kind::Forgejo, false, true, false, change::Repair::Semantic, None, Some(ATTEMPT));
    assert!(d.change(fixtures::CHANGE).unwrap().ci_recheck.unwrap().semantic);
    settle_rerun(&mut d, ATTEMPT, Ok(Answer::Done));
    let second = JobAttempt { attempt: 2, ..ATTEMPT };
    let checks = [ci_check(b"ci/test", Check::Failed, Some(second))];
    let ended = fixtures::failed_run(second, Some(1));
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::Hold(change::Cause::RedStands)
    );

    let mut d = restored(&d);
    let revised = d.change(fixtures::CHANGE).unwrap().spec_revision + 1;
    d.refresh_spec_revision(fixtures::CHANGE, revised, &mut Queue::uncapped());
    outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &ended),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::Semantic))
    );
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.repairs, 2);
    assert!(row.ci_recheck.is_none());
}

#[test]
fn a_green_measurement_goes_on_and_ending_or_moving_clears_the_record() {
    let (mut d, _, _) = checked(Kind::Forgejo, false, true);
    settle_rerun(&mut d, ATTEMPT, Ok(Answer::Done));
    let later = JobAttempt { attempt: 2, ..ATTEMPT };
    let mut run = fixtures::failed_run(later, None);
    run.conclusion = Some(Conclusion::Success);
    run.jobs[0].conclusion = Some(Conclusion::Success);
    let passed = [ci_check(b"ci/test", Check::Passed, Some(later))];
    assert_eq!(read_ci(&mut d, fixtures::HEAD, Ci::Passed, &passed, &run), change::Decision::Ready);
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.last_head, Some(fixtures::HEAD));
    assert_eq!(row.change.repairs, 1);
    assert_eq!(row.ci_recheck, Some(CiRecheck { job: ATTEMPT, taken: Some(2), semantic: false }));

    let mut moved = restored(&d);
    assert_eq!(read_ci(&mut moved, [9; 32], Ci::Passed, &[], &run), change::Decision::Hold(change::Cause::BranchMoved));
    assert!(moved.change(fixtures::CHANGE).unwrap().ci_recheck.is_none());

    let mut repaired = restored(&d);
    outputs(
        &mut repaired,
        Event::Delegated {
            task: fixtures::CHANGE,
            child: REPAIR + 1,
            kind: change::Delegate::Repair(change::Repair::Ci),
            close_at: None,
            recipe: None,
        },
    );
    assert!(repaired.change(fixtures::CHANGE).unwrap().ci_recheck.is_none());

    // The cancellation path also clears the kept measurement, with no head move.
    let mut cancel = fixtures::change_step();
    let Event::StepChange { heard, .. } = &mut cancel else { unreachable!("change step") };
    heard.cancelled = true;
    assert_eq!(read_ci_step(&mut d, cancel, fixtures::HEAD, Ci::Passed, &passed, &run), change::Decision::Cancel);
    assert_eq!(d.change(fixtures::CHANGE).unwrap().change.state, change::State::Ended);
    assert!(d.change(fixtures::CHANGE).unwrap().ci_recheck.is_none());
}

#[test]
fn runner_failure_after_a_recheck_keeps_the_runner_path() {
    let (mut d, _, _) = checked(Kind::Forgejo, false, true);
    settle_rerun(&mut d, ATTEMPT, Ok(Answer::Done));
    let later = JobAttempt { attempt: 2, ..ATTEMPT };
    d.changes.get_mut(&fixtures::CHANGE).unwrap().runner_ci = Some(RunnerCi::Counting { attempts: Box::new([later]) });
    let checking = [ci_check(b"ci/test", Check::Failed, Some(later))];
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checking, &fixtures::failed_run(later, Some(0))),
        change::Decision::Effect(change::Effect::Rerun { head: fixtures::HEAD })
    );
    assert_eq!(
        d.change(fixtures::CHANGE).unwrap().ci_recheck,
        Some(CiRecheck { job: ATTEMPT, taken: Some(2), semantic: false })
    );
    settle_rerun(&mut d, later, Ok(Answer::Done));
    let last = JobAttempt { attempt: 3, ..ATTEMPT };
    let checking = [ci_check(b"ci/test", Check::Failed, Some(last))];
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checking, &fixtures::failed_run(last, Some(0))),
        change::Decision::Hold(change::Cause::Runner)
    );
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    assert!(matches!(row.runner_ci, Some(RunnerCi::Held { .. })));
}

#[test]
fn a_refused_recheck_write_holds_instead_of_waiting_for_an_attempt() {
    let (mut d, _, _) = checked(Kind::Forgejo, false, true);
    settle_rerun(&mut d, ATTEMPT, Err(Error::Refused));
    let checks = [ci_check(b"ci/test", Check::Failed, Some(ATTEMPT))];
    assert_eq!(
        read_ci(&mut d, fixtures::HEAD, Ci::Failed, &checks, &fixtures::failed_run(ATTEMPT, Some(1))),
        change::Decision::Hold(change::Cause::RedStands)
    );
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.repairs, 1);
    assert_eq!(row.producer_failure.as_deref(), Some(UNCHECKED));

    let passed = [ci_check(b"ci/test", Check::Passed, None)];
    let old = fixtures::failed_run(ATTEMPT, Some(1));
    assert_eq!(read_ci(&mut d, fixtures::HEAD, Ci::Passed, &passed, &old), change::Decision::EndHold);
    assert_eq!(read_ci(&mut d, fixtures::HEAD, Ci::Passed, &passed, &old), change::Decision::Ready);
}

use super::amended_review as rounds;

const OTHER_CHILD: u64 = 84;
const DESCENDANT: [u8; 32] = [10; 32];

fn final_repair() -> Domain {
    use rounds::{FINAL_REPAIR, REVIEWER, ROUND_ONE, Snapshot};
    let mut d = rounds::capped(ROUND_ONE);
    rounds::start_review(&mut d, fixtures::HEAD, REVIEWER);
    outputs(&mut d, rounds::verdict(REVIEWER, change::Status::Failed));
    start_final_repair(&mut d, FINAL_REPAIR, &Snapshot::green(fixtures::HEAD));
    d
}

fn start_final_repair(d: &mut Domain, child: u64, facts: &rounds::Snapshot) {
    let why = rounds::repair();
    assert_eq!(rounds::decide(d, facts), change::Decision::Delegate(why.clone()));
    rounds::admitted(d, child, why);
}

pub(super) fn repair_terminal(child: u64, failed: bool, cancelled: bool) -> Event {
    Event::DelegateResult {
        task: fixtures::CHANGE,
        child,
        ended_at: None,
        status: if failed || cancelled { change::Status::Failed } else { change::Status::Passed },
        review_verdict: false,
        no_change: false,
        flake: false,
        no_test: false,
        failed,
        lost: false,
        cancelled,
        words: rounds::DELIVERY.into(),
    }
}

pub(super) fn pushed(d: &mut Domain, child: u64, before: [u8; 32], after: [u8; 32]) {
    fixtures::admit_push(d, &run_branch(b"51"), child, 1, Some(before), after);
}

fn repair_finished(d: &Domain, head: [u8; 32]) -> bool {
    let row = rounds::saved(d);
    row.change.review_finished(rounds::named(), row.spec_revision, head)
}

#[test]
fn a_restarted_final_repair_waits_for_exact_push_readback() {
    use rounds::{FINAL_REPAIR, REPAIRED, Snapshot};
    let mut d = final_repair();
    pushed(&mut d, FINAL_REPAIR, fixtures::HEAD, REPAIRED);
    outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
    let mut d = rounds::restart(&d);
    let row = rounds::saved(&d);
    assert_eq!(row.delegate, Some((FINAL_REPAIR, rounds::repair())));
    assert_eq!(row.delegate_head, Some(fixtures::HEAD));
    assert_eq!(row.delegate_status, change::Status::Passed);
    assert!(!repair_finished(&d, fixtures::HEAD));
    outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
    let _next = rounds::decide(&mut d, &Snapshot::green(REPAIRED));
    let row = rounds::saved(&d);
    assert_eq!((rounds::spent(&d), row.change.repairs), (rounds::ROUND_ONE, 1));
    assert_eq!(row.change.last_head, Some(REPAIRED));
    assert_eq!(row.delegate, None);
    assert!(repair_finished(&d, REPAIRED));
    assert_eq!(row.repair_tasks.as_ref(), &[FINAL_REPAIR]);
    assert_eq!(row.verdicts.first().unwrap().status, change::Status::Failed);
    assert!(row.result.reviews.bytes.starts_with(b"changes requested at "));
    assert!(row.result.repairs.bytes.ends_with(rounds::DELIVERY));
}

#[test]
fn a_branch_read_in_flight_at_terminal_is_not_repair_proof() {
    use rounds::{FINAL_REPAIR, REPAIRED, Snapshot};
    let mut d = final_repair();
    fixtures::step_change(&mut d);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: rounds::saved(&d).branch.clone() }));
    pushed(&mut d, FINAL_REPAIR, fixtures::HEAD, REPAIRED);
    outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
    fixtures::answer(&mut d, call, Ok(Answer::Commit(REPAIRED)));
    let (fresh, _) = read_until_second_branch(&mut d, &Snapshot::green(REPAIRED));
    assert_ne!(fresh, call);
    assert!(!repair_finished(&d, REPAIRED));
    fixtures::answer(&mut d, fresh, Ok(Answer::Commit(REPAIRED)));
    let _next = rounds::finish_reads(&mut d, &Snapshot::green(REPAIRED));
    assert!(repair_finished(&d, REPAIRED));
    assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
}

fn read_until_second_branch(d: &mut Domain, facts: &rounds::Snapshot) -> (Token, u32) {
    for reads in 0..rounds::SNAPSHOT_READS {
        let (call, op) = fixtures::next_call(d);
        if let Op::Read(Read::Branch { branch }) = &op
            && branch == &rounds::saved(d).branch
        {
            return (call, reads);
        }
        fixtures::answer(d, call, Ok(facts.answer(op)));
    }
    panic!("a new branch read follows the repair terminal")
}

fn park_review_snapshot(d: &mut Domain, facts: &rounds::Snapshot) {
    fixtures::step_change(d);
    for _ in 0..rounds::SNAPSHOT_READS {
        let (call, op) = fixtures::next_call(d);
        let mut gathered = Queue::uncapped();
        crate::step(
            d,
            &env(),
            Event::Client(skein_forge_client::Event::Answered {
                call,
                free: 0,
                rate: None,
                cost: 1,
                result: Ok(facts.answer(op)),
            }),
            &mut gathered,
        );
        d.reclaim();
        for request in &gathered {
            if let Request::JudgeChange { task: fixtures::CHANGE } = request {
                return;
            }
        }
    }
    panic!("a gathered snapshot awaits its judge")
}

#[test]
fn a_parked_preterminal_snapshot_cannot_finish_the_final_repair() {
    use rounds::{FINAL_REPAIR, REPAIRED, Snapshot};
    let mut d = final_repair();
    pushed(&mut d, FINAL_REPAIR, fixtures::HEAD, REPAIRED);
    let snapshot = Snapshot::green(REPAIRED);
    park_review_snapshot(&mut d, &snapshot);
    outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
    d.judge_change(&env(), fixtures::CHANGE, jig_domain_contract::settings::Budgets::On, &mut Queue::uncapped());
    assert!(!repair_finished(&d, REPAIRED));
    let (_, earlier_reads) = read_until_second_branch(&mut d, &snapshot);
    assert_eq!(earlier_reads, 0, "the already parked gather restarts with a branch read");
}

#[test]
fn only_the_successful_final_repair_childs_exact_new_tip_can_finish() {
    use rounds::{FINAL_REPAIR, REPAIRED, Snapshot};
    const NO_PUSH: &[(u64, [u8; 32], [u8; 32])] = &[];
    const CHILD_PUSH: &[(u64, [u8; 32], [u8; 32])] = &[(FINAL_REPAIR, fixtures::HEAD, REPAIRED)];
    const OTHER_PUSH: &[(u64, [u8; 32], [u8; 32])] = &[(OTHER_CHILD, fixtures::HEAD, REPAIRED)];
    const DESCENDANT_PUSH: &[(u64, [u8; 32], [u8; 32])] =
        &[(FINAL_REPAIR, fixtures::HEAD, REPAIRED), (OTHER_CHILD, REPAIRED, DESCENDANT)];
    for (writes, tip, failed, cancelled) in [
        (NO_PUSH, fixtures::HEAD, false, false),
        (OTHER_PUSH, REPAIRED, false, false),
        (DESCENDANT_PUSH, DESCENDANT, false, false),
        (CHILD_PUSH, REPAIRED, true, false),
        (CHILD_PUSH, REPAIRED, false, true),
    ] {
        let mut d = final_repair();
        for (writer, before, after) in writes {
            pushed(&mut d, *writer, *before, *after);
        }
        outputs(&mut d, repair_terminal(FINAL_REPAIR, failed, cancelled));
        assert_eq!(rounds::decide(&mut d, &Snapshot::green(tip)), change::Decision::Hold(change::Cause::Failed));
        let row = rounds::saved(&d);
        assert_eq!(row.delegate, Some((FINAL_REPAIR, rounds::repair())));
        assert_eq!(row.change.last_head, Some(fixtures::HEAD));
        assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
        assert!(!repair_finished(&d, tip));
    }
}

#[test]
fn releases_retry_only_the_final_repair_until_its_allowance_is_spent() {
    use rounds::{FINAL_REPAIR, Snapshot};
    let mut d = final_repair();
    let snapshot = Snapshot::green(fixtures::HEAD);
    let bound = env().limits.change_policy.repairs;
    let mut child = FINAL_REPAIR;
    for retry in 1..bound {
        outputs(&mut d, repair_terminal(child, false, false));
        assert_eq!(rounds::decide(&mut d, &snapshot), change::Decision::Hold(change::Cause::Failed));
        outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
        child = FINAL_REPAIR + u64::from(retry);
        start_final_repair(&mut d, child, &snapshot);
        assert_eq!(rounds::saved(&d).delegate, Some((child, rounds::repair())));
    }
    outputs(&mut d, repair_terminal(child, false, false));
    assert_eq!(rounds::decide(&mut d, &snapshot), change::Decision::Hold(change::Cause::Failed));
    for _ in 0..rounds::TWO_ROUNDS {
        outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
        assert_eq!(rounds::decide(&mut d, &snapshot), change::Decision::Hold(change::Cause::Repairs));
    }
    let row = rounds::saved(&d);
    assert_eq!(row.change.repairs, bound);
    assert_eq!(row.repair_tasks.last().copied(), Some(child));
    assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
}

#[test]
fn a_final_repair_ending_after_an_amendment_does_not_finish() {
    use rounds::{FINAL_REPAIR, REPAIRED, Snapshot};
    let mut d = final_repair();
    d.refresh_spec_revision(fixtures::CHANGE, 1, &mut Queue::uncapped());
    pushed(&mut d, FINAL_REPAIR, fixtures::HEAD, REPAIRED);
    outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
    assert_eq!(rounds::decide(&mut d, &Snapshot::green(REPAIRED)), change::Decision::Hold(change::Cause::Failed));
    let row = rounds::saved(&d);
    assert_eq!(row.change.last_head, Some(REPAIRED));
    assert_eq!(row.repair_tasks.as_ref(), &[FINAL_REPAIR]);
    assert_eq!(row.delegate, None);
    assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
    assert!(!repair_finished(&d, REPAIRED));
}

#[test]
fn a_clean_update_and_restart_keep_findings_for_the_producer_recipe() {
    use rounds::{FINAL_REPAIR, REPAIRED, REVIEWER, ROUND_ONE, Snapshot};
    let mut d = rounds::capped(ROUND_ONE);
    let head = fixtures::HEAD;
    d.changes.get_mut(&fixtures::CHANGE).unwrap().checks =
        Some(HeadChecks { head, finish: FinishCheck::Passed, base: Some([7; 32]) });
    rounds::start_review(&mut d, head, REVIEWER);
    outputs(&mut d, rounds::verdict(REVIEWER, change::Status::Failed));
    let behind = Snapshot { updated: false, ..Snapshot::green(head) };
    assert_eq!(
        rounds::decide(&mut d, &behind),
        change::Decision::Effect(change::Effect::Update { head, base: fixtures::BASE })
    );
    let entry = rounds::saved(&d).pending.expect("clean update entry");
    let update = skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Updated(REPAIRED), found: false };
    domain::writes::outbox::outcome(&mut d, fixtures::CHANGE, entry, update, &mut Queue::uncapped());
    domain::change_outcome(&mut d, &env(), entry, update, &mut Queue::uncapped());
    let mut d = rounds::restart(&d);
    start_final_repair(&mut d, FINAL_REPAIR, &Snapshot::green(REPAIRED));
    let row = rounds::saved(&d);
    assert_eq!(row.change.last_head, Some(REPAIRED));
    assert_eq!(row.checks, Some(HeadChecks { head: REPAIRED, finish: FinishCheck::NotRun, base: None }));
    assert_eq!(row.final_review_head(rounds::named()), Some(head));
    assert_eq!(row.delegate_head, Some(REPAIRED));
    assert_eq!(row.child_recipe(FINAL_REPAIR), Some(b"implement".as_slice()));
    assert_eq!((rounds::spent(&d), row.change.repairs, row.change.updates), (ROUND_ONE, 1, 1));
    let pull = row.pull.expect("repair pull");
    let owner = ci_brief::planned_read(
        &mut d,
        BriefSource::Reviews {
            item: BriefItem { repository: REPO.repository, number: pull },
            head: BriefCommit(REPAIRED),
        },
        4608,
    );
    assert!(brief::brief_answer(
        &mut d,
        owner,
        Ok(Answer::Reviews { reviews: Box::default(), more: false, cut: false }),
        LIMITS.client.rows,
        env().now,
        &mut Queue::uncapped()
    ));
    let brief = ci_brief::take(&mut d);
    assert!(skein_lib::bytes::find(&brief, rounds::FINDINGS).is_some());
}

pub(in crate::tests) fn completed(approved: bool) -> (Domain, [u8; 32]) {
    use rounds::{FINAL_REPAIR, REPAIRED, REVIEWER, ROUND_ONE, Snapshot};
    if approved {
        let mut d = rounds::capped(ROUND_ONE);
        let head = fixtures::HEAD;
        rounds::start_review(&mut d, head, REVIEWER);
        outputs(&mut d, rounds::verdict(REVIEWER, change::Status::Passed));
        (d, head)
    } else {
        let mut d = final_repair();
        pushed(&mut d, FINAL_REPAIR, fixtures::HEAD, REPAIRED);
        outputs(&mut d, repair_terminal(FINAL_REPAIR, false, false));
        rounds::decide(&mut d, &Snapshot::green(REPAIRED));
        (d, REPAIRED)
    }
}

pub(in crate::tests) fn ordinary_ci_repair(d: &mut Domain, head: [u8; 32]) -> [u8; 32] {
    use rounds::Snapshot;
    let red = Snapshot { ci: false, ..Snapshot::green(head) };
    let kind = change::Delegate::Repair(change::Repair::Ci);
    assert_eq!(rounds::decide(d, &red), change::Decision::Delegate(kind.clone()));
    rounds::admitted(d, OTHER_CHILD, kind);
    pushed(d, OTHER_CHILD, head, DESCENDANT);
    outputs(d, repair_terminal(OTHER_CHILD, false, false));
    assert_eq!(rounds::decide(d, &Snapshot::green(DESCENDANT)), change::Decision::Ready);
    DESCENDANT
}

#[test]
fn ordinary_ci_repairs_keep_both_forms_of_review_completion() {
    for (approval, repairs) in [(true, 1), (false, 2)] {
        let (mut d, head) = completed(approval);
        let newer = ordinary_ci_repair(&mut d, head);
        assert!(repair_finished(&d, newer));
        assert!(!repair_finished(&d, head));
        let row = rounds::saved(&d);
        assert_eq!(row.repair_tasks.last().copied(), Some(OTHER_CHILD));
        assert_eq!((rounds::spent(&d), row.change.repairs), (rounds::ROUND_ONE, repairs));
    }
}

#[test]
fn releasing_onto_an_outside_head_invalidates_both_forms_of_completion() {
    use rounds::Snapshot;
    for approval in [true, false] {
        let (mut d, _) = completed(approval);
        let outside = Snapshot::green(DESCENDANT);
        let row = rounds::saved(&d);
        let mut evidence = standing::fixture().1;
        evidence.prior = row.change.clone();
        evidence.head = row.change.last_head;
        evidence.gates = row.verdicts.clone();
        let prior = evidence.head.unwrap();
        assert_eq!(d.judge_landing(5, 5, 0, fixtures::CHANGE, prior, &evidence, (&[], None)), Some(JudgeVerdict::Met));
        let hint = skein_forge::api::Hint {
            repository: row.repository,
            change: skein_forge::api::Change::Branch(row.branch.clone()),
            key: None,
        };
        outputs(&mut d, Event::Client(skein_forge_client::Event::Hint { hint }));
        assert_eq!(rounds::decide(&mut d, &outside), change::Decision::Hold(change::Cause::BranchMoved));
        outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
        assert_eq!(rounds::decide(&mut d, &outside), change::Decision::Hold(change::Cause::Failed));
        let row = rounds::saved(&d);
        assert_eq!(row.change.last_head, Some(DESCENDANT));
        assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
        assert!(!repair_finished(&d, DESCENDANT));
        assert_eq!(row.delegate, None);
        assert_eq!(d.judge_landing(5, 5, 0, fixtures::CHANGE, prior, &evidence, (&[], None)), Some(JudgeVerdict::Wait));
        evidence.prior = row.change.clone();
        evidence.head = Some(DESCENDANT);
        assert_eq!(
            d.judge_landing(5, 5, 0, fixtures::CHANGE, DESCENDANT, &evidence, (&[], None)),
            Some(JudgeVerdict::Wait)
        );
    }
}
