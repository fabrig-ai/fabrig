//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use crate::{Domain, KindValue};
use jig_domain_contract::settings::{CatalogueModel, CharterFacts};
use jig_domain_core_vocabulary::engine::application::SettingsEntrance;
use jig_domain_core_vocabulary::people::Refusal;

impl Domain {
    pub(crate) fn give_deployment_charters(&mut self, charters: &[CharterFacts], catalogue: &[CatalogueModel]) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(charters, catalogue, reviewer, &self.limits, &self.host_part));
    }
}

use temper_engine_domain_settings::charter_room::snapshot;
pub use temper_engine_domain_settings::charter_room::snapshot_after;
pub(crate) use temper_engine_domain_settings::charter_room::snapshot_preview;

pub(crate) fn revision_refusal(domain: &Domain, asked: &SettingsEntrance, kinds: &[KindValue]) -> Option<Refusal> {
    temper_engine_domain_settings::charter_room::revision_refusal(
        &domain.forge,
        asked,
        kinds,
        domain.stock_model_limits,
        &domain.limits,
        &domain.host_part,
    )
}
