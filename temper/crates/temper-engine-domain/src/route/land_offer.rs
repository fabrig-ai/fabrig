//! Land this, as the requester of a copy (temper/docs/design/domain/copies/offers.md, 3).
use super::{Decision, Domain, Limits, Work, core, forge, forge_route, opened, people, tasks, work::Admission};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, Id, Queue, Token, bytes};
use temper_engine_domain_ways::{RECIPE_CHANGE, RECIPE_OFFERS, work::change::change_text};

#[derive(Hash, Debug)]
pub(crate) struct ReadHolder {
    admission: Admission,
    call: forge::LandOffer,
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    call: forge::LandOffer,
) {
    if domain.tasks().task(call.task).is_none() && domain.forge.copy(call.task).is_none() {
        // Release erases the copy's live row; jig's ended task still names its holds.
        let read = crate::boundary::Read::LandHolder(ReadHolder { admission, call });
        if let Ok(waiter) = domain.archive_reads.insert(Some(read)) {
            super::emit(
                decision,
                &env.limits,
                crate::Delivery::Load {
                    waiter: waiter.token(),
                    range: crate::Range::Core(crate::CoreRange::TaskResult { task: call.task }),
                    after: None,
                },
            );
        } else {
            super::applications::finished(domain, admission.request, Err(people::Again::Busy));
        }
        return;
    }
    let selected = select(domain, env, person, call);
    let mut out = Queue::uncapped();
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    if let Ok(offer) = &selected
        && let Some(repair) = offer.offer.repairs
        && let Some(copy) = domain.forge.copy(call.task)
        && let Some(linked) = copy.change
        && linked.task == repair.change
        && !linked.landed
    {
        domain.forge.repair_opening(&judge, request, token, retention, offer, linked.task, &mut out);
        forge_route::outputs(domain, env, decision, &mut out);
        return;
    }
    let member = match selected {
        Ok(offer) => prepare(domain, env, person, call, offer),
        Err(why) => Err(refused(call, why)),
    };
    match member {
        Ok((member, offer)) => {
            if domain.forge.offer_opening(&judge, request, token, retention, offer, &mut out) {
                domain.work.push(Work::Core(core::Event::ApplicationPart {
                    request,
                    ask: Box::new(people::Ask::Create { project: call.project, batch: Box::new([member]) }),
                }));
            }
        }
        Err(outcome) => {
            domain.forge.opening(&judge, request, token, retention, Some(outcome), &mut out);
        }
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Option<Box<[crate::Record]>>,
) {
    let Some(crate::boundary::Read::LandHolder(ReadHolder { admission, call })) =
        crate::archive::take_read(domain, waiter)
    else {
        return;
    };
    domain.archive_reads.retire(Id::from_token(waiter));
    let Some(rows) = rows else {
        super::applications::finished(domain, admission.request, Err(people::Again::Busy));
        return;
    };
    let mut reason = forge::LandRefusal::NoCopy;
    for row in &rows {
        if let crate::Record::Core(core::Record::Tasks(tasks::Stored::Ended(holder))) = row
            && holder.number == call.task
            && holder.project == call.project
            && holds_copy(domain, env, holder)
        {
            reason = forge::LandRefusal::Ended;
            break;
        }
    }
    let mut out = Queue::uncapped();
    let judge = crate::translate::environment_forge(env);
    domain.forge.opening(
        &judge,
        admission.request,
        admission.token,
        admission.retention,
        Some(refused(call, reason)),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}

fn holds_copy(domain: &Domain, env: &Env<Limits>, holder: &tasks::TaskRecord) -> bool {
    for holding in &holder.holdings {
        let tasks::Holding::Write { resource, kind: 1 } = holding else { continue };
        let Some(name) =
            forge::routing::forge_name(domain.config.forge_connector, resource, env.limits.forge.name_bytes)
        else {
            continue;
        };
        let Some(repository) = domain.forge.repository_tag(holder.project, forge::tag(name.forge, name.repository))
        else {
            continue;
        };
        let Some(branch) = forge::routing::tree_branch(
            &repository,
            holder.root,
            b'o',
            holder.number,
            None,
            env.limits.forge.name_bytes,
        ) else {
            continue;
        };
        if forge::routing::branch_what(&branch, env.limits.forge.name_bytes) == Some(name.what) {
            return true;
        }
    }
    false
}

fn prepare(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::LandOffer,
    offer: forge::HandedOffer,
) -> Result<(people::Member, forge::HandedOffer), forge::ApplicationOutcome> {
    let core_error = forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
    let holder = domain.tasks().task(call.task).ok_or(core_error.clone())?;
    let repository = domain.forge.repository_tag(call.project, offer.repository).ok_or(core_error.clone())?;
    let branch =
        forge::routing::tree_branch(&repository, holder.root, b'o', call.task, None, env.limits.forge.name_bytes)
            .ok_or(core_error.clone())?;
    let text = offer_change_text(domain, holder).ok_or(core_error)?;
    let commit = forge::commit_text(&offer.offer.commit);
    let base = repository.landing.clone();
    let words = bytes::concat(&[
        b"Landed by person ",
        Decimal::of(person).as_bytes(),
        b" from offer ",
        Decimal::of(u64::from(call.offer)).as_bytes(),
        b" of task ",
        Decimal::of(call.task).as_bytes(),
        b" at ",
        &commit,
        b" into ",
        &base,
        b".\n\n",
        &offer.offer.body,
    ]);
    let source = forge_route::OpenedSource {
        title: offer.offer.title.clone(),
        parameter: bytes::concat(&[&branch, b":", &commit]),
        handed: Some(forge_route::HandedSource { holder: call.task, text: text.into() }),
    };
    let member = opened::build(domain, env, person, &repository, base, call.budget, words, source)?;
    Ok((member, offer))
}

pub(super) fn offer_change_text<'a>(domain: &'a Domain, holder: &tasks::TaskRecord) -> Option<&'a [u8]> {
    let recipes = domain.core().work(holder.number)?;
    let recipe = recipes.named(holder.recipe.as_deref()?)?;
    let name = change_text(&recipe.parameters, RECIPE_OFFERS)?;
    let change = recipes.named(name)?;
    change_text(&change.parameters, RECIPE_CHANGE)
}

