//! End to end at the session child domain: the agent's sessions, their opener
//! and a fake provider's domain, talking through a domain world.

use smith_session_world::bytes;

use skein_fake_llm_domain::Config;
use skein_lib::{Duration, Time};
use smith_domain_session::llm::Failure;
use smith_domain_session::{Budget, Dimension, End, Limits, Spec, Yield};
use smith_domain_tools::{self as tools, Authority, Grants};
use smith_session_world::recorded;
use smith_session_world::{BUDGET, Count, Ended, Settings, Span, World, campaign_noisy, noisy, spec, submit_noisily};

const ITERATIONS: u32 = 100_000;

fn ended(world: &World, opener: u64) -> Ended {
    world.session(opener).ended.clone().expect("every session ends")
}

fn end(world: &World, opener: u64) -> End {
    ended(world, opener).end
}

fn turns(world: &World, opener: u64) -> u32 {
    ended(world, opener).turns
}

/// The yields of a session: why, and what the LLM said.
fn yields(world: &World, opener: u64) -> Vec<(Yield, &[u8])> {
    world.session(opener).yields.iter().map(|(stop, text)| (*stop, &**text)).collect()
}

/// The calm spec, with `budget`.
fn budgeted(budget: Budget) -> Spec {
    Spec { budget, ..spec(b"fix the build") }
}

/// Only shell operations use this world's delayed tool span. Timeout stories
/// grant that operation explicitly instead of depending on a random menu pick.
fn shell_only() -> Spec {
    let spec = spec(b"fix the build");
    let grants = Grants { inspect: false, modify: false, shell: true };
    Spec { authority: Authority { grants, ..spec.authority }, ..spec }
}

/// Two plain commands followed by a final answer. The shell-only grant also
/// offers job calls, so an IO race story cannot use that grant to draw commands.
fn plain_shell_world(settings: &Settings) -> World {
    use skein_fake_llm_domain::api::{Line, Script};
    use smith_session_world::fixture::{calls, says};
    const PLAIN_COMMAND_ROUNDS: usize = 2;
    const TURN_TOKENS: u64 = 8;
    let shell =
        calls(Box::new([Line::Call { name: bytes(b"shell"), arguments: bytes(br#"{"command":"ls"}"#) }]), TURN_TOKENS);
    let mut turns = vec![shell; PLAIN_COMMAND_ROUNDS];
    turns.push(says(Box::new([Line::Text { text: bytes(b"done") }]), TURN_TOKENS));
    World::with_scripts(
        *settings,
        Box::new([Script { pace: None, cue: bytes(b"You are a coding agent."), turns: turns.into() }]),
    )
}

fn out_of(spent: Dimension) -> End {
    End::Budget { spent }
}

#[test]
fn a_session_runs_its_tool_rounds_and_yields_with_the_providers_answer() {
    // Two successful tool rounds precede the answer.
    const TOOL_ROUNDS_SEED: u64 = 1;
    let mut world = World::new(Settings::calm(TOOL_ROUNDS_SEED));
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    // Two rounds of tool calls, then the answer; the opener closes it then.
    assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 3));
    let stats = world.stats();
    assert_eq!((stats.calls, stats.provider_calls, stats.results, stats.closes), (3, 3, 2, 1));
}

#[test]
fn noisy_gate_settings_stay_short_and_campaign_settings_draw_more_room() {
    let mut one_cell = false;
    let mut shell_only = false;
    for seed in 0..1000 {
        let gate = noisy(seed);
        assert_eq!(gate.agent.tools.jobs, 4, "seed {seed}");
        assert!(!gate.job_heavy, "seed {seed}: the gate grants all three families");
        assert!((1..=6).contains(&gate.agent.budget.turns), "seed {seed}: too many gate turns");
        assert!(gate.provider.tool_rounds <= 5, "seed {seed}: too many gate tool rounds");
        assert_eq!(gate.serving, Span::millis(10, 3_000), "seed {seed}: gate delegation latency");

        let campaign = campaign_noisy(seed);
        assert_eq!(campaign, campaign_noisy(seed), "seed {seed}: the campaign settings replay");
        one_cell |= campaign.agent.tools.jobs == 1;
        shell_only |= campaign.job_heavy;
    }
    assert!(one_cell, "some campaign worlds have one cell");
    assert!(shell_only, "some campaign worlds grant only shell and job");
}

#[test]
fn an_opener_does_not_nudge_a_session_whose_kit_is_closing() {
    const CLOSING_KIT_SEED: u64 = 65_939;
    let settings = noisy(CLOSING_KIT_SEED);
    let mut world = World::new(settings);
    submit_noisily(&mut world, &settings, CLOSING_KIT_SEED);
    world.run(ITERATIONS);
    assert!(
        world
            .sessions()
            .any(|(opener, session)| !session.yields.is_empty() && end(&world, opener) == out_of(Dimension::Time))
    );
}

#[test]
fn a_nudged_session_goes_on_until_its_opener_closes_it() {
    // Each of the three messages gets two successful tool rounds.
    const NUDGED_ROUNDS_SEED: u64 = 7;
    let calm = Settings::calm(NUDGED_ROUNDS_SEED);
    let mut world = World::new(Settings { nudges: Count { min: 2, max: 2 }, ..calm });
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    // Each message, the first and both nudges, gets two rounds of tools and an
    // answer.
    assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..]); 3]);
    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 9));
    let stats = world.stats();
    assert_eq!((stats.continues, stats.results, stats.closes), (2, 6, 1));
}

