use skein_lib::Rng;
use smith_domain_session::{self as session, llm};
use smith_session_world::recorded::{self, Scripted, opening};
use smith_session_world::shapes::Sample;

#[test]
fn randomized_priced_turns_and_terminal_races() {
    let mut closing_won = 0;
    let mut closing_lost = 0;
    let mut no_close = 0;
    let mut next_admitted = 0;
    let mut next_stopped = 0;
    let mut sample = Sample::new("randomized_priced_turns_and_terminal_races");
    for seed in 0..64 {
        let mut rng = Rng::new(seed);
        let mut world = Scripted::with_shapes(seed);
        world.omit_replay();
        world.open(opening(None, 20));
        let usage = llm::Usage {
            input_tokens: Some(rng.below(30)),
            output_tokens: Some(rng.below(10)),
            cache_read_tokens: Some(rng.below(12)),
            cache_write_tokens: Some(rng.below(9)),
            reasoning_tokens: None,
        };
        let subtotal = (usage.input_tokens.expect("script reports count")
            + usage.cache_write_tokens.expect("script reports count"))
            * 7
            + usage.cache_read_tokens.expect("script reports count") * 3
            + usage.output_tokens.expect("script reports count") * 11;
        let parent = subtotal.div_ceil(10);
        world.complete(recorded::called(), llm::Stop::ToolUse, usage);
        let owner = world.delegated[0];
        let closing = rng.below(2) == 0;
        if closing {
            world.step(session::Event::Close { session: world.session.expect("the scenario supplied a value") });
        }
        let wins = !closing || rng.below(2) == 0;
        let child = rng.below(17);
        match (closing, wins) {
            (true, true) => closing_lost += 1,
            (true, false) => closing_won += 1,
            (false, true) => no_close += 1,
            (false, false) => unreachable!("a call not closed answers"),
        }
        if wins {
            world.step(session::Event::Answered {
                owner,
                text: vec![b'v'; usize::try_from(rng.below(64)).expect("the scenario supplied a value")].into(),
                error: false,
                spent: child,
                after: session::After::Complete,
            });
        } else {
            world.step(session::Event::AnswerCancelled { owner, spent: child });
        }
        assert_eq!(world.turns.len(), 1, "seed {seed}");
        let expected = parent + child;
        assert_eq!(world.turns[0].spent, expected, "seed {seed}");
        if !closing {
            if expected >= 20 {
                next_stopped += 1;
            } else {
                next_admitted += 1;
            }
            assert_eq!(world.prompts.len(), if expected >= 20 { 1 } else { 2 }, "seed {seed}");
        }
        world.close();
        sample.ran(world.reached()).expect("the case holds only shapes in form");
    }
    sample.write();
    assert!(closing_won > 0 && closing_lost > 0 && no_close > 0, "every terminal race outcome occurred");
    assert!(next_admitted > 0 && next_stopped > 0, "both sides of the unit cap occurred");
}

#[test]
fn display_only_changes_the_optional_archive_across_turn_shapes() {
    let mut admitted = 0;
    let mut dropped = 0;
    for seed in 0..96 {
        let mut rng = Rng::new(seed);
        let position = usize::try_from(rng.below(3)).expect("small position");
        let offered = rng.below(4) != 0;
        // Vary both the incoming completion cap and the workspace for a whole settled turn.
        let fit = rng.below(3);
        let parts = rng.below(2) == 0;
        let result = vec![b'v'; usize::try_from(rng.below(1024)).expect("small result")];
        let alternate = vec![b's'; usize::try_from(256 + rng.below(256)).expect("small alternate")];
        let [reasoning, call] = recorded::called().into_vec().try_into().expect("fixture blocks");
        let mut blocks = vec![llm::Block::Text { text: Box::from(*b"word"), replay: None }, call];
        blocks.insert(position, reasoning);
        let ordinary = llm::Completion {
            display_replay: Box::default(),
            reasoning_dropped: Box::default(),
            content: blocks.into(),
            stop: llm::Stop::ToolUse,
            usage: recorded::USAGE,
            served: llm::ServedSpeed::Unreported,
        };
        let mut rich = ordinary.clone();
        if offered {
            rich.display_replay = Box::new([llm::DisplayReplay {
                block: u32::try_from(position).expect("small position"),
                bytes: alternate.clone().into(),
            }]);
        }
        let base = smith_session_world::Settings::calm(seed).agent;
        let mut limits = session::Limits { sessions: 1, spend: u64::MAX, history_messages: 32, ..base };
        match fit {
            0 => {}
            1 => limits.completion_bytes = 512,
            _ => {
                limits.completion_bytes = 1024;
                limits.completion_blocks = 3;
                limits.answer_bytes = 64;
                limits.delegated_result_bytes = 2048;
                limits.tools.path_bytes = 128;
                limits.tools.match_lines = 16;
                // The opening and full provider reserve fit, but the result batch uses
                // all ordinary room left before the compaction instruction.
                limits.history_bytes = session::completion_reserve(&limits).expect("bounded admission") + 820;
            }
        }
        let [baseline, mut observed] = [ordinary, rich].map(|completion| {
            let mut world = Scripted::with_limits(seed, limits);
            world.omit_replay();
            let mut open = opening(None, 100);
            open.spec.tell_parts = parts;
            world.open(open);
            let Some(owner) = world.completing else {
                panic!("provider claim (seed {seed}, fit {fit}): {:?}", world.end)
            };
            world.step(session::Event::Completed { owner, completion });
            assert_eq!(world.turns.len(), 0, "tools still owe their result");
            assert_eq!(world.parts.len(), usize::from(parts));
            world.step(session::Event::Answered {
                owner: world.delegated[0],
                text: result.clone().into(),
                error: false,
                spent: 3,
                after: session::After::Complete,
            });
            assert_eq!(world.turns.len(), 1);
            assert_eq!(world.parts.len(), if parts { 2 } else { 0 });
            world.close();
            world
        });
        assert_eq!(observed.prompts, baseline.prompts, "seed {seed}");
        assert_eq!(observed.parts, baseline.parts, "seed {seed}");
        assert_eq!(observed.origins, baseline.origins, "seed {seed}");
        assert_eq!(observed.spend, baseline.spend, "seed {seed}");
        assert_eq!(observed.own_spend, baseline.own_spend, "seed {seed}");
        assert_eq!(observed.used, baseline.used, "seed {seed}");
        assert_eq!(observed.terminal_usage, baseline.terminal_usage, "seed {seed}");
        assert_eq!(observed.end, baseline.end, "seed {seed}");
        let llm::Block::Opaque { bytes } = &mut observed.turns[0].messages[1].content[position] else {
            panic!("reasoning keeps its original position")
        };
        if offered && fit == 0 {
            assert_eq!(bytes.as_ref(), alternate, "seed {seed}");
            admitted += 1;
        } else {
            assert_eq!(bytes.as_ref(), recorded::OPAQUE, "seed {seed}");
            dropped += u32::from(offered);
        }
        *bytes = recorded::OPAQUE.into();
        assert_eq!(observed.turns, baseline.turns, "seed {seed}");
    }
    assert!(admitted > 0 && dropped > 0, "both sides of the hard bound exercised");
}
