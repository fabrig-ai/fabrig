//! Classify a close job at the branch read after it ends.
use crate::{ChangeRow, CloseFailures, CloseRefresh, CloserRow, Domain, Name, Request};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_json::{Kind, document::Document};
use skein_lib::{Decimal, List, Queue, Wall, bytes};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_closer::{
    Running, Step,
    relay::{CLOSE_FAILURES, CLOSE_REFUSED_AT as PREFIX},
};
use temper_engine_domain_forge_landing::{Fault, Judgement, Shown, judge};

const BASE: &[u8] = b", against main at ";
const MOVES: &[u8] = b"; it checks again once the goal's branch or main moves.";
const BROKE: &[u8] = b"the close check broke and didn't judge the goal: ";
const LOST: &[u8] = b"the close check's runner was lost and didn't judge the goal: ";
const AGAIN: &[u8] = b"; its release runs it again.";
const FINISHED: &[u8] = b"it finished with ";
const RESULT_PREFIX_BYTES: usize = 64;
const HOLD_BYTES: u32 = jig_domain_core_vocabulary::tasks::HOLD_ACCOUNT_BYTES;
// The Work line reserves its prefix and period.
const WORK_NAMES_BYTES: usize = 256_usize.saturating_sub(b"Repairing: the close check refused the branch: .".len());

/// A close refusal can remain in the row after it stops being the current hold.
fn refusal_held(row: &ChangeRow) -> Option<Wall> {
    let change::State::Held { was, hold } = &row.change.state else { return None };
    if row.close.is_some()
        && **was == (change::State::Producing { requested: true })
        && hold.cause == change::Cause::CloseRefused
    {
        Some(hold.since)
    } else {
        None
    }
}

pub(crate) fn released(row: &mut ChangeRow) {
    if let Some(since) = refusal_held(row)
        && !matches_preparing(row.close_refresh)
    {
        row.close_refresh = Some(CloseRefresh::Preparing { since });
    }
}

const fn matches_preparing(refresh: Option<CloseRefresh>) -> bool {
    match refresh {
        Some(CloseRefresh::Preparing { .. }) => true,
        Some(CloseRefresh::Moved) | None => false,
    }
}

pub(crate) fn stale_hold(row: &ChangeRow) -> bool {
    refusal_held(row).is_some()
        && (row.close_refresh.is_some() || row.change.released == Some(change::Cause::CloseRefused))
}

