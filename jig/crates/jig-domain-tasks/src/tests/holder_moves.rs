//! Resource holders and claimants hear only the context changes they follow.
use super::placed::{PERSON, PLACEMENT, lift, stop};
use super::revisions::{Harness, LIMITS, task, to};
use crate::{
    Active, Cancel, Domain, Event, Hold, HoldKind, Holding, Key, Message, MessageKind, Name, New, Party, Phase,
    Release, Request, Taken, Was, Word, step,
};
use jig_domain_contract::resources::Ask;
use skein_lib::Queue;

const HOLDER: u64 = 1;
const CLAIMANT: u64 = 2;
const TAKING: u16 = 1;
const CLAIMING: u16 = 2;

fn report(h: &mut Harness, connector: u16, path: &[u8]) -> Holding {
    let name = Name { connector, path: Box::new([path.into()]) };
    h.send(Event::Resource { name: name.clone(), hold: HoldKind::Exclusive { taken: Taken::Waits } });
    Holding::Write { resource: name, kind: 1, idle_bound: None }
}

fn pair(mut holder: New, mut claimant: New) -> Harness {
    // The taking is atomic across a task's hold set, so keep both roles live
    // in the same decision using two tasks rather than a partially taken set.
    let mut h = Harness::new();
    holder.holdings = Box::new([report(&mut h, TAKING, b"one"), report(&mut h, TAKING, b"two")]);
    claimant.holdings = Box::new([report(&mut h, CLAIMING, b"waiting")]);
    claimant.dependencies = Box::new([HOLDER]);
    h.make([holder, claimant].into());
    assert!(h.domain.task(HOLDER).expect("holder live").holds_taken);
    assert!(!h.domain.task(CLAIMANT).expect("claimant live").holds_taken);
    h
}

fn assert_moves(h: &Harness, out: &[Request], expected: &[(u64, u16)]) {
    let mut pending = expected.iter();
    for request in out {
        if let Request::ResourceNotice { connector, ask: Ask::HolderMoved { task, context } } = request {
            assert_eq!(pending.next(), Some(&(*task, *connector)), "unexpected moved-holder notice: {request:?}");
            assert_eq!(Some(context.as_ref()), h.domain.task_context(*task).as_deref());
        }
    }
    assert!(pending.next().is_none(), "missing a moved-holder notice: {out:?}");
}

fn release(task: u64) -> Event {
    Event::Release {
        reply_to: to(),
        by: Party::Person(PERSON),
        operation: Release { task, revision: None, again: None, message: None },
    }
}

#[test]
fn holder_phase_and_party_placement_moves_tell_only_the_interested_connector() {
    let mut h = pair(task(HOLDER, &[]), task(CLAIMANT, &[]));
    for (number, connector, was) in [(HOLDER, TAKING, Was::Active(Active::Due)), (CLAIMANT, CLAIMING, Was::Waiting)] {
        let expected = [(number, connector)];
        let out = h.send(Event::HoldTask { task: number, why: Hold::Drift });
        let phase = Phase::Held { was, why: Hold::Drift, source: None };
        assert_eq!(h.domain.task(number).expect("held task").phase, phase);
        assert_moves(&h, &out, &expected);

        for (event, placed, person) in [(stop(number), Some(PLACEMENT), Some(PERSON)), (lift(), None, None)] {
            let out = h.send(event);
            let context = h.domain.task_context(number).expect("still held");
            assert_eq!((context.placed, context.placed_person, &context.phase), (placed, person, &phase));
            assert_moves(&h, &out, &expected);
        }
        let out = h.send(release(number));
        let resumed = if number == HOLDER { Phase::Active(Active::Due) } else { Phase::Waiting };
        assert_eq!(h.domain.task(number).expect("released task").phase, resumed);
        assert_moves(&h, &out, &expected);
    }

    let out = h.send(stop(HOLDER));
    let held = h.domain.task_context(HOLDER).expect("placed holder");
    assert_eq!(
        held.phase,
        Phase::Held { was: Was::Active(Active::Due), why: Hold::Placed { hold: PLACEMENT }, source: None }
    );
    assert_eq!((held.placed, held.placed_person), (Some(PLACEMENT), Some(PERSON)));
    assert_moves(&h, &out, &[(HOLDER, TAKING)]);
}

