//! The actor's operation table (jig/docs/design/domain/operations.md, 3).

use jig_domain_contract::ops::{Actor, Op};

/// Whether this actor's kind may make this operation, before any state is read.
#[must_use]
pub fn offered(by: &Actor, op: &Op) -> bool {
    match by {
        Actor::Deployment { .. } => match op {
            Op::Close { .. }
            | Op::AddKey { .. }
            | Op::RemoveAccount { .. }
            | Op::Adopt { .. }
            | Op::MakeProject { .. }
            | Op::RemoveProject { .. } => true,
            Op::Create { .. }
            | Op::Delegate { .. }
            | Op::Conclude { .. }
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
            | Op::Application { .. } => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::{
        Connector,
        lifecycle::{Adoption, ResourceName, ResourceRole},
        ops::party::Seen,
    };

    #[test]
    fn only_deployment_operations_are_offered_to_the_deployment() {
        let by = Actor::Deployment { connector: Connector(1), key: [1; 16], reply: None };
        for (op, answer) in [
            (Op::Close { task: 1, grace: None, reason: Box::new([]) }, true),
            (Op::AddKey { provider: 1, join: None, digest: [0; 32] }, true),
            (Op::RemoveAccount { account: 1 }, true),
            (
                Op::Adopt {
                    adoption: Adoption {
                        resource: ResourceName { connector: 1, path: Box::new([Box::from(&b"resource"[..])]) },
                        role: ResourceRole::Owned,
                        options: Box::new([]),
                    },
                },
                true,
            ),
            (Op::MakeProject { name: "Project".into(), maker: Some(1), policy: 1 }, true),
            (Op::RemoveProject { grace: None }, true),
            (Op::Cancel { task: 1, reason: Box::new([]), grace: None }, false),
            (Op::Seen { seen: Seen::Results { through: 1 } }, false),
            (Op::Introduce { left: 1, right: 2 }, false),
        ] {
            assert_eq!(offered(&by, &op), answer, "{op:?}");
        }
    }
}
