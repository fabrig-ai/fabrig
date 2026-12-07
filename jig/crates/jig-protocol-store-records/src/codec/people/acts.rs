//! The deployment's keyed operations in the stored people-v17 act layout.

use super::{adoption_to_domain, adoption_to_record, batch, compound, domain, policy, wire};
use alloc::boxed::Box;
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use skein_codec::convert::{text_to_domain, text_to_record};

pub(super) fn encode(act: &domain::DeploymentIntent, limits: &wire::Limits) -> Result<wire::Act, wire::Problem> {
    let bad = wire::paths::STORED_ACTED_ACT.problem(skein_codec::Reason::Malformed);
    let scope = act.scope;
    Ok(match &act.op {
        Op::MakeProject { maker: Some(maker), name, policy } if scope == ApplicationScope::Deployment => {
            wire::Act::MakeProject(wire::ActMakeProject { maker: *maker, name: text_to_record(name), policy: *policy })
        }
        Op::MakeStanding { owner, member, charter, name } => wire::Act::MakeStanding(Box::new(wire::ActMakeStanding {
            project: project(scope).ok_or(bad)?,
            owner: *owner,
            name: name.clone(),
            member: batch::member_to_record(member, limits)?,
            charter: match charter {
                Some(value) => Some(wire::CharterProject { value: value.clone() }),
                None => None,
            },
        })),
        Op::AmendStanding { task, amendment, charter } => wire::Act::AmendStanding(Box::new(wire::ActAmendStanding {
            project: project(scope).ok_or(bad)?,
            task: *task,
            amendment: policy::encode_amendment(amendment, limits)?,
            charter: match charter {
                Some(value) => Some(wire::CharterProject { value: value.clone() }),
                None => None,
            },
        })),
        Op::Close { task, grace, reason } => wire::Act::Close(wire::ActClose {
            project: project(scope).ok_or(bad)?,
            task: *task,
            grace: compound::encode_grace(*grace),
            reason: reason.clone(),
        }),
        Op::Adopt { adoption } => wire::Act::Adopt(wire::ActAdopt {
            project: project(scope).ok_or(bad)?,
            adoption: adoption_to_record(adoption, limits)?,
        }),
        Op::RemoveProject { grace } => wire::Act::RemoveProject(wire::ActRemoveProject {
            project: project(scope).ok_or(bad)?,
            grace: compound::encode_grace(*grace),
        }),
        Op::AddKey { provider, join, digest } if scope == ApplicationScope::Deployment => {
            wire::Act::AddKey(wire::ActAddKey { provider: *provider, join: *join, digest: *digest })
        }
        Op::RemoveAccount { account } if scope == ApplicationScope::Deployment => {
            wire::Act::RemoveAccount(wire::ActRemoveAccount { account: *account })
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
        | Op::Application { .. }
        | Op::MakeProject { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. } => return Err(bad),
    })
}

fn project(scope: ApplicationScope) -> Option<u32> {
    match scope {
        ApplicationScope::Project(project) => Some(project),
        ApplicationScope::Deployment | ApplicationScope::Own => None,
    }
}

pub(super) fn decode(act: wire::Act, limits: &wire::Limits) -> Result<domain::DeploymentIntent, wire::Problem> {
    use ApplicationScope::{Deployment, Project};
    let (scope, op) = match act {
        wire::Act::MakeProject(wire::ActMakeProject { maker, name, policy }) => {
            let name = match text_to_domain(name) {
                Ok(name) => name,
                Err(reason) => return Err(wire::paths::ACT_MAKE_PROJECT_NAME.problem(reason)),
            };
            (Deployment, Op::MakeProject { maker: Some(maker), name, policy })
        }
        wire::Act::MakeStanding(value) => {
            let wire::ActMakeStanding { project, owner, member, charter, name } = *value;
            (
                Project(project),
                Op::MakeStanding {
                    owner,
                    name,
                    member: Box::new(batch::member_to_domain(member, limits)?),
                    charter: match charter {
                        Some(name) => Some(name.value),
                        None => None,
                    },
                },
            )
        }
        wire::Act::AmendStanding(value) => {
            let wire::ActAmendStanding { project, task, amendment, charter } = *value;
            (
                Project(project),
                Op::AmendStanding {
                    task,
                    amendment: Box::new(policy::decode_amendment(amendment, limits)?),
                    charter: match charter {
                        Some(name) => Some(name.value),
                        None => None,
                    },
                },
            )
        }
        wire::Act::Close(wire::ActClose { project, task, grace, reason }) => {
            (Project(project), Op::Close { task, grace: compound::decode_grace(grace), reason })
        }
        wire::Act::Adopt(wire::ActAdopt { project, adoption }) => {
            (Project(project), Op::Adopt { adoption: adoption_to_domain(adoption, limits)? })
        }
        wire::Act::RemoveProject(wire::ActRemoveProject { project, grace }) => {
            (Project(project), Op::RemoveProject { grace: compound::decode_grace(grace) })
        }
        wire::Act::AddKey(wire::ActAddKey { provider, join, digest }) => {
            (Deployment, Op::AddKey { provider, join, digest })
        }
        wire::Act::RemoveAccount(wire::ActRemoveAccount { account }) => (Deployment, Op::RemoveAccount { account }),
    };
    Ok(domain::DeploymentIntent { scope, op })
}
