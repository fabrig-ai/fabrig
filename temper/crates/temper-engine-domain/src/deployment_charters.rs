//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use alloc::boxed::Box;
use jig_domain_core::{Charter, Core, settings::Setting};
use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
use skein_lib::List;
use temper_engine_domain_forge::{CharterRoom, DeploymentCharters, FloorReviewer};

use crate::room::HostPart;
use crate::{Domain, Limits};

impl Domain {
    pub(crate) fn give_deployment_charters(&mut self) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(self.engine.core(), reviewer, &self.limits, &self.host_part));
    }
}

pub(crate) fn snapshot(core: &Core, reviewer: u32, limits: &Limits, host: &HostPart) -> DeploymentCharters {
    let bounds = crate::limits::core_limits(limits);
    let numbers = core.current.offered_charters();
    let mut offered = List::with_capacity(u32::try_from(numbers.len()).expect("bounded charter numbers"));
    for number in numbers {
        let Some(charter) = core.charter(number) else { continue };
        let Some(name) = &charter.name else { continue };
        let mut base = charter.clone();
        if let Some(overlay) = core.current.overlay(Setting::Charter(number)) {
            base.policy.instructions.clone_from(&overlay.instructions);
            base.parts.clone_from(&overlay.parts);
        } else {
            base.policy.instructions = Box::new([]);
            base.parts = Box::new([]);
        }
        let held = u32::try_from(base.parts.len()).expect("bounded overlay parts");
        let parts = bounds.tasks.charter_parts.saturating_sub(held);
        let bytes = if held > bounds.tasks.charter_parts { None } else { whole_room(&base, bounds.run_bytes) };
        offered
            .push(CharterRoom { name: name.clone(), bytes, parts, wakes: host.word_rooms(&base) })
            .expect("bounded offered charters");
    }
    #[expect(clippy::manual_map, reason = "step code builds the optional review words without a closure")]
    let reviewer = if let Some(charter) = core.charter(reviewer) {
        Some(FloorReviewer {
            name: charter.name.clone(),
            instructions: charter.policy.instructions.clone(),
            parts: charter.parts.clone(),
        })
    } else {
        None
    };
    DeploymentCharters { offered: offered.into_boxed(), limit: bounds.tasks.charters, reviewer }
}

fn whole_room(base: &Charter, run_bytes: u32) -> Option<u64> {
    // All project words could be instructions. Reserve their join to the
    // overlay; parts already pay their own joins in jig's count.
    let join = if base.policy.instructions.is_empty() { 0 } else { 2 };
    let jig = policy_owned_bytes(&base.policy)?.checked_add(parts_owned_bytes(&base.parts)?)?;
    Some(u64::from(run_bytes).checked_sub(jig)?.saturating_sub(join))
}
