//! Landing history survives its changes.
use super::*;

fn saved(out: &Queue<Request>) -> Box<[LandingLog]> {
    let mut rows = List::uncapped();
    for request in out {
        if let Request::Save { record: Stored::LandingLog(row), .. } = request {
            rows.push(row.clone()).expect("saved logs");
        }
    }
    rows.into_boxed()
}

#[test]
fn a_merge_logs_its_change_with_its_title() {
    for pull in [None, Some(PULL)] {
        let mut d = configured_domain(&[]);
        add_change(&mut d, CHANGE, b"main");
        d.changes.get_mut(&CHANGE).unwrap().pull = pull;
        let title = d.change(CHANGE).unwrap().title.clone();
        let out = merged(&mut d, CHANGE, FIRST);
        let expected = LandingLog {
            repository: REPO,
            attempts: Box::new([]),
            recent_main: Some(RecentMain {
                branch: b"main".as_slice().into(),
                changes: Box::new([RecentLanding {
                    work: None,
                    at: env().wall,
                    commit: FIRST,
                    task: CHANGE,
                    title: title.clone(),
                    signed: Box::new([]),
                }]),
            }),
            landings: Box::new([LoggedLanding {
                checks: None,
                tiers: Box::new([]),
                commit: FIRST,
                branch: Box::from(b"main".as_slice()),
                at: env().wall,
                changes: Box::new([LoggedChange {
                    work: None,
                    fixes: Box::new([]),
                    goal: None,
                    milestone: None,
                    person: None,
                    goal_title: None,
                    draft: None,
                    signed: Box::new([]),
                    task: CHANGE,
                    pull,
                    title,
                }]),
            }]),
        };
        assert_eq!(saved(&out).as_ref(), core::slice::from_ref(&expected));
        assert_eq!(d.landing_log(REPO), Some(&expected));
        assert_eq!(d.change(CHANGE).unwrap().change.state, change::State::Landed { merge: FIRST, since: env().wall });
    }
}

#[test]
fn a_logged_landing_keeps_its_checks_revision_across_restart() {
    use crate::tests::{
        ci_start::{CHECKS, EMPTY_CI, revision},
        outputs,
    };
    for (file, expected) in [(Some(EMPTY_CI), Some(CHECKS)), (None, None)] {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::Restore { record: revision(file) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        add_change(&mut d, CHANGE, b"main");
        let log = saved(&merged(&mut d, CHANGE, FIRST))[0].clone();
        assert_eq!(log.landings[0].checks, expected);
        let mut cold = domain();
        outputs(&mut cold, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut cold, Event::Restore { record: Stored::LandingLog(log) });
        outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        assert_eq!(cold.landing_log(REPO).unwrap().landings[0].checks, expected);
    }
}

#[test]
fn body_finding_lines_are_exact_distinct_sorted_and_bounded() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    let body = b"Fixes-finding: 12\nFixes-finding: 7\r\nFixes-finding: 12\n Fixes-finding: 1\nFixes-finding: +2\nFixes-finding: 3 extra\nFixes-finding: 4 \nFixes-finding: 4294967296\nFixes #5\nFixes-finding: \nFixes-finding:  6\nFixes-finding: 0007";
    let claims = d.body_claims(5, REPO, body);
    d.changes.get_mut(&CHANGE).unwrap().claims = claims;
    merged(&mut d, CHANGE, FIRST);
    assert_eq!(d.landing_log(REPO).unwrap().landings[0].changes[0].fixes.as_ref(), [7, 12]);
    // Distinct entries fill the eight slots; repeats do not consume one.
    let mut body = skein_lib::Buffer::with_capacity(512);
    for n in 1..=9 {
        for _ in 0_u8..2 {
            body.put(b"Fixes-finding: ").unwrap();
            body.put(skein_lib::Decimal::of(n).as_bytes()).unwrap();
            body.put(b"\n").unwrap();
        }
    }
    let claims = d.body_claims(5, REPO, body.as_slice());
    d.changes.get_mut(&CHANGE).unwrap().claims = claims;
    merged(&mut d, CHANGE, LAST);
    assert_eq!(d.landing_log(REPO).unwrap().landings[1].changes[0].fixes.as_ref(), [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn a_landing_logs_claimed_findings_from_its_change_row() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.body = b"Fixes-finding: 5".as_slice().into();
    row.claims = Box::new([ChangeClaim { finding: 4, test: None }, ChangeClaim { finding: 7, test: None }]);
    merged(&mut d, CHANGE, FIRST);
    assert_eq!(d.landing_log(REPO).unwrap().landings[0].changes[0].fixes.as_ref(), [4, 7]);
}

#[test]
fn the_log_outlives_the_changes_close() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    let expected = saved(&merged(&mut d, CHANGE, FIRST))[0].clone();
    end_change(&mut d, &env(), CHANGE, &mut Queue::uncapped());
    d.changes.remove(&CHANGE);
    assert_eq!(d.landing_log(REPO), Some(&expected));
}

#[test]
fn a_pull_seen_merged_is_logged() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    // A prior admitted merge may have failed before someone else merged the pull.
    signed(&mut d, CHANGE, SignOff { person: 7, head: HEAD, at: env().wall });
    let pull = skein_forge::api::Pull {
        number: PULL,
        head: Box::from(b"temper/51".as_slice()),
        commit: HEAD,
        base_commit: Some(FIRST),
        merge_base: None,
        base: Box::from(b"main".as_slice()),
        state: skein_forge::api::State::Closed,
        merged: Some(FIRST),
        mergeable: true,
        reviewers: Box::new([]),
        ci: skein_forge::api::Ci::Passed,
        queued: None,
        dequeued: None,
        size: None,
    };
    let mut out = Queue::uncapped();
    let pending = PendingStep {
        progress: List::uncapped(),
        failed: change_ci::Failed::new(Box::new([])),
        stall: None,
        execution: None,
        pull_ci: false,
        task: CHANGE,
        entry: OPEN,
        follow_tree: List::with_capacity(LIMITS.key_entries),
        stage: StepStage::Branch,
        heard: heard(false),
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
        branch: Some(HEAD),
        source_tip: None,
        final_repair: None,
        adopts_drift: false,
        branch_fresh: false,
        drift: None,
        behind: None,
        base_tip: Some(FIRST),
        base_read: Some(FIRST),
        review_base: None,
        close_landing: None,
        land: None,
        land_upstream: None,
        pull: Some(pull),
        ci: change::Status::Passed,
        base_ci: change::Status::Passed,
        contains_base: change::Status::Passed,
        contains_head: change::Status::Unknown,
        contains_catch_up: change::Status::Passed,
        reviews: Box::new([]),
        reviews_complete: true,
        walked: None,
        temper_dir: temper_dir::Check::new(),
        woken: false,
        released_gather: false,
        retry_at: None,
        read: None,
    };
    // A fresh read of a merged pull reaches the same step for external and forge-queue merges.
    decide_step(&mut d, &env(), pending, Budgets::On, &mut out);
    assert_eq!(d.change(CHANGE).unwrap().change.state, change::State::Landed { merge: FIRST, since: env().wall });
    assert_eq!(saved(&out).len(), 1);
    let row = d.landing_log(REPO).unwrap();
    assert_eq!(row.landings[0].commit, FIRST);
    assert_eq!(row.landings[0].changes[0].pull, Some(PULL));
    assert!(row.landings[0].changes[0].signed.is_empty());
}

