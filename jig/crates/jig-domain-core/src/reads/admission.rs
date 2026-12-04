//! A read waits for room in the order asked (`jig/docs/design/domain/engine/decisions.md`, 1.3).

use super::{
    Answer, Destination, Pending, Read, ReadTo, Reader, Standing, Why, person, run_task, settings, start_with, terminal,
};
use crate::{Core, Limits, Output};
use skein_lib::{Env, Queue, Token};

#[derive(Hash, Debug)]
pub(crate) struct WaitingRead {
    reader: Reader,
    read: Read,
}

/// The ordinary entrance, a waiter whose turn has come, or a read that still owns its slot.
pub(super) enum Admission {
    New,
    ScopedParty,
    Resuming,
    Continuing(Token),
}

pub(super) enum Slot {
    Free,
    Owned(Token),
}

impl Admission {
    pub(super) fn slot(self, core: &Core) -> Option<Slot> {
        match self {
            Self::New | Self::ScopedParty if !core.loads.accepts_new_read() => None,
            Self::New | Self::ScopedParty | Self::Resuming => Some(Slot::Free),
            Self::Continuing(load) => Some(Slot::Owned(load)),
        }
    }

    pub(super) fn admits_scoped_settings(&self, reply: &ReadTo) -> bool {
        match reply {
            ReadTo::Application(_) => true,
            // A waiting party read of scoped settings entered through the scoped port route.
            ReadTo::Party(_) => match self {
                Self::ScopedParty | Self::Resuming => true,
                Self::New | Self::Continuing(_) => false,
            },
        }
    }
}

impl Slot {
    pub(super) fn insert(self, core: &mut Core, pending: Pending) -> Token {
        match self {
            Self::Free => core.loads.insert_read(pending).expect("admitted read slot"),
            Self::Owned(load) => core.loads.replace_read(load, pending),
        }
    }
}

/// A read reaches this only after the live checks say that it needs a flight.
pub(super) fn wait_for(
    core: &mut Core,
    destination: Destination,
    sign_in: u64,
    party: u64,
    read: Read,
) -> Queue<Output> {
    let (reader, read) = match destination {
        Destination::Read(reply)
        | Destination::RevisionMetadata { reply, .. }
        | Destination::ProjectProposal { reply, .. } => {
            let reader = match reply {
                ReadTo::Party(reply) => Reader::Party { reply, sign_in },
                ReadTo::Application(reply) => Reader::Application { reply, party },
            };
            (reader, read)
        }
        Destination::Person { to, key, owner_read, .. } => {
            let original = match owner_read {
                Some(original) => *original,
                None => read,
            };
            (Reader::Run { to, key, standing: Standing::Requester }, original)
        }
        Destination::Settings { to, key }
        | Destination::Proposal { to, key }
        | Destination::RunTask { to, key, .. } => (Reader::Run { to, key, standing: Standing::Itself }, read),
        Destination::Output { .. }
        | Destination::Watch(_)
        | Destination::Erase
        | Destination::Restore
        | Destination::Done => {
            unreachable!("only a reader waits for a slot")
        }
    };
    let waiting = WaitingRead { reader, read };
    if core.stopping() {
        return waiting.busy();
    }
    match core.loads.wait_read(waiting) {
        None => Queue::uncapped(),
        Some(waiting) => waiting.busy(),
    }
}

impl WaitingRead {
    fn busy(self) -> Queue<Output> {
        match self.reader {
            Reader::Party { reply, .. } => terminal(ReadTo::Party(reply), Answer::None(Why::Busy)),
            Reader::Application { reply, .. } => terminal(ReadTo::Application(reply), Answer::None(Why::Busy)),
            Reader::Run { to, key, standing: Standing::Requester } => person::answer(to, key, Answer::None(Why::Busy)),
            Reader::Run { to, key, standing: Standing::Itself } => {
                let Read::RelatedTaskText { .. } = self.read else {
                    return settings::refused(to, key, crate::CallPart::Unavailable);
                };
                run_task::answer(to, key, Err(jig_domain_tasks::Refusal::Busy))
            }
        }
    }
}

pub(crate) fn resume_waiting(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>) {
    let mut work = Queue::uncapped();
    for _ in 0..core.loads.waiting_read_count() {
        if !core.loads.waiting_read_ready() {
            break;
        }
        let waiting = core.loads.take_waiting_read().expect("oldest read has room");
        let WaitingRead { reader, read } = *waiting;
        let mut batch = start_with(core, env, &mut work, reader, read, Admission::Resuming);
        assert!(work.is_empty(), "a read waiting for a flight starts no sibling work");
        for _ in 0..batch.len() {
            out.push(batch.pop().expect("resumed read outputs"));
        }
    }
    super::parts::retry::room_freed(core);
}

pub(crate) fn stop_waiting(core: &mut Core, out: &mut Queue<Output>) {
    for _ in 0..core.loads.waiting_read_count() {
        let waiting = core.loads.take_waiting_read().expect("waiting read to refuse at stop");
        let mut batch = waiting.busy();
        for _ in 0..batch.len() {
            out.push(batch.pop().expect("waiting read's busy answer"));
        }
    }
}
