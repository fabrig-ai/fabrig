//! Keyed requests, shared answer reservations and terminal replies (domain/people/acts.md, 1).
use super::{Domain, acts, admission, deadline, fact, mark_seen, role};
use crate::{
    Again, ApplicationScope, Fact, FullTable, Key, Limits, Outcome, OutcomeFamily, PartyIntent, Refusal, Reply,
    Request, RequestKey, Stored, TableFull,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use skein_lib::{Env, Id, List, Queue, ReplyTo, Time, Wall};

#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct Answered {
    pub(super) intent: PartyIntent,
    pub(super) models: Box<[Box<[u8]>]>,
    pub(super) outcome: Outcome,
    pub(super) at: Wall,
    pub(super) due: Time,
}

#[derive(Hash, Debug)]
pub(crate) struct PartyPending {
    pub(super) part: Option<PartyIntent>,
    pub(super) key: RequestKey,
    pub(super) intent: PartyIntent,
    pub(super) models: Box<[Box<[u8]>]>,
    pub(super) replies: List<ReplyTo>,
}

#[derive(Hash, Debug)]
pub(crate) enum Pending {
    Party(PartyPending),
    Act(acts::PendingAct),
    /// The answered move keeps its slab slot and key index for Written's answer.
    MoveOut {
        holder: crate::AccountHolder,
        account: u32,
        number: u32,
        source: u32,
    },
}
impl Pending {
    pub(super) fn party(&self) -> Option<&PartyPending> {
        match self {
            Self::Party(party) => Some(party),
            Self::Act(_) | Self::MoveOut { .. } => None,
        }
    }
    pub(super) fn party_mut(&mut self) -> Option<&mut PartyPending> {
        match self {
            Self::Party(party) => Some(party),
            Self::Act(_) | Self::MoveOut { .. } => None,
        }
    }
}

impl Domain {
    pub(super) fn party_pending(&self, id: Id<Pending>) -> Option<&PartyPending> {
        self.pending.get(id)?.party()
    }
    pub(super) fn party_pending_mut(&mut self, id: Id<Pending>) -> Option<&mut PartyPending> {
        self.pending.get_mut(id)?.party_mut()
    }

    /// Release a cancelled move's volatile Written place (protocol/llm.md, 5.6).
    /// `None` cancels all moves when the accounts component closes.
    pub fn cancel_moves(&mut self, source: Option<u32>) {
        self.input();
        for _ in 0..self.flights.capacity() {
            let mut found = None;
            for (key, id) in &self.flights {
                if let Pending::MoveOut { source: held, .. } = self.pending.get(*id).expect("indexed pending")
                    && (source.is_none() || source == Some(*held))
                {
                    found = Some((*key, *id));
                    break;
                }
            }
            let Some((key, id)) = found else { break };
            assert!(self.flights.remove(&key) == Some(id), "one cancelled move index");
            self.pending.retire(id);
        }
    }
}

pub(super) fn answer_expiry(at: Wall, limits: &Limits) -> Wall {
    Wall::from_nanos(at.as_nanos().saturating_add(limits.request_retention.as_nanos()))
}

pub(super) fn again(to: ReplyTo, why: Again, out: &mut Queue<Request>) {
    out.push(Request::Reply { to, reply: Reply::Again(why) });
}

pub(super) fn signed_out(to: ReplyTo, out: &mut Queue<Request>) {
    out.push(Request::Reply { to, reply: Reply::SignedOut });
}

pub(super) fn outcome_reply(outcome: Outcome) -> Reply {
    match outcome.family() {
        OutcomeFamily::Again(why) => Reply::Again(why),
        OutcomeFamily::SignedOut => Reply::SignedOut,
        OutcomeFamily::Compound
        | OutcomeFamily::Refused
        | OutcomeFamily::ServiceMade(_)
        | OutcomeFamily::ServiceReissued
        | OutcomeFamily::RolesSet(_)
        | OutcomeFamily::ProjectMade(_)
        | OutcomeFamily::Settled => Reply::Outcome(outcome),
    }
}

pub(super) fn refused(to: ReplyTo, refusal: Refusal, out: &mut Queue<Request>) {
    out.push(Request::Reply { to, reply: Reply::Refused(refusal) });
}