#[test]
fn the_ring_keeps_the_last_landings_kept() {
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, CHANGE, b"main");
    landing_log::landed(&mut d, env().wall, [99; 32], CHANGE, Box::new([]), &mut Queue::uncapped());
    // Set the tier aside so the next landings are judged as they are logged.
    let settings = core::mem::replace(&mut d.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers, Box::new([]));
    for number in 1..=17 {
        let out = merged(&mut d, CHANGE, [number; 32]);
        assert_eq!(saved(&out).len(), 1);
    }
    let row = d.landing_log(REPO).unwrap();
    assert_eq!(row.landings.len(), 17, "the pending landing stays beside the last 16 judged");
    assert_eq!(row.landings[0].commit, [99; 32]);
    assert_eq!(row.landings[1].commit, [2; 32]);
    assert_eq!(row.landings[16].commit, [17; 32]);
    // The tier must be configured for its verdict to judge the pending landing.
    d.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers = settings;
    green(&mut d, 1, &[[99; 32]]);
    let row = d.landing_log(REPO).unwrap();
    assert_eq!(row.landings.len(), 16);
    assert_eq!(row.landings[0].commit, [2; 32]);
    assert_eq!(row.landings[15].commit, [17; 32]);
}

#[test]
fn a_commit_logged_already_gains_the_change() {
    let mut d = configured_domain(&[]);
    for task in [CHANGE, SECOND, OLDER_REPAIR] {
        add_change(&mut d, task, b"main");
    }
    merged(&mut d, CHANGE, FIRST);
    let mut later = env();
    later.wall = Wall::from_nanos(env().wall.as_nanos() + 1);
    let mut out = Queue::uncapped();
    outcome_facts(
        &mut d,
        &later,
        OPEN,
        SECOND,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(FIRST), found: false },
        &mut out,
    );
    assert_eq!(saved(&out).len(), 1);
    assert!(saved(&merged(&mut d, SECOND, FIRST)).is_empty());
    assert_eq!(saved(&merged(&mut d, OLDER_REPAIR, FIRST)).len(), 1, "main capture does not need verdict member room");
    let row = d.landing_log(REPO).unwrap();
    assert_eq!(row.landings.len(), 1);
    assert_eq!(row.landings[0].at, env().wall);
    assert_eq!(row.landings[0].changes.len(), 2);
    assert_eq!(row.landings[0].changes[0].task, CHANGE);
    assert_eq!(row.landings[0].changes[1].task, SECOND);
}

