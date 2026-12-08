//! The source and the checked head of a prepared landing are distinct.
use super::*;
use fixtures::{BASE, CHANGE, answer, next_call, opening_row, step_change};
use skein_forge::api::{Answer, Commit, CommitMessage, Error, Op, Read};
use temper_engine_domain_forge_change as c;

const SOURCE: &[u8] = b"temper/7/g7";
const BRANCH: &[u8] = b"temper/7/c51";
const S: Commit = [7; 32];
const P: Commit = [8; 32];
const TIP: Commit = [9; 32];
const CHILD: u64 = 271;

fn fixture() -> Domain {
    let mut d = fixtures::adopted_domain();
    record_tip(&mut d, SOURCE, S);
    let mut row = opening_row();
    row.goal = Some(7);
    row.branch = BRANCH.into();
    row.source = Some(SOURCE.into());
    row.pending = None;
    row.effect = c::EffectResult::None;
    row.delegate_status = c::Status::Unknown;
    row.change.state = c::State::Producing { requested: false };
    row.change.last_head = None;
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, Event::Hold { task: CHANGE, resource: branch_name(REPO, BRANCH), entry: 0, from: None });
    d
}

fn read(d: &mut Domain, op: Read, result: Result<Answer, Error>) -> Box<[Request]> {
    let (call, asked) = next_call(d);
    assert_eq!(asked, Op::Read(op));
    answer(d, call, result)
}

fn branch(d: &mut Domain, name: &[u8], head: Option<Commit>) -> Box<[Request]> {
    let result = match head {
        Some(head) => Ok(Answer::Commit(head)),
        None => Err(Error::Missing),
    };
    read(d, Read::Branch { branch: name.into() }, result)
}

fn decision(requests: &[Request]) -> c::Decision {
    for request in requests {
        if let Request::ChangeDecision { task: CHANGE, decision, .. } = request {
            return decision.clone();
        }
    }
    panic!("no change decision: {requests:?}");
}

fn delegated(d: &mut Domain, kind: c::Delegate) {
    outputs(d, Event::Delegated { task: CHANGE, child: CHILD, kind, close_at: None, recipe: None });
}

fn ended(d: &mut Domain) {
    outputs(
        d,
        Event::DelegateResult {
            task: CHANGE,
            child: CHILD,
            ended_at: None,
            status: c::Status::Passed,
            review_verdict: false,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: Box::new([]),
        },
    );
}

fn record_tip(d: &mut Domain, branch: &[u8], commit: Commit) {
    let name = branch_name(REPO, branch);
    outputs(d, Event::Restore { record: Stored::BranchHead(BranchHead { name, commit, owned: true }) });
}

#[test]
fn prepared_landing_creates_then_pins_before_asking_the_head_job() {
    let mut d = fixture();
    step_change(&mut d);
    branch(&mut d, BRANCH, None);
    branch(&mut d, b"main", Some(BASE));
    assert_eq!(decision(&branch(&mut d, SOURCE, Some(S))), c::Decision::Effect(c::Effect::CreateBranch { head: S }));
    let entry = d.change(CHANGE).unwrap().pending.unwrap();
    let made = skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Branch(S), found: false };
    domain::writes::outbox::outcome(&mut d, CHANGE, entry, made, &mut Queue::uncapped());
    domain::change_outcome(&mut d, &env(), entry, made, &mut Queue::uncapped());
    step_change(&mut d);
    branch(&mut d, BRANCH, Some(S));
    branch(&mut d, b"main", Some(BASE));
    assert_eq!(decision(&branch(&mut d, SOURCE, Some(S))), c::Decision::Delegate(c::Delegate::Head { before: S }));
    let row = d.change(CHANGE).unwrap();
    assert_eq!((row.source_head, row.prepared_base, row.change.last_head), (Some(S), Some(BASE), None));
}

#[test]
fn prepared_landing_validates_parents_before_any_pull_or_ci_read() {
    for (after, parents, valid) in
        [(P, Box::<[Commit]>::from([S]), true), (P, Box::from([BASE]), false), (S, Box::new([]), false)]
    {
        let mut d = fixture();
        let mut row = d.change(CHANGE).unwrap().clone();
        row.source_head = Some(S);
        row.prepared_base = Some(BASE);
        row.change.state = c::State::Producing { requested: true };
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        delegated(&mut d, c::Delegate::Head { before: S });
        record_tip(&mut d, BRANCH, after);
        ended(&mut d);
        step_change(&mut d);
        branch(&mut d, BRANCH, Some(after));
        let base = branch(&mut d, b"main", Some(BASE));
        let requests = if after == S {
            base
        } else {
            read(
                &mut d,
                Read::Commits { before: S, after, page: 1 },
                Ok(Answer::Commits {
                    commits: Box::new([CommitMessage { time: 0, id: after, parents, message: Box::new([]) }]),
                    more: false,
                }),
            )
        };
        let row = d.change(CHANGE).unwrap();
        assert_eq!(row.change.last_head, valid.then_some(P));
        if valid {
            assert_eq!(row.change.state, c::State::Opening { requested: false });
            assert_eq!(decision(&requests), c::Decision::Wait { until: Some(env().wall) });
        } else {
            assert_eq!(decision(&requests), c::Decision::Hold(c::Cause::BranchMoved));
        }
        assert_eq!(row.pull, None);
    }
}