#[test]
fn malformed_calls_are_answered_with_their_problem_and_the_conversation_goes_on() {
    // Multiple malformed calls are answered without tool effects.
    const MALFORMED_BATCH_SEED: u64 = 6;
    let calm = Settings::calm(MALFORMED_BATCH_SEED);
    let settings = Settings { provider: Config { malformed: 1000, calls_per_answer: 3, ..calm.provider }, ..calm };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    // Every call is malformed: none runs, and each gets an answer, or the
    // provider would refuse the next query.
    assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
    assert_eq!((world.stats().ops, world.stats().results), (0, 0));
    let told = world.told();
    assert!(told.invalid_calls >= 2 && told.invalid_calls == told.calls, "{told:?}");
}

/// The world checks every batch as it starts: no more reads at once than
/// the limits allow, a write alone, and the results back in call order.
#[test]
fn reads_in_one_answer_run_side_by_side_and_writes_alone() {
    use skein_fake_llm_domain::api::{Line, Script};

    let calm = Settings::calm(19);
    let settings = Settings {
        agent: Limits { parallel_tools: 3, ..calm.agent },
        provider: Config { calls_per_answer: 6, tool_rounds: 4, ..calm.provider },
        ..calm
    };
    let scripted_call = |name: &[u8], arguments: &[u8]| Line::Call { name: name.into(), arguments: arguments.into() };
    let lines = [
        scripted_call(b"read", br#"{"path":"src/lib.rs"}"#),
        scripted_call(b"read", br#"{"path":"README.md"}"#),
        scripted_call(b"list", br#"{"path":"docs"}"#),
        scripted_call(b"write", br#"{"path":"src/lib.rs","content":"src/lib.rs: rewritten"}"#),
        scripted_call(b"read", br#"{"path":"src/lib.rs"}"#),
        scripted_call(b"write", br#"{"path":"README.md","content":"README.md: rewritten"}"#),
    ];
    let turn = smith_session_world::fixture::calls(lines.into(), 48);
    let script = Script { pace: None, cue: bytes(b"You are a coding agent."), turns: vec![turn; 4].into() };
    let mut world = World::with_scripts(settings, Box::new([script]));
    let openers: Vec<u64> = (0..4).map(|_| world.submit(Time::ZERO, spec(b"fix the build"))).collect();
    world.run(ITERATIONS);

    for opener in openers {
        assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 5));
    }
    let told = world.told();
    assert_eq!(world.stats().results, told.calls, "each call's result went back, what comes of that call");
    assert_eq!(world.stats().most_parallel, 3, "reads ran as many at once as the limits allow");
}

#[test]
fn sessions_run_side_by_side_and_opens_beyond_the_slots_are_refused() {
    // Both admitted sessions finish while three opens are refused.
    const OVERLAPPING_OPENS_SEED: u64 = 3;
    let calm = Settings::calm(OVERLAPPING_OPENS_SEED);
    let mut world = World::new(Settings { agent: Limits { sessions: 2, ..calm.agent }, ..calm });
    let openers: Vec<u64> = (0..5).map(|_| world.submit(Time::ZERO, spec(b"refactor"))).collect();
    world.run(ITERATIONS);

    let mut busy = 0;
    for opener in openers {
        if end(&world, opener) == End::Busy {
            busy += 1;
            assert!(world.session(opener).session.is_none(), "a refused session never opens");
        } else {
            assert_eq!(end(&world, opener), End::Closed, "the sessions run to their answer");
            assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
        }
    }
    assert_eq!(busy, 3);
}

#[test]
fn transient_failures_are_retried_until_calls_succeed() {
    // Transient failures precede successful completions.
    const RETRIED_CALLS_SEED: u64 = 4;
    let calm = Settings::calm(RETRIED_CALLS_SEED);
    let settings = Settings {
        agent: Limits { retries: 10, ..calm.agent },
        provider: Config { overloaded: 200, rate_limited: 100, ..calm.provider },
        ..calm
    };
    let mut world = World::new(settings);
    let openers: Vec<u64> = (0..4).map(|_| world.submit(Time::ZERO, spec(b"add a test"))).collect();
    world.run(ITERATIONS);

    for &opener in &openers {
        assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
        assert_eq!(end(&world, opener), End::Closed);
    }
    let completions: u32 = openers.iter().map(|&opener| turns(&world, opener)).sum();
    assert!(world.stats().provider_calls > completions, "some calls were retried");
}

#[test]
fn a_session_fails_once_its_retries_run_out() {
    let calm = Settings::calm(5);
    let settings = Settings { provider: Config { overloaded: 1000, ..calm.provider }, ..calm };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    assert_eq!(
        end(&world, opener),
        End::Failed {
            detail: Box::default(),
            failure: Failure::Overloaded,
            evidence: smith_domain_session::llm::Evidence::Unknown,
            attempts: calm.agent.retries + 1
        }
    );
    assert_eq!(world.stats().calls, calm.agent.retries + 1);
}

#[test]
fn calls_slower_than_their_timeout_time_out_and_their_late_answers_are_dropped() {
    // Every attempt answers after its head deadline.
    const HEAD_TIMEOUT_SEED: u64 = 6;
    let calm = Settings::calm(HEAD_TIMEOUT_SEED);
    let settings = Settings {
        agent: Limits { retries: 2, ..calm.agent },
        provider: Config {
            latency_min: Duration::from_secs(10),
            latency_max: Duration::from_secs(10),
            ..calm.provider
        },
        ..calm
    };
    let mut world = World::new(settings);
    let opener = world.submit(
        Time::ZERO,
        Spec {
            affinity: smith_domain_session::llm::Affinity { key: [0; 16], thread: 0 },
            protocol_allowance: 0,
            progress: smith_domain_session::Progress { head: Duration::from_secs(1), idle: Duration::from_secs(1) },
            ..spec(b"fix the build")
        },
    );
    world.run(ITERATIONS);

    assert_eq!(
        end(&world, opener),
        End::Failed {
            detail: Box::default(),
            failure: Failure::TimedOut { phase: smith_domain_session::llm::CompletionPhase::Head },
            evidence: smith_domain_session::llm::Evidence::Unknown,
            attempts: 3
        }
    );
    let stats = world.stats();
    assert_eq!((stats.calls, stats.timeouts, stats.late_answers), (3, 3, 3));
}

#[test]
fn a_session_out_of_time_ends_once_at_the_whole_call_deadline() {
    // The whole-call deadline expires before the answer returns.
    const CALL_DEADLINE_SEED: u64 = 7;
    let calm = Settings::calm(CALL_DEADLINE_SEED);
    let settings = Settings {
        provider: Config {
            latency_min: Duration::from_secs(30),
            latency_max: Duration::from_secs(30),
            ..calm.provider
        },
        ..calm
    };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, budgeted(Budget { time: Duration::from_secs(10), ..BUDGET }));
    world.run(ITERATIONS);

    assert_eq!(end(&world, opener), out_of(Dimension::Time));
    let stats = world.stats();
    assert_eq!((stats.timeouts, stats.late_answers, stats.cancels), (1, 1, 0));
}

#[test]
fn a_session_out_of_time_cancels_its_tool_in_flight() {
    let calm = Settings::calm(9);
    let mut world = plain_shell_world(&Settings { tool: Span::millis(60_000, 60_000), ..calm });
    let request = Spec { budget: Budget { time: Duration::from_secs(10), ..BUDGET }, ..shell_only() };
    let opener = world.submit(Time::ZERO, request);
    world.run(ITERATIONS);

    assert_eq!((end(&world, opener), turns(&world, opener)), (out_of(Dimension::Time), 1));
    assert_eq!(world.stats().op_cancels, 1);
}

#[test]
fn a_session_left_yielded_runs_out_of_time_and_its_openers_late_close_is_dropped() {
    // The session yields done before its time budget expires.
    const YIELDED_DEADLINE_SEED: u64 = 9;
    let calm = Settings::calm(YIELDED_DEADLINE_SEED);
    let mut world = World::new(Settings { think: Span::millis(3_600_000, 3_600_000), ..calm });
    let opener = world.submit(Time::ZERO, budgeted(Budget { time: Duration::from_secs(60), ..BUDGET }));
    world.run(ITERATIONS);

    assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
    assert_eq!(end(&world, opener), out_of(Dimension::Time));
    let stats = world.stats();
    assert_eq!((stats.closes, stats.stale), (1, 1));
}

#[test]
fn an_opener_that_closes_a_calling_session_has_its_call_cancelled() {
    // The opener closes before any turn counts.
    const CALL_CANCELLED_SEED: u64 = 10;
    let calm = Settings::calm(CALL_CANCELLED_SEED);
    let settings = Settings { abandon: 1000, abandon_after: Span::millis(0, 0), ..calm };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 0));
    assert_eq!(yields(&world, opener).len(), 0);
    let stats = world.stats();
    assert_eq!((stats.cancels, stats.late_answers), (1, 1));
}

#[test]
fn an_opener_that_closes_a_tooling_session_has_its_tool_cancelled() {
    let calm = Settings::calm(11);
    let settings = Settings {
        tool: Span::millis(60_000, 60_000),
        abandon: 1000,
        abandon_after: Span::millis(10_000, 10_000),
        ..calm
    };
    let mut world = plain_shell_world(&settings);
    let opener = world.submit(Time::ZERO, shell_only());
    world.run(ITERATIONS);

    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 1));
    assert_eq!(world.stats().op_cancels, 1);
}

