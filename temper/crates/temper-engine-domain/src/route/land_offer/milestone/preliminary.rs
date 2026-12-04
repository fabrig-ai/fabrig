//! Commit the preliminary landing, then make work from the saved plan (temper/docs/design/domain/copies/offers.md, 3.4).
use super::{
    Admission, Caller, Decision, Domain, Env, Limits, admit, advance, again, finish, forge, forge_route, part, people,
    plan, refused, tasks, work,
};
use crate::route::land_offer::{LandingExit, delegate, prepare};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Batch, Op};
use skein_lib::{Queue, Token};
use temper_engine_domain_ways::{
    Resolved,
    work::{
        accept::{DelegateExit, LandingStep, gathering, milestone::request_for, offer_inputs},
        offers::{StartExecutor, landing_exit, recipe_executor},
    },
};

#[expect(clippy::too_many_arguments, reason = "the checked landing and delegate meet the admission and live holder")]
pub(in crate::route::land_offer) fn land_first(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    caller: Caller,
    call: forge::AcceptOffer,
    offer: forge::HandedOffer,
    step: LandingStep,
    exit: DelegateExit,
    holder: Option<&tasks::RunContext>,
    creating: Option<&work::CreatingOffer>,
) {
    let mut out = Queue::uncapped();
    if !admit(domain, env, admission, call, &offer, gathering(&exit), &mut out) {
        forge_route::outputs(domain, env, decision, &mut out);
        return;
    }
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let (words, documents) = offer_inputs(&offer.offer, &exit.takes);
    let mut start = plan(person, caller, call, &offer.offer, None, documents);
    start.work = Some(Box::new(forge::OfferedStart {
        repository: offer.repository,
        commit: offer.offer.commit,
        words,
        start: exit.resolved.start,
        recipes: exit.resolved.recipes,
    }));
    let mut opening = forge::MilestoneOpening { holder: call.task, offer: call.offer, plan: None, landing: None };
    if step == LandingStep::Open {
        let resolved = match work::catalog(domain, call.project) {
            Ok(catalog) => match landing_exit(&catalog) {
                Ok(Some(way)) => Some(LandingExit { way, origin: catalog.origin() }),
                Ok(None) | Err(_) => None,
            },
            Err(_) => None,
        };
        let member = if let Some(resolved) = resolved {
            prepare(domain, env, decision, person, call, &offer, holder, creating, resolved)
        } else {
            Err(forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown))
        };
        match member {
            Ok(member) => {
                opening.plan = Some(Box::new(start));
                opening.landing = Some(Box::new(offer));
                if domain.forge.milestone_opening(&judge, request, token, retention, opening, &mut out) {
                    part(domain, request, call.project, Op::Create { batch: Batch::People(Box::new([member])) });
                }
            }
            Err(why) => {
                domain.forge.opening(&judge, request, token, retention, Some(why), &mut out);
            }
        }
        forge_route::outputs(domain, env, decision, &mut out);
        return;
    }
    let ready = domain.forge.milestone_opening(&judge, request, token, retention, opening, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
    if !ready {
        return;
    }
    let change = match step {
        LandingStep::Wait(change) => change,
        LandingStep::Update(change) => {
            let mut out = Queue::uncapped();
            let result = domain.forge.preliminary_update(&judge, &offer, change, &mut out);
            forge_route::outputs(domain, env, decision, &mut out);
            if let Err(why) = result {
                finish(domain, env, decision, request, (call.task, call.offer), refused(call, why), None);
                return;
            }
            change
        }
        LandingStep::Open => unreachable!("creation answers with the landing's task"),
    };
    start.landing = Some(change);
    advance(domain, env, decision, request, call.task, start);
}

pub(super) fn start_work(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    mut start: forge::MilestoneStart,
    creating: Option<&work::CreatingOffer>,
) {
    let call = request_for(holder, &start);
    let saved = *start.work.take().expect("the start follows the preliminary landing");
    // Diff never takes branch. The other inputs were already chosen at admission.
    let exit = DelegateExit {
        resolved: Resolved { recipes: saved.recipes, start: saved.start, approvals: Box::default() },
        takes: Box::default(),
    };
    let gathered = gathering(&exit);
    let input = delegate::Inputs {
        call,
        after: start.dependency(),
        words: saved.words,
        documents: if gathered { None } else { start.documents },
        repository: saved.repository,
        commit: saved.commit,
        exit,
    };
    let (member, documents) = match delegate::member(domain, env, start.person, creating, input) {
        Ok(result) => result,
        Err(why) => {
            finish(domain, env, decision, request, (holder, start.offer), why, None);
            return;
        }
    };
    if documents.is_some()
        && let Some(task) = domain.deployment().tasks.checked_add(1)
        && !domain.forge.can_start_documents(task, holder, env.limits.forge.name_bytes)
    {
        again(domain, env, decision, request, people::Again::Busy);
        return;
    }
    part(domain, request, call.project, Op::Delegate { task: holder, batch: Box::new([member]) });
}

pub(super) fn work_answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    mut start: forge::MilestoneStart,
    outcome: &people::Outcome,
) {
    let place = (holder, start.offer);
    if let people::Outcome::Created { first, .. } = outcome {
        let saved = start.work.take().expect("the work's saved plan");
        let recipe = saved.recipes.named(&saved.start).expect("the checked start recipe");
        let executor = recipe_executor(recipe, domain.config.forge_connector, forge_route::CHANGE_CODE);
        if executor == StartExecutor::Gathering {
            start.milestone = *first;
            advance(domain, env, decision, request, holder, start);
        } else {
            if let Some(commit) = start.documents
                && executor != StartExecutor::Change
            {
                domain.work.push(crate::route::Work::Forge(forge::Event::StartDocuments {
                    task: *first,
                    source: holder,
                    commit,
                }));
            }
            let answer = forge::ApplicationOutcome::OfferStarted {
                task: *first,
                after: start.dependency(),
                goals: Box::default(),
            };
            finish(domain, env, decision, request, place, answer, Some(*first));
        }
    } else if let Some(why) = outcome.party_refusal() {
        finish(domain, env, decision, request, place, forge::ApplicationOutcome::CoreRefused(why.clone()), None);
    } else if let people::Outcome::Again(why) = outcome {
        again(domain, env, decision, request, *why);
    } else {
        unreachable!("a work start answers with creation or refusal");
    }
}
