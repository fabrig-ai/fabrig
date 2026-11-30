//! Resume a chat's milestone accept across durable acts (temper/docs/design/domain/copies/offers.md, 3.3).
use super::{Admission, Decision, Domain, Env, Limits, forge, forge_route, people, refused, tasks, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::Op,
    requests::{self, ApplicationScope, PartyIntent},
};
use jig_domain_core_vocabulary::spend::SpendAmount;
use skein_lib::{Decimal, List, Queue, ReplyTo, Token, bytes};
use temper_engine_domain_ways::{
    WorkValues,
    work::{party, tool_refusal_words},
};
use temper_protocol_temper_dir::Command;

/// The original application identity, passed only between trusted engine parts.
#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Caller {
    pub sign_in: u64,
    pub key: [u8; 16],
    pub digest: [u8; 32],
}

pub(super) fn gathering(exit: &work::DelegateExit) -> bool {
    let recipe = exit.resolved.recipes.named(&exit.resolved.start).expect("resolved start recipe");
    if let tasks::RecipeExecutor::Procedure { connector, code } = recipe.template.executor {
        tasks::gathering::executor(tasks::Executor::Procedure { connector, code })
    } else {
        false
    }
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
    exit: work::DelegateExit,
    out: &mut Queue<forge::Request>,
) {
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let budget = match call.budget {
        forge::OpenBudget::Amount(amount) => Some(amount),
        forge::OpenBudget::AsAllowed => None,
    };
    if let Some(words) = short_budget(call, &offer.offer.goals) {
        domain.forge.opening(
            &judge,
            request,
            token,
            retention,
            Some(refused(call, forge::LandRefusal::Words { words })),
            out,
        );
        return;
    }
    let copy = domain.forge.copy(call.task).expect("selected copy");
    if copy.milestones.len() >= skein_lib::usize_of(forge::COPY_MILESTONE_LIMIT) {
        super::super::applications::finished(domain, request, Err(people::Again::Busy));
        return;
    }
    let Some(repository) = domain.forge.repository_tag(call.project, offer.repository) else {
        domain.forge.opening(
            &judge,
            request,
            token,
            retention,
            Some(forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown)),
            out,
        );
        return;
    };
    let words = bytes::concat(&[&offer.offer.title, b"\n\n", &offer.offer.body]);
    let call_start = work_start(call.project, Command::Milestone, None, words);
    let member =
        work::delegate_exit_member(domain, env.wall, person, &call_start, &repository, exit, offer.offer.commit);
    let member = match member {
        Ok(work::Member { mut delegate, symbols, .. }) => {
            // The offer's acceptance, not the recipe's default, supplies the gathering's funding.
            delegate.budget = if let Some(amount) = budget {
                delegate.authority.budget.spend = amount;
                people::Budget::Named
            } else {
                people::Budget::AsAllowed { cap: None }
            };
            party(delegate, symbols)
        }
        Err(why) => Err(why),
    };
    let member = match member {
        Ok(member) => member,
        Err(why) => {
            domain.forge.opening(&judge, request, token, retention, Some(super::delegate::refusal(why)), out);
            return;
        }
    };
    let plan = forge::MilestoneStart {
        offer: call.offer,
        project: call.project,
        person,
        sign_in: caller.sign_in,
        key: caller.key,
        digest: caller.digest,
        budget,
        milestone: 0,
        way: offer.offer.way.expect("a gathering's exit names its way"),
        after,
        documents: offer.offer.documents,
        goals: offer.offer.goals,
        made: Box::default(),
        refusal: None,
    };
    let opening = forge::MilestoneOpening { holder: call.task, offer: call.offer, plan: Some(Box::new(plan)) };
    if domain.forge.milestone_opening(&judge, request, token, retention, opening, out) {
        part(domain, request, call.project, Op::Delegate { task: call.task, batch: Box::new([member]) });
    }
}

