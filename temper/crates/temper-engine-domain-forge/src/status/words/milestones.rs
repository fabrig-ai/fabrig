//! Milestones in Home's status words (temper/docs/design/domain/milestones.md, 6, 9).
use super::{Domain, append};
use crate::MilestoneOutcome;
use skein_lib::{Decimal, List, Wall};

const MOST: u32 = 8;

pub(super) fn append_ended(forge: &Domain, project: u32, since: Wall, words: &mut List<u8>) {
    let ended = forge.ended_milestones(project, since, MOST);
    if ended.is_empty() {
        return;
    }
    append(words, b"Milestones:\n");
    for row in &ended {
        let Some(end) = &row.ended else { continue };
        append(words, b"- ");
        append(words, &row.name);
        append(words, b": ");
        let outcome = match end.outcome {
            MilestoneOutcome::Complete => b"complete".as_slice(),
            MilestoneOutcome::Ended => b"ended",
            MilestoneOutcome::Closed => b"closed",
        };
        append(words, outcome);
        append(words, b" at ");
        time(words, end.at);
        append(words, b"; ");
        let total = end.done.saturating_add(end.failed);
        counts(words, end.done, total, end.failed, end.closed);
        if let Some(landing) = &row.last_landing {
            landing_words(words, landing.at);
        }
        reds_words(words, forge.reds_owed(row.project, row.task));
    }
}

fn counts(words: &mut List<u8>, done: u32, total: u32, failed: u32, closed: u32) {
    append(words, Decimal::of(u64::from(done)).as_bytes());
    append(words, b" of ");
    append(words, Decimal::of(u64::from(total)).as_bytes());
    append(words, b" goals done");
    for (count, label) in [(failed, b" failed".as_slice()), (closed, b" closed".as_slice())] {
        if count != 0 {
            append(words, b", ");
            append(words, Decimal::of(u64::from(count)).as_bytes());
            append(words, label);
        }
    }
}

fn landing_words(words: &mut List<u8>, landing: Wall) {
    append(words, b"; last landing ");
    time(words, landing);
}

fn reds_words(words: &mut List<u8>, reds: u32) {
    if reds != 0 {
        append(words, b"; ");
        append(words, Decimal::of(u64::from(reds)).as_bytes());
        append(words, if reds == 1 { b" red owed" } else { b" reds owed" });
    }
    append(words, b"\n");
}

fn time(words: &mut List<u8>, wall: Wall) {
    let date = wall.civil();
    append(words, Decimal::of(u64::from(date.year)).as_bytes());
    append(words, b"-");
    two(words, u64::from(date.month));
    append(words, b"-");
    two(words, u64::from(date.day));
    append(words, b"T");
    two(words, wall.as_secs().div_euclid(3600).rem_euclid(24));
    append(words, b":");
    two(words, wall.as_secs().div_euclid(60).rem_euclid(60));
    append(words, b"Z");
}

fn two(words: &mut List<u8>, value: u64) {
    if value < 10 {
        append(words, b"0");
    }
    append(words, Decimal::of(value).as_bytes());
}
