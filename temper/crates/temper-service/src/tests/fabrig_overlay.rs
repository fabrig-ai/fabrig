//! The overlay over stock on each wake (domain/agent/charter.md, 1; room.md, 4.2 and 4.3).
use super::wake_pins::{WAKES, host_part, overlay, wake_text};
use jig_domain_core::{Charter, settings::overlaid};
use jig_domain_tasks::{REASON_NAMES, Reasons};
use temper_charter_set::Set;

// The repository step checks that these fixtures match the deployment overlay.
#[expect(clippy::disallowed_macros, reason = "embed the five package-local charter fixtures")]
const FABRIG: Set<'static> = Set {
    common: Some(include_str!("fixtures/fabrig_overlay/common.md")),
    goal: Some(include_str!("fixtures/fabrig_overlay/goal.md")),
    design: None,
    designer: Some(include_str!("fixtures/fabrig_overlay/designer.md")),
    coordinator: Some(include_str!("fixtures/fabrig_overlay/coordinator.md")),
    implementer: Some(include_str!("fixtures/fabrig_overlay/implementer.md")),
};

fn fabrig_charter(number: u32) -> Charter {
    let engine = crate::tests::stock::initial_engine();
    for default in &engine.charters {
        if default.number == number {
            return overlaid(default, &overlay(&FABRIG, number));
        }
    }
    panic!("missing stock charter {number}");
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::print_stderr,
    clippy::use_debug,
    reason = "report the measured charter room and any refusal for review"
)]
fn fabrig_charters_leave_the_briefs_floor() {
    let host = host_part();
    let mut fits = true;
    for number in [5, 2] {
        let charter = fabrig_charter(number);
        let wakes = WAKES.map(|wake| {
            let cost = host.on_wake(&charter, wake);
            (cost.owned, cost.encoded)
        });
        let result = host.check(&charter);
        let (owned, encoded) = wakes[0];
        let owned_margin = host.allowance.saturating_sub(host.floor.owned).saturating_sub(owned);
        let encoded_margin = host.allowance.saturating_sub(host.floor.encoded).saturating_sub(encoded);
        std::eprintln!(
            "fabrig charter {number}: room {}, wakes first, question, question + result (owned, encoded): {wakes:?}; first margins (owned, encoded): ({owned_margin}, {encoded_margin}); {result:?}",
            host.room(&charter)
        );
        fits &= result.is_ok();
    }
    assert!(fits, "fabrig's charters must fit with the brief's floor");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares phrases in embedded UTF-8 Markdown")]
fn fabrig_design_rules_reach_their_wakes() {
    let results = Reasons::FIRST
        .union(Reasons::RESULT)
        .union(Reasons::NOTICE)
        .union(Reasons::NOTHING_AWAITED)
        .union(Reasons::ESCALATION)
        .union(Reasons::PROPOSAL)
        .union(Reasons::PERSON_STALLED)
        .union(Reasons::WORDS);
    let rules = [
        (
            "deliver a **Not yet** entry ending `[in flight: change N]` once `change` returns task number N.",
            Reasons::ALL,
        ),
        ("its tests' place, a world or a file", Reasons::ALL),
        ("**Design departs** entry where `DESIGN.md`, section 2 asks for one", Reasons::ALL),
        ("as they will stand once the goal lands", Reasons::ALL),
        ("- **A lasting design:**", Reasons::FIRST),
        ("Never edit the draft's text.", Reasons::FIRST),
        ("counts test kits' public types too", Reasons::FIRST),
        ("- **Where design and delivery part:**", results),
    ];
    let charter = fabrig_charter(5);
    for name in REASON_NAMES {
        let wake = Reasons::named(name).expect("known wake");
        let text = wake_text(&charter, wake);
        let text = core::str::from_utf8(&text).expect("fabrig charter Markdown");
        for (phrase, wakes) in rules {
            if wakes.meets(wake) {
                assert!(
                    text.contains(phrase),
                    "fabrig charter 5 wake {} lacks {phrase:?}",
                    core::str::from_utf8(name).unwrap()
                );
            }
        }
    }
}
