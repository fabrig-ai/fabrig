//! People outcomes: two record refusal tags, one domain shape (jig/docs/design/domain/operations.md, 5).
use crate::generated::people as mapped;
use crate::people_v17 as wire;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::{AccountHostFailure, Outcome, Setting};
use skein_lib::{List, Token, Wall};

#[expect(clippy::too_many_lines, reason = "the two stored refusal tags require an exhaustive outcome translation")]
pub(super) fn encode(outcome: &Outcome) -> Result<wire::Outcome, wire::Problem> {
    Ok(match outcome {
        Outcome::Refused(refused) => {
            let party = refused.party().ok_or(wire::paths::ROW_VALUE.problem(skein_codec::Reason::Malformed))?;
            let why = mapped::refusal_to_record(party)?;
            match refused.at {
                Some(at) => wire::Outcome::CompoundRefused(wire::OutcomeCompoundRefused { at, why }),
                None => wire::Outcome::Refused(wire::OutcomeRefused { value: why }),
            }
        }
        Outcome::Again(why) => wire::Outcome::Again(wire::OutcomeAgain { value: super::again_to_record(why) }),
        Outcome::SignedOut => wire::Outcome::SignedOut,
        Outcome::AccountChanged => wire::Outcome::AccountChanged,
        Outcome::Renamed { project } => wire::Outcome::Renamed(wire::OutcomeRenamed { project: *project }),
        Outcome::ProjectMade { project } => wire::Outcome::ProjectMade(wire::OutcomeProjectMade { project: *project }),
        Outcome::Compound { project, operations, first_message } => wire::Outcome::Compound(wire::OutcomeCompound {
            project: *project,
            operations: *operations,
            first_message: *first_message,
        }),
        Outcome::Created { first, last, given } => wire::Outcome::Created(wire::OutcomeCreated {
            first: *first,
            last: *last,
            given: match given {
                Some(given) => Some(mapped::given_to_record(given)),
                None => None,
            },
        }),
        Outcome::MarkedSeen { seen } => {
            wire::Outcome::MarkedSeen(wire::OutcomeMarkedSeen { seen: mapped::seen_to_record(seen) })
        }
        Outcome::Applied { connector, token } => {
            wire::Outcome::Applied(wire::OutcomeApplied { connector: *connector, token: token.raw() })
        }
        Outcome::NoteEdited { name } => wire::Outcome::NoteEdited(wire::OutcomeNoteEdited { name: *name }),
        Outcome::ServiceMade { person } => wire::Outcome::ServiceMade(wire::OutcomeServiceMade { person: *person }),
        Outcome::Adopted { project } => wire::Outcome::Adopted(wire::OutcomeAdopted { project: *project }),
        Outcome::Proposed { proposal, to } => {
            wire::Outcome::Proposed(wire::OutcomeProposed { proposal: *proposal, to: *to })
        }
        Outcome::Stopped { task } => wire::Outcome::Stopped(wire::OutcomeStopped { task: *task }),
        Outcome::Cancelled { task } => wire::Outcome::Cancelled(wire::OutcomeCancelled { task: *task }),
        Outcome::Released { task } => wire::Outcome::Released(wire::OutcomeReleased { task: *task }),
        Outcome::PersonTaken { task } => wire::Outcome::PersonTaken(wire::OutcomePersonTaken { task: *task }),
        Outcome::PersonHandedBack { task } => {
            wire::Outcome::PersonHandedBack(wire::OutcomePersonHandedBack { task: *task })
        }
        Outcome::PersonAnswered { task } => wire::Outcome::PersonAnswered(wire::OutcomePersonAnswered { task: *task }),
        Outcome::Moved { task } => wire::Outcome::Moved(wire::OutcomeMoved { task: *task }),
        Outcome::ProposalDecided { proposer, proposal, by, at, choice, repeated } => {
            wire::Outcome::ProposalDecided(wire::OutcomeProposalDecided {
                proposer: mapped::proposer_to_record(proposer),
                proposal: *proposal,
                by: *by,
                at: at.as_nanos(),
                choice: mapped::proposal_choice_to_record(choice),
                repeated: *repeated,
            })
        }
        Outcome::Said { task, message } => wire::Outcome::Said(wire::OutcomeSaid { task: *task, message: *message }),
        Outcome::QuestionAnswered { task, question, message } => {
            wire::Outcome::QuestionAnswered(wire::OutcomeQuestionAnswered {
                task: *task,
                question: *question,
                message: *message,
            })
        }
        Outcome::Amended { task, released } => {
            wire::Outcome::Amended(wire::OutcomeAmended { task: *task, released: *released })
        }
        Outcome::RolesSet { project } => wire::Outcome::RolesSet(wire::OutcomeRolesSet { project: *project }),
        Outcome::PolicyChanged { project } => {
            wire::Outcome::PolicyChanged(wire::OutcomePolicyChanged { project: *project })
        }
        Outcome::PoolSet { project, person } => {
            wire::Outcome::PoolSet(wire::OutcomePoolSet { project: *project, person: *person })
        }
        Outcome::EscalationDecided { task, revision, by, at, choice } => {
            wire::Outcome::EscalationDecided(wire::OutcomeEscalationDecided {
                task: *task,
                revision: *revision,
                by: *by,
                at: at.as_nanos(),
                choice: mapped::escalation_choice_to_record(choice),
            })
        }
        Outcome::Withdrawn { proposal } => wire::Outcome::Withdrawn(wire::OutcomeWithdrawn { proposal: *proposal }),
        Outcome::AccountSignInStarted { source, address } => {
            wire::Outcome::AccountSignInStarted(wire::OutcomeAccountSignInStarted {
                source: *source,
                address: address.clone(),
            })
        }
        Outcome::AccountSignedOut { confirmed, failed_hosts } => {
            wire::Outcome::AccountSignedOut(wire::OutcomeAccountSignedOut {
                confirmed: *confirmed,
                failed_hosts: encode_hosts(failed_hosts, wire::paths::OUTCOME_ACCOUNT_SIGNED_OUT_FAILED_HOSTS)?,
            })
        }
        Outcome::AccountKeyKept { source } => {
            wire::Outcome::AccountKeyKept(wire::OutcomeAccountKeyKept { source: *source })
        }
        Outcome::AccountRemoved { confirmed, failed_hosts } => {
            wire::Outcome::AccountRemoved(wire::OutcomeAccountRemoved {
                confirmed: *confirmed,
                failed_hosts: encode_hosts(failed_hosts, wire::paths::OUTCOME_ACCOUNT_REMOVED_FAILED_HOSTS)?,
            })
        }
        Outcome::AccountProgramDeclared { source, name } => {
            wire::Outcome::AccountProgramDeclared(wire::OutcomeAccountProgramDeclared {
                source: *source,
                name: name.clone(),
            })
        }
        Outcome::AccountMovingOut { account, number, source } => {
            wire::Outcome::AccountMovingOut(wire::OutcomeAccountMovingOut {
                account: *account,
                number: *number,
                source: *source,
            })
        }
        Outcome::AccountMovedIn { account, renewed } => {
            wire::Outcome::AccountMovedIn(wire::OutcomeAccountMovedIn { account: *account, renewed: *renewed })
        }
        Outcome::SettingsChanged { revision } => {
            wire::Outcome::SettingsChanged(wire::OutcomeSettingsChanged { revision: *revision })
        }
        Outcome::AccountFinishing { source } => {
            wire::Outcome::AccountFinishing(wire::OutcomeAccountFinishing { source: *source })
        }
        Outcome::BudgetsSet { budgets } => {
            wire::Outcome::BudgetsSet(wire::OutcomeBudgetsSet { budgets: mapped::budgets_to_record(budgets) })
        }
        Outcome::MovedToNewest { newest, moved, stayed } => {
            wire::Outcome::MovedToNewest(wire::OutcomeMovedToNewest { newest: *newest, moved: *moved, stayed: *stayed })
        }
        Outcome::Lifted { hold, released } => {
            wire::Outcome::Lifted(wire::OutcomeLifted { hold: *hold, released: *released })
        }
        Outcome::ProjectRemoved { project } => {
            wire::Outcome::ProjectRemoved(wire::OutcomeProjectRemoved { project: *project })
        }
        Outcome::Restored { proposal, to, left_out } => wire::Outcome::Restored(wire::OutcomeRestored {
            proposal: *proposal,
            to: *to,
            left_out: encode_settings(left_out)?,
        }),
        Outcome::VisibilitySet { project, public } => {
            wire::Outcome::VisibilitySet(wire::OutcomeVisibilitySet { project: *project, public: *public })
        }
        Outcome::AccountReading { count } => {
            wire::Outcome::AccountReading(wire::OutcomeAccountReading { count: *count })
        }
        Outcome::Left { task } => wire::Outcome::Left(wire::OutcomeStopped { task: *task }),
        Outcome::AccountLoginAsked { number } => {
            wire::Outcome::AccountLoginAsked(wire::OutcomeAccountLoginAsked { number: *number })
        }
        Outcome::Concluded { task } => wire::Outcome::Concluded(wire::OutcomeConcluded { task: *task }),
        Outcome::WorkerPauseAsked { worker } => {
            wire::Outcome::WorkerPauseAsked(wire::OutcomeWorkerPauseAsked { worker: *worker })
        }
        Outcome::ServiceReissued { party } => wire::Outcome::ServiceReissued(wire::ServiceParty { party: *party }),
    })
}

