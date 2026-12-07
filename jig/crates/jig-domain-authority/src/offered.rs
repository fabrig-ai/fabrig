//! The actor's operation table (jig/docs/design/domain/operations.md, 3).

use jig_domain_contract::ops::{Actor, Amending, Batch, MessageKind, NotePlace, Op, Proposed, party};

/// Whether this actor's kind may make this operation, before any state is read.
#[must_use]
pub fn offered(by: &Actor, op: &Op) -> bool {
    match by {
        Actor::Party { .. } => party(op),
        Actor::Run { .. } => run(op),
        Actor::Procedure { .. } => procedure(op),
        Actor::Deployment { .. } => match op {
            Op::Close { .. }
            | Op::MakeStanding { .. }
            | Op::AmendStanding { .. }
            | Op::AddKey { .. }
            | Op::RemoveAccount { .. }
            | Op::Adopt { .. }
            | Op::MakeProject { .. }
            | Op::RemoveProject { .. } => true,
            Op::Create { .. }
            | Op::Delegate { .. }
            | Op::Conclude { .. }
            | Op::Message { .. }
            | Op::AskAbove { .. }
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
            | Op::Application { .. } => false,
        },
    }
}

fn procedure(op: &Op) -> bool {
    match op {
        Op::Create { batch } => match batch {
            Batch::Tasks(_) => true,
            Batch::People(_) => false,
        },
        Op::Amend { change, .. } => match change {
            Amending::Tasks { keep_parameters, .. } => !keep_parameters,
            Amending::People { .. } => false,
        },
        Op::Cancel { .. } | Op::Message { .. } | Op::AskAbove { .. } => true,
        Op::Propose { proposed, as_holder, .. } => {
            !as_holder
                && match proposed {
                    Proposed::Task(_) => true,
                    Proposed::Batch(_) | Proposed::Goal { .. } | Proposed::Settings { .. } | Proposed::Amend { .. } => {
                        false
                    }
                }
        }
        Op::Close { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::Adopt { .. }
        | Op::MakeProject { .. }
        | Op::RemoveProject { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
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
        | Op::Application { .. } => false,
    }
}

fn party(op: &Op) -> bool {
    match op {
        Op::Create { batch } => match batch {
            Batch::People(_) => true,
            Batch::Tasks(_) => false,
        },
        Op::Amend { change, .. } => match change {
            Amending::People { .. } => true,
            Amending::Tasks { .. } => false,
        },
        Op::EditNote { place, .. } => match place.as_ref() {
            NotePlace::People(_) => true,
            NotePlace::Notes(_) => false,
        },
        Op::Propose { proposed, as_holder, .. } => {
            !as_holder
                && match proposed {
                    Proposed::Batch(Batch::People(_)) | Proposed::Settings { .. } | Proposed::Amend { .. } => true,
                    Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_) => false,
                }
        }
        Op::MakeProject { maker, .. } => maker.is_none(),
        Op::Message { kind, .. } => {
            if let MessageKind::Words | MessageKind::Answer { .. } = kind {
                return true;
            }
            false
        }
        Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Cancel { .. }
        | Op::Release { .. }
        | Op::Measure { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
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
        | Op::Application { .. } => true,
        Op::AskAbove { .. }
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
        | Op::Close { .. } => false,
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
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Withdraw { .. }
        | Op::DecideEscalation { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. } => true,
        Op::AskAbove { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Stop { .. }
        | Op::Move { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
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
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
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

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the party row covers every party operation family and excludes other forms"
    )]
    fn a_party_is_offered_only_the_peoples_operation_forms() {
        use jig_domain_contract::ops::{Role, notes, party as p};
        use skein_lib::{List, ReplyTo, Token};

        let by = Actor::Party { sign_in: 8, key: [2; 16], reply: ReplyTo::new(Token::new(3)) };
        let amendment = p::Amendment {
            cadence: None,
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: Box::new([]),
        };
        let adoption = Adoption {
            resource: ResourceName { connector: 1, path: Box::new([Box::from(&b"item"[..])]) },
            role: ResourceRole::Owned,
            options: Box::new([]),
        };
        let entry = notes::New {
            name: 1,
            scope: notes::Scope::Deployment,
            description: Box::new([]),
            body: Box::new([]),
            references: List::with_capacity(0),
            author: notes::Author::Task { task: 2, attempt: 3 },
        };
        for (op, expected) in [
            (Op::Create { batch: Batch::People(Box::new([])) }, true),
            (Op::Delegate { task: 1, batch: Box::new([]) }, true),
            (Op::Conclude { task: 1 }, true),
            (Op::Message { task: 1, kind: MessageKind::Words, words: Box::new([]) }, true),
            (Op::Message { task: 1, kind: MessageKind::Answer { question: 3 }, words: Box::new([]) }, true),
            (Op::Talk { task: 1, words: Box::new([]) }, true),
            (Op::Leave { task: 1 }, true),
            (
                Op::Amend {
                    task: 1,
                    revision: 1,
                    change: Amending::People { amendment: Box::new(amendment.clone()), release: None },
                },
                true,
            ),
            (Op::Cancel { task: 1, reason: Box::new([]), grace: None }, true),
            (Op::Release { task: 1, revision: 1, again: None }, true),
            (Op::Measure { task: 1, revision: 1 }, true),
            (Op::Stop { task: 1, reason: Box::new([]) }, true),
            (Op::Move { task: 1, reason: Box::new([]) }, true),
            (Op::MoveToNewest { revision: 1 }, true),
            (Op::Lift { hold: 1, revision: 1, with_tasks: true }, true),
            (Op::Seen { seen: Seen::Results { through: 1 } }, true),
            (Op::PauseWorker { worker: 1, mode: jig_domain_link::PauseMode::Pause }, true),
            (
                Op::Propose {
                    proposed: Proposed::Batch(Batch::People(Box::new([]))),
                    reason: Box::new([]),
                    as_holder: false,
                },
                true,
            ),
            (
                Op::Propose {
                    proposed: Proposed::Amend { task: 1, revision: 1, amendment: Box::new(amendment) },
                    reason: Box::new([]),
                    as_holder: false,
                },
                true,
            ),
            (
                Op::Propose {
                    proposed: Proposed::Settings { against: 1, digest: [0; 32] },
                    reason: Box::new([]),
                    as_holder: false,
                },
                true,
            ),
            (Op::Withdraw { proposal: 1 }, true),
            (
                Op::DecideProposal {
                    proposer: p::Proposer::Party(8),
                    proposal: 1,
                    decision: p::ProposalDecision::Pass,
                    running: None,
                },
                true,
            ),
            (Op::DecideEscalation { task: 1, revision: 1, decision: p::EscalationDecision::Release }, true),
        ] {
            assert_eq!(offered(&by, &op), expected, "{op:?}");
        }
        for (op, expected) in [
            (Op::TakePerson { task: 1 }, true),
            (Op::HandBackPerson { task: 1 }, true),
            (Op::AnswerPerson { task: 1, revision: 1, result: p::PersonResult::Report { words: Box::new([]) } }, true),
            (
                Op::EditNote {
                    name: 1,
                    place: Box::new(NotePlace::People(p::NoteScope::Project)),
                    change: Box::new(p::NoteChange::Delete { recalled: 1 }),
                },
                true,
            ),
            (Op::ChangeSettings { against: 1, digest: [0; 32], projects: Box::new([]) }, true),
            (Op::Restore { revision: 1, reason: Box::new([]) }, true),
            (Op::MakeProject { name: "Project".into(), policy: 1, maker: None }, true),
            (Op::Rename { name: "Project".into() }, true),
            (Op::RemoveProject { grace: None }, true),
            (Op::SetVisibility { public: true }, true),
            (Op::SetRoles { holdings: Box::new([]) }, true),
            (Op::SetPool { person: 8, budget: 2 }, true),
            (Op::ChangePolicy { change: p::PolicyChange::ProjectSpend { period_spend: 1 } }, true),
            (Op::Adopt { adoption }, true),
            (Op::MakeService { name: Box::new([]), role: Role::Member }, true),
            (Op::ReissueService { party: 2 }, true),
            (Op::AccountSignIn { holder: p::AccountHolder::Own, provider: 1 }, true),
            (Op::AccountSignOut { holder: p::AccountHolder::Own, source: 1 }, true),
            (
                Op::AccountChange {
                    holder: p::AccountHolder::Own,
                    change: p::AccountChange::ReadLists { provider: 1 },
                },
                true,
            ),
            (Op::Application { connector: 1, digest: [0; 32] }, true),
            (Op::Introduce { left: 1, right: 2 }, false),
            (Op::MarkRead { messages: Box::new([1]) }, false),
            (Op::Note { entry, recalled: None, headline: None, records: Box::new([]) }, false),
            (Op::Close { task: 1, grace: None, reason: Box::new([]) }, false),
            (Op::Create { batch: Batch::Tasks(Box::new([])) }, false),
            (Op::Message { task: 1, kind: MessageKind::Question, words: Box::new([]) }, false),
            (
                Op::EditNote {
                    name: 1,
                    place: Box::new(NotePlace::Notes(notes::Scope::Deployment)),
                    change: Box::new(p::NoteChange::Delete { recalled: 1 }),
                },
                false,
            ),
            (
                Op::Propose {
                    proposed: Proposed::Batch(Batch::Tasks(Box::new([]))),
                    reason: Box::new([]),
                    as_holder: false,
                },
                false,
            ),
        ] {
            assert_eq!(offered(&by, &op), expected, "{op:?}");
        }
    }

    pub(super) fn goal() -> jig_domain_contract::procedures::Delegate {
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
            wake_mark: false,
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
            wake_mark: None,
            cadence: None,
            name: None,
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
            (Op::Message { task: 2, kind: MessageKind::Words, words: Box::new([]) }, true),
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
            (Op::Note { entry: entry.clone(), recalled: Some(1), headline: None, records: Box::new([]) }, true),
            (
                Op::NoteLines {
                    entry: entry.clone(),
                    recalled: 1,
                    range: notes::LineRange { first: 1, remove: 0, join: false },
                    headline: None,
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

#[cfg(test)]
mod procedure_tests {
    use super::*;
    use jig_domain_contract::{
        lifecycle::{Adoption, ResourceName, ResourceRole},
        ops::{Amendment, ProposalAction, Role, SubscriptionKind, notes},
    };
    use skein_lib::{List, Wall};

    #[test]
    #[expect(clippy::too_many_lines, reason = "one table covers every operation family and the distinguished forms")]
    fn the_procedure_row_offers_only_the_five_step_forms() {
        let by = Actor::Procedure { task: 1, step: 2 };
        let change = Amendment {
            wake_mark: None,
            cadence: None,
            name: None,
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
        let people_change = party::Amendment {
            cadence: None,
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: Box::new([]),
        };
        let adoption = Adoption {
            resource: ResourceName { connector: 1, path: Box::new([Box::from(&b"item"[..])]) },
            role: ResourceRole::Owned,
            options: Box::new([]),
        };
        let entry = notes::New {
            name: 1,
            scope: notes::Scope::Deployment,
            description: Box::new([]),
            body: Box::new([]),
            references: List::with_capacity(0),
            author: notes::Author::Task { task: 1, attempt: 1 },
        };
        let propose = |proposed, as_holder| Op::Propose { proposed, reason: Box::new([]), as_holder };
        let batch_proposal = Proposed::Task(ProposalAction::Batch(Box::new([])));
        let check = |rows: &[(Op, bool)]| {
            for (op, expected) in rows {
                assert_eq!(offered(&by, op), *expected, "{op:?}");
            }
        };
        check(&[
            (Op::Create { batch: Batch::Tasks(Box::new([])) }, true),
            (Op::Create { batch: Batch::People(Box::new([])) }, false),
            (Op::Delegate { task: 1, batch: Box::new([]) }, false),
            (Op::Conclude { task: 1 }, false),
            (Op::Message { task: 1, kind: MessageKind::Words, words: Box::new([]) }, true),
            (Op::Message { task: 1, kind: MessageKind::Question, words: Box::new([]) }, true),
            (Op::Message { task: 1, kind: MessageKind::Answer { question: 3 }, words: Box::new([]) }, true),
            (Op::Talk { task: 1, words: Box::new([]) }, false),
            (Op::Leave { task: 1 }, false),
            (Op::Introduce { left: 1, right: 2 }, false),
            (
                Op::Amend {
                    task: 1,
                    revision: 1,
                    change: Amending::Tasks { amendment: Box::new(change.clone()), keep_parameters: false },
                },
                true,
            ),
            (
                Op::Amend {
                    task: 1,
                    revision: 1,
                    change: Amending::Tasks { amendment: Box::new(change), keep_parameters: true },
                },
                false,
            ),
            (
                Op::Amend {
                    task: 1,
                    revision: 1,
                    change: Amending::People { amendment: Box::new(people_change.clone()), release: None },
                },
                false,
            ),
            (Op::Cancel { task: 1, reason: Box::new([]), grace: None }, true),
            (Op::Release { task: 1, revision: 1, again: None }, false),
            (Op::Measure { task: 1, revision: 1 }, false),
            (Op::Stop { task: 1, reason: Box::new([]) }, false),
            (Op::Move { task: 1, reason: Box::new([]) }, false),
        ]);
        check(&[
            (Op::MoveToNewest { revision: 1 }, false),
            (Op::Lift { hold: 1, revision: 1, with_tasks: true }, false),
            (Op::MarkRead { messages: Box::new([1]) }, false),
            (Op::Seen { seen: party::Seen::Results { through: 1 } }, false),
            (Op::PauseWorker { worker: 1, mode: jig_domain_link::PauseMode::Pause }, false),
            (propose(batch_proposal.clone(), false), true),
            (propose(batch_proposal, true), false),
            (propose(Proposed::Batch(Batch::People(Box::new([]))), false), false),
            (propose(Proposed::Batch(Batch::Tasks(Box::new([]))), false), false),
            (propose(Proposed::Goal { goal: Box::new(tests::goal()), priority: 1 }, false), false),
            (propose(Proposed::Settings { against: 1, digest: [0; 32] }, false), false),
            (propose(Proposed::Amend { task: 1, revision: 1, amendment: Box::new(people_change) }, false), false),
            (Op::Withdraw { proposal: 1 }, false),
            (
                Op::DecideProposal {
                    proposer: party::Proposer::Task(1),
                    proposal: 1,
                    decision: party::ProposalDecision::Pass,
                    running: None,
                },
                false,
            ),
            (Op::DecideEscalation { task: 1, revision: 1, decision: party::EscalationDecision::Release }, false),
            (Op::TakePerson { task: 1 }, false),
            (Op::HandBackPerson { task: 1 }, false),
            (
                Op::AnswerPerson { task: 1, revision: 1, result: party::PersonResult::Report { words: Box::new([]) } },
                false,
            ),
            (Op::Subscribe { kind: SubscriptionKind::Timer { at: Wall::EPOCH, period: None } }, false),
            (Op::Unsubscribe { subscription: 1 }, false),
        ]);
        check(&[
            (Op::Note { entry: entry.clone(), recalled: None, headline: None, records: Box::new([]) }, false),
            (
                Op::NoteLines {
                    entry,
                    recalled: 1,
                    range: notes::LineRange { first: 1, remove: 0, join: false },
                    headline: None,
                    records: Box::new([]),
                },
                false,
            ),
            (
                Op::EditNote {
                    name: 1,
                    place: Box::new(NotePlace::People(party::NoteScope::Project)),
                    change: Box::new(party::NoteChange::Delete { recalled: 1 }),
                },
                false,
            ),
            (Op::ChangeSettings { against: 1, digest: [0; 32], projects: Box::new([]) }, false),
            (Op::Restore { revision: 1, reason: Box::new([]) }, false),
            (Op::MakeProject { name: "Project".into(), policy: 1, maker: None }, false),
            (Op::Rename { name: "Project".into() }, false),
            (Op::RemoveProject { grace: None }, false),
            (Op::SetVisibility { public: true }, false),
            (Op::SetRoles { holdings: Box::new([]) }, false),
            (Op::SetPool { person: 8, budget: 2 }, false),
            (Op::ChangePolicy { change: party::PolicyChange::ProjectSpend { period_spend: 1 } }, false),
            (Op::Adopt { adoption }, false),
            (Op::MakeService { name: Box::new([]), role: Role::Member }, false),
            (Op::ReissueService { party: 1 }, false),
            (Op::AccountSignIn { holder: party::AccountHolder::Own, provider: 1 }, false),
            (Op::AccountSignOut { holder: party::AccountHolder::Own, source: 1 }, false),
            (
                Op::AccountChange {
                    holder: party::AccountHolder::Own,
                    change: party::AccountChange::ReadLists { provider: 1 },
                },
                false,
            ),
            (Op::AddKey { provider: 1, join: None, digest: [0; 32] }, false),
            (Op::RemoveAccount { account: 1 }, false),
            (Op::Close { task: 1, reason: Box::new([]), grace: None }, false),
            (Op::Application { connector: 1, digest: [0; 32] }, false),
        ]);
    }
}
