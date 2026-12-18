//! The settings an owner changes and restores: a change of core values, what the settings then hold, and a
//! restore of an earlier revision that the owner accepts.
use crate::{D, TICKS};
use jig_domain_contract::ops::{Act as Acting, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings::{self as core_settings, Edit, Item, Setting, Value};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::kinds;

impl D {
    /// The newest revision of the deployment's settings.
    pub fn settings_revision(&self) -> u32 {
        kinds::revision(&self.world.store.rows)
    }

    /// The value the settings hold for `setting` at their newest revision, none where the deployment offers none.
    pub fn setting(&mut self, setting: Setting) -> Option<Value> {
        let revision = self.settings_revision();
        match self.world.party_read(Read::Setting { project: None, setting, revision, proposal: None }) {
            Answer::Setting(shown) => shown.value,
            _ => None,
        }
    }

    /// The owner sets `values` against the newest revision, as a settings file applied does: the new revision,
    /// or the refusal's words, which leave the revision as it was.
    pub fn change_settings(&mut self, values: Vec<(Setting, Value)>) -> Result<u32, String> {
        let items: Box<[Item]> =
            values.into_iter().map(|(setting, value)| Item { setting, edit: Edit::Set(value) }).collect();
        let against = self.settings_revision();
        let key = self.next_key();
        let before = self.world.web_replies.len();
        let change = Box::new(core_settings::Change { against, items, running: core_settings::Running::Stays });
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Deployment,
                Op::ChangeSettings {
                    against,
                    digest: [key; 32],
                    projects: core_settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::SettingsChanged { revision })) => {
                    let revision = *revision;
                    self.run_until_quiet();
                    return Ok(revision);
                }
                Some(reply) => return Err(format!("{reply:?}")),
                None => self.world.tick(),
            }
        }
        panic!("the settings change got no answer");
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