#[test]
fn a_main_observation_of_a_goal_commit_is_saved_once_beside_its_verdict() {
    use crate::tests::outputs;
    use jig_tasks_kit::work_lineage::{NESTED, NESTED_TITLE, OUTER, OUTER_TITLE};

    let context = jig_tasks_kit::work_lineage::nested();
    let work = Some(WorkLanding {
        piece: ChangeFrom { task: NESTED, title: NESTED_TITLE.into() },
        inside: Some(ChangeFrom { task: OUTER, title: OUTER_TITLE.into() }),
    });

    for member_room in [false, true] {
        let goal = b"goal/7";
        let mut d = configured_domain(&[(TIER, None)]);
        d.landing.limits.landing_members = if member_room { 2 } else { 1 };
        d.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers[0].follows = Follows::Branch(goal.as_slice().into());
        add_change(&mut d, CHANGE, goal);
        let prior = saved(&merged(&mut d, CHANGE, FIRST))[0].clone();
        assert!(prior.recent_main.is_none());
        assert_eq!(prior.landings[0].tiers[0].verdict, LoggedVerdict::Verifying);

        add_change(&mut d, SECOND, b"main");
        let title = b"Land the goal".as_slice();
        let mut change = d.changes.get(&SECOND).unwrap().clone();
        change.title = title.into();
        change.work = WorkLanding::from_context(&context);
        let (cold, hot) = change.split();
        assert_eq!(cold.work, work, "registration keeps both task names in the cold part");
        d.changes.insert(SECOND, ChangeRow::join(cold, hot)).unwrap();
        let sign = SignOff { person: 7, head: HEAD, at: env().wall };
        let later = Wall::from_nanos(env().wall.as_nanos() + 1);
        let mut out = Queue::uncapped();
        landing_log::landed(&mut d, later, FIRST, SECOND, Box::new([sign]), &mut out);
        let mut marked = false;
        for request in &out {
            if let Request::Marked { tasks } = request {
                marked |= tasks.contains(&changes_subject(PROJECT));
            }
        }
        assert!(marked, "capture marks the changes subject even without a new verdict-log member");
        let saved_rows = saved(&out);
        let [row] = saved_rows.as_ref() else { panic!("one saved repository log") };
        assert_eq!(row.landings.len(), 1);
        let landing = &row.landings[0];
        assert_eq!(
            (&landing.branch, landing.at, &landing.tiers),
            (&prior.landings[0].branch, env().wall, &prior.landings[0].tiers)
        );
        assert_eq!(landing.changes.len(), if member_room { 2 } else { 1 });
        assert_eq!(landing.changes[0], prior.landings[0].changes[0]);
        if member_room {
            assert_eq!(landing.changes[1].work, work);
        }
        assert_eq!(
            row.recent_main,
            Some(RecentMain {
                branch: b"main".as_slice().into(),
                changes: Box::new([RecentLanding {
                    work: work.clone(),
                    at: later,
                    commit: FIRST,
                    task: SECOND,
                    title: title.into(),
                    signed: Box::new([sign])
                }]),
            })
        );

        let change = d.changes.get_mut(&SECOND).unwrap();
        change.title = b"Replay".as_slice().into();
        change.work = None;
        let mut replay = Queue::uncapped();
        landing_log::landed(&mut d, Wall::from_nanos(later.as_nanos() + 1), FIRST, SECOND, Box::new([]), &mut replay);
        assert!(saved(&replay).is_empty());
        assert_eq!(d.landing_log(REPO), Some(row));

        let mut cold = domain();
        outputs(&mut cold, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut cold, Event::Restore { record: Stored::LandingLog(row.clone()) });
        let panel = cold.changes_view(PROJECT, later, &LIMITS).unwrap();
        let [shown] = panel.landed_default.as_ref() else { panic!("one main landing") };
        assert_eq!((shown.task, shown.title.as_ref(), shown.at, shown.commit), (SECOND, title, later, FIRST));
        assert!(shown.default_branch);
        assert_eq!(shown.work, work);
        assert_eq!(
            shown.signed.as_ref(),
            &[ChangesSigned { name: None, person: sign.person, head: sign.head, at: sign.at }]
        );
        for row in &panel.landed {
            assert_eq!(row.at, env().wall);
            assert!(!row.default_branch);
            assert_eq!(row.work, if row.task == SECOND { work.clone() } else { None });
        }
    }
}

