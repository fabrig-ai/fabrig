//! Both maximal wakes and the charter's boundaries (temper/docs/design/domain/agent/room.md, 4.2–4.3).
use super::{Cost, HostPart, Measure, WAKES, Wake, WakeRoom, check_configured};
use jig_domain_core_vocabulary::{
    Charter, CharterPart, Model, Speed, settings::charters::CharterLater, tasks::Reasons,
};
use jig_test_profile::start_values::charter;

// A synthetic host part isolates the admission boundary from smith's measured table.
const ZERO: Cost = Cost { rendered: 0, owned: 0, encoded: 0 };
const HOST: HostPart = HostPart { bound: Some(3_048), allowance: u64::MAX, ..HostPart::EMPTY };
// 3,048 - (999 instruction bytes + two line-ending bytes) = 2,047.
const WORDS: &[u8] =
    b"charter 1 on a first wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048";

fn parts(bytes: u32) -> Box<[CharterPart]> {
    Box::new([CharterPart { on: Reasons::FIRST, instructions: filled(bytes) }])
}

fn filled(len: u32) -> Box<[u8]> {
    let mut bytes = skein_lib::List::with_capacity(len);
    for _ in 0..len {
        bytes.push(b'x').expect("one byte per reserved slot");
    }
    bytes.into_boxed()
}

#[test]
fn room_sums_parts_that_share_a_wake() {
    let mut charter = charter();
    charter.policy.instructions = Box::new([]);
    assert!(charter.policy.resume, "as a standing session reads it");
    let host = HostPart { allowance: 250, floor: Cost { owned: 140, encoded: 140, ..ZERO }, ..HOST };
    let base = host.on_wake(&charter, Wake::First.reasons());
    let part = |on| CharterPart { on, instructions: filled(100) };
    let cost = |charter: &Charter| {
        WAKES.map(|wake| {
            let cost = host.on_wake(charter, wake.reasons());
            (cost.owned - base.owned, cost.encoded - base.encoded)
        })
    };

    charter.parts = Box::new([part(Reasons::FIRST)]);
    assert_eq!(cost(&charter), [(102, 102), (0, 0)]);
    charter.parts = Box::new([part(Reasons::NOTHING_AWAITED)]);
    assert_eq!(cost(&charter), [(0, 0), (102, 102)]);
    charter.parts = Box::new([part(Reasons::FIRST), part(Reasons::NOTHING_AWAITED)]);
    assert_eq!(cost(&charter), [(102, 102); 2]);
    assert_eq!(host.check(&charter), Ok(()));

    charter.parts[1].on = Reasons::NEWS.union(Reasons::TIMER);
    assert_eq!(cost(&charter), [(204, 204), (102, 102)]);
    assert_eq!(host.check(&charter).unwrap_err().words().as_ref(), b"charter 1 on a first wake is 212 bytes owned before its brief, leaving its brief 38 of the 140 its floor needs; trim its text, parts or tool families");

    charter.parts[0].on = Reasons::FIRST.union(Reasons::WORDS);
    charter.parts[1].on = Reasons::WORDS;
    assert_eq!(cost(&charter), [(204, 204); 2]);
    assert_eq!(host.check_fixed(&charter).unwrap_err().wake, Wake::First);
    charter.parts[0].on = Reasons::NOTHING_AWAITED;
    assert_eq!(host.check_fixed(&charter).unwrap_err().wake, Wake::Later);
}

#[test]
fn fixed_room_on_the_first_wake_fits_at_the_floor_and_allowance() {
    let mut charter = charter();
    charter.policy.instructions = Box::new([]);
    for (allowance, floor, words) in [
        (150, 40, b"charter 1 on a first wake is 111 bytes owned before its brief, leaving its brief 39 of the 40 its floor needs; trim its text, parts or tool families".as_slice()),
        (110, 0, b"charter 1 on a first wake is 111 bytes owned before its brief, past its allowance of 110; trim its text, parts or tool families".as_slice()),
    ] {
        let host = HostPart { allowance, floor: Cost { owned: floor, ..ZERO }, ..HOST };
        charter.parts = parts(100);
        assert_eq!(host.check(&charter), Ok(()));
        charter.parts = parts(101);
        assert_eq!(host.check(&charter).unwrap_err().words().as_ref(), words);
    }
}

#[test]
fn each_rendered_wake_requires_2048_bytes_and_the_first_refusal_wins() {
    let mut charter = charter();
    charter.policy.instructions = Box::new([]);
    for (wake, words) in [
        (Wake::First, WORDS),
        (
            Wake::Later,
            b"charter 1 on a later wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048"
                .as_slice(),
        ),
    ] {
        charter.parts = parts(996); // 996 + two joining and two closing bytes.
        charter.parts[0].on = match wake {
            Wake::First => Reasons::FIRST,
            Wake::Later => Reasons::NOTHING_AWAITED,
        };
        assert_eq!(HOST.check(&charter), Ok(()));
        charter.parts[0].instructions = filled(997);
        assert_eq!(HOST.check(&charter).unwrap_err().words().as_ref(), words);
    }
    charter.parts = Box::new([
        CharterPart { on: Reasons::FIRST, instructions: filled(996) },
        CharterPart { on: Reasons::NOTHING_AWAITED, instructions: filled(996) },
    ]);
    assert_eq!(HOST.check(&charter), Ok(()), "disjoint parts each leave 2,048 bytes");
    // First is refused even if later leaves still less room.
    charter.parts[0].instructions = filled(997);
    charter.parts[1].instructions = filled(998);
    assert_eq!(HOST.check(&charter).unwrap_err().words().as_ref(), WORDS);
}

