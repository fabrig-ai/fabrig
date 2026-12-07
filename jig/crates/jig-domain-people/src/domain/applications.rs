//! Application core parts and request admission (domain/people/acts.md, 1).
use super::{Domain, asks, role};
use crate::{ApplicationScope, Kind, Limits, Outcome, PartyIntent, Refusal, Request, Role};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Op, Proposed};
use skein_lib::{Env, Id, Token};

/// Judge a connector's core part as its admitted party, without allocating another key.
/// The caller completes this part before the application flight (domain/people/acts.md, 1).
/// Explicit model selectors refuse `Lack::Models`: parts carry no model-name context yet.
#[expect(clippy::result_large_err, reason = "the part returns the contract's outcome by value")]
pub fn application_part(
    domain: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    intent: PartyIntent,
) -> Result<Request, Outcome> {
    domain.input();
    let id = Id::from_token(request);
    let flight = domain.party_pending(id).ok_or(Outcome::refused(Refusal::Unknown))?;
    let Some(Op::Application { .. }) = flight.intent.single() else {
        return Err(Outcome::refused(Refusal::NotOffered));
    };
    let application_project = flight.intent.project();
    // Account requests may wait on the accounts component; reissue must answer the keyed client.
    if let Some(
        Op::Restore { .. }
        | Op::Application { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::ReissueService { .. },
    ) = intent.single()
    {
        return Err(Outcome::refused(Refusal::NotOffered));
    }
    if intent.project() != application_project {
        return Err(Outcome::refused(Refusal::Unknown));
    }
    if let Some(why) = asks::shape(&env.limits, &intent) {
        return Err(Outcome::refused(why));
    }
    if crate::models::has_model_selector(&intent) {
        return Err(Outcome::refused(Refusal::Authority { lacking: crate::Lack::Models, proposable: None }));
    }
    let person = flight.key.person;
    let role = role(domain, person, application_project);
    if let Some(why) = admission(domain, person, role, &intent) {
        return Err(Outcome::refused(why));
    }
    let flight = domain.party_pending_mut(id).expect("admitted application flight");
    assert!(flight.part.is_none(), "one core part at a time");
    flight.part = Some(intent.clone());
    Ok(Request::Route {
        request,
        person,
        project: application_project,
        role,
        intent: Box::new(intent),
        models: Box::new([]),
    })
}

pub(super) fn admission(domain: &Domain, person: u64, role: Option<Role>, intent: &PartyIntent) -> Option<Refusal> {
    let op = intent.single()?;
    match op {
        Op::Restore { .. } | Op::Propose { proposed: Proposed::Settings { .. }, .. } => {
            for (_, holdings) in &domain.roles {
                for holding in &**holdings {
                    if holding.person == person {
                        return None;
                    }
                }
            }
            Some(Refusal::Role { held: None })
        }
        Op::ChangeSettings { projects, .. } => {
            for &project in projects {
                if !domain.has_project(project) || domain.deletions.contains_key(&project) {
                    return Some(Refusal::Unknown);
                }
                let held = super::role(domain, person, project);
                if held != Some(Role::Owner) {
                    return Some(Refusal::Role { held });
                }
            }
            if projects.is_empty() && role != Some(Role::Owner) { Some(Refusal::Role { held: role }) } else { None }
        }
        Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. } => {
            if role == Some(Role::Owner) {
                None
            } else {
                Some(Refusal::Role { held: role })
            }
        }
        Op::Application { .. } => {
            if intent.scope == ApplicationScope::Own || role.is_some() {
                None
            } else {
                Some(Refusal::Role { held: None })
            }
        }
        Op::AccountSignIn { holder, .. } | Op::AccountSignOut { holder, .. } | Op::AccountChange { holder, .. } => {
            if holds(domain, person, *holder) {
                None
            } else {
                Some(Refusal::Role { held: None })
            }
        }
        Op::EditNote { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::Adopt { .. }
        | Op::SetRoles { .. }
        | Op::ChangePolicy { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::SetPool { .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Amend { .. }
        | Op::Seen { .. }
        | Op::DecideEscalation { .. }
        | Op::DecideProposal { .. }
        | Op::Move { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Conclude { .. }
        | Op::Stop { .. }
        | Op::Cancel { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => None,
    }
}

/// Whether this party is the holder an account request names: a person for their own, a first
/// owner for the deployment's (domain/accounts.md, 3.2; domain/people/README.md, section 3). A service
/// holds no account and decides none of the deployment's.
#[must_use]
pub fn holds(domain: &Domain, person: u64, holder: crate::AccountHolder) -> bool {
    if domain.kind(person) != Some(Kind::Person) {
        return false;
    }
    match holder {
        crate::AccountHolder::Own => true,
        crate::AccountHolder::Deployment => {
            let Some(identity) = domain.identity(person) else { return false };
            for owner in &domain.owners {
                if owner.identity == identity.key {
                    return true;
                }
            }
            false
        }
    }
}

/// Forget the synchronous part while preserving its application key and digest.
pub fn application_part_done(domain: &mut Domain, request: Token) {
    domain.input();
    if let Some(flight) = domain.party_pending_mut(Id::from_token(request)) {
        flight.part = None;
    }
}
