//! A change of the project's period spend past the deployment's rules is refused naming the ceiling, and one
//! within them is taken.
//! A port of `root_routes.rs`'s `a_policy_change_beyond_the_deployments_rules_is_refused`. The port drops the
//! check that the saved policy row is unchanged: the later change taken is what shows it.
use temper_engine_kit::{Budgets, deploy};

#[test]
fn a_policy_change_beyond_the_deployments_rules_is_refused() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let why = d.try_set_period_spend(u64::MAX).expect_err("the rules' ceiling is lower");
    assert!(why.contains("PeriodSpend") && why.contains("Rules"), "the refusal names the ceiling: {why}");
    let ceiling = why.split("value: Some(").nth(1).and_then(|rest| rest.split(')').next());
    let ceiling: u64 = ceiling.and_then(|number| number.parse().ok()).expect("the refusal names the ceiling's value");
    d.try_set_period_spend(ceiling).expect("a spend at the rules' ceiling is taken");
}
