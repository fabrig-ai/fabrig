//! Compatibility for the party request producers that still send asks (domain/contracts.md, 5).
use crate::{Action, Ask, Operation, PartyIntent};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Act, Actor, Amending, Batch, MessageKind, NotePlace, Op, Proposed};
use skein_lib::List;

impl Ask {
    /// Adapt a producer's ask at the receiving edge. The key and reply belong to the actor.
    #[must_use]
    pub fn into_act(self, by: Actor) -> Act {
        let PartyIntent { scope, ops, compound } = self.into_intent();
        Act { by, scope, ops, compound }
    }

    /// The operation data of a producer's ask, also used by unkeyed application parts.
    #[must_use]
    pub fn into_intent(self) -> PartyIntent {
        use crate::ApplicationScope::{Deployment, Own, Project};
        match self {
            Self::PauseWorker { worker, mode } => PartyIntent::one(Deployment, Op::PauseWorker { worker, mode }),
            Self::Conclude { project, task } => PartyIntent::one(Project(project), Op::Conclude { task }),
            Self::Restore { revision, reason } => PartyIntent::one(Deployment, Op::Restore { revision, reason }),
            Self::RemoveProject { project, grace } => PartyIntent::one(Project(project), Op::RemoveProject { grace }),
            Self::ChangeSettings { against, digest, projects } => {
                PartyIntent::one(Deployment, Op::ChangeSettings { against, digest, projects })
            }
            Self::MoveToNewest { revision } => PartyIntent::one(Deployment, Op::MoveToNewest { revision }),
            Self::Compound { project, operations } => {
                let mut ops = List::with_capacity(operations.len());
                for operation in operations.into_boxed() {
                    ops.push(operation.into_op()).expect("one op per compound part");
                }
                PartyIntent { scope: Project(project), ops, compound: true }
            }
            Self::Create { project, batch } => {
                PartyIntent::one(Project(project), Op::Create { batch: Batch::People(batch) })
            }
            Self::Delegate { project, task, batch } => PartyIntent::one(Project(project), Op::Delegate { task, batch }),
            Self::MarkSeen { seen } => PartyIntent::one(Own, Op::Seen { seen }),
            Self::Application { scope, connector, digest } => {
                PartyIntent::one(scope, Op::Application { connector, digest })
            }
            Self::EditNote { project, name, scope, change } => PartyIntent::one(
                Project(project),
                Op::EditNote { name, place: Box::new(NotePlace::People(*scope)), change },
            ),
            Self::MakeService { project, name, role } => {
                PartyIntent::one(Project(project), Op::MakeService { name, role })
            }
            Self::Adopt { project, adoption } => PartyIntent::one(Project(project), Op::Adopt { adoption }),
            Self::Propose { project: crate::DEPLOYMENT, action: Action::Settings { against, digest }, reason } => {
                PartyIntent::one(
                    Deployment,
                    Op::Propose { proposed: Proposed::Settings { against, digest }, reason, as_holder: false },
                )
            }
            Self::Propose { project, action, reason } => {
                PartyIntent::one(Project(project), Op::Propose { proposed: proposed(action), reason, as_holder: false })
            }
            Self::Withdraw { project, proposal } => PartyIntent::one(Project(project), Op::Withdraw { proposal }),
            Self::Stop { project, task, reason } => PartyIntent::one(Project(project), Op::Stop { task, reason }),
            Self::Cancel { project, task, reason, grace } => {
                PartyIntent::one(Project(project), Op::Cancel { task, reason, grace })
            }
            Self::Release { project, task, revision, again } => {
                PartyIntent::one(Project(project), Op::Release { task, revision, again })
            }
            Self::Measure { project, task, revision } => {
                PartyIntent::one(Project(project), Op::Measure { task, revision })
            }
            Self::Lift { hold, revision, with_tasks } => PartyIntent::one(Own, Op::Lift { hold, revision, with_tasks }),
            Self::TakePerson { project, task } => PartyIntent::one(Project(project), Op::TakePerson { task }),
            Self::HandBackPerson { project, task } => PartyIntent::one(Project(project), Op::HandBackPerson { task }),
            Self::AnswerPerson { project, task, revision, result } => {
                PartyIntent::one(Project(project), Op::AnswerPerson { task, revision, result })
            }
            Self::Move { project, task, reason } => PartyIntent::one(Project(project), Op::Move { task, reason }),
            Self::DecideProposal { project, proposer, proposal, decision, running } => {
                PartyIntent::one(Project(project), Op::DecideProposal { proposer, proposal, decision, running })
            }
            Self::Say { project, task, words } => {
                PartyIntent::one(Project(project), Op::Message { task, kind: MessageKind::Words, words })
            }
            Self::Talk { project, task, words } => PartyIntent::one(Project(project), Op::Talk { task, words }),
            Self::Leave { project, task } => PartyIntent::one(Project(project), Op::Leave { task }),
            Self::AnswerQuestion { project, task, question, words } => {
                PartyIntent::one(Project(project), Op::Message { task, kind: MessageKind::Answer { question }, words })
            }
            Self::Amend { project, task, revision, amendment, release } => PartyIntent::one(
                Project(project),
                Op::Amend { task, revision, change: Amending::People { amendment: Box::new(amendment), release } },
            ),
            Self::SetRoles { project, holdings } => PartyIntent::one(Project(project), Op::SetRoles { holdings }),
            Self::ChangePolicy { project, change } => PartyIntent::one(Project(project), Op::ChangePolicy { change }),
            Self::Rename { project, name } => PartyIntent::one(Project(project), Op::Rename { name }),
            Self::MakeProject { name, policy } => {
                PartyIntent::one(Deployment, Op::MakeProject { name, policy, maker: None })
            }
            Self::SetPool { project, person, budget } => {
                PartyIntent::one(Project(project), Op::SetPool { person, budget })
            }
            Self::DecideEscalation { project, task, revision, decision } => {
                PartyIntent::one(Project(project), Op::DecideEscalation { task, revision, decision })
            }
            Self::AccountSignIn { holder, provider } => PartyIntent::one(Own, Op::AccountSignIn { holder, provider }),
            Self::AccountSignOut { holder, source } => PartyIntent::one(Own, Op::AccountSignOut { holder, source }),
            Self::AccountChange { holder, change } => PartyIntent::one(Own, Op::AccountChange { holder, change }),
            Self::SetVisibility { project, public } => PartyIntent::one(Project(project), Op::SetVisibility { public }),
            Self::ReissueService { party } => PartyIntent::one(Deployment, Op::ReissueService { party }),
        }
    }
}

fn proposed(action: Action) -> Proposed {
    match action {
        Action::Batch(batch) => Proposed::Batch(Batch::People(batch)),
        Action::Amend { task, revision, amendment } => Proposed::Amend { task, revision, amendment },
        Action::Settings { against, digest } => Proposed::Settings { against, digest },
    }
}

impl Operation {
    fn into_op(self) -> Op {
        match self {
            Self::Cancel { task, reason, grace } => Op::Cancel { task, reason, grace },
            Self::Move { task, reason } => Op::Move { task, reason },
            Self::Amend { task, revision, amendment, release } => {
                Op::Amend { task, revision, change: Amending::People { amendment, release } }
            }
            Self::Release { task, revision, again } => Op::Release { task, revision, again },
            Self::Message { task, words } => Op::Message { task, kind: MessageKind::Words, words },
            Self::Stop { task, reason } => Op::Stop { task, reason },
        }
    }
}
