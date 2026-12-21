//! Receipt checks for a landing repair.
use crate::{LandingFailure, LoggedTier, LoggedVerdict, TierAttempt, TierAttemptPart, TierJobOutcome};
use alloc::boxed::Box;
use skein_forge::api;
use skein_lib::List;
use temper_engine_domain_forge_tiers::{ManyTests, TestId};

/// Overlay the receipt's gate jobs, reserving rows before the forge's checks.
pub fn append_gate_checks(statuses: &mut Box<[api::Status]>, failure: LandingFailure, rows: u32) {
    if failure.jobs.is_empty() {
        return;
    }
    let bound = usize::try_from(rows).expect("row bound fits usize");
    let gate_rows = failure.jobs.len().min(bound);
    let forge_rows = statuses.len().min(bound.saturating_sub(gate_rows));
    let cut = forge_rows < statuses.len() || gate_rows < failure.jobs.len();
    let mut combined = List::with_capacity(rows);
    for status in statuses.iter().take(forge_rows) {
        combined.push(status.clone()).expect("forge rows leave room for gate jobs");
    }
    for job in failure.jobs.iter().take(gate_rows) {
        let mut context = List::uncapped();
        for byte in b"temper/gate/".iter().chain(job.name.iter()) {
            context.push(*byte).expect("context is internal receipt text");
        }
        combined
            .push(api::Status {
                at: skein_lib::Time::ZERO,
                context: context.into_boxed(),
                check: api::Check::Failed,
                description: if cut {
                    Box::from(b"Row bound: gate jobs take precedence; remaining checks omitted.".as_slice())
                } else {
                    Box::new([])
                },
                url: failure.run.url.clone(),
                job: Some(api::JobAttempt {
                    head: failure.prefix,
                    run: failure.run.id,
                    job: job.job,
                    attempt: job.attempt,
                }),
            })
            .expect("gate jobs have reserved rows");
    }
    *statuses = combined.into_boxed();
}

/// Overlay logged red tiers, their job evidence and a repair's gate jobs. Gate words and pins stay the receipt's.
pub fn append_tier_checks(
    statuses: &mut Box<[api::Status]>,
    tiers: &[LoggedTier],
    attempts: &[api::Status],
    gate: Option<LandingFailure>,
    rows: u32,
    op_bytes: u32,
    answer_bytes: u32,
) {
    let mut red_count = 0_u32;
    for tier in tiers {
        match &tier.verdict {
            LoggedVerdict::Red { .. } => red_count = red_count.checked_add(1).expect("bounded logged tiers"),
            LoggedVerdict::Verifying | LoggedVerdict::Cleared { .. } => {}
        }
    }
    let gate_count = match &gate {
        Some(gate) => u32::try_from(gate.jobs.len()).expect("bounded gate jobs").min(rows),
        None => 0,
    };
    let count = red_count.min(rows.saturating_sub(gate_count));
    if let Some(gate) = gate {
        append_gate_checks(statuses, gate, rows.checked_sub(count).expect("reserved tier rows"));
    }
    if count == 0 && attempts.is_empty() {
        return;
    }
    let gate_start = statuses.len().checked_sub(skein_lib::usize_of(gate_count)).expect("gate rows at the end");
    let mut reds = List::with_capacity(count);
    for tier in tiers {
        if reds.len() == count {
            break;
        }
        match &tier.verdict {
            LoggedVerdict::Red { run, whole, failing, tests, many } => {
                let mut context = List::uncapped();
                append(&mut context, b"temper/verdict/");
                append(&mut context, &tier.tier);
                let description = tier_description(&tier.tier, *run, *failing, tests, many.as_ref(), 0);
                reds.push(api::Status {
                    at: skein_lib::Time::ZERO,
                    context: context.into_boxed(),
                    check: api::Check::Failed,
                    description: crate::text::fit(&description, skein_lib::usize_of(op_bytes), b""),
                    url: match whole {
                        Some(execution) => execution.run.url.clone(),
                        None => Box::new([]),
                    },
                    job: None,
                })
                .expect("reserved red tiers");
            }
            LoggedVerdict::Verifying | LoggedVerdict::Cleared { .. } => {}
        }
    }
    let mut room = skein_lib::usize_of(answer_bytes);
    for gate in statuses.iter().skip(gate_start) {
        room = room.saturating_sub(status_text_bytes(gate));
    }
    let count = fitting_prefix(reds.as_slice(), skein_lib::usize_of(count), &mut room);
    reds.truncate(u32::try_from(count).expect("bounded red rows"));
    let available = skein_lib::usize_of(rows.saturating_sub(gate_count)).saturating_sub(count);
    let forge = statuses.get(..gate_start).expect("forge rows precede the gate");
    // Size the red descriptions as for a checks answer without attempts.
    // Only the forge's reservation can give way once those descriptions are set.
    let mut red_room = room;
    let before_attempts = fitting_prefix(forge, available, &mut red_room);
    let before_growth = red_room;
    grow_reds(&mut reds, tiers, op_bytes, &mut red_room);
    room = room.saturating_add(red_room).saturating_sub(before_growth);
    let (attempt_count, remainder) = fitting_attempts(attempts, available, &mut room);
    let local = attempt_count.saturating_add(usize::from(remainder.is_some()));
    let forge_count =
        if local == 0 { before_attempts } else { fitting_prefix(forge, available.saturating_sub(local), &mut room) };
    let mut combined = List::with_capacity(rows);
    for status in statuses.iter().take(forge_count).chain(statuses.iter().skip(gate_start)) {
        combined.push(status.clone()).expect("reserved gate and forge rows");
    }
    for status in reds.into_boxed() {
        combined.push(status).expect("reserved red rows");
    }
    for status in attempts.iter().take(attempt_count) {
        combined.push(status.clone()).expect("reserved attempt rows");
    }
    if let Some(status) = remainder {
        combined.push(status).expect("reserved remainder row");
    }
    *statuses = combined.into_boxed();
}