fn select(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::LandOffer,
) -> Result<forge::HandedOffer, forge::LandRefusal> {
    use forge::LandRefusal as No;
    let holder = domain.tasks().task(call.task);
    if let Some(row) = holder
        && row.project != call.project
    {
        return Err(No::NoCopy);
    }
    let copy = domain.forge.copy(call.task);
    if copy.is_none() {
        let Some(row) = holder else { return Err(No::NoCopy) };
        if !holds_copy(domain, env, row) {
            return Err(No::NoCopy);
        }
    }
    let holder = holder.ok_or(No::Ended)?;
    if let tasks::Phase::Closing(_) | tasks::Phase::Ended(_) = holder.phase {
        return Err(No::Ended);
    }
    let requester = super::decided::person(domain, call.task).ok_or(No::NotRequester { person: 0 })?;
    if requester != person {
        return Err(No::NotRequester { person: requester });
    }
    let copy = copy.ok_or(No::NoOffer)?;
    let offer = copy.offer.as_ref().ok_or(No::NoOffer)?;
    if call.offer == 0 || call.offer > offer.number {
        return Err(No::NoOffer);
    }
    if call.offer < offer.number || offer.state == forge::CopyOfferState::Superseded {
        return Err(No::Superseded { newest: offer.number });
    }
    match offer.state {
        forge::CopyOfferState::Retired => return Err(No::Retired),
        forge::CopyOfferState::Landed => return Err(No::Landed),
        forge::CopyOfferState::Standing | forge::CopyOfferState::Superseded => {}
    }
    if let Some(change) = copy.change
        && !change.landed
    {
        match offer.repairs {
            Some(repair) if repair.change == change.task => {}
            Some(_) | None => return Err(No::Busy { change: change.task }),
        }
    }
    Ok(forge::HandedOffer { holder: call.task, repository: copy.repository, offer: offer.clone() })
}

