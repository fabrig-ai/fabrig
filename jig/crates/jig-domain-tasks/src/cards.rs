//! A card and its question share a decision (jig/docs/design/domain/people/cards.md, 3–4).

use crate::domain::{Domain, record};
use crate::{
    AskedAbove, Authority, Budget, CharterScope, Deadline, DeferUntil, Delegation, Executor, Flags, Funder, Limits,
    MakeOrigin, Models, New, Numbers, Party, PersonAddress, Phase, Request, Scopes, Spec, Subscription,
    SubscriptionKind, Tools, WakePolicy, Was,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Queue, Wall};

const REPORT_WORDS: u32 = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CardLink {
    pub asker: u64,
    pub question: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CardRefusal {
    NoPerson,
    Closing,
    Held,
    NotOpen,
    NotHeld,
    Linked { to: AskedAbove },
    Room,
}

/// The core supplies the run identity, list judgment, bound and candidate numbers.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct MakingCard {
    pub conversation: u64,
    pub attempt: u32,
    pub project: u32,
    pub listed: bool,
    pub link: CardLink,
    pub words: Box<[u8]>,
    pub number: Option<u64>,
    pub bound: Option<Wall>,
    pub subscription: Option<u64>,
}

pub(crate) fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    act: MakingCard,
    out: &mut Queue<Request>,
) -> Result<u64, CardRefusal> {
    let conversation = record(domain, act.conversation).ok_or(CardRefusal::Closing)?;
    let Party::Person(person) = conversation.requester else { return Err(CardRefusal::NoPerson) };
    match conversation.phase {
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => {
            return Err(CardRefusal::Closing);
        }
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => {}
    }
    if conversation.grace.is_some() {
        return Err(CardRefusal::Closing);
    }
    if let Phase::Held { .. } = conversation.phase {
        return Err(CardRefusal::Held);
    }
    let CardLink { asker, question } = act.link;
    let credit = open_credit(domain, act.link).ok_or(CardRefusal::NotOpen)?;
    if !act.listed
        || conversation.project != act.project
        || credit.ticket(asker).current_task() != Some(act.conversation)
    {
        return Err(CardRefusal::NotHeld);
    }
    if let Some(state) = crate::deferrals::current_holding(domain, asker, credit)
        && let Some(to) = state.escalated
    {
        return Err(CardRefusal::Linked { to });
    }
    let number = act.number.ok_or(CardRefusal::Room)?;
    let watch = if act.bound.is_some() { Some(act.subscription.ok_or(CardRefusal::Room)?) } else { None };
    let member = member(conversation, person, number, act.words);
    let creator = Party::Task(act.conversation);
    let origin = MakeOrigin::Card(act.link);
    if domain
        .check_make_with_charters(&env.limits, creator, origin, core::slice::from_ref(&member), &[], false, &[])
        .is_err()
    {
        return Err(CardRefusal::Room);
    }
    if let Some(watch) = watch {
        // The target will be a new direct delegate with no questions, so it's readable
        // and cannot form a circle. Reserve the watch and the person delegate together.
        let replacing = condition_number(domain, act.link);
        if crate::subscriptions::check_room(
            domain,
            &env.limits,
            conversation,
            watch,
            replacing,
            (2, skein_lib::usize_of(env.limits.result_bytes)),
        )
        .is_err()
        {
            return Err(CardRefusal::Room);
        }
    }
    let _numbers = crate::domain::make_admitted(domain, env, creator, origin, Box::new([member]), &[], out);
    match watch {
        Some(watch) => crate::deferrals::install(
            domain,
            env,
            crate::deferrals::Act {
                project: act.project,
                task: act.conversation,
                attempt: act.attempt,
                asker,
                question,
                until: DeferUntil::Task { task: number },
                words: skein_lib::bytes::concat(&[b"asked your person as task ", Decimal::of(number).as_bytes()]),
                at: env.wall,
                bound: act.bound,
                subscription: Some(watch),
                reads_project: false,
            },
            Some(Subscription {
                number: watch,
                kind: SubscriptionKind::Task { target: number, held: false, result: true },
            }),
        ),
        None => domain.link_question(act.conversation, asker, question, AskedAbove::Task(number)),
    }
    Ok(number)
}

