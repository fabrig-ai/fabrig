//! Owner reads and task-query observations at ops' store boundary.
use super::{Action, ReplyTo, Token, Violation, World, chat, check, ended, finish, root, state, state_mut, tasks};
use jig_domain_core::{self as core, documents, reads as transport};
fn query() -> documents::TaskQuery {
    jig_test_profile::fixtures::own_tasks()
}
pub(super) fn action(world: &mut World, action: Action) -> Result<(), Violation> {
    match action {
        Action::WatchQuery => {
            if state(world).children.is_empty() {
                for key in [110, 111] {
                    chat(world, key, b"query task");
                    world.drain()?;
                }
                let children = world.peers.assignments.iter().map(|(task, _)| *task).collect();
                state_mut(world).children = children;
            }
            world.give(core::Event::Party(core::engine::party::In::Watch {
                watcher: Token::new(7090),
                sign_in: world.systems.outside.sign_in.expect("signed in"),
                subject: documents::Watched::Query { query: query() },
                window: documents::Window { rows: 4, after: None },
            }));
        }
        Action::EndTask => {
            let task = *state(world).children.iter().find(|&&task| !ended(world, task)).expect("live query task");
            finish(world, task)?;
        }
        Action::ReadEnded => {
            state_mut(world).found.clear();
            let mut cursor =
                Some(transport::Cursor::Store { scope: transport::Scope::Tasks { query: query() }, after: None });
            loop {
                world.give(core::Event::Party(core::engine::party::In::Read {
                    reader: core::reads::Reader::Party {
                        reply: ReplyTo::new(Token::new(7091)),
                        sign_in: world.systems.outside.sign_in.expect("signed in"),
                    },
                    read: transport::Read::Tasks { query: query(), live: None, ended: cursor },
                }));
                world.drain()?;
                cursor = state_mut(world).next.take();
                if cursor.is_none() {
                    break;
                }
            }
            let indexed: Vec<_> = world
                .store
                .rows
                .keys()
                .filter_map(|key| match key {
                    root::Key::Core(core::Key::Tasks(tasks::Key::EndedByParty { party: 1, task, .. })) => Some(*task),
                    root::Key::Core(_) | root::Key::Observability(_) | root::Key::Infrastructure(_) => None,
                })
                .collect();
            check(
                state(world).found == indexed,
                &format!("ended query differs from its durable party index: {:?} != {indexed:?}", state(world).found),
            )?;
            state_mut(world).query_checks += 1;
        }
        Action::Compound
        | Action::CompoundAgain
        | Action::CancelWithGrace
        | Action::Finish
        | Action::Ready
        | Action::Late
        | Action::Effect(_)
        | Action::DeliverLate
        | Action::OtherHand
        | Action::HoldWrites
        | Action::ReleaseWrites
        | Action::CheckDeadline
        | Action::ChangeJudge
        | Action::FillPool
        | Action::ShrinkPool
        | Action::FinishHolder(_)
        | Action::Propose
        | Action::NarrowPolicy
        | Action::AcceptProposal
        | Action::StartStanding
        | Action::Period(_)
        | Action::Resume
        | Action::PartyAmend
        | Action::RunAmend
        | Action::Conversation { .. }
        | Action::Turn
        | Action::MarkTurns
        | Action::EndConversations
        | Action::MarkResults => unreachable!("query actions"),
    }
    Ok(())
}
