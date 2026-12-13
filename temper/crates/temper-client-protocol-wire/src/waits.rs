//! Stable procedure wait codes (temper/docs/design/domain/forge/waits.md, 3).

pub const CHANGE_TAKING: u32 = 101;
pub const CHANGE_PRODUCING: u32 = 102;
pub const CHANGE_OPENING: u32 = 103;
pub const CHANGE_RECREATING: u32 = 104;
pub const CHANGE_REOPENING: u32 = 105;
pub const CHANGE_CHECKING: u32 = 106;
pub const CHANGE_GATING: u32 = 107;
pub const CHANGE_READY: u32 = 108;
pub const CHANGE_PREPARING: u32 = 109;
pub const CHANGE_CANCELLING_GATES: u32 = 110;
pub const CHANGE_QUEUED: u32 = 111;
pub const CHANGE_FIRST: u32 = 112;
pub const CHANGE_UPDATING: u32 = 113;
pub const CHANGE_WAITING_PRODUCER: u32 = 114;
pub const CHANGE_RESOLVING: u32 = 115;
pub const CHANGE_REPAIRING: u32 = 116;
pub const CHANGE_LANDING: u32 = 117;
pub const CHANGE_LANDED: u32 = 118;
pub const CHANGE_RED: u32 = 119;
pub const CHANGE_CLEARED: u32 = 120;
pub const CHANGE_UNCLEARED: u32 = 121;
pub const CHANGE_JUDGING: u32 = 122;

pub const LANDING_PREFIXES: u32 = 201;
pub const LANDING_OPEN: u32 = 202;
pub const LANDING_CLOSE: u32 = 203;
pub const LANDING_DELETE: u32 = 204;
pub const LANDING_POST: u32 = 205;
pub const LANDING_RUN: u32 = 206;
pub const LANDING_RECEIPT: u32 = 207;
pub const LANDING_MERGE: u32 = 208;
pub const LANDING_RECORD: u32 = 209;
pub const LANDING_ANCESTRY: u32 = 210;
pub const LANDING_READ: u32 = 211;
pub const LANDING_READY: u32 = 212;
pub const LANDING_JUDGEMENT: u32 = 213;
pub const LANDING_ROOM: u32 = 214;
pub const LANDING_READ_RUN: u32 = 215;
pub const LANDING_READ_JOB: u32 = 216;

pub const CLOSER_CLOSING: u32 = 301;
pub const CLOSER_LANDING: u32 = 302;
pub const CLOSER_REPORTING: u32 = 303;
pub const CLOSER_MAKING: u32 = 304;

pub const FOLLOW_READING: u32 = 401;
pub const FOLLOW_WATCHING: u32 = 402;
pub const FOLLOW_OWNER: u32 = 403;

pub const TIER_BRANCH: u32 = 502;
pub const TIER_DISPATCHING: u32 = 503;
pub const TIER_RUNNER: u32 = 504;
pub const TIER_RUNNING: u32 = 505;
pub const TIER_REPORT: u32 = 506;
pub const TIER_PROBING: u32 = 507;
pub const TIER_POSTING: u32 = 508;
pub const TIER_CLEANING_UP: u32 = 509;

pub const COPY_LANDING: u32 = 601;

pub const THING_ENTRY: u32 = 1;
pub const THING_TASK: u32 = 2;
pub const THING_PULL: u32 = 3;
pub const THING_RUN: u32 = 4;
pub const THING_GATE: u32 = 5;
pub const THING_ROLE: u32 = 6;
pub const THING_RULE: u32 = 7;
pub const THING_FORGE: u32 = 8;
pub const THING_LANDINGS: u32 = 9;
pub const THING_LANDING_MAKE: u32 = 10;
/// The refused train's retry, a wall in nanoseconds (domain/forge/waits.md, 3).
pub const THING_TRAIN_RETRY: u32 = 15;
/// A branch's write record, named by its entry capacity (domain/forge/writes.md, 6).
pub const THING_WRITE_RECORD: u32 = 11;
/// One admission order within that record.
pub const THING_WRITE_ENTRY: u32 = 12;
pub const THING_HELD_ANSWER: u32 = 13;
pub const THING_MESSAGE_ROOM: u32 = 14;
pub const THING_FRESH_READS: u32 = 16;
pub const THING_PERSON: u32 = 17;
pub const THING_OWNER_SIGN_OFF: u32 = 18;
pub const THING_GOAL_ACCEPTANCE: u32 = 19;
pub const THING_OFFER: u32 = 20;