pub(super) fn admit_party(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    (sign_in, bytes): (u64, [u8; 16]),
    intent: PartyIntent,
    models: Box<[Box<[u8]>]>,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return again(to, Again::NotReady, out);
    }
    let Some(session) = domain.sign_ins.get(&sign_in) else {
        return signed_out(to, out);
    };
    if session.expires <= env.wall || session.due <= env.now {
        return signed_out(to, out);
    }
    let key = RequestKey { person: session.person, key: bytes };
    if let Some(why) = super::asks::shape(&env.limits, &intent).or(super::asks::client_recipes(&intent)) {
        return refused(to, why, out);
    }
    if !crate::valid_model_context(&intent, &models) {
        return refused(to, super::asks::invalid_context(&env.limits, &intent), out);
    }
    if let Some(answer) = domain.answers.get(&key)
        && (answer_expiry(answer.at, &env.limits) <= env.wall || answer.due <= env.now)
    {
        let old = domain.answers.remove(&key);
        assert!(old.is_some(), "expired answer was retained");
        domain.answer_alarms.cancel(key);
        out.push(Request::Erase { key: Key::Answer(key) });
    }
    if let Some(answer) = domain.answers.get(&key) {
        if answer.intent != intent || answer.models != models {
            return refused(to, Refusal::KeyConflict, out);
        }
        return out.push(Request::Reply { to, reply: Reply::Outcome(answer.outcome.clone()) });
    }

    if let Some(id) = domain.flights.get(&key).copied() {
        if let Pending::MoveOut { holder, account, .. } = domain.pending.get(id).expect("indexed move") {
            let same = intent.single()
                == Some(&Op::AccountChange {
                    holder: *holder,
                    change: crate::AccountChange::MoveOut { account: *account },
                });
            return if same { again(to, Again::Busy, out) } else { refused(to, Refusal::KeyConflict, out) };
        }
        let flight = domain.party_pending_mut(id).expect("key index names live pending request");
        if flight.intent != intent || flight.models != models {
            return refused(to, Refusal::KeyConflict, out);
        }
        if flight.replies.len() >= env.limits.waiters {
            room_pressure(domain, env, key, &intent, crate::CapacityCause::Waiters { limit: env.limits.waiters });
            return again(
                to,
                Again::TableFull(TableFull { table: FullTable::Waiters, figure: env.limits.waiters }),
                out,
            );
        }
        flight.replies.push(to).expect("bounded list room checked");
        return;
    }
    admit_new(domain, env, to, key, intent, models, out);
}

fn admit_new(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    key: RequestKey,
    intent: PartyIntent,
    models: Box<[Box<[u8]>]>,
    out: &mut Queue<Request>,
) {
    if let Some(project) = intent.named_project()
        && project != crate::DEPLOYMENT
        && !domain.has_project(project)
    {
        return refused(to, Refusal::Unknown, out);
    }
    let written = written_place(domain, key.person, &intent);
    // A move is admitted whole; Written transfers its already reserved place.
    // Seen and service reissue use only pending room (domain/people/acts.md, 1).
    let occupied = domain.answers.len().saturating_add(domain.acted.len()).saturating_add(answer_reservations(domain));
    let credit = u32::from(written.is_some());
    if occupied.saturating_sub(credit).saturating_add(answer_places(&intent)) > env.limits.requests {
        room_pressure(domain, env, key, &intent, crate::CapacityCause::Requests { limit: env.limits.requests });
        return again(to, full_answers(domain, env, occupied), out);
    }
    let project = intent.project();
    // Account requests check their holder, never a role. Seen retains its distinct admission.
    let role = match intent.scope {
        ApplicationScope::Own if !is_seen(&intent) => None,
        ApplicationScope::Own | ApplicationScope::Project(_) | ApplicationScope::Deployment => {
            role(domain, key.person, project)
        }
    };
    let refusal = admission(domain, key.person, role, &intent);
    if let Some(refusal) = refusal {
        if let Some((previous, id)) = written {
            assert!(domain.flights.remove(&previous) == Some(id), "Written consumes its reserved place");
            domain.pending.retire(id);
        }
        let outcome = Outcome::refused(refusal);
        save_answer(domain, env, key, intent, models, outcome.clone(), out);
        return out.push(Request::Reply { to, reply: outcome_reply(outcome) });
    }
    if written.is_none() && domain.pending.is_full() {
        room_pressure(domain, env, key, &intent, crate::CapacityCause::Pending { limit: env.limits.pending });
        return again(
            to,
            Again::TableFull(TableFull { table: FullTable::PendingKeys, figure: env.limits.pending }),
            out,
        );
    }
    let mut replies = List::with_capacity(env.limits.waiters);
    replies.push(to).expect("bounded list room checked");
    let flight =
        Pending::Party(PartyPending { key, intent: intent.clone(), models: models.clone(), replies, part: None });
    let id = match written {
        Some((previous, id)) => {
            assert!(domain.flights.remove(&previous) == Some(id), "Written takes its move's index");
            *domain.pending.get_mut(id).expect("reserved Written slot") = flight;
            id
        }
        None => domain.pending.insert(flight).expect("pending request admitted"),
    };
    let indexed = domain.flights.insert(key, id);
    assert!(indexed == Ok(None), "one key per flight within pending capacity");
    out.push(Request::Route {
        request: id.token(),
        person: key.person,
        project,
        role,
        intent: Box::new(intent),
        models,
    });
    fact(domain, Fact::Routed { person: key.person });
}

