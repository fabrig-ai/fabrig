//! The maximal sets of reasons and the room left on each (temper/docs/design/domain/agent/room.md, 4.3 and 4.6).

use crate::{BRIEF_ROOM, HostPart};
use jig_domain_core_vocabulary::{Charter, CharterPart, tasks::Reasons};
use skein_lib::len_u64;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Wake {
    First,
    Later,
}

/// More reasons can only select more parts; these two sets cover every possible run.
pub const WAKES: [Wake; 2] = [Wake::First, Wake::Later];

impl Wake {
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::First => b"first",
            Self::Later => b"later",
        }
    }

    #[must_use]
    pub const fn reasons(self) -> Reasons {
        match self {
            Self::First => Reasons(Reasons::ALL.0 & !Reasons::NOTHING_AWAITED.0),
            Self::Later => Reasons(Reasons::ALL.0 & !Reasons::FIRST.0),
        }
    }

    /// The byte count of jig's joined instructions on this wake.
    #[must_use]
    pub fn word_bytes(self, instructions: &[u8], parts: &[CharterPart]) -> u64 {
        Joined::of(instructions, parts, self.reasons()).bytes
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Measure {
    Owned,
    Encoded,
    Rendered,
}

impl Measure {
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Owned => b"owned",
            Self::Encoded => b"encoded",
            Self::Rendered => b"rendered",
        }
    }
}

/// Room for a project's joined words in the limiting measure on one wake.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WakeRoom {
    pub wake: Wake,
    /// None if the charter fails on this wake even without project words.
    pub bytes: Option<u64>,
    pub measure: Measure,
}

impl WakeRoom {
    /// A snapshot with no effective byte limits on its wakes.
    pub const UNBOUNDED: [Self; 2] = {
        let [first, later] = WAKES;
        [
            Self { wake: first, bytes: Some(u64::MAX), measure: Measure::Owned },
            Self { wake: later, bytes: Some(u64::MAX), measure: Measure::Owned },
        ]
    };
}

pub(super) struct Joined {
    pub(super) bytes: u64,
    pub(super) tail: u64,
    has_part: bool,
}

impl Joined {
    pub(super) fn of(instructions: &[u8], parts: &[CharterPart], reasons: Reasons) -> Self {
        let mut bytes = len_u64(instructions.len());
        let mut newline = instructions.ends_with(b"\n");
        let mut has_part = false;
        for part in parts {
            if part.on.meets(reasons) {
                bytes = bytes.saturating_add(2).saturating_add(len_u64(part.instructions.len()));
                newline = part.instructions.is_empty() || part.instructions.ends_with(b"\n");
                has_part = true;
            }
        }
        // Smith ends nonempty literal instructions with a blank line.
        let tail = if bytes == 0 {
            0
        } else if newline {
            1
        } else {
            2
        };
        Self { bytes, tail, has_part }
    }
}

impl HostPart {
    /// The charter with only its overlay's words, before jig prepends a project's instructions and parts.
    #[must_use]
    pub fn word_rooms(&self, overlay: &Charter) -> [WakeRoom; 2] {
        let [first, later] = WAKES;
        [self.word_room(overlay, first), self.word_room(overlay, later)]
    }

    fn word_room(&self, overlay: &Charter, wake: Wake) -> WakeRoom {
        let instructions = &overlay.policy.instructions;
        let reasons = wake.reasons();
        let joined = Joined::of(instructions, &overlay.parts, reasons);
        let fixed = self.fixed_without_words(overlay, reasons).plus(crate::word_cost(joined.bytes));
        // Nonempty project instructions may need a blank line before the overlay's.
        let join = if instructions.is_empty() { 0 } else { 2 };
        // The encoding's instructions length is fixed-width, so growth adds only the payload.
        let owned = remaining(self.allowance.checked_sub(self.floor.owned), fixed.owned, join);
        let encoded = remaining(self.allowance.checked_sub(self.floor.encoded), fixed.encoded, join);
        let mut room = WakeRoom { wake, bytes: owned, measure: Measure::Owned };
        if encoded < room.bytes {
            room = WakeRoom { wake, bytes: encoded, measure: Measure::Encoded };
        }
        if let Some(bound) = self.bound {
            // A selected overlay part always supplies the tail. Without one, a project
            // instruction or part can supply a new tail costing up to two bytes.
            let extra = if joined.has_part { 0 } else { 2_u64.saturating_sub(joined.tail) };
            let rendered = remaining(
                bound.checked_sub(BRIEF_ROOM),
                self.rendered(overlay, joined, reasons),
                join.saturating_add(extra),
            );
            if rendered < room.bytes {
                room = WakeRoom { wake, bytes: rendered, measure: Measure::Rendered };
            }
        }
        room
    }
}

fn remaining(bound: Option<u64>, base: u64, overhead: u64) -> Option<u64> {
    // Distinguish a passing empty file from an overlay that already fails on its own.
    Some(bound?.checked_sub(base)?.saturating_sub(overhead))
}

/// Room for all of a project's words and parts, under jig's charter bounds.
#[must_use]
pub fn whole_room(base: &Charter, run_bytes: u32, charter_parts: u32) -> (Option<u64>, u32) {
    let held = u32::try_from(base.parts.len()).expect("bounded overlay parts");
    let parts = charter_parts.saturating_sub(held);
    let bytes = if held > charter_parts { None } else { whole_bytes(base, run_bytes) };
    (bytes, parts)
}

fn whole_bytes(base: &Charter, run_bytes: u32) -> Option<u64> {
    use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
    // All project words could be instructions. Reserve their join to the
    // overlay; parts already pay their own joins in jig's count.
    let join = if base.policy.instructions.is_empty() { 0 } else { 2 };
    let jig = policy_owned_bytes(&base.policy)?.checked_add(parts_owned_bytes(&base.parts)?)?;
    Some(u64::from(run_bytes).checked_sub(jig)?.saturating_sub(join))
}
