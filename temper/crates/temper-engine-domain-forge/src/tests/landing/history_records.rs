//! Landing history rows are written once, by the transition that earns them.
use super::*;
use crate::history::{self, Departure, Event as HistoryEvent, LandingOutcome, Line, RoundCause, What};
use crate::preparation::{HooksLeft, Prepared};
use skein_forge::api;
use skein_lib::List;

const TASK: u64 = 61;
const MAIN: api::Commit = fixtures::BASE;

pub(super) fn byte(index: u16, base: u8) -> u8 {
    u8::try_from(index).unwrap().checked_add(base).unwrap()
}

fn head(index: u16) -> api::Commit {
    [byte(index, 10); 32]
}

pub(super) fn prefix(index: u16) -> api::Commit {
    [byte(index, 20); 32]
}

pub(super) fn change(index: u16) -> u64 {
    fixtures::CHANGE.checked_add(u64::from(index)).unwrap()
}

/// A domain whose first `count` changes are the landing's members.
fn domain_of(count: u16) -> Domain {
    let mut d = landing_fixture();
    for index in 1..count {
        let mut row = d.changes.get(&fixtures::CHANGE).unwrap().clone();
        row.task = change(index);
        row.change.task = row.task;
        d.changes.insert(row.task, row).unwrap();
    }
    d
}

/// The landing as it forms: members known by head, no round yet.
fn forming(count: u16) -> LandingRow {
    let mut row = landing_row(TASK, policy::Phase::Waiting);
    let mut members = List::uncapped();
    for index in 0..count {
        let mut member = merge_landing_row(false).landing.members[0].clone();
        member.change = change(index);
        member.unit = index;
        member.pull = Some(u64::from(index).checked_add(1).unwrap());
        member.head = Some(head(index));
        member.base = None;
        member.candidate = None;
        member.round = None;
        member.combined = None;
        members.push(member).unwrap();
    }
    row.landing.members = members.into_boxed();
    row
}

/// The same landing prepared into `round` on `base`, its members not yet stacked.
fn prepared(row: &LandingRow, round: u16, base: api::Commit) -> LandingRow {
    let mut row = row.clone();
    row.landing.preparation = round;
    row.landing.phase = policy::Phase::Preparing;
    for member in &mut row.landing.members {
        if member.left.is_none() && member.landed.is_none() {
            member.base = Some(base);
            member.round = Some(round);
        }
    }
    row
}

/// The round's members each carry their prefix, the top proving.
fn proving(row: &LandingRow) -> LandingRow {
    let mut row = row.clone();
    row.landing.phase = policy::Phase::Proving;
    for (index, member) in row.landing.members.iter_mut().enumerate() {
        if member.left.is_none() && member.landed.is_none() && member.base.is_some() {
            member.candidate = Some(prefix(u16::try_from(index).unwrap()));
        }
    }
    row
}

fn written(d: &mut Domain, before: &LandingRow, after: &LandingRow, outcomes: &[Prepared]) -> Box<[HistoryEvent]> {
    let mut out = Queue::uncapped();
    landing_history::transition(d, env().wall, before, after, outcomes, &mut out);
    saved(out)
}

/// The history rows a step saved, each beside the indexes that find it.
pub(super) fn saved(mut out: Queue<Request>) -> Box<[HistoryEvent]> {
    let mut events = List::uncapped();
    let mut by_change = 0_usize;
    let mut by_landing = 0_usize;
    while let Some(request) = out.pop() {
        if let Request::Save { record, .. } = request {
            if let Stored::HistoryEvent(event) = record {
                events.push(event).unwrap();
            } else if let Stored::HistoryChange(_) = record {
                by_change = by_change.checked_add(1).unwrap();
            } else if let Stored::HistoryLanding(_) = record {
                by_landing = by_landing.checked_add(1).unwrap();
            }
        }
    }
    let events = events.into_boxed();
    let mut in_landing = 0_usize;
    for event in &events {
        if event.landing.is_some() {
            in_landing = in_landing.checked_add(1).unwrap();
        }
    }
    assert_eq!(by_change, events.len(), "each row is indexed by its change");
    assert_eq!(by_landing, in_landing, "and by its landing");
    events
}

