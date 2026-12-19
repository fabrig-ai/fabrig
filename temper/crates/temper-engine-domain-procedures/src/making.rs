//! Made-repository adoption and its outcome.
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people;
use skein_lib::List;
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::adoption_refusal_words as refusal_words;

/// Only an adoption naming a kept Adopting row can be the connector's ask back.
#[must_use]
pub fn asked(
    domain: &forge::Domain,
    connector: u16,
    project: u32,
    adoption: &people::Adoption,
) -> Option<(forge::Adoption, skein_forge::api::Repository)> {
    if adoption.resource.connector != connector {
        return None;
    }
    let [forge, repository] = adoption.resource.path.as_ref() else { return None };
    let repository = skein_forge::api::Repository {
        forge: u16::from_be_bytes(forge.as_ref().try_into().ok()?),
        repository: u32::from_be_bytes(repository.as_ref().try_into().ok()?),
    };
    let role = match adoption.role {
        people::ResourceRole::Owned => forge::Role::Owned,
        people::ResourceRole::Fork => forge::Role::Fork,
        people::ResourceRole::Context => forge::Role::Context,
    };
    let [home, host, owner, name, prefix, landing, ci, checks @ ..] = adoption.options.as_ref() else { return None };
    let home = boolean(home)?;
    let ci = boolean(ci)?;
    let mut parsed = List::with_capacity(u32::try_from(checks.len()).ok()?);
    for check in checks {
        parsed.push(u32::from_be_bytes(check.as_ref().try_into().ok()?)).ok()?;
    }
    let key = forge::MakingKey { forge: repository.forge, org: owner.clone(), name: name.clone() };
    let row = domain.making(&key)?;
    let into = row.into.as_ref()?;
    let branch = match &row.state {
        forge::MakingState::Adopting { id, branch } if *id == u64::from(repository.repository) => branch,
        forge::MakingState::Adopting { .. }
        | forge::MakingState::Made { .. }
        | forge::MakingState::Waiting
        | forge::MakingState::Making
        | forge::MakingState::Failed(_) => return None,
    };
    if into.project != project
        || into.home != home
        || into.host != *host
        || branch != landing
        || role != forge::Role::Owned
        || !ci
        || prefix.as_ref() != b"temper/"
        || !checks.is_empty()
    {
        return None;
    }
    Some((
        forge::Adoption {
            project,
            home,
            forge: repository.forge,
            host: host.clone(),
            owner: owner.clone(),
            name: name.clone(),
            prefix: prefix.clone(),
            role,
            landing: landing.clone(),
            ci,
            checks: parsed.into_boxed(),
        },
        repository,
    ))
}
fn boolean(bytes: &[u8]) -> Option<bool> {
    match bytes {
        [0] => Some(false),
        [1] => Some(true),
        _ => None,
    }
}

#[must_use]
pub fn failed(key: forge::MakingKey, reason: forge::MakeFailure, words: Box<[u8]>) -> forge::Event {
    forge::Event::MakingActed {
        key,
        outcome: Some(forge::MakingFailed { step: forge::MakeStep::Adoption, reason, words }),
    }
}

