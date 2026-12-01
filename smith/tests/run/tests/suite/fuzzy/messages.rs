//! Seeded messages across real run callbacks. Contract: smith/docs/design/domain/run.md, section 12.
use std::{collections::BTreeMap, convert::Infallible};

use skein_world::{
    domain::Verdict,
    sweep::{Case, cases, gate},
};
use smith_run_world::{Settings, Span, World, messages_referee::judge, noisy};

#[test]
fn seeded_message_callbacks_replay_with_read_and_unread_terminals() -> Result<(), Case<Infallible>> {
    let collect_reach = gate();
    let mut cells = BTreeMap::<&str, u32>::new();
    let mut check = |settings: Settings| {
        let seed = settings.seed;
        let mut world = World::new(settings);
        world.inject_messages(500);
        world.run(1_000_000);
        assert!(judge(world.message_seen()).iter().all(|verdict| *verdict == Verdict::Passed), "seed {seed}");
        if collect_reach {
            for (cell, count) in world.message_cells() {
                *cells.entry(cell).or_default() += count;
            }
        }
        let mut replay = World::new(settings);
        replay.inject_messages(500);
        replay.run(1_000_000);
        assert_eq!(world.trace(), replay.trace(), "seeded message callbacks replay exactly");
        Ok(())
    };
    cases(skein_world::this_test!("seeded_message_callbacks_replay_with_read_and_unread_terminals"), 0..96, |seed| {
        check(noisy(seed))
    })?;
    // Give messages callbacks during a checked finish independently of the
    // noisy draws, which also exercise refusals and early stops.
    cases(
        skein_world::this_test!("seeded_message_callbacks_replay_with_read_and_unread_terminals", "checked finish"),
        0..4,
        |seed| {
            let mut settings = Settings::calm(seed);
            settings.host.jobs = 1;
            settings.host.writable = 1000;
            settings.host.changes = 1000;
            settings.partner.finishes = 1000;
            settings.partner.changes = 1000;
            settings.partner.yields = 0;
            settings.checkout.checks = 1000;
            settings.checkout.check = Span::millis(100, 500);
            check(settings)
        },
    )?;
    if collect_reach {
        for cell in ["preparing", "working", "landing", "winding"] {
            assert!(cells.get(cell).copied().unwrap_or(0) > 0, "missing {cell}: {cells:?}");
        }
    }
    Ok(())
}