#[test]
fn a_main_capture_discards_expired_rows_and_caps_the_repository_history() {
    let bound = landing_log::RECENT_LANDINGS;
    for expires in [false, true] {
        let mut d = configured_domain(&[]);
        let span = RECENT_SPAN.as_nanos();
        let mut changes = List::with_capacity(bound);
        for task in 1..=bound {
            let at = Wall::from_nanos(u64::from(task));
            changes
                .push(RecentLanding {
                    work: None,
                    at,
                    commit: FIRST,
                    task: u64::from(task),
                    title: b"Previous".as_slice().into(),
                    signed: Box::new([]),
                })
                .unwrap();
        }
        d.landing_logs
            .insert(
                REPO,
                LandingLog {
                    repository: REPO,
                    landings: Box::new([]),
                    attempts: Box::new([]),
                    recent_main: Some(RecentMain { branch: b"main".as_slice().into(), changes: changes.into_boxed() }),
                },
            )
            .unwrap();
        add_change(&mut d, CHANGE, b"main");
        let wall = Wall::from_nanos(if expires { span + 2 } else { u64::from(bound) + 1 });
        let mut out = Queue::uncapped();
        landing_log::landed(&mut d, wall, LAST, CHANGE, Box::new([]), &mut out);
        let logs = saved(&out);
        let rows = &logs[0].recent_main.as_ref().unwrap().changes;
        let first = if expires { 3 } else { 2 };
        assert_eq!(rows.len(), usize::try_from(bound + 2 - first).unwrap());
        for (row, task) in rows.iter().zip(first..=bound) {
            assert_eq!(row.task, u64::from(task));
        }
        let newest = rows.last().unwrap();
        assert_eq!((newest.at, newest.commit, newest.task), (wall, LAST, CHANGE));
    }
}

#[test]
fn a_long_title_is_fitted_at_a_character() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    d.changes.get_mut(&CHANGE).unwrap().title = "é".repeat(130).into_bytes().into_boxed_slice();
    merged(&mut d, CHANGE, FIRST);
    let title = &d.landing_log(REPO).unwrap().landings[0].changes[0].title;
    assert_eq!(title.get(..252), Some("é".repeat(126).as_bytes()));
    assert_eq!(title.get(252..), Some(b"...".as_slice()));
    assert!(title.len() <= LOGGED_TITLE_BYTES);
}

/// A copy chat hears a landing only where it reaches the adopted landing branch, never a goal's own branch.
#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the requests told are listed and compared whole"
)]
fn a_landing_tells_the_copy_chat_only_where_it_reaches_the_base() {
    for (base, tells) in
        [(b"main".as_slice(), true), (b"temper/8/g9".as_slice(), false), (b"release".as_slice(), false)]
    {
        let mut d = configured_domain(&[]);
        add_change(&mut d, CHANGE, base);
        let out = merged(&mut d, CHANGE, FIRST);
        let told: Vec<_> = out.iter().filter(|request| matches!(request, Request::WorkLanded { .. })).collect();
        let expected = if tells { vec![&Request::WorkLanded { change: CHANGE, merge: FIRST }] } else { vec![] };
        assert_eq!(told, expected, "a landing into {}", String::from_utf8_lossy(base));
        assert_eq!(saved(&out).len(), 1, "the landing is logged either way");
    }
}

#[test]
fn its_repositorys_removal_erases_the_log() {
    for forget in [false, true] {
        let mut d = configured_domain(&[]);
        add_change(&mut d, CHANGE, b"main");
        merged(&mut d, CHANGE, FIRST);
        let mut out = Queue::uncapped();
        if forget {
            step(&mut d, &env(), Event::ForgetAdoption { repository: REPO, restore: None }, &mut out);
        } else {
            assert!(erase_removed_repositories(&mut d, &env(), REPO.forge, &mut out));
            release::first_page(&mut d, &env(), &mut out);
        }
        assert!(contains(&out, &Request::Erase { key: Key::Repository(REPO) }));
        assert!(contains(&out, &Request::Erase { key: Key::LandingLog { repository: REPO } }));
        assert!(d.landing_log(REPO).is_none());
    }
}

#[test]
fn a_merge_during_release_is_still_logged() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    d.releases.insert(CHANGE, release_row(CHANGE, CHANGE, ReleaseEnding::Cancelled, Some(PULL), true, false)).unwrap();
    assert_eq!(saved(&merged(&mut d, CHANGE, FIRST)).len(), 1);
    assert!(d.verifications.is_empty());
}