#[must_use]
pub fn acted(key: forge::MakingKey, outcome: people::Outcome) -> forge::Event {
    match outcome {
        people::Outcome::Adopted { .. } => forge::Event::MakingActed { key, outcome: None },
        people::Outcome::Again(_) => forge::Event::MakingAgain { key },
        people::Outcome::Refused(refused) => match refused.why {
            people::Why::Refusal(why) => failed(key, forge::MakeFailure::NotAllowed, refusal_words(why)),
            people::Why::Problem(_)
            | people::Why::Denied { .. }
            | people::Why::Note(_)
            | people::Why::Moved { .. }
            | people::Why::HoldOwner { .. }
            | people::Why::Again { .. }
            | people::Why::Unavailable => unreachable!("deployment acts hold party refusal facts"),
        },
        people::Outcome::Restored { .. }
        | people::Outcome::ProjectRemoved { .. }
        | people::Outcome::AccountFinishing { .. }
        | people::Outcome::SettingsChanged { .. }
        | people::Outcome::MovedToNewest { .. }
        | people::Outcome::BudgetsSet { .. }
        | people::Outcome::Compound { .. }
        | people::Outcome::Created { .. }
        | people::Outcome::MarkedSeen { .. }
        | people::Outcome::Applied { .. }
        | people::Outcome::SignedOut
        | people::Outcome::NoteEdited { .. }
        | people::Outcome::ServiceMade { .. }
        | people::Outcome::ServiceReissued { .. }
        | people::Outcome::Proposed { .. }
        | people::Outcome::Withdrawn { .. }
        | people::Outcome::Left { .. }
        | people::Outcome::Stopped { .. }
        | people::Outcome::Concluded { .. }
        | people::Outcome::Cancelled { .. }
        | people::Outcome::Released { .. }
        | people::Outcome::Lifted { .. }
        | people::Outcome::PersonTaken { .. }
        | people::Outcome::PersonHandedBack { .. }
        | people::Outcome::PersonAnswered { .. }
        | people::Outcome::Moved { .. }
        | people::Outcome::ProposalDecided { .. }
        | people::Outcome::Said { .. }
        | people::Outcome::QuestionAnswered { .. }
        | people::Outcome::Amended { .. }
        | people::Outcome::RolesSet { .. }
        | people::Outcome::PolicyChanged { .. }
        | people::Outcome::Renamed { .. }
        | people::Outcome::ProjectMade { .. }
        | people::Outcome::PoolSet { .. }
        | people::Outcome::EscalationDecided { .. }
        | people::Outcome::AccountSignInStarted { .. }
        | people::Outcome::AccountSignedOut { .. }
        | people::Outcome::AccountKeyKept { .. }
        | people::Outcome::AccountProgramDeclared { .. }
        | people::Outcome::AccountReading { .. }
        | people::Outcome::AccountLoginAsked { .. }
        | people::Outcome::WorkerPauseAsked { .. }
        | people::Outcome::AccountChanged
        | people::Outcome::AccountMovingOut { .. }
        | people::Outcome::AccountMovedIn { .. }
        | people::Outcome::AccountRemoved { .. }
        | people::Outcome::VisibilitySet { .. } => {
            failed(key, forge::MakeFailure::Other, b"unexpected adoption act outcome".as_slice().into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> forge::MakingKey {
        forge::MakingKey { forge: 1, org: b"org".as_slice().into(), name: b"repo".as_slice().into() }
    }

    fn failed_with(reason: forge::MakeFailure, words: &[u8]) -> forge::Event {
        forge::Event::MakingActed {
            key: key(),
            outcome: Some(forge::MakingFailed { step: forge::MakeStep::Adoption, reason, words: words.into() }),
        }
    }

    #[test]
    fn the_connectors_act_answer_is_the_making_rows_next_step() {
        assert_eq!(
            acted(key(), people::Outcome::Adopted { project: 1 }),
            forge::Event::MakingActed { key: key(), outcome: None },
            "adopted"
        );
        assert_eq!(
            acted(key(), people::Outcome::Again(people::Again::Busy)),
            forge::Event::MakingAgain { key: key() },
            "jig busy"
        );
        assert_eq!(
            acted(key(), people::Outcome::SignedOut),
            failed_with(forge::MakeFailure::Other, b"unexpected adoption act outcome"),
            "another outcome"
        );
    }

    #[test]
    fn a_refused_act_fails_the_row_in_the_words_of_its_refusal() {
        for (name, refusal, words) in [
            (
                "no grant",
                people::Refusal::NotOffered,
                b"the forge connector is not granted adopt (engine.acts)".as_slice(),
            ),
            ("deleted project", people::Refusal::Unknown, b"adopt project no longer exists"),
            ("no first owner", people::Refusal::Role { held: None }, b"adopt has no configured first owner"),
        ] {
            assert_eq!(
                acted(key(), people::Outcome::refused(refusal)),
                failed_with(forge::MakeFailure::NotAllowed, words),
                "{name}"
            );
        }
    }
}
