//! Answer/cancel schedules with a full flight table (skein/docs/design/net/mcp.md, 4, 9 and 10).

use serde_json::{Value, json};
use skein_lib::Rng;
use skein_mcp::CallId;
use skein_world::{sweep::cases, this_test};

use super::{
    corpus::{CAPABILITIES, VERSION, WEATHER},
    peer::{CALLS, Peer, STATES, State, pick},
    wire::Id,
};

const CASES: u64 = 32;

#[test]
fn calls_and_cancels_in_seeded_order() {
    cases(this_test!("calls_and_cancels_in_seeded_order"), 0..CASES, |seed| {
        for state in STATES {
            let mut rng = Rng::new(seed);
            let mut peer = Peer::new(state);
            let modern = matches!(state, State::Unsettled) || rng.chance(500);
            if matches!(state, State::Ended) {
                peer.send(&request(&Id::Integer(0), modern)).quiet();
                continue;
            }
            schedule(&mut peer, modern, &mut rng);
        }
        Ok::<(), std::convert::Infallible>(())
    })
    .expect("the flight bound counts cancelled calls until they are answered");
}

struct Pending {
    call: CallId,
    id: Id,
    cancelled: bool,
}

fn schedule(peer: &mut Peer, modern: bool, rng: &mut Rng) {
    let mut pending = Vec::new();
    for slot in 0..CALLS {
        // Two ids have the same digits but different JSON types.
        let id = match slot {
            0 => Id::Integer(1),
            1 => Id::String("1".into()),
            _ => Id::String(format!("slot-{slot}")),
        };
        let request = request(&id, modern);
        let step = peer.send(&request);
        let [call] = step.calls.as_slice() else { panic!("a slot is free: {step:?}") };
        assert!(step.write.is_none() && step.cancels.is_empty());
        if slot == 0 {
            let duplicate = peer.send(&request);
            assert!(duplicate.calls.is_empty() && duplicate.cancels.is_empty());
            assert_eq!(duplicate.write.expect("in-flight id refused").single().body["error"]["code"], -32600);
        }
        pending.push(Pending { call: *call, id, cancelled: false });
    }

    cancel(peer, &mut pending[pick(rng, CALLS)]);
    // A Cancel frees the request id, not its call slot. Test overload after
    // the cancellation, before any of the host's answers have been given.
    let busy = peer.send(&request(&Id::String("overflow".into()), modern));
    assert!(busy.calls.is_empty() && busy.cancels.is_empty());
    assert_eq!(busy.write.expect("busy call answered immediately").single().body["result"]["isError"], true);

    while !pending.is_empty() {
        if rng.chance(500) {
            let target = pick(rng, pending.len());
            cancel(peer, &mut pending[target]);
        }
        let active = pending.swap_remove(pick(rng, pending.len()));
        let reply = peer.answer(active.call, rng);
        if active.cancelled {
            assert!(reply.is_none(), "late tool answer wrote after cancellation: {reply:?}");
        } else {
            assert_eq!(reply.expect("live call answered").single().id.as_ref(), Some(&active.id));
        }
        peer.cancel(&active.id).quiet(); // The same notification loses after answer.
    }
    assert_eq!(peer.end(), []);
}

fn cancel(peer: &mut Peer, pending: &mut Pending) {
    let step = peer.cancel(&pending.id);
    assert!(step.write.is_none() && step.calls.is_empty());
    if pending.cancelled {
        step.quiet();
    } else {
        assert_eq!(step.cancels, [pending.call]);
        pending.cancelled = true;
    }
}

fn request(id: &Id, modern: bool) -> Value {
    let mut request = json!({"jsonrpc": "2.0", "id": id.json(), "method": "tools/call", "params": {"name": WEATHER}});
    if modern {
        request["params"]["_meta"] = json!({(VERSION): "2026-07-28", (CAPABILITIES): {}});
    }
    request
}
