//! A person takes back a proposal they made: it is no longer pending, and no one may decide it.
use crate::palette::HOME;
use crate::{D, Person};
use jig_domain_contract::ops::Op;
use jig_domain_people as people;

impl D {
    /// The person withdraws their own pending proposal, as its page's Withdraw does. The refusal comes back
    /// where it is none, the proposal's number where it was withdrawn.
    pub fn withdraw_proposal(&mut self, person: Person, proposal: u64) -> Result<u64, String> {
        match self.try_act_as(person, Some(HOME), Op::Withdraw { proposal })? {
            people::Outcome::Withdrawn { proposal } => Ok(proposal),
            other => Err(format!("the proposal was not withdrawn: {other:?}")),
        }
    }
}
