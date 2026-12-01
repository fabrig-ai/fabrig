//! Reports for the follow itself, not for the changes it delegates.
use super::*;
use crate::follows::FollowQuestion;
use fixtures::{BASE, CHANGE, HEAD, advance};
use jig_domain_core_vocabulary::waits::{AtBound, Unbounded};
use skein_forge::api::{self, Error};
use skein_lib::List;

const PROJECT: u32 = 2;
const FOLLOW: u32 = 1;
const TASK: u64 = 70;
const PERSON: u64 = 4;
const PERSON_TASK: u64 = 71;
const OTHER_TASK: u64 = 72;
const BRANCH: &[u8] = b"main";
const READING: u32 = 401;
const WATCHING: u32 = 402;
const OWNER: u32 = 403;
const QUIET: Duration = Duration::from_secs(25 * 3600);
const GAP: Duration = Duration::from_secs(5 * 60);
const HOLD: ReportedBound = ReportedBound::Figure(AtBound::Hold);
const STANDING: ReportedBound = ReportedBound::None(Unbounded::Standing);

fn configured(d: Domain) -> (Domain, FollowRow) {
    let (d, _) = follow_check::configured_in(d);
    let mut row = d.follow_row(PROJECT, FOLLOW).expect("configured follow").clone();
    row.task = Some(TASK);
    row.heard = Some(BASE);
    (d, row)
}

fn source_seen(d: &mut Domain, row: &FollowRow) {
    follows::observed(d, row.source, BRANCH, BASE, &mut Queue::uncapped());
}

fn keep(d: &mut Domain, clock: &Env<Limits>, row: FollowRow) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(d, clock, Event::Follow { row }, &mut out);
    collected(out)
}

fn entry(after: api::Commit, state: FollowState) -> FollowEntry {
    FollowEntry {
        before: BASE,
        after,
        pull: None,
        commits: Box::new([]),
        more_commits: 0,
        files: Some(Box::new([])),
        more_files: 0,
        change: Some(CHANGE),
        state,
        word: true,
        remake: false,
        notice_owed: false,
    }
}

#[test]
fn a_quiet_follow_watches_without_a_bound() {
    let (mut d, row) = configured(active_domain());
    let clock = env();
    source_seen(&mut d, &row);
    let out = keep(&mut d, &clock, row);
    assert_eq!(wait_report(&out, TASK), Some([step_wait(WATCHING, clock.wall, STANDING, &[])].as_slice()));
    let later = fire_at(&mut d, &clock, advanced_wall(clock.wall, QUIET));
    assert_eq!(wait_report(&later, TASK), None);
    assert!(!d.inspection_follow_held(TASK));
}

fn source_range() -> (Domain, Env<Limits>, Box<[Request]>) {
    let (mut d, row) = configured(active_domain());
    let clock = env();
    let source = row.source;
    source_seen(&mut d, &row);
    let name = crate::tiers::name(source, BRANCH);
    outputs(&mut d, Event::Restore { record: Stored::BranchHead(BranchHead { name, commit: BASE, owned: false }) });
    keep(&mut d, &clock, row);
    let mut out = Queue::uncapped();
    follows::observed(&mut d, source, BRANCH, HEAD, &mut out);
    follows::resume(&mut d, &clock, &mut out);
    room::finish_step(&mut d, &clock, &mut out);
    (d, clock, collected(out))
}

#[test]
fn a_follow_range_reports_the_step_figure() {
    let (_, clock, out) = source_range();
    assert_eq!(wait_report(&out, TASK), Some([step_wait(READING, clock.wall, HOLD, &[])].as_slice()));
}