fn refused(call: forge::LandOffer, reason: forge::LandRefusal) -> forge::ApplicationOutcome {
    forge::ApplicationOutcome::LandRefused { task: call.task, offer: call.offer, reason }
}

// The synchronous Create part establishes provenance before a due procedure can take the source.
pub(super) fn creation(domain: &mut Domain, env: &Env<Limits>, request: Token, outcome: &people::Outcome) {
    let people::Outcome::Created { first, .. } = outcome else { return };
    let Some(offer) = domain.forge.opening_offer(request) else { return };
    let pin = if offer.offer.finish == forge::FinishHook::Other { Some(offer.offer.base) } else { None };
    let Some(context) = domain.tasks().run_context(*first) else { return };
    forge_route::register_handed(domain, env, &context, offer.holder, pin);
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge::{CopyChange, CopyOfferState as State, LandRefusal as Why};

    fn refusal(person: u64, ask: u32, offer: Option<State>, live: bool, busy: bool, why: Why) {
        let executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
        let (mut domain, env, _) = crate::tests::live_task(None, executor);
        let task = crate::tests::make_task(&mut domain, &env, None, executor, tasks::Party::Person(1));
        let project = domain.tasks().task(task).unwrap().project;
        let task = if live { task } else { task.checked_add(1).expect("fixture task") };
        if let Some(state) = offer {
            let mut row = forge::CopyRecord::new(task, 1, [1; 32]);
            row.next_offer = 3;
            row.offer = Some(forge::CopyOffer {
                number: 2,
                commit: [2; 32],
                base: [1; 32],
                finish: forge::FinishHook::None,
                title: Box::new([]),
                body: Box::new([]),
                repairs: None,
                state,
            });
            if busy {
                row.change = Some(CopyChange { task: 88, offer: 1, commit: Some([3; 32]), landed: false, onto: None });
            }
            domain.forge.restore_begin(env.wall);
            domain.forge.restore_begin(env.wall);
            forge::step(
                &mut domain.forge,
                &env.with(env.limits.forge),
                forge::Event::Restore { record: forge::Stored::Copy(row) },
                &mut Queue::uncapped(),
            );
        }
        let call = forge::LandOffer { project, task, offer: ask, budget: forge::OpenBudget::AsAllowed };
        let Err(reason) = select(&domain, &env, person, call) else { panic!("selected an offer") };
        assert_eq!(reason, why);
    }

    #[test]
    fn a_repair_of_the_live_change_passes_the_busy_check() {
        let change = 88;
        for (repairing, wanted) in [(change, Ok(change)), (89, Err(Why::Busy { change }))] {
            let executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
            let (mut domain, env, _) = crate::tests::live_task(None, executor);
            let task = crate::tests::make_task(&mut domain, &env, None, executor, tasks::Party::Person(1));
            let project = domain.tasks().task(task).unwrap().project;
            let repairs = forge::CopyRepair { change: repairing, head: [4; 32] };
            let mut row = forge::CopyRecord::new(task, 1, [1; 32]);
            row.change = Some(CopyChange { task: change, offer: 1, commit: Some([4; 32]), landed: false, onto: None });
            row.offer = Some(forge::CopyOffer {
                number: 2,
                commit: [5; 32],
                base: [1; 32],
                finish: forge::FinishHook::None,
                title: Box::new([]),
                body: Box::new([]),
                repairs: Some(repairs),
                state: State::Standing,
            });
            domain.forge.restore_begin(env.wall);
            forge::step(
                &mut domain.forge,
                &env.with(env.limits.forge),
                forge::Event::Restore { record: forge::Stored::Copy(row) },
                &mut Queue::uncapped(),
            );
            let call = forge::LandOffer { project, task, offer: 2, budget: forge::OpenBudget::AsAllowed };
            let selected = match select(&domain, &env, 1, call) {
                Ok(offer) => Ok(offer.offer.repairs.unwrap().change),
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
}
