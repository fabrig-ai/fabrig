use super::*;
use crate::api::HeadPace;
use crate::domain::Alarm;

// The zero rule is declared first even though its path sorts later.
const FAST: &[u8] = b"src";
const SLOW: &[u8] = b"README";
const E2E: &[u8] = b".ci/e2e";
const WORK: &[u8] = b"work";
const CHANGED: &[u8] = b"updated";
const MADE: &[u8] = b"ai/made";
const MADE_ID: u32 = 3;
// forge-ci-sequences.md, 1: the count and inclusive duration bounds.
const RULE_CAP: u32 = 16;
const CAP: Duration = Duration::from_secs(60);
const PATH_BYTES: usize = 16; // LIMITS.name_bytes

fn rule(path: &[u8], range: (Duration, Duration)) -> HeadPace {
    HeadPace { path: copy_of(path), min: range.0, max: range.1 }
}

fn paced() -> (Config, Setup) {
    let (config, mut setup) = configured();
    setup.checks.head_pace = Box::new([rule(FAST, fixed(0)), rule(SLOW, (at_span(8), at_span(9)))]);
    setup.checks.cues = Box::new([ContextCue { context: copy_of(b"e2e"), cue: Cue::Declared { path: copy_of(E2E) } }]);
    setup.checks.cue = Some(Cue::Message { fail: copy_of(b"never") });
    (config, setup)
}

fn at_span(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn publish(h: &mut Harness, parent: Option<u64>, tree: &[(&[u8], &[u8])]) -> u64 {
    let head = crate::commit_tree(&mut h.domain, &h.env.limits, parent, None, files(tree), b"").unwrap();
    h.push(ENGINE, WORK, head).unwrap();
    head
}

#[test]
fn first_changed_rule_sets_pace_but_not_e2es_verdict() {
    use Check::{Failed, Passed, Pending};
    type Files = &'static [(&'static [u8], &'static [u8])];

    let (config, mut setup) = paced();
    setup.checks.latency_min = at_span(2);
    setup.checks.latency_max = at_span(3);
    let individual = Some((at_span(4), at_span(5)));
    setup.checks.sequence = Some(Box::new([None, individual, individual]));
    // Each row starts at seed 7. Both single-rule changes and removal select the slow range;
    // the unchanged README selects individual job ranges, and two changes select zero.
    let slow = [8_582_930_293, 16_717_188_591, 24_820_748_538];
    let rows: &[(Files, [u64; ORDER.len()])] = &[
        (&[(SLOW, b"hello"), (E2E, b"fail")], [2_582_930_293, 6_717_188_591, 10_820_748_538]),
        (&[(SLOW, CHANGED), (FAST, CHANGED), (E2E, b"fail")], [0, 0, 0]),
        (&[(SLOW, CHANGED), (E2E, b"fail")], slow),
        (&[(E2E, b"fail")], slow),
    ];
    for &(tree, deadlines) in rows {
        let mut h = Harness::with(config.clone(), setup.clone());
        let head = publish(&mut h, Some(FIRST), tree);
        for (deadline, states) in
            deadlines.into_iter().zip([[Passed, Pending, Pending], [Passed, Passed, Pending], [Passed, Passed, Failed]])
        {
            let deadline = Time::from_nanos(deadline);
            assert_eq!(h.domain.next_deadline(), Some(deadline));
            h.env.now = deadline;
            fire(&mut h.domain, &h.env, &mut h.out);
            assert_checks(&h, head, &states);
        }
        assert_eq!(h.domain.next_deadline(), None);
    }
}

fn publish_merge(h: &mut Harness, first: u64, last: u64) -> u64 {
    let tree = files(&[(SLOW, b"hello"), (FAST, CHANGED), (b"notes", CHANGED)]);
    let head = crate::merge_commit(&mut h.domain, &h.env.limits, first, last, tree, b"").unwrap();
    h.push(ENGINE, WORK, head).unwrap();
    head
}

#[test]
fn a_merge_inherits_pace_when_main_carries_the_rule_file() {
    let (config, setup) = paced();
    let mut h = Harness::with(config, setup);
    let work = h.commit(FIRST, &[(b"notes", CHANGED)]);
    let main = h.commit(FIRST, &[(FAST, CHANGED)]);
    let head = publish_merge(&mut h, work, main);
    assert_checks(&h, head, &[Check::Pending; 3]);
    assert_eq!(h.domain.next_deadline(), Some(at(5)));
}

#[test]
fn a_merge_uses_rule_pace_when_work_carries_the_rule_file() {
    let (config, setup) = paced();
    let mut h = Harness::with(config, setup);
    let work = h.commit(FIRST, &[(FAST, CHANGED)]);
    let main = h.commit(FIRST, &[(b"notes", CHANGED)]);
    let head = publish_merge(&mut h, work, main);
    assert_checks(&h, head, &[Check::Pending; 3]);
    assert_eq!(h.domain.next_deadline(), Some(at(0)));
}

#[test]
fn a_root_head_has_no_first_parent_delta() {
    let (config, setup) = paced();
    let mut h = Harness::with(config, setup);
    let head = publish(&mut h, None, &[(FAST, CHANGED)]);
    assert_checks(&h, head, &[Check::Pending; 3]);
    assert_eq!(h.domain.next_deadline(), Some(at(5)));
}

#[test]
fn a_matching_pace_leaves_declared_wait_and_run_phases_intact() {
    use Check::{Failed, Passed, Pending};
    let (config, setup) = paced();
    let mut h = Harness::with(config, setup);
    let head = publish(&mut h, Some(FIRST), &[(FAST, CHANGED), (E2E, b"wait 4s run 2s fail")]);
    h.until(at(0));
    let id = run(&h, head).id;
    assert_checks(&h, head, &[Passed, Passed, Pending]);
    assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), Some(JobWait::Runner), None);
    assert_eq!(h.domain.next_deadline(), Some(at(4)));
    h.until(at(4));
    assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), None, None);
    assert_eq!(h.domain.next_deadline(), Some(at(6)));
    h.until(at(6));
    assert_checks(&h, head, &[Passed, Passed, Failed]);
}