#[test]
fn a_tool_call_that_runs_out_of_time_goes_back_to_the_llm_and_the_conversation_goes_on() {
    let calm = Settings::calm(21);
    let settings = Settings {
        agent: Limits {
            tools: smith_domain_tools::Limits { tool_deadline: Duration::from_secs(1), ..calm.agent.tools },
            ..calm.agent
        },
        tool: Span::millis(5_000, 5_000),
        ..calm
    };
    let mut world = plain_shell_world(&settings);
    let opener = world.submit(Time::ZERO, shell_only());
    world.run(ITERATIONS);

    assert_eq!(yields(&world, opener), [(Yield::Done, &b"done"[..])]);
    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 3));
    let stats = world.stats();
    assert_eq!((stats.results, stats.op_timeouts, stats.op_cancels), (2, 2, 0));
}

#[test]
fn a_call_that_wins_its_race_with_a_cancel_still_ends_the_session_and_counts() {
    // One completion wins the cancel race and is charged.
    const ANSWER_WINS_SEED: u64 = 21;
    let calm = Settings::calm(ANSWER_WINS_SEED);
    let settings = Settings { abandon: 1000, abandon_after: Span::millis(0, 0), cancels_lost: 1000, ..calm };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    // The answer came all the same: its tokens count, and nothing yields.
    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 1));
    assert_eq!(yields(&world, opener).len(), 0);
    let stats = world.stats();
    assert_eq!((stats.cancels_lost, stats.answered_after_cancel, stats.cancels), (1, 1, 0));
}

