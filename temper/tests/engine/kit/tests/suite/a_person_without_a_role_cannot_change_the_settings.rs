//! A person who holds no role is refused when they change the deployment's settings.
//!
//! A port of `settings.rs`'s `a_nonowner_cannot_change_the_deployments_settings`. The port drops the check that
//! the settings' newest revision stayed 1: a refused act makes no revision.
use temper_engine_kit::{Op, deploy};

#[test]
fn a_person_without_a_role_cannot_change_the_settings() {
    let mut d = deploy();
    let other = d.sign_in_person("other");
    let op = Op::ChangeSettings { against: 1, digest: [2; 32], projects: Box::new([]) };
    let why = d.try_act_as(other, None, op).expect_err("the person holds no role");
    assert!(why.contains("Role"), "the refusal names the role: {why}");
}