pub(super) fn of(events: &[HistoryEvent], change: u64) -> Box<[HistoryEvent]> {
    let mut found = List::uncapped();
    for event in events {
        if event.change == change {
            found.push(event.clone()).unwrap();
        }
    }
    found.into_boxed()
}

pub(super) fn whats(events: &[HistoryEvent]) -> Box<[What]> {
    let mut whats = List::uncapped();
    for event in events {
        whats.push(event.what.clone()).unwrap();
    }
    whats.into_boxed()
}

fn first(events: &[HistoryEvent], matches: fn(&What) -> bool) -> HistoryEvent {
    for event in events {
        if matches(&event.what) {
            return event.clone();
        }
    }
    panic!("no such row in {events:?}")
}

fn count(events: &[HistoryEvent], matches: fn(&What) -> bool) -> usize {
    let mut found = 0_usize;
    for event in events {
        if matches(&event.what) {
            found = found.checked_add(1).unwrap();
        }
    }
    found
}

fn is_formed(what: &What) -> bool {
    matches!(what, What::Formed { .. })
}

fn is_round_end(what: &What) -> bool {
    matches!(what, What::RoundEnded { .. })
}

fn is_departure(what: &What) -> bool {
    matches!(what, What::Departed { .. })
}

fn is_landing_end(what: &What) -> bool {
    matches!(what, What::LandingEnded { .. })
}

fn stack(row: &LandingRow) -> Box<[history::Member]> {
    let mut members = List::uncapped();
    for member in &row.landing.members {
        members.push(history::Member { change: member.change, unit: member.unit, head: member.head.unwrap() }).unwrap();
    }
    members.into_boxed()
}

fn joined(place: u16) -> What {
    What::Joined { line: Line::Landing, place: Some(u32::from(place)), priority: None }
}

#[test]
fn a_formed_round_writes_each_members_place_and_the_whole_stack_once() {
    for count in [1_u16, 3] {
        let mut d = domain_of(count);
        let before = forming(count);
        let after = prepared(&before, 1, MAIN);
        let rows = written(&mut d, &before, &after, &[]);
        assert_eq!(rows.len(), usize::from(count) * 2, "a join and a formation per member: {rows:?}");
        for (index, member) in after.landing.members.iter().enumerate() {
            let place = u16::try_from(index).unwrap().checked_add(1).unwrap();
            let got = of(&rows, member.change);
            assert_eq!(
                whats(&got).as_ref(),
                [joined(place), What::Formed { members: stack(&after), place }],
                "change {}",
                member.change
            );
            for event in &got {
                assert_eq!(event.landing, Some(history::InLanding { task: TASK, round: 1, unit: member.unit }));
                assert_eq!((event.head, event.operation, event.attempt), (member.head, TASK, 1));
            }
            assert_eq!(got[0].base, None);
            assert_eq!(got[1].base, Some(MAIN));
        }
        // A later round forms again without joining again, and a member in it carries its new round.
        let again = written(&mut d, &after, &prepared(&after, 2, MAIN), &[]);
        assert_eq!(again.len(), usize::from(count));
        for event in &again {
            assert!(matches!(event.what, What::Formed { .. }), "{event:?}");
            assert_eq!((event.landing.unwrap().round, event.attempt), (2, 2));
        }
        // Nothing changed, nothing written.
        assert!(written(&mut d, &after, &after, &[]).is_empty());
    }
}

