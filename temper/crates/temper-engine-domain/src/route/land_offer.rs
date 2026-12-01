//! Accept an offer, as the requester of a copy (temper/docs/design/domain/copies/offers.md, 3).
mod delegate;
pub(crate) mod milestone;

use super::{
    Decision, Domain, Limits, core, forge, forge_route, opened, people, tasks,
    work::{self, Admission},
};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Batch, Op},
    requests::ApplicationScope,
};
use skein_lib::{Decimal, Env, Id, List, Queue, Token, bytes};
use temper_engine_domain_ways::work::offers::{exits, select_exit};
use temper_engine_domain_ways::{
    RECIPE_CHANGE,
    work::change::{change_text, offer_recipe},
};
use temper_protocol_temper_dir::ExitKind;

#[derive(Hash, Debug)]
pub(crate) struct ReadHolder {
    admission: Admission,
    call: forge::AcceptOffer,
}

#[expect(clippy::too_many_arguments, reason = "the offer admission includes the holder and creating offer")]
pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    caller: milestone::Caller,
    person: u64,
    call: forge::AcceptOffer,
    holder: Option<&tasks::RunContext>,
    creating: Option<&work::CreatingOffer>,
) {
    if milestone::resume_admitted(domain, env, decision, admission, person, caller, call) {
        return;
    }
    if holder.is_none() && domain.forge.copy(call.task).is_none() {
        // Release erases the copy's live row; jig's ended task still names its holds.
        let read = crate::boundary::Read::LandHolder(ReadHolder { admission, call });
        if let Ok(waiter) = domain.archive_reads.insert(Some(read)) {
            let range = crate::Range::Core(crate::CoreRange::TaskResult { task: call.task });
            super::emit(decision, &env.limits, crate::Delivery::Load { waiter: waiter.token(), range, after: None });
        } else {
            super::applications::finished(domain, admission.request, Err(people::Again::Busy));
        }
        return;
    }
    let selected = select(domain, env, person, call, holder);
    let mut out = Queue::uncapped();
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let selected = match selected {
        Ok(selected) => selected,
        Err(why) => {
            domain.forge.opening(&judge, request, token, retention, Some(refused(call, why)), &mut out);
            forge_route::outputs(domain, env, decision, &mut out);
            return;
        }
    };
    let Selected { offer, repair, after } = selected;
    match check_exit(domain, env, decision, call.project, person, &offer.offer) {
        ExitCheck::Stale { reason, replacement } => {
            domain.forge.refuse_stale_offer(&judge, request, token, retention, call, reason, replacement, &mut out);
        }
        ExitCheck::Unread => {
            let why = forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
            domain.forge.opening(&judge, request, token, retention, Some(why), &mut out);
        }
        ExitCheck::Delegate(exit) => {
            if milestone::gathering(&exit) {
                milestone::start(domain, env, admission, person, caller, call, offer, after, *exit, creating, &mut out);
            } else {
                delegate::start(domain, env, admission, person, call, &offer, after, *exit, creating, &mut out);
            }
        }
        ExitCheck::Landing => {
            if let Some(change) = repair {
                domain.forge.repair_opening(&judge, request, token, retention, &offer, change, &mut out);
            } else {
                match prepare(domain, env, person, call, &offer, holder, creating) {
                    Ok(member) => {
                        if domain.forge.offer_opening(&judge, request, token, retention, offer, &mut out) {
                            let intent = jig_domain_contract::requests::PartyIntent::one(
                                ApplicationScope::Project(call.project),
                                Op::Create { batch: Batch::People(Box::new([member])) },
                            );
                            super::forge_up(
                                domain,
                                jig_domain_contract::Up::Requests(jig_domain_contract::requests::Up::Part {
                                    request,
                                    intent,
                                }),
                            );
                        }
                    }
                    Err(outcome) => {
                        domain.forge.opening(&judge, request, token, retention, Some(outcome), &mut out);
                    }
                }
            }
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
    let Admission { request, token, retention } = admission;
    let judge = crate::translate::environment_forge(env);
    domain.forge.opening(&judge, request, token, retention, Some(refused(call, reason)), &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

fn holds_copy(domain: &Domain, env: &Env<Limits>, holder: &tasks::TaskRecord) -> bool {
    let bound = env.limits.forge.name_bytes;
    for holding in &holder.holdings {
        if let tasks::Holding::Write { resource, kind: 1, .. } = holding
            && let Some(name) = forge::routing::forge_name(domain.config.forge_connector, resource, bound)
            && let Some(repository) =
                domain.forge.repository_tag(holder.project, forge::tag(name.forge, name.repository))
            && let Some(branch) =
                forge::routing::tree_branch(&repository, holder.root, b'o', holder.number, None, bound)
            && forge::routing::branch_what(&branch, bound) == Some(name.what)
        {
            return true;
        }
    }
    false
}

fn copy_claimed(domain: &Domain, env: &Env<Limits>, holder: &tasks::RunContext) -> bool {
    for task in &domain.forge.copy_holders(holder.project, env.limits.forge.name_bytes) {
        if task.task == holder.task {
            return true;
        }
    }
    false
}

fn prepare(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    holder: Option<&tasks::RunContext>,
    creating: Option<&work::CreatingOffer>,
) -> Result<people::Member, forge::ApplicationOutcome> {
    let core_error = forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
    let holder = holder.ok_or(core_error.clone())?;
    let repository = domain.forge.repository_tag(call.project, offer.repository).ok_or(core_error.clone())?;
    let branch =
        forge::routing::tree_branch(&repository, holder.root, b'o', call.task, None, env.limits.forge.name_bytes)
            .ok_or(core_error.clone())?;
    let text = match offer.offer.way {
        Some(_) => &offer.offer.recipe,
        None => legacy_change_text(holder).ok_or(core_error)?,
    };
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
    opened::build(domain, env, creating, &repository, base, call.budget, words, source)
}

pub(super) fn legacy_change_text(holder: &tasks::RunContext) -> Option<&[u8]> {
    let change = offer_recipe(holder)?;
    change_text(&change.parameters, RECIPE_CHANGE)
}

struct Selected {
    offer: forge::HandedOffer,
    repair: Option<u64>,
    after: Option<u64>,
}

fn select(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::AcceptOffer,
    holder: Option<&tasks::RunContext>,
) -> Result<Selected, forge::LandRefusal> {
    use forge::LandRefusal as No;
    if let Some(row) = holder
        && row.project != call.project
    {
        return Err(No::NoCopy);
    }
    let copy = domain.forge.copy(call.task);
    if copy.is_none() {
        match holder {
            Some(row) if copy_claimed(domain, env, row) => {}
            Some(_) | None => return Err(No::NoCopy),
        }
    }
    let holder = holder.ok_or(No::Ended)?;
    if let tasks::Phase::Closing(_) | tasks::Phase::Ended(_) = holder.phase {
        return Err(No::Ended);
    }
    let requester =
        super::decided::person(domain.config.forge_connector, holder).ok_or(No::NotRequester { person: 0 })?;
    if requester != person {
        return Err(No::NotRequester { person: requester });
    }
    let copy = copy.ok_or(No::NoOffer)?;
    if let Some(start) = copy.milestone_start(call.offer) {
        return Err(No::Started { task: start.milestone });
    }
    let Some(offer) = copy.offer(call.offer) else {
        return Err(missing_offer(copy, call.offer));
    };
    match offer.state {
        forge::CopyOfferState::Retired => return Err(No::Retired),
        forge::CopyOfferState::Landed => return Err(No::Landed),
        forge::CopyOfferState::Superseded => return Err(No::Superseded { newest: offer.number }),
        forge::CopyOfferState::Started { task } | forge::CopyOfferState::Starting { task } => {
            return Err(No::Started { task });
        }
        forge::CopyOfferState::Standing => {}
    }
    let mut after = None;
    let repair = if let Some(change) = copy.change
        && !change.landed
    {
        if offer.recipe_digest.is_some() {
            if let Some(task) = domain.engine.task_context(change.task)
                && !matches_ended(&task.phase)
            {
                after = Some(change.task);
            }
            None
        } else {
            match offer.repairs {
                Some(repair) if repair.change == change.task => Some(change.task),
                Some(_) | None => return Err(No::Busy { change: change.task }),
            }
        }
    } else {
        None
    };
    let offer = forge::HandedOffer { holder: call.task, repository: copy.repository, offer: offer.clone() };
    Ok(Selected { offer, repair, after })
}

fn matches_ended(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => false,
    }
}

/// Ordinary changes may begin from a dependency's pushed head. A handed
/// work waits for the landing terminal instead (copies/offers.md, 3.2).
pub(super) fn awaiting_landing(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.engine.task_context(task) else { return false };
    if row.work_root != Some(task) || row.pending.is_empty() {
        return false;
    }
    match row.requester {
        tasks::Party::Task(holder) => domain.forge.copy(holder).is_some(),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
    }
}

fn missing_offer(copy: &forge::CopyRecord, number: u32) -> forge::LandRefusal {
    use forge::LandRefusal as No;
    if number == 0 {
        return No::NoOffer;
    }
    for old in &copy.older_offers {
        if old.number == number {
            if let Some(task) = old.started {
                return No::Started { task };
            }
            if let Some(newest) = copy.newest_for_way(old.way.as_deref()) {
                return No::Superseded { newest: newest.number };
            }
            if old.landing
                && let Some(newest) = &copy.offer
            {
                // A code re-offer may have changed the landing way's name.
                return No::Superseded { newest: newest.number };
            }
            return No::NoOffer;
        }
    }
    if let Some(newest) = &copy.offer
        && number < newest.number
        && (copy.tracked_from == 0 || number < copy.tracked_from)
    {
        // The earlier single-slot layout did not keep superseded offers by number.
        return No::Superseded { newest: newest.number };
    }
    No::NoOffer
}

enum ExitCheck {
    Landing,
    Delegate(Box<work::DelegateExit>),
    Unread,
    Stale { reason: forge::LandRefusal, replacement: Option<forge::OfferExit> },
}

fn check_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    person: u64,
    offer: &forge::CopyOffer,
) -> ExitCheck {
    let Some(way) = &offer.way else { return ExitCheck::Landing }; // The old Pair has no exit to re-read.
    let kind = if offer.recipe_digest.is_some() { ExitKind::Delegate } else { ExitKind::Landing };
    let Ok(catalog) = work::catalog(domain, project) else { return ExitCheck::Unread };
    let Ok(offered) = exits(&catalog) else { return ExitCheck::Unread };
    for exit in &offered {
        if &exit.name == way && exit.kind == kind {
            let Ok(current) = select_exit(&catalog, Some(way)) else { return ExitCheck::Unread };
            let origin = catalog.origin();
            let revision = origin.revision;
            let Ok(current) =
                work::capture_exit(domain, env, decision, project, person, origin, current, offer.goals.clone())
            else {
                return ExitCheck::Unread;
            };
            if current.offer.recipe == offer.recipe
                && current.offer.recipe_digest == offer.recipe_digest
                && current.offer.spend == offer.spend
            {
                return match current.delegate {
                    Some(work) => ExitCheck::Delegate(work),
                    None => ExitCheck::Landing,
                };
            }
            let reason = forge::LandRefusal::RecipeChanged {
                way: way.clone(),
                offered_revision: offer.revision,
                current_revision: revision,
                again: None,
            };
            return ExitCheck::Stale { reason, replacement: Some(current.offer) };
        }
    }
    let mut names = List::with_capacity(u32::try_from(offered.len()).expect("bounded exits"));
    for exit in offered {
        names.push(exit.name).expect("one name per exit");
    }
    let reason = forge::LandRefusal::WayNotExit { way: way.clone(), exits: names.into_boxed(), again: None };
    let replacement = if kind == ExitKind::Landing
        && let Ok(current) = select_exit(&catalog, None)
        && let Ok(current) =
            work::capture_exit(domain, env, decision, project, person, catalog.origin(), current, Box::default())
    {
        Some(current.offer)
    } else {
        None
    };
    ExitCheck::Stale { reason, replacement }
}

fn refused(call: forge::AcceptOffer, reason: forge::LandRefusal) -> forge::ApplicationOutcome {
    forge::ApplicationOutcome::LandRefused { task: call.task, offer: call.offer, reason }
}

// The synchronous Create part establishes provenance before a due procedure can take the source.
pub(super) fn creation(domain: &mut Domain, env: &Env<Limits>, request: Token, outcome: &people::Outcome) {
    let people::Outcome::Created { first, .. } = outcome else { return };
    if let Some(start) = domain.forge.opening_delegate(request) {
        if let Some(commit) = start.documents {
            domain.work.push(super::Work::Forge(forge::Event::StartDocuments {
                task: *first,
                source: start.holder,
                commit,
            }));
        }
        return;
    }
    if domain.forge.opening_offer(request).is_none() {
        return;
    }
    if let Some(context) = domain.forge.procedure_context(*first).cloned() {
        made(domain, env, request, &context);
    } else {
        domain.handed_made.insert(*first, request).expect("bounded opening tasks in the decision");
    }
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, request: Token, context: &tasks::RunContext) {
    let Some(offer) = domain.forge.opening_offer(request) else { return };
    let holder = offer.holder;
    let pin = if offer.offer.finish == forge::FinishHook::Other { Some(offer.offer.base) } else { None };
    let way = offer.offer.way.clone();
    forge_route::register_handed(domain, env, context, holder, pin, way);
}

#[cfg(test)]
mod tests {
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
                Ok(Selected { offer, .. }) => {
                    Ok(offer.offer.repairs.expect("the selected offer names its repair").change)
                }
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
