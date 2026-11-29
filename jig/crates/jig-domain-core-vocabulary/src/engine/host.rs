//! The engine's in-process hosts' port (`jig/docs/design/domain/engine/vocabulary.md`, 2.7).

use crate::{Assignment, SettledCall};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, ReplyTo, Token};

/// The workers' channel's name for a link.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Channel(pub Token);

#[derive(Hash, Debug)]
pub enum In {
    Hello { worker: u32, hello: link::Hello },
    Up(link::LinkUp),
    Receipted { up: link::LinkUp, receipt: Token, invalid: bool },
    Mismatch,
    Lost,
    Answer { payload: Token, end: tasks::End, saved: Option<Box<[tasks::SavedResource]>>, invalid_saved: bool },
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Hosting {
    Assembled(Assembled),
    Answered { to: ReplyTo, answer: Option<SettledCall> },
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Assembled {
    Run { assignment: Box<Assignment>, workstream: u64, kinds: fleet::Kinds, version: fleet::Version },
    Job(Box<Job>),
}

/// A claimed job assembled by its application.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Job {
    pub task: u64,
    pub attempt: u64,
    pub workstream: u64,
    pub kind: link::JobKind,
    pub spec: Box<[u8]>,
    pub deadline: Duration,
    pub result: u32,
    pub grants: Box<[link::Grant]>,
    pub workspace: Option<Box<[u8]>>,
}

#[derive(Hash, Debug)]
pub enum Down {
    Link(link::LinkDown),
    Assign(Box<Assignment>),
    AssignJob(Box<Job>),
    Message {
        run: Token,
        attempt: Token,
        word: tasks::Word,
    },
    Relayed {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
        answer: Option<SettledCall>,
    },
    TurnBusy {
        run: Token,
        attempt: Token,
        turn: u32,
    },
    PartBusy {
        run: Token,
        attempt: Token,
        part: u32,
    },
    Refuse {
        hello: Option<fleet::HelloRefused>,
    },
    /// The host's ending and the engine's reading, absent if the protocol must read the outcome.
    Answer {
        payload: Token,
        run: Token,
        attempt: Token,
        ending: Ending,
        end: Option<tasks::End>,
        receipt: Option<Token>,
    },
    /// Application parts for an answer are no longer needed.
    Dropped {
        receipt: Token,
    },
}

#[derive(Hash, Debug)]
pub enum Ending {
    Run(Box<link::Ending>),
    Job(Box<link::JobEnding>),
}