#[expect(clippy::too_many_lines, reason = "the two stored refusal tags require an exhaustive outcome translation")]
pub(super) fn decode(outcome: wire::Outcome) -> Outcome {
    match outcome {
        wire::Outcome::Refused(wire::OutcomeRefused { value }) => Outcome::refused(mapped::refusal_to_domain(value)),
        wire::Outcome::CompoundRefused(wire::OutcomeCompoundRefused { at, why }) => {
            Outcome::refused_at(Some(at), mapped::refusal_to_domain(why))
        }
        wire::Outcome::Again(wire::OutcomeAgain { value }) => Outcome::Again(super::again_to_domain(value)),
        wire::Outcome::SignedOut => Outcome::SignedOut,
        wire::Outcome::AccountChanged => Outcome::AccountChanged,
        wire::Outcome::Renamed(wire::OutcomeRenamed { project }) => Outcome::Renamed { project },
        wire::Outcome::ProjectMade(wire::OutcomeProjectMade { project }) => Outcome::ProjectMade { project },
        wire::Outcome::Compound(wire::OutcomeCompound { project, operations, first_message }) => {
            Outcome::Compound { project, operations, first_message }
        }
        wire::Outcome::Created(wire::OutcomeCreated { first, last, given }) => Outcome::Created {
            first,
            last,
            given: match given {
                Some(given) => Some(mapped::given_to_domain(given)),
                None => None,
            },
        },
        wire::Outcome::MarkedSeen(wire::OutcomeMarkedSeen { seen }) => {
            Outcome::MarkedSeen { seen: mapped::seen_to_domain(seen) }
        }
        wire::Outcome::Applied(wire::OutcomeApplied { connector, token }) => {
            Outcome::Applied { connector, token: Token::new(token) }
        }
        wire::Outcome::NoteEdited(wire::OutcomeNoteEdited { name }) => Outcome::NoteEdited { name },
        wire::Outcome::ServiceMade(wire::OutcomeServiceMade { person }) => Outcome::ServiceMade { person },
        wire::Outcome::Adopted(wire::OutcomeAdopted { project }) => Outcome::Adopted { project },
        wire::Outcome::Proposed(wire::OutcomeProposed { proposal, to }) => Outcome::Proposed { proposal, to },
        wire::Outcome::Stopped(wire::OutcomeStopped { task }) => Outcome::Stopped { task },
        wire::Outcome::Cancelled(wire::OutcomeCancelled { task }) => Outcome::Cancelled { task },
        wire::Outcome::Released(wire::OutcomeReleased { task }) => Outcome::Released { task },
        wire::Outcome::PersonTaken(wire::OutcomePersonTaken { task }) => Outcome::PersonTaken { task },
        wire::Outcome::PersonHandedBack(wire::OutcomePersonHandedBack { task }) => Outcome::PersonHandedBack { task },
        wire::Outcome::PersonAnswered(wire::OutcomePersonAnswered { task }) => Outcome::PersonAnswered { task },
        wire::Outcome::Moved(wire::OutcomeMoved { task }) => Outcome::Moved { task },
        wire::Outcome::ProposalDecided(wire::OutcomeProposalDecided {
            proposer,
            proposal,
            by,
            at,
            choice,
            repeated,
        }) => Outcome::ProposalDecided {
            proposer: mapped::proposer_to_domain(proposer),
            proposal,
            by,
            at: Wall::from_nanos(at),
            choice: mapped::proposal_choice_to_domain(choice),
            repeated,
        },
        wire::Outcome::Said(wire::OutcomeSaid { task, message }) => Outcome::Said { task, message },
        wire::Outcome::QuestionAnswered(wire::OutcomeQuestionAnswered { task, question, message }) => {
            Outcome::QuestionAnswered { task, question, message }
        }
        wire::Outcome::Amended(wire::OutcomeAmended { task, released }) => Outcome::Amended { task, released },
        wire::Outcome::RolesSet(wire::OutcomeRolesSet { project }) => Outcome::RolesSet { project },
        wire::Outcome::PolicyChanged(wire::OutcomePolicyChanged { project }) => Outcome::PolicyChanged { project },
        wire::Outcome::PoolSet(wire::OutcomePoolSet { project, person }) => Outcome::PoolSet { project, person },
        wire::Outcome::EscalationDecided(wire::OutcomeEscalationDecided { task, revision, by, at, choice }) => {
            Outcome::EscalationDecided {
                task,
                revision,
                by,
                at: Wall::from_nanos(at),
                choice: mapped::escalation_choice_to_domain(choice),
            }
        }
        wire::Outcome::Withdrawn(wire::OutcomeWithdrawn { proposal }) => Outcome::Withdrawn { proposal },
        wire::Outcome::AccountSignInStarted(wire::OutcomeAccountSignInStarted { source, address }) => {
            Outcome::AccountSignInStarted { source, address }
        }
        wire::Outcome::AccountSignedOut(wire::OutcomeAccountSignedOut { confirmed, failed_hosts }) => {
            Outcome::AccountSignedOut { confirmed, failed_hosts: decode_hosts(failed_hosts) }
        }
        wire::Outcome::AccountKeyKept(wire::OutcomeAccountKeyKept { source }) => Outcome::AccountKeyKept { source },
        wire::Outcome::AccountRemoved(wire::OutcomeAccountRemoved { confirmed, failed_hosts }) => {
            Outcome::AccountRemoved { confirmed, failed_hosts: decode_hosts(failed_hosts) }
        }
        wire::Outcome::AccountProgramDeclared(wire::OutcomeAccountProgramDeclared { source, name }) => {
            Outcome::AccountProgramDeclared { source, name }
        }
        wire::Outcome::AccountMovingOut(wire::OutcomeAccountMovingOut { account, number, source }) => {
            Outcome::AccountMovingOut { account, number, source }
        }
        wire::Outcome::AccountMovedIn(wire::OutcomeAccountMovedIn { account, renewed }) => {
            Outcome::AccountMovedIn { account, renewed }
        }
        wire::Outcome::SettingsChanged(wire::OutcomeSettingsChanged { revision }) => {
            Outcome::SettingsChanged { revision }
        }
        wire::Outcome::AccountFinishing(wire::OutcomeAccountFinishing { source }) => {
            Outcome::AccountFinishing { source }
        }
        wire::Outcome::BudgetsSet(wire::OutcomeBudgetsSet { budgets }) => {
            Outcome::BudgetsSet { budgets: mapped::budgets_to_domain(budgets) }
        }
        wire::Outcome::MovedToNewest(wire::OutcomeMovedToNewest { newest, moved, stayed }) => {
            Outcome::MovedToNewest { newest, moved, stayed }
        }
        wire::Outcome::Lifted(wire::OutcomeLifted { hold, released }) => Outcome::Lifted { hold, released },
        wire::Outcome::ProjectRemoved(wire::OutcomeProjectRemoved { project }) => Outcome::ProjectRemoved { project },
        wire::Outcome::Restored(wire::OutcomeRestored { proposal, to, left_out }) => {
            Outcome::Restored { proposal, to, left_out: decode_settings(left_out) }
        }
        wire::Outcome::VisibilitySet(wire::OutcomeVisibilitySet { project, public }) => {
            Outcome::VisibilitySet { project, public }
        }
        wire::Outcome::AccountReading(wire::OutcomeAccountReading { count }) => Outcome::AccountReading { count },
        wire::Outcome::Left(wire::OutcomeStopped { task }) => Outcome::Left { task },
        wire::Outcome::AccountLoginAsked(wire::OutcomeAccountLoginAsked { number }) => {
            Outcome::AccountLoginAsked { number }
        }
        wire::Outcome::Concluded(wire::OutcomeConcluded { task }) => Outcome::Concluded { task },
        wire::Outcome::WorkerPauseAsked(wire::OutcomeWorkerPauseAsked { worker }) => {
            Outcome::WorkerPauseAsked { worker }
        }
        wire::Outcome::ServiceReissued(wire::ServiceParty { party }) => Outcome::ServiceReissued { party },
    }
}

