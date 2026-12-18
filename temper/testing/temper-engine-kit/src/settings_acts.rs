//! An owner's settings as the settings page and Needs you offer them: a change of the deployment's settings, and
//! the acceptance or rejection of a proposal a run made.
use crate::{D, TICKS};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::reads::{Answer, Read, SettingDocument};
use jig_domain_core::settings::{self as core_settings, Item, Setting};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;

impl D {
    /// The newest revision of the deployment's settings.
    pub fn settings_revision(&self) -> u32 {
        kinds::revision(&self.world.store.rows)
    }

    /// The setting as the settings page shows it at its newest revision.
    pub fn read_setting(&mut self, setting: Setting) -> SettingDocument {
        let revision = self.settings_revision();
        match self.world.party_read(Read::Setting { project: None, setting, revision, proposal: None }) {
            Answer::Setting(document) => *document,
            other => panic!("the setting {setting:?} is not shown: {other:?}"),
        }
    }

    /// The owner changes the settings against the newest revision, as the settings page does, and the revision it
    /// made comes back.
    pub fn change_settings(&mut self, items: Vec<Item>) -> u32 {
        let against = self.settings_revision();
        match self.try_change_settings(against, items) {
            Ok(revision) => revision,
            Err(why) => panic!("the change of the settings was refused: {why}"),
        }
    }

    /// Like `change_settings`, but against the revision `against`, and where the owner's change is refused, the
    /// refusal's words come back in place of a panic.
    pub fn try_change_settings(&mut self, against: u32, items: Vec<Item>) -> Result<u32, String> {
        let key = self.next_key();
        let items: Box<[Item]> = items.into();
        let kinds = kinds::decoded(&items);
        let change = Box::new(core_settings::Change { against, items, running: core_settings::Running::Stays });
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
                ApplicationScope::Deployment,
                Op::ChangeSettings {
                    against,
                    digest: [key; 32],
                    projects: core_settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::SettingsChanged { revision })) => {
                    let revision = *revision;
                    self.world.until(Until::Ready);
                    self.run_until_quiet();
                    return Ok(revision);
                }
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(reply) => panic!("the change of the settings got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the change of the settings got no outcome");
    }

    /// The owner accepts the settings proposal `proposal` of the run `task`, as its card in Needs you lets them:
    /// the revision it made comes back.
    pub fn accept_settings_proposal(&mut self, task: u64, proposal: u64) -> u32 {
        let decision = people::ProposalDecision::Accept;
        let before = self.settings_revision();
        self.decide_settings_proposal(task, proposal, decision);
        let now = self.settings_revision();
        assert!(now > before, "the accepted proposal {proposal} of task {task} made no revision");
        now
    }

    /// The owner rejects the settings proposal `proposal` of the run `task`, in these words: nothing changes.
    pub fn reject_settings_proposal(&mut self, task: u64, proposal: u64, reason: &str) {
        let before = self.settings_revision();
        self.decide_settings_proposal(
            task,
            proposal,
            people::ProposalDecision::Reject { reason: reason.as_bytes().into() },
        );
        assert_eq!(
            self.settings_revision(),
            before,
            "the rejected proposal {proposal} of task {task} changed settings"
        );
    }

    fn decide_settings_proposal(&mut self, task: u64, proposal: u64, decision: people::ProposalDecision) {
        let running = matches!(decision, people::ProposalDecision::Accept).then_some(people::Running::Stays);
        let op = Op::DecideProposal { proposer: people::Proposer::Task(task), proposal, decision, running };
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let scope = ApplicationScope::Project(people::DEPLOYMENT);
        match self.act_in(sign_in, scope, op) {
            Ok(people::Outcome::ProposalDecided { .. }) => self.run_until_quiet(),
            other => panic!("the owner's decision on proposal {proposal} of task {task} got {other:?}"),
        }
    }
}