fn fitting_prefix(statuses: &[api::Status], rows: usize, room: &mut usize) -> usize {
    let mut count = 0_usize;
    for status in statuses.iter().take(rows) {
        let Some(left) = room.checked_sub(status_text_bytes(status)) else { break };
        *room = left;
        count = count.checked_add(1).expect("bounded rows");
    }
    count
}

fn grow_reds(reds: &mut List<api::Status>, tiers: &[LoggedTier], op_bytes: u32, room: &mut usize) {
    let mut left = skein_lib::usize_of(reds.len());
    let mut red_rows = reds.iter_mut();
    for tier in tiers {
        let LoggedVerdict::Red { run, failing, tests, many, .. } = &tier.verdict else { continue };
        let Some(status) = red_rows.next() else { break };
        let share = room.checked_div(left).expect("positive red rows");
        let bound = status.description.len().saturating_add(share).min(skein_lib::usize_of(op_bytes));
        let description = tier_description(&tier.tier, *run, *failing, tests, many.as_ref(), bound);
        let before = status.description.len();
        status.description = crate::text::fit(&description, bound, b"");
        *room = room.saturating_add(before).saturating_sub(status.description.len());
        left = left.checked_sub(1).expect("one red row consumed");
    }
}

fn fitting_attempts(attempts: &[api::Status], rows: usize, room: &mut usize) -> (usize, Option<api::Status>) {
    let mut fitting_room = *room;
    let fitting = fitting_prefix(attempts, rows, &mut fitting_room);
    if fitting == attempts.len() {
        *room = fitting_room;
        return (fitting, None);
    }
    // Reserve a whole remainder row when cut. Give back the newest rows
    // until it fits, without displacing a gate or red row.
    let mut count = fitting;
    for kept in attempts.iter().take(fitting).rev() {
        if count < rows {
            let remainder = attempt_remainder(attempts.len().saturating_sub(count));
            if let Some(left) = fitting_room.checked_sub(status_text_bytes(&remainder)) {
                *room = left;
                return (count, Some(remainder));
            }
        }
        count = count.checked_sub(1).expect("one attempt returned");
        fitting_room = fitting_room.saturating_add(status_text_bytes(kept));
    }
    let remainder = attempt_remainder(attempts.len());
    if rows > 0
        && let Some(left) = room.checked_sub(status_text_bytes(&remainder))
    {
        *room = left;
        return (0, Some(remainder));
    }
    (0, None)
}

