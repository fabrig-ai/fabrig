//! Bounded message interleavings and replay on the existing root world.
//! Fixture choices inject inputs; boundaries alone classify the endings,
//! read fences and cancellation chronology. The existing message
//! referee checks complete positive histories unchanged; no generic scheduler,
//! referee or provider script is copied here. Two accepted names per world fit
//! the existing six-turn script: observed 0→99 and 99→7 pairs span the sweep,
//! never a claimed single 0→99→7 conversation.
//! Contract: smith/docs/design/domain/run-messages.md, section 1, smith/docs/design/domain/run.md, sections 9, 12; skein/docs/foundation/testing-strategy.md,
//! sections 3, 6, 7 and 8; skein/docs/foundation/programming-model.md, section 10.2.

use core::{cell::Cell, convert::Infallible};

use skein_lib::{Duration, Rng, Time, Token};
use skein_world::{
    domain::{Referee, Span, assert_replays},
    sweep::{Case, Sweep, cases, gate},
};
use smith_agent_world::{
    Job, Settings, World,
    messages_referee::{Meeting, Seen},
};
use smith_domain::run;
use smith_session_world::shapes::{Reached, Sample};

const SEEDS: [u64; 16] = [0, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233, 377, 610, 987];
const CLASSES: [&str; 16] = [
    "Parked",
    "wall Parked",
    "Cancelled",
    "read zero",
    "descending99→7",
    "read advances",
    "input during call",
    "input after Waiting",
    "Completed after Cancel",
    "Cancelled completion",
    "inputs",
    "Turns",
    "Waiting",
    "input before first Completed",
    "input after Completed",
    "zero→99",
];

#[derive(Clone, Copy, Debug)]
enum Fixture {
    Idle,
    Wall,
    WakeCancel,
    EarlyCancel,
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    counts: [u64; 16],
    answer: String,
    fences: Vec<Option<Token>>,
    answered_at: Time,
}

fn settings(seed: u64, fixture: Fixture) -> Settings {
    let calm = Settings::calm(seed);
    let wall = matches!(fixture, Fixture::Wall);
    Settings {
        job: Job::Waiting,
        waiting: Duration::from_secs(if wall { 10 } else { 3 }),
        budget: run::Budget { time: if wall { Duration::from_secs(2) } else { calm.budget.time }, ..calm.budget },
        limits: smith_domain::Limits {
            run: run::Limits { messages: 2, message_bytes: 16, ..calm.limits.run },
            ..calm.limits
        },
        provider: skein_fake_llm_domain::Config {
            latency_min: Duration::from_millis(100),
            latency_max: Duration::from_millis(100),
            ..calm.provider
        },
        network: Span::millis(10, 20),
        races: 500,
        ..calm
    }
}

fn inputs(seed: u64, late: bool) -> Vec<(Time, Token, Box<[u8]>)> {
    let mut rng = Rng::new(seed ^ 0x619d);
    let first = if seed.is_multiple_of(2) { 0 } else { 99 };
    let next = if first == 0 { 99 } else { 7 };
    let burst = 50 + rng.below(10);
    let mut inputs = Vec::new();
    inputs.push((
        Time::ZERO.saturating_add(Duration::from_millis(burst)),
        Token::new(first),
        b"person: first".as_slice().into(),
    ));
    if !late {
        inputs.push((
            Time::ZERO.saturating_add(Duration::from_millis(burst + 1)),
            Token::new(next),
            b"person: second".as_slice().into(),
        ));
    }
    if late {
        inputs.push((
            Time::ZERO.saturating_add(Duration::from_millis(1000 + rng.below(50))),
            Token::new(next),
            b"person: second".as_slice().into(),
        ));
    }
    inputs
}

fn world(seed: u64, fixture: Fixture, cancel_at: Option<Duration>, late: bool) -> World {
    let mut world = World::new(Settings { cancel_at, ..settings(seed, fixture) });
    for (at, name, text) in inputs(seed, late) {
        world.message_at(at, name, b"person".as_slice().into(), text[8..].into());
    }
    world
}