#[test]
fn a_member_that_moves_departs_once_and_the_remaining_stack_forms_the_next_round() {
    let mut d = domain_of(3);
    let before = forming(3);
    let first_round = proving(&prepared(&before, 1, MAIN));
    let joins = written(&mut d, &before, &first_round, &[]);
    let join = first(&of(&joins, change(1)), |what| matches!(what, What::Joined { .. }));
    let moved = [31; 32];
    let mut left = first_round.clone();
    left.landing.members[1].left = Some(policy::Leave::HeadMoved { head: moved });
    left.landing.round.ending = Some(policy::RoundEnd::Leave);
    let rows = written(&mut d, &first_round, &left, &[]);
    let cause = Departure::Landing(policy::Leave::HeadMoved { head: moved });
    let moving = of(&rows, change(1));
    assert_eq!(
        whats(&moving).as_ref(),
        [What::Departed { line: Line::Landing, cause }, What::RoundEnded { cause: RoundCause::Left }]
    );
    assert_eq!((moving[0].operation, moving[0].attempt), (join.operation, join.attempt));
    for index in [0, 2] {
        assert_eq!(whats(&of(&rows, change(index))).as_ref(), [What::RoundEnded { cause: RoundCause::Left }]);
    }
    // The next round is formed from the members that remain; the old round ends only once.
    let mut next = prepared(&left, 2, MAIN);
    next.landing.round.ending = None;
    let rows = written(&mut d, &left, &next, &[]);
    for index in 0..3 {
        let got = of(&rows, change(index));
        let expected = usize::from(index != 1);
        assert_eq!(count(&got, is_formed), expected, "change {}", change(index));
        assert_eq!(count(&got, is_round_end), 0);
        assert_eq!(count(&got, is_departure), 0, "the departure is not written again");
    }
}

#[test]
fn a_prepare_conflict_names_what_it_conflicted_with_and_then_departs() {
    for (leave, outcome, with, hooks) in [
        (policy::Leave::Conflict, policy::Outcome::Conflict, history::With::Branch, None),
        (policy::Leave::EarlierConflict, policy::Outcome::EarlierConflict, history::With::Earlier, None),
        (policy::Leave::Conflict, policy::Outcome::Conflict, history::With::Branch, Some(HooksLeft::Deadline)),
    ] {
        let mut d = domain_of(3);
        let before = prepared(&forming(3), 1, MAIN);
        let mut after = before.clone();
        after.landing.members[1].left = Some(leave);
        let prepared = Prepared { member: 1, outcome, files: Box::new([]), settled: None, left: hooks };
        let rows = written(&mut d, &before, &after, &[prepared]);
        let got = of(&rows, change(1));
        assert_eq!(
            whats(&got).as_ref(),
            [
                What::Conflict { with, files: 0, left: hooks },
                What::Departed { line: Line::Landing, cause: Departure::Landing(leave) },
            ],
            "{leave:?}"
        );
        let main = history::Destination { branch: Box::from(b"main".as_slice()), landing_branch: None };
        assert_eq!(got[0].destination, Some(main));
        assert_eq!((got[1].operation, got[1].attempt), (TASK, 1), "membership starts in the first round");
        assert_eq!(rows.len(), 2, "only the conflicting member writes: {rows:?}");
    }
}

#[test]
fn a_landed_round_ends_turned_and_the_landing_done_for_each_member() {
    let mut d = domain_of(3);
    let mut turn = proving(&prepared(&forming(3), 1, MAIN));
    turn.landing.phase = policy::Phase::Turn { at: env().wall };
    let mut landed = turn.clone();
    landed.landing.phase = policy::Phase::Landed;
    for member in &mut landed.landing.members {
        member.landed = member.candidate;
    }
    let rows = written(&mut d, &turn, &landed, &[]);
    for index in 0..3 {
        let got = of(&rows, change(index));
        assert_eq!(
            whats(&got).as_ref(),
            [What::RoundEnded { cause: RoundCause::Turned }, What::LandingEnded { outcome: LandingOutcome::Done }]
        );
        assert_eq!(got[0].base, Some(MAIN));
        assert_eq!((got[0].attempt, got[0].landing.unwrap().round), (1, 1));
    }
}

