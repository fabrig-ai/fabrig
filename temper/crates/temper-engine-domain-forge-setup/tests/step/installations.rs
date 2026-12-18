//! The installations, the deletions waiting to be written and the one Reconcile after Connected.
use alloc::boxed::Box;
use skein_lib::Queue;
use temper_engine_domain_forge_setup::installations::{Change, Installations, MOST, Next, Told};
use temper_engine_domain_forge_vocabulary::Installation;

const FORGE: u16 = 1;

fn installations() -> Installations {
    Installations::new(4, 8)
}

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

fn account() -> (u64, Box<[u8]>) {
    (9, bytes("octo"))
}

fn heard(it: &mut Installations, id: u64, change: Change, accepted: &[u64]) -> Box<[Told]> {
    let mut out = Queue::with_capacity(MOST);
    it.heard(FORGE, id, Some(account()), change, accepted, &mut out);
    out.into_boxed()
}

fn event(id: u64, suspended: bool, stray: bool) -> Told {
    Told::Event {
        forge: FORGE,
        installation: id,
        state: Some(Installation { account: Some(account()), stray, suspended }),
    }
}

fn gone(id: u64) -> Told {
    Told::Event { forge: FORGE, installation: id, state: None }
}

fn removed(id: u64) -> Told {
    Told::TokenRemoved { forge: FORGE, installation: id }
}

#[test]
fn every_change_from_unknown_tells_the_installation() {
    for (change, suspended) in [
        (Change::Created, false),
        (Change::Suspended, true),
        (Change::Unsuspended, false),
        (Change::Renamed, false),
        (Change::Repositories, false),
    ] {
        let mut it = installations();
        let told = heard(&mut it, 7, change, &[]);
        if change == Change::Suspended {
            assert_eq!(told.as_ref(), [removed(7), event(7, suspended, true)], "{change:?}");
        } else {
            assert_eq!(told.as_ref(), [event(7, suspended, true)], "{change:?}");
        }
        assert_eq!(it.known(FORGE, 7).expect("known").suspended, suspended);
    }
    let mut it = installations();
    assert_eq!(heard(&mut it, 7, Change::Deleted, &[]).as_ref(), [removed(7)], "unknown and not accepted");
    assert!(it.known(FORGE, 7).is_none());
}

#[test]
fn every_change_from_known_follows_suspension_and_acceptance() {
    let mut it = installations();
    heard(&mut it, 7, Change::Created, &[7]);
    assert_eq!(heard(&mut it, 7, Change::Suspended, &[7]).as_ref(), [removed(7), event(7, true, false)]);
    for change in [Change::Created, Change::Renamed] {
        assert!(heard(&mut it, 7, change, &[7]).is_empty(), "suspension stays and nothing changed: {change:?}");
    }
    assert_eq!(heard(&mut it, 7, Change::Repositories, &[7]).as_ref(), [event(7, true, false)], "always told");
    assert_eq!(heard(&mut it, 7, Change::Unsuspended, &[7]).as_ref(), [event(7, false, false)]);
    assert!(heard(&mut it, 7, Change::Unsuspended, &[7]).is_empty());
    // Acceptance changes the stray flag.
    assert_eq!(heard(&mut it, 7, Change::Created, &[]).as_ref(), [event(7, false, true)]);
    // The account changes the info.
    let mut out = Queue::with_capacity(MOST);
    it.heard(FORGE, 7, Some((10, bytes("other"))), Change::Renamed, &[], &mut out);
    assert_eq!(out.len(), 1);
    // Deleted forgets it and tells once.
    assert_eq!(heard(&mut it, 7, Change::Deleted, &[]).as_ref(), [removed(7), gone(7)]);
    assert!(it.known(FORGE, 7).is_none());
}

#[test]
fn a_first_listing_deletion_suspension_and_stray_are_idempotent() {
    let mut it = installations();
    let mut told = Queue::with_capacity(16);
    for _ in 0_u32..2 {
        for (id, change) in [(11, Change::Deleted), (22, Change::Suspended), (33, Change::Created)] {
            for each in heard(&mut it, id, change, &[11, 22]) {
                told.push(each);
            }
        }
    }
    assert_eq!(
        told.into_boxed().as_ref(),
        [removed(11), gone(11), removed(22), event(22, true, false), event(33, false, true), removed(11), removed(22),],
        "the same deleted, suspended and stray states are told once; tokens go each time"
    );
    assert!(it.known(FORGE, 22).expect("known").suspended);
    assert!(it.known(FORGE, 33).expect("known").stray);
    assert_eq!(heard(&mut it, 22, Change::Repositories, &[11, 22]).as_ref(), [event(22, true, false)]);
    // The accepted deletion rewrites the set without it.
    assert_eq!(
        it.next(FORGE, &[11, 22], true, true),
        Some(Next::Rewrite { accepted: Box::new([22]) }),
        "the deleted installation leaves the set"
    );
    it.rewritten(FORGE);
    assert_eq!(heard(&mut it, 33, Change::Deleted, &[22]).as_ref(), [removed(33), gone(33)]);
}