pub(super) fn full_answers(domain: &Domain, env: &Env<Limits>, held: u32) -> Again {
    let mut oldest = None;
    for (_, answer) in &domain.answers {
        oldest = Some(oldest.unwrap_or(answer.at).min(answer.at));
    }
    for (_, answer) in &domain.acted {
        oldest = Some(oldest.unwrap_or(answer.at()).min(answer.at()));
    }
    // Reservations have no expiry yet. With no retained answer, report
    // now: keep the ordinary backoff and the caller's patience, rather
    // than inventing an expiry for a decision still in flight.
    let room_at = match oldest {
        Some(at) => answer_expiry(at, &env.limits),
        None => env.wall,
    };
    Again::Full { held, room_at }
}

pub(super) fn room_pressure(
    domain: &mut Domain,
    env: &Env<Limits>,
    key: RequestKey,
    intent: &PartyIntent,
    cause: crate::CapacityCause,
) {
    let action = crate::capacity::action(intent, key.person);
    if domain.room_refusals.capacity() == 0 {
        domain.room_refusals_lost = domain.room_refusals_lost.saturating_add(1);
        return;
    }
    if domain.room_refusals.room() == 0 {
        domain.room_refusals.pop();
        domain.room_refusals_lost = domain.room_refusals_lost.saturating_add(1);
    }
    domain.room_refusals.push(crate::CapacityRefusal {
        key,
        project: crate::capacity::project(intent),
        action,
        at: env.wall,
        cause,
    });
}

pub(super) fn save_answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    key: RequestKey,
    intent: PartyIntent,
    models: Box<[Box<[u8]>]>,
    outcome: Outcome,
    out: &mut Queue<Request>,
) {
    if !reserves_answer(&intent) {
        return;
    }
    out.push(Request::Save {
        record: Stored::Answer {
            key,
            intent: Box::new(intent.clone()),
            models: models.clone(),
            outcome: outcome.clone(),
            at: env.wall,
        },
    });
    let due = deadline(env, answer_expiry(env.wall, &env.limits));
    let saved = domain.answers.insert(key, Answered { intent, models, outcome, at: env.wall, due });
    assert!(saved.is_ok(), "answer room reserved at request entrance");
    let armed = domain.answer_alarms.arm(key, due);
    assert!(armed.is_ok(), "one expiry per retained completed key");
    fact(domain, Fact::Answered { person: key.person });
}

pub(super) fn answer_reservations(domain: &Domain) -> u32 {
    let mut reserved = domain.act_flights.len();
    for (_, id) in &domain.flights {
        match domain.pending.get(*id).expect("key index names live pending request") {
            Pending::Party(flight) => reserved = reserved.saturating_add(answer_places(&flight.intent)),
            Pending::MoveOut { .. } => reserved = reserved.saturating_add(1),
            Pending::Act(_) => unreachable!("acts have their own index"),
        }
    }
    reserved
}

