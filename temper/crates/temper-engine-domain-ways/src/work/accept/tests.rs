use super::*;
use forge::{CopyChange, CopyOfferState as State, LandRefusal as Why};
use temper_engine_step_kit::goal_hold;

const PIN: [u8; 32] = [0x73; 32];
const LIVE_CHANGE: CopyChange =
    CopyChange { wake: None, task: 88, offer: 1, commit: Some([3; 32]), landed: false, onto: None };

fn pinned_holder() -> tasks::RunContext {
    let mut row = goal_hold::holder(Box::new([]));
    pin_branch(row.recipes.as_deref_mut().expect("the work's recipes"), PIN);
    row
}

#[test]
fn a_bound_work_root_reads_its_saved_offer_pin() {
    assert_eq!(offered_branch(&pinned_holder()), Some(PIN));
}

#[test]
fn an_offer_pin_cannot_substitute_for_a_bound_recipe() {
    let mut row = pinned_holder();
    row.recipe = None;
    assert_eq!(offered_branch(&row), None);
}

fn offer(state: State) -> forge::CopyOffer {
    forge::CopyOffer {
        wake: false,
        landing: None,
        kept_at: skein_lib::Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 2,
        commit: [2; 32],
        base: [1; 32],
        finish: forge::FinishHook::None,
        title: Box::new([]),
        body: Box::new([]),
        repairs: Some(forge::CopyRepair { change: 88, head: [4; 32] }),
        state,
        way: Some(b"land".as_slice().into()),
        revision: 0,
        recipe: Box::new([]),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: None,
    }
}

fn selected(
    person: u64,
    ask: u32,
    state: Option<State>,
    live: bool,
    change: Option<CopyChange>,
    live_way: Option<&[u8]>,
) -> Result<Selected, Why> {
    let project = 1;
    let task = 2;
    let holder = if live { Some(Holder { project, claimed: false, closed: false, requester: Some(1) }) } else { None };
    let copy = if let Some(state) = state {
        let mut row = forge::CopyRecord::new(task, 1, [1; 32]);
        row.next_offer = 3;
        row.offer = Some(offer(state));
        row.change = change;
        Some(row)
    } else {
        None
    };
    let call = forge::AcceptOffer { project, task, offer: ask, budget: forge::OpenBudget::AsAllowed };
    select(person, call, copy.as_ref(), holder.as_ref(), None, live_way)
}

fn refusal(person: u64, ask: u32, offer: Option<State>, live: bool, change: Option<CopyChange>, why: Why) {
    let Err(reason) = selected(person, ask, offer, live, change, None) else { panic!("selected an offer") };
    assert_eq!(reason, why);
}

#[test]
fn only_the_opening_way_can_pass_the_busy_check() {
    let change = LIVE_CHANGE.task;
    for (way, wanted) in [(b"land".as_slice(), Ok(Some(change))), (b"ship", Err(Why::Busy { change }))] {
        let selection = selected(1, 2, Some(State::Standing), true, Some(LIVE_CHANGE), Some(way));
        let repair = match selection {
            Ok(selected) => Ok(selected.repair),
            Err(why) => Err(why),
        };
        assert_eq!(repair, wanted);
    }
}

#[test]
fn a_preliminary_landing_opens_waits_or_updates_only_in_its_way() {
    const LAND: &[u8] = b"land";
    const SHIP: &[u8] = b"ship";
    const CHANGE: u64 = 88;
    let mut offer = offer(State::Standing);
    offer.way = Some(b"goal".as_slice().into());
    offer.recipe_digest = Some(PIN);
    let live = CopyChange { wake: None, task: CHANGE, offer: 1, commit: Some([3; 32]), landed: false, onto: None };
    let own = CopyChange { offer: offer.number, ..live };
    let cases = [
        (None, None, offer.repairs, Ok(LandingStep::Open)),
        (Some(own), Some(LAND), None, Ok(LandingStep::Wait(CHANGE))),
        (Some(live), Some(LAND), offer.repairs, Ok(LandingStep::Update(CHANGE))),
        (Some(live), Some(LAND), None, Err(Why::Busy { change: CHANGE })),
        (Some(live), Some(SHIP), offer.repairs, Err(Why::Busy { change: CHANGE })),
    ];
    for (change, way, repairs, expected) in cases {
        offer.repairs = repairs;
        assert_eq!(landing_step(&offer, LAND, change, way), expected);
    }
}

fn kept(offer: forge::CopyOffer, change: Option<CopyChange>) -> forge::CopyRecord {
    let mut row = forge::CopyRecord::new(2, 1, [1; 32]);
    row.next_offer = 3;
    row.offer = Some(offer);
    row.change = change;
    row
}

/// What accepting the kept offer opens: its landing step, the change its work waits behind, the repair it applies.
#[expect(clippy::type_complexity, reason = "the three things an accept opens, read together")]
fn step(
    offer: forge::CopyOffer,
    change: Option<CopyChange>,
    phase: Option<tasks::Phase>,
    live_way: Option<&[u8]>,
) -> Result<(Option<LandingStep>, Option<u64>, Option<u64>), Why> {
    let copy = kept(offer, change);
    let holder = Holder { project: 1, claimed: false, closed: false, requester: Some(1) };
    let call = forge::AcceptOffer { project: 1, task: 2, offer: 2, budget: forge::OpenBudget::AsAllowed };
    let selected = select(1, call, Some(&copy), Some(&holder), phase.as_ref(), live_way)?;
    Ok((selected.landing, selected.after, selected.repair))
}

