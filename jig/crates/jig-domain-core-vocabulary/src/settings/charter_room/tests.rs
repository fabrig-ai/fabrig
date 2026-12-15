//! The per-wake host allowance and the whole encoded bound (domain/engine/peers.md, 5.1).
use super::{Cost, Fixed, HostPart, Measure, ModelSize, Refusal, RenderedText, Room};
use crate::settings::{CatalogueModel, ModelSource, charters::CharterLater};
use crate::{Charter, Model, RunPolicy};
use jig_domain_contract::settings::HostKinds;
use jig_domain_tasks::{Reasons, Tools, WakePolicy};
use skein_lib::{Duration, List};

fn model(name: &[u8]) -> Model {
    Model { name: name.into(), ..Model::hole() }
}

fn charter() -> Charter {
    Charter {
        name: None,
        number: 5,
        rest: false,
        hosts: HostKinds::Workers,
        spend: 0,
        wake: WakePolicy::DEFAULT,
        documents: Box::new([]),
        parts: Box::new([]),
        policy: RunPolicy {
            instructions: Box::new([]),
            waiting: Duration::ZERO,
            resume: false,
            turns: 0,
            time: Duration::ZERO,
            reserve_turns: 0,
            reserve_time: Duration::ZERO,
            model: model(b"one"),
            alternatives: Box::new([model(b"two")]),
            subagents: None,
            later: None,
            inspect: false,
            modify: false,
            shell: false,
            agents: false,
            call_timeout: Duration::ZERO,
            tools: Tools(0),
        },
    }
}

#[test]
fn a_larger_later_order_refuses_only_the_later_wake() {
    // The later main is 12 bytes; its two alternatives cost 14 names bytes + 10 framing each.
    const LATER_BYTES: u64 = 12 + 2 * (14 + 10);
    let mut charter = charter();
    charter.policy.later = Some(Box::new(CharterLater {
        model: model(b"later-main-0"),
        alternatives: Box::new([model(b"later-choice-1"), model(b"later-choice-2")]),
        subagents: None,
    }));
    let mut host = HostPart {
        bound: None,
        least_brief: 0,
        allowance: LATER_BYTES,
        fixed: Cost::ZERO,
        model: Cost { owned: 10, encoded: 10, ..Cost::ZERO },
        more: Cost::ZERO,
        speed: Cost::ZERO,
        speed_alias: Cost::ZERO,
        always: Cost::ZERO,
        families: [Cost::ZERO; 12],
        asking: Cost::ZERO,
        asking_settings: Cost::ZERO,
        declaration_override: None,
        inspect: 0,
        modify: 0,
        shell: 0,
        agents: 0,
        floor: Cost::ZERO,
        text: RenderedText {
            instructions_end: 0,
            instructions_end_after_newline: 0,
            alternatives_frame: 0,
            alternative_name_frame: 0,
            alternative_separator: 0,
            last_alternative_separator: 0,
        },
    };
    assert_eq!(host.check(&charter), Ok(()));
    host.allowance -= 1;
    assert_eq!(
        host.check(&charter),
        Err(Refusal::Fixed(Fixed {
            charter: 5,
            wake: Reasons(Reasons::ALL.0 & !Reasons::FIRST.0),
            measure: Measure::Owned,
            bytes: LATER_BYTES,
            allowance: LATER_BYTES - 1,
            floor: 0,
        })),
    );
    charter.policy.resume = true;
    assert_eq!(host.check(&charter), Ok(()));
}

#[test]
fn the_encoded_bound_counts_the_records_and_offers_of_every_list() {
    let mut charter = charter();
    let room = Room {
        fixed: Some(0),
        model: ModelSize {
            fixed: 10,
            endpoint_bytes: 0,
            model_bytes: 128,
            effort_bytes: 32,
            speed_bytes: 0,
            aliases: 0,
            alias_bytes: 0,
            alias_frame: 0,
        },
        alternatives: 8,
        encoded_alternatives: 8,
        tools: List::uncapped(),
        ceiling: u64::MAX,
    };
    // Price one main and one sub-agent per named record at the widest model's size.
    let chosen = model(b"specialist");
    assert_eq!(room.encoded_bound(&charter, &[]), Some(3 * (10 + 3)));
    charter.policy.subagents = Some(Box::new([chosen.clone()]));
    assert_eq!(room.encoded_bound(&charter, &[]), Some(4 * (10 + 10)));

    charter.policy.later = Some(Box::new(CharterLater {
        model: model(b"three"),
        alternatives: Box::new([model(b"four")]),
        subagents: Some(Box::new([model(b"later-specialist")])),
    }));
    charter.policy.resume = true; // Stored lists count even if neither wake takes them.
    assert_eq!(room.encoded_bound(&charter, &[]), Some(7 * (10 + 16)));

    let row = |number, model| CatalogueModel {
        number,
        model,
        shown: None,
        description: None,
        picker: false,
        withdrawn: false,
        source: ModelSource::Stock,
        estimated: false,
        first_read: None,
    };
    let offered = Model { effort: Some(b"long-effort".as_slice().into()), ..chosen };
    let unoffered = model(b"a-much-longer-unnamed-model");
    assert_eq!(room.encoded_bound(&charter, &[row(1, offered), row(2, unoffered)]), Some(7 * (10 + 10 + 11)));
}
