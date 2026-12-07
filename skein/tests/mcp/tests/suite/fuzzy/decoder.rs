//! Arbitrary streams and byte edits to the MCP corpus in every initial state.

use skein_checks::{Mutation, MutationBatch, mutation};
use skein_lib::Rng;
use skein_mcp::Line;
use skein_world::{sweep::cases, this_test};

use super::{
    corpus::{PING, ROWS},
    peer::{LINE_BYTES, Peer, STATES, pick},
    wire::{Input, Reply, split},
};

const BYTE_CASES: u64 = 128;
const EDITS: u64 = 6;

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
    let rows = u64::try_from(ROWS.len()).expect("small corpus");
    let mut judged = MutationBatch::default();
    // Gate seeds run each (row, edit) pair once; replay uses the same mapping.
    cases(this_test!("mutated_messages_in_every_state"), 0..rows * EDITS, |seed| {
        let mut rng = Rng::new(seed);
        let row = usize::try_from((seed / EDITS) % rows).expect("index within the corpus");
        judged.judge(edit(ROWS[row], seed % EDITS, &mut rng), |mut stream| {
            stream.push(b'\n');
            // A known frame checks recovery after oversized or malformed frames.
            stream.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"after\",\"method\":\"ping\"}\r\n");
            sweep(&stream, rng.state());
        });
        Ok::<(), std::convert::Infallible>(())
    })
    .expect("edited messages stay within the wire and step bounds");
    judged.finish();
}

fn edit(source: &[u8], operation: u64, rng: &mut Rng) -> Mutation<Vec<u8>> {
    let mut bytes = source.to_vec();
    let at = pick(rng, bytes.len());
    match operation {
        0 => return bytes.into(), // Also read each unedited row.
        1 => {
            // Cut to a prefix or suffix; neither retains the entire input.
            if rng.chance(500) {
                bytes.truncate(at);
            } else {
                bytes = bytes[at + 1..].to_vec();
            }
        }
        2 => {
            // Splice from the standalone examples, keeping at most one call
            // candidate in an array. This also holds for fresh campaign seeds.
            let other = ROWS[pick(rng, ROWS.len())];
            let other = if other.starts_with(b"[") { PING } else { other };
            bytes.truncate(at);
            bytes.extend_from_slice(&other[pick(rng, other.len())..]);
        }
        3 => bytes[at] ^= 1 << pick(rng, 8),
        4 => {
            let inserted = if rng.chance(250) { b'\n' } else { rng.next_u64().to_le_bytes()[0] };
            bytes.insert(pick(rng, bytes.len() + 1), inserted);
        }
        5 => {
            bytes.remove(at);
        }
        _ => unreachable!("one of EDITS operations"),
    }
    mutation(bytes)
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
