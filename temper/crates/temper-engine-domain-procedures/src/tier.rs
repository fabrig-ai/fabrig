//! Tier procedure decisions and bounded reports.
use alloc::boxed::Box;
use jig_domain_contract::procedures::{ProcedureStep, StepEnd};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue};
use temper_engine_domain_boundary::routing::{Work, procedure_step};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
fn projected_words(
    forge: &forge::Domain,
    task: u64,
    projection: &forge::TierProjection,
    spec_bytes: u32,
) -> Option<Box<[u8]>> {
    let row = forge.procedure_context(task)?;
    let mut room = skein_lib::usize_of(spec_bytes);
    for parameter in &row.spec.parameters {
        if let tasks::Parameter::Bytes { value, .. } = parameter {
            room = room.saturating_sub(value.len());
        }
    }
    compose(&row.spec.words, projection, room)
}

fn compose(existing: &[u8], projection: &forge::TierProjection, room: usize) -> Option<Box<[u8]>> {
    let bound = u32::try_from(
        existing.len().checked_add(projection.parts.len())?.checked_add(projection.jobs.len())?.checked_add(1)?,
    )
    .ok()?;
    let mut combined = List::with_capacity(bound);
    append(&mut combined, existing);
    if combined.as_slice().last() != Some(&b'\n') {
        append(&mut combined, b"\n");
    }
    append(&mut combined, &projection.parts);
    append(&mut combined, &projection.jobs);
    let combined = combined.as_slice();
    let mut words = List::with_capacity(bound);
    let mut jobs = List::with_capacity(bound);
    let mut remainder = None;
    let mut from = 0;
    for at in 0..combined.len() {
        if combined.get(at) != Some(&b'\n') {
            continue;
        }
        let line = combined.get(from..=at).expect("bounded projection line");
        from = at.checked_add(1).expect("bounded line cursor");
        if job_line(line) {
            if !jobs.as_slice().contains(&line) {
                jobs.push(line).expect("at most one line per byte");
            }
        } else if line.starts_with(b"and ") && skein_lib::bytes::find(line, b" more job attempts").is_some() {
            remainder = Some(line);
        } else if !has_run(combined, line) && skein_lib::bytes::find(words.as_slice(), line).is_none() {
            append(&mut words, line);
        }
    }
    let mut omitted = 0_u64;
    for line in jobs.as_slice() {
        if fits(&words, line, room) {
            append(&mut words, line);
        } else {
            omitted = omitted.checked_add(1).expect("at most one line per byte");
        }
    }
    let added = if omitted > 0 { Some(remainder_line(omitted, projection.landing_tip)) } else { None };
    if let Some(line) = added.as_deref().or(remainder)
        && fits(&words, line, room)
    {
        append(&mut words, line);
    }
    Some(words.into_boxed())
}

fn fits(words: &List<u8>, line: &[u8], room: usize) -> bool {
    line.len() <= room.saturating_sub(skein_lib::usize_of(words.len()))
        && line.len() <= skein_lib::usize_of(words.room())
}

fn job_line(line: &[u8]) -> bool {
    line.starts_with(b"Judged run job ")
        || line.starts_with(b"Failed-test rerun job ")
        || line.starts_with(b"Bisection probe job ")
}

fn append(words: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        words.push(*byte).expect("measured projection");
    }
}