fn attempt_remainder(omitted: usize) -> api::Status {
    let mut description = List::uncapped();
    append(&mut description, b"Tier job attempt rows omitted at the answer bound: ");
    append_number(&mut description, skein_lib::len_u64(omitted));
    append(&mut description, b".");
    api::Status {
        at: skein_lib::Time::ZERO,
        context: Box::from(b"temper/tier".as_slice()),
        check: api::Check::Pending,
        description: description.into_boxed(),
        url: Box::new([]),
        job: None,
    }
}

/// Form the job rows of one judged entry, or the row explaining absent evidence.
pub fn append_attempt_checks(
    out: &mut List<api::Status>,
    tier: &[u8],
    run: u64,
    check: api::Check,
    attempts: Box<[TierAttempt]>,
) {
    if attempts.is_empty() {
        let mut description = attempt_description(tier, run);
        append(
            &mut description,
            b": none of its job attempts is kept here (judged by receipt, or older than the 128 kept).",
        );
        out.push(api::Status {
            at: skein_lib::Time::ZERO,
            context: attempt_context(tier).into_boxed(),
            check,
            description: description.into_boxed(),
            url: Box::new([]),
            job: None,
        })
        .expect("bounded landing entries");
        return;
    }
    for attempt in attempts {
        out.push(attempt_check(attempt)).expect("bounded tier job attempts");
    }
}

fn attempt_check(attempt: TierAttempt) -> api::Status {
    let mut context = attempt_context(&attempt.tier);
    append(&mut context, b"/");
    append(&mut context, &attempt.job.name);
    let part = match attempt.part {
        TierAttemptPart::Whole => b" judged run".as_slice(),
        TierAttemptPart::Rerun => b" failed-test rerun".as_slice(),
        TierAttemptPart::Probe => b" bisection probe".as_slice(),
    };
    let (check, outcome) = match attempt.outcome {
        TierJobOutcome::Passed => (api::Check::Passed, b"passed.".as_slice()),
        TierJobOutcome::Failed => (api::Check::Failed, b"failed.".as_slice()),
        TierJobOutcome::Cancelled => (api::Check::Failed, b"cancelled.".as_slice()),
        TierJobOutcome::Skipped => (api::Check::Passed, b"skipped.".as_slice()),
        TierJobOutcome::Unfinished => (api::Check::Pending, b"unfinished.".as_slice()),
    };
    let mut description = attempt_description(&attempt.tier, attempt.run);
    append(&mut description, part);
    append(&mut description, b", forge run ");
    append_number(&mut description, attempt.execution.run.number);
    append(&mut description, b", attempt ");
    append_number(&mut description, u64::from(attempt.job.attempt));
    append(&mut description, b": ");
    append(&mut description, outcome);
    api::Status {
        at: skein_lib::Time::ZERO,
        context: context.into_boxed(),
        check,
        description: description.into_boxed(),
        url: attempt.execution.run.url,
        job: Some(api::JobAttempt {
            head: attempt.execution.commit,
            run: attempt.execution.run.id,
            job: attempt.job.job,
            attempt: attempt.job.attempt,
        }),
    }
}

fn attempt_context(tier: &[u8]) -> List<u8> {
    let mut context = List::uncapped();
    append(&mut context, b"temper/tier/");
    append(&mut context, tier);
    context
}

fn attempt_description(tier: &[u8], run: u64) -> List<u8> {
    let mut description = List::uncapped();
    append(&mut description, tier);
    append(&mut description, b" run ");
    append_number(&mut description, run);
    description
}

fn append_number(out: &mut List<u8>, number: u64) {
    append(out, skein_lib::Decimal::of(number).as_bytes());
}

// Mirrors the unchanged smith status_text framing: bytes, not quoted or escaped.
fn status_text_bytes(status: &api::Status) -> usize {
    let check = match status.check {
        api::Check::Pending => b"pending".len(),
        api::Check::Passed => b"passed".len(),
        api::Check::Failed => b"failed".len(),
    };
    let job = match &status.job {
        Some(job) => b"\nread_ci what=job commit  run  job  attempt "
            .len()
            .saturating_add(crate::commit::commit_bytes(&job.head).len().saturating_mul(2))
            .saturating_add(skein_lib::Decimal::of(job.run).as_bytes().len())
            .saturating_add(skein_lib::Decimal::of(job.job).as_bytes().len())
            .saturating_add(skein_lib::Decimal::of(u64::from(job.attempt)).as_bytes().len()),
        None => b"\nNo job attempt resolved from this check's link.".len(),
    };
    status
        .context
        .len()
        .saturating_add(b":   \n".len())
        .saturating_add(check)
        .saturating_add(status.description.len())
        .saturating_add(status.url.len())
        .saturating_add(job)
}

