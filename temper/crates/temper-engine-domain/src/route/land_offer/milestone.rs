//! Resume a chat's multi-act accept (temper/docs/design/domain/copies/offers.md, 3.3–3.4).
mod preliminary;
use super::{Admission, Decision, Domain, Env, Limits, forge, forge_route, people, refused, tasks, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::Op,
    recipes::{TemplateBudget, WorkOrigin},
    requests::{self, ApplicationScope, PartyIntent},
    settings::Budgets,
};
pub(super) use preliminary::land_first;
use skein_lib::{Decimal, List, Queue, ReplyTo, Token, bytes};
use temper_engine_domain_translate::offered_goals::{amount, missing_budget, short_budget};
use temper_engine_domain_ways::work::accept::{
    DelegateExit, gathering,
    milestone::{failure_words, goal_dependencies, place, request_for, same_request},
    offer_inputs,
};
use temper_engine_domain_ways::work::{party, tool_refusal_words};

/// The original application identity, passed only between trusted engine parts.
#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Caller {
    pub sign_in: u64,
    pub key: [u8; 16],
    pub digest: [u8; 32],
}

#[expect(
    clippy::too_many_arguments,
    reason = "the checked offer and original application identity meet at the first act"
)]
pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    admission: Admission,
    person: u64,
    caller: Caller,
    call: forge::AcceptOffer,
    offer: forge::HandedOffer,
    after: Option<u64>,
    exit: DelegateExit,
    source: Option<WorkOrigin>,
    creating: Option<&work::CreatingOffer>,
    out: &mut Queue<forge::Request>,
) {
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    if !admit(domain, env, admission, call, &offer, &exit, out) {
        return;
    }
    let (words, documents) = offer_inputs(&offer.offer, &exit.takes);
    let input = super::delegate::Inputs {
        call,
        after,
        words,
        documents,
        repository: offer.repository,
        commit: offer.offer.commit,
        exit,
        source,
    };
    let member = match super::delegate::member(domain, env, person, creating, input) {
        Ok((member, _)) => member,
        Err(why) => {
            domain.forge.opening(&judge, request, token, retention, Some(why), out);
            return;
        }
    };
    let mut plan = plan(person, caller, call, &offer.offer, after, documents);
    plan.goals = offer.offer.goals;
    let opening = forge::MilestoneOpening {
        holder: call.task,
        offer: call.offer,
        plan: Some(Box::new(plan)),
        landing: None,
        work: None,
    };
    if domain.forge.milestone_opening(&judge, request, token, retention, opening, out) {
        part(domain, request, call.project, Op::Delegate { task: call.task, batch: Box::new([member]) });
    }
}

fn admit(
    domain: &mut Domain,
    env: &Env<Limits>,
    admission: Admission,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    exit: &DelegateExit,
    out: &mut Queue<forge::Request>,
) -> bool {
    let Admission { request, token, retention } = admission;
    if domain.deployment().budgets == Budgets::On && gathering(exit) {
        let judge = crate::translate::environment_forge(env);
        let recipes = &exit.resolved.recipes;
        let root = recipes.named(&exit.resolved.start).expect("resolved gathering recipe");
        let name = root.gathers.as_deref().expect("a gathering names its goal recipe");
        let goal_recipe = recipes.named(name).expect("resolved goal recipe");
        if goal_recipe.template.budget == TemplateBudget::Given
            && let Some(words) = missing_budget(call, &offer.offer.goals)
        {
            domain.forge.refuse_missing_goal_budget(&judge, request, token, retention, call, words, out);
            return false;
        }
        if let Some(words) = short_budget(call, &offer.offer.goals) {
            domain.forge.opening(
                &judge,
                request,
                token,
                retention,
                Some(refused(call, forge::LandRefusal::Words { words })),
                out,
            );
            return false;
        }
    }
    let copy = domain.forge.copy(call.task).expect("selected copy");
    if copy.milestones.len() >= skein_lib::usize_of(forge::COPY_MILESTONE_LIMIT) {
        super::super::applications::finished(domain, request, Err(people::Again::Busy));
        return false;
    }
    true
}

fn plan(
    person: u64,
    caller: Caller,
    call: forge::AcceptOffer,
    offer: &forge::CopyOffer,
    after: Option<u64>,
    documents: Option<skein_forge::api::Commit>,
) -> forge::MilestoneStart {
    let budget = match call.budget {
        forge::OpenBudget::Amount(amount) => Some(amount),
        forge::OpenBudget::AsAllowed => None,
    };
    forge::MilestoneStart {
        offer: call.offer,
        project: call.project,
        person,
        sign_in: caller.sign_in,
        key: caller.key,
        digest: caller.digest,
        budget,
        milestone: 0,
        way: offer.way.clone().expect("a delegate exit names its way"),
        after,
        documents,
        goals: Box::default(),
        made: Box::default(),
        refusal: None,
        landing: None,
    }
}