#[test]
fn an_offer_opens_nothing_first_unless_it_pins_a_landing_and_then_the_next_accept_waits_on_it() {
    const CHANGE: u64 = LIVE_CHANGE.task;
    let goal = |landing: Option<forge::OfferLanding>, digest: Option<[u8; 32]>| forge::CopyOffer {
        landing,
        way: Some(b"goal".as_slice().into()),
        recipe_digest: digest,
        repairs: None,
        ..offer(State::Standing)
    };
    let pin = || forge::OfferLanding { way: b"land".as_slice().into(), recipe: Box::default(), spend: Some(105) };
    let own = CopyChange { offer: 2, ..LIVE_CHANGE };
    let running = tasks::Phase::Waiting;
    let ended = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::default() });
    // At the copy's base there is no landing to pin: the goal starts at once, behind nothing.
    let at_base = step(goal(None, Some(PIN)), None, None, None);
    assert_eq!(at_base, Ok((None, None, None)));
    // A goal waits behind the live change that is not its own landing, unless that change has ended.
    let behind = step(goal(None, Some(PIN)), Some(LIVE_CHANGE), Some(running.clone()), Some(b"goal"));
    assert_eq!(behind, Ok((None, Some(CHANGE), None)));
    let after_end = step(goal(None, Some(PIN)), Some(LIVE_CHANGE), Some(ended), Some(b"goal"));
    assert_eq!(after_end, Ok((None, None, None)));
    // Past the base the offer pins its landing: the first accept opens it, a retried accept waits on the one
    // it opened, and a live change of another offer refuses.
    let first = step(goal(Some(pin()), Some(PIN)), None, None, None);
    assert_eq!(first, Ok((Some(LandingStep::Open), None, None)));
    let retried = step(goal(Some(pin()), Some(PIN)), Some(own), Some(running.clone()), Some(b"land"));
    assert_eq!(retried, Ok((Some(LandingStep::Wait(CHANGE)), None, None)));
    let other = step(goal(Some(pin()), Some(PIN)), Some(LIVE_CHANGE), Some(running.clone()), Some(b"land"));
    assert_eq!(other, Err(Why::Busy { change: CHANGE }));
}

#[test]
fn an_offer_already_started_names_the_task_it_started() {
    for state in [State::Started { task: 9 }, State::Starting { task: 9 }] {
        refusal(1, 2, Some(state), true, None, Why::Started { task: 9 });
    }
}

#[test]
fn accepting_needs_an_open_copy_with_a_named_offer() {
    let holder = Holder { project: 1, claimed: false, closed: false, requester: Some(1) };
    let closing = Holder { closed: true, ..holder };
    let named = kept(offer(State::Standing), None);
    let mut unnamed = named.clone();
    unnamed.offer.as_mut().unwrap().way = None;
    let call = forge::AcceptOffer { project: 1, task: 2, offer: 2, budget: forge::OpenBudget::AsAllowed };
    for (copy, holder, expected) in [
        (None, Some(&holder), Some(Why::NoCopy)),
        (Some(&named), None, Some(Why::Ended)),
        (Some(&named), Some(&closing), Some(Why::Ended)),
        (Some(&unnamed), Some(&holder), Some(Why::NoOffer)),
        (Some(&named), Some(&holder), None),
    ] {
        let result = select(1, call, copy, holder, None, None);
        assert_eq!(result.err(), expected);
    }
}
#[test]
fn only_requester() {
    refusal(9, 2, Some(State::Standing), true, None, Why::NotRequester { person: 1 });
}
#[test]
fn no_such_offer() {
    refusal(1, 3, Some(State::Standing), true, None, Why::NoOffer);
}
#[test]
fn a_replaced_offer_names_its_own_ways_successor() {
    const SHIP: &[u8] = b"ship";
    const SHIP_HEAD: [u8; 32] = [3; 32];
    let land = forge::CopyOffer { number: 4, ..offer(State::Standing) };
    let mut copy = kept(land, None);
    copy.next_offer = 5;
    copy.offers = Box::new([forge::CopyExitOffer {
        offer: forge::CopyOffer { number: 3, way: Some(SHIP.into()), commit: SHIP_HEAD, ..offer(State::Standing) },
        saves_after: 0,
    }]);
    copy.older_offers =
        Box::new([forge::OlderOffer { number: 2, way: Some(SHIP.into()), landing: true, started: None }]);
    let holder = Holder { project: 1, claimed: false, closed: false, requester: Some(1) };
    let accept = |offer| {
        let call = forge::AcceptOffer { project: 1, task: 2, offer, budget: forge::OpenBudget::AsAllowed };
        select(1, call, Some(&copy), Some(&holder), None, None)
    };
    for (number, expected) in [(1, Why::NoOffer), (2, Why::Superseded { newest: 3 })] {
        assert_eq!(accept(number).unwrap_err(), expected, "offer {number}");
    }
    let ship = accept(3).expect("the newer landing offer does not replace ship").offer.offer;
    assert_eq!((ship.way.as_deref(), ship.commit), (Some(SHIP), SHIP_HEAD));
}
#[test]
fn retired_offer() {
    refusal(1, 2, Some(State::Retired), true, None, Why::Retired);
}
#[test]
fn accepted_offer_without_a_change_did_not_land() {
    refusal(1, 2, Some(State::Landed), true, None, Why::NotLanded);
}
#[test]
fn accepted_offer_names_the_change_still_landing() {
    refusal(1, 2, Some(State::Landed), true, Some(LIVE_CHANGE), Why::Landing { task: LIVE_CHANGE.task });
}
#[test]
fn accepted_offer_has_landed_when_its_change_has_landed() {
    let landed = CopyChange { landed: true, onto: Some([4; 32]), ..LIVE_CHANGE };
    refusal(1, 2, Some(State::Landed), true, Some(landed), Why::Landed);
}
#[test]
fn busy_copy_names_its_live_change() {
    refusal(1, 2, Some(State::Standing), true, Some(LIVE_CHANGE), Why::Busy { change: LIVE_CHANGE.task });
}
#[test]
fn ended_wins_over_the_missing_offer() {
    refusal(9, 5, Some(State::Standing), false, Some(LIVE_CHANGE), Why::Ended);
}