#[test]
fn an_account_fills_a_known_installation_once() {
    let mut it = installations();
    let mut out = Queue::with_capacity(MOST);
    it.account(FORGE, 7, (9, bytes("octo")), &mut out);
    assert!(out.is_empty(), "unknown installations stay unknown");
    let mut out = Queue::with_capacity(MOST);
    it.heard(FORGE, 7, None, Change::Created, &[], &mut out);
    out.clear();
    it.account(FORGE, 7, (9, bytes("octo")), &mut out);
    it.account(FORGE, 7, (9, bytes("octo")), &mut out);
    assert_eq!(out.into_boxed().as_ref(), [event(7, false, true)]);
}

#[test]
fn handed_unstrays_the_accepted_ones() {
    let mut it = installations();
    heard(&mut it, 7, Change::Created, &[]);
    heard(&mut it, 8, Change::Created, &[]);
    let mut out = Queue::with_capacity(4);
    it.handed(FORGE, &[7, 9], &mut out);
    assert_eq!(out.into_boxed().as_ref(), [event(7, false, false)]);
    assert!(!it.known(FORGE, 7).expect("known").stray);
    assert!(it.known(FORGE, 8).expect("known").stray);
    let mut out = Queue::with_capacity(4);
    it.handed(FORGE, &[7], &mut out);
    assert!(out.is_empty(), "a second hand-over tells nothing");
}

#[test]
fn a_deletion_while_deleting_waits_for_the_rewrite() {
    let mut it = installations();
    heard(&mut it, 7, Change::Deleted, &[7, 8]);
    assert_eq!(it.next(FORGE, &[7, 8], true, true), Some(Next::Rewrite { accepted: Box::new([8]) }));
    assert!(it.deleting(FORGE));
    assert!(!it.wants(FORGE, true, true, false), "no work while the set is written");
    // A second deletion heard meanwhile is kept for after the write.
    assert_eq!(heard(&mut it, 8, Change::Deleted, &[8]).as_ref(), [removed(8), gone(8)]);
    assert!(it.deleting(FORGE));
    assert!(!it.wants(FORGE, true, true, false));
    it.rewritten(FORGE);
    assert!(!it.deleting(FORGE));
    assert!(it.wants(FORGE, false, false, false), "a deletion needs no connection nor slot");
    assert!(!it.wants(FORGE, false, false, true), "nor a run in flight");
    assert_eq!(it.next(FORGE, &[8], false, false), Some(Next::Rewrite { accepted: Box::new([]) }));
    it.rewritten(FORGE);
    assert_eq!(it.next(FORGE, &[], true, true), None);
}

#[test]
fn an_unchanged_set_needs_no_rewrite_and_clears_the_marks() {
    let mut it = installations();
    heard(&mut it, 7, Change::Deleted, &[7, 8]);
    it.connected(FORGE);
    assert!(it.wants(FORGE, true, true, false));
    assert_eq!(it.next(FORGE, &[8], true, true), None, "the deletion ends the step");
    assert!(!it.deleting(FORGE));
    assert!(it.marked(FORGE), "the mark waits for the next step");
    assert_eq!(it.next(FORGE, &[8], true, true), Some(Next::Reconcile));
}

#[test]
fn one_reconcile_comes_per_mark_only_connected_with_a_slot() {
    let mut it = installations();
    assert_eq!(it.next(FORGE, &[], true, true), None, "no mark");
    it.connected(FORGE);
    it.connected(FORGE);
    assert!(it.marked(FORGE));
    assert!(!it.wants(FORGE, false, true, false));
    assert!(!it.wants(FORGE, true, false, false));
    assert!(!it.wants(FORGE, true, true, true));
    assert!(it.wants(FORGE, true, true, false));
    assert_eq!(it.next(FORGE, &[], false, true), None, "not connected");
    assert_eq!(it.next(FORGE, &[], true, false), None, "no slot");
    assert!(it.marked(FORGE));
    assert_eq!(it.next(FORGE, &[], true, true), Some(Next::Reconcile));
    assert!(!it.marked(FORGE));
    assert_eq!(it.next(FORGE, &[], true, true), None, "one Reconcile per mark");
    assert!(!it.wants(FORGE, true, true, false));
    it.connected(FORGE);
    it.stopped(FORGE);
    assert!(!it.marked(FORGE));
    assert_eq!(it.next(FORGE, &[], true, true), None, "a stopped connection drops the mark");
}

#[test]
fn forget_drops_everything_of_the_forge() {
    let mut it = installations();
    let other = 2;
    heard(&mut it, 7, Change::Created, &[]);
    heard(&mut it, 8, Change::Deleted, &[8]);
    it.connected(FORGE);
    let mut out = Queue::with_capacity(MOST);
    it.heard(other, 7, None, Change::Created, &[], &mut out);
    it.connected(other);
    assert_eq!(it.next(FORGE, &[8, 9], false, false), Some(Next::Rewrite { accepted: Box::new([9]) }));
    heard(&mut it, 9, Change::Deleted, &[9]);
    it.forget(FORGE);
    assert!(!it.marked(FORGE));
    assert!(!it.deleting(FORGE));
    assert!(it.known(FORGE, 7).is_none());
    assert!(!it.wants(FORGE, true, true, false));
    assert_eq!(it.next(FORGE, &[9], true, true), None);
    assert!(it.known(other, 7).is_some(), "other forges stay");
    assert!(it.marked(other));
    assert_eq!(it.pending().as_ref(), [other]);
}