#[test]
fn staged_heads_use_their_own_first_parent_trees() {
    let (mut config, mut setup) = paced();
    // The default branch, two pulls and two live group refs, with room for their names.
    config.limits.branches = 5;
    config.limits.name_bytes = 128;
    setup.checks.head_pace = Box::new([rule(SLOW, fixed(8))]);
    setup.protection = Some(Protection {
        linear: false,
        code_owners: false,
        bypassing_users: Box::new([]),
        queue: true,
        branch: copy_of(MAIN),
        contexts: names(ORDER),
        approvals: 0,
        dismiss_stale: false,
    });
    let mut h = Harness::with(config, setup);
    let (_, _, candidate) = queue::admit(&mut h, b"alice", &[(SLOW, CHANGED)]);
    let (_, _, successor) = queue::admit(&mut h, b"bob", &[(SLOW, CHANGED), (b"notes", b"new")]);
    // Both pull branches change README from main. The successor's staged tree keeps
    // README, but it no longer differs from the preceding candidate's tree.
    for (commit, deadline) in [(candidate, at(8)), (successor, at(5))] {
        let alarm = Alarm::Check { repository: h.domain.id(REPOSITORY), commit, context: 0 };
        assert_eq!(deadline_for(&h, alarm), Some(deadline));
    }
}

fn deadline_for(h: &Harness, alarm: Alarm) -> Option<Time> {
    for (key, deadline) in h.domain.timers.iter() {
        if key == alarm {
            return Some(deadline);
        }
    }
    None
}

