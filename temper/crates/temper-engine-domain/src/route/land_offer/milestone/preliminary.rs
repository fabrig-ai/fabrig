//! Commit the preliminary landing, then resolve and start the delegate exit (temper/docs/design/domain/copies/offers.md, 3.4).
use super::{
    Admission, Caller, Decision, DelegateExit, Domain, Env, Limits, admit, advance, again, finish, forge, forge_route,
    part, people, plan, refused, tasks, work,
};
use crate::route::{
    land_offer::{ExitCheck, LandingExit, check_exit, delegate, prepare},
    work::CapturedStart,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Batch, Op};
use skein_lib::{Queue, Token};
use temper_engine_domain_ways::work::{
    accept::{LandingStep, gathering, milestone::request_for, missing_offer, offer_inputs},
    offers::landing_exit,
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
    exit: &DelegateExit,
    holder: Option<&tasks::RunContext>,
    creating: Option<&work::CreatingOffer>,
) {
    let mut out = Queue::uncapped();
    if !admit(domain, env, admission, call, &offer, exit, &mut out) {
        forge_route::outputs(domain, env, decision, &mut out);
        return;
    }
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let mut start = plan(person, caller, call, &offer.offer, None, None);
    let mut opening =
        forge::MilestoneOpening { holder: call.task, offer: call.offer, plan: None, landing: None, work: None };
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

#[expect(clippy::too_many_arguments, reason = "the continued accept carries its named chat source and creation facts")]
pub(super) fn start_work(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    start: forge::MilestoneStart,
    source: Option<super::WorkOrigin>,
    creating: Option<&work::CreatingOffer>,
) {
    let call = request_for(holder, &start);
    let (member, metadata) = match work_member(domain, env, decision, &start, call, source, creating) {
        Ok(result) => result,
        Err(why) => {
            finish(domain, env, decision, request, (holder, start.offer), why, None);
            return;
        }
    };
    if let forge::MilestoneWork::Delegate { documents: Some(_) } = metadata
        && let Some(task) = domain.deployment().tasks.checked_add(1)
        && !domain.forge.can_start_documents(task, holder, env.limits.forge.name_bytes)
    {
        again(domain, env, decision, request, people::Again::Busy);
        return;
    }
    domain.forge.opening_milestone(request).expect("continued accept").work = Some(metadata);
    part(domain, request, call.project, Op::Delegate { task: holder, batch: Box::new([member]) });
}

fn work_member(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    start: &forge::MilestoneStart,
    call: forge::AcceptOffer,
    source: Option<super::WorkOrigin>,
    creating: Option<&work::CreatingOffer>,
) -> Result<(people::Member, forge::MilestoneWork), forge::ApplicationOutcome> {
    let copy = domain.forge.copy(call.task).expect("the checkpoint's copy");
    let Some(offer) = copy.offer(call.offer).cloned() else {
        return Err(refused(call, missing_offer(copy, call.offer)));
    };
    let repository = copy.repository;
    let exit = match check_exit(domain, env, decision, call.project, start.person, &offer) {
        ExitCheck::Ready(CapturedStart::Delegate(exit)) => *exit,
        // The preliminary change is already linked. End this accept with
        // step 1's refusal; do not supersede the offer in this step.
        ExitCheck::Stale(stale) => return Err(refused(call, stale.reason)),
        ExitCheck::Unread | ExitCheck::Ready(CapturedStart::Landing(_)) => {
            return Err(forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown));
        }
    };
    let (words, documents) = offer_inputs(&offer, &exit.takes);
    let gathered = gathering(&exit);
    let input = delegate::Inputs {
        call,
        after: start.dependency(),
        words,
        documents: if gathered { None } else { documents },
        repository,
        commit: offer.commit,
        exit,
        source,
    };
    let (member, handed) = delegate::member(domain, env, start.person, creating, input)?;
    let metadata = if gathered {
        forge::MilestoneWork::Gathering { documents }
    } else {
        forge::MilestoneWork::Delegate { documents: handed }
    };
    Ok((member, metadata))
}

#[expect(clippy::too_many_arguments, reason = "the created root answers its continued accept")]
pub(super) fn work_answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    mut start: forge::MilestoneStart,
    work: Option<forge::MilestoneWork>,
    outcome: &people::Outcome,
) {
    let place = (holder, start.offer);
    if let people::Outcome::Created { first, .. } = outcome {
        let documents = match work.expect("the part's fresh document input") {
            forge::MilestoneWork::Gathering { documents } => {
                start.documents = documents;
                let copy = domain.forge.copy(holder).expect("the checkpoint's copy");
                let offer = copy.offer(start.offer).expect("the offer checked in this decision");
                start.goals.clone_from(&offer.goals);
                start.milestone = *first;
                advance(domain, env, decision, request, holder, start);
                return;
            }
            forge::MilestoneWork::Delegate { documents } => documents,
        };
        if let Some(commit) = documents {
            domain.work.push(crate::route::Work::Forge(forge::Event::StartDocuments {
                task: *first,
                source: holder,
                commit,
            }));
        }
        let answer =
            forge::ApplicationOutcome::OfferStarted { task: *first, after: start.dependency(), goals: Box::default() };
        finish(domain, env, decision, request, place, answer, Some(*first));
    } else if let Some(why) = outcome.party_refusal() {
        finish(domain, env, decision, request, place, forge::ApplicationOutcome::CoreRefused(why.clone()), None);
    } else if let people::Outcome::Again(why) = outcome {
        again(domain, env, decision, request, *why);
    } else {
        unreachable!("a work start answers with creation or refusal");
    }
}