#[test]
fn a_cancelled_landing_closes_its_open_round_and_its_history_once() {
    let cancelled = What::RoundEnded { cause: RoundCause::Cancelled };
    let ended = What::LandingEnded { outcome: LandingOutcome::Cancelled };
    // The phase before, whether its round already ended, and the rows the one member then writes.
    let cases: [(policy::Phase, Option<policy::RoundEnd>, &[What]); 4] = [
        (policy::Phase::Proving, None, &[cancelled, ended.clone()]),
        (policy::Phase::Proving, Some(policy::RoundEnd::Stale), &[ended]),
        (policy::Phase::Cancelled, None, &[]),
        (policy::Phase::Landed, None, &[]),
    ];
    for (phase, ending, expected) in cases {
        let mut d = domain_of(1);
        let mut before = proving(&prepared(&forming(1), 1, MAIN));
        before.landing.phase = phase.clone();
        before.landing.round.ending = ending;
        let mut after = before.clone();
        after.landing.phase = policy::Phase::Cancelled;
        let rows = written(&mut d, &before, &after, &[]);
        assert_eq!(whats(&of(&rows, change(0))).as_ref(), expected, "{phase:?} {ending:?}");
        for event in &rows {
            assert_eq!(event.landing.unwrap().round, 1);
        }
    }
    // A landing that never formed a round has no history to close.
    let mut d = domain_of(1);
    let before = forming(1);
    let mut after = before.clone();
    after.landing.phase = policy::Phase::Cancelled;
    assert!(written(&mut d, &before, &after, &[]).is_empty());
}

#[test]
fn a_cut_ends_only_its_suffix_and_the_next_round_leaves_out_the_turned_prefix() {
    let mut d = domain_of(3);
    let before = forming(3);
    let first_round = proving(&prepared(&before, 1, MAIN));
    written(&mut d, &before, &first_round, &[]);
    // The search blames the second member: the round is cut and it leaves.
    let mut cut = first_round.clone();
    cut.landing.round.ending = Some(policy::RoundEnd::Cut);
    cut.landing.members[1].left = Some(policy::Leave::Blamed { gate: 0, run: 9, red: prefix(1), green: prefix(0) });
    let rows = written(&mut d, &first_round, &cut, &[]);
    assert_eq!(rows.len(), 1, "only the departure: {rows:?}");
    assert!(matches!(rows[0].what, What::Departed { .. }));
    // The green prefix turns while the cut stands.
    let mut turned = cut.clone();
    turned.landing.phase = policy::Phase::Turn { at: env().wall };
    turned.landing.members[0].landed = Some(prefix(0));
    let rows = written(&mut d, &cut, &turned, &[]);
    assert_eq!(whats(&of(&rows, change(0))).as_ref(), [What::RoundEnded { cause: RoundCause::Turned }]);
    assert!(of(&rows, change(2)).is_empty());
    // The suffix is formed again above the turned prefix and the cut ends it in the old round.
    let mut next = turned.clone();
    next.landing.round.ending = None;
    next.landing.preparation = 2;
    next.landing.phase = policy::Phase::Preparing;
    next.landing.members[2].base = Some(prefix(0));
    next.landing.members[2].candidate = None;
    next.landing.members[2].round = Some(2);
    let rows = written(&mut d, &turned, &next, &[]);
    assert!(of(&rows, change(0)).is_empty(), "the turned prefix writes nothing again: {rows:?}");
    let third = of(&rows, change(2));
    let ended = first(&third, is_round_end);
    assert_eq!(ended.what, What::RoundEnded { cause: RoundCause::Cut });
    assert_eq!((ended.attempt, ended.landing.unwrap().round), (1, 1));
    let formed = first(&third, is_formed);
    let What::Formed { members, place } = &formed.what else { unreachable!() };
    assert_eq!((*place, members.len(), members[0].change), (1, 1, change(2)));
    assert_eq!((formed.attempt, formed.landing.unwrap().round), (2, 2));
    // The landing ends for the suffix alone.
    let mut done = next.clone();
    done.landing.phase = policy::Phase::Landed;
    done.landing.members[2].landed = Some(prefix(2));
    done.landing.members[2].candidate = Some(prefix(2));
    let rows = written(&mut d, &next, &done, &[]);
    assert_eq!(rows.len(), of(&rows, change(2)).len(), "{rows:?}");
    assert_eq!(count(&rows, is_landing_end), 1);
}