#[test]
fn a_tool_run_that_wins_its_race_with_a_cancel_still_ends_the_session() {
    let calm = Settings::calm(22);
    let settings = Settings {
        tool: Span::millis(30_000, 30_000),
        abandon: 1000,
        abandon_after: Span::millis(10_000, 10_000),
        cancels_lost: 1000,
        ..calm
    };
    let mut world = plain_shell_world(&settings);
    let opener = world.submit(Time::ZERO, shell_only());
    world.run(ITERATIONS);

    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 1));
    let stats = world.stats();
    assert_eq!((stats.op_cancels_lost, stats.done_after_cancel, stats.op_cancels), (1, 1, 0));
}

/// A spec that grants no tools of the session's own, so that the LLM calls
/// only those the opener serves.
fn served_only() -> Spec {
    let spec = spec(b"fix the build");
    let grants = Grants { inspect: false, modify: false, shell: false };
    Spec { authority: Authority { grants, ..spec.authority }, ..spec }
}

#[test]
fn a_finish_is_refused_once_then_accepted_and_the_opener_closes_the_session() {
    // A refused finish is followed by an accepted one.
    const FINISH_RETRIED_SEED: u64 = 23;
    let calm = Settings::calm(FINISH_RETRIED_SEED);
    let settings = Settings { serve: 1000, provider: Config { tool_rounds: 20, ..calm.provider }, ..calm };
    let mut world = World::new(settings);
    let opener = world.submit(Time::ZERO, served_only());
    world.run(ITERATIONS);

    assert_eq!(end(&world, opener), End::Closed);
    let stats = world.stats();
    assert_eq!((stats.finishes_refused, stats.finishes_accepted), (1, 1));
    assert!(stats.delegates >= 2 && stats.ops == 0 && stats.results == 0, "{stats:?}");
}

