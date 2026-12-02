//! The top's early producer facts and checkout starts (domain/forge/change/questions.md, 1).
use super::*;
use crate::settings;
use skein_forge::api;
use temper_engine_domain_forge_change as change;

const CHILD: u64 = 71;

fn producing() -> Domain {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.delegate = Some((CHILD, change::Delegate::Produce));
    row.delegate_status = change::Status::Unknown;
    row.change.last_head = None;
    row.change.state = change::State::Producing { requested: true };
    row.change.early = change::Early::Started(Box::new([
        change::StartedFrom { task: 41, head: fixtures::HEAD },
        change::StartedFrom { task: 42, head: fixtures::BASE },
    ]));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d
}

fn seed(saved: bool) -> items::Seed {
    items::Seed {
        project: 5,
        modify: false,
        task: CHILD,
        parent: Some(fixtures::CHANGE),
        repository: REPO,
        run_branch: b"temper/r71".as_slice().into(),
        saved_branch: if saved { Some(b"temper/s71".as_slice().into()) } else { None },
    }
}

fn head(d: &mut Domain, branch: &[u8], commit: api::Commit) {
    outputs(
        d,
        Event::Restore {
            record: Stored::BranchHead(BranchHead {
                name: Name {
                    forge: REPO.forge,
                    repository: REPO.repository,
                    what: What::Branch(Box::new([branch.into()])),
                },
                commit,
                owned: true,
            }),
        },
    );
}

fn producing_under_rule(base: &[u8], last: GateLast, up_to_date: bool) -> Domain {
    let mut d = producing();
    let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    row.base = base.into();
    row.change.early = change::Early::None;
    let repository = adopted();
    d.give_settings_defaults(Box::new([settings::Stock {
        kind: 1,
        scope: 0,
        number: 1,
        value: settings::SizedValue {
            size: 0,
            value: settings::Value::Rule(settings::LandingRule {
                sets: Box::new([]),
                pattern: GatePattern {
                    segments: Box::new([
                        b"forge".as_slice().into(),
                        repository.host,
                        repository.owner,
                        repository.name,
                        b"branch".as_slice().into(),
                    ]),
                    last,
                },
                enforce: true,
                ci: false,
                up_to_date,
                gates: Box::new([]),
                approvals: Box::new([]),
            }),
        },
    }]));
    head(&mut d, base, fixtures::BASE);
    d
}