#[test]
fn a_follow_stall_names_its_read_and_reasks_on_release() {
    use skein_forge::api::{Op, Read};
    const WORDS: &[u8] = b"no progress at reading its source for 30 minutes: waiting for the moves of org/vsr main from 040404040404; the last answer: target missing";
    let (mut d, clock, out) = source_range();
    let compare = Op::Read(Read::Compare { before: BASE, after: HEAD });
    let call = source_call(&mut d, &clock, &out, &compare);
    fixtures::answer_at(&mut d, &clock, call, Err(Error::Missing));
    let bound = advanced_wall(clock.wall, clock.limits.waits.step);
    let expired = at_wall(&clock, advanced_wall(bound, Duration::from_nanos(1)));
    let fired = fire_at(&mut d, &expired, expired.wall);
    assert!(fired.contains(&Request::FollowStalled { task: TASK, words: Box::from(WORDS) }), "{fired:?}");
    assert_eq!(wait_report(&fired, TASK), Some([].as_slice()));
    assert!(d.inspection_follow_held(TASK));
    assert!(!follows::waiting(&d), "a source stall parks the next read until release");
    d.release_follow_wait(TASK);
    let mut out = Queue::uncapped();
    follows::resume(&mut d, &expired, &mut out);
    room::finish_step(&mut d, &expired, &mut out);
    let released = collected(out);
    assert_eq!(wait_report(&released, TASK), Some([step_wait(READING, expired.wall, HOLD, &[])].as_slice()));
    assert_ne!(source_call(&mut d, &expired, &released, &compare), call, "the released range is read afresh");
}

fn source_call(d: &mut Domain, clock: &Env<Limits>, out: &[Request], expected: &api::Op) -> Token {
    for request in out {
        if let Request::Call { call, op, .. } = request
            && op == expected
        {
            return *call;
        }
    }
    for _ in 0..clock.limits.client.calls {
        let (call, op) = fixtures::next_at(d, clock);
        if &op == expected {
            return call;
        }
    }
    panic!("the follow's {expected:?} should be in flight");
}

#[test]
fn a_follow_owner_wait_goes_overdue_beside_live_changes() {
    let (mut d, mut row) = configured(active_domain());
    let mut clock = env();
    source_seen(&mut d, &row);
    let mut tail = entry(HEAD, FollowState::WaitsFor(CHANGE));
    tail.change = Some(OTHER_TASK);
    row.queue = Box::new([entry(BASE, FollowState::Producing), tail]);
    keep(&mut d, &clock, row.clone());
    advance(&mut d, &mut clock, GAP);
    row.queue.first_mut().expect("head").state = FollowState::Ended(b"failed".as_slice().into());
    let out = keep(&mut d, &clock, row.clone());
    let at = advanced_wall(clock.wall, clock.limits.waits.sign_off);
    let bound = ReportedBound::At { at, then: AtBound::Overdue };
    assert_eq!(
        wait_report(&out, TASK),
        Some([step_wait(OWNER, clock.wall, bound, &[wait_thing(17, PERSON)])].as_slice())
    );
    let later = fire_at(&mut d, &clock, advanced_wall(at, GAP));
    assert_eq!(wait_report(&later, TASK), None);
    row.queue = Box::from(&row.queue[1..]);
    let skipped = keep(&mut d, &at_wall(&clock, advanced_wall(at, GAP)), row);
    assert_eq!(wait_report(&skipped, TASK), Some([].as_slice()));
}

#[test]
fn a_follow_leaves_its_live_delegates_to_jig() {
    struct Delegates {
        queue: Box<[FollowEntry]>,
        questions: Box<[FollowQuestion]>,
    }
    let cases = [
        Delegates { queue: Box::new([entry(HEAD, FollowState::WaitsWord)]), questions: Box::new([]) },
        Delegates {
            queue: Box::new([]),
            questions: Box::new([FollowQuestion {
                change: CHANGE,
                number: 1,
                words: b"which branch?".as_slice().into(),
                person: Some(PERSON_TASK),
                relayed: None,
                answer: None,
            }]),
        },
    ];
    for Delegates { queue, questions } in cases {
        let (mut d, mut row) = configured(active_domain());
        let clock = env();
        source_seen(&mut d, &row);
        keep(&mut d, &clock, row.clone());
        row.queue = queue;
        row.questions = questions;
        let out = keep(&mut d, &clock, row);
        assert_eq!(wait_report(&out, TASK), Some([].as_slice()));
    }
}

fn catching_up(d: &mut Domain, clock: &Env<Limits>) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(d, clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }, &mut out);
    out.clear();
    step(d, clock, Event::CatchUp, &mut out);
    collected(out)
}

#[test]
fn a_restored_follow_reports_its_wait_for_fresh_reads() {
    let (mut d, row) = configured(domain());
    let clock = env();
    let forge = row.source.forge;
    outputs(&mut d, Event::Restore { record: Stored::Follow(row) });
    let out = catching_up(&mut d, &clock);
    assert_eq!(
        wait_report(&out, TASK),
        Some([step_wait(READING, Wall::EPOCH, HOLD, &[wait_thing(16, u64::from(forge))])].as_slice())
    );
}

