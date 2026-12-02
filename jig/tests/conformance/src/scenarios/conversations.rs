//! A pair of conversations read across ends and cold starts.
use super::{World, ask, check};
use jig_conformance::{referee::Violation, scenarios::Action};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;

const PARTY: u64 = 1;
const PROJECT: u32 = 1;
const HOST_MESSAGE: u64 = 100;
const CREATE_KEPT: u8 = 100;
const CREATE_RELEASED: u8 = 101;
const MARK_KEPT: u8 = 102;
const MARK_RELEASED: u8 = 103;
const MARK_RESULTS: u8 = 104;
const KEPT: &[u8] = b"kept conversation";
const RELEASED: &[u8] = b"forgettable conversation";

pub(super) fn action(world: &mut World, action: Action) {
    match action {
        Action::Conversation { forgettable } => {
            let mut member = jig_test_profile::fixtures::conversation_member(forgettable);
            member.words = if forgettable { RELEASED } else { KEPT }.into();
            member.authority.spend = 10;
            member.flags.listed = forgettable;
            member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
            ask(
                world,
                if forgettable { CREATE_RELEASED } else { CREATE_KEPT },
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::Create {
                        batch: jig_domain_contract::ops::Batch::People(Box::new([member])),
                    },
                ),
            );
        }
        Action::Turn => {
            world.systems.children = [KEPT, RELEASED]
                .map(|words| {
                    world
                        .store
                        .rows
                        .values()
                        .find_map(|record| match record {
                            root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))
                                if row.spec.words.as_ref() == words =>
                            {
                                Some(row.number)
                            }
                            root::Record::Core(_) | root::Record::Connector { .. } => None,
                        })
                        .expect("created conversation")
                })
                .to_vec();
            release(world);
        }
        Action::MarkTurns => {
            for (index, task) in world.systems.children.clone().into_iter().enumerate() {
                ask(
                    world,
                    if index == 0 { MARK_KEPT } else { MARK_RELEASED },
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Conversation { task, through: 1 } },
                    ),
                );
            }
        }
        Action::MarkResults => {
            let through = world
                .store
                .rows
                .values()
                .filter_map(|record| match record {
                    root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))) => Some(row.result_position),
                    root::Record::Core(_) | root::Record::Connector { .. } => None,
                })
                .max()
                .expect("ended results");
            ask(
                world,
                MARK_RESULTS,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Own,
                    jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through } },
                ),
            );
        }
        Action::WatchQuery
        | Action::EndTask
        | Action::ReadEnded
        | Action::EndConversations
        | Action::Compound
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
        | Action::RunAmend => unreachable!("conversation action"),
    }
}

fn release(world: &mut World) {
    for index in 0..world.systems.children.len() {
        finish(world, index);
    }
}

pub(super) fn finish(world: &mut World, index: usize) {
    let task = world.systems.children[index];
    let (_, attempt) =
        *world.peers.assignments.iter().rev().find(|(number, _)| *number == task).expect("conversation assigned");
    let worker = world
        .peers
        .workers
        .iter_mut()
        .find(|worker| worker.seen.iter().any(|run| run.task == task && run.attempt == attempt))
        .expect("conversation host");
    worker.message(task, attempt, HOST_MESSAGE, b"continue conversation".as_slice().into());
}

pub(super) fn cancel(world: &mut World, index: usize) -> Result<(), Violation> {
    let task = world.systems.children[index];
    check(
        matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))),
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
        if row.phase == tasks::Phase::Active(tasks::Active::Idle) && row.last_answer().is_some()),
        "conversation did not park before cancellation",
    )?;
    ask(
        world,
        105 + u8::try_from(index).expect("two conversations"),
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"end conversation".as_slice().into(), grace: None },
        ),
    );
    Ok(())
}

pub(super) fn check_ending(world: &World) -> Result<(), Violation> {
    let kept = world.systems.children[0];
    let forgotten = world.systems.children[1];
    check(
        world.store.rows.get(&root::Key::Core(core::Key::People(people::Key::EndedRead { party: PARTY, task: kept })))
            == Some(&root::Record::Core(core::Record::People(people::Stored::EndedRead {
                party: PARTY,
                task: kept,
                through: 1,
            }))),
        "kept conversation lost its marked turn",
    )?;
    check(
        world.store.rows.keys().all(|key| match key {
            root::Key::Core(
                core::Key::Tasks(
                    tasks::Key::Ended(task)
                    | tasks::Key::EndedByParty { task, .. }
                    | tasks::Key::EndedByProject { task, .. },
                )
                | core::Key::People(people::Key::ReadConversation { task, .. } | people::Key::EndedRead { task, .. }),
            ) => *task != forgotten,
            root::Key::Core(core::Key::Tasks(tasks::Key::Update {
                task, object: tasks::UpdateObject::Result, ..
            })) => task.value() != forgotten,
            root::Key::Core(_) | root::Key::Connector { .. } => true,
        }),
        "forgettable conversation left an owner, result update, index or read position",
    )?;
    check(
        world.store.rows.values().all(|record| match record {
            root::Record::Core(core::Record::Tasks(tasks::Stored::Result(row))) => row.task != forgotten,
            root::Record::Core(_) | root::Record::Connector { .. } => true,
        }),
        "forgettable conversation left its result row",
    )
}
