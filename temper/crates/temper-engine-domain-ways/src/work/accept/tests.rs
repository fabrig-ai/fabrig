use super::*;
use forge::{CopyChange, CopyOfferState as State, LandRefusal as Why};
use temper_engine_step_kit::goal_hold;

const PIN: [u8; 32] = [0x73; 32];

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
    busy: bool,
    live_way: Option<&[u8]>,
) -> Result<Selected, Why> {
    let project = 1;
    let task = 2;
    let holder = if live { Some(Holder { project, claimed: false, closed: false, requester: Some(1) }) } else { None };
    let copy = if let Some(state) = state {
        let mut row = forge::CopyRecord::new(task, 1, [1; 32]);
        row.next_offer = 3;
        row.offer = Some(offer(state));
        if busy {
            row.change = Some(CopyChange { task: 88, offer: 1, commit: Some([3; 32]), landed: false, onto: None });
        }
        Some(row)
    } else {
        None
    };
    let call = forge::AcceptOffer { project, task, offer: ask, budget: forge::OpenBudget::AsAllowed };
    select(person, call, copy.as_ref(), holder.as_ref(), None, live_way)
}

fn refusal(person: u64, ask: u32, offer: Option<State>, live: bool, busy: bool, why: Why) {
    let Err(reason) = selected(person, ask, offer, live, busy, None) else { panic!("selected an offer") };
    assert_eq!(reason, why);
}

#[test]
fn only_the_opening_way_can_pass_the_busy_check() {
    let change = 88;
    for (way, wanted) in [(b"land".as_slice(), Ok(Some(change))), (b"ship", Err(Why::Busy { change }))] {
        let selection = selected(1, 2, Some(State::Standing), true, true, Some(way));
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
    let live = CopyChange { task: CHANGE, offer: 1, commit: Some([3; 32]), landed: false, onto: None };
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

#[test]
fn no_copy() {
    refusal(1, 2, None, true, false, Why::NoCopy);
}
#[test]
fn ended_copy() {
    refusal(1, 2, Some(State::Standing), false, false, Why::Ended);
}
#[test]
fn only_requester() {
    refusal(9, 2, Some(State::Standing), true, false, Why::NotRequester { person: 1 });
}
#[test]
fn no_such_offer() {
    refusal(1, 3, Some(State::Standing), true, false, Why::NoOffer);
}
#[test]
fn an_unrecorded_number_is_not_superseded_by_the_landing_slot() {
    refusal(1, 1, Some(State::Standing), true, false, Why::NoOffer);
}
#[test]
fn retired_offer() {
    refusal(1, 2, Some(State::Retired), true, false, Why::Retired);
}
#[test]
fn landed_offer() {
    refusal(1, 2, Some(State::Landed), true, false, Why::Landed);
}
#[test]
fn busy_copy_names_its_live_change() {
    refusal(1, 2, Some(State::Standing), true, true, Why::Busy { change: 88 });
}
#[test]
fn ended_wins_over_the_missing_offer() {
    refusal(9, 5, Some(State::Standing), false, true, Why::Ended);
}
