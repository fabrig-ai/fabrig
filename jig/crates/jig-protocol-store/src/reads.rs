//! Parties' bounded durable reads and joins (protocol/store/loads.md, 3).
mod archived;
mod erasure;
mod indexed;
mod joins;
mod paged;
mod point;
mod settings;
mod timeline;
use crate::{Below, Event, Phase, Store, loads};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::reads::{Range, Row, Scope};
use skein_lib::{Queue, Token};

pub(crate) struct Spent {
    pub rows: u32,
    pub bytes: u64,
    pub joins: u32,
}

impl Spent {
    fn keep(&mut self, row: &Row) -> Result<(), Failure> {
        let bytes = row.owned_bytes().ok_or(Failure::Corrupt)?;
        self.bytes = self.bytes.checked_sub(bytes).ok_or(Failure::Cut)?;
        self.rows = self.rows.checked_sub(1).ok_or(Failure::Cut)?;
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) enum Failure {
    Cut,
    Joins,
    Corrupt,
}

pub(crate) fn empty() -> engine_store::Answer {
    engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: None })
}
pub(crate) use point::{finish, proposal_key};

pub(crate) fn read(store: &mut Store, owner: Token, range: Range, above: &mut Queue<Event>, below: &mut Below) {
    if store.phase == Phase::Closed {
        loads::corrupt(store, owner, above);
        return;
    }
    let mut spent = Spent { rows: range.rows, bytes: range.bytes, joins: store.limits.joins };
    let result = match range.scope {
        Scope::Timeline { task } => timeline::read(store, &range, task, &mut spent),
        Scope::EndedTasks => archived::read(store, &range, &mut spent),
        Scope::TaskSummaries
        | Scope::Retention { .. }
        | Scope::ErasureKeys { .. }
        | Scope::ProposalRemains { .. }
        | Scope::TaskOwnRows { .. } => erasure::read(store, &range, None, &mut spent),
        Scope::TaskRows { task } => erasure::read(store, &range, Some(task), &mut spent),
        Scope::SettingsHistory { .. } => settings::read(store, &range),
        Scope::TaskText { task, .. } | Scope::Task { task } | Scope::PersonTask { task } | Scope::Result { task } => {
            point::task(store, &range, task, &mut spent)
        }
        Scope::Proposal { proposer, proposal } => point::proposal(store, &range, proposer, proposal, &mut spent),
        Scope::Escalation { task } => point::escalation(store, &range, task, &mut spent),
        Scope::Question { task, message } => point::question(store, &range, task, message, &mut spent),
        Scope::Reply { .. } => {
            let result = point::reply(store, owner, &range, &mut spent, above, below);
            return answer(store, owner, result, above);
        }
        Scope::Turn { .. } => {
            let result = point::turn(store, owner, &range, above, below);
            return answer(store, owner, result, above);
        }
        Scope::Activity { task } => {
            let result = paged::activity(store, &range, task, &mut spent);
            let result = match result {
                Ok(engine_store::Answer::Rows(engine_store::Rows::Read { rows, next })) => {
                    if crate::view::missing(store) {
                        return answer(store, owner, Ok(Some(empty())), above);
                    }
                    crate::transcripts::read::activity(store, owner, rows, next, &range, above, below)
                }
                Ok(value) => Ok(Some(value)),
                Err(error) => Err(error),
            };
            return answer(store, owner, result, above);
        }
        Scope::History { task, subtree: false } => paged::history(store, &range, task, &mut spent),
        Scope::Spend { .. } => paged::spend(store, &range, &mut spent),
        Scope::Notes { .. } | Scope::ScopedNotes { .. } => paged::notes(store, &range, &mut spent),
        Scope::EndedDelegates { .. } => indexed::ended_delegates(store, &range, &mut spent),
        Scope::History { subtree: true, .. } => indexed::subtree_history(store, &range, &mut spent),
        Scope::Inbox { .. } => indexed::inbox(store, &range, &mut spent),
        Scope::Tasks { .. } => indexed::ended_tasks(store, &range, &mut spent),
    };
    answer(store, owner, ready(result), above);
}

pub(crate) fn ready(result: Result<engine_store::Answer, Failure>) -> Result<Option<engine_store::Answer>, Failure> {
    match result {
        Ok(result) => Ok(Some(result)),
        Err(error) => Err(error),
    }
}

pub(crate) fn answer(
    store: &mut Store,
    owner: Token,
    result: Result<Option<engine_store::Answer>, Failure>,
    above: &mut Queue<Event>,
) {
    match result {
        Ok(Some(result)) => above.push(Event::Read { owner, result }),
        Ok(None) => {}
        Err(Failure::Joins) => {
            above.push(Event::Read {
                owner,
                result: engine_store::Answer::Failed(engine_store::Failure::TooLinked { joins: store.limits.joins }),
            });
        }
        Err(Failure::Cut) => above.push(Event::Read { owner, result: empty() }),
        Err(Failure::Corrupt) => loads::corrupt(store, owner, above),
    }
}
