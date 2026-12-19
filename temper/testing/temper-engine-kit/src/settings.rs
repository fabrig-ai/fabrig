//! The settings an owner restores, and what the settings hold: a restore of an earlier revision that the owner
//! accepts, and a setting as the settings show it.
use crate::{D, Decision};
use jig_domain_contract::ops::Op;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings::{Setting, Value};
use jig_domain_people as people;

/// A setting as the settings show it at their newest revision.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SettingShown {
    /// The value the settings hold, none where the deployment offers none.
    pub value: Option<Value>,
    /// Whether the setting is an application setting that is set.
    pub application: bool,
    /// The revision at which the setting last changed, nought where the settings do not show it.
    pub revision: u32,
}

impl D {
    /// What the settings show for `setting` at their newest revision.
    pub fn setting(&mut self, setting: Setting) -> SettingShown {
        let revision = self.settings_revision();
        match self.world.party_read(Read::Setting { project: None, setting, revision, proposal: None }) {
            Answer::Setting(shown) => {
                SettingShown { value: shown.value, application: shown.application.is_some(), revision: shown.revision }
            }
            _ => SettingShown { value: None, application: false, revision: 0 },
        }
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
        let proposer = people::Proposer::Party(owner.party);
        self.decide_settings(owner, proposer, proposal, Decision::Accept { moves: false })?;
        Ok(self.settings_revision())
    }
}