fn open_prepared() -> Domain {
    let mut d = fixture();
    let mut row = d.change(CHANGE).unwrap().clone();
    row.source_head = Some(S);
    row.prepared_base = Some(BASE);
    row.change.last_head = Some(P);
    row.change.state = c::State::Checking { head: P };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    record_tip(&mut d, BRANCH, P);
    d
}

fn gather_source(d: &mut Domain, tip: Commit) -> Box<[Request]> {
    step_change(d);
    branch(d, BRANCH, Some(P));
    branch(d, b"main", Some(BASE));
    read(d, Read::PullFor { head: BRANCH.into(), base: b"main".as_slice().into() }, Err(Error::Missing));
    branch(d, SOURCE, Some(tip))
}

#[test]
fn prepared_source_moves_skip_only_a_whole_plan_only_comparison() {
    for (path, changed, skip) in
        [(b".goal/plan.md".as_slice(), 1, true), (b"src/y.rs", 1, false), (b".goal/plan.md", 2, false)]
    {
        let mut d = open_prepared();
        fixtures::admit_push(&mut d, &branch_name(REPO, SOURCE), 7, 1, Some(S), TIP);
        gather_source(&mut d, TIP);
        let answer = read(
            &mut d,
            Read::Compare { before: S, after: TIP },
            Ok(Answer::Compare {
                base: None,
                before: S,
                after: TIP,
                ahead: 1,
                behind: 0,
                files: Box::new([path.into()]),
                changed,
            }),
        );
        let expected = if skip {
            c::Decision::Wait { until: None }
        } else {
            c::Decision::Delegate(c::Delegate::Head { before: P })
        };
        assert_eq!(decision(&answer), expected);
        assert_eq!(d.change(CHANGE).unwrap().source_head, Some(TIP));
        assert_eq!(d.change(CHANGE).unwrap().change.last_head, Some(P));
        for request in &answer {
            assert!(!matches!(request, Request::Call { op: Op::Read(Read::Checks { .. }), .. }));
        }
    }
}

#[test]
fn an_unrecorded_prepared_source_move_holds_at_the_old_head() {
    let mut d = open_prepared();
    assert_eq!(decision(&gather_source(&mut d, TIP)), c::Decision::Hold(c::Cause::BranchMoved));
    let row = d.change(CHANGE).unwrap();
    assert_eq!((row.source_head, row.change.last_head), (Some(S), Some(P)));
}

#[test]
fn a_prepared_changes_repair_and_resolution_write_under_the_source_hold() {
    let mut d = open_prepared();
    let name = branch_name(REPO, SOURCE);
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: name.clone(),
                task: 7,
                writer: None,
                design_writers: Box::new([]),
                beside: None,
                drift: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Goal,
            }),
        },
    );
    for (kind, start) in [
        (c::Delegate::Repair(c::Repair::Ci), items::Start::Commit(S)),
        (c::Delegate::Resolve { base: BASE }, items::Start::Merge { branch: SOURCE.into(), base: BASE }),
    ] {
        delegated(&mut d, kind);
        let item = d
            .workspace_item(items::Seed {
                project: 5,
                modify: true,
                task: CHILD,
                parent: Some(CHANGE),
                repository: REPO,
                run_branch: b"unused".as_slice().into(),
                saved_branch: None,
            })
            .expect("source writer's item");
        assert_eq!((item.start, item.push.as_deref(), item.holder), (start, Some(SOURCE), Some(7)));
    }
    fixtures::admit_push(&mut d, &name, CHILD, 1, Some(S), TIP);
    ended(&mut d);
    assert_eq!(decision(&gather_source(&mut d, TIP)), c::Decision::Delegate(c::Delegate::Head { before: P }));
    assert_eq!(d.change(CHANGE).expect("prepared row").source_head, Some(TIP));
}