fn part(domain: &mut Domain, request: Token, project: u32, op: Op) {
    let intent = PartyIntent::one(ApplicationScope::Project(project), op);
    super::super::forge_up(domain, Up::Requests(requests::Up::Part { request, intent }));
}

fn save(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, holder: u64, start: forge::MilestoneStart) {
    let mut out = Queue::uncapped();
    domain.forge.save_milestone_start(holder, start, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(super) fn resume_admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    caller: Caller,
    call: forge::AcceptOffer,
) -> bool {
    let Some((holder, start)) = domain.forge.milestone_accept(person, caller.key) else { return false };
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let mut out = Queue::uncapped();
    assert!(same_request(holder, start, caller.digest, call), "a pending key conflicted before admission");
    let mut start = start.clone();
    let opening = forge::MilestoneOpening { holder, offer: start.offer, plan: None, landing: None, work: None };
    let ready = domain.forge.milestone_opening(&judge, request, token, retention, opening, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        let place = place(&start);
        if start.sign_in != caller.sign_in {
            start.sign_in = caller.sign_in;
            save(domain, env, decision, holder, start);
        }
        next(domain, env, decision, request, place);
    }
    true
}

/// Called for one stored checkpoint at a time, after Jig has opened its restored sessions.
pub(crate) fn restore(domain: &mut Domain, _env: &Env<Limits>, holder: u64, offer: u32) {
    let Some(start) = checkpoint(domain, holder, offer) else { return };
    let call = request_for(holder, &start);
    let token = domain.fresh_part();
    let admission = super::super::applications::Admission {
        reply_to: ReplyTo::new(token),
        sign_in: start.sign_in,
        key: start.key,
        digest: start.digest,
        scope: ApplicationScope::Project(start.project),
        carried: None,
    };
    assert!(domain.milestone_replies.insert(token).expect("bounded restoring accepts"), "fresh internal reply");
    super::super::applications::start(domain, admission, crate::Application::AcceptOffer(call));
}

fn again(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, request: Token, why: people::Again) {
    let mut out = Queue::uncapped();
    domain.forge.milestone_answered(&crate::translate::environment_forge(env), request, Err(why), &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(crate) fn next(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, request: Token, expected: u8) {
    let Some(opening) = domain.forge.opening_milestone(request) else { return };
    let (holder, offer) = (opening.holder, opening.offer);
    let Some(start) = checkpoint(domain, holder, offer) else {
        let answer = forge::ApplicationOutcome::LandRefused { task: holder, offer, reason: forge::LandRefusal::Ended };
        finish(domain, env, decision, request, (holder, offer), answer, None);
        return;
    };
    if place(&start) != expected {
        return;
    }
    if domain.stopping || domain.settling.active() {
        again(domain, env, decision, request, people::Again::Busy);
        return;
    }
    let named: Box<[u64]> = Box::new([if start.awaiting_work() { holder } else { start.milestone }]);
    super::super::forge_up(domain, Up::Requests(requests::Up::Continue { request, named }));
}

pub(crate) fn continued(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    facts: Option<&requests::PartyFacts>,
    named_tasks: &[requests::NamedTask],
) {
    let Some(opening) = domain.forge.opening_milestone(request) else { return };
    let (holder, offer) = (opening.holder, opening.offer);
    let Some(start) = checkpoint(domain, holder, offer) else {
        let answer = forge::ApplicationOutcome::LandRefused { task: holder, offer, reason: forge::LandRefusal::Ended };
        finish(domain, env, decision, request, (holder, offer), answer, None);
        return;
    };
    let Some(facts) = facts else {
        again(domain, env, decision, request, people::Again::Busy);
        return;
    };
    if start.awaiting_work() {
        let source = super::chat_origin(work::named(named_tasks, holder), start.person);
        preliminary::start_work(domain, env, decision, request, holder, start, source, facts.creating_offer.as_deref());
        return;
    }
    let task = start.milestone;
    let op = if let Some(words) = &start.refusal {
        let text = bytes::utf8_replaced(words);
        let reason = bytes::copy_of(bytes::utf8_prefix(&text, skein_lib::usize_of(env.limits.tasks.result_bytes)));
        Op::Cancel { task, reason, grace: None }
    } else if let Some(goal) = start.goals.get(start.made.len()) {
        let Some(parent) = work::named(named_tasks, task) else {
            again(domain, env, decision, request, people::Again::Busy);
            return;
        };
        match goal_member(domain, env, holder, &start, goal, parent, facts.creating_offer.as_deref()) {
            Ok(member) => Op::Delegate { task, batch: Box::new([member]) },
            Err(GoalError::Refused(why)) => {
                failed(domain, env, decision, request, holder, start, why);
                return;
            }
            Err(GoalError::Busy) => {
                again(domain, env, decision, request, people::Again::Busy);
                return;
            }
        }
    } else {
        Op::Conclude { task }
    };
    part(domain, request, start.project, op);
}

fn checkpoint(domain: &Domain, holder: u64, offer: u32) -> Option<forge::MilestoneStart> {
    Some(checkpoint_ref(domain, holder, offer)?.clone())
}

fn checkpoint_ref(domain: &Domain, holder: u64, offer: u32) -> Option<&forge::MilestoneStart> {
    domain.forge.copy(holder)?.milestone_start(offer)
}

enum GoalError {
    Busy,
    Refused(Box<[u8]>),
}

fn goal_member(
    domain: &Domain,
    env: &Env<Limits>,
    holder: u64,
    start: &forge::MilestoneStart,
    goal: &forge::OfferGoal,
    parent: &tasks::RunContext,
    creating: Option<&work::CreatingOffer>,
) -> Result<people::Member, GoalError> {
    if start.documents.is_some()
        && let Some(task) = domain.deployment().tasks.checked_add(1)
        && !domain.forge.can_start_documents(task, holder, env.limits.forge.name_bytes)
    {
        return Err(GoalError::Busy);
    }
    let words = bytes::concat(&[&goal.title, b"\n\n", &goal.words]);
    let mut call = temper_engine_domain_ways::work::creation(start.project, words);
    call.into = Some(start.milestone);
    let making =
        work::Making { call: &call, requester: work::Requester::Person(start.person), offer: creating, caller: None };
    let work::Member { mut delegate, symbols, .. } = match work::gather(domain, env.wall, parent, making) {
        Ok(member) => member,
        Err(why) => return Err(GoalError::Refused(work_refusal(why))),
    };
    delegate.authority.budget.spend = goal.budget;
    delegate.budget = people::Budget::Named;
    delegate.dependencies = goal_dependencies(start, goal);
    match party(delegate, symbols) {
        Ok(member) => Ok(member),
        Err(why) => Err(GoalError::Refused(work_refusal(why))),
    }
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    outcome: &people::Outcome,
    closed: bool,
) -> bool {
    let Some(opening) = domain.forge.opening_milestone(request) else { return false };
    let (holder, offer) = (opening.holder, opening.offer);
    let work = opening.work.take();
    if let Some(mut start) = opening.plan.take() {
        let landing = opening.landing.take();
        if let people::Outcome::Created { first, .. } = outcome {
            if let Some(link) = landing {
                let mut out = Queue::uncapped();
                domain.forge.link_preliminary(&link, *first, env.wall, &mut out);
                forge_route::outputs(domain, env, decision, &mut out);
                start.landing = Some(*first);
            } else {
                start.milestone = *first;
            }
            advance(domain, env, decision, request, holder, *start);
        } else if let Some(why) = outcome.party_refusal() {
            finish(
                domain,
                env,
                decision,
                request,
                (holder, offer),
                forge::ApplicationOutcome::CoreRefused(why.clone()),
                None,
            );
        } else if let people::Outcome::Again(why) = outcome {
            again(domain, env, decision, request, *why);
        } else {
            unreachable!("a first act answers with a creation or refusal");
        }
        return true;
    }
    let Some(start) = checkpoint(domain, holder, offer) else {
        let answer = forge::ApplicationOutcome::LandRefused { task: holder, offer, reason: forge::LandRefusal::Ended };
        finish(domain, env, decision, request, (holder, offer), answer, None);
        return true;
    };
    if start.awaiting_work() {
        preliminary::work_answered(domain, env, decision, request, holder, start, work, outcome);
    } else if start.refusal.is_some() {
        let cancelled = if let people::Outcome::Cancelled { .. } = outcome { true } else { closed };
        if cancelled {
            complete_refusal(domain, env, decision, request, holder, start);
        } else {
            // Never discard the compensation or publish its terminal before the tree is cancelled.
            again(domain, env, decision, request, people::Again::Busy);
        }
    } else if let people::Outcome::Created { first, .. } = outcome {
        let mut start = start;
        let mut made = List::with_capacity(16);
        for task in start.made {
            made.push(task).expect("bounded goals");
        }
        made.push(*first).expect("the next goal");
        start.made = made.into_boxed();
        if let Some(commit) = start.documents {
            domain.work.push(super::super::Work::Forge(forge::Event::StartDocuments {
                task: *first,
                source: holder,
                commit,
            }));
        }
        advance(domain, env, decision, request, holder, start);
    } else if let people::Outcome::Concluded { task } = outcome {
        let answer =
            forge::ApplicationOutcome::OfferStarted { task: *task, after: start.dependency(), goals: start.made };
        finish(domain, env, decision, request, (holder, offer), answer, Some(*task));
    } else if let Some(why) = outcome.party_refusal() {
        failed(domain, env, decision, request, holder, start, refusal_words(why));
    } else if let people::Outcome::Again(why) = outcome {
        again(domain, env, decision, request, *why);
    } else {
        unreachable!("a milestone accept gets the next act's outcome");
    }
    true
}

fn advance(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    start: forge::MilestoneStart,
) {
    let place = place(&start);
    save(domain, env, decision, holder, start);
    super::super::emit(decision, &env.limits, crate::Delivery::MilestoneNext { request, place });
}

fn failed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    mut start: forge::MilestoneStart,
    why: Box<[u8]>,
) {
    start.refusal = Some(failure_words(&start, &why));
    advance(domain, env, decision, request, holder, start);
}

fn complete_refusal(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    holder: u64,
    start: forge::MilestoneStart,
) {
    let answer = forge::ApplicationOutcome::LandRefused {
        task: holder,
        offer: start.offer,
        reason: forge::LandRefusal::Words { words: start.refusal.expect("kept refusal") },
    };
    finish(domain, env, decision, request, (holder, start.offer), answer, None);
}

fn finish(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    (holder, offer): (u64, u32),
    answer: forge::ApplicationOutcome,
    task: Option<u64>,
) {
    let mut out = Queue::uncapped();
    if checkpoint_ref(domain, holder, offer).is_some() {
        domain.forge.finish_milestone_start(holder, offer, task, &mut out);
    }
    domain.forge.milestone_answered(
        &crate::translate::environment_forge(env),
        request,
        Ok(((holder, offer), answer)),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}

fn work_refusal(why: work::Refusal) -> Box<[u8]> {
    if let work::Refusal::Core(why) = why { refusal_words(&why) } else { tool_refusal_words(why) }
}

fn refusal_words(why: &people::Refusal) -> Box<[u8]> {
    match why {
        people::Refusal::Recipe { words } => words.clone(),
        people::Refusal::Dependency { dependency, how } => {
            let end = match how {
                people::DependencyStatus::Done => b" is done".as_slice(),
                people::DependencyStatus::Cancelled => b" was cancelled",
                people::DependencyStatus::Failed => b" failed",
            };
            bytes::concat(&[b"dependency ", Decimal::of(*dependency).as_bytes(), end])
        }
        people::Refusal::Authority { lacking: people::Lack::Budget { needs, left }, .. } => {
            bytes::concat(&[b"budget needs ", &amount(u128::from(*needs)), b"; ", &amount(u128::from(*left)), b" left"])
        }
        people::Refusal::Ended { .. } => b"the milestone has ended".as_slice().into(),
        people::Refusal::Role { .. } => b"your role does not permit it".as_slice().into(),
        people::Refusal::Authority { .. } => b"beyond authority".as_slice().into(),
        people::Refusal::Limit { .. } => b"at a limit".as_slice().into(),
        people::Refusal::Concluded { .. } => b"concluded".as_slice().into(),
        people::Refusal::NotWellFormed { .. } => b"not well formed".as_slice().into(),
        people::Refusal::NotRequester { .. } => b"not the requester".as_slice().into(),
        people::Refusal::NotAPerson { .. } => b"not a person".as_slice().into(),
        people::Refusal::Circle { .. } => b"these tasks would wait for one another".as_slice().into(),
        people::Refusal::Account { .. } => b"no usable account".as_slice().into(),
        people::Refusal::Llm { .. } => b"the model choice was refused".as_slice().into(),
        people::Refusal::Judged { why, .. } => why.clone(),
        people::Refusal::Unknown => b"unknown".as_slice().into(),
        people::Refusal::Full { .. } => b"full".as_slice().into(),
        people::Refusal::Kept { .. } => b"kept".as_slice().into(),
        people::Refusal::Moved { .. } => b"moved".as_slice().into(),
        people::Refusal::Provider => b"provider".as_slice().into(),
        people::Refusal::KeyConflict => b"key conflict".as_slice().into(),
        people::Refusal::NotOffered
        | people::Refusal::QuestionAnswered { .. }
        | people::Refusal::Unlinked { .. }
        | people::Refusal::NoTerminal
        | people::Refusal::LoginUnderWay
        | people::Refusal::NotLending
        | people::Refusal::Forgotten { .. }
        | people::Refusal::SignInRedirect { .. }
        | people::Refusal::Stale { .. }
        | people::Refusal::NameTaken
        | people::Refusal::AccountMove { .. }
        | people::Refusal::Taken { .. }
        | people::Refusal::NotWaiting
        | people::Refusal::NoFurther
        | people::Refusal::ProgramNameReserved
        | people::Refusal::NoEscalationHolder
        | people::Refusal::LiveTasks { .. } => b"not offered".as_slice().into(),
    }
}
