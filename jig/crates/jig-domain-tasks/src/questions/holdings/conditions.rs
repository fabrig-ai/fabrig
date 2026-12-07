//! Arrivals and losses at current holdings (jig/docs/design/domain/tasks/deferrals.md, 3–5).
use super::{Location, credit_for, first_asker, slot};
use crate::domain::{record, task_mut};
use crate::{
    DeferUntil, Deferral, Domain, Heard, HoldingEntry, HoldingEntryKind, HoldingRef, HoldingState, Limits, Request,
    TaskRecord,
};
use skein_lib::{Env, List, Map, Queue, Set, Wall};

#[derive(Clone, Copy)]
enum Condition {
    Answer(u64),
    Subscription(u64),
    Horizon(Wall),
}

impl Condition {
    fn matches(self, holding: Option<&HoldingState>) -> bool {
        let Some(deferral) = unmet_deferral(holding) else { return false };
        match self {
            Self::Answer(number) => deferral.until == (DeferUntil::Answer { question: number }),
            Self::Subscription(number) => deferral.condition == Some(number),
            Self::Horizon(through) => match crate::deferrals::ends_at(deferral) {
                Some(at) => at <= through,
                None => false,
            },
        }
    }
}

fn unmet_deferral(holding: Option<&HoldingState>) -> Option<&Deferral> {
    let deferral = holding?.deferral.as_ref()?;
    if deferral.met.is_none() { Some(deferral) } else { None }
}

/// The subscriptions installed by current unmet deferrals (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
pub(crate) fn unmet_subscriptions(domain: &Domain, row: &TaskRecord) -> Set<u64> {
    let mut subscriptions = Set::with_capacity(u32::MAX);
    for position in &row.question_lines {
        if position.answer.is_none() && first_asker(domain, row.number, position.message).is_some() {
            include_subscription(&mut subscriptions, position.holding.as_ref());
        }
    }
    for (&(_, number), &asker) in domain.passed_questions.range((row.number, 0)..=(row.number, u64::MAX)) {
        let credit = credit_for(domain, asker, number).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        include_subscription(&mut subscriptions, offer.holding.as_ref());
    }
    for holding in row.connector_holdings() {
        include_subscription(&mut subscriptions, Some(&holding.state));
    }
    for message in row.unrecorded() {
        include_subscription(&mut subscriptions, Some(&message.state));
    }
    for &wait in &crate::decision_holdings::for_holder(domain, row.number) {
        include_subscription(&mut subscriptions, wait.state(domain));
    }
    subscriptions
}

fn include_subscription(subscriptions: &mut Set<u64>, holding: Option<&HoldingState>) {
    if let Some(deferral) = unmet_deferral(holding)
        && let Some(number) = deferral.condition
    {
        subscriptions.insert(number).expect("deferrals are bounded by the holder's records");
    }
}

#[derive(Debug)]
struct Place {
    owner: u64,
    location: Location,
}

impl Domain {
    /// The asker owns the wait clock, even when the current holding is on another task.
    #[must_use]
    pub fn held_question_asker(&self, holder: u64, question: u64) -> Option<u64> {
        if let Some(&asker) = self.passed_questions.get(&(holder, question)) {
            Some(asker)
        } else {
            first_asker(self, holder, question)
        }
    }
}

fn matching(domain: &Domain, holder: u64, condition: Condition) -> Map<u64, Place> {
    let mut found = Map::uncapped();
    let Some(row) = record(domain, holder) else { return found };
    for position in &row.question_lines {
        if position.answer.is_none()
            && condition.matches(position.holding.as_ref())
            && first_asker(domain, holder, position.message).is_some()
        {
            found
                .insert(position.message, Place { owner: holder, location: Location::First })
                .expect("one first holding per question");
        }
    }
    for (&(_, question), &asker) in domain.passed_questions.range((holder, 0)..=(holder, u64::MAX)) {
        let credit = credit_for(domain, asker, question).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        if condition.matches(offer.holding.as_ref()) {
            found
                .insert(question, Place { owner: asker, location: Location::Passed })
                .expect("one current holding per question");
        }
    }
    found
}

fn meet(domain: &Domain, holder: u64, condition: Condition, out: &mut Queue<Request>) -> bool {
    let found = matching(domain, holder, condition);
    let mut entries = List::uncapped();
    for (&question, _) in &found {
        entries
            .push(HoldingEntry { holding: HoldingRef::Question { question }, kind: HoldingEntryKind::Met })
            .expect("one entry per match");
    }
    if let Some(row) = record(domain, holder) {
        for holding in row.connector_holdings() {
            if condition.matches(Some(&holding.state)) {
                entries
                    .push(HoldingEntry { holding: holding.reference(), kind: HoldingEntryKind::Met })
                    .expect("one entry per match");
            }
        }
        for message in row.unrecorded() {
            if condition.matches(Some(&message.state)) {
                entries
                    .push(HoldingEntry {
                        holding: HoldingRef::Message { message: message.word.number },
                        kind: HoldingEntryKind::Met,
                    })
                    .expect("one entry per match");
            }
        }
    }
    for &wait in &crate::decision_holdings::for_holder(domain, holder) {
        if condition.matches(wait.state(domain)) {
            entries
                .push(HoldingEntry {
                    holding: HoldingRef::Decision { decision: wait.decision },
                    kind: HoldingEntryKind::Met,
                })
                .expect("one entry per match");
        }
    }
    if entries.is_empty() {
        return false;
    }
    out.push(Request::HoldingEntriesDue { task: holder, entries: entries.into_boxed() });
    true
}

