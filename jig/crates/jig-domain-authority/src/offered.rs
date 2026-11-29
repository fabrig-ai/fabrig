//! The actor's operation table (jig/docs/design/domain/operations.md, 3).

use jig_domain_contract::ops::{Actor, Amending, Batch, NotePlace, Op, Proposed, party};

/// Whether this actor's kind may make this operation, before any state is read.
#[must_use]
pub fn offered(by: &Actor, op: &Op) -> bool {
    match by {
        Actor::Run { .. } => run(op),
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

fn run(op: &Op) -> bool {
    match op {
        Op::Create { batch } => match batch {
            Batch::Tasks(_) => true,
            Batch::People(_) => false,
        },
        Op::Amend { change, .. } => match change {
            Amending::Tasks { .. } => true,
            Amending::People { .. } => false,
        },
        Op::Propose { proposed, .. } => match proposed {
            Proposed::Batch(Batch::Tasks(_))
            | Proposed::Goal { .. }
            | Proposed::Settings { .. }
            | Proposed::Task(_) => true,
            Proposed::Batch(Batch::People(_)) | Proposed::Amend { .. } => false,
        },
        Op::DecideProposal { proposer, running, .. } => match proposer {
            party::Proposer::Task(_) => running.is_none(),
            party::Proposer::Party(_) => false,
        },
        Op::EditNote { place, change, .. } => match (place.as_ref(), change.as_ref()) {
            (NotePlace::Notes(_), party::NoteChange::Delete { .. }) => true,
            (NotePlace::Notes(_), party::NoteChange::Correct { .. })
            | (NotePlace::People(_), party::NoteChange::Delete { .. } | party::NoteChange::Correct { .. }) => false,
        },
        Op::Message { .. }
        | Op::Introduce { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::MarkRead { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Withdraw { .. }
        | Op::DecideEscalation { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. } => true,
        Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::Lift { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::Close { .. }
        | Op::Application { .. } => false,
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
    fn goal() -> jig_domain_contract::procedures::Delegate {
        use jig_domain_contract::{ops as t, procedures};
        let spec = t::Spec {
            job: None,
            words: b"check".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
            asks: false,
        };
        let authority = t::Authority {
            tools: t::Tools(0),
            models: t::Models::All,
            grants: Box::new([]),
            delegation: t::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: t::Budget { spend: 1, deadline: None },
            notes: t::Scopes(0),
            note_resources: Box::new([]),
        };
        procedures::Delegate {
            charter: None,
            recipe: None,
            recipes: None,
            executor: t::Executor::Agent { charter: 1 },
            charter_scope: t::CharterScope::Project,
            spec,
            contract: t::Contract::Report { words: 1 },
            authority,
            deadline: t::Deadline::Named,
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: None,
            tracked: Some(1),
            label: 0,
            flags: t::Flags::PLAIN,
            budget: procedures::Budget::Named,
        }
    }

    #[test]
    fn the_run_row_offers_only_run_operations_and_forms() {
        use jig_domain_contract::ops::{self as t, notes};
        use skein_lib::{List, ReplyTo, Token, Wall};
        let by = Actor::Run {
            call: t::CallKey { task: 1, attempt: 1, completion: 1, position: 0 },
            reply: ReplyTo::new(Token::new(1)),
        };
        let entry = notes::New {
            name: 1,
            scope: notes::Scope::Party { party: 1 },
            description: Box::new([]),
            body: Box::new([]),
            references: List::with_capacity(0),
            author: notes::Author::Task { task: 1, attempt: 1 },
        };
        let amendment = t::Amendment {
            tracked: None,
            addressed: None,
            instructions: None,
            release: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: Box::new([]),
        };
        let propose = |proposed| Op::Propose { proposed, reason: Box::new([]), as_holder: false };
        for (op, answer) in [
            (Op::Create { batch: Batch::Tasks(Box::new([])) }, true),
            (Op::Message { task: 2, kind: t::MessageKind::Words, words: Box::new([]) }, true),
            (Op::Introduce { left: 2, right: 3 }, true),
            (
                Op::Amend {
                    task: 2,
                    revision: 1,
                    change: Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
                },
                true,
            ),
            (Op::Cancel { task: 2, reason: Box::new([]), grace: None }, true),
            (Op::Release { task: 2, revision: 1, again: None }, true),
            (Op::Measure { task: 2, revision: 1 }, true),
            (Op::MarkRead { messages: Box::new([2]) }, true),
            (Op::Subscribe { kind: t::SubscriptionKind::Timer { at: Wall::from_nanos(1), period: None } }, true),
            (Op::Unsubscribe { subscription: 2 }, true),
            (propose(Proposed::Task(t::ProposalAction::ReleasePlaced { task: 2, hold: 1, revision: 1 })), true),
            (propose(Proposed::Batch(Batch::Tasks(Box::new([])))), true),
            (propose(Proposed::Goal { goal: Box::new(goal()), priority: 1 }), true),
            (propose(Proposed::Settings { against: 1, digest: [0; 32] }), true),
            (Op::Withdraw { proposal: 2 }, true),
            (
                Op::DecideProposal {
                    proposer: party::Proposer::Task(2),
                    proposal: 1,
                    decision: party::ProposalDecision::Accept,
                    running: None,
                },
                true,
            ),
            (Op::DecideEscalation { task: 2, revision: 1, decision: party::EscalationDecision::Release }, true),
            (Op::Note { entry: entry.clone(), recalled: Some(1), records: Box::new([]) }, true),
            (
                Op::NoteLines {
                    entry: entry.clone(),
                    recalled: 1,
                    range: notes::LineRange { first: 1, remove: 0, join: false },
                    records: Box::new([]),
                },
                true,
            ),
            (
                Op::EditNote {
                    name: entry.name,
                    place: Box::new(NotePlace::Notes(entry.scope)),
                    change: Box::new(party::NoteChange::Delete { recalled: 1 }),
                },
                true,
            ),
            (Op::Seen { seen: Seen::Results { through: 1 } }, false),
            (Op::TakePerson { task: 2 }, false),
            (Op::ChangeSettings { against: 1, digest: [0; 32], projects: Box::new([]) }, false),
            (Op::MakeProject { name: "Project".into(), maker: None, policy: 1 }, false),
            (Op::Create { batch: Batch::People(Box::new([])) }, false),
        ] {
            assert_eq!(offered(&by, &op), answer, "{op:?}");
        }
    }
}
