use super::*;
use crate::tests::{collected, fixtures, outputs, step_wait, wait_report, wait_thing};
use crate::{Event, FinishHook, HandedOffer, LandRefusal, Subscriber, Topic};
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
fn finishing_a_land_first_start_releases_its_checkpoint_but_keeps_its_change() {
    const GOAL: u64 = 13;
    const OFFER: u32 = 1;
    let landing = crate::OfferLanding { way: b"land".as_slice().into(), recipe: Box::default(), spend: None };
    let (mut d, mut out) = linked_with(Some(landing), false, Wall::EPOCH);
    for (key, started, expected) in
        [(1, None, CopyOfferState::Standing), (2, Some(GOAL), CopyOfferState::Started { task: GOAL })]
    {
        let key = [key; 16];
        let start = crate::MilestoneStart {
            offer: OFFER,
            project: 1,
            person: 1,
            sign_in: 1,
            key,
            digest: [0; 32],
            budget: None,
            milestone: 0,
            way: b"goal".as_slice().into(),
            after: None,
            documents: None,
            goals: Box::default(),
            made: Box::default(),
            refusal: None,
            landing: Some(CHANGE),
        };
        d.save_milestone_start(HOLDER, start, &mut out);
        assert_eq!(d.copy(HOLDER).unwrap().offer(OFFER).unwrap().state, CopyOfferState::Starting { task: CHANGE });
        d.finish_milestone_start(HOLDER, OFFER, started, &mut out);
        let row = d.copy(HOLDER).unwrap();
        assert_eq!(row.offer(OFFER).unwrap().state, expected);
        assert!(row.milestone_start(OFFER).is_none());
        assert!(d.milestone_accept(1, key).is_none(), "the completed accept no longer owns an unfinished key");
        let linked = row.change.expect("the preliminary landing keeps going");
        assert_eq!((linked.task, linked.offer, linked.landed), (CHANGE, OFFER, false));
    }
}

