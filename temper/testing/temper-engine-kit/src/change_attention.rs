//! What a change's part shows while a repair is active or the forge is holding it.
use crate::D;
use crate::agents::live;
use crate::palette::HOME;
use jig_domain_core::documents::{PartAsk, QueryOrder, RowPart, TaskQuery};
use jig_domain_core::reads::{Answer, Read};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record as _;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeAttention {
    Repairing,
    ForgeHeld,
}

impl D {
    /// Whether the change's part shows an active repair or a forge hold.
    pub fn change_attention(&mut self, task: u64) -> Option<ChangeAttention> {
        let record = live(&self.world, task);
        let mut parts = List::with_capacity(1);
        parts
            .push(PartAsk { owner: wire::FORGE, kind: wire::CHANGE_PART, version: wire::CLIENT_VERSION })
            .expect("one part asked");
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
        let Some(RowPart::Made(bytes)) = line.parts.get(0) else { panic!("the row has no made change part") };
        match w::ChangePart::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("change part").attention {
            Some(w::Attention::Repairing(_)) => Some(ChangeAttention::Repairing),
            Some(w::Attention::ForgeHeld(_)) => Some(ChangeAttention::ForgeHeld),
            _ => None,
        }
    }
}
