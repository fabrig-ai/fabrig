//! Connector-scoped deployment flights and retained outcomes (domain/people/acts.md, 3).
use super::{Domain, Pending, answer_expiry, answer_reservations, deadline};
use crate::{
    ActKey, ActKind, Again, DeploymentIntent, Key, LimitKind, Limits, Outcome, OutcomeFamily, Refusal, Request, Stored,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use skein_lib::{Env, Id, List, Queue, ReplyTo, Time, Wall};

#[derive(Hash, Debug)]
pub(crate) struct PendingAct {
    key: ActKey,
    act: Box<DeploymentIntent>,
    replies: List<ActReply>,
}
#[derive(Hash, Debug)]
pub(crate) struct Acted {
    act: Box<DeploymentIntent>,
    outcome: Outcome,
    at: Wall,
    due: Time,
}

impl Acted {
    pub(super) const fn outcome(&self) -> &Outcome {
        &self.outcome
    }
    pub(super) fn project_deadline(&mut self, env: &Env<Limits>) -> Time {
        self.due = deadline(env, answer_expiry(self.at, &env.limits));
        self.due
    }
    pub(super) fn project(&self) -> Option<u32> {
        if let Some(project) = super::deletion::act_project(&self.act) {
            return Some(project);
        }
        super::deletion::made_project(&self.outcome)
    }
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    pub(super) const fn due(&self) -> Time {
        self.due
    }
    pub(super) const fn at(&self) -> Wall {
        self.at
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the deployment entrance explicitly excludes every operation of another actor"
)]
fn valid(limits: &Limits, scope: ApplicationScope, op: &Op) -> Result<(ActKind, Option<u16>), Refusal> {
    Ok(match op {
        Op::RemoveProject { .. } => {
            if project(scope)? == 0 {
                return Err(Refusal::Unknown);
            }
            (ActKind::RemoveProject, None)
        }
        Op::Close { task, reason, .. } => {
            project(scope)?;
            if *task == 0 {
                return Err(Refusal::Unknown);
            }
            if reason.len() > skein_lib::length::usize_of(limits.words) {
                return Err(Refusal::Limit { which: LimitKind::Words });
            }
            (ActKind::Close, None)
        }
        Op::MakeStanding { member, charter, name, .. } => {
            project(scope)?;
            if let Some(name) = name {
                match jig_domain_contract::ops::task_name_rule(name) {
                    Ok(None) => {}
                    Ok(Some(rule)) => return Err(Refusal::NotWellFormed { at: 0, why: crate::Malformed::Name(rule) }),
                    Err(_) => return Err(Refusal::Limit { which: LimitKind::Words }),
                }
            }
            valid_standing_member(limits, member, charter.as_deref())?;
            (ActKind::MakeStanding, None)
        }
        Op::AmendStanding { task, amendment, charter } => {
            project(scope)?;
            if *task == 0 {
                return Err(Refusal::Unknown);
            }
            valid_standing_amendment(limits, amendment, charter.as_deref())?;
            (ActKind::AmendStanding, None)
        }
        Op::Adopt { adoption } => {
            project(scope)?;
            if !super::valid_adoption(limits, adoption) {
                return Err(Refusal::Limit { which: LimitKind::Resource });
            }
            (ActKind::Adopt, Some(adoption.resource.connector))
        }
        Op::MakeProject { maker, name, .. } => {
            deployment(scope)?;
            if maker.is_none() {
                return Err(Refusal::Unknown);
            }
            if name.len() > crate::NAME_BYTES {
                return Err(Refusal::NotWellFormed { at: 0, why: crate::Malformed::Name(crate::NameRule::Long) });
            }
            (ActKind::MakeProject, None)
        }
        Op::AddKey { .. } => {
            deployment(scope)?;
            (ActKind::AddKey, None)
        }
        Op::RemoveAccount { .. } => {
            deployment(scope)?;
            (ActKind::RemoveAccount, None)
        }
        Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Amend { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::Rename { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Application { .. } => return Err(Refusal::NotOffered),
    })
}

fn valid_standing_member(limits: &Limits, member: &crate::Member, charter: Option<&[u8]>) -> Result<(), Refusal> {
    if member.recipe.is_some() || member.recipes.is_some() {
        return Err(Refusal::NotOffered);
    }
    let batch = core::slice::from_ref(member);
    if !crate::batch::valid(limits, batch) || !crate::words::batch_words(batch) {
        return Err(Refusal::Limit { which: crate::batch::invalid(limits, batch) });
    }
    charter_bound(charter)
}

fn valid_standing_amendment(
    limits: &Limits,
    amendment: &crate::Amendment,
    charter: Option<&[u8]>,
) -> Result<(), Refusal> {
    if let Some(name) = &amendment.name
        && name.len() > jig_domain_contract::ops::TASK_NAME_BYTES
    {
        return Err(Refusal::NotOffered);
    }
    if !crate::amendment::valid(limits, amendment) || !crate::words::amendment_words(amendment) {
        return Err(Refusal::Limit { which: LimitKind::Words });
    }
    charter_bound(charter)
}

fn charter_bound(charter: Option<&[u8]>) -> Result<(), Refusal> {
    if let Some(charter) = charter
        && charter.len() > skein_lib::usize_of(jig_domain_contract::recipes::NAME_BYTES)
    {
        return Err(Refusal::NotOffered);
    }
    Ok(())
}

fn project(scope: ApplicationScope) -> Result<u32, Refusal> {
    match scope {
        ApplicationScope::Project(project) => Ok(project),
        ApplicationScope::Deployment | ApplicationScope::Own => Err(Refusal::Unknown),
    }
}

fn deployment(scope: ApplicationScope) -> Result<(), Refusal> {
    if scope == ApplicationScope::Deployment { Ok(()) } else { Err(Refusal::Unknown) }
}

#[derive(Hash, Debug)]
enum ActReply {
    Root(ReplyTo),
    Connector(ActKey),
}

fn answer(to: ActReply, outcome: Outcome, out: &mut Queue<Request>) {
    out.push(match to {
        ActReply::Root(to) => Request::Acted { to, outcome },
        ActReply::Connector(key) => Request::ConnectorActed { key, outcome },
    });
}

pub(super) fn admit(domain: &mut Domain, env: &Env<Limits>, act: Act, out: &mut Queue<Request>) {
    let Act { by, scope, mut ops, compound } = act;
    let Actor::Deployment { connector, key, reply } = by else { unreachable!("deployment act") };
    let key = ActKey { connector: connector.0, key };
    let to = match reply {
        Some(to) => ActReply::Root(to),
        None => ActReply::Connector(key),
    };
    if !domain.ready() {
        return answer(to, Outcome::Again(Again::NotReady), out);
    }
    if compound || ops.len() != 1 {
        return answer(to, Outcome::refused(Refusal::Limit { which: LimitKind::Operations }), out);
    }
    let op = ops.swap_remove(0).expect("one deployment operation");
    let (kind, owning_connector) = match valid(&env.limits, scope, &op) {
        Ok(valid) => valid,
        Err(why) => return answer(to, Outcome::refused(why), out),
    };
    // Reply addresses are waiter state, not part of the act's durable identity.
    let act = Box::new(DeploymentIntent { scope, op });
    if let Some(saved) = domain.acted.get(&key)
        && (answer_expiry(saved.at, &env.limits) <= env.wall || saved.due <= env.now)
    {
        drop(domain.acted.remove(&key));
        domain.act_alarms.cancel(key);
        out.push(Request::Erase { key: Key::Acted(key) });
    }
    if let Some(saved) = domain.acted.get(&key) {
        let outcome = if saved.act == act { saved.outcome.clone() } else { Outcome::refused(Refusal::KeyConflict) };
        return answer(to, outcome, out);
    }
    if let Some(id) = domain.act_flights.get(&key).copied() {
        let Pending::Act(flight) = domain.pending.get_mut(id).expect("indexed act is live") else {
            unreachable!("act index")
        };
        if flight.act != act {
            return answer(to, Outcome::refused(Refusal::KeyConflict), out);
        }
        if flight.replies.len() >= env.limits.waiters {
            return busy(domain, to, out);
        }
        flight.replies.push(to).expect("waiter room checked");
        return;
    }
    let mut granted = false;
    for grant in &domain.grants {
        if grant.connector == key.connector && grant.may.contains(&kind) {
            granted = true;
        }
    }
    if !granted {
        return answer(to, Outcome::refused(Refusal::NotOffered), out);
    }
    if domain.owners.is_empty() {
        return answer(to, Outcome::refused(Refusal::Role { held: None }), out);
    }
    // Permanent subject refusals also need a reserved answer place.
    if domain.answers.len().saturating_add(domain.acted.len()).saturating_add(answer_reservations(domain))
        >= env.limits.requests
    {
        return busy(domain, to, out);
    }
    if let Some(owning_connector) = owning_connector
        && owning_connector != key.connector
    {
        let outcome = Outcome::refused(Refusal::NotOffered);
        save(domain, env, key, act, outcome.clone(), env.wall, out);
        return answer(to, outcome, out);
    }
    if domain.pending.is_full() {
        return busy(domain, to, out);
    }
    let mut replies = List::with_capacity(env.limits.waiters);
    replies.push(to).expect("positive waiter capacity");
    let id = domain
        .pending
        .insert(Pending::Act(PendingAct { key, act: act.clone(), replies }))
        .expect("pending room checked");
    assert!(domain.act_flights.insert(key, id) == Ok(None), "one connector key per flight");
    out.push(Request::Act { request: id.token(), connector: key.connector, act });
}

fn busy(domain: &mut Domain, to: ActReply, out: &mut Queue<Request>) {
    // The existing capacity feed names party keys; count unsampled deployment pressure
    // without inventing a person or changing that client document.
    domain.room_refusals_lost = domain.room_refusals_lost.saturating_add(1);
    answer(to, Outcome::Again(Again::Busy), out);
}

pub(super) fn decided(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Pending>,
    outcome: Outcome,
    out: &mut Queue<Request>,
) {
    let Pending::Act(flight) = domain.pending.get_mut(id).expect("one decision per act flight") else {
        unreachable!("act decision")
    };
    let key = flight.key;
    let act = flight.act.clone();
    let replies = core::mem::replace(&mut flight.replies, List::with_capacity(0));
    domain.pending.retire(id);
    assert!(domain.act_flights.remove(&key) == Some(id), "act has one index");
    let gone = match super::deletion::act_project(&act) {
        Some(project) => !domain.has_project(project) && !domain.deletions.contains_key(&project),
        None => false,
    };
    if permanent(&outcome) && !(gone && outcome == Outcome::refused(Refusal::Unknown)) {
        save(domain, env, key, act, outcome.clone(), env.wall, out);
    }
    for to in replies.into_boxed() {
        answer(to, outcome.clone(), out);
    }
}

fn save(
    domain: &mut Domain,
    env: &Env<Limits>,
    key: ActKey,
    act: Box<DeploymentIntent>,
    outcome: Outcome,
    at: Wall,
    out: &mut Queue<Request>,
) {
    // Standing-file applications retry refusals under the same key. A made
    // answer still joins and replays exactly as other deployment acts do.
    if let Outcome::Refused(_) = outcome
        && let Op::MakeStanding { .. } | Op::AmendStanding { .. } | Op::Close { .. } = act.op
    {
        return;
    }
    out.push(Request::Save { record: Stored::Acted { key, act: act.clone(), outcome: outcome.clone(), at } });
    retain(domain, env, key, act, outcome, at);
}
fn retain(domain: &mut Domain, env: &Env<Limits>, key: ActKey, act: Box<DeploymentIntent>, outcome: Outcome, at: Wall) {
    let due = deadline(env, answer_expiry(at, &env.limits));
    assert!(domain.acted.insert(key, Acted { act, outcome, at, due }).is_ok(), "answer room reserved");
    assert!(domain.act_alarms.arm(key, due).is_ok(), "one alarm per act");
}
pub(super) fn load(domain: &mut Domain, key: ActKey, act: Box<DeploymentIntent>, outcome: Outcome, at: Wall) {
    assert!(domain.acted.insert(key, Acted { act, outcome, at, due: Time::ZERO }).is_ok(), "acted fit checked");
}

fn permanent(outcome: &Outcome) -> bool {
    match outcome.family() {
        OutcomeFamily::Again(_) | OutcomeFamily::SignedOut => false,
        OutcomeFamily::Compound
        | OutcomeFamily::Refused
        | OutcomeFamily::ServiceMade(_)
        | OutcomeFamily::ServiceReissued
        | OutcomeFamily::RolesSet(_)
        | OutcomeFamily::ProjectMade(_)
        | OutcomeFamily::Settled => true,
    }
}

#[cfg(test)]
#[path = "../tests/act_charges.rs"]
mod tests;

#[cfg(test)]
mod classifications {
    use super::*;
    use crate::Reply;
    use crate::tests::outcome_classes;

    #[test]
    fn outcome_classes_keep_status_retention_reply_and_capacity() {
        for (outcome, family, status, refusal) in outcome_classes() {
            assert_eq!(outcome.family(), family, "{outcome:?}");
            assert_eq!(outcome.party_refusal(), refusal.as_ref(), "{outcome:?}");
            assert_eq!(outcome.act_status(), status, "{outcome:?}");
            let (kept, reply) = match family {
                OutcomeFamily::Again(why) => (false, Reply::Again(why)),
                OutcomeFamily::SignedOut => (false, Reply::SignedOut),
                OutcomeFamily::Compound
                | OutcomeFamily::Refused
                | OutcomeFamily::ServiceMade(_)
                | OutcomeFamily::ServiceReissued
                | OutcomeFamily::RolesSet(_)
                | OutcomeFamily::ProjectMade(_)
                | OutcomeFamily::Settled => (true, Reply::Outcome(outcome.clone())),
            };
            assert_eq!(permanent(&outcome), kept, "{outcome:?}");
            assert_eq!(super::super::requests::outcome_reply(outcome.clone()), reply, "{outcome:?}");
            let capacity = if refusal == Some(Refusal::Limit { which: LimitKind::Projects }) {
                Some(crate::CapacityCause::Limit { which: LimitKind::Projects })
            } else {
                None
            };
            assert_eq!(crate::capacity::permanent(&outcome), capacity, "{outcome:?}");
            let made = match family {
                OutcomeFamily::ProjectMade(project) => Some(project),
                OutcomeFamily::Again(_)
                | OutcomeFamily::SignedOut
                | OutcomeFamily::Compound
                | OutcomeFamily::Refused
                | OutcomeFamily::ServiceMade(_)
                | OutcomeFamily::ServiceReissued
                | OutcomeFamily::RolesSet(_)
                | OutcomeFamily::Settled => None,
            };
            assert_eq!(super::super::deletion::made_project(&outcome), made, "{outcome:?}");
        }
    }
}