fn saved_by(d: &mut Domain, event: Event) -> Box<[HistoryEvent]> {
    let mut out = Queue::uncapped();
    step(d, &env(), event, &mut out);
    saved(out)
}

#[test]
fn a_prepare_job_writes_its_start_and_its_end_once_at_the_prefix() {
    use history::{Job, JobOutcome, JobStep};
    let mut d = domain_of(3);
    let mut row = prepared(&forming(3), 1, MAIN);
    for member in &mut row.landing.members {
        member.asked = Some(1);
    }
    restore_landing(&mut d, row.clone());
    let start = JobStep { task: 701, attempt: 1, job: Job::Prepare, outcome: None, head: None };
    let rows = saved_by(&mut d, Event::JobHistory { task: TASK, job: start });
    for index in 0..3 {
        let got = of(&rows, change(index));
        assert_eq!(whats(&got).as_ref(), [What::Job { job: Job::Prepare, task: 701 }]);
        assert_eq!((got[0].operation, got[0].attempt), (701, 1));
        assert_eq!(got[0].landing, Some(history::InLanding { task: TASK, round: 1, unit: index }));
        assert_eq!((got[0].head, got[0].base), (row.landing.members[usize::from(index)].head, Some(MAIN)));
    }
    // The same attempt heard again writes nothing.
    assert!(saved_by(&mut d, Event::JobHistory { task: TASK, job: start }).is_empty());
    // Its end is held back until the prefixes are read, then written at each prefix once.
    let end = JobStep { outcome: Some(JobOutcome::Done), ..start };
    assert!(saved_by(&mut d, Event::JobHistory { task: TASK, job: end }).is_empty());
    let mut after = d.landing(TASK).unwrap().clone();
    for (index, member) in after.landing.members.iter_mut().enumerate() {
        member.candidate = Some(prefix(u16::try_from(index).unwrap()));
    }
    let mut out = Queue::uncapped();
    job_history::prepared(&mut d, env().wall, &mut after, &[], &mut out);
    let rows = saved(out);
    for index in 0..3 {
        let got = of(&rows, change(index));
        assert_eq!(whats(&got).as_ref(), [What::JobEnded { job: Job::Prepare, outcome: JobOutcome::Done }]);
        assert_eq!((got[0].operation, got[0].attempt), (701, 1));
        assert_eq!(got[0].head, Some(prefix(index)));
    }
    let mut out = Queue::uncapped();
    job_history::prepared(&mut d, env().wall, &mut after, &[], &mut out);
    assert!(saved(out).is_empty(), "an end already written is not written again");
}

#[test]
fn a_landing_settled_as_failed_or_cancelled_ends_its_round_and_history_as_cancelled_once() {
    for ending in [ReleaseEnding::Failed, ReleaseEnding::Cancelled] {
        let mut d = domain_of(1);
        let row = proving(&prepared(&forming(1), 1, MAIN));
        restore_landing(&mut d, row);
        let settle = || Event::SettleEffects { task: TASK, root: TASK, ending };
        let rows = saved_by(&mut d, settle());
        let mut ends = List::uncapped();
        for event in &rows {
            if is_round_end(&event.what) || is_landing_end(&event.what) {
                ends.push((event.landing.unwrap().round, event.what.clone())).unwrap();
            }
        }
        assert_eq!(
            ends.into_boxed().as_ref(),
            [
                (1, What::RoundEnded { cause: RoundCause::Cancelled }),
                (1, What::LandingEnded { outcome: LandingOutcome::Cancelled }),
            ],
            "{ending:?}"
        );
        assert_eq!(d.landing(TASK).unwrap().landing.phase, policy::Phase::Cancelled);
        let again = saved_by(&mut d, settle());
        assert_eq!(count(&again, is_round_end), 0);
        assert_eq!(count(&again, is_landing_end), 0);
    }
}