#[test]
fn an_answer_races_its_withdraw() {
    // The opener closes while a delegated answer is in flight.
    const WITHDRAWAL_RACE_SEED: u64 = 24;
    for (lost, withdrawn, answered) in [(1000, 0, 1), (0, 1, 0)] {
        let calm = Settings::calm(WITHDRAWAL_RACE_SEED);
        let settings = Settings {
            serve: 1000,
            serving: Span::millis(30_000, 30_000),
            abandon: 1000,
            abandon_after: Span::millis(5_000, 5_000),
            cancels_lost: lost,
            ..calm
        };
        let mut world = World::new(settings);
        let opener = world.submit(Time::ZERO, served_only());
        world.run(ITERATIONS);

        assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 1));
        let stats = world.stats();
        assert_eq!((stats.withdraws, stats.answered_after_withdraw), (withdrawn, answered));
    }
}

/// A close and a run's end that come at the same instant, the close first:
/// the cancel the close sends goes out after the run has ended, and loses.
#[test]
fn a_cancel_sent_after_its_run_ended_in_the_same_iteration_is_a_lost_race() {
    let mut crossed = 0;
    for seed in 0..40 {
        let calm = Settings::calm(seed);
        let settings = Settings {
            granule: Duration::from_secs(5),
            tool: Span::millis(1, 10_000),
            serve: 500,
            serving: Span::millis(1, 10_000),
            abandon: 1000,
            abandon_after: Span::millis(0, 30_000),
            ..calm
        };
        let mut world = World::new(settings);
        for _ in 0..3 {
            world.submit(Time::ZERO, spec(b"fix the build"));
        }
        world.run(ITERATIONS);
        crossed += world.stats().cancels_crossed;
    }
    assert!(crossed > 0, "some cancels crossed the end of their run");
}

#[test]
fn the_turn_budget_ends_a_session_that_keeps_calling_tools() {
    // Every completion calls a tool until the turn budget is spent.
    const TURN_BUDGET_SEED: u64 = 1;
    let calm = Settings::calm(TURN_BUDGET_SEED);
    let mut world = World::new(Settings { provider: Config { tool_rounds: 100, ..calm.provider }, ..calm });
    let opener = world.submit(Time::ZERO, budgeted(Budget { turns: 3, ..BUDGET }));
    world.run(ITERATIONS);

    // The tools of the last turn run; their results do not go back.
    assert_eq!((end(&world, opener), turns(&world, opener)), (out_of(Dimension::Turns), 3));
    let told = world.told();
    assert_eq!((world.stats().results, told.calls, told.tools_answered), (2, 3, 3));
}

#[test]
fn the_output_budget_cuts_the_last_answer_short_and_ends_the_session() {
    // Two tool calls leave only enough output for a truncated answer.
    const OUTPUT_BUDGET_SEED: u64 = 15;
    let calm = Settings::calm(OUTPUT_BUDGET_SEED);
    let settings =
        Settings { provider: Config { answer_tokens: 50, ..calm.provider }, nudges: Count { min: 5, max: 5 }, ..calm };
    let mut world = World::new(settings);
    // Two tool calls take eight tokens each; the answer gets at most four, and
    // the nudges whatever is left.
    let opener = world.submit(Time::ZERO, budgeted(Budget { output: 20, ..BUDGET }));
    world.run(ITERATIONS);

    assert_eq!(end(&world, opener), out_of(Dimension::Output));
    assert_eq!(yields(&world, opener).last(), Some(&(Yield::Truncated, &b"do"[..])));
    assert_eq!(world.session(opener).usage.output_tokens, Some(20), "no more than the budget");
}

#[test]
fn the_token_budgets_end_a_session_after_the_turn_that_uses_them_up() {
    // Both cache budgets last more than a turn, then run out.
    const CACHE_BUDGET_SEED: u64 = 16;
    let calm = Settings::calm(CACHE_BUDGET_SEED);
    let settings = Settings { nudges: Count { min: 100, max: 100 }, ..calm };
    let budgets = [
        (Budget { cache_read: 100, ..BUDGET }, Dimension::CacheRead),
        (Budget { cache_write: 128, ..BUDGET }, Dimension::CacheWrite),
    ];
    for (budget, spent) in budgets {
        let mut world = World::new(settings);
        let opener = world.submit(Time::ZERO, budgeted(budget));
        world.run(ITERATIONS);
        assert_eq!(end(&world, opener), out_of(spent), "{budget:?}");
        assert!(turns(&world, opener) > 1, "{budget:?} pays for some turns");
    }
    // The shared fake caches its fresh input; this typed peer explicitly reports
    // ordinary input so the separate Input ceiling is still observed outside.
    let mut world = recorded::Scripted::new(16);
    let mut opening = recorded::opening(None, 100);
    opening.spec.budget.input = 30;
    opening.prices =
        smith_domain_session::record::Prices { input: 0, cached: 0, cache_write: None, output: 0, unit: 1 };
    world.open(opening);
    for _ in 0..3 {
        world.complete(
            Box::new([smith_domain_session::llm::Block::Text { text: bytes(b"input-priced answer"), replay: None }]),
            smith_domain_session::llm::Stop::EndTurn,
            smith_domain_session::llm::Usage { input_tokens: Some(11), ..smith_domain_session::llm::Usage::ZERO },
        );
        world.step(smith_domain_session::Event::Continue {
            session: world.session.expect("yielded"),
            content: bytes(b"go on"),
        });
    }
    assert_eq!(world.end, Some(out_of(Dimension::Input)));
    assert_eq!(world.used.len(), 3);
    world.close();
}