fn encode_hosts(
    hosts: &[AccountHostFailure],
    path: wire::Path,
) -> Result<List<wire::AccountHostFailure>, wire::Problem> {
    let Ok(count) = u32::try_from(hosts.len()) else {
        return Err(path.problem(skein_codec::Reason::Bound));
    };
    let mut rows = List::with_capacity(count);
    for host in hosts {
        rows.push(mapped::account_host_failure_to_record(host)).expect("one row per host");
    }
    Ok(rows)
}

fn decode_hosts(hosts: List<wire::AccountHostFailure>) -> Box<[AccountHostFailure]> {
    let mut rows = List::with_capacity(hosts.len());
    for host in hosts.into_boxed() {
        rows.push(mapped::account_host_failure_to_domain(host)).expect("one row per host");
    }
    rows.into_boxed()
}

fn encode_settings(settings: &[Setting]) -> Result<List<wire::Setting>, wire::Problem> {
    let Ok(count) = u32::try_from(settings.len()) else {
        return Err(wire::paths::OUTCOME_RESTORED_LEFT_OUT.problem(skein_codec::Reason::Bound));
    };
    let mut rows = List::with_capacity(count);
    for setting in settings {
        rows.push(mapped::setting_to_record(setting)).expect("one row per setting");
    }
    Ok(rows)
}

fn decode_settings(settings: List<wire::Setting>) -> Box<[Setting]> {
    let mut rows = List::with_capacity(settings.len());
    for setting in settings.into_boxed() {
        rows.push(mapped::setting_to_domain(setting)).expect("one row per setting");
    }
    rows.into_boxed()
}