#[test]
fn a_default_branch_merge_keeps_only_a_newer_milestone_landing() {
    let mut d = configured_domain(&[]);
    let milestone =
        MilestoneRow { project: 5, task: 40, name: b"Store shape".as_slice().into(), last_landing: None, ended: None };
    step(&mut d, &env(), Event::Milestone { row: milestone }, &mut Queue::uncapped());
    add_change(&mut d, CHANGE, b"main");
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.goal = Some(42);
    row.milestone = Some(40);
    let out = merged(&mut d, CHANGE, FIRST);
    let expected = MilestoneLanding { at: env().wall, goal: 42, change: CHANGE };
    assert_eq!(d.milestone(40).unwrap().last_landing, Some(expected.clone()));
    let mut saved = false;
    for request in &out {
        if let Request::Save { record: Stored::Milestone(row), .. } = request {
            saved |= row.last_landing == Some(expected.clone());
        }
    }
    assert!(saved);
    add_change(&mut d, SECOND, b"main");
    let row = d.changes.get_mut(&SECOND).unwrap();
    row.goal = Some(43);
    row.milestone = Some(40);
    let mut older = env();
    older.wall = Wall::EPOCH;
    outcome_facts(
        &mut d,
        &older,
        OPEN,
        SECOND,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged([9; 32]), found: false },
        &mut Queue::uncapped(),
    );
    assert_eq!(d.milestone(40).unwrap().last_landing, Some(expected));
}

/// Only a landing on the repository's landing branch counts, for a goal's change or for the land step on the
/// milestone's own held branch; the close and catch-up changes land into a branch and leave the milestone alone.
#[test]
fn a_milestones_landing_follows_goal_changes_and_its_own_held_branch_into_the_landing_branch() {
    const MILESTONE: u64 = 40;
    const OTHER: u64 = 41;
    let name = Name {
        forge: 1,
        repository: 2,
        what: What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"51"[..])])),
    };
    for (base, goal, holder, expected) in [
        (b"main".as_slice(), Some(42), None, Some(42)),
        (b"main".as_slice(), Some(42), Some(OTHER), Some(42)),
        (b"main".as_slice(), None, Some(MILESTONE), Some(MILESTONE)),
        (b"main".as_slice(), None, Some(OTHER), None),
        (b"main".as_slice(), None, None, None),
        (b"temper/40/g42".as_slice(), Some(42), None, None),
    ] {
        let mut d = configured_domain(&[]);
        let milestone = MilestoneRow {
            project: 5,
            task: MILESTONE,
            name: b"Store shape".as_slice().into(),
            last_landing: None,
            ended: None,
        };
        step(&mut d, &env(), Event::Milestone { row: milestone }, &mut Queue::uncapped());
        add_change(&mut d, CHANGE, base);
        let row = d.changes.get_mut(&CHANGE).unwrap();
        row.goal = goal;
        row.milestone = Some(MILESTONE);
        if let Some(task) = holder {
            let event = Event::Hold { entry: 0, task, resource: name.clone(), from: None };
            step(&mut d, &env(), event, &mut Queue::uncapped());
        }
        merged(&mut d, CHANGE, FIRST);
        let expected = match expected {
            Some(goal) => Some(MilestoneLanding { at: env().wall, goal, change: CHANGE }),
            None => None,
        };
        assert_eq!(d.milestone(MILESTONE).unwrap().last_landing, expected, "{base:?} {goal:?} {holder:?}");
    }
    // A change of no milestone leaves every milestone as it was.
    let mut d = configured_domain(&[]);
    let row = MilestoneRow { project: 5, task: MILESTONE, name: Box::default(), last_landing: None, ended: None };
    step(&mut d, &env(), Event::Milestone { row }, &mut Queue::uncapped());
    add_change(&mut d, CHANGE, b"main");
    d.changes.get_mut(&CHANGE).unwrap().goal = Some(42);
    merged(&mut d, CHANGE, FIRST);
    assert_eq!(d.milestone(MILESTONE).unwrap().last_landing, None);
}

fn signed(d: &mut Domain, task: u64, signed: SignOff) -> Queue<Request> {
    let mut out = Queue::uncapped();
    step(d, &env(), Event::Signed { task, signed: Box::new([signed]) }, &mut out);
    out
}

#[test]
fn a_new_admission_replaces_sign_offs_and_joins_an_existing_commit() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    add_change(&mut d, SECOND, b"main");
    merged(&mut d, CHANGE, FIRST);
    let first = SignOff { person: 7, head: HEAD, at: Wall::from_nanos(10) };
    let second = SignOff { person: 8, head: FIRST, at: Wall::from_nanos(11) };
    signed(&mut d, SECOND, first);
    let out = signed(&mut d, SECOND, second);
    let mut kept = false;
    for request in &out {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
            kept |= row.task == SECOND && row.signed.as_ref() == [second];
        }
    }
    assert!(kept, "replacement saved in the admission decision");
    let out = merged(&mut d, SECOND, FIRST);
    let log = saved(&out);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].landings.len(), 1);
    assert_eq!(log[0].landings[0].changes[1].signed.as_ref(), &[second]);
}