fn remainder_line(omitted: u64, landing_tip: Option<[u8; 32]>) -> Box<[u8]> {
    let mut line = List::with_capacity(128);
    append(&mut line, b"and ");
    append(&mut line, skein_lib::Decimal::of(omitted).as_bytes());
    append(&mut line, b" more job attempts");
    if let Some(tip) = landing_tip {
        append(&mut line, b"; read_ci what=checks commit=");
        append(&mut line, &forge::commit_text(&tip));
    }
    append(&mut line, b"\n");
    line.into_boxed()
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
pub fn projection_needed(forge: &forge::Domain, task: u64, spec_bytes: u32) -> bool {
    let Some(projection) = forge.tier_projection(task) else { return false };
    let Some(words) = projected_words(forge, task, &projection, spec_bytes) else { return false };
    match forge.procedure_context(task) {
        // A batch that fits no lines and no marker still needs a successful step.
        Some(row) => !projection.jobs.is_empty() || row.spec.words != words,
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
    projection: Option<forge::TierProjection>,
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
            ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { raised: Box::new([]), words }))
        }
    };
    let projection = projection.or(forge.tier_projection(task));
    if let Some(projection) = projection {
        decision.words = projected_words(forge, task, &projection, env.limits.tasks.spec_bytes);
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

#[cfg(test)]
mod job_words_tests {
    #![expect(
        clippy::disallowed_types,
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        reason = "ordinary expectations compose test lines and text"
    )]
    use super::*;

    // The task's words bound less its parameters' bytes: nine of these lines fit, and so does the remainder.
    const ROOM: usize = 4000;
    const TIP: [u8; 32] = [0xcd; 32];

    fn job_lines(count: u8) -> Box<[u8]> {
        let mut lines = List::uncapped();
        for job in 0..count {
            let mut name = vec![b'x'; 256];
            name[0] = b'a'.saturating_add(job);
            append(&mut lines, b"Judged run job ");
            append(&mut lines, &name);
            append(&mut lines, b": attempt 1 failed; read_ci what=job commit=");
            append(&mut lines, &forge::commit_text(&TIP));
            append(&mut lines, b" run=9 job=");
            append(&mut lines, skein_lib::Decimal::of(u64::from(job)).as_bytes());
            append(&mut lines, b" attempt=1\n");
        }
        lines.into_boxed()
    }

    fn projection(jobs: Box<[u8]>) -> forge::TierProjection {
        forge::TierProjection { parts: Box::new([]), jobs, landing_tip: Some(TIP) }
    }

    #[test]
    fn job_lines_past_the_task_words_ceiling_are_counted_after_the_whole_lines_that_fit() {
        let existing: &[u8] = b"Tier slow run 1\nRepository: org/repo\n";
        let words = compose(existing, &projection(job_lines(16)), ROOM).expect("bounded words");
        assert!(words.len() <= ROOM, "{} bytes", words.len());
        assert!(words.starts_with(existing));
        let lines: Vec<&[u8]> = words.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()).collect();
        let shown = lines.iter().filter(|line| line.starts_with(b"Judged run job ")).count();
        assert!(shown > 0 && shown < 16, "{shown} job lines shown");
        let tip = String::from_utf8(forge::commit_text(&TIP).into_vec()).expect("hex tip");
        let remainder =
            format!("and {} more job attempts; read_ci what=checks commit={tip}", 16_usize.saturating_sub(shown));
        assert_eq!(lines.last().copied(), Some(remainder.as_bytes()));
        // The lines kept are the oldest, whole.
        for (at, line) in lines.iter().skip(2).take(shown).enumerate() {
            assert_eq!(line.get(15), Some(&b'a'.saturating_add(u8::try_from(at).expect("few jobs"))));
            assert!(line.ends_with(b" attempt=1"));
        }
    }

    #[test]
    fn byte_parameters_reduce_the_room_for_job_lines() {
        use temper_engine_step_kit::{goal_hold, start::limits};

        let config = forge::Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) };
        let mut forge = forge::Domain::new(&limits().forge, 7, config, &[], &[], false).expect("forge fixture");
        let existing = b"Tier slow run 1\n";
        let projection = projection(job_lines(1));
        let whole = [existing.as_slice(), &projection.jobs].concat();
        let spec_bytes = u32::try_from(whole.len().saturating_add(b"on".len())).expect("fixture bound");
        let omitted =
            format!("Tier slow run 1\nand 1 more job attempts; read_ci what=checks commit={}\n", "cd".repeat(32));
        for (parameter, expected) in [(b"on".as_slice(), whole.as_slice()), (b"off", omitted.as_bytes())] {
            let mut context = goal_hold::holder(Box::new([]));
            context.spec.words = existing.as_slice().into();
            context.spec.parameters = Box::new([
                tasks::Parameter::Number { name: 1, value: 42 },
                tasks::Parameter::Bytes { name: 2, value: parameter.into() },
            ]);
            forge.keep_procedure_context(Box::new(context));
            let words = projected_words(&forge, goal_hold::HOLDER, &projection, spec_bytes).expect("projected words");
            assert_eq!(words.as_ref(), expected, "byte parameter: {parameter:?}");
        }
    }

    #[test]
    fn job_lines_that_all_fit_leave_no_remainder_and_a_second_projection_adds_nothing() {
        let projection = projection(job_lines(3));
        let words = compose(b"Tier slow run 1\n", &projection, ROOM).expect("bounded words");
        assert!(skein_lib::bytes::find(&words, b" more job attempts").is_none());
        assert_eq!(words.split(|byte| *byte == b'\n').filter(|line| line.starts_with(b"Judged run job ")).count(), 3);
        assert_eq!(compose(&words, &projection, ROOM).expect("bounded words"), words);
    }
}