fn open_credit(domain: &Domain, link: CardLink) -> Option<&crate::QuestionCredit> {
    let asker = record(domain, link.asker)?;
    if let Some(crate::Ending::Cancelled { .. } | crate::Ending::Failed { .. }) = crate::context::closing(&asker.phase)
    {
        return None;
    }
    crate::deferrals::credit(domain, link.asker, link.question)
}

fn condition_number(domain: &Domain, link: CardLink) -> Option<u64> {
    domain.question_deferral(link.asker, link.question)?.condition
}

pub(crate) fn member(parent: &crate::TaskRecord, person: u64, number: u64, words: Box<[u8]>) -> New {
    New {
        charter: None,
        charter_scope: CharterScope::Project,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        number,
        project: parent.project,
        executor: Executor::Person(PersonAddress::Person(person)),
        spec: Spec { job: None, words, parameters: Box::new([]), inputs: Box::new([]), asks: false },
        contract: crate::Contract::Report { words: REPORT_WORDS },
        numbers: Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
        authority: Authority {
            tools: Tools(0),
            models: Models::NONE,
            grants: Box::new([]),
            delegation: Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: Budget { spend: 0, deadline: parent.authority.budget.deadline },
            notes: Scopes(0),
            note_resources: Box::new([]),
        },
        funder: Funder::Task(parent.number),
        deadline: Deadline::Named,
        label: 0,
        flags: Flags::PLAIN,
        llm: None,
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: WakePolicy::DEFAULT,
        wake_mark: false,
        recurring: None,
        cadence: None,
        tracked: None,
    }
}

/// A step's operations can settle or link the same question. Link the new card only
/// after applying them, and leave the person task as made if the holding has changed.
pub(crate) fn link_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    number: u64,
    link: CardLink,
    out: &mut Queue<Request>,
) {
    if !can_link(domain, holder, link) {
        return;
    }
    crate::domain::task_mut(domain, number).expect("card made in this step").record.card = Some(link);
    index(domain, number, link);
    domain.link_question(holder, link.asker, link.question, AskedAbove::Task(number));
    crate::domain::publish(domain, env, number, out);
}

fn can_link(domain: &Domain, holder: u64, link: CardLink) -> bool {
    let Some(credit) = open_credit(domain, link) else { return false };
    if credit.ticket(link.asker).current_task() != Some(holder) {
        return false;
    }
    match crate::deferrals::current_holding(domain, link.asker, credit) {
        Some(state) => state.escalated.is_none(),
        None => true,
    }
}

impl Domain {
    /// A conversation's live delegates that serve questions as cards.
    #[must_use]
    pub fn live_cards(&self, conversation: u64) -> List<u64> {
        let mut cards = List::uncapped();
        if let Some(row) = record(self, conversation) {
            for &delegate in &row.delegates {
                if let Some(child) = record(self, delegate)
                    && child.card.is_some()
                {
                    cards.push(delegate).expect("bounded live delegates");
                }
            }
        }
        cards
    }
}

pub(crate) fn index(domain: &mut Domain, task: u64, link: CardLink) {
    assert!(domain.cards.insert((link.asker, link.question, task), ()) == Ok(None), "one live card index per task");
}

pub(crate) fn unindex(domain: &mut Domain, task: u64, link: CardLink) {
    assert!(domain.cards.remove(&(link.asker, link.question, task)).is_some(), "live card indexed");
}

pub(crate) fn cancel_for(
    domain: &mut Domain,
    env: &Env<Limits>,
    asker: u64,
    question: Option<u64>,
    out: &mut Queue<Request>,
) {
    let first = (asker, question.unwrap_or(0), 0);
    let last = (asker, question.unwrap_or(u64::MAX), u64::MAX);
    let mut tasks = List::uncapped();
    for (&(_, _, task), ()) in domain.cards.range(first..=last) {
        tasks.push(task).expect("live card index bounded");
    }
    for task in tasks.into_boxed() {
        crate::closing::cancel_card(domain, env, task, out);
    }
}
