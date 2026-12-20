//! Submission batches and completion capacity.

use std::collections::BTreeMap;

use skein_io::kernel::{Done, Op, Submit};
use skein_lib::{Queue, Token};
use skein_scratch::Scratch;

use super::super::Ring;
use crate::{Config, Wait, open_root, ring_bytes};

#[test]
fn ring_stages_a_batch_and_holds_all_completions() {
    const PAGE: u64 = 4096;
    // Queue sizes below, at and above the 64-entry batch, and for an agent.
    for (operations, sq, cq) in [(1, 1, 1), (64, 64, 64), (65, 64, 128), (512, 64, 512), (4942, 64, 8192)] {
        let ring = Ring::open(Config { operations }).expect("open the ring");
        let params = ring.ring.params();
        assert_eq!(params.sq_entries(), sq, "SQ for {operations} operations");
        assert_eq!(params.cq_entries(), cq, "CQ for {operations} operations");
        // Round the two regions independently using the kernel's queue sizes.
        let sq = u64::from(params.sq_entries());
        let cq = u64::from(params.cq_entries());
        let pages = (64 + 16 * cq + 4 * sq).div_ceil(PAGE) + (64 * sq).div_ceil(PAGE);
        assert_eq!(ring_bytes(operations), pages * PAGE, "pinned bytes for {operations} operations");
    }
}

#[test]
fn one_submit_accepts_and_completes_more_than_a_batch() {
    // Three 64-entry batches and an eight-entry tail, within the in-flight bound.
    const RECORDS: u32 = 200;
    const OPERATIONS: u32 = 256;
    let scratch = Scratch::new("ring-close-batch");
    let mut ring = Ring::open(Config { operations: OPERATIONS }).expect("open the ring");
    let mut submissions = Queue::with_capacity(RECORDS);
    let mut expected = BTreeMap::new();
    for record in 0..RECORDS {
        // Close uses an SQ entry and needs no I/O before it can complete.
        let fd = open_root(scratch.path()).expect("open a directory descriptor for Close");
        let op = Token::new(u64::from(record));
        expected.insert(op, fd);
        submissions.push(Submit { op, kind: Op::Close { fd } });
    }
    ring.submit(&mut submissions, Wait::Forever);
    assert!(submissions.is_empty(), "one submit accepts all {RECORDS} records");

    let mut completions = Queue::with_capacity(RECORDS);
    ring.reap(&mut completions);
    assert_eq!(completions.len(), RECORDS, "reap every submitted record after one submit");
    while let Some(answer) = completions.pop() {
        let fd = expected.remove(&answer.op).expect("each submitted token completes once");
        assert_eq!(answer.kind, Op::Close { fd }, "reap the original record");
        assert_eq!(answer.result, Ok(Done::Nothing), "the descriptor was closed");
    }
}
