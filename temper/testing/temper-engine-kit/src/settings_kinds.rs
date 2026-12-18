//! The deployment's application settings, the kinds the forge judges: an owner's landing rule, a charter number,
//! a value as an older client wrote it; the refusal that judged them, and a proposal of them the owner decides.
use crate::{D, TICKS};
use jig_domain_contract::ops::{Act, Actor, Op, Proposed as Asking};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::Carrying;
use jig_domain_core::settings::{Edit, Item, Proposed, Setting, Value};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::kinds;

/// A deployment landing rule, setting `number` of kind 1, for the pull requests of every branch under `forge`;
/// each of `gates` is a blocking gate of the rule, so a number twice is a gate twice.
#[must_use]
pub fn landing_rule_item(number: u32, gates: &[u32]) -> Item {
    let gate = |number| settings::RuleGate { number, blocking: true, freshness: forge::JudgeFreshness::Clean };
    let rule = settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: forge::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: gates.iter().copied().map(gate).collect(),
        approvals: Box::new([]),
    };
    kinds::item(1, 0, number, &settings::Value::Rule(rule))
}

/// The forge's charter number `number` (setting kind 3) set to the charter `charter`.
#[must_use]
pub fn charter_item(number: u32, charter: u32) -> Item {
    kinds::item(3, 0, number, &settings::Value::Charter(charter))
}

/// The setting `kind` of `scope` and `number`, as an older client writes its value: the bytes `value`.
#[must_use]
pub fn raw_application_item(kind: u32, scope: u32, number: u32, value: &[u8]) -> Item {
    Item { setting: Setting::Application { kind, scope, number }, edit: Edit::Set(Value::Application(value.into())) }
}

/// An application setting as the forge keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptSetting {
    /// Its value, none where it is not set.
    pub value: Option<settings::Value>,
    Item { setting: Setting::Application { kind, scope, number }, edit: Edit::Set(Value::Application(value.into())) }
}

impl D {
    /// The owner changes the settings by `items`, against the revision `against`, and waits for the outcome: the
    /// refusal comes back where the change was refused.
    pub fn try_change_settings(&mut self, against: u32, items: Vec<Item>) -> Result<(), String> {
        let (key, sign_in) = (self.next_key(), self.world.signed_in.expect("deployment owner signed in"));
        let before = self.world.web_replies.len();
        self.world.send(kinds::change(sign_in, against, key, items.into()));
        self.world.until(Until::Ready);
        self.run_until_quiet();
        match self.world.web_replies.get(before..).and_then(<[_]>::first) {
            Some(people::Reply::Outcome(people::Outcome::SettingsChanged { .. })) => Ok(()),
            other => Err(format!("{other:?}")),
        }
    }

    /// The owner changes the settings by `items` against the newest revision.
    pub fn change_settings(&mut self, items: Vec<Item>) {
        let against = self.settings_revision();
        if let Err(why) = self.try_change_settings(against, items) {
            panic!("the settings change was refused: {why}");
        }
    }

    /// The application setting `setting` as the forge keeps it now.
    ///
    /// # Panics
    /// Where `setting` is not an application setting.
    pub fn read_setting(&mut self, setting: Setting) -> KeptSetting {
        let Setting::Application { kind, scope, number } = setting else {
            panic!("{setting:?} is no application setting")
        };
        KeptSetting { value: self.world.root.forge().setting(kind, scope, number).map(|kept| kept.value.clone()) }
    }

    /// The words of the newest refusal the forge judged of a settings change, as the settings page shows them: the
    /// item's setting, then why.
    pub fn settings_refusal(&self) -> String {
        let refused = self.world.web_replies.iter().rev().find_map(|reply| match reply {
            people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                why: people::Why::Refusal(people::Refusal::Judged { setting, why, .. }),
                ..
            })) => Some(format!("{setting:?}: {}", String::from_utf8_lossy(why))),
            _ => None,
        });
        refused.expect("a settings change was refused by judgement")
    }

    /// The owner proposes `items` against the newest revision, as the settings page does: the proposal's number
    /// comes back and the settings are as they were.
    pub fn propose_rules(&mut self, items: Vec<Item>) -> u64 {
    pub fn propose_items(&mut self, items: Vec<Item>) -> u64 {
        let against = self.settings_revision();
        let key = self.next_key();
        let items: Box<[Item]> = items.into();
        let kinds = kinds::decoded(&items);
        let reason: Box<[u8]> = b"change the landing rules".as_slice().into();
        let carrying = Carrying::Proposed(Box::new(Proposed { against, items, reason: reason.clone() }));
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
                ApplicationScope::Deployment,
                Op::Propose { proposed: Asking::Settings { against, digest: [key; 32] }, reason, as_holder: false },
            )),
            carrying: Some(carrying),
            models: Box::new([]),
            kinds,
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, .. })) => {
                    let proposal = *proposal;
                    self.world.until(Until::Ready);
                    self.run_until_quiet();
                    return proposal;
                }
                Some(reply) => panic!("the proposal of settings got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the proposal of settings got no outcome");
    }

    /// The owner accepts their own settings proposal `proposal`: the revision it made comes back.
    pub fn accept_owned_proposal(&mut self, proposal: u64) -> u32 {
        let decision = people::ProposalDecision::Accept;
        let op = Op::DecideProposal {
            proposer: people::Proposer::Party(self.owner().party),
            proposal,
            decision,
            running: Some(people::Running::Stays),
        };
        self.decide_owned(op);
        self.settings_revision()
    }

    /// The owner withdraws their own settings proposal `proposal`: the settings are as they were.
    pub fn withdraw_owned_proposal(&mut self, proposal: u64) {
        self.decide_owned(Op::Withdraw { proposal });
    }

    fn decide_owned(&mut self, op: Op) {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        match self.act_in(sign_in, ApplicationScope::Project(people::DEPLOYMENT), op) {
            Ok(_) => self.run_until_quiet(),
            Err(why) => panic!("the owner's decision on their proposal was refused: {why}"),
        }
    }
}
