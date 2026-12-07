//! The root's live takes (temper/docs/design/protocol/configuration/limit-settings.md, 5.2).
use super::{admission, fixtures, item, reading};
use jig_domain_core::settings::Override;
use skein_lib::Queue;

const HOOK_CEILING: &[u8] = b"forge.hook_timeout_max_ms";
const COPY_CAP: &[u8] = b"forge.live_copies_per_person";
const RERUNS: &[u8] = b"checkout.rerun_processes";
const GOALS: &[u8] = b"live_goals";
// Stocks and goal sizing: limit-settings.md, 2.3. The lower hook ceiling rounds to 2 s.
const STOCK_HOOK_MS: u32 = 3_600_000;
const STOCK_COPIES: u16 = 16;
const LOWER_HOOK_MS: u32 = 1_500;
const HIGHER_HOOK_MS: u32 = 7_200_000;
const LOWER_COPIES: u16 = 8;
const HIGHER_COPIES: u16 = 24;
const STOCK_GOALS: u64 = 40;
const MORE_GOALS: u64 = 60;
// The stock checkout permits four processes. Exercise one on either side.
const LOWER_RERUNS: u32 = 3;
const HIGHER_RERUNS: u32 = 5;

fn commit(service: &mut crate::Service, values: Box<[Override]>) -> &crate::Engine {
    let engine = service.engine.as_mut().unwrap();
    let against = engine.domain.settings_revision();
    engine.step(admission::party(Box::new([admission::temper(values)]), false, against));
    fixtures::settle_root(service, &mut Queue::uncapped());
    service.engine.as_ref().unwrap()
}

fn assert_root_limits(engine: &crate::Engine, expected: &temper_engine_domain::Limits) {
    let state = engine.limits_in_force().unwrap();
    assert_eq!(&state.in_force.root, expected);
    assert_eq!(&engine.env.limits, expected);
    assert_eq!(engine.domain.inspection_limits(), expected);
    assert_eq!(engine.domain.forge().inspection_limits(), &expected.forge);
}

#[test]
fn durable_forge_caps_are_taken_in_both_directions() {
    let mut service = admission::owned_with_held(false);
    let before = service.engine.as_ref().unwrap().env.limits;
    for (name, value, hook_ms, copies) in [
        (HOOK_CEILING, u64::from(HIGHER_HOOK_MS), HIGHER_HOOK_MS, STOCK_COPIES),
        (HOOK_CEILING, u64::from(LOWER_HOOK_MS), LOWER_HOOK_MS, STOCK_COPIES),
        (COPY_CAP, u64::from(HIGHER_COPIES), STOCK_HOOK_MS, HIGHER_COPIES),
        (COPY_CAP, u64::from(LOWER_COPIES), STOCK_HOOK_MS, LOWER_COPIES),
    ] {
        let values = Box::new([item(name, value)]);
        let engine = commit(&mut service, values.clone());
        let state = engine.limits_in_force().unwrap();
        assert_eq!(state.temper_taken.as_ref(), values.as_slice());
        let mut expected = before;
        expected.forge.hook_timeout_max_ms = hook_ms;
        expected.forge.live_copies_per_person = copies;
        assert_root_limits(engine, &expected);
    }
}

#[test]
fn a_mixed_revision_takes_only_the_roots_live_figures() {
    let mut service = admission::owned_with_held(false);
    let mut expected = service.engine.as_ref().unwrap().env.limits;
    expected.forge.hook_timeout_max_ms = LOWER_HOOK_MS;
    expected.forge.live_copies_per_person = LOWER_COPIES;
    expected.rerun_processes = LOWER_RERUNS;
    expected.forge.rerun_processes = LOWER_RERUNS;
    let live = [
        item(RERUNS, u64::from(LOWER_RERUNS)),
        item(HOOK_CEILING, u64::from(LOWER_HOOK_MS)),
        item(COPY_CAP, u64::from(LOWER_COPIES)),
    ];
    let values = [live.as_slice(), &[item(GOALS, MORE_GOALS)]].concat().into_boxed_slice();
    let engine = commit(&mut service, values);
    assert_root_limits(engine, &expected);
    let state = engine.limits_in_force().unwrap();
    assert_eq!(state.temper_taken.as_ref(), live);
    for setting in &live {
        let row = reading::read_named(state, &setting.name);
        assert_eq!(row.in_force, Some(setting.value));
        assert!(!row.waiting);
    }
    let goals = reading::read_named(state, GOALS);
    assert_eq!(goals.setting.unwrap().value, MORE_GOALS);
    assert_eq!(goals.in_force, Some(STOCK_GOALS));
    assert!(goals.waiting);
}

#[test]
fn a_rerun_process_change_alone_reaches_the_root() {
    let mut service = admission::owned_with_held(false);
    let mut expected = service.engine.as_ref().unwrap().env.limits;
    for value in [HIGHER_RERUNS, LOWER_RERUNS] {
        expected.rerun_processes = value;
        expected.forge.rerun_processes = value;
        let engine = commit(&mut service, Box::new([item(RERUNS, u64::from(value))]));
        assert_root_limits(engine, &expected);
    }
}