#[test]
fn a_merge_logs_its_goal_and_milestone() {
    for (goal, milestone) in [(Some(42), Some(40)), (None, None)] {
        for already_logged in [false, true] {
            let mut d = configured_domain(&[]);
            if already_logged {
                add_change(&mut d, SECOND, b"main");
                merged(&mut d, SECOND, FIRST);
            }
            add_change(&mut d, CHANGE, b"main");
            let row = d.changes.get_mut(&CHANGE).unwrap();
            row.goal = goal;
            row.milestone = milestone;
            if goal.is_some() {
                row.person = Some(7);
                row.goal_title = Some(Box::from(b"R2 Reds blamed".as_slice()));
                row.draft = Some(Box::from(b"temper/docs/design/draft/after-landing-repairs.md".as_slice()));
            }
            let expected = row.clone();
            let out = merged(&mut d, CHANGE, FIRST);
            let log = d.landing_log(REPO).unwrap();
            assert_eq!(saved(&out).as_ref(), core::slice::from_ref(log));
            assert_eq!(log.landings.len(), 1);
            let member = log.landings[0].changes.last().unwrap();
            assert_eq!((member.goal, member.milestone), (goal, milestone));
            assert_eq!(member.person, expected.person);
            assert_eq!(member.goal_title, expected.goal_title);
            assert_eq!(member.draft, expected.draft);
        }
    }
}

#[test]
fn goal_words_are_counted_in_change_and_log_storage() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    let row = d.change(CHANGE).unwrap().clone();
    let (cold, _) = row.clone().split();
    let mut with_words = row.clone();
    with_words.goal_title = Some(Box::from(b"title".as_slice()));
    with_words.draft = Some(Box::from(b"path".as_slice()));
    let (cold_with_words, _) = with_words.clone().split();
    let payload = 9;
    for (before, after) in [
        (Stored::Change(Box::new(row)), Stored::Change(Box::new(with_words))),
        (Stored::ChangeCold(Box::new(cold)), Stored::ChangeCold(Box::new(cold_with_words))),
    ] {
        assert_eq!(stored_bytes(&after), Some(stored_bytes(&before).unwrap() + payload));
    }
    merged(&mut d, CHANGE, FIRST);
    let log = d.landing_log(REPO).unwrap().clone();
    let mut with_words = log.clone();
    with_words.landings[0].changes[0].goal_title = Some(Box::from(b"title".as_slice()));
    with_words.landings[0].changes[0].draft = Some(Box::from(b"path".as_slice()));
    assert_eq!(
        stored_bytes(&Stored::LandingLog(with_words)),
        Some(stored_bytes(&Stored::LandingLog(log)).unwrap() + payload)
    );
}

#[test]
fn only_tiers_following_the_branch_are_logged_and_an_added_member_keeps_them() {
    for follows in [Follows::Landing, Follows::Branch(b"main".as_slice().into())] {
        let mut d = configured_domain(&[(TIER, None), (b"goals", None)]);
        let tiers = &mut d.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers;
        tiers[0].follows = follows;
        tiers[1].follows = Follows::Goals;
        for (task, branch, commit) in [(CHANGE, b"main".as_slice(), FIRST), (SECOND, b"goal", LAST)] {
            add_change(&mut d, task, branch);
            merged(&mut d, task, commit);
        }
        let entries = Box::new([LoggedTier { tier: TIER.into(), verdict: LoggedVerdict::Verifying }]);
        assert_eq!(d.landing_log(REPO).unwrap().landings[0].tiers.as_ref(), entries.as_ref());
        assert!(d.landing_log(REPO).unwrap().landings[1].tiers.is_empty());
        d.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers[0].follows =
            Follows::Branch(b"other".as_slice().into());
        add_change(&mut d, OLDER_REPAIR, b"main");
        merged(&mut d, OLDER_REPAIR, FIRST);
        let row = d.landing_log(REPO).unwrap();
        assert_eq!(row.landings[0].tiers.as_ref(), entries.as_ref());
        assert_eq!(row.landings[0].changes.len(), 2);
        merged(&mut d, CHANGE, [99; 32]);
        assert!(d.landing_log(REPO).unwrap().landings[2].tiers.is_empty(), "another branch adds no entry");
    }
}