fn amount(units: u128) -> Box<[u8]> {
    let whole = u64::try_from(units.checked_div(100).expect("hundredths")).expect("at most sixteen goal budgets");
    let whole = Decimal::of(whole);
    let cents = u64::try_from(units.checked_rem(100).expect("hundredths")).expect("less than a whole unit");
    if cents == 0 {
        return bytes::copy_of(whole.as_bytes());
    }
    let amount = SpendAmount::of(cents);
    let [_, fraction] = amount.parts();
    bytes::concat(&[whole.as_bytes(), fraction])
}

fn short_budget(call: forge::AcceptOffer, goals: &[forge::OfferGoal]) -> Option<Box<[u8]>> {
    let forge::OpenBudget::Amount(asked) = call.budget else { return None };
    let mut needed = 0_u128;
    for goal in goals {
        needed = needed.checked_add(u128::from(goal.budget)).expect("bounded goals");
    }
    if needed <= u128::from(asked) {
        return None;
    }
    Some(bytes::concat(&[
        b"offer ",
        Decimal::of(u64::from(call.offer)).as_bytes(),
        b"'s goals need ",
        &amount(needed),
        b"; --budget gives ",
        &amount(u128::from(asked)),
    ]))
}

fn work_start(project: u32, command: Command, milestone: Option<u64>, words: Box<[u8]>) -> crate::StartWork {
    crate::StartWork {
        project,
        command,
        milestone,
        words,
        way: None,
        repository: None,
        after: Box::default(),
        values: WorkValues::EMPTY,
        llm: None,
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
    let opening = forge::MilestoneOpening { holder, offer: start.offer, plan: None };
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

pub(crate) fn same_request(
    holder: u64,
    start: &forge::MilestoneStart,
    digest: [u8; 32],
    call: forge::AcceptOffer,
) -> bool {
    digest == start.digest && call == request_for(holder, start)
}

fn request_for(holder: u64, start: &forge::MilestoneStart) -> forge::AcceptOffer {
    let budget =
        if let Some(amount) = start.budget { forge::OpenBudget::Amount(amount) } else { forge::OpenBudget::AsAllowed };
    forge::AcceptOffer { project: start.project, task: holder, offer: start.offer, budget }
}

fn signed_in(domain: &Domain, env: &Env<Limits>, start: &forge::MilestoneStart) -> bool {
    domain.core().people.person(start.sign_in, env.now, env.wall) == Some(start.person)
}

/// Called for one stored checkpoint at a time, after Jig has opened its restored sessions.
pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, holder: u64, offer: u32) {
    let Some(start) = checkpoint_ref(domain, holder, offer) else { return };
    if !signed_in(domain, env, start) {
        return;
    }
    let call = request_for(holder, start);
    let token = Token::new(domain.next_playground_reply);
    let admission = super::super::applications::Admission {
        reply_to: ReplyTo::new(token),
        sign_in: start.sign_in,
        key: start.key,
        digest: start.digest,
        scope: ApplicationScope::Project(start.project),
        carried: None,
    };
    domain.next_playground_reply = domain.next_playground_reply.checked_sub(1).expect("internal reply sequence");
    assert!(domain.milestone_replies.insert(token).expect("bounded restoring accepts"), "fresh internal reply");
    super::super::applications::start(domain, admission, crate::Application::AcceptOffer(call));
}

fn place(start: &forge::MilestoneStart) -> u8 {
    if start.refusal.is_some() {
        return u8::MAX;
    }
    // The gathering occupies place zero; following it are each goal and the Conclude.
    u8::try_from(start.made.len().checked_add(1).expect("bounded steps")).expect("bounded steps")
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
        finish(domain, env, decision, request, (holder, offer), answer, false);
        return;
    };
    if place(&start) != expected {
        return;
    }
    if domain.core().stopping() || domain.settling.active() || !signed_in(domain, env, &start) {
        again(domain, env, decision, request, people::Again::Busy);
        return;
    }
    let task = start.milestone;
    let op = if let Some(words) = &start.refusal {
        if gone(domain, task) {
            complete_refusal(domain, env, decision, request, holder, start);
            return;
        }
        let text = bytes::utf8_replaced(words);
        let reason = bytes::copy_of(bytes::utf8_prefix(&text, skein_lib::usize_of(env.limits.tasks.result_bytes)));
        Op::Cancel { task, reason, grace: None }
    } else if let Some(goal) = start.goals.get(start.made.len()) {
        match goal_member(domain, env, holder, &start, goal) {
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

fn gone(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.tasks().task(task) else { return true };
    match row.phase {
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => false,
    }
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
) -> Result<people::Member, GoalError> {
    if start.documents.is_some()
        && let Some(task) = domain.deployment().tasks.checked_add(1)
        && !domain.forge.can_start_documents(task, holder, env.limits.forge.name_bytes)
    {
        return Err(GoalError::Busy);
    }
    let words = bytes::concat(&[&goal.title, b"\n\n", &goal.words]);
    let call = work_start(start.project, Command::Goal, Some(start.milestone), words);
    let making = work::Making { call: &call, requester: work::Requester::Person(start.person) };
    let work::Member { mut delegate, symbols, .. } = match work::make(domain, env.wall, start.milestone, None, making) {
        Ok(member) => member,
        Err(why) => return Err(GoalError::Refused(work_refusal(why))),
    };
    delegate.authority.budget.spend = goal.budget;
    delegate.budget = people::Budget::Named;
    let mut dependencies = List::with_capacity(17);
    for name in &goal.after {
        for (earlier, &task) in start.goals.iter().zip(&start.made) {
            if &earlier.name == name {
                dependencies.push(jig_domain_core::Dependency::Existing(task)).expect("bounded waits");
                break;
            }
        }
    }
    if let Some(task) = start.after {
        dependencies.push(jig_domain_core::Dependency::Existing(task)).expect("the chat's live change");
    }
    delegate.dependencies = dependencies.into_boxed();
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
) -> bool {
    let Some(opening) = domain.forge.opening_milestone(request) else { return false };
    let (holder, offer) = (opening.holder, opening.offer);
    if let Some(mut start) = opening.plan.take() {
        if let people::Outcome::Created { first, .. } = outcome {
            start.milestone = *first;
            advance(domain, env, decision, request, holder, *start);
        } else if let Some(why) = outcome.party_refusal() {
            finish(
                domain,
                env,
                decision,
                request,
                (holder, offer),
                forge::ApplicationOutcome::CoreRefused(why.clone()),
                false,
            );
        } else if let people::Outcome::Again(why) = outcome {
            again(domain, env, decision, request, *why);
        } else {
            unreachable!("a gathering's start answers with a creation or refusal");
        }
        return true;
    }
    let start = checkpoint(domain, holder, offer).expect("the part's live checkpoint");
    if start.refusal.is_some() {
        let cancelled =
            if let people::Outcome::Cancelled { .. } = outcome { true } else { gone(domain, start.milestone) };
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
        let answer = forge::ApplicationOutcome::OfferStarted { task: *task, after: start.after, goals: start.made };
        finish(domain, env, decision, request, (holder, offer), answer, true);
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
    let number = Decimal::of(u64::from(start.offer));
    let words = if let Some(goal) = start.goals.get(start.made.len()) {
        bytes::concat(&[b"offer ", number.as_bytes(), b"'s goal `", &goal.name, b"` was refused: ", &why])
    } else {
        bytes::concat(&[b"offer ", number.as_bytes(), b"'s milestone could not be concluded: ", &why])
    };
    let text = bytes::utf8_replaced(&words);
    start.refusal = Some(bytes::copy_of(bytes::utf8_prefix(&text, 1024)));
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
    finish(domain, env, decision, request, (holder, start.offer), answer, false);
}

fn finish(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    request: Token,
    (holder, offer): (u64, u32),
    answer: forge::ApplicationOutcome,
    success: bool,
) {
    let mut out = Queue::uncapped();
    if checkpoint_ref(domain, holder, offer).is_some() {
        domain.forge.finish_milestone_start(holder, offer, success, &mut out);
    }
    domain.forge.milestone_answered(&crate::translate::environment_forge(env), request, Ok(answer), &mut out);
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
