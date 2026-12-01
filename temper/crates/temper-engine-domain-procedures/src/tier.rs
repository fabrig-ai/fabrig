//! Tier procedure decisions and bounded reports.
use alloc::boxed::Box;
use jig_domain_contract::procedures::{ProcedureStep, StepEnd};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue};
use temper_engine_domain_boundary::routing::{Work, procedure_step};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
fn projected_words(forge: &forge::Domain, task: u64, projection: &[u8]) -> Option<Box<[u8]>> {
    let row = forge.procedure_context(task)?;
    let bound = u32::try_from(row.spec.words.len().checked_add(projection.len())?.checked_add(1)?).ok()?;
    let mut combined = List::with_capacity(bound);
    for byte in &row.spec.words {
        combined.push(*byte).expect("measured words");
    }
    if combined.as_slice().last() != Some(&b'\n') {
        combined.push(b'\n').expect("separator");
    }
    for byte in projection {
        combined.push(*byte).expect("measured projection");
    }
    let combined = combined.as_slice();
    let mut words = List::with_capacity(bound);
    let mut from = 0;
    for at in 0..combined.len() {
        if combined.get(at) != Some(&b'\n') {
            continue;
        }
        let line = combined.get(from..=at).expect("bounded projection line");
        from = at.checked_add(1).expect("bounded line cursor");
        if has_run(combined, line) {
            continue;
        }
        if skein_lib::bytes::find(words.as_slice(), line).is_none() {
            for byte in line {
                words.push(*byte).expect("measured projection");
            }
        }
    }
    Some(words.into_boxed())
}

fn has_run(words: &[u8], line: &[u8]) -> bool {
    let stem = line.get(..line.len().checked_sub(1).expect("nonempty line")).expect("line without newline");
    let suffix = b", forge run ";
    for earlier in words.windows(stem.len().checked_add(suffix.len()).expect("bounded line")) {
        if earlier.starts_with(stem) && earlier.ends_with(suffix) {
            return true;
        }
    }
    false
}

#[must_use]
pub fn projection_needed(forge: &forge::Domain, task: u64) -> bool {
    let Some(projection) = forge.tier_execution_words(task) else { return false };
    let Some(words) = projected_words(forge, task, &projection) else { return false };
    match forge.procedure_context(task) {
        Some(row) => row.spec.words != words,
        None => false,
    }
}

// Each verdict line holds one whole escaped ID and its retained change read.
fn report_words(words: &[u8], bound: u32) -> Box<[u8]> {
    let mut offset = 0_usize;
    while let Some(rest) = words.get(offset..) {
        let length = skein_lib::bytes::find(rest, b"\n").unwrap_or(rest.len());
        let line = rest.get(..length).expect("report line");
        if line.ends_with(b" red filings wait for room in the project's findings.")
            || line.ends_with(b" red filings were dropped for want of room.")
        {
            let end = offset.saturating_sub(1);
            let tail = words.get(end..).expect("report tail");
            let reserve = u32::try_from(tail.len()).expect("bounded filing counts");
            let head = forge::tier_report_words(words.get(..end).expect("report head"), bound.saturating_sub(reserve));
            let mut result = List::uncapped();
            for part in [head.as_ref(), tail] {
                for byte in part {
                    result.push(*byte).expect("report words");
                }
            }
            return result.into_boxed();
        }
        if length == rest.len() {
            break;
        }
        offset = offset.saturating_add(length).saturating_add(1);
    }
    forge::tier_report_words(words, bound)
}

pub fn tier_decision(
    forge: &mut forge::Domain,
    connector_number: u16,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
    choice: forge::TierDecision,
    projection: Option<Box<[u8]>>,
) {
    let Some((connector, code, step)) = forge.offered_step(task) else { return };
    if connector != connector_number || code != 4 {
        return;
    }
    forge.offered_tier(task);
    let mut decision = match choice {
        forge::TierDecision::Wait { until } => {
            forge.wait_tier(&env.with(forge::Limits { waits: env.limits.waits, ..env.limits.forge }), task, until);
            ProcedureStep::new(StepEnd::Wait)
        }
        forge::TierDecision::Held { words } => {
            crate::delegates::hold_decision(forge, connector_number, env, task, tasks::Hold::Procedure, words)
        }
        forge::TierDecision::Done { words } => {
            let bound = if let tasks::Contract::Report { words } =
                &forge.procedure_context(task).expect("due tier task").contract
            {
                *words
            } else {
                env.limits.tasks.result_bytes
            };
            let words = report_words(&words, bound);
            ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { words }))
        }
    };
    let projection = projection.or(forge.tier_execution_words(task));
    if let Some(projection) = projection {
        decision.words = projected_words(forge, task, &projection);
    }
    work.push(procedure_step(connector, task, step, code, decision));
}

#[cfg(test)]
mod report_tests {
    use super::*;

