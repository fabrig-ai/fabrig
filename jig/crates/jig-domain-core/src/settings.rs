//! Deployment settings, defaults and revisions (domain/engine/settings.md).

pub use crate::routing::settings::dispatch::model_item;
pub use jig_domain_core_vocabulary::settings::*;

mod admission;
pub mod application;
pub(crate) mod binding;
pub mod change;
pub mod charters;
pub mod check;
pub(crate) mod facts;
pub mod fleet_needs;
pub(crate) mod held;
pub(crate) mod project_sets;
pub(crate) mod restart;
pub mod revisions;
#[cfg(test)]
mod tests;

#[cfg(test)]
use crate::{Charter, Template};
use alloc::boxed::Box;
#[cfg(test)]
use jig_domain_authority as authority;
use jig_domain_people as people;
#[cfg(test)]
use skein_lib::List;
use skein_lib::Map;
#[cfg(test)]
use skein_lib::Wall;

pub(crate) use change::{apply, changes_current};
pub use check::check;
pub use held::{Held, VersionKey};
pub use restart::revision_writes;

type ProposalKey = (people::Proposer, u32);
type ProposalInput = Result<Box<Proposal>, people::Malformed>;
type ChangeInput = (Result<Box<Change>, people::Refusal>, u32, bool);

/// The core's settings state (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub struct State {
    configured: crate::Settings,
    current: Current,
    held: Held,
    kinds: Box<[Kind]>,
    restoring: Restoring,
    judging: application::Judging,
    restore: restart::Restore,
    unnamed: Box<[Setting]>,
    brought: Brought,
    to_bring: Box<[jig_domain_authority::Executor]>,
    proposals: Map<ProposalKey, Proposal>,
    project_charter_sets: Map<(u32, u64), ProjectCharters>,
    proposal_input: Option<ProposalInput>,
    change_input: Option<ChangeInput>,
}

impl State {
    pub(crate) fn new(
        configured: crate::Settings,
        mut defaults: Defaults,
        kinds: Box<[Kind]>,
        fixed_providers: Box<[ProviderSetting]>,
        charter_capabilities: Option<CharterCapabilities>,
        limits: &crate::Limits,
    ) -> Self {
        let to_bring = core::mem::replace(&mut defaults.brought, Box::new([]));
        let mut current = Current::new(defaults, limits, &kinds);
        current.fixed_providers = fixed_providers;
        current.charter_capabilities = charter_capabilities;
        let mut state = Self {
            configured,
            current,
            held: Held::new(limits),
            restoring: Restoring::new(&kinds),
            judging: application::Judging::new(&kinds),
            kinds,
            restore: restart::Restore::new(limits),
            unnamed: Box::new([]),
            brought: Brought::default(),
            to_bring,
            proposals: Map::with_capacity(limits.settings.proposals),
            project_charter_sets: Map::with_capacity(
                project_charters::capacity(limits).expect("project charter bound"),
            ),
            proposal_input: None,
            change_input: None,
        };
        state.refresh_models();
        charters::rebuild(&mut state.current, limits);
        state
    }

    #[must_use]
    pub const fn configured(&self) -> &crate::Settings {
        &self.configured
    }

    #[must_use]
    pub const fn current(&self) -> &Current {
        &self.current
    }

    pub(crate) const fn current_mut(&mut self) -> &mut Current {
        &mut self.current
    }

    pub(crate) fn refresh_models(&mut self) {
        self.configured.models = catalogue::table(&self.current);
    }

    pub(crate) const fn held_revisions(&self) -> &Held {
        &self.held
    }

    pub(crate) fn retain_versions(&mut self, plan: &held::Plan, out: &mut skein_lib::Queue<crate::Output>) -> bool {
        self.held.retain(&self.current, plan, out)
    }

    pub(crate) fn hold_current_head(&mut self) {
        self.held.heads.insert(self.current.newest(), self.current.head.clone()).expect("held heads preflighted");
    }

    pub(crate) fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub(crate) fn unnamed(&self) -> &[Setting] {
        &self.unnamed
    }

    pub(crate) const fn brought(&self) -> &Brought {
        &self.brought
    }

    pub(crate) fn report_brought(&mut self, brought: Brought) {
        self.brought = brought;
    }

    pub(crate) fn to_bring(&self) -> &[jig_domain_authority::Executor] {
        &self.to_bring
    }

    pub(crate) fn take_to_bring(&mut self) -> Box<[jig_domain_authority::Executor]> {
        core::mem::replace(&mut self.to_bring, Box::new([]))
    }

    pub(crate) const fn proposals(&self) -> &Map<ProposalKey, Proposal> {
        &self.proposals
    }

    pub(crate) fn insert_proposal(
        &mut self,
        key: ProposalKey,
        value: Proposal,
    ) -> Result<Option<Proposal>, (ProposalKey, Proposal)> {
        self.proposals.insert(key, value)
    }

    pub(crate) fn remove_proposal(&mut self, key: &ProposalKey) -> Option<Proposal> {
        self.proposals.remove(key)
    }

