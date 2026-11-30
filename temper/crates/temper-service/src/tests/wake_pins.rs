//! Hold the stock wakes' paragraphs and room when a charter file moves
//! (temper/docs/design/domain/agent/room.md, 4.2 and 4.3).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "the test embeds the overlay files and sorts paragraphs of composed Markdown"
)]
use jig_domain_core::settings::{Overlay, overlaid};
use jig_domain_core::{Charter, CharterPart};
use jig_domain_tasks::Reasons;
use skein_lib::Writer;
use temper_charter_set::{Set, goal_agent, implementer};
use temper_engine_domain::room::HostPart;

pub(super) const WAKES: [Reasons; 3] = [Reasons::FIRST, Reasons::QUESTION, Reasons::QUESTION.union(Reasons::RESULT)];

const OVERLAY: Set<'static> = Set {
    common: Some(include_str!("fixtures/wake_overlay/common.md")),
    goal: Some(include_str!("fixtures/wake_overlay/goal.md")),
    design: None,
    designer: Some(include_str!("fixtures/wake_overlay/designer.md")),
    coordinator: Some(include_str!("fixtures/wake_overlay/coordinator.md")),
    implementer: Some(include_str!("fixtures/wake_overlay/implementer.md")),
};

#[derive(Debug)]
struct Case {
    charter: u32,
    overlay: bool,
    room: u64,
    // Each wake: sorted paragraph digest, fixed owned bytes, fixed encoded bytes.
    wakes: [(u64, u64, u64); 3],
}

// Stock paragraph digests and fixed host costs with and without the fixture overlay.
const PINS: [Case; 4] = [
    Case {
        charter: 5,
        overlay: false,
        room: 313_533,
        wakes: [
            (10_389_119_142_685_769_987, 45_609, 44_364),
            (9_481_917_944_488_649_245, 35_233, 33_988),
            (12_866_826_254_439_871_780, 37_810, 36_565),
        ],
    },
    Case {
        charter: 5,
        overlay: true,
        room: 313_123,
        wakes: [
            (7_647_462_157_352_437_738, 45_974, 44_729),
            (10_822_220_559_679_373_873, 35_539, 34_294),
            (3_926_501_655_585_278_328, 38_161, 36_916),
        ],
    },
    Case { charter: 2, overlay: false, room: 343_179, wakes: [(10_487_615_259_973_974_260, 15_758, 15_395); 3] },
    Case { charter: 2, overlay: true, room: 343_004, wakes: [(3_409_087_444_601_038_589, 15_933, 15_570); 3] },
];

#[test]
fn stock_wakes_keep_their_paragraphs_and_room() {
    let engine = super::super::stock::initial_engine();
    let host = host_part();
    let observed = PINS.each_ref().map(|pin| {
        let default = engine.charters.iter().find(|charter| charter.number == pin.charter).expect("stock charter");
        let with_overlay;
        let charter = if pin.overlay {
            with_overlay = overlaid(default, &overlay(&OVERLAY, pin.charter));
            &with_overlay
        } else {
            assert_eq!(host.check(default), Ok(()), "stock charter {} must fit", pin.charter);
            default
        };
        let wakes = WAKES.map(|wake| {
            let cost = host.on_wake(charter, wake);
            (paragraph_digest(charter, wake), cost.owned, cost.encoded)
        });
        Case { charter: pin.charter, overlay: pin.overlay, room: host.room(charter), wakes }
    });
    let fits = observed.iter().zip(&PINS).all(|(found, pin)| {
        found.room >= pin.room
            && found.wakes.iter().zip(pin.wakes).all(
                |(&(digest, owned, encoded), (expected_digest, max_owned, max_encoded))| {
                    digest == expected_digest && owned <= max_owned && encoded <= max_encoded
                },
            )
    });
    assert!(fits, "wakes first, question, question + result; (digest, owned, encoded):\n{observed:#?}");
}

pub(super) fn host_part() -> HostPart {
    let engine = super::super::stock::initial_engine();
    temper_engine_smith::room::host_part(
        Some(&super::agent().run_limits),
        65_536,
        &crate::settings::charter_endpoints(engine),
        &engine.limits.core.brief_core_budgets,
    )
}

pub(super) fn overlay(set: &Set<'_>, number: u32) -> Overlay {
    let mut overlay = Overlay::empty();
    if number == 5 {
        let goal = goal_agent(set, |name| Reasons::named(name.as_bytes())).expect("overlay's goal files");
        overlay.instructions = goal.instructions;
        overlay.parts = goal
            .parts
            .into_iter()
            .map(|part| {
                let mut on = Reasons::EMPTY;
                for reason in part.reasons {
                    on = on.union(reason);
                }
                CharterPart { on, instructions: part.text }
            })
            .collect();
    } else {
        assert_eq!(number, 2);
        overlay.instructions = implementer(set);
    }
    overlay
}

pub(super) fn wake_text(charter: &Charter, wake: Reasons) -> Box<[u8]> {
    // jig's run_instructions with no task amendment and not a standing session.
    let parts = charter.parts.iter().filter(|part| !charter.policy.resume && part.on.meets(wake));
    let length = parts.clone().fold(charter.policy.instructions.len(), |length, part| {
        length.checked_add(2).and_then(|n| n.checked_add(part.instructions.len())).expect("test text fits")
    });
    let mut text = Writer::new(length);
    text.put(&charter.policy.instructions).expect("instructions counted");
    for part in parts {
        text.put(b"\n\n").expect("separator counted");
        text.put(&part.instructions).expect("part counted");
    }
    text.finish()
}

fn paragraph_digest(charter: &Charter, wake: Reasons) -> u64 {
    let text = wake_text(charter, wake);
    let mut paragraphs: Box<[_]> = core::str::from_utf8(&text).expect("charter Markdown").split("\n\n").collect();
    paragraphs.sort_unstable();
    // FNV-1a over the sorted paragraphs, including their delimiters.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for paragraph in paragraphs {
        for byte in paragraph.bytes().chain(*b"\n\n") {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}