#[test]
fn a_spec_that_asks_for_more_than_the_limits_is_refused() {
    let mut world = World::new(Settings::calm(17));
    let opener = world.submit(Time::ZERO, budgeted(Budget { turns: BUDGET.turns + 1, ..BUDGET }));
    world.run(ITERATIONS);
    assert_eq!(end(&world, opener), End::Invalid);
}

#[test]
fn a_seed_replays_to_the_same_run() {
    // Two noisy cases with nontrivial, distinct traces.
    const REPLAYED_SEED: u64 = 13;
    const OTHER_SEED: u64 = 14;
    let trace = skein_world::domain::assert_replays(REPLAYED_SEED, OTHER_SEED, |seed| {
        let settings = noisy(seed);
        let mut world = World::new(settings);
        submit_noisily(&mut world, &settings, seed);
        world.run(ITERATIONS);
        (world.trace().to_vec(), (world.stats(), world.now()))
    });
    assert!(trace.len() > 20, "the run did something");
}

/// Every native observation survives with no session fact allowance.
#[test]
fn observations_are_lossless_without_a_session_fact_allowance() {
    // Sessions make calls and settle under noisy settings.
    const OBSERVED_SEED: u64 = 7;
    let run = || {
        let settings = noisy(OBSERVED_SEED);
        let mut world = World::new(settings);
        submit_noisily(&mut world, &settings, OBSERVED_SEED);
        world.run(ITERATIONS);
        (world.stats(), world.told(), world.trace().to_vec())
    };
    let normal = run();
    assert!(normal.1.ended > 0 && normal.0.calls > 0, "seed {OBSERVED_SEED}: calls settled");
    assert_eq!(normal, run(), "seed {OBSERVED_SEED}: complete observations and request order survive");
}

#[test]
fn a_yielded_call_tail_becomes_not_run_only_after_the_continue() {
    // The truncated answer retains a call across a yield.
    const YIELDED_TAIL_SEED: u64 = 13;
    use smith_domain_session::llm::{Block, Returned};
    let calm = Settings::calm(YIELDED_TAIL_SEED);
    let mut world = World::new(Settings { nudges: Count { min: 1, max: 1 }, ..calm });
    let opener = world.submit(Time::ZERO, Spec { output: 4, ..spec(b"fix the build") });
    world.run(ITERATIONS);
    let records = &world.session(opener).records;
    assert_eq!(records.len(), 2, "the nudge accepted two truncated provider completions");
    let pending = records[0]
        .messages
        .iter()
        .flat_map(|message| message.content.iter())
        .find_map(|block| {
            if let Block::ToolCall(smith_domain_session::llm::ToolCall { id, .. }) = block { Some(id) } else { None }
        })
        .expect("the truncated provider payload retained its unanswered call");
    assert!(
        !records[0]
            .messages
            .iter()
            .flat_map(|message| message.content.iter())
            .any(|block| matches!(block, Block::ToolResult { id, .. } if id == pending)),
        "yielding cannot invent a result without Continue"
    );
    assert!(
        matches!(&records[1].messages[0].content[0], Block::ToolResult {
        id, result: Returned::NotRun { why: smith_domain_session::llm::NotRun::Stopped },
    } if id == pending),
        "the Continue carries exact NotRun before the waking assistant"
    );
    assert_eq!(
        (world.stats().ops, world.stats().delegates, world.stats().continues),
        (0, 0, 1),
        "the yielded call had no effect and exactly one continuation"
    );
}