/// Record only qualified moves, not an absent, old, unresolved or merely hinted tip.
/// The close checks its base (the goal branch), never its own scratch branch.
pub(crate) fn moved(d: &mut Domain, name: &Name, commit: Commit, out: &mut Queue<Request>) {
    if !d.holds.contains_key(name) {
        return;
    }
    let mut tasks = List::uncapped();
    for (task, row) in d.changes() {
        if row.close.is_some()
            && !row.frozen()
            && row.close_refresh.is_none()
            && row.repository.forge == name.forge
            && row.repository.repository == name.repository
            && crate::items::branch_matches(name, &row.base)
            && let Some(at) = row.close_at
            && at.branch != commit
        {
            tasks.push(*task).expect("bounded close changes");
        }
    }
    for task in tasks.into_boxed() {
        let row = d.changes.get_mut(&task).expect("selected close change");
        row.close_refresh = match refusal_held(row) {
            Some(since) => Some(CloseRefresh::Preparing { since }),
            None => Some(CloseRefresh::Moved),
        };
        let saved = row.clone();
        crate::domain::save_change(d, out, saved);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CloseRepair {
    pub goal: u64,
    pub closer: u64,
    /// Replace only this task's close hold, not an independent hold.
    pub task: u64,
    pub since: Wall,
    /// The retained row that dates the refusal; also the repository for the project fence.
    pub source: u64,
    pub current: bool,
}

impl Domain {
    /// The closer's current repair, before joining the live goal's task holds.
    #[must_use]
    pub fn close_repair(&self, closer: u64) -> Option<CloseRepair> {
        repair(self, self.closer(closer)?)
    }
}

/// The change document's fact, without task or goal context.
#[must_use]
pub fn change_attention(row: &ChangeRow) -> Option<crate::parts::ChangeFact> {
    if stale_hold(row) { None } else { crate::parts::fact(&row.change) }
}

fn repair(d: &Domain, closer: &CloserRow) -> Option<CloseRepair> {
    if closer.done {
        return None;
    }
    let (latest, earlier) = closer.close_changes.split_last()?;
    let running = match closer.closer.running {
        Some(Running { step: Step::Close, change }) => Some(change),
        Some(Running { step: Step::Land | Step::CatchUp, .. }) => return None,
        None => None,
    };
    let row = d.change(*latest);
    let mut repair = CloseRepair {
        goal: closer.goal,
        closer: closer.task,
        task: *latest,
        source: *latest,
        since: Wall::EPOCH,
        current: false,
    };
    if closer.superseded.contains(latest) {
        // Cancellation can be admitted before there is room for the replacement.
        repair.since = refused_since(row?)?;
    } else if running == Some(*latest) {
        if let Some(row) = row {
            if row.frozen() {
                return None;
            }
            if let Some(since) = refusal_held(row) {
                repair.since = since;
                repair.current = !stale_hold(row);
                return Some(repair);
            }
            if let Some(CloseRefresh::Preparing { since }) = row.close_refresh {
                repair.since = since;
                return Some(repair);
            }
            // Once the job is admitted this is ordinary closing, even before a result.
            if row.close_at.is_some() || row.delegate.is_some() {
                return None;
            }
        }
        let prior = earlier.last()?;
        if !closer.superseded.contains(prior) {
            return None;
        }
        repair.source = *prior;
        repair.since = refused_since(d.change(*prior)?)?;
    } else {
        return None;
    }
    Some(repair)
}

fn refused_since(row: &ChangeRow) -> Option<Wall> {
    match row.close_refresh {
        Some(CloseRefresh::Preparing { since }) => Some(since),
        Some(CloseRefresh::Moved) | None => {
            if let Some(since) = refusal_held(row) {
                Some(since)
            } else if row.close_at?.refused.is_some() {
                Some(row.change.since)
            } else {
                None
            }
        }
    }
}

pub(crate) fn judged(row: &mut ChangeRow, pushed: bool) -> Option<Box<[u8]>> {
    let (_, kind) = row.delegate.as_ref()?;
    if row.delegate_status != change::Status::Passed
        || *kind != change::Delegate::Close
        || row.change.state != (change::State::Producing { requested: true })
    {
        return None;
    }
    match result(&row.report, row.close_at, pushed) {
        Some(Verdict::Settled) => clear_findings(row),
        Some(Verdict::Outdated(finding)) => {
            // No landing judgement was made. Leave the job passed so the change can end without a hold.
            clear_findings(row);
            let at = row.close_at.as_mut().expect("an outdated finding names its attempt");
            at.outdated = Some(finding);
        }
        Some(Verdict::Refused { counts, failures, words, goal_words }) => {
            let at = row.close_at.as_mut().expect("a refusal names its attempt");
            at.refused = Some(change::CloseRefused { counts });
            at.outdated = None;
            row.close_failures = Some(failures);
            row.delegate_status = change::Status::Failed;
            row.producer_failure = Some(words);
            row.report = Box::new([]);
            return Some(goal_words);
        }
        None => {
            let words = finished_words(&row.report);
            row.delegate_status = change::Status::Failed;
            row.producer_failure = Some(words);
            row.report = Box::new([]);
            clear_findings(row);
        }
    }
    None
}

pub(crate) fn failed_words(words: &[u8], failed: bool, lost: bool) -> Box<[u8]> {
    match judge(Shown::Nothing, if lost { Some(Fault::Lost) } else { None }) {
        Judgement::Runner(Fault::Lost) => not_judged(LOST, words),
        Judgement::Broke => {
            if failed {
                not_judged(BROKE, words)
            } else {
                finished_words(words)
            }
        }
        Judgement::Passed
        | Judgement::Refused
        | Judgement::Runner(
            Fault::SetUp
            | Fault::Completion
            | Fault::NoStep
            | Fault::Cancelled
            | Fault::OtherCommit
            | Fault::MissingWorkflow
            | Fault::Unreported,
        ) => unreachable!("no close verdict and at most a lost job"),
    }
}

pub(crate) fn clear_findings(row: &mut ChangeRow) {
    row.close_failures = None;
    if let Some(at) = &mut row.close_at {
        at.refused = None;
        at.outdated = None;
    }
}

fn not_judged(prefix: &[u8], reason: &[u8]) -> Box<[u8]> {
    let room = skein_lib::usize_of(HOLD_BYTES).saturating_sub(prefix.len()).saturating_sub(AGAIN.len());
    let reason = bytes::utf8_replaced(reason);
    bytes::concat(&[prefix, bytes::utf8_prefix(&reason, room), AGAIN])
}

fn finished_words(result: &[u8]) -> Box<[u8]> {
    let end = result.len().min(RESULT_PREFIX_BYTES);
    let prefix = if bytes::is_utf8(result) {
        bytes::utf8_prefix(result, end)
    } else {
        result.get(..end).expect("bounded result prefix")
    };
    not_judged(BROKE, &bytes::concat(&[FINISHED, prefix]))
}

enum Verdict {
    Settled,
    Refused { counts: Option<Commit>, failures: CloseFailures, words: Box<[u8]>, goal_words: Box<[u8]> },
    Outdated(change::CloseOutdated),
}

fn result(raw: &[u8], at: Option<change::CloseAt>, pushed: bool) -> Option<Verdict> {
    let length = u32::try_from(raw.len()).ok()?;
    let limits = skein_json::tokenizer::Limits { depth: 4, string: length, number: 20, chunk: 256, length };
    let document =
        skein_json::parse(raw, &limits, &skein_json::document::Limits { tokens: length, text: length }).ok()?;
    if let Some(object) = document.member(0, b"outdated") {
        let start = typed_start(&document, object, at?, pushed)?;
        return outdated(&document, object, start);
    }
    if let Some(object) = document.member(0, b"refused") {
        let start = typed_start(&document, object, at?, pushed)?;
        return refusal(&document, object, start);
    }
    // A found-hook job that answers none still reports settlement: an empty `settled` array.
    strings(&document, document.member(0, b"settled")?)?;
    Some(Verdict::Settled)
}

// A typed result is the only member of the outer object and needs its job's ask and read-back.
fn typed_start(document: &Document, object: u32, at: change::CloseAt, pushed: bool) -> Option<Commit> {
    if !at.asked || pushed || object != 2 || document.value_end(object)?.checked_add(1)? != document.len() {
        return None;
    }
    Some(at.branch)
}

fn outdated(document: &Document, object: u32, start: Commit) -> Option<Verdict> {
    let head = commit(document, document.member(object, b"head")?)?;
    let why = document.token(document.member(object, b"why")?)?;
    if head != start || why.kind != Kind::String || members(document, object)? != 2 {
        return None;
    }
    let why = document.text(why)?;
    let finding = if why == b"window" {
        change::CloseOutdated::Window
    } else if why == b"ancestry" {
        change::CloseOutdated::Ancestry
    } else {
        return None;
    };
    Some(Verdict::Outdated(finding))
}

fn refusal(document: &Document, object: u32, start: Commit) -> Option<Verdict> {
    let head = commit(document, document.member(object, b"head")?)?;
    if head != start {
        return None;
    }
    let _tree = commit(document, document.member(object, b"tree")?)?;
    let base = nullable_commit(document, document.member(object, b"base")?).ok()?;
    let counts = nullable_commit(document, document.member(object, b"counts")?).ok()?;
    let names = strings(document, document.member(object, b"failures")?)?;
    let (more, expected) = match document.member(object, b"more") {
        Some(value) => (number(document, value)?, 6),
        None => (0, 5),
    };
    if members(document, object)? != expected || (names.is_empty() && more == 0) {
        return None;
    }
    let failures = refusal_failures(document, names.clone(), more);
    let words = refusal_words(document, names.clone(), more, head, base, counts);
    let goal_words = goal_refusal_words(document, names, more, head);
    Some(Verdict::Refused { counts, failures, words, goal_words })
}

fn members(document: &Document, object: u32) -> Option<u32> {
    let end = document.value_end(object)?.checked_sub(1)?;
    let start = object.checked_add(1)?;
    let mut members = 0_u32;
    let mut cursor = start;
    for index in start..end {
        if index != cursor {
            continue;
        }
        members = members.checked_add(1)?;
        cursor = document.value_end(index.checked_add(1)?)?;
    }
    Some(members)
}

fn strings(document: &Document, array: u32) -> Option<core::ops::Range<u32>> {
    if document.token(array)?.kind != Kind::ArrayStart {
        return None;
    }
    let names = array.checked_add(1)?..document.value_end(array)?.checked_sub(1)?;
    for index in names.clone() {
        if document.token(index)?.kind != Kind::String {
            return None;
        }
    }
    Some(names)
}

fn number(document: &Document, index: u32) -> Option<u64> {
    let token = document.token(index)?;
    if token.kind != Kind::Number {
        return None;
    }
    bytes::decimal(document.text(token)?)
}

fn nullable_commit(document: &Document, index: u32) -> Result<Option<Commit>, ()> {
    if document.token(index).ok_or(())?.kind == Kind::Null {
        Ok(None)
    } else {
        let commit = commit(document, index).ok_or(())?;
        Ok(Some(commit))
    }
}

fn commit(document: &Document, index: u32) -> Option<Commit> {
    let token = document.token(index)?;
    if token.kind != Kind::String {
        return None;
    }
    let text = document.text(token)?;
    if text.len() != 40 && text.len() != 64 {
        return None;
    }
    let mut commit = [0; 32];
    for (byte, pair) in commit.iter_mut().zip(text.as_chunks::<2>().0) {
        let high = bytes::hex_value(*pair.first()?)?;
        let low = bytes::hex_value(*pair.get(1)?)?;
        *byte = high.checked_mul(16)?.checked_add(low)?;
    }
    Some(commit)
}

fn goal_refusal_words(document: &Document, names: core::ops::Range<u32>, more: u64, head: Commit) -> Box<[u8]> {
    let suffix = Decimal::of(more);
    let mut size = PREFIX.len().saturating_add(12).saturating_add(CLOSE_FAILURES.len()).saturating_add(1);
    for index in names.clone() {
        let separator = if index == names.start { 0 } else { 2 };
        size = size.saturating_add(separator).saturating_add(name(document, index).len());
    }
    if more != 0 {
        size = size.saturating_add(b" and  more".len()).saturating_add(suffix.as_bytes().len());
    }
    let mut words = List::with_capacity(u32::try_from(size).expect("bounded close result and framing"));
    append(&mut words, PREFIX);
    short_commit(&mut words, &head);
    append(&mut words, CLOSE_FAILURES);
    for index in names.clone() {
        if index != names.start {
            append(&mut words, b", ");
        }
        append(&mut words, name(document, index));
    }
    if more != 0 {
        append(&mut words, b" and ");
        append(&mut words, suffix.as_bytes());
        append(&mut words, b" more");
    }
    append(&mut words, b".");
    words.into_boxed()
}

fn refusal_words(
    document: &Document,
    names: core::ops::Range<u32>,
    more: u64,
    head: Commit,
    base: Option<Commit>,
    counts: Option<Commit>,
) -> Box<[u8]> {
    let mut words = List::with_capacity(HOLD_BYTES);
    append(&mut words, PREFIX);
    short_commit(&mut words, &head);
    append(&mut words, BASE);
    if let Some(base) = base {
        short_commit(&mut words, &base);
    } else {
        append(&mut words, b"no base");
    }
    append(&mut words, b" with counts ");
    if let Some(counts) = counts {
        short_commit(&mut words, &counts);
    } else {
        append(&mut words, b"none");
    }
    append(&mut words, b": ");
    let room = skein_lib::usize_of(words.room()).saturating_sub(MOVES.len());
    let kept = fitting_names(document, names.clone(), more, room, NameLine::Hold);
    for index in names.start..kept {
        if index != names.start {
            append(&mut words, b", ");
        }
        append(&mut words, name(document, index));
    }
    let omitted = omitted(kept, names.end, more);
    if omitted != 0 {
        if kept != names.start {
            append(&mut words, b" and ");
        }
        append(&mut words, Decimal::of(omitted).as_bytes());
        append(&mut words, b" more");
    }
    append(&mut words, MOVES);
    words.into_boxed()
}

fn refusal_failures(document: &Document, names: core::ops::Range<u32>, more: u64) -> CloseFailures {
    let kept = fitting_names(document, names.clone(), more, WORK_NAMES_BYTES, NameLine::Work);
    let mut prefix = List::with_capacity(kept.saturating_sub(names.start));
    for index in names.start..kept {
        prefix.push(Box::from(name(document, index))).expect("fitted prefix");
    }
    CloseFailures { names: prefix.into_boxed(), more: omitted(kept, names.end, more) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NameLine {
    Hold,
    Work,
}

fn fitting_names(document: &Document, names: core::ops::Range<u32>, more: u64, room: usize, line: NameLine) -> u32 {
    let mut length = 0_usize;
    let mut kept = names.start;
    for index in names.clone() {
        let name = name(document, index);
        let separator = if index == names.start { 0 } else { b", ".len() };
        length = length.saturating_add(separator).saturating_add(name.len());
        if length > room || (line == NameLine::Work && !work_name(name)) {
            break;
        }
        let end = index.saturating_add(1);
        let omitted = omitted(end, names.end, more);
        let tail =
            if omitted == 0 { 0 } else { b" and  more".len().saturating_add(Decimal::of(omitted).as_bytes().len()) };
        if length.saturating_add(tail) <= room {
            kept = end;
        }
    }
    kept
}

fn work_name(name: &[u8]) -> bool {
    const LINE_BREAKS: &[&[u8]] =
        &[b"\n", b"\r", b"\x0b", b"\x0c", "\u{85}".as_bytes(), "\u{2028}".as_bytes(), "\u{2029}".as_bytes()];
    if name.is_empty() {
        return false;
    }
    for separator in LINE_BREAKS {
        if bytes::find(name, separator).is_some() {
            return false;
        }
    }
    true
}

fn omitted(kept: u32, end: u32, more: u64) -> u64 {
    more.saturating_add(u64::from(end.saturating_sub(kept)))
}

fn name(document: &Document, index: u32) -> &[u8] {
    let token = document.token(index).expect("name from the validated string array");
    document.text(token).expect("decoded name from the validated string array")
}

fn append(words: &mut List<u8>, text: &[u8]) {
    for byte in text {
        words.push(*byte).expect("fitted close refusal words");
    }
}

fn short_commit(words: &mut List<u8>, commit: &Commit) {
    for byte in commit.get(..6).expect("six bytes of a commit") {
        append(words, &crate::hex(*byte));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: change::CloseAt =
        change::CloseAt { branch: [0x11; 32], landing: [0x22; 32], asked: true, refused: None, outdated: None };
    const REFUSED_AT: change::CloseAt = change::CloseAt { refused: Some(change::CloseRefused { counts: None }), ..AT };
    const REFUSAL: &[u8] = br#"{"refused":{"head":"1111111111111111111111111111111111111111111111111111111111111111","tree":"2222222222222222222222222222222222222222","base":null,"counts":null,"failures":["test A::rules rule_00"]}}"#;

    fn refusal_result(names: &str, more: u64) -> Box<[u8]> {
        format!(
            r#"{{"refused":{{"head":"1111111111111111111111111111111111111111111111111111111111111111","tree":"2222222222222222222222222222222222222222","base":null,"counts":null,"failures":[{names}],"more":{more}}}}}"#
        )
        .into_bytes()
        .into_boxed_slice()
    }

    #[test]
    fn work_keeps_whole_names_in_order_with_the_omitted_count() {
        // 48 framing + 4 first name + 2 separator + 190 second name + 12 for " and 10 more".
        const FITTING_REPEATS: usize = 95;
        const WORKER_OMITTED: u64 = 9;
        let first = b"zeta";
        let second = "é".repeat(FITTING_REPEATS);
        let too_long = format!("{second}x");
        for (name, names, more) in [
            (&second, Box::<[Box<[u8]>]>::from([first.as_slice().into(), second.as_bytes().into()]), 10),
            (&too_long, Box::<[Box<[u8]>]>::from([first.as_slice().into()]), 11),
        ] {
            let result = refusal_result(&format!(r#""z\u0065ta","{name}","alphabet""#), WORKER_OMITTED);
            let row = finished(AT, &result, false);
            assert_eq!(row.close_failures, Some(CloseFailures { names, more }));
        }
    }

    fn refusal_with_long_first_name() -> (Box<[u8]>, Box<[u8]>) {
        const LONG_NAME_BYTES: usize = 512; // Fills the hold's bound even without framing.
        let long = "x".repeat(LONG_NAME_BYTES);
        let result = refusal_result(&format!(r#""{long}","short""#), 0);
        (long.into_bytes().into_boxed_slice(), result)
    }

    #[test]
    fn work_does_not_skip_an_overlong_first_name() {
        let (_, result) = refusal_with_long_first_name();
        let row = finished(AT, &result, false);
        assert_eq!(row.close_failures, Some(CloseFailures { names: Box::new([]), more: 2 }));
    }

    #[test]
    fn the_goal_hears_names_that_do_not_fit_the_hold() {
        let (long, result) = refusal_with_long_first_name();
        let (row, goal_words) = finished_with_words(AT, &result, false);
        let hold = row.producer_failure.expect("a refusal has a hold account");
        let message = goal_words.expect("the goal is told");
        assert!(hold.len() <= skein_lib::usize_of(HOLD_BYTES));
        assert!(hold.ends_with(&bytes::concat(&[b"2 more", MOVES])));
        assert!(message.ends_with(&bytes::concat(&[&long, b", short."])));
    }

    const REFUSED_HEAD: &[u8] =
        b"the close check refused the goal's branch at 111111111111, against main at no base with counts none: ";
    const GOAL_HEAD: &[u8] =
        b"the close check refused the goal's branch at 111111111111; every failure its result names, in the check's order: ";

    /// The names joined by `separator`, each wrapped in `wrap` on both sides.
    fn joined(names: &[&[u8]], separator: &[u8], wrap: &[u8]) -> Box<[u8]> {
        let mut text: Box<[u8]> = Box::new([]);
        for (index, name) in names.iter().enumerate() {
            let before: &[u8] = if index == 0 { b"" } else { separator };
            text = bytes::concat(&[&text, before, wrap, name, wrap]);
        }
        text
    }

    /// The hold and the goal's words a refusal of `AT` makes.
    fn refused(names: &[&[u8]], more: u64) -> (Box<[u8]>, Box<[u8]>) {
        let listed = joined(names, b",", b"\"");
        let result = bytes::concat(&[
            br#"{"refused":{"head":"1111111111111111111111111111111111111111111111111111111111111111","tree":"2222222222222222222222222222222222222222","base":null,"counts":null,"failures":["#,
            &listed,
            b"],\"more\":",
            Decimal::of(more).as_bytes(),
            b"}}",
        ]);
        let (row, goal_words) = finished_with_words(AT, &result, false);
        (row.producer_failure.expect("a refusal has a hold account"), goal_words.expect("the goal is told"))
    }

    #[test]
    fn a_refusal_names_every_failure_in_the_checks_order() {
        let names: [&[u8]; 3] = [b"test A::rules rule_00", b"test B::world rule_01", b"test A::fuzzy rule_02"];
        let (hold, goal) = refused(&names, 0);
        let listed = joined(&names, b", ", b"");
        assert_eq!(hold, bytes::concat(&[REFUSED_HEAD, &listed, MOVES]));
        assert_eq!(goal, bytes::concat(&[GOAL_HEAD, &listed, b"."]));
    }

    #[test]
    fn a_refusal_counts_the_failures_that_do_not_fit_its_hold() {
        const ALREADY_OMITTED: u64 = 3; // Omitted by the check before the engine fits the hold.
        const TAIL: &[u8] = b" and 4 more"; // The second name and the check's three.
        let room = skein_lib::usize_of(HOLD_BYTES) - REFUSED_HEAD.len() - MOVES.len();
        // Fills the hold with its count; the second name would cross it.
        let mut name = List::with_capacity(u32::try_from(room - TAIL.len()).expect("a hold-sized name"));
        while name.room() != 0 {
            name.push(b'x').expect("a name that fits");
        }
        let first = name.into_boxed();
        let second: &[u8] = b"test B::world rule_01";
        let (hold, goal) = refused(&[&first, second], ALREADY_OMITTED);
        assert_eq!(hold, bytes::concat(&[REFUSED_HEAD, &first, TAIL, MOVES]));
        assert_eq!(hold.len(), skein_lib::usize_of(HOLD_BYTES));
        assert_eq!(goal, bytes::concat(&[GOAL_HEAD, &first, b", ", second, b" and 3 more."]));
    }

    #[test]
    fn the_goal_hears_nine_failures_whole_while_the_hold_keeps_what_fits() {
        let names: [&[u8]; 9] = [
            b"test temper-engine-domain-world::suite forge_routes::goal_closes::rule_0",
            b"test temper-worker-domain-world::suite forge_routes::goal_closes::rule_1",
            b"test temper-engine-domain-world::suite forge_routes::goal_closes::rule_2",
            b"test temper-worker-domain-world::suite forge_routes::goal_closes::rule_3",
            b"test temper-engine-domain-world::suite forge_routes::goal_closes::rule_4",
            b"test temper-worker-domain-world::suite forge_routes::goal_closes::rule_5",
            b"test temper-engine-domain-world::suite forge_routes::goal_closes::rule_6",
            b"test temper-worker-domain-world::suite forge_routes::goal_closes::rule_7",
            b"test temper-engine-domain-world::suite forge_routes::goal_closes::rule_8",
        ];
        let (hold, goal) = refused(&names, 0);
        assert_eq!(goal, bytes::concat(&[GOAL_HEAD, &joined(&names, b", ", b""), b"."]));
        assert!(hold.len() <= skein_lib::usize_of(HOLD_BYTES));
        let mut kept = 0;
        for name in names {
            if bytes::find(&hold, name).is_none() {
                break;
            }
            kept += 1;
        }
        assert!((1..names.len()).contains(&kept), "the hold keeps some failures and leaves some");
        let listed = joined(names.get(..kept).expect("kept names"), b", ", b"");
        let rest = Decimal::of(u64::try_from(names.len() - kept).expect("a small count"));
        assert_eq!(hold, bytes::concat(&[REFUSED_HEAD, &listed, b" and ", rest.as_bytes(), b" more", MOVES]));
    }

    #[test]
    fn a_refusal_carries_the_checks_own_more_count_to_the_hold_and_the_goal() {
        let (hold, goal) = refused(&[b"test A::rules rule_00"], 3);
        assert_eq!(hold, bytes::concat(&[REFUSED_HEAD, b"test A::rules rule_00 and 3 more", MOVES]));
        assert_eq!(goal, bytes::concat(&[GOAL_HEAD, b"test A::rules rule_00 and 3 more."]));
    }

    #[test]
    fn a_refusal_naming_no_failure_breaks_the_close_check() {
        let result = refusal_result("", 0);
        let (row, goal_words) = finished_with_words(AT, &result, false);
        assert_eq!(goal_words, None);
        assert_eq!(row.delegate_status, change::Status::Failed);
        assert_eq!(row.close_at, Some(AT));
        let prefix = result.get(..RESULT_PREFIX_BYTES).expect("a long result");
        let words = bytes::concat(&[
            b"the close check broke and didn't judge the goal: it finished with ",
            prefix,
            b"; its release runs it again.",
        ]);
        assert_eq!(row.producer_failure, Some(words));
    }

    #[test]
    fn work_counts_empty_and_multiline_names_as_omitted() {
        const WORKER_OMITTED: u64 = 3;
        for unshowable in [r#""""#, r#""split\nname""#, r#""split\rname""#, r#""split\u2028name""#] {
            let result = refusal_result(&format!(r#""first",{unshowable},"last""#), WORKER_OMITTED);
            let row = finished(AT, &result, false);
            assert_eq!(
                row.close_failures,
                Some(CloseFailures { names: Box::new([Box::from(b"first".as_slice())]), more: 5 })
            );
        }
    }

    #[test]
    fn work_saturates_the_omitted_count() {
        let row = finished(AT, &refusal_result(r#""""#, u64::MAX), false);
        assert_eq!(row.close_failures, Some(CloseFailures { names: Box::new([]), more: u64::MAX }));
    }

    #[test]
    fn settlement_and_breakage_clear_refusal_evidence() {
        for result in [br#"{"settled":[]}"#.as_slice(), b"not a verdict"] {
            let row = finished(REFUSED_AT, result, false);
            assert_eq!(row.close_failures, None);
        }
    }

    #[test]
    fn a_judged_close_distinguishes_a_refusal_from_a_broken_result() {
        let at = change::CloseAt { outdated: Some(change::CloseOutdated::Window), ..AT };
        for (result, cause) in
            [(REFUSAL, change::Cause::CloseRefused), (b"not a verdict".as_slice(), change::Cause::Failed)]
        {
            let (row, goal_words) = finished_with_words(at, result, false);
            assert_eq!(goal_words.is_some(), cause == change::Cause::CloseRefused);
            assert_eq!(row.delegate_status, change::Status::Failed);
            assert_eq!(row.close_at.unwrap().failed_cause(), cause);
            assert_eq!(row.close_at.unwrap().outdated, None);
        }
    }

    #[test]
    fn an_unrecognized_finished_close_breaks_naming_the_start_of_its_result() {
        let mut other_head = Box::<[u8]>::from(REFUSAL);
        for byte in &mut *other_head {
            if *byte == b'1' {
                *byte = b'2';
            }
        }
        for (result, reason) in [
            (br#"{"other":1}"#.as_slice(), r#"{"other":1}"#),
            (b"not JSON".as_slice(), "not JSON"),
            (&other_head, r#"{"refused":{"head":"22222222222222222222222222222222222222222222"#),
        ] {
            let (row, goal_words) = finished_with_words(AT, result, false);
            let expected = format!(
                "the close check broke and didn't judge the goal: it finished with {reason}; its release runs it again."
            );
            assert_eq!(row.producer_failure.as_deref(), Some(expected.as_bytes()), "{reason}");
            assert_eq!(
                row.delegate_status,
                change::Status::Failed,
                "{reason}: no judgment, so a hold and no second try"
            );
            assert_eq!(row.close_at.expect("the attempt").refused, None, "{reason}");
            assert_eq!(goal_words, None, "{reason}");
        }
    }

    #[test]
    fn a_finished_close_accepts_settlement_with_or_without_a_found_hook() {
        let at = change::CloseAt { outdated: Some(change::CloseOutdated::Window), ..AT };
        for result in [br#"{"settled":[]}"#.as_slice(), br#"{"settled":[],"hook":"none"}"#.as_slice()] {
            let row = finished(at, result, false);
            assert_eq!(row.delegate_status, change::Status::Passed);
            let at = row.close_at.unwrap();
            assert!(at.refused.is_none());
            assert!(at.outdated.is_none());
            assert_eq!(row.report.as_ref(), result);
        }
    }

    const OUTDATED_AT: change::CloseAt = change::CloseAt {
        branch: [
            0xc0, 0xff, 0xee, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0,
        ],
        ..AT
    };
    const HEAD: &[u8] = b"c0ffee0000010000000000000000000000000000000000000000000000000000";
    const HEAD_FIELD: &[u8] = b"{\"outdated\":{\"head\":\"";

    fn finding(head: &[u8], why: &[u8]) -> Box<[u8]> {
        bytes::concat(&[HEAD_FIELD, head, b"\",\"why\":\"", why, b"\"}}\n"])
    }

    fn finished(at: change::CloseAt, words: &[u8], pushed: bool) -> ChangeRow {
        finished_with_words(at, words, pushed).0
    }

    fn finished_with_words(at: change::CloseAt, words: &[u8], pushed: bool) -> (ChangeRow, Option<Box<[u8]>>) {
        const CLOSE_JOB: u64 = 9;
        let mut row = crate::tests::fixtures::opening_row();
        row.change.state = change::State::Producing { requested: true };
        row.delegate = Some((CLOSE_JOB, change::Delegate::Close));
        row.delegate_status = change::Status::Passed;
        row.close_at = Some(at);
        if at.refused.is_some() {
            row.close_failures = Some(CloseFailures { names: Box::new([b"previous".as_slice().into()]), more: 0 });
        }
        row.report = Box::from(words);
        let goal_words = judged(&mut row, pushed);
        (row, goal_words)
    }

    #[test]
    fn an_asked_outdated_close_does_not_break() {
        let at = change::CloseAt { refused: Some(change::CloseRefused { counts: None }), ..OUTDATED_AT };
        for (why, expected) in [
            (b"window".as_slice(), change::CloseOutdated::Window),
            (b"ancestry".as_slice(), change::CloseOutdated::Ancestry),
        ] {
            let row = finished(at, &finding(HEAD, why), false);
            assert_eq!(row.delegate_status, change::Status::Passed);
            assert_eq!(row.close_at, Some(change::CloseAt { refused: None, outdated: Some(expected), ..at }));
            assert_eq!(row.close_failures, None);
            assert!(row.producer_failure.is_none());
        }
    }

    #[test]
    fn an_invalid_outdated_close_breaks_at_once() {
        const OTHER_HEAD: &[u8] = b"1111111111111111111111111111111111111111111111111111111111111111";
        let window = finding(HEAD, b"window");
        let wrong_head = finding(OTHER_HEAD, b"window");
        let wrong_why = finding(HEAD, b"other");
        let extra_member = bytes::concat(&[HEAD_FIELD, HEAD, br#"","why":"window","extra":null}}"#]);
        let extra_outer = bytes::concat(&[HEAD_FIELD, HEAD, br#"","why":"window"},"settled":[]}"#]);
        let missing_why = bytes::concat(&[HEAD_FIELD, HEAD, b"\"}}"]);
        let trailing = bytes::concat(&[&window, b"{}"]);
        for (at, pushed, words) in [
            (change::CloseAt { asked: false, ..OUTDATED_AT }, false, window.as_ref()),
            (OUTDATED_AT, true, &window),
            (OUTDATED_AT, false, &wrong_head),
            (OUTDATED_AT, false, &wrong_why),
            (OUTDATED_AT, false, &extra_member),
            (OUTDATED_AT, false, &extra_outer),
            (OUTDATED_AT, false, &missing_why),
            (OUTDATED_AT, false, br#"{"outdated":{"why":"window"}}"#),
            (OUTDATED_AT, false, &trailing),
        ] {
            let row = finished(at, words, pushed);
            assert_eq!(row.delegate_status, change::Status::Failed, "{words:?}");
            let prefix = &words[..words.len().min(RESULT_PREFIX_BYTES)];
            let account = bytes::concat(&[
                b"the close check broke and didn't judge the goal: it finished with ",
                prefix,
                b"; its release runs it again.",
            ]);
            assert_eq!(row.producer_failure.as_deref(), Some(account.as_ref()), "{words:?}");
            assert_eq!(row.close_at.unwrap().outdated, None, "{words:?}");
        }
    }

    #[test]
    fn an_unasked_or_pushed_refusal_is_not_a_judgment() {
        for (at, pushed) in [(change::CloseAt { asked: false, ..AT }, false), (AT, true)] {
            let row = finished(at, REFUSAL, pushed);
            assert_eq!(row.delegate_status, change::Status::Failed, "{at:?}, pushed: {pushed}");
            assert_eq!(row.close_at.unwrap().failed_cause(), change::Cause::Failed);
        }
    }
}