#[test]
fn setting_and_clearing_a_closer_refreshes_its_holder() {
    const CLOSER: u64 = 3;
    let mut holder = task(HOLDER, &[]);
    holder.flags.ended_by = crate::EndedBy::Closer(crate::Closer { connector: 1, code: 6 });
    holder.authority.delegation.kinds =
        Box::new([crate::AuthorityExecutor::Charter(1), crate::AuthorityExecutor::Procedure(6)]);
    let mut h = pair(holder, task(CLAIMANT, &[]));
    super::closer_funds::start(&mut h, HOLDER, 10);
    super::closer_funds::answer(&mut h, HOLDER, 0, crate::End::Parked);
    assert_eq!(h.domain.task(HOLDER).expect("parked holder").closer, None);

    let out = h.send(Event::CloserBatch { task: HOLDER, number: CLOSER });
    assert_eq!(h.domain.task(HOLDER).expect("holder with closer").closer, Some(CLOSER));
    assert_moves(&h, &out, &[(HOLDER, TAKING)]);

    h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(PERSON),
        operation: Cancel { task: CLOSER, reason: Box::new([]), grace: None, message: None },
    });
    h.send(Event::EffectsSettled { task: CLOSER });
    let out = h.send(Event::Settled { task: CLOSER });
    assert_eq!(h.domain.task(HOLDER).expect("holder without closer").closer, None);
    assert_moves(&h, &out, &[(HOLDER, TAKING)]);
}

#[test]
fn moving_recipes_refreshes_both_live_roles() {
    let holder = super::recipes::result_conversation();
    let mut claimant = super::recipes::result_conversation();
    claimant.number = CLAIMANT;
    let mut h = pair(holder, claimant);
    for (number, connector) in [(HOLDER, TAKING), (CLAIMANT, CLAIMING)] {
        let mut recipes = h.domain.work(number).expect("fixture recipes").clone();
        recipes.revision = 2;
        let mut out = Queue::uncapped();
        assert_eq!(h.domain.move_recipes(&h.env, number, Box::new(recipes.clone()), &mut out).unwrap().0, 2);
        assert_eq!(h.domain.task_context(number).expect("live member").recipes.as_deref(), Some(&recipes));
        assert_moves(&h, &out.into_boxed(), &[(number, connector)]);
    }
}

#[test]
fn restoration_replays_claims_and_holds_without_a_move_notice() {
    let mut h = pair(task(HOLDER, &[]), task(CLAIMANT, &[]));
    let out = h.send(Event::Prepare { reply_to: to(), task: HOLDER });
    assert_moves(&h, &out, &[(HOLDER, TAKING)]);
    assert_eq!(h.domain.task(HOLDER).expect("preparing holder").phase, Phase::Active(Active::Preparing));
    let mut restored = Domain::new(&LIMITS, super::KEPT, 91, 1, super::charters(), crate::tests::catalogue());
    let mut out = Queue::uncapped();
    for key in [Key::Live(HOLDER), Key::Live(CLAIMANT), Key::Ledger(crate::Funder::Period { project: 1, period: 0 })] {
        let record = h.stored.get(&key).expect("saved fixture row").clone();
        step(&mut restored, &h.env, Event::Restore { record }, &mut out);
    }
    step(&mut restored, &h.env, Event::Check, &mut out);
    assert!(restored.checked());
    let holds = restored.standing_holds(TAKING);
    assert_eq!(holds.len(), 2);
    for (task, name) in holds.as_ref() {
        assert_eq!((*task, name.connector), (HOLDER, TAKING));
        assert_eq!(restored.task_context(*task), h.domain.task_context(*task));
    }
    let claims = restored.restored_claims(CLAIMING);
    let [Ask::HoldClaimed { task: CLAIMANT, resource, context }] = claims.as_ref() else {
        panic!("one restored claim: {claims:?}")
    };
    assert_eq!(resource.connector, CLAIMING);
    assert_eq!(Some(context.as_ref()), h.domain.task_context(CLAIMANT).as_deref());
    step(&mut restored, &h.env, Event::Restored, &mut out);
    h.domain = restored;
    assert_eq!(h.domain.task(HOLDER).expect("restored holder").phase, Phase::Active(Active::Due));
    assert_moves(&h, &out.into_boxed(), &[]);
}

#[test]
fn admitting_a_message_without_a_phase_move_does_not_refresh_a_holder() {
    let mut h = pair(task(HOLDER, &[]), task(CLAIMANT, &[]));
    let phase = h.domain.task(HOLDER).expect("holder ready").phase.clone();
    let word = Word {
        forced: false,
        number: 1,
        from: Party::Person(PERSON),
        kind: MessageKind::Words,
        words: b"A word while you're due".as_slice().into(),
        at: h.env.wall,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    };
    let out =
        h.send(Event::Message { reply_to: to(), project: 1, operation: Message { task: HOLDER, word: word.clone() } });
    let context = h.domain.task_context(HOLDER).expect("holder with a message");
    assert_eq!(context.phase, phase);
    assert_eq!(context.inbox.as_ref(), &[word]);
    assert_moves(&h, &out, &[]);
}