    #[test]
    fn bounded_reports_keep_whole_ids_and_an_explicit_remainder() {
        let words = full_length_words(
            b"Tier slow run 3: red, 2 tests failing, blamed on 1 landing\n012345 owns: \"no-break\"; change show 8\n012345 owns: \"",
            b"\"; change show 8",
        );
        let report = report_words(&words, 256);
        assert_eq!(report.as_ref(), b"Tier slow run 3: red, 2 tests failing, blamed on 1 landing\n012345 owns: \"no-break\"; change show 8\nand 1 more failing test; change show 8");
        assert!(report.len() <= 256);
        assert_eq!(report_words(&words, 512).as_ref(), words.as_ref());
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "literal report expectations compose test text")]
    fn many_names_take_only_the_room_after_attributions_and_remainder() {
        let summary = "Tier main run 3: red, many tests failing, blamed on 2 landings";
        let attribution = "012345 owns: many tests; change show 8";
        let omitted = "x".repeat(256);
        let words = format!(
            "{summary}\n{attribution}\n{omitted} suspected of: many tests; change show 9\nIts report names: \"suite::t00\", \"suite::t01\", \"suite::t02\" and 21 more."
        );
        let remainder = "and many more failing tests; change show 9";
        let expected = format!(
            "{summary}\n{attribution}\nIts report names: \"suite::t00\", \"suite::t01\" and 22 more.\n{remainder}"
        );
        let report = report_words(words.as_bytes(), u32::try_from(expected.len()).unwrap());
        assert_eq!(report.as_ref(), expected.as_bytes());
        let no_ids = format!("{summary}\n{attribution}\nIts report names: and 24 more.\n{remainder}");
        assert_eq!(report_words(words.as_bytes(), u32::try_from(no_ids.len()).unwrap()).as_ref(), no_ids.as_bytes());
        let dropped = format!("{summary}\n{attribution}\n{remainder}");
        assert_eq!(
            report_words(words.as_bytes(), u32::try_from(no_ids.len() - 1).unwrap()).as_ref(),
            dropped.as_bytes()
        );
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "literal report expectations compose test text")]
    fn many_names_keep_escaped_quotes_whole_and_the_cut_remainder() {
        let prefix = "Tier main run 3: red, many tests failing, blamed on 1 landing\n012345 owns: many tests; change show 8\nIts report names: ";
        let words =
            format!("{prefix}\"a\\\"b\\\\c\\nd\", \"suite::t01\" and more, its report cut at the read's bound.");
        let expected = format!("{prefix}\"a\\\"b\\\\c\\nd\" and 1 more, its report cut at the read's bound.");
        assert_eq!(
            report_words(words.as_bytes(), u32::try_from(expected.len()).unwrap()).as_ref(),
            expected.as_bytes()
        );
    }

    #[test]
    fn a_many_attribution_is_never_reported_as_one_omitted_test() {
        let words = b"Tier slow run 3: red, many tests failing, blamed on 1 landing\n0123456789012345678901234567890123456789 owns: many tests; change show 8";
        assert_eq!(report_words(words, 120).as_ref(), b"Tier slow run 3: red, many tests failing, blamed on 1 landing\nand many more failing tests; change show 8");
    }
    #[test]
    fn a_shorter_later_id_fits_and_the_remainder_names_the_omitted_landing() {
        let words = full_length_words(
            b"Tier slow run 3: red, 2 tests failing, blamed on 2 landings\naaaa owns: \"",
            b"\"; change show 8\nbbbb owns: \"no-break\"; change show 9",
        );
        let report = report_words(&words, 256);
        assert!(skein_lib::bytes::find(&report, b"bbbb owns: \"no-break\"; change show 9").is_some());
        assert!(report.ends_with(b"and 1 more failing test; change show 8"));
        assert!(skein_lib::bytes::find(&report, &[b'x'; 128]).is_none());
        assert!(report.len() <= 256);
    }
    #[test]
    fn bounded_reports_reserve_waiting_and_unkept_counts_after_the_remainder() {
        let tail =
            b"\n8 red filings wait for room in the project's findings.\n12 red filings were dropped for want of room.";
        let words = full_length_words(b"Tier slow run 3: red, 2 tests failing, blamed on 2 landings\naaaa owns: \"", b"\"; change show 8\nbbbb owns: \"no-break\"; change show 9\n8 red filings wait for room in the project's findings.\n12 red filings were dropped for want of room.");
        let report = report_words(&words, 256);
        assert!(report.ends_with(tail), "{report:?}");
        assert!(skein_lib::bytes::find(&report, b"and 1 more failing test; change show 8").is_some(), "{report:?}");
        assert!(skein_lib::bytes::find(&report, b"bbbb owns: \"no-break\"; change show 9").is_some(), "{report:?}");
        assert!(report.len() <= 256, "{report:?}");
        assert_eq!(report_words(&words, 1024), words);
    }
    fn full_length_words(prefix: &[u8], suffix: &[u8]) -> Box<[u8]> {
        let length = prefix.len().checked_add(256).unwrap().checked_add(suffix.len()).unwrap();
        let mut words = skein_lib::Writer::new(length);
        words.put(prefix).unwrap();
        words.put(&[b'x'; 256]).unwrap();
        words.put(suffix).unwrap();
        words.finish()
    }
}