fn end_questions(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    found: &Map<u64, Place>,
    paced_through: Option<Wall>,
) -> bool {
    if found.is_empty() {
        return false;
    }
    for (&question, place) in found {
        let holding = slot(domain, place.owner, question, place.location).expect("matching holding still in place");
        let holding = holding.as_mut().expect("matching deferral has a holding");
        let deferral = holding.deferral.take().expect("matching condition still deferred");
        // The deferral named this holding even when its entry never reached a fence.
        if holding.heard.is_none() {
            holding.heard = Some(Heard { attempt: deferral.attempt, at: deferral.since });
        }
        holding.mark = Some(env.wall);
        if let Some(subscription) = deferral.condition {
            crate::deferrals::disarm(domain, &env.limits, holder, subscription);
        }
        super::changed(domain, place.owner);
    }
    super::pace::changed(domain, holder);
    crate::stuck::deferral_ended(domain, holder, paced_through)
}

fn end_non_questions(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    condition: Condition,
    through: Wall,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = task_mut(domain, holder) else { return false };
    let mut entries = List::uncapped();
    let mut conditions = List::uncapped();
    let Some(agent) = row.record.agent_mut() else { return false };
    for holding in &mut agent.connector_holdings {
        if condition.matches(Some(&holding.state)) {
            if let Some(subscription) = crate::connector_holdings::lose_deferral(holder, holding, env.wall, out) {
                conditions.push(subscription).expect("one condition per deferral");
            }
            entries
                .push(HoldingEntry { holding: holding.reference(), kind: HoldingEntryKind::Reminder })
                .expect("one reminder per dead deferral");
        }
    }
    for message in &mut agent.unrecorded {
        if condition.matches(Some(&message.state)) {
            let deferral = message.state.deferral.take().expect("matching message is deferred");
            message.state.mark = Some(env.wall);
            if let Some(subscription) = deferral.condition {
                conditions.push(subscription).expect("one condition per deferral");
            }
            entries
                .push(HoldingEntry {
                    holding: HoldingRef::Message { message: message.word.number },
                    kind: HoldingEntryKind::Reminder,
                })
                .expect("one reminder per dead deferral");
        }
    }
    for &wait in &crate::decision_holdings::for_holder(domain, holder) {
        if condition.matches(wait.state(domain)) {
            crate::decision_holdings::lose(domain, env, wait);
            entries
                .push(HoldingEntry {
                    holding: HoldingRef::Decision { decision: wait.decision },
                    kind: HoldingEntryKind::Reminder,
                })
                .expect("one reminder per dead deferral");
        }
    }
    if entries.is_empty() {
        return false;
    }
    for subscription in conditions.into_boxed() {
        crate::deferrals::disarm(domain, &env.limits, holder, subscription);
    }
    super::changed(domain, holder);
    super::pace::after_loss(
        domain,
        &env.limits,
        record(domain, holder).expect("holder still live"),
        through,
        entries,
        out,
    );
    true
}

pub(super) fn horizon_ended(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    through: Wall,
    out: &mut Queue<Request>,
) -> bool {
    let condition = Condition::Horizon(through);
    let found = matching(domain, holder, condition);
    let recheck = end_questions(domain, env, holder, &found, Some(through));
    end_non_questions(domain, env, holder, condition, through, out) || recheck
}

pub(crate) fn answer_met(domain: &mut Domain, holder: u64, question: u64, at: Wall, out: &mut Queue<Request>) {
    super::escalation::ended(domain, holder, crate::AskedAbove::Question(question), at);
    meet(domain, holder, Condition::Answer(question), out);
}

pub(crate) fn answer_ended(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    question: u64,
    out: &mut Queue<Request>,
) {
    super::escalation::ended(domain, holder, crate::AskedAbove::Question(question), env.wall);
    let condition = Condition::Answer(question);
    let found = matching(domain, holder, condition);
    end_questions(domain, env, holder, &found, None);
    end_non_questions(domain, env, holder, condition, env.wall, out);
}

pub(crate) fn subscription_met(domain: &Domain, holder: u64, subscription: u64, out: &mut Queue<Request>) -> bool {
    meet(domain, holder, Condition::Subscription(subscription), out)
}

pub(crate) fn subscription_ended(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    subscription: u64,
    out: &mut Queue<Request>,
) -> bool {
    let condition = Condition::Subscription(subscription);
    let found = matching(domain, holder, condition);
    end_questions(domain, env, holder, &found, None);
    end_non_questions(domain, env, holder, condition, env.wall, out) || !found.is_empty()
}