pub(super) fn answer_places(intent: &PartyIntent) -> u32 {
    if let Some(Op::AccountChange { change: crate::AccountChange::MoveOut { .. }, .. }) = intent.single() {
        2
    } else {
        u32::from(reserves_answer(intent))
    }
}

fn written_place(domain: &Domain, person: u64, intent: &PartyIntent) -> Option<(RequestKey, Id<Pending>)> {
    let Some(Op::AccountChange { holder, change: crate::AccountChange::Written { number } }) = intent.single() else {
        return None;
    };
    for (key, id) in &domain.flights {
        if let Pending::MoveOut { holder: held, number: moving, .. } = domain.pending.get(*id).expect("indexed move")
            && key.person == person
            && holder == held
            && number == moving
        {
            return Some((*key, *id));
        }
    }
    None
}

fn is_seen(intent: &PartyIntent) -> bool {
    if let Some(Op::Seen { .. }) = intent.single() {
        return true;
    }
    false
}

pub(super) fn reserves_answer(intent: &PartyIntent) -> bool {
    if let Some(Op::Seen { .. } | Op::ReissueService { .. }) = intent.single() {
        return false;
    }
    true
}

pub(super) fn decided(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Pending>,
    outcome: Outcome,
    out: &mut Queue<Request>,
) {
    if let Pending::Act(_) = domain.pending.get(id).expect("pending decision") {
        return acts::decided(domain, env, id, outcome, out);
    }
    let party = domain.party_pending(id).expect("pending decision").key.person;
    if let Outcome::MarkedSeen { seen } = outcome {
        mark_seen(domain, &env.limits, party, seen, out);
    }
    answer_decided(domain, env, id, outcome, out);
}

pub(super) fn answer_decided(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Pending>,
    outcome: Outcome,
    out: &mut Queue<Request>,
) {
    settle_party(domain, env, id, outcome, Receipt::Keep, out);
}

pub(super) fn budgets_unchanged(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Pending>,
    budgets: jig_domain_contract::settings::Budgets,
    out: &mut Queue<Request>,
) {
    settle_party(domain, env, id, Outcome::BudgetsSet { budgets }, Receipt::Omit, out);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Receipt {
    Keep,
    Omit,
}

fn settle_party(
    domain: &mut Domain,
    env: &Env<Limits>,
    id: Id<Pending>,
    outcome: Outcome,
    receipt: Receipt,
    out: &mut Queue<Request>,
) {
    let flight = domain.party_pending_mut(id).expect("root returns each routed request exactly once");
    let key = flight.key;
    let intent = flight.intent.clone();
    let models = flight.models.clone();
    let replies = core::mem::replace(&mut flight.replies, List::with_capacity(0));
    if let (
        Some(Op::AccountChange { holder, change: crate::AccountChange::MoveOut { .. } }),
        Outcome::AccountMovingOut { account, number, source },
    ) = (intent.single(), &outcome)
    {
        *domain.pending.get_mut(id).expect("admitted move") =
            Pending::MoveOut { holder: *holder, account: *account, number: *number, source: *source };
    } else {
        domain.pending.retire(id);
        let removed = domain.flights.remove(&key);
        assert!(removed == Some(id), "flight has one key index");
    }

    match outcome.family() {
        // A retry closes the flight without retaining its key.
        OutcomeFamily::Again(_) | OutcomeFamily::SignedOut | OutcomeFamily::ServiceReissued => {}
        OutcomeFamily::Compound
        | OutcomeFamily::Refused
        | OutcomeFamily::ServiceMade(_)
        | OutcomeFamily::RolesSet(_)
        | OutcomeFamily::ProjectMade(_)
        | OutcomeFamily::Settled => {
            if receipt == Receipt::Keep {
                save_answer(domain, env, key, intent, models, outcome.clone(), out);
            }
        }
    }
    for to in replies.into_boxed() {
        out.push(Request::Reply { to, reply: outcome_reply(outcome.clone()) });
    }
}