fn tier_description(
    tier: &[u8],
    run: u64,
    failing: Option<u32>,
    tests: &[TestId],
    many: Option<&ManyTests>,
    bound: usize,
) -> Box<[u8]> {
    let mut prefix = List::uncapped();
    append(&mut prefix, tier);
    append(&mut prefix, b" run ");
    append(&mut prefix, skein_lib::Decimal::of(run).as_bytes());
    append(&mut prefix, b" found this landing red: ");
    let ids = match failing {
        Some(_) => tests,
        None => {
            append(&mut prefix, b"many tests");
            let Some(many) = many else {
                append(&mut prefix, b".");
                return prefix.into_boxed();
            };
            if many.tests.is_empty() {
                append(&mut prefix, b".");
                return prefix.into_boxed();
            }
            append(&mut prefix, b"; its report names ");
            &many.tests
        }
    };
    let mut kept = 0_usize;
    let mut ids_bytes = 0_usize;
    // The final id can remove the remainder, so examine every prefix.
    for (at, id) in ids.iter().enumerate() {
        let take = at.checked_add(1).expect("bounded names");
        ids_bytes = ids_bytes.saturating_add(id.len());
        if at != 0 {
            ids_bytes = ids_bytes.saturating_add(2);
        }
        let remainder = description_remainder(failing, many, ids.len(), take);
        let rest = match remainder {
            Some(rest) => rest.len().saturating_add(2),
            None => 0,
        };
        let length = skein_lib::usize_of(prefix.len()).saturating_add(ids_bytes).saturating_add(rest).saturating_add(1);
        if length <= bound {
            kept = take;
        }
    }
    named_description(&prefix, ids, kept, description_remainder(failing, many, ids.len(), kept))
}

fn description_remainder(
    failing: Option<u32>,
    many: Option<&ManyTests>,
    count: usize,
    kept: usize,
) -> Option<Box<[u8]>> {
    match failing {
        Some(count) => named_remainder(count, kept),
        None => {
            let many = many.expect("a many description names its report");
            let left = count.checked_sub(kept).expect("prefix of names");
            crate::red::many_remainder(many, u32::try_from(left).expect("bounded names"))
        }
    }
}

fn named_remainder(count: u32, kept: usize) -> Option<Box<[u8]>> {
    let left = count.saturating_sub(u32::try_from(kept).expect("bounded logged names"));
    if left == 0 {
        return None;
    }
    let mut out = List::uncapped();
    append(&mut out, b"and ");
    append(&mut out, skein_lib::Decimal::of(u64::from(left)).as_bytes());
    append(&mut out, b" more");
    Some(out.into_boxed())
}

fn named_description(prefix: &List<u8>, tests: &[TestId], kept: usize, remainder: Option<Box<[u8]>>) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, prefix.as_slice());
    for (at, test) in tests.iter().take(kept).enumerate() {
        if at != 0 {
            append(&mut out, b", ");
        }
        append(&mut out, test);
    }
    if let Some(remainder) = remainder {
        if kept != 0 {
            append(&mut out, b", ");
        }
        append(&mut out, &remainder);
    }
    append(&mut out, b".");
    out.into_boxed()
}

