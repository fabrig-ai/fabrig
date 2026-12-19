//! Landing that waits for a person's approval on the forge: the rule an owner sets, and the review a forge user
//! gives a pull.
use crate::D;
use skein_fake_forge_domain::{self as fake, api as raw};
use temper_engine_domain as engine;
use temper_engine_domain_forge::{self as forge_top, settings};
use temper_engine_domain_world::kinds;

/// The seed project.
const PROJECT: u32 = 1;

/// A landing rule that asks one approval of the owner role, besides the agent reviews of the stock way, or the
/// same rule asking none.
fn rule(approvals: bool) -> settings::Value {
    settings::Value::Rule(settings::LandingRule {
        sets: Box::new([]),
        pattern: forge_top::GatePattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: forge_top::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: Box::new([settings::RuleGate {
            number: 1,
            blocking: true,
            freshness: forge_top::JudgeFreshness::Clean,
        }]),
        approvals: if approvals {
            Box::new([settings::RuleApproval { role: 0, people: 1, freshness: forge_top::JudgeFreshness::Clean }])
        } else {
            Box::new([])
        },
    })
}

impl D {
    /// The owner asks every landing of the project to wait for one owner's approval: whether the root took the
    /// rule. It refuses one no person can fulfill.
    pub fn require_an_owners_approval(&mut self) -> bool {
        self.set_the_owners_approval_rule(true)
    }

    /// The owner takes the approval out of the rule they set: the landings it held go on. Whether the root took it.
    pub fn stop_requiring_an_owners_approval(&mut self) -> bool {
        self.set_the_owners_approval_rule(false)
    }

    fn set_the_owners_approval_rule(&mut self, approvals: bool) -> bool {
        let owner = self.world.signed_in.expect("deployment owner signed in");
        let key = self.next_key();
        let revision = kinds::revision(&self.world.store.rows);
        let item = kinds::item(PROJECT, 0, 1, &rule(approvals));
        self.world.send(kinds::change(owner, revision, key, Box::new([item])));
        self.run_until_quiet();
        kinds::revision(&self.world.store.rows) == revision + 1
    }

    /// The forge user approves the pull of the home repository, and the deployment hears of it.
    pub fn approve(&mut self, pull: u64, user: u64) {
        let world = &mut self.world;
        fake::grant(&mut world.fake, b"org/repo", user, raw::Permission::Write);
        let review = raw::Write::Review {
            number: pull,
            verdict: Some(raw::Verdict::Approve),
            body: b"Looks good.".as_slice().into(),
        };
        assert!(matches!(world.external(user, raw::Op::Write(review)), raw::Answer::Reviewed(_)));
        let change = skein_forge::api::Change::Item(pull);
        let hint = skein_forge::api::Hint { repository: temper_engine_forge_world::REPO, change, key: None };
        world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
        self.run_until_quiet();
    }
}
