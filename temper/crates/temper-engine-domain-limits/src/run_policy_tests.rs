use super::{Model, RunCharter, RunPolicy, run_policy_bytes};
use skein_lib::{Duration, len_u64};

// A one-hour, 64-turn policy with one model and no alternatives.
const TURNS: u32 = 64;
const TIME: Duration = Duration::from_secs(3_600);
const INSTRUCTIONS: &[u8] = b"Report the result.";
const MODEL_NAME: &[u8] = b"model";
const WINDOW: u32 = 8_192;
const OUTPUT: u32 = 1_024;
const PRICE_UNIT: u32 = 1_000;

fn policy() -> RunPolicy {
    RunPolicy {
        instructions: INSTRUCTIONS.into(),
        waiting: Duration::ZERO,
        resume: false,
        turns: TURNS,
        time: TIME,
        reserve_turns: 1,
        reserve_time: Duration::from_secs(10),
        model: Model {
            name: MODEL_NAME.into(),
            provider: 1,
            dialect: 1,
            endpoint: 1,
            window: WINDOW,
            output: OUTPUT,
            input_price: 1,
            cached_price: 1,
            output_price: 1,
            price_unit: PRICE_UNIT,
            ..Model::hole()
        },
        alternatives: Box::default(),
        subagents: None,
        later: None,
        inspect: false,
        modify: false,
        shell: false,
        agents: false,
        call_timeout: Duration::from_secs(60),
        tools: RunPolicy::EVERY_FAMILY,
    }
}

#[test]
fn run_bounds_do_not_change_the_policy_bytes() {
    // The carrier holds the bound fields inline; only these two strings are owned separately.
    const BYTES: usize = size_of::<RunCharter>() + INSTRUCTIONS.len() + MODEL_NAME.len();
    for (turns, time) in [(0, Duration::ZERO), (0, TIME), (TURNS, Duration::ZERO), (TURNS, TIME)] {
        let policy = RunPolicy { turns, time, ..policy() };
        assert_eq!(run_policy_bytes(&policy), Some(len_u64(BYTES)), "{turns} turns, {time:?}");
    }
}

#[test]
fn a_run_policy_requires_a_nonzero_call_timeout() {
    let policy = RunPolicy { call_timeout: Duration::ZERO, ..policy() };
    assert_eq!(run_policy_bytes(&policy), None);
}

#[test]
fn a_run_policy_requires_valid_main_and_alternative_models() {
    let policy = policy();
    let model = &policy.model;
    for (field, invalid) in [
        ("name", Model { name: Box::default(), ..model.clone() }),
        ("window", Model { window: 0, ..model.clone() }),
        ("output", Model { output: 0, ..model.clone() }),
        ("price unit", Model { price_unit: 0, ..model.clone() }),
    ] {
        let main = RunPolicy { model: invalid.clone(), ..policy.clone() };
        let alternative = RunPolicy { alternatives: Box::new([invalid]), ..policy.clone() };
        assert_eq!(run_policy_bytes(&main), None, "main model: {field}");
        assert_eq!(run_policy_bytes(&alternative), None, "alternative model: {field}");
    }
}
