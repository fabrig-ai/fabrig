//! History records (domain/landing-history.md, 2, 4 and 7).
use super::fixtures;
use crate::{keys, records, v25};
use skein_codec::layout::{Mode, Plan};
use skein_lib::Wall;
use temper_engine_domain_forge_landing::HooksLeft;
use temper_engine_domain_forge_vocabulary::{Stored, history::*};

fn check(row: Stored) {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let value = records::encode(&row);
    let key = keys::encode(&temper_engine_domain_forge_vocabulary::stored_key(&row), u32::MAX).unwrap();
    assert_eq!(records::row(&key, &value, &bounds), Ok(row.clone()));
    assert!(
        value.len()
            <= usize::try_from(crate::application(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap().value)
                .unwrap()
    );
}
fn event(what: What) -> Event {
    Event {
        project: 3,
        number: 7,
        at: Wall::from_nanos(81),
        source_at: Some(Wall::from_nanos(19)),
        change: 9,
        repository: fixtures::REPO,
        landing: Some(InLanding { task: 13, round: 2, unit: 3 }),
        head: Some([1; 32]),
        base: Some([2; 32]),
        operation: 17,
        attempt: 2,
        what,
        destination: None,
    }
}
fn kinds() -> Box<[What]> {
    Box::new([
        What::Ready,
        What::Joined { line: Line::Queue, place: Some(2), priority: Some(-23) },
        What::Departed {
            line: Line::Landing,
            cause: Departure::Landing(temper_engine_domain_forge_landing::Leave::Conflict),
        },
        What::Selected,
        What::Job { job: Job::Prepare, task: 61 },
        What::Job { job: Job::Merge, task: 62 },
        What::Conflict { with: With::Branch, files: 12, left: None },
        What::Settled { with: With::Earlier, files: 3 },
        What::Asked { ask: Ask::Judgement, task: 63, gate: Some(4) },
        What::Pushed,
        What::Delivered { checked: true },
        What::Delivered { checked: false },
        What::Paused { why: Pause::BranchRed },
        What::Paused { why: Pause::TierRed },
        What::Resumed,
        What::Formed {
            members: Box::new([
                Member { change: 7, unit: 0, head: [4; 32] },
                Member { change: 8, unit: 1, head: [5; 32] },
            ]),
            place: 2,
        },
        What::Gate { gate: 3, key: [9; 32] },
        What::Proved { proofs: Box::new([Proof { gate: 3, run: Some(31) }, Proof { gate: 4, run: None }]) },
        What::Proved { proofs: Box::new([]) },
        What::Search,
        What::Searched { green: Some([2; 32]), red: [4; 32], blamed: 3 },
        What::Searched { green: None, red: [1; 32], blamed: 0 },
        What::Probe,
        What::ProbeEnded { green: true },
        What::ProbeEnded { green: false },
        What::Turn { members: 2 },
        What::Landed,
        What::Recorded { state: RecordedState::Merged },
        What::Recorded { state: RecordedState::Closed },
        What::Ended { ending: Ending::NoChange },
        What::Ended { ending: Ending::Cancelled },
        What::Ended { ending: Ending::Failed },
        What::LandingEnded { outcome: LandingOutcome::Done },
        What::LandingEnded { outcome: LandingOutcome::Cancelled },
        What::LandingEnded { outcome: LandingOutcome::Held },
        What::Held { on: On::Change, reason: Box::new([b'x'; 256]), by: Some(By::Party(42)) },
        What::Released { on: On::Landing, reason: b"go on".as_slice().into(), by: Some(By::Task(43)) },
        What::Held { on: On::Landing, reason: Box::new([]), by: None },
    ])
}
#[test]
#[expect(clippy::too_many_lines, reason = "checks kinds and the complete set of indexed history rows")]
fn history_records_round_trip_every_kind_and_interval() {
    for what in kinds() {
        check(Stored::HistoryEvent(event(what)));
    }
    for why in [
        Unready::Held,
        Unready::HeadMoved,
        Unready::Refused,
        Unready::Dependency,
        Unready::Approval,
        Unready::Conflict,
        Unready::Closed,
    ] {
        check(Stored::HistoryEvent(event(What::Unready { why })));
    }
    for line in [Line::Queue, Line::Landing, Line::ForgeQueue] {
        check(Stored::HistoryEvent(event(What::Joined { line, place: None, priority: None })));
        for cause in [Departure::Unready, Departure::Conflict, Departure::Repair, Departure::Ejected] {
            check(Stored::HistoryEvent(event(What::Departed { line, cause })));
        }
    }
    for outcome in [UpdateOutcome::Updated, UpdateOutcome::Conflict, UpdateOutcome::Failed] {
        check(Stored::HistoryEvent(event(What::Updated { outcome, forge_base: None })));
    }
    for job in [Job::Prepare, Job::Merge] {
        for outcome in
            [JobOutcome::Done, JobOutcome::Conflict, JobOutcome::Timeout, JobOutcome::Cancelled, JobOutcome::Lost]
        {
            check(Stored::HistoryEvent(event(What::JobEnded { job, outcome })));
        }
    }
    for class in [
        JobFailure::Unprepared,
        JobFailure::Run,
        JobFailure::Result,
        JobFailure::Unstarted,
        JobFailure::Undelivered,
        JobFailure::Unknown,
    ] {
        let outcome = JobOutcome::Failed { class };
        check(Stored::HistoryEvent(event(What::JobEnded { job: Job::Merge, outcome })));
        let mut change = fixtures::change_row(temper_engine_domain_forge_change::State::Ended);
        change.job = Some(JobRecord {
            step: JobStep { task: 61, attempt: 2, job: Job::Merge, outcome: Some(outcome), head: None },
            round: 0,
            members: Box::new([]),
            head: None,
            written: false,
        });
        check(fixtures::change_hot(change));
    }
    for ask in [Ask::Resolution, Ask::Repair, Ask::Judgement] {
        check(Stored::HistoryEvent(event(What::Asked { ask, task: 29, gate: None })));
        for outcome in
            [Answer::Pushed, Answer::Passed, Answer::Refused, Answer::Nothing, Answer::Failed, Answer::Cancelled]
        {
            check(Stored::HistoryEvent(event(What::Answered { ask, outcome })));
        }
    }
    for cause in [RoundCause::Turned, RoundCause::Left, RoundCause::Stale, RoundCause::Cancelled, RoundCause::Cut] {
        check(Stored::HistoryEvent(event(What::RoundEnded { cause })));
    }
    for verdict in
        [GateVerdict::Passed, GateVerdict::Failed, GateVerdict::Fault, GateVerdict::Timeout, GateVerdict::Superseded]
    {
        check(Stored::HistoryEvent(event(What::GateEnded { gate: 4, key: [3; 32], verdict })));
    }
    for verdict in [AfterVerdict::Verified, AfterVerdict::Red, AfterVerdict::Cleared, AfterVerdict::Uncleared] {
        check(Stored::HistoryEvent(event(What::After { verdict })));
    }
    check(Stored::HistoryEvent(Event { source_at: None, landing: None, head: None, base: None, ..event(What::Ready) }));
    check(Stored::HistoryProject(Project {
        project: 3,
        next: 41,
        kept: 7,
        whole_since: Some(Wall::from_nanos(23)),
        marks: marks(),
        sweeping: Some(19),
        removing: true,
    }));
    check(Stored::HistoryProject(Project {
        project: 3,
        next: 1,
        kept: 0,
        whole_since: None,
        marks: Box::new([]),
        sweeping: None,
        removing: false,
    }));
    for landing in [None, Some(29)] {
        check(Stored::HistoryChange(ChangeIndex {
            project: 3,
            change: 9,
            number: 7,
            landing,
            at: Some(Wall::from_nanos(31)),
        }));
    }
    check(Stored::HistoryLanding(LandingIndex { project: 3, landing: 29, number: 7, change: 9 }));
    check(Stored::HistoryLast(Last { project: 3, number: 7, change: 9, at: Wall::from_nanos(31) }));
    check(Stored::HistoryWall(WallIndex { project: 3, change: 9, number: 7, at: Wall::from_nanos(31) }));
    check_change_history_rows();
    assert_eq!(v25::CEILINGS.history_project_marks, MARKS);
    assert_eq!(v25::CEILINGS.history_hold_reason, REASON_BYTES);
    assert_eq!(
        crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap().limits().history_formed_members,
        fixtures::LIMITS.landing_members
    );
}

#[test]
fn history_destination_round_trips_classification_and_absence() {
    for landing_branch in [None, Some(false), Some(true)] {
        let destination = Some(Destination { branch: b"work/5".as_slice().into(), landing_branch });
        check(Stored::HistoryEvent(Event { destination, ..event(What::Landed) }));
    }
}

#[test]
fn conflict_left_reasons_round_trip_as_distinct_words() {
    for left in [HooksLeft::Left, HooksLeft::None, HooksLeft::Failed, HooksLeft::Time, HooksLeft::Deadline] {
        check(Stored::HistoryEvent(event(What::Conflict { with: With::Earlier, files: 3, left: Some(left) })));
    }
}

#[test]
fn update_history_round_trips_the_forges_base_or_its_absence() {
    for forge_base in [Some([0xa3; 32]), None] {
        for style in [skein_forge::api::UpdateStyle::Merge, skein_forge::api::UpdateStyle::Rebase] {
            check(Stored::HistoryEvent(event(What::Update { style, forge_base })));
        }
        check(Stored::HistoryEvent(event(What::Updated { outcome: UpdateOutcome::Updated, forge_base })));
    }
}

#[test]
fn older_history_without_the_forges_base_or_conflict_left_reads_with_none() {
    let mut family = None;
    for candidate in crate::OWNER_SET.families {
        if candidate.name == "temper-store" {
            family = Some(candidate);
        }
    }
    let family = family.unwrap();
    let before = family
        .current
        .replace(" forge_base: option fixed 32 = none", "")
        .replace(" forge_base: option fixed 32", "")
        .replace(" left: option HistoryHooksLeft = none", "")
        .replace(", settled: HistorySettled", "");
    let old = skein_codec::schema::parse(before.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(family.current.as_bytes()).unwrap();
    let old_root = old.root(b"HistoryEvent", None).unwrap();
    let new_root = new.root(b"HistoryEvent", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for what in [
        What::Update { style: skein_forge::api::UpdateStyle::Merge, forge_base: None },
        What::Updated { outcome: UpdateOutcome::Failed, forge_base: None },
        What::Conflict { with: With::Branch, files: 0, left: None },
    ] {
        let stored = Stored::HistoryEvent(event(what));
        let bytes = records::encode(&stored);
        // Keep the row version and value tag; only the history event's layout changes.
        let mut value: Box<[u8]> = bytes[3..].into();
        for plan in [&write_old, &read_old] {
            let mut work = skein_codec::layout::Workspace::new();
            assert!(work.fit(plan));
            let mut out = skein_lib::Buffer::with_capacity(131_072);
            plan.convert(&value, &mut out, &mut work).unwrap();
            value = out.as_slice().into();
        }
        let restored = skein_lib::bytes::concat(&[&bytes[..3], &value]);
        assert_eq!(records::decode(&restored, &bounds), Ok(stored));
    }
}

fn check_change_history_rows() {
    let mut change = fixtures::change_row(temper_engine_domain_forge_change::State::Ended);
    for history in [
        None,
        Some(ChangeHistory {
            last: 7,
            ready: None,
            queued: None,
            paused: None,
            held: None,
            landing_held: None,
            delivered: None,
        }),
        Some(ChangeHistory {
            last: 29,
            ready: Some(2),
            queued: Some(3),
            paused: Some(4),
            held: Some(5),
            landing_held: Some(6),
            delivered: Some([9; 32]),
        }),
    ] {
        change.history = history;
        check(fixtures::change_hot(change.clone()));
    }
}

fn marks() -> Box<[Mark]> {
    let mut marks = skein_lib::List::with_capacity(MARKS);
    for hour in 0..MARKS {
        marks
            .push(Mark {
                hour: Wall::from_nanos(u64::from(hour).checked_mul(HOUR_NS).unwrap()),
                first: u64::from(hour).checked_add(1).unwrap(),
            })
            .unwrap();
    }
    marks.into_boxed()
}
