//! Accept an offer, as the requester of a copy (temper/docs/design/domain/copies/offers.md, 3).
mod delegate;
pub(crate) mod milestone;

use super::{
    Decision, Domain, Limits, core, forge, forge_route, people, tasks,
    work::{self, Admission, CapturedStart, LandingExit},
};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Batch, Op},
    requests::ApplicationScope,
};
use skein_lib::{Env, Id, List, Queue, Token, bytes};
use temper_engine_domain_settings::work::resolution::{Selection, StartRecipe};
use temper_engine_domain_ways::{
    RECIPE_CHANGE, WorkValues,
    work::{
        accept::{Holder, LandingStep, Selected, gathering, landing_words, offer_start, refused, select},
        change::change_text,
        offers::{exits, select_exit},
        party, tool_refusal_words,
    },
};
use temper_protocol_temper_dir::{ExitKind, exit_kind};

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
    let selected = select_call(domain, env, person, call, holder);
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
    let Selected { offer, repair, after, landing } = selected;
    match check_exit(domain, env, decision, call.project, person, &offer.offer) {
        ExitCheck::Stale(stale) => {
            let StaleExit { reason, replacement } = *stale;
            domain.forge.refuse_stale_offer(&judge, request, token, retention, call, reason, replacement, &mut out);
        }
        ExitCheck::Unread => {
            let why = forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
            domain.forge.opening(&judge, request, token, retention, Some(why), &mut out);
        }
        ExitCheck::Ready(CapturedStart::Delegate(exit)) => {
            if let Some(step) = landing {
                milestone::land_first(
                    domain, env, decision, admission, person, caller, call, offer, step, *exit, holder, creating,
                );
                return;
            }
            if gathering(&exit) {
                milestone::start(domain, env, admission, person, caller, call, offer, after, *exit, creating, &mut out);
            } else {
                delegate::start(domain, env, admission, person, call, &offer, after, *exit, creating, &mut out);
            }
        }
        ExitCheck::Ready(CapturedStart::Landing(exit)) => {
            if let Some(change) = repair {
                domain.forge.repair_opening(&judge, request, token, retention, &offer, change, &mut out);
            } else {
                match prepare(domain, env, decision, person, call, &offer, holder, creating, *exit) {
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

fn select_call(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::AcceptOffer,
    holder: Option<&tasks::RunContext>,
) -> Result<Selected, forge::LandRefusal> {
    let copy = domain.forge.copy(call.task);
    let holder_facts = if let Some(row) = holder {
        Some(Holder {
            project: row.project,
            claimed: copy.is_none() && row.project == call.project && copy_claimed(domain, env, row),
            closed: forge::copy_closed(&row.phase, row.in_grace),
            requester: super::decided::person(domain.config.forge_connector, row),
        })
    } else {
        None
    };
    let live = if let Some(row) = copy
        && let Some(change) = row.change
        && !change.landed
    {
        Some(change.task)
    } else {
        None
    };
    let (change_phase, row) = if let Some(task) = live {
        let phase = if let Some(context) = domain.forge.procedure_context(task) { Some(&context.phase) } else { None };
        (phase, domain.forge.change(task))
    } else {
        (None, None)
    };
    let opening_way = if let Some(row) = row { row.opening_way() } else { None };
    let mut selected = select(person, call, copy, holder_facts.as_ref(), change_phase, opening_way)?;
    if let Some(row) = row
        && let Some(update) = &row.copy_update
    {
        if let Some(change) = selected.repair {
            return Err(forge::LandRefusal::Busy { change });
        }
        if let Some(LandingStep::Update(change)) = selected.landing {
            if update.holder == call.task && update.number == call.offer {
                selected.landing = Some(LandingStep::Wait(change));
            } else {
                return Err(forge::LandRefusal::Busy { change });
            }
        }
    }
    Ok(selected)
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

#[expect(clippy::too_many_arguments, reason = "the resolved way and checked source join the admitted creation")]
fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    holder: Option<&tasks::RunContext>,
    creating: Option<&work::CreatingOffer>,
    LandingExit { way, origin }: LandingExit,
) -> Result<people::Member, forge::ApplicationOutcome> {
    let core_error = forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
    let holder = holder.ok_or(core_error.clone())?;
    let repository = domain.forge.repository_tag(call.project, offer.repository).ok_or(core_error.clone())?;
    let branch =
        forge::routing::tree_branch(&repository, holder.root, b'o', call.task, None, env.limits.forge.name_bytes)
            .ok_or(core_error.clone())?;
    let commit = forge::commit_text(&offer.offer.commit);
    let words = landing_words(person, call, &commit, &repository.landing, &offer.offer.body);
    let (call, expected_way, expected_recipe) = if let Some(landing) = &offer.offer.landing {
        (
            forge::AcceptOffer { budget: forge::OpenBudget::Amount(0), ..call },
            Some(landing.way.as_ref()),
            landing.recipe.as_ref(),
        )
    } else {
        (call, offer.offer.way.as_deref(), offer.offer.recipe.as_ref())
    };
    let start = offer_start(call, words, None);
    let roster = super::findings::roster(domain, env, call.project);
    let selection = Selection { person, start: StartRecipe::Way(way), origin, grant: None, roster: roster.as_ref() };
    // A preliminary landing keeps the recipe's budget. Only a recipe
    // left to the caller takes the zero supplied by `start` at filling.
    let values = if offer.offer.landing.is_some() { &WorkValues::EMPTY } else { &start.values };
    let resolved = match work::resolution(domain, env, decision, call.project, &selection, values) {
        Ok(resolved) => resolved,
        Err(why) => return Err(landing_refusal(call, why)),
    };
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes the selected start");
    if Some(resolved.recipes.name.as_ref()) != expected_way
        || change_text(&recipe.parameters, RECIPE_CHANGE) != Some(expected_recipe)
    {
        return Err(core_error);
    }
    let handed = work::members::HandedChange {
        repository,
        input: forge_route::OpenedInput::Pushed { parameter: bytes::concat(&[&branch, b":", &commit]) },
        title: Some(offer.offer.title.clone()),
        holder: Some(call.task),
    };
    let values =
        work::Making { call: &start, requester: work::Requester::Person(person), offer: creating, caller: None };
    let member = match work::members::resolved_root(domain, env, values, resolved, Some(handed)) {
        Ok(member) => member,
        Err(why) => return Err(landing_refusal(call, why)),
    };
    match party(member.delegate, member.symbols) {
        Ok(member) => Ok(member),
        Err(why) => Err(landing_refusal(call, why)),
    }
}

fn landing_refusal(call: forge::AcceptOffer, why: work::Refusal) -> forge::ApplicationOutcome {
    if let work::Refusal::Core(why) = why {
        forge::ApplicationOutcome::CoreRefused(why)
    } else {
        refused(call, forge::LandRefusal::Words { words: forge::text::fit(&tool_refusal_words(why), 512, b"...") })
    }
}

/// Ordinary changes may begin from a dependency's pushed head. A handed
/// work waits for the landing terminal instead (copies/offers.md, 3.2).
pub(super) fn awaiting_landing(domain: &Domain, row: &tasks::RunContext) -> bool {
    if row.work_root != Some(row.task) || row.pending.is_empty() {
        return false;
    }
    match row.requester {
        tasks::Party::Task(holder) => domain.forge.copy(holder).is_some(),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
    }
}

enum ExitCheck {
    Ready(CapturedStart),
    Unread,
    Stale(Box<StaleExit>),
}

struct StaleExit {
    reason: forge::LandRefusal,
    replacement: Option<forge::OfferExit>,
}

fn check_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    person: u64,
    offer: &forge::CopyOffer,
) -> ExitCheck {
    let Some(way) = &offer.way else { return ExitCheck::Unread };
    let Ok(catalog) = work::catalog(domain, project) else { return ExitCheck::Unread };
    let Ok(offered) = exits(&catalog) else { return ExitCheck::Unread };
    let at_base = offer.commit == offer.base;
    for exit in &offered {
        if &exit.name == way {
            let Ok(selected) = select_exit(&catalog, way) else { return ExitCheck::Unread };
            let origin = catalog.origin();
            let revision = origin.revision;
            let Ok(current) = work::capture_exit(
                domain,
                env,
                decision,
                project,
                person,
                origin,
                selected,
                offer.goals.clone(),
                at_base,
            ) else {
                return ExitCheck::Unread;
            };
            let same_work = current.offer.recipe == offer.recipe
                && current.offer.recipe_digest == offer.recipe_digest
                && current.offer.spend == offer.spend;
            if same_work && current.offer.landing == offer.landing {
                return ExitCheck::Ready(current.start);
            }
            let mut changed_way = way;
            if same_work && let Some(landing) = current.offer.landing.as_ref().or(offer.landing.as_ref()) {
                changed_way = &landing.way;
            }
            let reason = forge::LandRefusal::RecipeChanged {
                way: changed_way.clone(),
                offered_revision: offer.revision,
                current_revision: revision,
                again: None,
            };
            return ExitCheck::Stale(Box::new(StaleExit { reason, replacement: Some(current.offer) }));
        }
    }
    let mut names = List::with_capacity(u32::try_from(offered.len()).expect("bounded exits"));
    for exit in offered {
        names.push(exit.name).expect("one name per exit");
    }
    let current = if let Some(name) = offer.renamed_delegate() {
        match select_exit(&catalog, name) {
            Ok(current) if exit_kind(&current) == Some(ExitKind::Delegate) => Some(current),
            Ok(_) | Err(_) => None,
        }
    } else {
        None
    };
    let reason = forge::LandRefusal::WayNotExit { way: way.clone(), exits: names.into_boxed(), again: None };
    let replacement = if let Some(current) = current
        && let Ok(current) = work::capture_exit(
            domain,
            env,
            decision,
            project,
            person,
            catalog.origin(),
            current,
            offer.goals.clone(),
            at_base,
        ) {
        Some(current.offer)
    } else {
        None
    };
    ExitCheck::Stale(Box::new(StaleExit { reason, replacement }))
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
    let Some(offer) = domain.forge.opening_offer(request) else { return };
    let handed = Handed {
        holder: offer.holder,
        finish: if offer.offer.finish == forge::FinishHook::Other { Some(offer.offer.base) } else { None },
        way: if let Some(landing) = &offer.offer.landing {
            landing.way.clone()
        } else {
            offer.offer.way.clone().expect("only a named offer opens a change")
        },
    };
    if let Some(context) = domain.forge.procedure_context(*first).cloned() {
        made(domain, env, handed, &context);
    } else {
        domain.handed_made.insert(*first, handed).expect("bounded opening tasks in the decision");
    }
}

#[derive(Hash, Debug)]
pub(crate) struct Handed {
    holder: u64,
    finish: Option<skein_forge::api::Commit>,
    way: Box<[u8]>,
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, handed: Handed, context: &tasks::RunContext) {
    forge_route::register_handed(domain, env, context, handed.holder, handed.finish, &handed.way);
}
