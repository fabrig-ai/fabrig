//! The owner's acts on a follow's queue and their refusals.
use super::*;
use crate::follows::{FollowAct, FollowEntry, FollowRefusal, FollowRow, FollowSkip, FollowState};
use skein_forge::api::Commit;

const PROJECT: u32 = 2;
const FOLLOW: u32 = 1;

fn commit(byte: u8) -> Commit {
    let mut commit = [0; 32];
    commit[..20].fill(byte);
    commit
}

fn entry(after: Commit) -> FollowEntry {
    FollowEntry {
        before: commit(0),
        after,
        pull: None,
        commits: Box::new([]),
        more_commits: 0,
        files: Some(Box::new([])),
        more_files: 0,
        change: None,
        state: FollowState::WaitsWord,
        word: false,
        remake: false,
        notice_owed: false,
    }
}

/// A follow whose queue holds the landings `a`, `b` and `c` in that order, and whose skips hold `skipped`.
fn queued() -> (Domain, [Commit; 3], Commit) {
    let (mut d, _) = follow_check::configured_in(active_domain());
    let [a, b, c, skipped] = [1, 2, 3, 4].map(commit);
    let mut row: FollowRow = d.follow_row(PROJECT, FOLLOW).expect("the configured follow").clone();
    row.task = Some(70);
    row.queue = Box::new([entry(a), entry(b), entry(c)]);
    row.skips = Box::new([FollowSkip { after: skipped, reason: b"build only".as_slice().into() }]);
    let clock = env();
    let mut out = Queue::uncapped();
    step(&mut d, &clock, Event::Follow { row }, &mut out);
    (d, [a, b, c], skipped)
}

#[test]
fn an_act_naming_an_unknown_or_skipped_entry_is_refused() {
    let (mut d, [a, ..], skipped) = queued();
    let reason: Box<[u8]> = b"why".as_slice().into();
    for (after, refusal) in [(commit(0xff), FollowRefusal::UnknownEntry), (skipped, FollowRefusal::Skipped)] {
        for act in [
            FollowAct::Hold { after, reason: reason.clone() },
            FollowAct::Skip { after, reason: reason.clone() },
            FollowAct::Start { after },
            FollowAct::Merge { afters: Box::new([a, after]) },
        ] {
            assert_eq!(d.follow_act(PROJECT, FOLLOW, act.clone()), Err(refusal), "{act:?}");
        }
    }
    assert_eq!(
        FollowRefusal::UnknownEntry.words(),
        b"no queued entry has this commit; it may already be followed or skipped".as_slice()
    );
    assert_eq!(FollowRefusal::Skipped.words(), b"this entry was skipped".as_slice());
}

#[test]
fn a_merge_needs_consecutive_entries_within_its_bound() {
    let (mut d, [a, b, c], _) = queued();
    assert_eq!(
        d.follow_act(PROJECT, FOLLOW, FollowAct::Merge { afters: Box::new([a, c]) }),
        Err(FollowRefusal::NotConsecutive)
    );
    let bound = usize::try_from(LIMITS.follow_merge).expect("a small bound");
    let over = vec![a; bound + 1].into_boxed_slice();
    assert_eq!(d.follow_act(PROJECT, FOLLOW, FollowAct::Merge { afters: over }), Err(FollowRefusal::MergeBound));
    assert_eq!(
        d.follow_act(PROJECT, FOLLOW, FollowAct::Merge { afters: Box::new([a]) }),
        Err(FollowRefusal::MergeBound)
    );
    assert_eq!(FollowRefusal::NotConsecutive.words(), b"merge needs consecutive entries in queue order".as_slice());
    assert_eq!(FollowRefusal::MergeBound.words(), b"merge needs two to forge.follow_merge entries".as_slice());
    assert_eq!(d.follow_act(PROJECT, FOLLOW, FollowAct::Merge { afters: Box::new([a, b]) }), Ok(()));
}

#[test]
fn a_producing_follow_entry_cannot_be_held_or_merged() {
    let (mut d, [a, b, _], _) = queued();
    let mut row = d.follow_row(PROJECT, FOLLOW).expect("the configured follow").clone();
    for entry in &mut row.queue {
        if entry.after == a {
            entry.state = FollowState::Producing;
        }
    }
    step(&mut d, &env(), Event::Follow { row }, &mut Queue::uncapped());

    for act in [
        FollowAct::Hold { after: a, reason: b"too late".as_slice().into() },
        FollowAct::Merge { afters: Box::new([a, b]) },
    ] {
        assert_eq!(d.follow_act(PROJECT, FOLLOW, act.clone()), Err(FollowRefusal::AlreadyStarted), "{act:?}");
    }
    assert_eq!(FollowRefusal::AlreadyStarted.words(), b"the change has started producing");
    assert!(d.follow_row(PROJECT, FOLLOW).expect("the configured follow").pending.is_none());
}

#[test]
fn a_reason_is_bounded() {
    let (mut d, [a, ..], _) = queued();
    let bound = usize::try_from(LIMITS.follow_reason_bytes).expect("a small bound");
    let hold = |after, length| FollowAct::Hold { after, reason: vec![b'x'; length].into_boxed_slice() };
    assert_eq!(d.follow_act(PROJECT, FOLLOW, hold(a, bound + 1)), Err(FollowRefusal::ReasonBound));
    assert_eq!(FollowRefusal::ReasonBound.words(), b"the reason exceeds forge.follow_reason_bytes".as_slice());
    assert_eq!(d.follow_act(PROJECT, FOLLOW, hold(a, bound)), Ok(()));
}
