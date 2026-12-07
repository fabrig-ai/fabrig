//! Arbitrary streams and byte edits to the MCP corpus in every initial state.

use skein_lib::Rng;
use skein_mcp::Line;
use skein_world::{sweep::cases, this_test};

use super::{
    edits::judge_edits,
    peer::{LINE_BYTES, Peer, STATES, pick},
    wire::{Input, Reply, split},
};

const BYTE_CASES: u64 = 128;

#[test]
fn arbitrary_bytes_in_every_state() {
    cases(this_test!("arbitrary_bytes_in_every_state"), 0..BYTE_CASES, |seed| {
        let mut rng = Rng::new(seed);
        let len = pick(&mut rng, 3 * LINE_BYTES as usize + 1);
        let mut stream: Vec<u8> = (0..len).map(|_| rng.next_u64().to_le_bytes()[0]).collect();
        if rng.chance(500) {
            stream.push(b'\n');
        }
        sweep(&stream, rng.state());
        Ok::<(), std::convert::Infallible>(())
    })
    .expect("arbitrary bytes stay within the wire and step bounds");
}

#[test]
fn mutated_messages_in_every_state() {
    judge_edits(this_test!("mutated_messages_in_every_state"), |mut stream, seed| {
        stream.push(b'\n');
        // A known frame checks recovery after oversized or malformed frames.
        stream.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"after\",\"method\":\"ping\"}\r\n");
        sweep(&stream, seed);
    });
}

fn sweep(stream: &[u8], seed: u64) {
    for state in STATES {
        let mut chunks = Rng::new(seed);
        let mut answers = Rng::new(chunks.next_u64());
        let mut peer = Peer::new(state);
        split(stream, &mut chunks, |line| read(&mut peer, line, &mut answers));
        assert!(peer.end().is_empty(), "the sweep answered all calls");
    }
}

fn read(peer: &mut Peer, line: Line, rng: &mut Rng) {
    let input = Input::read(&line);
    let step = peer.line(line, &input);
    step.check_write(&input, peer.batching, None);
    assert!(step.cancels.is_empty(), "no earlier calls are outstanding");
    let [call] = step.calls.as_slice() else {
        assert!(step.calls.is_empty(), "the input has at most one call candidate: {input:?}");
        return;
    };
    assert!(step.write.is_none(), "a pending call cannot already have a reply");
    let mut candidates = input.members().iter().enumerate().filter(|(_, member)| member.is_call && member.id.is_some());
    let (index, member) = candidates.next().expect("Call belongs to a readable tools/call request");
    assert!(candidates.next().is_none(), "the corpus has only one call per frame");
    let id = member.id.as_ref().expect("the request id is readable");
    if rng.chance(500) {
        let step = peer.cancel(id);
        assert_eq!(step.cancels, [*call], "cancel must name the live call");
        assert_eq!(step.calls, []);
        if let Some(reply) = &step.write {
            assert!(matches!(reply, Reply::Batch(_)), "a cancel can only flush batch replies");
        }
        step.check_write(&input, peer.batching, Some(index));
        assert!(peer.answer(*call, rng).is_none(), "late tool answer wrote after cancellation");
    } else {
        let reply = peer.answer(*call, rng).expect("last live call completes its reply");
        assert_eq!(matches!(reply, Reply::Batch(_)), matches!(input, Input::Batch(_)));
        input.check(&reply, peer.batching, None);
        assert!(reply.responses().iter().any(|response| response.id.as_ref() == Some(id)), "missing tool answer");
    }
}