#[test]
fn a_follow_fresh_read_rides_an_outage_without_a_bound() {
    let (mut d, row) = configured(domain());
    let mut clock = env();
    let forge = row.source.forge;
    outputs(&mut d, Event::Restore { record: Stored::Follow(row) });
    catching_up(&mut d, &clock);
    fixtures::connection_at(&mut d, &clock, fixtures::connected());
    clock.wall = advanced_wall(clock.wall, GAP);
    let out = fixtures::connection_at(&mut d, &clock, Connection::NotConnected);
    assert_eq!(
        wait_report(&out, TASK),
        Some(
            [step_wait(
                READING,
                clock.wall,
                ReportedBound::None(Unbounded::Outage),
                &[wait_thing(8, u64::from(forge))]
            )]
            .as_slice()
        )
    );
    let gap = clock.limits.waits.step;
    clock.wall = advanced_wall(clock.wall, gap);
    let later = fire_at(&mut d, &clock, clock.wall);
    assert_eq!(wait_report(&later, TASK), None);
    assert!(!d.inspection_follow_held(TASK));
    let found = fixtures::connection_at(&mut d, &clock, fixtures::connected());
    let bound = ReportedBound::At {
        at: advanced_wall(advanced_wall(Wall::EPOCH, clock.limits.waits.step), gap),
        then: AtBound::Hold,
    };
    assert_eq!(
        wait_report(&found, TASK),
        Some([step_wait(READING, Wall::EPOCH, bound, &[wait_thing(16, u64::from(forge))])].as_slice())
    );
}

#[test]
fn catch_up_reports_once_even_for_an_empty_follow() {
    let (mut d, row) = configured(domain());
    let clock = env();
    outputs(&mut d, Event::Restore { record: Stored::Follow(row) });
    d.hold_follow_wait(TASK);
    let mut live = List::with_capacity(1);
    live.push(TASK).unwrap();
    d.prepare_wait_catch_up(live);
    let out = catching_up(&mut d, &clock);
    assert_eq!(wait_report(&out, TASK), Some([].as_slice()));
    assert_eq!(wait_report(&ready(&mut d), TASK), None);
}

#[test]
fn a_follow_owner_wait_names_the_standing_roles_task() {
    let (mut d, mut row) = configured(active_domain());
    let clock = env();
    let mut setting = d.follow(PROJECT, FOLLOW).unwrap().clone();
    setting.owner = crate::settings::FollowOwner::Task(OTHER_TASK);
    follow_check::follow_setting(&mut d, 2, FOLLOW, Some(setting));
    source_seen(&mut d, &row);
    row.queue = Box::new([entry(HEAD, FollowState::Ended(b"failed".as_slice().into()))]);
    let out = keep(&mut d, &clock, row);
    let at = advanced_wall(clock.wall, clock.limits.waits.sign_off);
    let bound = ReportedBound::At { at, then: AtBound::Overdue };
    assert_eq!(
        wait_report(&out, TASK),
        Some([step_wait(OWNER, clock.wall, bound, &[wait_thing(2, OTHER_TASK)])].as_slice())
    );
}

#[test]
fn a_code_follow_accepts_start_for_an_ended_entry() {
    let (mut d, mut row) = configured(active_domain());
    let clock = env();
    let mut setting = d.follow(PROJECT, FOLLOW).unwrap().clone();
    setting.start = crate::settings::FollowStart::Code;
    follow_check::follow_setting(&mut d, 2, FOLLOW, Some(setting));
    source_seen(&mut d, &row);
    row.queue = Box::new([entry(HEAD, FollowState::Ended(b"failed".as_slice().into()))]);
    keep(&mut d, &clock, row);
    let act = FollowAct::Start { after: HEAD };
    let request = Token::new(72);
    let out = outputs(
        &mut d,
        Event::FollowAct {
            request,
            token: request,
            retention: None,
            project: PROJECT,
            follow: FOLLOW,
            act: act.clone(),
            authorized: true,
        },
    );
    assert!(out.contains(&Request::FollowAnswer { request, refusal: None }), "{out:?}");
    assert_eq!(d.follow_row(PROJECT, FOLLOW).expect("follow").pending.as_ref(), Some(&act));
}
