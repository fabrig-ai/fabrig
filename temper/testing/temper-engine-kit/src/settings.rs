//! The settings an owner changes and restores: a change of core values, what the settings then hold, and a
//! restore of an earlier revision that the owner accepts.
use crate::D;
use jig_domain_contract::ops::Op;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use jig_domain_people as people;

/// A setting as the settings show it at their newest revision.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SettingShown {
    /// The value the settings hold, none where the deployment offers none.
    pub value: Option<Value>,
    /// Whether the setting is an application setting that is set.
    pub application: bool,
}

impl D {
    /// What the settings show for `setting` at their newest revision.
    pub fn setting(&mut self, setting: Setting) -> SettingShown {
        let revision = self.settings_revision();
        match self.world.party_read(Read::Setting { project: None, setting, revision, proposal: None }) {
            Answer::Setting(shown) => SettingShown { value: shown.value, application: shown.application.is_some() },
            _ => SettingShown { value: None, application: false },
        }
    }

    /// The owner sets `values` against the newest revision, as a settings file applied does: the new revision,
    /// or the refusal's words, which leave the revision as it was.
    pub fn change_settings(&mut self, values: Vec<(Setting, Value)>) -> Result<u32, String> {
        let items = values.into_iter().map(|(setting, value)| Item { setting, edit: Edit::Set(value) }).collect();
        let against = self.settings_revision();
        self.try_change_settings(against, items)
    }

    /// The owner restores the settings of `revision` and accepts the proposal that makes: the settings' revision
    /// then. The refusal's words come back where the restore or its acceptance is refused.
    pub fn restore_settings(&mut self, revision: u32) -> Result<u32, String> {
        let owner = self.owner();
        let reason = b"Return to the reviewed settings".as_slice().into();
        let restore = Op::Restore { revision, reason };
        let people::Outcome::Restored { proposal, .. } = self.try_act_as(owner, None, restore)? else {
            return Err("the restore made no proposal".to_owned());
        };
        let decide = Op::DecideProposal {
            proposer: people::Proposer::Party(owner.party),
            proposal,
            decision: people::ProposalDecision::Accept,
            running: Some(people::Running::Stays),
        };
        // A settings proposal is decided in the deployment's own project, which is project 0.
        self.try_act_as(owner, Some(people::DEPLOYMENT), decide)?;
        Ok(self.settings_revision())
    }
}
