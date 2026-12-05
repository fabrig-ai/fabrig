//! The limit and cut facts named at a run's end (temper/docs/design/client/tui/pages/run-end.md, 1 and 3).
use super::{Word, Words};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Duration, List, bytes::copy_of};
use skein_ui::phrases::Hole;

/// The `ActivityRunEnded.cut` item ceiling (jig/docs/design/protocol/client/wire.md, 1).
pub const DESCRIPTION_BYTES: u32 = 256;
/// One decimal u64 and " minute", the longest unit.
pub(super) const LIMIT_LABEL_BYTES: u32 = 27;

const HOUR: u64 = Duration::from_secs(3_600).as_nanos();
const MINUTE: u64 = Duration::from_secs(60).as_nanos();

#[must_use]
pub const fn parked_or_failed(end: &c::RunEnd) -> bool {
    match end {
        c::RunEnd::Parked | c::RunEnd::Failed { .. } => true,
        c::RunEnd::Finished | c::RunEnd::Cancelled | c::RunEnd::Refused | c::RunEnd::Suspended { .. } => false,
    }
}

/// The measured limit's adjectival label; a spent budget takes its own wording.
#[must_use]
pub fn limit_label(words: &Words, bound: c::RunBound) -> Option<Box<[u8]>> {
    let (unit, amount) = match bound {
        c::RunBound::Turns(turns) => (Word::RunLimitTurns, u64::from(turns)),
        c::RunBound::Time(time) => {
            let nanos = time.as_nanos();
            if nanos != 0 && nanos.rem_euclid(HOUR) == 0 {
                (Word::RunLimitHours, nanos.div_euclid(HOUR))
            } else {
                (Word::RunLimitMinutes, nanos.div_euclid(MINUTE))
            }
        }
        c::RunBound::Spend(_) => return None,
    };
    Some(words.say(unit, &[Hole::Number(amount)]))
}

#[derive(Debug)]
pub enum Cut {
    None,
    Named { description: Box<[u8]>, more: u64 },
    Unnamed { count: u64 },
}

impl Cut {
    #[must_use]
    pub fn read(cut: &List<c::Text>) -> Self {
        let count = u64::from(cut.len());
        for description in cut {
            if !description.bytes().is_empty() {
                return Self::Named { description: copy_of(description.bytes()), more: count.saturating_sub(1) };
            }
        }
        if count == 0 { Self::None } else { Self::Unnamed { count } }
    }
}