/// The first six bytes of a commit carried in a procedure thing's number.
#[must_use]
pub fn head_prefix(head: &[u8; 32]) -> u64 {
    let mut prefix = 0;
    for &byte in head.first_chunk::<6>().expect("commit has six prefix bytes") {
        prefix = (prefix << 8_u32) | u64::from(byte);
    }
    prefix
}

/// Commit words in a procedure wait (temper/docs/design/domain/finding-acceptance.md, 6).
#[must_use]
pub fn thing_head(code: u32, mut number: u64) -> Option<[u8; 12]> {
    if code != THING_GOAL_ACCEPTANCE {
        return None;
    }
    let mut digits = [0; 12];
    for digit in digits.iter_mut().rev() {
        *digit = skein_lib::bytes::hex_digit(u8::try_from(number & 15).expect("one hex digit"));
        number >>= 4_u32;
    }
    Some(digits)
}

#[must_use]
pub const fn step_name(code: u32) -> Option<&'static [u8]> {
    match code {
        CHANGE_TAKING => Some(b"taking"),
        CHANGE_PRODUCING => Some(b"producing"),
        CHANGE_OPENING => Some(b"opening"),
        CHANGE_RECREATING => Some(b"recreating"),
        CHANGE_REOPENING => Some(b"reopening"),
        CHANGE_CHECKING => Some(b"checking"),
        CHANGE_GATING => Some(b"gating"),
        CHANGE_READY | LANDING_READY => Some(b"ready"),
        CHANGE_PREPARING => Some(b"preparing"),
        CHANGE_CANCELLING_GATES => Some(b"cancelling gates"),
        CHANGE_QUEUED => Some(b"queued"),
        CHANGE_FIRST => Some(b"first"),
        CHANGE_UPDATING => Some(b"updating"),
        CHANGE_WAITING_PRODUCER => Some(b"waiting producer"),
        CHANGE_RESOLVING => Some(b"resolving"),
        CHANGE_REPAIRING => Some(b"repairing"),
        CHANGE_LANDING | CLOSER_LANDING => Some(b"landing"),
        CHANGE_LANDED => Some(b"landed"),
        CHANGE_RED => Some(b"red"),
        CHANGE_CLEARED => Some(b"cleared"),
        CHANGE_UNCLEARED => Some(b"uncleared"),
        CHANGE_JUDGING => Some(b"judging"),
        LANDING_PREFIXES => Some(b"prefixes"),
        LANDING_OPEN => Some(b"open"),
        LANDING_CLOSE => Some(b"close"),
        LANDING_DELETE => Some(b"delete"),
        LANDING_POST => Some(b"post"),
        LANDING_RUN => Some(b"run"),
        LANDING_RECEIPT => Some(b"receipt"),
        LANDING_MERGE => Some(b"merge"),
        LANDING_RECORD => Some(b"record"),
        LANDING_ANCESTRY => Some(b"ancestry"),
        LANDING_READ => Some(b"read"),
        LANDING_JUDGEMENT => Some(b"judgement"),
        LANDING_ROOM => Some(b"room"),
        LANDING_READ_RUN => Some(b"read run"),
        LANDING_READ_JOB => Some(b"read job state"),
        CLOSER_CLOSING => Some(b"closing"),
        CLOSER_REPORTING => Some(b"reporting"),
        CLOSER_MAKING => Some(b"its goal branch's making"),
        FOLLOW_READING => Some(b"reading its source"),
        FOLLOW_WATCHING => Some(b"watching its source"),
        FOLLOW_OWNER => Some(b"waiting for its owner"),
        TIER_BRANCH => Some(b"making its branch"),
        TIER_DISPATCHING => Some(b"dispatching"),
        TIER_RUNNER => Some(b"waiting for a runner"),
        TIER_RUNNING => Some(b"running"),
        TIER_REPORT => Some(b"reading its report"),
        TIER_PROBING => Some(b"probing"),
        TIER_POSTING => Some(b"posting its verdict"),
        TIER_CLEANING_UP => Some(b"deleting its branch"),
        COPY_LANDING => Some(b"its offer's landing"),
        _ => None,
    }
}