#[test]
fn a_failed_sessions_end_carries_its_last_detail() {
    use smith_domain_session::{self as session, llm};
    let mut world = recorded::Scripted::new(6812);
    world.open(recorded::opening(None, u64::MAX));
    world.step(session::Event::Failed {
        retry_ok: true,
        owner: world.completing.expect("provider request"),
        failure: llm::Failure::Invalid,
        evidence: llm::Evidence::Response { status: Some(400) },
        detail: bytes(b"private provider diagnostic"),
    });
    assert_eq!(world.detail.as_ref(), b"private provider diagnostic");
    assert!(matches!(world.end, Some(session::End::Failed { failure: llm::Failure::Invalid, .. })));
    assert_eq!(world.prompts.len(), 1);
    assert!(world.prompts.iter().all(|prompt| prompt.messages.iter().all(|message| {
        message.content.iter().all(|block| match block {
            llm::Block::Text { text, .. } => skein_lib::bytes::find(text, b"private provider diagnostic").is_none(),
            llm::Block::Opaque { .. }
            | llm::Block::Refusal { .. }
            | llm::Block::ToolCall(_)
            | llm::Block::ToolResult { .. } => true,
        })
    })));
    world.close();
}

#[test]
fn a_later_failure_replaces_the_kept_detail() {
    use smith_domain_session::{self as session, llm};
    let mut world = recorded::Scripted::new(6813);
    world.open(recorded::opening(None, u64::MAX));
    world.step(session::Event::Failed {
        retry_ok: true,
        owner: world.completing.expect("first provider request"),
        failure: llm::Failure::Overloaded,
        evidence: llm::Evidence::Response { status: Some(503) },
        detail: bytes(b"first private diagnostic"),
    });
    world.fire();
    world.step(session::Event::Failed {
        retry_ok: true,
        owner: world.completing.expect("second provider request"),
        failure: llm::Failure::Invalid,
        evidence: llm::Evidence::Response { status: Some(400) },
        detail: bytes(b"last private diagnostic"),
    });
    assert_eq!(world.detail.as_ref(), b"last private diagnostic");
    world.close();
}

#[test]
fn no_prompt_holds_a_kept_detail() {
    use smith_domain_session::{self as session, llm};
    let mut world = recorded::Scripted::new(6814);
    world.open(recorded::opening(None, u64::MAX));
    world.step(session::Event::Failed {
        retry_ok: true,
        owner: world.completing.expect("first provider request"),
        failure: llm::Failure::Overloaded,
        evidence: llm::Evidence::Response { status: Some(503) },
        detail: bytes(b"private provider diagnostic"),
    });
    world.fire();
    assert_eq!(world.prompts.len(), 2);
    assert!(world.prompts.iter().all(|prompt| prompt.messages.iter().all(|message| {
        message.content.iter().all(|block| match block {
            llm::Block::Text { text, .. } => skein_lib::bytes::find(text, b"private provider diagnostic").is_none(),
            llm::Block::Opaque { .. }
            | llm::Block::Refusal { .. }
            | llm::Block::ToolCall(_)
            | llm::Block::ToolResult { .. } => true,
        })
    })));
    world.close();
}

#[test]
fn more_adjacent_reads_than_parallel_tools_run_in_the_next_batch() {
    use skein_fake_llm_domain::api::{Line, Script};

    let calm = Settings::calm(119);
    let settings = Settings {
        agent: Limits { parallel_tools: 2, ..calm.agent },
        provider: Config { calls_per_answer: 5, tool_rounds: 1, ..calm.provider },
        ..calm
    };
    let line = Line::Call { name: bytes(b"read"), arguments: br#"{"path":"src/lib.rs"}"#.as_slice().into() };
    let turn = smith_session_world::fixture::calls(vec![line; 5].into(), 40);
    let script = Script { pace: None, cue: bytes(b"You are a coding agent."), turns: Box::new([turn]) };
    let mut world = World::with_scripts(settings, Box::new([script]));
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);

    assert_eq!((end(&world, opener), turns(&world, opener)), (End::Closed, 2));
    assert_eq!(world.stats().most_parallel, 2, "reads respect the configured batch width");
    assert_eq!(world.stats().results, 5, "every read waits for its batch and answers");
}

#[test]
fn the_worlds_provider_counts_blocks_at_their_drawn_ratios() {
    let calm = Settings::calm(104);
    let mut world = World::new(Settings { provider: Config { tool_rounds: 0, ..calm.provider }, ..calm });
    let opener = world.submit(Time::ZERO, spec(b"fix the build"));
    world.run(ITERATIONS);
    let session = world.session(opener);
    let measured = &session.measures[0];
    let draws: Vec<_> = measured.blocks.iter().map(|block| (block.counted, block.rendered, block.ratio)).collect();
    assert_eq!(draws, [(23, 108, 3), (13, 14, 4)]);
    // ceil(108 / 3) + ceil(14 / 4), counted independently for the two blocks.
    assert_eq!(measured.input, 40);
    assert_eq!(session.records[0].usage.cache_write_tokens, Some(40));
    assert_eq!(session.records[0].usage.input_tokens, Some(0));
    assert_eq!(session.records[0].usage.cache_read_tokens, Some(0));
}