fn cancellation_anchor(seed: u64, fixture: Fixture, late: bool) -> Option<Duration> {
    if !matches!(fixture, Fixture::WakeCancel | Fixture::EarlyCancel) {
        return None;
    }
    let mut baseline = world(seed, Fixture::Idle, None, late);
    baseline.run(2000);
    let earliest = if late { inputs(seed, true).last().expect("wake fixture input").0 } else { Time::ZERO };
    // Anchor the text request after Wait has settled. The unchanged oracle
    // requires Wait feedback; it must not be fed an invented waiting
    // result for a late ToolUse that legitimately remained unstarted on Cancel.
    let (started, returned) = baseline
        .messages_seen()
        .iter()
        .enumerate()
        .find_map(|(index, (at, seen))| {
            let Seen::Completed { parts } = seen else { return None };
            if !parts.iter().any(|part| matches!(part, skein_fake_llm_domain::api::Part::Text { .. })) {
                return None;
            }
            let prompt = baseline.messages_seen()[..index]
                .iter()
                .rposition(|(_, seen)| matches!(seen, Seen::Prompt { .. }))
                .expect("text request precedes its terminal");
            let started = baseline.messages_seen()[prompt].0;
            (started >= earliest).then_some((started, *at))
        })
        .expect("initial/wake text request and matching completion establish the race edges");
    let mut rng = Rng::new(seed ^ 0x21ab);
    let cancel = started.saturating_add(Duration::from_millis(100 + rng.between(1, 9)));
    assert!(
        cancel > started && cancel < returned,
        "seed {seed}: anchored Cancel lies before the bounded terminal {started:?}/{cancel:?}/{returned:?}"
    );
    Some(cancel.saturating_since(Time::ZERO))
}

fn chronology(world: &World, counts: &mut [u64; 16]) {
    // This literal is the original root's parent Cancel entrance. It cannot
    // match an outgoing provider callback Cancel or a tools cancellation.
    let cancels = world
        .trace()
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("agent <- Cancel { run: "))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    assert!(cancels.len() <= 1, "one parent Cancel for the original admitted run");
    if let Some(cancel) = cancels.first() {
        counts[8] += u64::try_from(
            world.trace()[cancel + 1..]
                .iter()
                .filter(|line| line.contains("agent <- Below(Completed { owner: "))
                .count(),
        )
        .expect("bounded late completions");
        counts[9] += u64::try_from(
            world.trace()[cancel + 1..]
                .iter()
                .filter(|line| line.contains("agent <- Below(Cancelled { owner: "))
                .count(),
        )
        .expect("bounded cancellation terminals");
    }
}