#[test]
fn a_full_landing_replaces_only_judged_entries_of_removed_tiers() {
    for (still_named, verifying) in [(false, false), (true, false), (false, true)] {
        let names: &[(&[u8], Option<&[u8]>)] =
            if still_named { &[(b"a", None), (b"b", None)] } else { &[(b"b", None), (b"c", None)] };
        let mut d = configured_domain(names);
        d.landing.limits.tiers.tiers = 2;
        add_change(&mut d, CHANGE, b"main");
        merged(&mut d, CHANGE, FIRST);
        let entries = Box::new([
            LoggedTier {
                tier: b"a".as_slice().into(),
                verdict: if verifying {
                    LoggedVerdict::Verifying
                } else {
                    LoggedVerdict::Red { run: 3, whole: None, failing: None, tests: Box::new([]), many: None }
                },
            },
            LoggedTier { tier: b"b".as_slice().into(), verdict: LoggedVerdict::Cleared { run: 3, whole: None } },
        ]);
        d.landing_logs.get_mut(&REPO).unwrap().landings[0].tiers = entries.clone();
        let verdict = policy::Verdict {
            number: 7,
            tip: FIRST,
            key: FIRST,
            failing: policy::Failures::Tests(Box::new([])),
            landings: Box::new([policy::Blame::Cleared]),
            flakes: Box::new([]),
        };
        let mut out = Queue::uncapped();
        landing_log::judged(
            &mut d,
            REPO,
            b"c",
            &verdict,
            &[policy::Landing { commit: FIRST, key: FIRST }],
            None,
            None,
            &mut out,
        );
        let log = d.landing_log(REPO).unwrap();
        if still_named || verifying {
            assert_eq!(log.landings[0].tiers.as_ref(), entries.as_ref());
            assert!(saved(&out).is_empty());
        } else {
            assert_eq!(
                log.landings[0].tiers.as_ref(),
                &[
                    entries[1].clone(),
                    LoggedTier {
                        tier: b"c".as_slice().into(),
                        verdict: LoggedVerdict::Cleared { run: 7, whole: None }
                    },
                ]
            );
            assert_eq!(saved(&out).as_ref(), core::slice::from_ref(log));
        }
    }
}

#[test]
fn a_restore_retires_judged_removed_tiers_to_the_entry_bound() {
    let mut d = configured_domain(&[(b"b", None), (b"c", None)]);
    d.landing.limits.tiers.tiers = 2;
    add_change(&mut d, CHANGE, b"main");
    merged(&mut d, CHANGE, FIRST);
    let expected = Box::new([
        LoggedTier { tier: b"b".as_slice().into(), verdict: LoggedVerdict::Verifying },
        LoggedTier { tier: b"c".as_slice().into(), verdict: LoggedVerdict::Cleared { run: 3, whole: None } },
    ]);
    d.landing_logs.get_mut(&REPO).unwrap().landings[0].tiers = Box::new([
        LoggedTier { tier: b"a".as_slice().into(), verdict: LoggedVerdict::Cleared { run: 3, whole: None } },
        expected[0].clone(),
        expected[1].clone(),
    ]);
    let mut out = Queue::uncapped();
    landing_log::restored(&mut d, &mut out);
    let log = d.landing_log(REPO).unwrap();
    assert_eq!(log.landings[0].tiers.as_ref(), expected.as_ref());
    assert_eq!(saved(&out).as_ref(), core::slice::from_ref(log));
}

#[test]
fn a_restore_infers_verifying_from_ranges_and_drops_removed_tiers() {
    for (removed, posted) in [(false, false), (true, false), (false, true)] {
        let mut d = configured_domain(&[(TIER, None)]);
        for (task, commit) in [(CHANGE, FIRST), (SECOND, LAST), (OLDER_REPAIR, REPAIR)] {
            add_change(&mut d, task, b"main");
            merged(&mut d, task, commit);
        }
        let mut log = d.landing_log(REPO).unwrap().clone();
        if !removed {
            for landing in &mut log.landings {
                landing.tiers = Box::new([]);
            }
        }
        if posted {
            green(&mut d, 1, &[FIRST]);
        } else {
            tier_run(&mut d, TIER, 1, &[FIRST]);
        }
        d.tiers.get_mut(&(REPO, TIER.into())).unwrap().pending = Box::new([TierLanding { commit: LAST, key: None }]);
        let tier = d.tiers.get(&(REPO, TIER.into())).unwrap().clone();
        let mut restored = configured_tiers(domain(), &[(TIER, None)]);
        restored.restore_begin(Wall::EPOCH);
        step(&mut restored, &env(), Event::Restore { record: Stored::Tier(tier) }, &mut Queue::uncapped());
        step(&mut restored, &env(), Event::Restore { record: Stored::LandingLog(log) }, &mut Queue::uncapped());
        if removed {
            restored.landing.projects.get_mut(&PROJECT).unwrap().1[0].tiers = Box::new([]);
        }
        let mut out = Queue::uncapped();
        step(&mut restored, &env(), Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }, &mut out);
        let row = restored.landing_log(REPO).unwrap();
        for landing in &row.landings[..2] {
            if removed || (posted && landing.commit == FIRST) {
                assert!(landing.tiers.is_empty(), "a verdict awaiting its posts is already judged");
            } else {
                assert_eq!(
                    landing.tiers.as_ref(),
                    &[LoggedTier { tier: TIER.into(), verdict: LoggedVerdict::Verifying }]
                );
            }
        }
        assert!(row.landings[2].tiers.is_empty(), "a tier no longer holding this commit leaves it judged");
        assert_eq!(saved(&out).as_ref(), core::slice::from_ref(row));
        let out = judge(
            &mut restored,
            TIER,
            1,
            &[FIRST],
            Box::new([policy::Blame::Cleared]),
            policy::Failures::Tests(Box::new([])),
        );
        let row = restored.landing_log(REPO).unwrap();
        assert_eq!(
            row.landings[0].tiers.as_ref(),
            &[LoggedTier { tier: TIER.into(), verdict: LoggedVerdict::Cleared { run: 1, whole: None } }],
            "a removed tier's in-flight run still judges"
        );
        assert_eq!(saved(&out).as_ref(), core::slice::from_ref(row));
    }
}

