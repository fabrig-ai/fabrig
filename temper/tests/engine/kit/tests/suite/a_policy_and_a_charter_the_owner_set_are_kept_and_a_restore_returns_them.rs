//! An owner sets a policy and a charter in one settings change: a policy out of shape is refused and changes
//! nothing, the change is kept as a revision, a restore of the first revision returns both values, and the
//! settings keep it all across a restart.
//!
//! The engine's half of the world's `a_settings_file_sets_a_project_policy_through_ctl_proposed_shown_and_accepted`
//! and `each_kind_through_ctl_proposed_shown_accepted_and_restored`.
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use temper_engine_kit::deploy;

const POLICY: Setting = Setting::Policy(1);
const CHARTER: Setting = Setting::Charter(2);

fn set(setting: Setting, value: Value) -> Item {
    Item { setting, edit: Edit::Set(value) }
}

fn policy_spend(value: Option<Value>) -> u64 {
    let Some(Value::Policy(policy)) = value else { panic!("the deployment offers policy 1: {value:?}") };
    policy.policy.period_spend
}

fn instructions(value: Option<Value>) -> Box<[u8]> {
    let Some(Value::Charter(charter)) = value else { panic!("the deployment offers charter 2: {value:?}") };
    charter.policy.instructions.clone()
}

#[test]
fn a_policy_and_a_charter_the_owner_set_are_kept_and_a_restore_returns_them() {
    let mut d = deploy();
    let first = d.settings_revision();
    let Some(Value::Policy(mut policy)) = d.setting(POLICY).value else { panic!("policy 1") };
    let Some(Value::Charter(mut charter)) = d.setting(CHARTER).value else { panic!("charter 2") };
    let (spend, words) = (policy.policy.period_spend, charter.policy.instructions.clone());
    // Far below the roles' own spend the policy is out of shape, and the settings stay as they were.
    let mut halved = policy.clone();
    halved.policy.period_spend = spend / 2;
    let why = d.change_settings(vec![set(POLICY, Value::Policy(halved))]).expect_err("a policy out of shape");
    assert!(why.contains("Shape"), "the refusal names the fault: {why}");
    assert_eq!(d.settings_revision(), first);
    let lowered = spend - 1;
    policy.policy.period_spend = lowered;
    charter.policy.instructions = b"Follow the project's new policy.".as_slice().into();
    let both = vec![set(POLICY, Value::Policy(policy)), set(CHARTER, Value::Charter(charter))];
    assert_eq!(d.change_settings(both), Ok(first + 1));
    assert_eq!(policy_spend(d.setting(POLICY).value), lowered);
    assert_eq!(instructions(d.setting(CHARTER).value).as_ref(), b"Follow the project's new policy.");

    d.restart();
    assert_eq!(d.settings_revision(), first + 1, "the revision survives the restart");
    assert_eq!(policy_spend(d.setting(POLICY).value), lowered, "so does the value");

    assert_eq!(d.restore_settings(first), Ok(first + 2));
    assert_eq!(policy_spend(d.setting(POLICY).value), spend);
    assert_eq!(instructions(d.setting(CHARTER).value), words);
    // A restore is a revision of its own: the change that made the first one is still there to restore.
    assert_eq!(d.restore_settings(first + 1), Ok(first + 3));
    assert_eq!(policy_spend(d.setting(POLICY).value), lowered);
}