#[test]
fn a_prepared_pull_merged_during_replacement_records_the_source_it_landed() {
    const MERGE: Commit = [10; 32];
    let mut d = open_prepared();
    let mut row = d.change(CHANGE).unwrap().clone();
    row.pull = Some(1);
    row.delegate_head = Some(S);
    row.source_head = Some(TIP);
    row.change.state = c::State::Producing { requested: true };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    delegated(&mut d, c::Delegate::Head { before: P });
    step_change(&mut d);
    branch(&mut d, BRANCH, Some(P));
    branch(&mut d, b"main", Some(BASE));
    let mut pull = fixtures::open_pull();
    pull.head = BRANCH.into();
    pull.commit = P;
    pull.state = skein_forge::api::State::Closed;
    pull.merged = Some(MERGE);
    read(&mut d, Read::Pull { number: 1, ci: false }, Ok(Answer::Pull(pull)));
    let row = d.change(CHANGE).unwrap();
    assert!(matches!(row.change.state, c::State::Landed { merge: MERGE, .. } | c::State::Cleared { merge: MERGE }));
    assert_eq!(row.source_head, Some(S));
}

#[test]
fn a_prepared_final_repair_finishes_only_at_its_new_prepared_head() {
    use super::amended_review as rounds;
    const NEW_PREPARED: Commit = [11; 32];
    const PULL: u64 = 1;
    let mut d = open_prepared();
    standing::without_standing_gate(&mut d, 5);
    let mut row = rounds::saved(&d).clone();
    rounds::record_way(&mut row, rounds::ROUND_ONE);
    row.change.state = c::State::Gating { head: P, asked: Box::new([]) };
    row.pull = Some(PULL);
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    let kind = rounds::review_at(P);
    assert_eq!(step_prepared_review(&mut d, P, S), c::Decision::Delegate(kind.clone()));
    rounds::admitted(&mut d, rounds::REVIEWER, kind);
    outputs(&mut d, rounds::verdict(rounds::REVIEWER, c::Status::Failed));
    let repair = rounds::repair();
    assert_eq!(step_prepared_review(&mut d, P, S), c::Decision::Delegate(repair.clone()));
    rounds::admitted(&mut d, rounds::FINAL_REPAIR, repair);
    assert_eq!(rounds::saved(&d).delegate_head, Some(S));
    fixtures::admit_push(&mut d, &branch_name(REPO, SOURCE), rounds::FINAL_REPAIR, 1, Some(S), TIP);
    outputs(&mut d, empty_repair::repair_terminal(rounds::FINAL_REPAIR, false, false));
    assert_eq!(step_prepared_review(&mut d, P, TIP), c::Decision::Delegate(c::Delegate::Head { before: P }));
    assert!(!rounds::saved(&d).change.review_finished(rounds::named(), 0, P));
    delegated(&mut d, c::Delegate::Head { before: P });
    let name = branch_name(REPO, BRANCH);
    // Settle the prepared job's own write, as the normal write reader does.
    fixtures::admit_push(&mut d, &name, CHILD, 1, Some(P), NEW_PREPARED);
    d.observe(&name, Some(NEW_PREPARED), Actor::Writer, env().wall, &mut Queue::uncapped());
    ended(&mut d);
    assert_eq!(step_prepared_review(&mut d, NEW_PREPARED, TIP), c::Decision::Wait { until: Some(env().wall) });
    let row = rounds::saved(&d);
    assert_eq!((row.source_head, row.change.last_head), (Some(TIP), Some(NEW_PREPARED)));
    assert!(row.change.review_finished(rounds::named(), 0, NEW_PREPARED));
    assert_eq!(rounds::spent(&d), rounds::ROUND_ONE);
    assert_eq!(row.repair_tasks.as_ref(), &[rounds::FINAL_REPAIR]);
}

fn step_prepared_review(d: &mut Domain, prepared: Commit, source: Commit) -> c::Decision {
    use super::amended_review::{SNAPSHOT_READS, Snapshot};
    step_change(d);
    let snapshot = Snapshot::green(prepared);
    for _ in 0..SNAPSHOT_READS {
        let (call, op) = next_call(d);
        let result = match op {
            Op::Read(Read::Branch { branch }) if branch.as_ref() == SOURCE => Answer::Commit(source),
            Op::Read(Read::Commits { before: P, after, .. }) if prepared != P && after == prepared => Answer::Commits {
                commits: Box::new([CommitMessage {
                    time: 0,
                    id: after,
                    parents: Box::new([P, source]),
                    message: Box::new([]),
                }]),
                more: false,
            },
            Op::Read(Read::Pull { .. }) => {
                let Answer::Pull(mut pull) = snapshot.answer(op) else { panic!("a pull") };
                pull.head = BRANCH.into();
                Answer::Pull(pull)
            }
            other @ (Op::Read(_) | Op::Write(_)) => snapshot.answer(other),
        };
        let requests = answer(d, call, Ok(result));
        for request in &requests {
            if let Request::ChangeDecision { task: CHANGE, decision, .. } = request {
                return decision.clone();
            }
        }
    }
    panic!("prepared review decides")
}