    pub(crate) const fn restoring(&self) -> &Restoring {
        &self.restoring
    }

    pub(crate) const fn restoring_mut(&mut self) -> &mut Restoring {
        &mut self.restoring
    }

    pub(crate) fn stage_change(&mut self, input: ChangeInput) {
        assert!(self.change_input.is_none(), "one settings admission at a time");
        self.change_input = Some(input);
    }

    pub(crate) fn take_change_input(&mut self) -> Option<ChangeInput> {
        self.change_input.take()
    }

    pub(crate) fn assert_proposal_idle(&self) {
        assert!(self.proposal_input.is_none(), "one settings proposal admission");
    }

    pub(crate) fn stage_proposal(&mut self, input: ProposalInput) {
        self.proposal_input = Some(input);
    }

    pub(crate) fn take_proposal_input(&mut self) -> Option<ProposalInput> {
        self.proposal_input.take()
    }

    /// Set up a fixture that reads the runtime catalogue without a settings decision.
    #[doc(hidden)]
    pub fn test_set_models(&mut self, models: Box<[crate::Model]>) {
        self.configured.models = models;
    }

    /// Set up an overlay in a fixture that does not run settings admission.
    #[doc(hidden)]
    pub fn test_insert_change(&mut self, setting: Setting, change: Changed) {
        drop(self.current.changes.insert(setting, change).expect("fixture change bound"));
    }

    #[cfg(test)]
    pub(crate) fn test_set_kinds(&mut self, kinds: Box<[Kind]>) {
        self.kinds = kinds;
    }

    #[cfg(test)]
    pub(crate) const fn test_held_mut(&mut self) -> &mut Held {
        &mut self.held
    }

    #[cfg(test)]
    pub(crate) const fn configured_mut(&mut self) -> &mut crate::Settings {
        &mut self.configured
    }
}

/// One paged restore and its connector continuations (jig/docs/design/domain/engine/settings.md, 10).
#[derive(Hash, Debug)]
pub(crate) struct Restoring {
    // Page state is allocated only while a party is restoring a settings revision.
    pending: Option<Box<Restoration>>,
    groups: skein_lib::Slab<Option<RestoreGroup>>,
}
impl Restoring {
    pub(crate) fn new(kinds: &[Kind]) -> Self {
        Self {
            pending: None,
            groups: skein_lib::Slab::with_capacity(u32::try_from(kinds.len()).expect("declared kinds")),
        }
    }

    pub(crate) fn pending(&self) -> Option<&Restoration> {
        self.pending.as_deref()
    }

    pub(crate) fn pending_mut(&mut self) -> &mut Restoration {
        self.pending.as_deref_mut().expect("active restore")
    }

    pub(crate) fn start(&mut self, pending: Restoration) {
        self.pending = Some(Box::new(pending));
    }

    pub(crate) fn take(&mut self) -> Option<Box<Restoration>> {
        self.pending.take()
    }

    pub(crate) const fn groups(&self) -> &skein_lib::Slab<Option<RestoreGroup>> {
        &self.groups
    }

    pub(crate) fn add_group(&mut self, group: RestoreGroup) -> skein_lib::Token {
        self.groups.insert(Some(group)).expect("one group per connector").token()
    }

    pub(crate) fn answer(&mut self, owner: skein_lib::Token, judged: Box<[crate::effects::connector::Judged]>) -> bool {
        let group = self
            .groups
            .get_mut(skein_lib::Id::from_token(owner))
            .expect("root answered a restore owner")
            .as_mut()
            .expect("active restore owner");
        assert!(group.judged.is_none(), "one restore answer per connector");
        assert_eq!(judged.len(), group.items.len(), "one restore answer per item");
        group.judged = Some(judged);
        for (_, group) in &self.groups {
            if group.as_ref().expect("active restore group").judged.is_none() {
                return false;
            }
        }
        true
    }

    pub(crate) fn retire_group(&mut self, id: skein_lib::Id<Option<RestoreGroup>>) {
        drop(self.groups.get_mut(id).expect("active group").take());
        self.groups.retire(id);
    }

    pub(crate) fn reclaim_groups(&mut self) {
        self.groups.reclaim();
    }
}
#[derive(Hash, Debug)]
pub(crate) struct Restoration {
    pub(crate) party: crate::routing::party::dispatch::Party,
    pub(crate) revision: u32,
    pub(crate) newest: u32,
    pub(crate) reason: Box<[u8]>,
    pub(crate) items: Map<Setting, RestoreEdit>,
    pub(crate) left_out: Box<[Setting]>,
    pub(crate) proposal: Option<u64>,
}
#[derive(Hash, Debug)]
pub(crate) enum RestoreEdit {
    Core(Edit),
    Application(application::Restored),
}
#[derive(Hash, Debug)]
pub(crate) struct RestoreGroup {
    pub(crate) connector: u16,
    pub(crate) items: Box<[application::Restored]>,
    pub(crate) judged: Option<Box<[crate::effects::connector::Judged]>>,
}
