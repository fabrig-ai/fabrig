//! A settled record owns tool and answer bytes; its live address is transient (protocol/store/records.md, 1).
use crate::tests::*;

fn settled(answer: SettledAnswer) -> SettledCall {
    SettledCall { serial: 0, tool: b"tool".as_slice().into(), answer }
}

#[test]
fn a_settled_calls_owned_bytes_are_tool_and_answer_alone() {
    // Four bytes of tool and six bytes of host body or delivery evidence.
    const OWNED: u64 = 10;
    for answer in [
        SettledAnswer::Host { error: false, body: b"answer".as_slice().into() },
        SettledAnswer::Delivery { outcome: DeliveryOutcome::Delivered, evidence: b"proof!".as_slice().into() },
    ] {
        assert_eq!(settled(answer).owned_bytes(), Some(OWNED));
    }
}

#[test]
fn a_repeated_settlement_returns_the_first_rendering_even_after_restore() {
    use crate::runs::conversation::settle;

    let (mut core, limits) = make_tree();
    let key = CallKey { task: 1, attempt: 2, completion: 3, position: 4 };
    core.call_parts.insert(key, CallPart::Unavailable).expect("a retained call part");
    let first = settled(SettledAnswer::Host { error: false, body: b"first".as_slice().into() });
    let second = settled(SettledAnswer::Host { error: true, body: b"second".as_slice().into() });
    let (first, row) = settle(&mut core, &limits, key, first).expect("the first settlement fits");
    let serial = core.counters.deployment.calls;
    let row = row.expect("the call is written");
    assert_eq!(row.settled.as_ref(), Some(&first));
    assert_eq!(first.serial, serial);
    assert_eq!(settle(&mut core, &limits, key, second.clone()).expect("the call can replay"), (first.clone(), None));
    assert_eq!(core.counters.deployment.calls, serial);

    let deployment = core.counters.next_commit();
    let mut restored = new_core(config(41), &limits).expect("configured core");
    let _begin = restored.start_begin(false, Wall::EPOCH);
    assert_eq!(
        restored.restore_core(CoreRecord::Deployment(deployment), &limits),
        Restored::Deployment { commits: deployment.commits }
    );
    assert_eq!(restored.restore_core(CoreRecord::Call(row), &limits), Restored::Live);
    assert_eq!(settle(&mut restored, &limits, key, second).expect("the restored call can replay"), (first, None));
    assert_eq!(restored.counters.deployment.calls, serial);
}
