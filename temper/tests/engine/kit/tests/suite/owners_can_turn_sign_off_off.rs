//! A project whose landing file turns sign-off off lands a change to its method in `.temper/` without asking its
//! owner.
//! A port of `temper_dir.rs`'s `owners_can_turn_off_sign_off_on_every_forge`.
//!
//! The port drops the loop over the forges' modes: the kit's one home forge lands the method with nothing in
//! Needs you and no signer on its page. That sign-off off holds on every forge kind is the step test
//! `hooks_and_method_land_unasked_with_sign_off_off`, which loops over them. The ask the default makes is the
//! story of `a_ci_edit_waits_for_its_owners_sign_off_then_lands` and the kept `default_sign_off_waits_on_every_forge`.
use temper_engine_kit::{Ask, CHANGE, deploy};

const LANDING: &[u8] = b"[landing]\nsign_off = false\n";
const WAYS: &str = "offer = ['pair']\n";
const PAIR: &str = "headline = 'Plan a change'\nstart = 'plan'\n[tasks.plan]\nexecutor = { agent = 'planner' }\n";
const PLANNER: &str = "+++\nsettings = 'implementer'\n+++\nPlan the change.\n";

#[test]
fn owners_can_turn_sign_off_off() {
    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", LANDING)]);
    let ask = Ask::words("Add the pair way")
        .file(".temper/ways.toml", WAYS)
        .file(".temper/ways/pair.toml", PAIR)
        .file(".temper/charters/planner.md", PLANNER);
    let change = d.work(&CHANGE, ask);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change landed unasked: {:?}", d.task(change).phase);
    assert_eq!(d.file(b"main", b".temper/ways.toml").as_deref(), Some(WAYS.as_bytes()));
    assert!(d.needs().is_empty(), "no one is asked");
    assert!(d.signed(change).is_empty(), "no one signed");
    d.close();
}
