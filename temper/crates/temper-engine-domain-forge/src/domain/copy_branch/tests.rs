use super::*;
use crate::tests::{collected, fixtures, outputs, step_wait, wait_report, wait_thing};
use crate::{Event, FinishHook, HandedOffer, Subscriber, Topic};
use jig_domain_core_vocabulary::waits::{Reported, ReportedBound, Unbounded};

const HOLDER: u64 = 11;
const CHANGE: u64 = 12;
const HEAD: Commit = [2; 32];
const BASE: Commit = [1; 32];
const ONTO: Commit = [3; 32];

fn subscription(task: u64) -> Subscriber {
    Subscriber {
        named: false,
        task,
        number: 9,
        topic: Topic::Copy { holder: task },
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
    }
}

fn landing_wait(task: u64, offer: u64, since: Wall) -> [Reported; 1] {
    [step_wait(601, since, ReportedBound::None(Unbounded::Behind(task)), &[wait_thing(20, offer)])]
}

fn requests(out: &mut Queue<Request>) -> Box<[Request]> {
    collected(core::mem::replace(out, Queue::uncapped()))
}

fn linked_with(landing: Option<crate::OfferLanding>, wake: bool, accepted: Wall) -> (Domain, Queue<Request>) {
    let (mut d, _) = fixtures::opening();
    outputs(&mut d, Event::Subscribe { subscription: subscription(HOLDER) });
    let mut out = Queue::uncapped();
    let mut row = CopyRecord::new(HOLDER, 1, BASE);
    let offer = CopyOffer {
        wake,
        landing,
        kept_at: Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 1,
        commit: HEAD,
        base: BASE,
        finish: FinishHook::Other,
        title: b"Offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state: CopyOfferState::Standing,
        way: Some(b"land".as_slice().into()),
        revision: 0,
        recipe: Box::new([]),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: None,
    };
    row.next_offer = 2;
    row.offer = Some(offer.clone());
    d.copies.insert(HOLDER, row).unwrap();
    link(&mut d, &HandedOffer { holder: HOLDER, repository: 1, offer }, CHANGE, accepted, &mut out);
    (d, out)
}

fn linked() -> (Domain, Queue<Request>) {
    linked_with(None, false, Wall::EPOCH)
}

#[test]
fn a_link_takes_the_accepted_offers_wake_at_the_decision_wall() {
    let accepted = Wall::from_nanos(42);
    let preliminary = crate::OfferLanding { way: b"land".as_slice().into(), recipe: Box::default(), spend: None };
    for (landing, wake) in [(None, true), (None, false), (Some(preliminary.clone()), true), (Some(preliminary), false)]
    {
        let (d, mut out) = linked_with(landing, wake, accepted);
        let change = d.copy(HOLDER).unwrap().change.unwrap();
        assert_eq!(change.wake, wake.then_some(accepted));
        let expected = landing_wait(CHANGE, 1, accepted);
        assert_eq!(wait_report(&requests(&mut out), HOLDER), wake.then_some(expected.as_slice()));
    }
}

#[test]
fn a_repair_replaces_the_landing_wait_or_clears_it() {
    let (mut d, mut out) = linked_with(None, true, Wall::from_nanos(42));
    out.clear();
    let mut update = crate::CopyUpdate {
        wake: true,
        holder: HOLDER,
        number: 2,
        head: HEAD,
        commit: [4; 32],
        base: BASE,
        hook: false,
        readback: false,
    };
    let moved = Wall::from_nanos(43);
    repaired(&mut d, CHANGE, &update, moved, &mut out);
    assert_eq!(wait_report(&requests(&mut out), HOLDER), Some(landing_wait(CHANGE, 2, moved).as_slice()));
    update.number = 3;
    update.wake = false;
    repaired(&mut d, CHANGE, &update, Wall::from_nanos(44), &mut out);
    assert_eq!(wait_report(&requests(&mut out), HOLDER), Some([].as_slice()));
}