const GOAL_BRANCH: &[u8] = b"temper/7/g7";
const GOAL_TASK: u64 = 7;

fn held_goal_destination(d: &mut Domain) {
    let name = domain::writes::branch(&env().limits, REPO, GOAL_BRANCH).expect("goal branch name");
    tests::outputs(
        d,
        Event::Restore {
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name,
                task: GOAL_TASK,
                writer: None,
                drift: None,
            }),
        },
    );
}

fn observed_destination(d: &mut Domain, base: &[u8], at: Wall) -> Queue<Request> {
    let mut entry = merging_entry();
    entry.task = CHANGE;
    entry.effect.condition = skein_forge_client::Condition::Merge { base: base.into() };
    tests::outputs(d, Event::Restore { record: Stored::Entry { entry, held: false } });
    let mut out = Queue::uncapped();
    let mut env = env();
    env.wall = at;
    outcome_facts(
        d,
        &env,
        OPEN,
        CHANGE,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(FIRST), found: false },
        &mut out,
    );
    out
}

#[test]
fn a_goal_branch_clock_survives_finishing_log_churn_and_restart() {
    use crate::tests::outputs;
    let mut d = configured_domain(&[]);
    held_goal_destination(&mut d);
    add_change(&mut d, CHANGE, GOAL_BRANCH);
    let at = env().wall;
    let later = Wall::from_nanos(at.as_nanos() + 1);
    observed_destination(&mut d, GOAL_BRANCH, at);
    let expected = Some(GoalBranchLanding { goal: GOAL_TASK, at });
    assert_eq!(d.change(CHANGE).unwrap().goal_branch_landing, expected);
    let finished = advance(&mut d, CHANGE, later, true);
    let row = d.change(CHANGE).unwrap();
    assert_eq!(row.change.state, change::State::Uncleared { merge: FIRST });
    let (cold, _) = row.clone().split();
    let mut hot = None;
    for request in &finished {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
            hot = Some(row.clone());
        }
    }
    let hot = hot.expect("finishing saves the change");

    add_change(&mut d, SECOND, b"main");
    let limit = u8::try_from(d.landing.limits.landings_kept).expect("fixture ring fits u8");
    for number in 0..limit {
        landing_log::landed(&mut d, later, [number + 100; 32], SECOND, Box::new([]), &mut Queue::uncapped());
    }
    let log = d.landing_log(REPO).unwrap();
    for entry in &log.landings {
        assert_ne!(entry.commit, FIRST, "the first landing left the verdict log");
    }
    assert_eq!(d.change(CHANGE).unwrap().goal_branch_landing, expected);

    let mut restarted = domain();
    for record in [
        Stored::Repository(adopted()),
        Stored::ChangeCold(Box::new(cold)),
        Stored::ChangeHot(hot),
        Stored::LandingLog(log.clone()),
    ] {
        outputs(&mut restarted, Event::Restore { record });
    }
    outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(restarted.change(CHANGE).unwrap().goal_branch_landing, expected);
    held_goal_destination(&mut restarted);
    observed_destination(&mut restarted, GOAL_BRANCH, later);
    assert_eq!(restarted.change(CHANGE).unwrap().goal_branch_landing, expected);
}

#[test]
fn a_landing_clock_requires_the_observed_held_goal_destination() {
    let at = env().wall;
    let held = Some(GoalBranchLanding { goal: GOAL_TASK, at });
    for (branch, expected) in [
        (GOAL_BRANCH, held),
        (b"main".as_slice(), None),
        (b"topic".as_slice(), None),
        (b"temper/8/g8".as_slice(), None),
    ] {
        let mut d = configured_domain(&[]);
        held_goal_destination(&mut d);
        add_change(&mut d, CHANGE, GOAL_BRANCH);
        observed_destination(&mut d, branch, at);
        assert_eq!(d.change(CHANGE).unwrap().goal_branch_landing, expected);
    }
}
