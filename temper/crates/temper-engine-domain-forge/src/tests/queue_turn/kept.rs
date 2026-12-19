//! A kept change gives up its turn and gets it back in its old place.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary step stories inspect the requests a step made"
)]
use super::*;

pub(super) fn decisions(out: &Queue<Request>, task: u64) -> Vec<change::Decision> {
    out.into_iter()
        .filter_map(|request| match request {
            Request::ChangeDecision { task: decided, decision, .. } if *decided == task => Some(decision.clone()),
            _ => None,
        })
        .collect()
}

fn queued() -> change::State {
    change::State::Queued { head: HEAD, ready_since: SINCE }
}

/// Two queued changes, equal in priority, whose directories are already read clear.
fn kept_setup() -> Domain {
    let mut d = changes_setup(queued(), Wall::from_nanos(96_000_000_000_u64));
    for task in [OWNER, SECOND] {
        d.changes.get_mut(&task).unwrap().priority = 1_i32;
        let clear = temper_dir::Tip::uncovered();
        d.temper_dir_probes.insert(task, temper_dir::Probed::new(HEAD, BASE, clear, clear)).unwrap();
    }
    d
}

fn step_with(d: &mut Domain, task: u64, entry: u64, kept: bool) -> Vec<change::Decision> {
    let mut p = pending(task);
    p.entry = entry;
    p.kept = kept;
    let mut out = Queue::uncapped();
    decide_step(d, &env(), p, Budgets::On, &mut out);
    decisions(&out, task)
}

fn merge() -> change::Decision {
    change::Decision::Effect(change::Effect::Merge { head: HEAD, base: BASE })
}

#[test]
fn a_kept_owner_gives_up_its_turn_without_losing_its_work_and_the_follower_merges() {
    let mut d = kept_setup();
    assert_eq!(
        step_with(&mut d, OWNER, 100, true),
        [change::Decision::Wait { until: None }],
        "a kept change must not request a merge"
    );
    let owner = d.changes.get(&OWNER).unwrap();
    assert!(!owner.change.owns_turn, "kept first must release the turn");
    assert_eq!(owner.change.last_head, Some(HEAD), "keep preserves the pushed head");
    assert_eq!(owner.change.ready_since, Some(SINCE), "keep preserves first ready time");
    assert_eq!(
        step_with(&mut d, SECOND, 101, false),
        [merge()],
        "the second change progresses while the first is kept"
    );
    assert!(d.entries.contains_key(&101), "its merge is the write the machine asks of the forge");
}

#[test]
fn met_restores_the_original_queue_order_and_a_later_ready_change_cannot_overtake() {
    let mut d = kept_setup();
    assert_eq!(step_with(&mut d, OWNER, 100, true), [change::Decision::Wait { until: None }]);
    assert_eq!(step_with(&mut d, SECOND, 101, true), [change::Decision::Wait { until: None }]);
    assert_eq!(
        step_with(&mut d, OWNER, 102, false),
        [change::Decision::Ready],
        "Met makes the kept head ready without producing it again"
    );
    assert_eq!(step_with(&mut d, SECOND, 103, false), [change::Decision::Ready]);
    assert_eq!(
        step_with(&mut d, SECOND, 104, false),
        [change::Decision::Wait { until: None }],
        "a later-ready change cannot overtake a returning earlier change"
    );
    assert_eq!(d.changes.get(&OWNER).unwrap().change.ready_since, Some(SINCE), "return retains the original queue age");
    assert_eq!(step_with(&mut d, OWNER, 105, false), [merge()], "the returning first owns the next merge");
}