fn observations(world: &World, seed: u64, idle: Duration) -> [u64; 16] {
    let mut referee = Referee::new(Meeting::new(0, idle));
    let mut stimuli = Vec::new();
    let mut counts = [0; 16];
    let (mut calling, mut waiting, mut completed) = (false, false, false);
    let mut read = None;
    let answer = world
        .messages_seen()
        .iter()
        .position(|(_, seen)| matches!(seen, Seen::Answer { .. }))
        .expect("one final Answer observation");
    for (index, (at, seen)) in world.messages_seen().iter().enumerate() {
        referee.observe(*at, seen.clone(), &mut stimuli);
        match seen {
            Seen::Input { .. } => {
                assert!(index < answer, "seed {seed}: every input precedes the final Answer");
                counts[10] += 1;
                counts[6] += u64::from(calling);
                counts[7] += u64::from(waiting);
                counts[13 + usize::from(completed)] += 1;
                waiting = false;
            }
            Seen::Prompt { .. } => {
                calling = true;
                waiting = false;
            }
            Seen::Completed { .. } => {
                calling = false;
                completed = true;
            }
            Seen::CompletionEnded => calling = false,
            Seen::Waiting { .. } => {
                waiting = true;
                counts[12] += 1;
            }
            Seen::Turn { read: observed_read, .. } => {
                counts[11] += 1;
                if *observed_read != read {
                    counts[5] += 1;
                    counts[3] += u64::from(*observed_read == Some(Token::new(0)));
                    counts[4] += u64::from(read == Some(Token::new(99)) && *observed_read == Some(Token::new(7)));
                    counts[15] += u64::from(read == Some(Token::new(0)) && *observed_read == Some(Token::new(99)));
                    read = *observed_read;
                }
            }
            Seen::Started { .. } | Seen::Admitted | Seen::ParentCancelled | Seen::Answer { .. } => {}
        }
        referee.assert_holding(seed);
    }
    referee.assert_passed(seed);
    assert!(stimuli.is_empty(), "existing message oracle chooses no alternate schedule");
    match world.answer() {
        run::Answer::Parked { .. } => {
            counts[0] += 1;
            let time = world
                .messages_seen()
                .iter()
                .find_map(|(_, seen)| match seen {
                    Seen::Started { time, .. } => Some(*time),
                    Seen::Admitted
                    | Seen::Input { .. }
                    | Seen::Prompt { .. }
                    | Seen::Completed { .. }
                    | Seen::CompletionEnded
                    | Seen::ParentCancelled
                    | Seen::Turn { .. }
                    | Seen::Waiting { .. }
                    | Seen::Answer { .. } => None,
                })
                .expect("host wall allowance");
            let admitted = world
                .messages_seen()
                .iter()
                .find_map(|(at, seen)| matches!(seen, Seen::Admitted).then_some(*at))
                .expect("admission");
            counts[1] += u64::from(world.answered_at() >= admitted.saturating_add(time));
        }
        run::Answer::Failed {
            failure: run::RunFailure::Budget { exhausted: run::Exhausted::Time, used: None, bound: None },
            ..
        } => {}
        run::Answer::Failed { failure: run::RunFailure::Cancelled, .. } => counts[2] += 1,
        answer @ (run::Answer::Refused(_) | run::Answer::Accepted { .. } | run::Answer::Failed { .. }) => {
            panic!("seed {seed}: unexpected message ending {answer:?}")
        }
    }
    chronology(world, &mut counts);
    counts
}