#[test]
fn a_guarded_request_past_the_line_is_refused_by_the_world() {
    // The guard refuses one drawn request before it is sent.
    const GUARD_REFUSAL_SEED: u64 = 104;
    const LINE: u64 = 200;
    const DRAWN_NEW_PART: u64 = 741;
    let mut world = World::new(Settings::calm(GUARD_REFUSAL_SEED));
    let opener = world.submit(Time::ZERO, Spec { line: LINE, ..spec(b"fix the build") });
    world.run(ITERATIONS);
    let measures = &world.session(opener).measures;
    let refused: Vec<_> = measures.iter().filter(|prompt| !prompt.sent).collect();
    assert_eq!(refused.len(), 1);
    for prompt in refused {
        let guard = prompt.guard.expect("the guard refused this request");
        assert!(guard.last_prompt + prompt.new_part > LINE);
    }
    assert_eq!((world.stats().calls, world.stats().provider_calls), (3, 2));
    assert_eq!(measures[1].new_part, DRAWN_NEW_PART);
    assert_eq!(measures[1].guard.expect("guarded request").last_prompt, 40);
}

fn batched_change(old: &str) -> (World, u64) {
    use skein_fake_llm_domain::api::{Line, Script};
    const SCRIPT_CALLS: u32 = 6;
    const TURN_TOKENS: u64 = 48;
    let scripted_call = |name: &[u8], arguments: &[u8]| Line::Call { name: name.into(), arguments: arguments.into() };
    let second = format!(r#"{{"path":"README.md","edits":[{{"old":"{old}","new":"hi"}}]}}"#);
    let lines = vec![
        scripted_call(b"edit", br#"{"path":"src/lib.rs","edits":[{"old":"42","new":"43"}]}"#),
        scripted_call(b"edit", second.as_bytes()),
        scripted_call(b"write", br#"{"path":"notes.md","content":"notes.md: written"}"#),
        scripted_call(b"shell", br#"{"command":"cargo test"}"#),
        scripted_call(b"read", br#"{"path":"README.md"}"#),
    ];
    let calm = Settings::calm(819);
    let settings = Settings { provider: Config { calls_per_answer: SCRIPT_CALLS, ..calm.provider }, ..calm };
    let script = Script {
        pace: None,
        cue: bytes(b"You are a coding agent."),
        turns: vec![smith_session_world::fixture::calls(lines.into(), TURN_TOKENS)].into(),
    };
    let mut world = World::with_scripts(settings, Box::new([script]));
    let mut selected = spec(b"fix the build");
    selected.authority.grants.shell = true;
    let opener = world.submit(Time::ZERO, selected);
    world.run(ITERATIONS);
    (world, opener)
}

fn change_verdicts(world: &World, opener: u64) -> Vec<&'static str> {
    use smith_domain_session::llm::{Block, NotRun, Returned};
    world.session(opener).records[0]
        .messages
        .iter()
        .flat_map(|message| &message.content)
        .filter_map(|block| {
            let Block::ToolResult { result, .. } = block else { return None };
            Some(match result {
                Returned::Owned { outcome: tools::Outcome::Edited { .. } } => "edited",
                Returned::Owned { outcome: tools::Outcome::EditFailed { .. } } => "edit_failed",
                Returned::Owned { outcome: tools::Outcome::Written { .. } } => "written",
                Returned::Owned { outcome: tools::Outcome::Exited { .. } } => "exited",
                Returned::Owned { outcome: tools::Outcome::Read { .. } } => "read",
                Returned::NotRun { why: NotRun::AfterFailedWrite { call: 2 } } => "after call 2",
                other @ (Returned::Owned { .. }
                | Returned::NotRun { .. }
                | Returned::Text { .. }
                | Returned::Invalid { .. }
                | Returned::Withdrawn) => panic!("unexpected result: {other:?}"),
            })
        })
        .collect()
}

#[test]
fn edits_of_several_files_and_a_command_run_in_call_order() {
    let (world, opener) = batched_change("hello");
    assert_eq!(change_verdicts(&world, opener), ["edited", "edited", "written", "exited", "read"]);
}

#[test]
fn an_edit_that_does_not_match_leaves_the_rest_of_the_change_not_run() {
    let (world, opener) = batched_change("absent");
    assert_eq!(change_verdicts(&world, opener), ["edited", "edit_failed", "after call 2", "after call 2", "read"]);
}
