use super::*;
use forge::{CopyChange, CopyOfferState as State, LandRefusal as Why};

fn selected(
    person: u64,
    ask: u32,
    state: Option<State>,
    live: bool,
    busy: bool,
    repairs: Option<forge::CopyRepair>,
) -> Result<Selected, Why> {
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
    let (mut domain, env, _) = crate::tests::live_task(None, executor);
    let task = crate::tests::make_task(&mut domain, &env, None, executor, tasks::Party::Person(1));
    let project =
        jig_domain_core::test_access::core(&domain.engine).tasks.task(task).expect("live holder fixture").project;
    let task = if live { task } else { task.checked_add(1).expect("fixture task") };
    if let Some(state) = state {
        let mut row = forge::CopyRecord::new(task, 1, [1; 32]);
        row.next_offer = 3;
        row.offer = Some(forge::CopyOffer {
            kept_at: skein_lib::Wall::EPOCH,
            goals: Box::default(),
            documents: None,
            number: 2,
            commit: [2; 32],
            base: [1; 32],
            finish: forge::FinishHook::None,
            title: Box::new([]),
            body: Box::new([]),
            repairs,
            state,
            way: None,
            revision: 0,
            recipe: Box::new([]),
            spend: None,
            prompt: Box::new([]),
            hook: None,
            recipe_digest: None,
        });
        if busy {
            row.change = Some(CopyChange { task: 88, offer: 1, commit: Some([3; 32]), landed: false, onto: None });
        }
        domain.forge.restore_begin(env.wall);
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Copy(Box::new(row)) },
            &mut Queue::uncapped(),
        );
    }
    let call = forge::AcceptOffer { project, task, offer: ask, budget: forge::OpenBudget::AsAllowed };
    // Decide names the holder even when its executor has no run.
    let context = jig_domain_core::test_access::core(&domain.engine).tasks.task_context(call.task);
    select(&domain, &env, person, call, context.as_deref())
}

fn refusal(person: u64, ask: u32, offer: Option<State>, live: bool, busy: bool, why: Why) {
    let Err(reason) = selected(person, ask, offer, live, busy, None) else { panic!("selected an offer") };
    assert_eq!(reason, why);
}

#[test]
fn a_repair_of_the_live_change_passes_the_busy_check() {
    let change = 88;
    for (repairing, wanted) in [(change, Ok(change)), (89, Err(Why::Busy { change }))] {
        let repairs = forge::CopyRepair { change: repairing, head: [4; 32] };
        let selected = match selected(1, 2, Some(State::Standing), true, true, Some(repairs)) {
            Ok(Selected { offer, .. }) => Ok(offer.offer.repairs.expect("the selected offer names its repair").change),
            Err(why) => Err(why),
        };
        assert_eq!(selected, wanted);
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
fn superseded_offer_names_newest() {
    refusal(1, 1, Some(State::Standing), true, false, Why::Superseded { newest: 2 });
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