#[must_use]
pub const fn thing_name(code: u32) -> Option<&'static [u8]> {
    match code {
        THING_ENTRY => Some(b"entry"),
        THING_TASK => Some(b"task"),
        THING_PULL => Some(b"pull request"),
        THING_RUN => Some(b"run"),
        THING_GATE => Some(b"gate"),
        THING_ROLE => Some(b"role"),
        THING_RULE => Some(b"rule"),
        THING_FORGE | THING_FRESH_READS => Some(b"forge"),
        THING_LANDINGS => Some(b"the forge's"),
        THING_LANDING_MAKE => Some(b"landing"),
        THING_TRAIN_RETRY => Some(b"next try at"),
        THING_WRITE_RECORD => Some(b"branch write record, room for"),
        THING_WRITE_ENTRY => Some(b"branch write"),
        THING_HELD_ANSWER => Some(b"held answer to question"),
        THING_MESSAGE_ROOM => Some(b"message room of task"),
        THING_PERSON => Some(b"person"),
        THING_OWNER_SIGN_OFF => Some(b"the owners' sign-off of project"),
        THING_GOAL_ACCEPTANCE => Some(b"its goal's acceptance at"),
        THING_OFFER => Some(b"offer"),
        _ => None,
    }
}

/// Whether a procedure thing's number is a wall instant rather than a count.
#[must_use]
pub const fn thing_is_wall(code: u32) -> bool {
    code == THING_TRAIN_RETRY
}

/// The words that follow a thing's number in a task's lines.
#[must_use]
pub const fn thing_suffix(code: u32) -> &'static [u8] {
    match code {
        THING_LANDINGS => b" landings",
        THING_LANDING_MAKE => b"'s make, refused by jig",
        THING_WRITE_RECORD => b" writes",
        THING_FRESH_READS => b"'s fresh reads",
        THING_OWNER_SIGN_OFF => b"'s .temper/",
        _ => b"",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        THING_FRESH_READS, THING_LANDING_MAKE, THING_LANDINGS, THING_OWNER_SIGN_OFF, thing_name, thing_suffix,
    };
    use alloc::boxed::Box;

    fn named(code: u32, number: &[u8]) -> Box<[u8]> {
        skein_lib::bytes::concat(&[thing_name(code).expect("named thing"), b" ", number, thing_suffix(code)])
    }

    #[test]
    fn names_the_follow_steps_and_a_person() {
        assert_eq!(super::step_name(401), Some(b"reading its source".as_slice()));
        assert_eq!(super::step_name(402), Some(b"watching its source".as_slice()));
        assert_eq!(super::step_name(403), Some(b"waiting for its owner".as_slice()));
        assert_eq!(named(17, b"4").as_ref(), b"person 4");
        assert_eq!(
            (super::FOLLOW_READING, super::FOLLOW_WATCHING, super::FOLLOW_OWNER, super::THING_PERSON),
            (401, 402, 403, 17)
        );
    }

    #[test]
    fn tier_step_codes_keep_their_names() {
        assert_eq!(super::step_name(501), None);
        for (code, name) in [
            (502, b"making its branch".as_slice()),
            (503, b"dispatching".as_slice()),
            (504, b"waiting for a runner".as_slice()),
            (505, b"running".as_slice()),
            (506, b"reading its report".as_slice()),
            (507, b"probing".as_slice()),
            (508, b"posting its verdict".as_slice()),
            (509, b"deleting its branch".as_slice()),
        ] {
            assert_eq!(super::step_name(code), Some(name), "step {code}");
        }
    }

    #[test]
    fn names_the_forges_landings() {
        assert_eq!(named(9, b"2").as_ref(), b"the forge's 2 landings");
        assert_eq!(THING_LANDINGS, 9);
    }

    #[test]
    fn names_the_forges_fresh_reads() {
        assert_eq!(named(16, b"1").as_ref(), b"forge 1's fresh reads");
        assert_eq!(THING_FRESH_READS, 16);
    }

    #[test]
    fn names_the_projects_owner_sign_off() {
        assert_eq!(named(18, b"2").as_ref(), b"the owners' sign-off of project 2's .temper/");
        assert_eq!(THING_OWNER_SIGN_OFF, 18);
    }

    #[test]
    fn names_the_landing_make_jig_refused() {
        assert_eq!(named(10, b"40").as_ref(), b"landing 40's make, refused by jig");
        assert_eq!(THING_LANDING_MAKE, 10);
    }
}
