//! The bounds common to an escalation's entrances (domain/escalations.md, 2 and 6).
use super::{EscalateAct, Escalation, body_fits};
use crate::settings::words_fit;

impl EscalateAct {
    /// The first malformed member, if any, before making an escalation.
    #[must_use]
    pub fn malformed(&self, number: u32) -> Option<&'static [u8]> {
        if number == 0 || self.more.len() > 15 || !distinct(&self.more) || self.more.contains(&number) {
            return Some(b"numbers");
        }
        if !words_fit(&self.question, 400) {
            return Some(b"question");
        }
        if !(2..=6).contains(&self.choices.len()) {
            return Some(b"choices");
        }
        for choice in &self.choices {
            if !words_fit(choice, 120) {
                return Some(b"choices");
            }
        }
        if !body_fits(&self.context) || reserved(&self.context) {
            return Some(b"context");
        }
        if !words_fit(&self.noun, 64) {
            return Some(b"noun");
        }
        if !self.phrase.is_empty() && !words_fit(&self.phrase, 180) {
            return Some(b"phrase");
        }
        if let Some(repair) = self.repair
            && usize::from(repair) >= self.choices.len()
        {
            return Some(b"repair");
        }
        None
    }
}

fn reserved(words: &[u8]) -> bool {
    let mut start = true;
    for (at, &byte) in words.iter().enumerate() {
        if start {
            let line = words.get(at..).expect("context offset");
            if line.starts_with(b"Saw: ")
                || line.starts_with(b"Choice: ")
                || line.starts_with(b"Findings: ")
                || line.starts_with(b"Group: ")
            {
                return true;
            }
        }
        start = byte == b'\n';
    }
    false
}
fn distinct(numbers: &[u32]) -> bool {
    for (at, number) in numbers.iter().enumerate() {
        if *number == 0 || numbers.get(..at).expect("offset in findings").contains(number) {
            return false;
        }
    }
    true
}

/// An empty open escalation remains until its question ends.
#[must_use]
pub fn valid_escalation(row: &Escalation) -> bool {
    row.task != 0
        && row.project != 0
        && row.findings.len() <= 16
        && distinct(&row.findings)
        && (!row.answered || (!row.findings.is_empty() && row.repair.is_some()))
        && match &row.repair {
            Some(words) => words_fit(words, 120),
            None => true,
        }
}