#[test]
fn a_linked_changes_end_tells_its_chat_in_the_class_its_offers_wake_gives() {
    use crate::Class;
    let accepted = Wall::from_nanos(42);
    // An offer that asked to wake gives the end a waking class; a quiet one, or one a repair made quiet, a kept one.
    for (woken, repair, merge, class) in [
        (true, None, Some(ONTO), Class::Wakes),
        (false, None, Some(ONTO), Class::Kept),
        (true, None, None, Class::Wakes),
        (false, None, None, Class::Kept),
        (true, Some(false), Some(ONTO), Class::Kept),
        (false, Some(true), Some(ONTO), Class::Wakes),
    ] {
        let (mut d, mut out) = linked_with(None, woken, accepted);
        let mut offer = 1;
        if let Some(wake) = repair {
            let update = crate::CopyUpdate {
                wake,
                holder: HOLDER,
                number: 2,
                head: HEAD,
                commit: [4; 32],
                base: BASE,
                hook: false,
                readback: false,
            };
            repaired(&mut d, CHANGE, &update, accepted, &mut out);
            offer = 2;
        }
        out.clear();
        finish_change(&mut d, Some(HOLDER), CHANGE, merge, &mut out);
        let ended = Request::CopyChangeEnded { chat: HOLDER, change: CHANGE, offer, class, merge };
        let told = requests(&mut out);
        assert!(told.contains(&ended), "wake {woken}, repair {repair:?}, merge {merge:?}: {told:?}");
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

#[test]
fn an_offer_view_cuts_its_title_at_sixty_characters_and_serves_only_a_standing_named_offer() {
    let (d, _) = linked();
    let named = d.copy(HOLDER).unwrap().offer.clone().unwrap();
    let mut shown = named.clone();
    shown.state = CopyOfferState::Standing;
    // Sixty-one two-byte characters are cut to sixty whole ones.
    shown.title = "é".repeat(61).into_bytes().into_boxed_slice();
    let view = offer_view(&shown, 0, None).expect("a standing named offer");
    assert_eq!(view.title.as_ref(), "é".repeat(60).as_bytes());
    assert_eq!(view.way.as_deref(), Some(b"land".as_slice()));
    shown.title = "é".repeat(60).into_bytes().into_boxed_slice();
    assert_eq!(offer_view(&shown, 0, None).unwrap().title.as_ref(), "é".repeat(60).as_bytes());
    let mut unnamed = shown.clone();
    unnamed.way = None;
    let mut retired = shown.clone();
    retired.state = CopyOfferState::Retired;
    for (offer, applying, why) in [
        (&unnamed, None, "an old Pair's offer names no exit and is not served"),
        (&retired, None, "a retired offer is not served"),
        (&shown, Some(shown.number), "an offer a repair is applying is not served"),
    ] {
        assert!(offer_view(offer, 0, applying).is_none(), "{why}");
    }
}

const DOCUMENTS: Commit = [5; 32];

/// A chat with one standing delegate offer, the number `number`, kept under `way`.
fn standing_delegate(way: &[u8], number: u32) -> Domain {
    let (mut d, _) = fixtures::opening();
    outputs(&mut d, Event::Subscribe { subscription: subscription(HOLDER) });
    let mut row = CopyRecord::new(HOLDER, 1, BASE);
    let offer = CopyOffer {
        wake: true,
        landing: None,
        kept_at: Wall::EPOCH,
        goals: Box::default(),
        documents: Some(DOCUMENTS),
        number,
        commit: HEAD,
        base: BASE,
        finish: FinishHook::Other,
        title: b"Handover patch".as_slice().into(),
        body: b"Checked changes".as_slice().into(),
        repairs: None,
        state: CopyOfferState::Standing,
        way: Some(way.into()),
        revision: 4,
        recipe: b"old recipe".as_slice().into(),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: Some([7; 32]),
    };
    row.next_offer = number.checked_add(1).expect("a number below the last");
    row.offers = Box::new([CopyExitOffer { offer, saves_after: 0 }]);
    d.copies.insert(HOLDER, row).unwrap();
    d
}

fn current_exit(way: &[u8], revision: u64) -> OfferExit {
    OfferExit {
        landing: None,
        goals: Box::default(),
        way: way.into(),
        revision,
        recipe: b"current recipe".as_slice().into(),
        recipe_digest: Some([8; 32]),
        spend: None,
        prompt: Box::new([]),
        offered_ways: Box::new([way.into()]),
    }
}

/// One refusal of a stale offer: what is kept under `way`, why it is refused, what takes its place, the number
/// of the offer that stands for the same commit and the way it is kept under, and the words the chat is told.
struct Stale {
    way: &'static [u8],
    reason: LandRefusal,
    replacement: Option<OfferExit>,
    stands: Option<(u32, &'static [u8])>,
    words: &'static str,
}

fn not_an_exit(replacement: Option<OfferExit>, stands: Option<(u32, &'static [u8])>, words: &'static str) -> Stale {
    let exits = Box::new([b"land".as_slice().into(), b"change".as_slice().into(), b"goal".as_slice().into()]);
    let reason = LandRefusal::WayNotExit { way: b"hand-it-over".as_slice().into(), exits, again: None };
    Stale { way: b"hand-it-over", reason, replacement, stands, words }
}

#[test]
fn a_stale_offers_refusal_names_why_and_the_offer_that_stands_for_the_same_commit() {
    use crate::{AcceptOffer, ApplicationOutcome, Class, News, OpenBudget};
    const REQUEST: skein_lib::Token = skein_lib::Token::new(5);
    let rows = [
        not_an_exit(
            Some(current_exit(b"change", 6)),
            Some((4, b"change")),
            "Accept of offer 3 refused: way `hand-it-over` is no longer an exit; offer 4 stands for the same commit",
        ),
        not_an_exit(None, None, "Accept of offer 3 refused: way `hand-it-over` is no longer an exit"),
        Stale {
            way: b"goal",
            reason: LandRefusal::RecipeChanged {
                way: b"goal".as_slice().into(),
                offered_revision: 4,
                current_revision: 7,
                again: None,
            },
            replacement: Some(current_exit(b"goal", 7)),
            stands: Some((4, b"goal")),
            words: "Accept of offer 3 refused: way `goal` changed at revision 7 since revision 4; offer 4 stands for the same commit",
        },
    ];
    for Stale { way, reason, replacement, stands, words } in rows {
        let mut d = standing_delegate(way, 3);
        let mut out = Queue::uncapped();
        let call = AcceptOffer { project: 5, task: HOLDER, offer: 3, budget: OpenBudget::AsAllowed };
        let env = crate::tests::env();
        let mut kept_reason = reason.clone();
        d.refuse_stale_offer(&env, REQUEST, REQUEST, Duration::from_secs(60), call, reason, replacement, &mut out);
        let requests = requests(&mut out);
        let mut told = None;
        let mut writes_a_ref = false;
        for request in &requests {
            if let Request::News { task: HOLDER, news: News::Copy { words, .. }, class: Class::Kept, .. } = request {
                assert!(told.is_none(), "the chat is told once");
                told = Some(words.as_ref());
            }
            writes_a_ref |= matches!(request, Request::Save { record: Stored::Writes(_), .. } | Request::Call { .. });
        }
        assert_eq!(told, Some(words.as_bytes()), "the chat is told in these words");
        assert!(!writes_a_ref, "the refusal and the reoffer write no ref and start nothing");
        if let LandRefusal::WayNotExit { again, .. } | LandRefusal::RecipeChanged { again, .. } = &mut kept_reason {
            *again = match stands {
                Some((number, _)) => Some(number),
                None => None,
            };
        } else {
            panic!("a stale refusal: {kept_reason:?}");
        }
        assert_eq!(
            d.application_outcome(REQUEST),
            Some(&ApplicationOutcome::LandRefused { task: HOLDER, offer: 3, reason: kept_reason }),
            "the refusal is kept to answer a repeated accept alike"
        );
        assert!(requests.contains(&Request::ApplicationDone { request: REQUEST, token: REQUEST }));
        let copy = d.copy(HOLDER).unwrap();
        let Some((number, kept_way)) = stands else {
            let state = copy.offer(3).expect("the refused offer stands").state;
            assert_eq!((state, copy.next_offer), (CopyOfferState::Standing, 4));
            continue;
        };
        assert!(copy.offer(3).is_none(), "the stale offer is replaced");
        let mut recorded = false;
        for old in &copy.older_offers {
            recorded |= old.number == 3 && old.way.as_deref() == Some(way);
        }
        assert!(recorded, "its number and way are kept");
        let kept = copy.offer(number).expect("the replacement stands");
        assert_eq!(kept.state, CopyOfferState::Standing);
        assert_eq!((kept.commit, kept.documents), (HEAD, Some(DOCUMENTS)), "for the same commit and documents");
        assert_eq!(kept.way.as_deref(), Some(kept_way));
        assert_eq!(copy.next_offer, number.checked_add(1).expect("a number below the last"));
    }
}
