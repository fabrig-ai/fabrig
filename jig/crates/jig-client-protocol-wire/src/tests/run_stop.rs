//! Run-end metadata on activity lines (jig/docs/design/domain/tasks/lifecycle.md, 12.1).
use super::fixtures;
use crate::*;
use skein_lib::{Duration, List, Reader};

const ATTEMPT: u64 = 3;
// The two description bounds in jig/docs/design/domain/tasks/lifecycle.md, 12.1.
const COMMANDS: u32 = 16;
const DESCRIPTION_BYTES: u32 = 256;

fn run_end(bound: RunBound, commands: u32, description_bytes: u32) -> ActivityRunEnded {
    let mut cut = List::with_capacity(commands);
    for _ in 0..commands {
        cut.push(fixtures::ceiling_text(description_bytes)).expect("reserved description list");
    }
    ActivityRunEnded { attempt: ATTEMPT, end: RunEnd::Parked, spent: 0, bound: Some(bound), cut }
}

#[test]
fn each_run_bound_crosses_with_the_full_description_list() {
    for bound in [
        RunBound::Turns(RunBoundTurns { value: u32::MAX }),
        RunBound::Time(RunBoundTime { value: Duration::from_secs(3_600) }),
        RunBound::Spend(RunBoundSpend { value: u64::MAX }),
    ] {
        let line = run_end(bound, COMMANDS, DESCRIPTION_BYTES);
        let bytes = fixtures::encoded(&line);
        assert_eq!(ActivityRunEnded::decode(&CEILINGS, &mut Reader::new(&bytes)), Ok(line));
    }
}

#[test]
fn run_end_refuses_cut_descriptions_past_either_wire_bound() {
    for (count, length) in [(COMMANDS + 1, DESCRIPTION_BYTES), (COMMANDS, DESCRIPTION_BYTES + 1)] {
        let line = run_end(RunBound::Turns(RunBoundTurns { value: 1 }), count, length);
        assert_eq!(line.encode(&CEILINGS), Err(paths::ACTIVITY_RUN_ENDED_CUT.problem(skein_codec::Reason::Bound)));
    }
}
