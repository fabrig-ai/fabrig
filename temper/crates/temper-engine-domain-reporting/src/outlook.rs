//! Bounded repair outlook words from the connector's finding and the root's authority facts.
use alloc::boxed::Box;
use forge::routing::append;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge as forge;
const OUTLOOK_BYTES: usize = 1024;

pub type Funds = Option<(u64, Result<u64, Box<[u8]>>)>;

#[must_use]
pub fn render(
    mut words: List<u8>,
    forge: &forge::Domain,
    row: &forge::Finding,
    repairs: &forge::settings::Repairs,
    available: Funds,
) -> Box<[u8]> {
    let project = row.project;
    attempts(&mut words, row.repair.as_ref(), repairs.attempts);
    live_goals(&mut words, forge, project, repairs.goals);
    funds(&mut words, available, project);
    if words.as_slice().len() <= OUTLOOK_BYTES {
        words.into_boxed()
    } else {
        bytes::utf8_prefix(words.as_slice(), OUTLOOK_BYTES).into()
    }
}

fn attempts(text: &mut List<u8>, repair: Option<&forge::FindingRepair>, limit: u8) {
    append(text, b"\nAttempts: ");
    number(
        text,
        u64::from(match repair {
            Some(repair) => repair.attempts,
            None => 0,
        }),
    );
    append(text, b" of ");
    number(text, u64::from(limit));
    if let Some(repair) = repair {
        if repair.until.is_some() {
            append(text, b"; task ");
            number(text, repair.goal);
            append(text, b" is live");
        } else if repair.cancelled {
            append(text, b"; the last, task ");
            number(text, repair.goal);
            append(text, b", was cancelled");
        } else if !repair.failing.is_empty() {
            append(text, b"; the last, task ");
            number(text, repair.goal);
            append(text, b", still failed ");
            number(text, u64::try_from(repair.failing.len()).expect("bounded failing ids"));
            append(text, b" of its tests");
        }
    }
}

fn live_goals(text: &mut List<u8>, forge: &forge::Domain, project: u32, cap: u8) {
    let live = forge.live_repair_goals(project);
    append(text, b"\nRepairs live: ");
    number(text, u64::from(live.len()));
    append(text, b" of ");
    number(text, u64::from(cap));
    if !live.is_empty() {
        append(text, b" (");
        for (at, (&goal, ())) in live.iter().enumerate() {
            if at != 0 {
                append(text, b", ");
            }
            append(text, b"task ");
            number(text, goal);
        }
        append(text, b")");
    }
}

fn number(text: &mut List<u8>, value: u64) {
    append(text, Decimal::of(value).as_bytes());
}

fn funds(text: &mut List<u8>, available: Funds, project: u32) {
    if let Some((available, spend)) = available {
        append(text, b"\nFunds: the triager's period leaves ");
        number(text, available);
        match spend {
            Ok(budget) => {
                append(text, b", a repair takes ");
                number(text, budget);
            }
            Err(why) => {
                append(text, b"; ");
                append(text, &why);
            }
        }
    } else {
        append(text, b"\nFunds: no triager stands in project ");
        number(text, u64::from(project));
    }
}