#[test]
fn the_first_early_producer_merges_dependency_heads_in_order() {
    let mut d = producing();
    for (task, commit) in [(41, fixtures::HEAD), (42, fixtures::BASE)] {
        let mut row = fixtures::opening_row();
        row.task = task;
        row.change.task = task;
        row.branch = format!("temper/{task}").into_bytes().into();
        row.change.last_checked = Some(commit);
        head(&mut d, &row.branch, [9; 32]);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    let item = d.workspace_item(seed(false)).unwrap();
    assert_eq!(
        item.start,
        items::Start::Merged { branch: b"main".as_slice().into(), heads: Box::new([fixtures::HEAD, fixtures::BASE]) }
    );
    assert_eq!(item.push.as_deref(), Some(b"temper/51".as_slice()));
    assert_eq!(item.holder, Some(fixtures::CHANGE));
    assert_eq!(item.landing.as_deref(), Some(b"main".as_slice()));
}

#[test]
fn an_early_changes_next_producer_merges_the_landing_tip_into_branch_or_saved_work() {
    for spent in [false, true] {
        for saved in [false, true] {
            let mut d = producing();
            head(&mut d, b"main", fixtures::BASE);
            // A single component containing '/' is sufficient for branch_matches.
            head(&mut d, b"temper/51", fixtures::HEAD);
            if spent {
                let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
                let change::Early::Started(heads) = &row.change.early else { panic!("early fixture") };
                row.change.early = change::Early::Spent(heads.clone());
            }
            let item = d.workspace_item(seed(saved)).unwrap();
            assert_eq!(
                item.start,
                items::Start::Merge {
                    branch: if saved { b"temper/s71".as_slice().into() } else { b"temper/51".as_slice().into() },
                    base: fixtures::BASE,
                }
            );
            assert_eq!(item.landing, Some(b"main".as_slice().into()));
        }
    }
}

#[test]
fn a_goal_branch_changes_next_producer_merges_the_landing_tip_into_branch_or_saved_work() {
    for saved in [false, true] {
        let mut d = producing_under_rule(b"temper/7/g7", GateLast::Open(b"temper".as_slice().into()), false);
        head(&mut d, b"temper/51", fixtures::HEAD);
        let item = d.workspace_item(seed(saved)).unwrap();
        assert_eq!(
            item.start,
            items::Start::Merge {
                branch: if saved { b"temper/s71".as_slice().into() } else { b"temper/51".as_slice().into() },
                base: fixtures::BASE,
            }
        );
        assert_eq!(item.landing, Some(b"temper/7/g7".as_slice().into()));
    }
}

#[test]
fn a_main_changes_next_producer_starts_from_its_branch() {
    for (saved, expected) in [
        (false, items::Start::Branch(b"temper/51".as_slice().into())),
        (true, items::Start::Saved(b"temper/s71".as_slice().into())),
    ] {
        let mut d = producing_under_rule(b"main", GateLast::Exact(b"main".as_slice().into()), true);
        head(&mut d, b"temper/51", fixtures::HEAD);
        assert_eq!(d.workspace_item(seed(saved)).unwrap().start, expected);
    }
}

#[test]
fn a_goal_branch_change_with_no_branch_or_saved_work_uses_the_landing_branch() {
    let d = producing_under_rule(b"temper/7/g7", GateLast::Open(b"temper".as_slice().into()), false);
    assert_eq!(d.workspace_item(seed(false)).unwrap().start, items::Start::Base(b"temper/7/g7".as_slice().into()));
}

#[test]
fn a_spent_start_with_no_branch_or_saved_work_uses_the_landing_branch() {
    let mut d = producing();
    d.changes.get_mut(&fixtures::CHANGE).unwrap().change.early = change::Early::Spent(Box::new([]));
    assert_eq!(d.workspace_item(seed(false)).unwrap().start, items::Start::Base(b"main".as_slice().into()));
}

#[test]
fn a_start_conflict_is_kept_only_for_the_live_producing_delegate() {
    let mut d = producing();
    for (child, tag) in [(CHILD + 1, tag(1, 2)), (CHILD, tag(1, 3))] {
        outputs(&mut d, Event::StartConflicted { child, tag, head: fixtures::HEAD });
        assert_eq!(d.start_conflict(fixtures::CHANGE), None);
    }
    outputs(&mut d, Event::StartConflicted { child: CHILD, tag: tag(1, 2), head: fixtures::HEAD });
    assert_eq!(d.start_conflict(fixtures::CHANGE), Some(fixtures::HEAD));
    assert!(d.procedure_wakes.contains_key(&fixtures::CHANGE));
    outputs(
        &mut d,
        Event::DelegateResult {
            ended_at: None,
            task: fixtures::CHANGE,
            child: CHILD,
            status: change::Status::Failed,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: true,
            words: Box::new([]),
        },
    );
    assert_eq!(d.start_conflict(fixtures::CHANGE), None);
}

#[test]
fn the_first_branch_read_wakes_the_changes_dependents_through_the_root() {
    let mut d = producing();
    let name = Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()])),
    };
    assert_eq!(d.branch_head(&name), None);
    d.procedure_wakes.remove(&fixtures::CHANGE);
    fixtures::step_change(&mut d);
    fixtures::answer_next(&mut d, Ok(api::Answer::Commit(fixtures::HEAD)));
    assert_eq!(d.branch_head(&name), Some(fixtures::HEAD));
    assert_eq!(d.procedure_wakes.get(&fixtures::CHANGE), Some(&false), "the dependency itself needs no new step");
}

fn claim(d: &mut Domain, attempt: u64) -> Name {
    let name = run_branch(b"51");
    outputs(d, Event::Hold { entry: 0, task: fixtures::CHANGE, resource: name.clone(), from: None });
    outputs(
        d,
        Event::Claim {
            task: CHILD,
            attempt,
            writes: Box::new([name.clone()]),
            designs: Box::new([]),
            holders: Box::new([fixtures::CHANGE]),
        },
    );
    name
}

#[test]
fn a_checked_report_is_kept_below_a_later_unchecked_save() {
    let mut d = producing();
    for (attempt, commit, checked) in [(1, fixtures::HEAD, true), (2, fixtures::BASE, false)] {
        let name = claim(&mut d, attempt);
        let requests =
            outputs(&mut d, Event::Answered { task: CHILD, attempt, pushed: Box::new([(name, commit, checked)]) });
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.change.last_head, Some(commit));
        assert_eq!(row.change.last_checked, Some(fixtures::HEAD));
        let mut durable = false;
        for request in &requests {
            if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
                durable |= row.change.last_head == Some(commit) && row.change.last_checked == Some(fixtures::HEAD);
            }
        }
        assert!(durable, "both heads are durable: {requests:?}");
    }
}

#[test]
fn a_checked_report_of_the_known_head_sets_it_and_wakes_dependents() {
    let mut d = producing();
    let name = claim(&mut d, 1);
    fixtures::admit_push(&mut d, &name, CHILD, 1, None, fixtures::HEAD);
    outputs(&mut d, Event::Answered { task: CHILD, attempt: 1, pushed: Box::new([(name, fixtures::HEAD, false)]) });
    outputs(&mut d, Event::Finished { task: CHILD, attempt: 1, lost: false });
    fixtures::answer_next(&mut d, Ok(api::Answer::Commit(fixtures::HEAD)));
    assert_eq!(d.change(fixtures::CHANGE).unwrap().change.last_checked, None);
    let name = claim(&mut d, 2);
    d.procedure_wakes.remove(&fixtures::CHANGE);
    outputs(&mut d, Event::Answered { task: CHILD, attempt: 2, pushed: Box::new([(name, fixtures::HEAD, true)]) });
    assert_eq!(d.change(fixtures::CHANGE).unwrap().change.last_checked, Some(fixtures::HEAD));
    assert_eq!(d.procedure_wakes.get(&fixtures::CHANGE), Some(&false));
}

