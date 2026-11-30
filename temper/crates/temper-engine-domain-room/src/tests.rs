//! Both maximal wakes and the charter's boundaries (temper/docs/design/domain/agent/room.md, 4.2–4.3).
use super::{Cost, HostPart, WAKES, Wake};
use jig_domain_core_vocabulary::{Charter, CharterPart};
use jig_domain_tasks::Reasons;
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