#[test]
fn catch_up_reports_only_open_chats_with_a_live_waking_change_and_topic() {
    const SECOND: u64 = 20;
    const QUIET: u64 = 30;
    const LANDED: u64 = 40;
    const CLOSING: u64 = 50;
    const NO_TOPIC: u64 = 60;
    let (d, _) = linked_with(None, true, Wall::from_nanos(42));
    let original = d.copy(HOLDER).unwrap();
    let mut restored = crate::tests::domain();
    for task in [HOLDER, SECOND, QUIET, LANDED, CLOSING, NO_TOPIC] {
        let mut row = original.clone();
        row.task = task;
        let link = row.change.as_mut().unwrap();
        link.task = task + 1;
        link.wake = (task != QUIET).then_some(Wall::from_nanos(task));
        link.landed = task == LANDED;
        outputs(&mut restored, Event::Restore { record: Stored::Copy(Box::new(row)) });
        if task != NO_TOPIC {
            outputs(&mut restored, Event::Restore { record: Stored::Subscription(subscription(task)) });
        }
    }
    outputs(&mut restored, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let mut closing = fixtures::holder_context(CLOSING);
    closing.in_grace = true;
    restored.resource_claimed(resources::Name { connector: 1, path: Box::new([]) }, closing);
    let out = outputs(&mut restored, Event::CatchUp);
    for task in [HOLDER, SECOND] {
        let expected = landing_wait(task + 1, 1, Wall::from_nanos(task));
        assert_eq!(wait_report(&out, task), Some(expected.as_slice()));
    }
    for task in [QUIET, LANDED, CLOSING, NO_TOPIC] {
        assert_eq!(wait_report(&out, task), None);
    }
    let out = outputs(&mut restored, Event::Subscribe { subscription: subscription(NO_TOPIC) });
    let expected = landing_wait(NO_TOPIC + 1, 1, Wall::from_nanos(NO_TOPIC));
    assert_eq!(wait_report(&out, NO_TOPIC), Some(expected.as_slice()));
}

#[test]
fn landing_retires_a_later_offer_and_replays_from_the_accepted_commit() {
    let (mut d, mut out) = linked_with(None, true, Wall::from_nanos(42));
    out.clear();
    let copy = d.copies.get_mut(&HOLDER).unwrap();
    let offer = copy.offer.as_mut().unwrap();
    offer.state = CopyOfferState::Standing;
    offer.number = 2;
    offer.commit = [4; 32];
    copy.next_offer = 3;
    finish_change(&mut d, Some(HOLDER), CHANGE, Some(ONTO), &mut out);
    assert_eq!(wait_report(&requests(&mut out), HOLDER), Some([].as_slice()));
    let copy = d.copy(HOLDER).unwrap();
    assert_eq!(copy.offer.as_ref().unwrap().state, CopyOfferState::Retired);
    assert_eq!(
        copy.change,
        Some(crate::CopyChange {
            wake: Some(Wall::from_nanos(42)),
            task: CHANGE,
            offer: 1,
            commit: Some(HEAD),
            landed: true,
            onto: Some(ONTO)
        })
    );
    assert_eq!(copy.due, Some(CopyDue::Replay { from: HEAD, onto: ONTO }));
    assert_eq!(copy.base, BASE, "only the settled replay moves the base");
}

#[test]
fn replacing_one_exits_offers_keeps_number_and_way_for_the_last_256_only() {
    let (d, _) = linked();
    let mut row = d.copy(HOLDER).unwrap().clone();
    let land = row.offer.clone().unwrap();
    let mut hand = land.clone();
    hand.way = Some(b"hand-it-over".as_slice().into());
    hand.recipe_digest = Some([4; 32]);
    hand.state = CopyOfferState::Standing;
    for number in 2..=COPY_OFFER_HISTORY + 3 {
        hand.number = number;
        keep_offer(&mut row, hand.clone(), 0, None, &[]).unwrap();
    }
    assert_eq!(row.offer.as_ref(), Some(&land), "the older landing slot was never replaced");
    let [standing] = row.offers.as_ref() else { panic!("one whole handover offer") };
    assert_eq!(standing.offer, hand);
    assert_eq!(row.older_offers.len(), 255);
    for (number, old) in (4..hand.number).zip(row.older_offers.iter()) {
        assert_eq!((old.number, &old.way, old.landing), (number, &hand.way, false));
    }
}

#[test]
fn ending_without_landing_unlinks_without_reopening_the_accepted_offer() {
    let (mut d, mut out) = linked_with(None, true, Wall::from_nanos(42));
    out.clear();
    assert_eq!(d.copy(HOLDER).unwrap().offer.as_ref().unwrap().state, CopyOfferState::Landed);
    finish_change(&mut d, Some(HOLDER), CHANGE, None, &mut out);
    assert_eq!(wait_report(&requests(&mut out), HOLDER), Some([].as_slice()));
    let copy = d.copy(HOLDER).unwrap();
    assert_eq!(copy.offer.as_ref().unwrap().state, CopyOfferState::Landed);
    assert!(copy.change.is_none() && copy.due.is_none());
}
