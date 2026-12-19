//! A goal's page: whether the goal is checking its close or landing it.
use crate::D;
use crate::agents::live;
use crate::palette::HOME;
use jig_domain_core::documents::{PartAsk, QueryOrder, RowPart, TaskQuery};
use jig_domain_core::reads::{Answer, Read};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record as _;
use temper_client_protocol_wire::{self as wire, v1 as w};

/// The step of its closing a goal's part on a page says it is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Closing {
    /// The goal's work is still being made, or it has closed.
    Not,
    /// The goal's close check is running.
    Checking,
    /// The goal's close is done and its landing is under way.
    Landing,
    /// A conflict in the landing is being resolved.
    Resolving,
}

impl D {
    /// Where the goal stands in closing, as its part on a page reads it.
    pub fn goal_closing(&mut self, goal: u64) -> Closing {
        let record = live(&self.world, goal);
        let mut parts = List::with_capacity(1);
        parts
            .push(PartAsk { owner: wire::FORGE, kind: wire::GOAL_PART, version: wire::CLIENT_VERSION })
            .expect("one part asked");
        let query = TaskQuery {
            project: Some(self.projects.get(&goal).copied().unwrap_or(HOME)),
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
            panic!("goal {goal}'s part is no task page")
        };
        let line = page.live.iter().find(|line| line.chip.number == goal).expect("the goal's own line");
        let Some(RowPart::Made(bytes)) = line.parts.get(0) else {
            panic!("the row has no made part: {:?}", line.parts)
        };
        let part = w::GoalPart::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("goal part");
        match part.closing {
            w::GoalClosing::None => Closing::Not,
            w::GoalClosing::Closing => Closing::Checking,
            w::GoalClosing::Landing => Closing::Landing,
            w::GoalClosing::Resolving => Closing::Resolving,
        }
    }
}
