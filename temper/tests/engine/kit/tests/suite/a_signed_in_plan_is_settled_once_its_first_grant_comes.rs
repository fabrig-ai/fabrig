//! A person's accounts are not settled while a source they made awaits its first grant, and settle with it. A
//! port of the client world's `a_tools_connect_wait_settles_at_the_first_grant`; the wait that ends on that
//! flag is `temper-client-tools`' `account_conditions_complete_when_the_party_boolean_is_true`.
use temper_engine_kit::deploy;

const PROVIDER: u32 = 1;

#[test]
fn a_signed_in_plan_is_settled_once_its_first_grant_comes() {
    let mut d = deploy();
    let pat = d.sign_in_person("pat");
    assert!(d.accounts_of(pat).settled, "nothing is under way");
    let plan = d.sign_in_plan_awaiting_grant(pat, 41, PROVIDER);
    assert!(!d.accounts_of(pat).settled, "the plan made waits for its grant");
    d.grant_source(plan);
    assert!(d.accounts_of(pat).settled, "the grant settles it");
}
