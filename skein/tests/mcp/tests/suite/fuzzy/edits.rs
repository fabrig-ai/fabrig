//! Counted edits to the MCP corpus (skein/docs/design/net/mcp.md, 12).

use skein_checks::{Mutation, MutationBatch, mutation};
use skein_lib::Rng;
use skein_world::sweep::{Test, cases};

use super::{
    corpus::{PING, ROWS},
    peer::pick,
};

const EDITS: u64 = 6;

pub(super) fn judge_edits(test: Test, mut judge: impl FnMut(Vec<u8>, u64)) {
    let rows = u64::try_from(ROWS.len()).expect("small corpus");
    let mut judged = MutationBatch::default();
    // Gate seeds run each (row, edit) pair once; replay uses the same mapping.
    cases(test, 0..rows * EDITS, |seed| {
        let mut rng = Rng::new(seed);
        let row = usize::try_from((seed / EDITS) % rows).expect("index within the corpus");
        judged.judge(edit(ROWS[row], seed % EDITS, &mut rng), |stream| judge(stream, rng.state()));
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