fn two_phases() -> Charter {
    let mut charter = charter();
    charter.number = 5;
    charter.policy.instructions = Box::new([]);
    charter.policy.resume = false;
    let model = |name: &[u8]| Model { name: name.into(), ..charter.policy.model.clone() };
    charter.policy.later = Some(Box::new(CharterLater {
        model: model(b"later-main-0"),
        alternatives: Box::new([model(b"later-choice-1"), model(b"later-choice-2")]),
        subagents: None,
    }));
    charter
}

#[test]
fn later_order_refuses_that_wake_unless_the_charter_resumes() {
    const BYTES: u64 = 12 + 14 + 14 + 2 * 10;
    let mut charter = two_phases();
    let mut host = HostPart { allowance: BYTES, model: Cost { owned: 10, encoded: 10, ..ZERO }, ..HOST };
    assert_eq!(host.check(&charter), Ok(()));
    assert_eq!(check_configured(&host, &charter), Ok(()));
    host.allowance -= 1;
    let refusal = host.check(&charter).unwrap_err();
    assert_eq!(refusal.words().as_ref(), b"charter 5 on a later wake is 60 bytes owned before its brief, past its allowance of 59; trim its text, parts or tool families");
    assert_eq!(check_configured(&host, &charter), Err(refusal));

    charter.policy.resume = true;
    assert_eq!(host.on_wake(&charter, Wake::Later.reasons()), host.on_wake(&charter, Wake::First.reasons()));
    assert_eq!(host.check(&charter), Ok(()));
    assert_eq!(check_configured(&host, &charter), Ok(()));
}

#[test]
fn a_subagent_in_the_order_costs_another_record() {
    let mut charter = two_phases();
    let mut model = charter.policy.model.clone();
    model.name = b"shared".as_slice().into();
    model.effort = Some(b"high".as_slice().into());
    model.speed = Some(b"fast".as_slice().into());
    model.speeds = Box::new([Speed {
        name: b"fast".as_slice().into(),
        also: Box::new([b"quick".as_slice().into()]),
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
    }]);
    charter.policy.alternatives = Box::new([model.clone()]);
    let host = HostPart {
        model: Cost { owned: 100, encoded: 50, ..ZERO },
        speed: Cost { owned: 20, encoded: 10, ..ZERO },
        speed_alias: Cost { owned: 4, encoded: 2, ..ZERO },
        ..HOST
    };
    let ordinary = host.on_wake(&charter, Wake::First.reasons());
    let later = host.on_wake(&charter, Wake::Later.reasons());
    charter.policy.subagents = Some(Box::new([model]));
    let counted = host.on_wake(&charter, Wake::First.reasons());
    let payload = 6 + 4 + 4 + 5; // Name, effort, speed and alias.
    let extra = host.model.plus(host.speed).plus(host.speed_alias);
    assert_eq!(counted.owned - ordinary.owned, extra.owned + payload);
    assert_eq!(counted.encoded - ordinary.encoded, extra.encoded + payload);
    assert_eq!(counted.rendered - ordinary.rendered, skein_lib::len_u64(b" or `shared`".len()));
    assert_eq!(host.on_wake(&charter, Wake::Later.reasons()).owned - later.owned, extra.owned + payload);
    let host = HostPart { allowance: later.owned + extra.owned + payload - 1, ..host };
    assert_eq!(check_configured(&host, &charter), host.check(&charter));
    assert_eq!(host.check_fixed(&charter).unwrap_err().wake, Wake::Later);

    // An explicit empty later list does not inherit the first phase's list.
    charter.policy.later.as_mut().unwrap().subagents = Some(Box::new([]));
    assert_eq!(host.on_wake(&charter, Wake::Later.reasons()), later);
    assert_eq!(check_configured(&host, &charter), Ok(()));
}

#[test]
fn later_offer_sets_the_rendered_room() {
    let charter = two_phases();
    let offer = skein_lib::len_u64(b"run's main LLM, or pick from: `later-choice-1` or `later-choice-2`.\n".len());
    let mut host = HostPart { bound: Some(super::BRIEF_ROOM + offer), ..HOST };
    assert_eq!(host.non_brief(&charter, Wake::First.reasons()), 0);
    assert_eq!(host.non_brief(&charter, Wake::Later.reasons()), offer);
    assert_eq!(host.room(&charter), super::BRIEF_ROOM);
    assert_eq!(host.check(&charter), Ok(()));
    assert_eq!(check_configured(&host, &charter), Ok(()));
    host.bound = Some(super::BRIEF_ROOM + offer - 1);
    let refusal = host.check(&charter).unwrap_err();
    assert_eq!(
        refusal.words().as_ref(),
        b"charter 5 on a later wake leaves its brief 2,047 bytes of its host part's 2,115; it needs at least 2,048"
    );
    assert_eq!(check_configured(&host, &charter), Err(refusal));
}

#[test]
fn project_words_get_the_room_each_phase_leaves() {
    let charter = two_phases();
    let host = HostPart { bound: None, allowance: 100, model: Cost { encoded: 10, ..ZERO }, ..HOST };
    assert_eq!(
        host.word_rooms(&charter),
        [
            WakeRoom { wake: Wake::First, bytes: Some(92), measure: Measure::Owned },
            WakeRoom { wake: Wake::Later, bytes: Some(40), measure: Measure::Encoded },
        ]
    );
    // The prospective project's words can add up to two closing bytes.
    let host = HostPart { bound: Some(super::BRIEF_ROOM + 80), allowance: 200, ..host };
    assert_eq!(
        host.word_rooms(&charter),
        [
            WakeRoom { wake: Wake::First, bytes: Some(78), measure: Measure::Rendered },
            WakeRoom { wake: Wake::Later, bytes: Some(10), measure: Measure::Rendered },
        ]
    );
}
