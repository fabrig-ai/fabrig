//! A proposal of landing rules changes nothing while it waits; accepted, it is the setting, and a withdrawn one
//! leaves the setting as it was.
//! A port of `settings/kinds.rs`'s `a_proposal_of_rules_is_kept_then_accepted`.
//!
//! The port drops the forge's rows beside each step: the proposal's slot and the change's.
use jig_domain_core::reads::{Answer, Read};
use jig_domain_core::settings::Setting;
use temper_engine_kit::{D, deploy, landing_rule_item};

const RULE: Setting = Setting::Application { kind: 1, scope: 0, number: 2 };

fn set(d: &mut D) -> bool {
    let revision = d.settings_revision();
    let read = Read::Setting { project: None, setting: RULE, revision, proposal: None };
    matches!(d.world().party_read(read), Answer::Setting(shown) if shown.application.is_some())
}

#[test]
fn a_proposal_of_rules_is_kept_then_accepted() {
    let mut d = deploy();
    let before = d.settings_revision();
    let proposal = d.propose_rules(vec![landing_rule_item(2, &[1])]);
    let proposal = d.propose_items(vec![landing_rule_item(2, &[2])]);
    assert_eq!((d.settings_revision(), set(&mut d)), (before, false), "a proposal changes no setting");
    let revision = d.accept_owned_proposal(proposal);
    assert_eq!((revision, set(&mut d)), (before + 1, true), "accepted, the rule is the setting");
    let withdrawn = d.propose_rules(vec![landing_rule_item(2, &[1, 2])]);
    let withdrawn = d.propose_items(vec![landing_rule_item(2, &[2, 4])]);
    d.withdraw_owned_proposal(withdrawn);
    assert_eq!(d.settings_revision(), revision, "a withdrawn proposal changes no setting");
}