fn run(seed: u64, fixture: Fixture, reached: Option<&mut Reached>) -> (Vec<String>, Outcome) {
    let late = !matches!(fixture, Fixture::EarlyCancel);
    let cancel = cancellation_anchor(seed, fixture, late);
    let mut world = world(seed, fixture, cancel, late);
    world.run(2000);
    assert_eq!(world.judged().1, 1, "seed {seed}: original Start answered exactly once");
    assert_eq!(world.lost(), 0, "seed {seed}: facts capacity preserved");
    let received_inputs = world
        .messages_seen()
        .iter()
        .filter_map(|(at, seen)| match seen {
            Seen::Input { name, text } => Some((*at, *name, text.clone())),
            Seen::Started { .. }
            | Seen::Admitted
            | Seen::Prompt { .. }
            | Seen::Completed { .. }
            | Seen::CompletionEnded
            | Seen::ParentCancelled
            | Seen::Turn { .. }
            | Seen::Waiting { .. }
            | Seen::Answer { .. } => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(received_inputs, inputs(seed, late), "seed {seed}: every complete scheduled input arrived unchanged");
    let outcome = Outcome {
        counts: observations(&world, seed, settings(seed, fixture).waiting),
        answer: format!("{:?}", world.answer()),
        fences: world.turn_metadata().iter().map(|(_, read, _)| *read).collect(),
        answered_at: world.answered_at(),
    };
    if let Some(reached) = reached {
        reached.turns(world.turns());
    }
    (world.trace().into(), outcome)
}

#[test]
fn bounded_message_schedules_replay_with_every_required_class() -> Result<(), Case<Infallible>> {
    let collect_reach = gate();
    // Keep the gate's comparison seeds. Otherwise flip parity so the
    // comparison starts with a different message name even if delays coincide.
    let comparison_mask = if collect_reach { 0x819a } else { 0x819b };
    let mut observed = [0_u64; 16];
    let mut shapes = Sample::new("bounded_message_schedules_replay_with_every_required_class");
    cases(skein_world::this_test!("bounded_message_schedules_replay_with_every_required_class"), SEEDS, |seed| {
        let mut reached = Reached::new();
        for fixture in [Fixture::Idle, Fixture::Wall, Fixture::WakeCancel, Fixture::EarlyCancel] {
            eprintln!("message sweep seed {seed}, fixture {fixture:?}");
            let record = Cell::new(Some(&mut reached));
            let trace = assert_replays(seed, seed ^ comparison_mask, |run_seed| {
                run(run_seed, fixture, if run_seed == seed { record.take() } else { None })
            });
            assert_ne!(trace.len(), 0);
            if collect_reach {
                let (_, outcome) = run(seed, fixture, None);
                for (total, count) in observed.iter_mut().zip(outcome.counts) {
                    *total += count;
                }
            }
        }
        shapes.ran(&reached).expect("valid completion shapes");
        Ok(())
    })?;
    shapes.write();
    if collect_reach {
        eprintln!("message classes {CLASSES:?}: {observed:?}");
        for (name, count) in CLASSES.iter().zip(observed) {
            assert!(count > 0, "required {name} class did not occur: {observed:?}");
        }
    }
    Ok(())
}

#[test]
fn empty_brief_jobs_replay_first_work_before_or_after_preparation_and_idle_or_wall_parking()
-> Result<(), Case<Infallible>> {
    let mut sweep = Sweep::new("empty brief jobs and parked sessions");
    // empty_brief_jobs_replay_first_work_before_or_after_preparation_and_idle_or_wall_parking:
    // The same held seeds drive two session-bearing park placements beside the
    // empty-brief chronology. All six kinds fall in both columns.
    for kind in smith_faults::parks::KINDS {
        sweep.configure(kind);
    }
    let mut shapes =
        Sample::new("empty_brief_jobs_replay_first_work_before_or_after_preparation_and_idle_or_wall_parking");
    cases(
        skein_world::this_test!(
            "empty_brief_jobs_replay_first_work_before_or_after_preparation_and_idle_or_wall_parking"
        ),
        SEEDS,
        |seed| {
            let mut reached = Reached::new();
            empty_brief_case(seed, Some(&mut reached));
            sweep.ran(&super::parks::run(seed, &mut reached));
            shapes.ran(&reached).expect("valid completion shapes");
            Ok(())
        },
    )?;
    shapes.write();
    sweep.check_fell().expect("every configured park kind fell");
    Ok(())
}

pub(super) fn empty_brief_case(seed: u64, mut reached: Option<&mut Reached>) {
    for work in [false, true] {
        let record = Cell::new(reached.as_deref_mut());
        let trace: Vec<String> = assert_replays(seed, seed ^ 0x819b, |run_seed| {
            let reached = if run_seed == seed { record.take() } else { None };
            let seed = run_seed;
            let mut rng = Rng::new(seed ^ 0x729b);
            let wall = seed.is_multiple_of(2);
            let mut settings = settings(seed, Fixture::Idle);
            settings.waiting = Duration::from_secs(if wall { 10 } else { 1 });
            settings.budget.time = Duration::from_secs(if wall { 2 } else { 60 });
            let mut world = World::with_empty_brief(settings);
            if work {
                // The time-zero round admits the run before the parent can send work.
                let delay = Duration::from_millis(rng.below(800)).max(Duration::from_nanos(1));
                world.message_at(
                    Time::ZERO.saturating_add(delay),
                    Token::new(0),
                    b"person".as_slice().into(),
                    b"first".as_slice().into(),
                );
            }
            world.run(2000);
            let mut referee = Referee::new(Meeting::new(0, settings.waiting));
            for (at, seen) in world.messages_seen() {
                referee.observe(*at, seen.clone(), &mut Vec::new());
                referee.assert_holding(seed);
            }
            referee.assert_passed(seed);
            if !work {
                assert_eq!((world.prompts()).len(), 0);
                assert!(
                    matches!(world.answer(), run::Answer::Parked { turns: 0, spent, .. } if *spent == run::Spend::ZERO)
                );
            }
            if let Some(reached) = reached {
                reached.turns(world.turns());
            }
            (world.trace().into(), format!("{:?}", world.answer()))
        });
        assert_ne!(trace.len(), 0);
    }
}