#[test]
fn an_accepted_offer_gives_the_work_only_the_inputs_its_exit_takes() {
    let mut delivered = offer(State::Standing);
    delivered.title = b"The chat's edit".as_slice().into();
    delivered.body = b"Checked changes".as_slice().into();
    delivered.documents = Some([9; 32]);
    let titled: Box<[u8]> = b"The chat's edit".as_slice().into();
    let whole: Box<[u8]> = b"The chat's edit\n\nChecked changes".as_slice().into();
    // (what the exit takes, the words the work starts with, the documents it starts from)
    for (takes, words, documents) in [
        (&[Take::Words, Take::Documents][..], &whole, Some([9; 32])),
        (&[Take::Documents], &titled, Some([9; 32])),
        (&[Take::Words], &whole, None),
        (&[Take::Diff, Take::Branch], &titled, None),
        (&[], &titled, None),
    ] {
        assert_eq!(offer_inputs(&delivered, takes), (words.clone(), documents), "{takes:?}");
    }
    delivered.documents = None;
    assert_eq!(offer_inputs(&delivered, &[Take::Documents]).1, None, "an offer with no documents hands none on");
}

#[expect(clippy::disallowed_methods, reason = "a goal's after names are collected from a test's rows")]
fn goal(name: &str, after: &[&str]) -> forge::OfferGoal {
    forge::OfferGoal {
        name: name.as_bytes().into(),
        title: name.as_bytes().into(),
        after: after.iter().map(|name| Box::<[u8]>::from(name.as_bytes())).collect(),
        budget: 2_000,
        budget_line: Some(4),
        words: Box::new([]),
    }
}

fn milestone(
    goals: &[forge::OfferGoal],
    made: &[u64],
    after: Option<u64>,
    landing: Option<u64>,
) -> forge::MilestoneStart {
    forge::MilestoneStart {
        offer: 1,
        project: 1,
        person: 1,
        sign_in: 1,
        key: [1; 16],
        digest: [1; 32],
        budget: None,
        milestone: 2,
        way: b"milestone".as_slice().into(),
        after,
        documents: None,
        goals: goals.into(),
        made: made.into(),
        refusal: None,
        landing,
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the expected dependencies are collected for a slice compare"
)]
fn goals_wait_for_the_goals_they_follow_and_for_the_chats_live_change() {
    use crate::work::accept::milestone::goal_dependencies;
    use jig_domain_core::Dependency::Existing;
    const SHAPE: u64 = 3;
    const READS: u64 = 4;
    const CHANGE: u64 = 9;
    let goals = [
        goal("shape", &[]),
        goal("reads", &["shape"]),
        goal("pages", &["shape", "reads"]),
        goal("odd", &["pages", "shape"]),
    ];
    let made = [SHAPE, READS];
    // The chat's own change, kept by the accept as a wait or as the landing it selected, or none.
    for (after, landing, change) in
        [(None, None, None), (Some(CHANGE), None, Some(CHANGE)), (None, Some(CHANGE), Some(CHANGE))]
    {
        let waits = |index: usize, follows: &[u64]| {
            let start = milestone(&goals, &made[..index.min(made.len())], after, landing);
            let expected: Vec<_> = follows.iter().copied().chain(change).map(Existing).collect();
            assert_eq!(
                goal_dependencies(&start, &goals[index]).as_ref(),
                expected.as_slice(),
                "goal {index} with {after:?} {landing:?}"
            );
        };
        waits(0, &[]);
        waits(1, &[SHAPE]);
        waits(2, &[SHAPE, READS]);
        // A goal follows only those already made, in the order it names them.
        waits(3, &[SHAPE]);
    }
}