fn append(out: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        out.push(*byte).expect("internal check text");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red(tests: Box<[TestId]>, failing: Option<u32>, many: Option<ManyTests>) -> LoggedTier {
        LoggedTier {
            tier: b"main".as_slice().into(),
            verdict: LoggedVerdict::Red { run: 7, whole: None, failing, tests, many },
        }
    }

    #[test]
    fn logged_red_checks_keep_whole_ids_and_remainders() {
        // This report was limited to the first sixteen of seventeen failures.
        const KEPT_NAMES: u32 = 16;
        let tests: Box<[TestId]> = Box::new([b"suite::a".as_slice().into(), b"suite::b".as_slice().into()]);
        let names = ManyTests {
            tests: Box::new([b"suite::t00".as_slice().into(), b"suite::t01".as_slice().into()]),
            more: 21,
            cut: false,
        };
        let mut kept = List::with_capacity(KEPT_NAMES);
        for at in 0..KEPT_NAMES {
            kept.push(Box::from(format!("suite::t{at:02}").as_bytes())).unwrap();
        }
        let many_with_one_more = ManyTests { tests: kept.into_boxed(), more: 1, cut: false };
        for (entry, bound, expected) in [
            (red(tests.clone(), Some(2), None), 1024, "main run 7 found this landing red: suite::a, suite::b."),
            (
                red(Box::new([]), None, Some(many_with_one_more)),
                1024,
                "main run 7 found this landing red: many tests; its report names suite::t00, suite::t01, suite::t02, suite::t03, suite::t04, suite::t05, suite::t06, suite::t07, suite::t08, suite::t09, suite::t10, suite::t11, suite::t12, suite::t13, suite::t14, suite::t15, and 1 more.",
            ),
            (red(tests.clone(), Some(70), None), 60, "main run 7 found this landing red: suite::a, and 69 more."),
            (red(Box::new([]), None, None), 1024, "main run 7 found this landing red: many tests."),
            (
                red(Box::new([]), None, Some(names.clone())),
                1024,
                "main run 7 found this landing red: many tests; its report names suite::t00, suite::t01, and 21 more.",
            ),
            (
                red(Box::new([]), None, Some(names.clone())),
                88,
                "main run 7 found this landing red: many tests; its report names suite::t00, and 22 more.",
            ),
            (
                red(Box::new([]), None, Some(ManyTests { cut: true, ..names })),
                1024,
                "main run 7 found this landing red: many tests; its report names suite::t00, suite::t01, and 21 more, its report cut at the read's bound.",
            ),
        ] {
            let mut statuses: Box<[api::Status]> = Box::new([]);
            append_tier_checks(&mut statuses, &[entry], &[], None, 8, bound, 65_536);
            assert_eq!(statuses.len(), 1);
            let row = &statuses[0];
            assert_eq!(row.context.as_ref(), b"temper/verdict/main");
            assert_eq!(row.check, api::Check::Failed);
            assert_eq!(row.description.as_ref(), expected.as_bytes());
            assert!(row.description.len() <= skein_lib::usize_of(bound));
            assert!(row.url.is_empty());
            assert_eq!(row.job, None);
        }
        let mut names = List::with_capacity(crate::LOGGED_TESTS);
        for at in 0..crate::LOGGED_TESTS {
            names.push(Box::from(format!("suite::t{at:02}").as_bytes())).unwrap();
        }
        let mut statuses: Box<[api::Status]> = Box::new([]);
        append_tier_checks(&mut statuses, &[red(names.into_boxed(), Some(70), None)], &[], None, 8, 4096, 65_536);
        assert!(statuses[0].description.ends_with(b"suite::t63, and 6 more."));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the test selects the verdict row by context")]
    fn a_logged_red_links_the_whole_execution_without_a_job_pin() {
        const WHOLE_URL: &[u8] = b"https://forge.example/run/71";
        let mut entry = red(Box::new([b"suite.alpha".as_slice().into()]), Some(1), None);
        let LoggedVerdict::Red { whole, .. } = &mut entry.verdict else { panic!("red fixture") };
        *whole = Some(crate::TierExecution {
            run: crate::ReceiptRun { id: 76, number: 71, url: WHOLE_URL.into() },
            commit: [7; 32],
        });
        let mut statuses: Box<[api::Status]> = Box::new([]);
        append_tier_checks(&mut statuses, &[entry], &[], None, 8, 1024, 65_536);
        let row = statuses.iter().find(|row| row.context.as_ref() == b"temper/verdict/main").expect("red row");
        assert_eq!(row.url.as_ref(), WHOLE_URL);
        assert_eq!(row.job, None);
    }

    fn forge_and_gate() -> (api::Status, LandingFailure) {
        let forge = api::Status {
            at: skein_lib::Time::ZERO,
            context: b"own".as_slice().into(),
            check: api::Check::Passed,
            description: Box::new([]),
            url: Box::new([]),
            job: None,
        };
        let gate = LandingFailure {
            report: crate::ReceiptReport::Unset,
            gate: b"gate".as_slice().into(),
            run: crate::ReceiptRun { id: 11, number: 3, url: b"run-url".as_slice().into() },
            prefix: [7; 32],
            base: None,
            jobs: Box::new([crate::ReceiptJob { job: 17, attempt: 2, name: b"test".as_slice().into() }]),
        };
        (forge, gate)
    }

    #[test]
    fn tier_checks_give_way_to_gate_jobs_and_displace_forge_rows_within_the_answer() {
        let (forge, gate) = forge_and_gate();
        let red = red(Box::new([Box::new([b'x'; 512]), Box::new([b'y'; 512])]), Some(2), None);
        let mut second = red.clone();
        second.tier = b"fuzzy".as_slice().into();
        for (rows, expected) in [
            (4, &[b"own".as_slice(), b"temper/gate/test", b"temper/verdict/main", b"temper/verdict/fuzzy"][..]),
            (3, &[b"temper/gate/test".as_slice(), b"temper/verdict/main", b"temper/verdict/fuzzy"][..]),
            (2, &[b"temper/gate/test".as_slice(), b"temper/verdict/main"][..]),
            (1, &[b"temper/gate/test".as_slice()][..]),
        ] {
            let mut statuses: Box<[api::Status]> = Box::new([forge.clone(), forge.clone()]);
            append_tier_checks(
                &mut statuses,
                &[red.clone(), second.clone()],
                &[],
                Some(gate.clone()),
                rows,
                8192,
                65_536,
            );
            assert_eq!(statuses.len(), expected.len());
            for (row, context) in statuses.iter().zip(expected) {
                assert_eq!(row.context.as_ref(), *context);
            }
            let mut found = false;
            for row in &statuses {
                if row.job.is_some() {
                    found = true;
                    assert_eq!(row.job, Some(api::JobAttempt { head: [7; 32], run: 11, job: 17, attempt: 2 }));
                    assert_eq!(
                        row.description.as_ref(),
                        b"Row bound: gate jobs take precedence; remaining checks omitted."
                    );
                }
            }
            assert!(found);
        }
        let mut statuses: Box<[api::Status]> = Box::new([forge]);
        append_tier_checks(&mut statuses, &[red, second], &[], None, 8, 8192, 512);
        let mut bytes = 0_usize;
        for status in &statuses {
            bytes += status_text_bytes(status);
        }
        assert!(bytes <= 512);
        assert!(statuses[1].description.ends_with(b"and 2 more."));
        assert!(statuses[2].description.ends_with(b"and 2 more."));
    }

    fn attempt(part: TierAttemptPart, outcome: TierJobOutcome) -> TierAttempt {
        TierAttempt {
            tier: b"after".as_slice().into(),
            run: 12,
            part,
            execution: crate::TierExecution {
                run: crate::ReceiptRun { id: 9876, number: 345, url: b"run-345".as_slice().into() },
                commit: [0; 32],
            },
            job: crate::ReceiptJob { job: 55, attempt: 1, name: b"tier".as_slice().into() },
            outcome,
        }
    }

    #[test]
    fn tier_job_rows_use_api_ids_and_outcome_states() {
        const TIP: [u8; 32] = [7; 32];
        const PROBED: [u8; 32] = [6; 32];
        const FIRST_ATTEMPT: u32 = 1;
        const RETRY: u32 = 2;
        for (part, outcome, commit, number, check, description) in [
            (
                TierAttemptPart::Rerun,
                TierJobOutcome::Failed,
                TIP,
                FIRST_ATTEMPT,
                api::Check::Failed,
                "after run 12 failed-test rerun, forge run 345, attempt 1: failed.",
            ),
            (
                TierAttemptPart::Whole,
                TierJobOutcome::Failed,
                TIP,
                FIRST_ATTEMPT,
                api::Check::Failed,
                "after run 12 judged run, forge run 345, attempt 1: failed.",
            ),
            (
                TierAttemptPart::Whole,
                TierJobOutcome::Passed,
                TIP,
                RETRY,
                api::Check::Passed,
                "after run 12 judged run, forge run 345, attempt 2: passed.",
            ),
            (
                TierAttemptPart::Probe,
                TierJobOutcome::Failed,
                PROBED,
                FIRST_ATTEMPT,
                api::Check::Failed,
                "after run 12 bisection probe, forge run 345, attempt 1: failed.",
            ),
            (
                TierAttemptPart::Probe,
                TierJobOutcome::Cancelled,
                PROBED,
                FIRST_ATTEMPT,
                api::Check::Failed,
                "after run 12 bisection probe, forge run 345, attempt 1: cancelled.",
            ),
            (
                TierAttemptPart::Whole,
                TierJobOutcome::Skipped,
                TIP,
                FIRST_ATTEMPT,
                api::Check::Passed,
                "after run 12 judged run, forge run 345, attempt 1: skipped.",
            ),
            (
                TierAttemptPart::Whole,
                TierJobOutcome::Unfinished,
                TIP,
                FIRST_ATTEMPT,
                api::Check::Pending,
                "after run 12 judged run, forge run 345, attempt 1: unfinished.",
            ),
        ] {
            let mut observed = attempt(part, outcome);
            observed.execution.commit = commit;
            observed.job.attempt = number;
            let row = attempt_check(observed);
            assert_eq!(row.context.as_ref(), b"temper/tier/after/tier");
            assert_eq!(row.check, check);
            assert_eq!(row.description.as_ref(), description.as_bytes());
            assert_eq!(row.url.as_ref(), b"run-345");
            assert_eq!(row.job, Some(api::JobAttempt { head: commit, run: 9876, job: 55, attempt: number }));
        }
    }

    #[test]
    fn judged_entries_explain_when_no_attempts_are_kept() {
        for check in [api::Check::Failed, api::Check::Passed] {
            let mut rows = List::uncapped();
            append_attempt_checks(&mut rows, b"after", 12, check, Box::new([]));
            let [row] = rows.as_slice() else { panic!("one missing evidence row") };
            assert_eq!(row.context.as_ref(), b"temper/tier/after");
            assert_eq!(row.check, check);
            assert_eq!(
                row.description.as_ref(),
                b"after run 12: none of its job attempts is kept here (judged by receipt, or older than the 128 kept)."
            );
            assert!(row.url.is_empty());
            assert_eq!(row.job, None);
        }
    }

    #[test]
    fn tier_attempts_displace_forge_rows_and_report_whole_omissions() {
        // A forge row is larger than the space freed by replacing one attempt with its remainder.
        const FORGE_DESCRIPTION_BYTES: usize = 192;
        // Text including check framing and pins: gate (with cut words), red, and both attempts.
        const GATE_BYTES: usize = b"temper/gate/test: failed Row bound: gate jobs take precedence; remaining checks omitted. run-url\nread_ci what=job commit 0707070707070707070707070707070707070707070707070707070707070707 run 11 job 17 attempt 2\n".len();
        const RED_BYTES: usize = b"temper/verdict/main: failed main run 7 found this landing red: case. \nNo job attempt resolved from this check's link.\n".len();
        const ATTEMPT_BYTES: usize = b"temper/tier/after/tier: failed after run 12 judged run, forge run 345, attempt 1: failed. run-345\nread_ci what=job commit 0000000000000000000000000000000000000000 run 9876 job 55 attempt 1\ntemper/tier/after/retry: failed after run 12 failed-test rerun, forge run 345, attempt 1: failed. run-345\nread_ci what=job commit 0000000000000000000000000000000000000000 run 9876 job 55 attempt 1\n".len();
        const LOCAL_BYTES: usize = GATE_BYTES + RED_BYTES + ATTEMPT_BYTES;
        const ONE_BYTE_SHORT: usize = LOCAL_BYTES - 1;
        // Gate plus red plus two attempts fit without the forge's rows.
        const LOCAL_ROWS: u32 = 4;
        const WITH_FORGE_ROW: u32 = LOCAL_ROWS + 1;
        const ONE_ROW_SHORT: u32 = LOCAL_ROWS - 1;
        const KEEP: &[&[u8]] =
            &[b"temper/gate/test", b"temper/verdict/main", b"temper/tier/after/tier", b"temper/tier/after/retry"];
        const CUT: &[&[u8]] = &[b"temper/gate/test", b"temper/verdict/main", b"temper/tier/after/tier", b"temper/tier"];
        let (mut forge, gate) = forge_and_gate();
        forge.description = Box::new([b'f'; FORGE_DESCRIPTION_BYTES]);
        let tiers = [red(Box::new([b"case".as_slice().into()]), Some(1), None)];
        let first = attempt_check(attempt(TierAttemptPart::Whole, TierJobOutcome::Failed));
        let mut next = attempt(TierAttemptPart::Rerun, TierJobOutcome::Failed);
        next.job.name = b"retry".as_slice().into();
        let attempts = [first, attempt_check(next)];
        for (rows, bytes, contexts, omitted) in [
            (LOCAL_ROWS, LOCAL_BYTES, KEEP, None),
            (WITH_FORGE_ROW, LOCAL_BYTES, KEEP, None),
            (
                WITH_FORGE_ROW,
                ONE_BYTE_SHORT,
                CUT,
                Some(b"Tier job attempt rows omitted at the answer bound: 1.".as_slice()),
            ),
            (
                ONE_ROW_SHORT,
                LOCAL_BYTES,
                &[b"temper/gate/test".as_slice(), b"temper/verdict/main", b"temper/tier"][..],
                Some(b"Tier job attempt rows omitted at the answer bound: 2.".as_slice()),
            ),
        ] {
            let mut statuses: Box<[api::Status]> =
                Box::new([forge.clone(), forge.clone(), forge.clone(), forge.clone()]);
            append_tier_checks(
                &mut statuses,
                &tiers,
                &attempts,
                Some(gate.clone()),
                rows,
                1024,
                u32::try_from(bytes).unwrap(),
            );
            assert_eq!(statuses.len(), contexts.len());
            let mut remainder = None;
            for (row, context) in statuses.iter().zip(contexts) {
                assert_eq!(row.context.as_ref(), *context);
                if row.context.starts_with(b"temper/tier/") {
                    assert!(attempts.contains(row), "a kept attempt is unchanged");
                }
                if row.context.as_ref() == b"temper/tier" {
                    remainder = Some(row.description.as_ref());
                }
            }
            assert_eq!(remainder, omitted);
        }
    }

    #[test]
    fn gate_jobs_reserve_rows_and_report_displaced_forge_checks() {
        let failure = LandingFailure {
            report: crate::ReceiptReport::Unset,
            gate: b"gate".as_slice().into(),
            run: crate::ReceiptRun { id: 11, number: 3, url: b"https://forge.example/run/3".as_slice().into() },
            prefix: [7; 32],
            base: None,
            jobs: Box::new([crate::ReceiptJob { job: 17, attempt: 2, name: b"test".as_slice().into() }]),
        };
        let first = api::Status {
            at: skein_lib::Time::ZERO,
            context: b"build".as_slice().into(),
            check: api::Check::Passed,
            description: Box::new([]),
            url: Box::new([]),
            job: None,
        };
        let second = api::Status { context: b"fmt".as_slice().into(), ..first.clone() };
        for (rows, kept) in [(3, 2), (2, 1), (1, 0)] {
            let mut statuses: Box<[api::Status]> = Box::new([first.clone(), second.clone()]);
            append_gate_checks(&mut statuses, failure.clone(), rows);
            assert_eq!(statuses.len(), kept + 1);
            let (gate, own) = statuses.split_last().expect("gate job");
            assert_eq!(own, &([first.clone(), second.clone()])[..kept]);
            assert_eq!(gate.context.as_ref(), b"temper/gate/test");
            assert_eq!(gate.check, api::Check::Failed);
            assert_eq!(gate.url, failure.run.url);
            assert_eq!(gate.job, Some(api::JobAttempt { head: failure.prefix, run: 11, job: 17, attempt: 2 }));
            assert_eq!(gate.description.is_empty(), kept == 2);
            if kept < 2 {
                assert_eq!(
                    gate.description.as_ref(),
                    b"Row bound: gate jobs take precedence; remaining checks omitted."
                );
            }
        }
    }
}