#[test]
fn checked_reports_record_the_current_delegate_even_at_the_same_head() {
    let mut d = producing();
    for (task, commit, checked, by) in [
        (CHILD, fixtures::BASE, false, None),
        (CHILD, fixtures::HEAD, true, Some(CHILD)),
        (41, fixtures::HEAD, true, Some(41)),
        (41, fixtures::BASE, false, Some(41)),
    ] {
        d.changes.get_mut(&fixtures::CHANGE).unwrap().delegate =
            Some((task, change::Delegate::Repair(change::Repair::Ci)));
        let name = run_branch(b"51");
        outputs(&mut d, Event::Hold { entry: 0, task: fixtures::CHANGE, resource: name.clone(), from: None });
        outputs(
            &mut d,
            Event::Claim {
                task,
                attempt: 1,
                writes: Box::new([name.clone()]),
                designs: Box::new([]),
                holders: Box::new([fixtures::CHANGE]),
            },
        );
        let requests =
            outputs(&mut d, Event::Answered { task, attempt: 1, pushed: Box::new([(name, commit, checked)]) });
        let row = d.change(fixtures::CHANGE).unwrap();
        let head = match by {
            Some(_) => Some(fixtures::HEAD),
            None => None,
        };
        assert_eq!((row.change.last_checked, row.change.last_checked_by), (head, by));
        let mut durable = false;
        for request in &requests {
            if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
                durable |= (row.change.last_checked, row.change.last_checked_by) == (head, by);
            }
        }
        assert!(durable, "the head and its reporting task are durable: {requests:?}");
    }
}

#[test]
fn only_a_writable_current_delegate_gets_its_own_delivery() {
    let repair = change::Delegate::Repair(change::Repair::Ci);
    let resolve = change::Delegate::Resolve { base: fixtures::BASE };
    let gate = change::Delegate::Gate { number: 1, head: fixtures::HEAD };
    let parent = Some(fixtures::CHANGE);
    let own = Some(CHILD);
    let head = Some(fixtures::HEAD);
    for (kind, task, parent, context, push, by, expected) in [
        (repair.clone(), CHILD, parent, false, true, own, head),
        (change::Delegate::Produce, CHILD, parent, false, true, own, head),
        (resolve, CHILD, parent, false, true, own, head),
        (repair.clone(), 41, parent, false, true, own, None),
        (change::Delegate::Produce, 41, parent, false, true, own, None),
        (repair.clone(), CHILD, parent, false, true, None, None),
        (repair.clone(), CHILD, parent, true, true, own, None),
        (repair.clone(), CHILD, parent, false, false, own, None),
        (gate, CHILD, parent, false, true, own, None),
        (repair, CHILD, None, false, true, own, None),
    ] {
        let mut d = producing();
        let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
        row.delegate = Some((task, kind));
        row.change.last_checked = Some(fixtures::HEAD);
        row.change.last_checked_by = by;
        let mut repository = adopted();
        if context {
            repository.role = Role::Context;
        }
        repository.kinds.push = push;
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
        let mut seed = seed(false);
        seed.task = task;
        seed.parent = parent;
        assert_eq!(d.workspace_item(seed).unwrap().delivered, expected);
        assert_eq!(d.prepare_item(REPO, b"ready/9".as_slice().into(), fixtures::BASE, 9).unwrap().delivered, None);
    }
    let mut d = producing();
    let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    row.change.last_checked = Some(fixtures::HEAD);
    row.change.last_checked_by = Some(CHILD);
    let mut unrelated = seed(false);
    unrelated.task = 42;
    assert_eq!(d.workspace_item(unrelated).unwrap().delivered, None);
}

#[test]
fn a_lost_attempts_reread_pins_its_head_without_checking_it() {
    let mut d = producing();
    let name = claim(&mut d, 1);
    d.admit_push(
        &env(),
        &name,
        None,
        fixtures::HEAD,
        Sender::Attempt { task: CHILD, attempt: 1 },
        &mut Queue::uncapped(),
    )
    .unwrap();
    outputs(&mut d, Event::Finished { task: CHILD, attempt: 1, lost: true });
    outputs(&mut d, Event::Lost { task: CHILD, attempt: 1 });
    fixtures::answer_next(&mut d, Ok(api::Answer::Commit(fixtures::HEAD)));
    assert_eq!(d.branch_head(&name), Some(fixtures::HEAD));
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.last_head, Some(fixtures::HEAD));
    assert_eq!(row.change.last_checked, None);
    assert_eq!(row.change.last_checked_by, None);
}