#[test]
fn a_partly_elapsed_head_pace_replays_after_image_restore() {
    use Check::{Passed, Pending};
    let (config, setup) = paced();
    let mut h = Harness::with(config.clone(), setup.clone());
    let head = advance(&mut h, SLOW, CHANGED);
    h.env.now = at(1);
    fire(&mut h.domain, &h.env, &mut h.out);
    let image = h.domain.image().unwrap();
    let mut restored = Harness::with(config.clone(), setup);
    restored.domain = Domain::from_image(&config, &image).unwrap();
    for (deadline, states) in [
        (8_016_788_294, [Passed, Pending, Pending]),
        (16_599_718_587, [Passed, Passed, Pending]),
        (24_849_150_109, [Passed, Passed, Passed]),
    ] {
        let continued = Time::from_nanos(deadline);
        let resumed = Time::from_nanos(deadline - at(1).as_nanos());
        assert_eq!(h.domain.next_deadline(), Some(continued));
        assert_eq!(restored.domain.next_deadline(), Some(resumed));
        h.until(continued);
        restored.until(resumed);
        assert_checks(&restored, head, &states);
    }
    assert_eq!(restored.domain.next_deadline(), None);
}

fn distinct(count: u32) -> Box<[HeadPace]> {
    let mut rules = List::with_capacity(count);
    for index in 0..count {
        let letter = b'a'.checked_add(u8::try_from(index).unwrap()).unwrap();
        rules.push(rule(&[letter], (CAP, CAP))).unwrap();
    }
    rules.into_boxed()
}

fn make(h: &mut Harness) -> Result<u64, Error> {
    crate::create_repository(&mut h.domain, &h.env.limits, MADE_ID, MADE, b"made", ENGINE)
}

#[test]
fn head_pace_admission_accepts_sixteen_rules_at_sixty_seconds() {
    let (mut config, setup) = configured();
    let mut rules = distinct(RULE_CAP);
    rules[0].path = copy_of(&[b'x'; PATH_BYTES]);
    config.made_checks = Checks { head_pace: rules.clone(), ..setup.checks.clone() };
    let mut h = Harness::with(config, setup);
    make(&mut h).unwrap();
    let image = h.domain.image().unwrap();
    let restored = Domain::from_image(&h.env.limits, &image).unwrap();
    let made = restored.repositories.get(restored.id(MADE)).unwrap();
    assert_eq!(made.checks.head_pace, rules);
}

#[test]
fn head_pace_admission_refuses_duplicate_paths_and_invalid_bounds() {
    let (config, setup) = configured();
    let over = Duration::from_nanos(CAP.as_nanos() + 1);
    let duplicate: Box<[HeadPace]> = Box::new([rule(SLOW, fixed(0)), rule(SLOW, fixed(1))]);
    for (rules, error, refusal) in [
        (duplicate, Error::Refused, Refusal::Malformed("head pace rules")),
        (distinct(RULE_CAP + 1), Error::TooLarge, Refusal::Limits("head pace rules")),
        (Box::new([rule(&[b'x'; PATH_BYTES + 1], fixed(0))]), Error::TooLarge, Refusal::Limits("head pace path")),
        (Box::new([rule(SLOW, (CAP, Duration::ZERO))]), Error::Refused, Refusal::Malformed("head pace rules")),
        (Box::new([rule(SLOW, (CAP, over))]), Error::Refused, Refusal::Malformed("head pace rules")),
    ] {
        let mut h = Harness::with(config.clone(), setup.clone());
        let checks = Checks { head_pace: rules, ..setup.checks.clone() };
        h.env.limits.made_checks = checks.clone();
        assert_eq!(make(&mut h), Err(error));
        assert_eq!(h.domain.repositories.len(), 1);
        let valid_image = h.domain.image().unwrap();
        assert_eq!(
            Domain::from_image(&h.env.limits, &valid_image).unwrap_err(),
            Refusal::Malformed("check sequence defaults")
        );
        let id = h.domain.id(REPOSITORY);
        h.domain.repositories.get_mut(id).unwrap().checks = checks;
        let image = h.domain.image().unwrap();
        assert_eq!(Domain::from_image(&config, &image).unwrap_err(), refusal);
    }
}
