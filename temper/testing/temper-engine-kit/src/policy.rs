//! The project's policy, as its owner reaches it.
use crate::D;
use crate::palette::HOME;
use jig_domain_contract::ops::Op;
use jig_domain_people as people;

impl D {
    /// The owner sets what the project may spend in a period, as its settings page does, and the wait for the
    /// outcome. The refusal's words come back where the deployment's rules do not allow it.
    pub fn try_set_period_spend(&mut self, spend: u64) -> Result<(), String> {
        let owner = self.owner();
        let change = people::PolicyChange::ProjectSpend { period_spend: spend };
        self.try_act_as(owner, Some(HOME), Op::ChangePolicy { change }).map(|_| ())
    }
}
