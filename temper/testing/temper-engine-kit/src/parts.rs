//! The parts of a task as a page asks for them: the attention a piece shows.
use crate::D;
use crate::agents::live;
use crate::palette::HOME;
use jig_domain_core::documents::{PartAsk, QueryOrder, RowPart, TaskLine, TaskQuery};
use jig_domain_core::reads::{Answer, Read};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record as _;
use temper_client_protocol_wire::{self as wire, v1 as w};

/// A page's part of a task, by the task it describes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Change,
    Goal,
    Milestone,
}

/// What a part says needs a person, in the order it ranks: a hold, a failure, a repair, the reds owed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Attention {
    /// A task of the piece is held by its person, or stuck: the task named.
    Held(u64),
    /// A change is held by the forge's side of its work.
    ForgeHeld,
    /// A goal ended failed.
    Failed,
    /// A change is being repaired.
    Repairing,
    /// A hold the piece's goal is asked to settle.
    HeldRepairing,
    /// A forge hold the piece's goal is asked to settle.
    ForgeHeldRepairing,
    /// Failing landings the piece is owed an answer for.
    Reds(u32),
    /// A close is being repaired.
    CloseRepairing,
}

fn attention(found: w::Attention) -> Attention {
    match found {
        w::Attention::Held(held) => Attention::Held(held.task),
        w::Attention::ForgeHeld(_) => Attention::ForgeHeld,
        w::Attention::Failed(_) => Attention::Failed,
        w::Attention::Repairing(_) => Attention::Repairing,
        w::Attention::Reds(reds) => Attention::Reds(reds.owed),
        w::Attention::CloseRepairing(_) => Attention::CloseRepairing,
        w::Attention::HeldRepairing(_) => Attention::HeldRepairing,
        w::Attention::ForgeHeldRepairing(_) => Attention::ForgeHeldRepairing,
    }
}

fn ask(kind: u32) -> PartAsk {
    PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }
}

fn made(line: &TaskLine) -> &[u8] {
    let Some(RowPart::Made(bytes)) = line.parts.get(0) else { panic!("the row has no made part: {:?}", line.parts) };
    bytes
}

impl D {
    /// What the `part` of `task` says needs a person, as its page reads it: none when nothing does.
    pub fn attention(&mut self, task: u64, part: Part) -> Option<Attention> {
        let kind = match part {
            Part::Change => wire::CHANGE_PART,
            Part::Goal => wire::GOAL_PART,
            Part::Milestone => wire::MILESTONE_PART,
        };
        let record = live(&self.world, task);
        let mut parts = List::with_capacity(1);
        parts.push(ask(kind)).expect("one part asked");
        let query = TaskQuery {
            project: Some(self.projects.get(&task).copied().unwrap_or(HOME)),
            requester: Some(record.requester),
            root: Some(record.root),
            parent: None,
            label: Some(record.label),
            phase: None,
            executor: None,
            tracked: None,
            work_roots: false,
            order: QueryOrder::Number,
            parts,
        };
        let Answer::Tasks(page) = self.world.party_read(Read::Tasks { query, live: None, ended: None }) else {
            panic!("task {task}'s part is no task page")
        };
        let line = page.live.iter().find(|line| line.chip.number == task).expect("the task's own line");
        let mut reader = Reader::new(made(line));
        let found = match part {
            Part::Change => w::ChangePart::decode(&w::CEILINGS, &mut reader).expect("change part").attention,
            Part::Goal => w::GoalPart::decode(&w::CEILINGS, &mut reader).expect("goal part").attention,
            Part::Milestone => w::MilestonePart::decode(&w::CEILINGS, &mut reader).expect("milestone part").attention,
        };
        found.map(attention)
    }
}
