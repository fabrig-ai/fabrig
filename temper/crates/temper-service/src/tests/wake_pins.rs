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
// The goal's costs include Astra 6.2 as a named alternative with standard speed pinned.
// The `read_ci` named-tests declaration costs 27 fixed bytes on each wake.
// The common frame uses the largest Change contract and delivery, even for non-copy charters.
// Its copy `deliver` declares `wake` with a 207-byte line, taking 589 rendered bytes with its
// framing (324 in the tool schema, 265 in the prompt). The other five rules each carry a
// 16-byte line slot and an encoded option tag, even with no line. With `wake`'s 40-byte cell,
// 4-byte name and line, these account for 331 owned bytes; with `wake`'s 18 bytes of name
// and framing plus its line, they account for 230 encoded bytes.
const PINS: [Case; 4] = [
    Case {
        charter: 5,
        overlay: false,
        room: 233_824,
        wakes: [
            (16_907_763_311_109_457_311, 45_041, 43_705),
            (15_993_860_648_546_553_992, 34_589, 33_253),
            (1_404_801_606_266_852_530, 37_191, 35_855),
        ],
    },
    Case {
        charter: 5,
        overlay: true,
        room: 233_414,
        wakes: [
            (8_493_955_956_357_351_398, 45_406, 44_070),
            (11_043_261_525_064_477_010, 34_895, 33_559),
            (12_053_015_987_405_810_750, 37_542, 36_206),
        ],
    },
    Case { charter: 2, overlay: false, room: 261_761, wakes: [(14_444_062_314_926_797_724, 16_944, 16_436); 3] },
    Case { charter: 2, overlay: true, room: 261_586, wakes: [(16_640_175_290_359_084_973, 17_119, 16_611); 3] },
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
            default
        };
        let charter = jig_domain_core::settings::charters::for_room(charter, &engine.llm.models, &engine.limits.core);
        if !pin.overlay {
            assert_eq!(host.check(&charter), Ok(()), "stock charter {} must fit", pin.charter);
        }
        let wakes = WAKES.map(|wake| {
            let cost = host.on_wake(&charter, wake);
            (paragraph_digest(&charter, wake), cost.owned, cost.encoded)
        });
        Case { charter: pin.charter, overlay: pin.overlay, room: host.room(&charter), wakes }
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
