//! The owner chain and bounded retained findings.
use super::*;
use crate::findings::findings_filter;
use crate::settings::AreaOwner;
mod brief;
mod escalating;
mod person;
mod proof;
mod repairing;
mod returning;
use skein_lib::List;

#[test]
fn the_owner_chain_uses_standing_then_triager_then_project_owners() {
    let areas = [
        AreaInForce {
            name: b"tests".as_slice().into(),
            words: b"C tests".as_slice().into(),
            owner: Some(AreaOwner::Task(40)),
        },
        AreaInForce { name: b"core".as_slice().into(), words: b"Core".as_slice().into(), owner: None },
    ];
    let standing = [
        (&AreaOwner::Task(40), Holder::Task(40)),
        (&AreaOwner::Charter(14), Holder::Task(47)),
        (&AreaOwner::Party(7), Holder::Party(7)),
    ];
    assert_eq!(owner(Some(b"tests"), &areas, Some(&AreaOwner::Charter(14)), &standing), Holder::Task(40));
    assert_eq!(owner(Some(b"tests"), &areas, Some(&AreaOwner::Charter(14)), &standing[1..]), Holder::Task(47));
    assert_eq!(owner(None, &areas, None, &standing), Holder::Role(0));
    assert_eq!(owner(Some(b"core"), &areas, Some(&AreaOwner::Charter(14)), &standing), Holder::Task(47));
    assert_eq!(owner(Some(b"core"), &areas, None, &standing), Holder::Role(0));
    assert_eq!(owner(Some(b"removed"), &areas, Some(&AreaOwner::Party(7)), &standing), Holder::Party(7));
    assert_eq!(owner(Some(b"tests"), &areas, Some(&AreaOwner::Party(8)), &[]), Holder::Role(0));
    assert_eq!(owner(None, &areas, Some(&AreaOwner::Role(9)), &[]), Holder::Role(9));

    // The file can omit an existing finding's area, then admit it again.
    let triager = AreaOwner::Role(1);
    for (effective, holder) in [(&areas[1..], Holder::Role(1)), (&areas[..], Holder::Task(40))] {
        assert_eq!(owner(Some(b"tests"), effective, Some(&triager), &standing), holder);
    }
}
const PIECE: u64 = 501;
const ENCLOSING: u64 = 500;
const LOGGED_MEMBERS: [BlamedMember; 4] = [
    BlamedMember { change: 51, piece: Some(PIECE) },
    BlamedMember { change: 52, piece: Some(PIECE) },
    BlamedMember { change: 53, piece: Some(PIECE) },
    BlamedMember { change: 54, piece: Some(PIECE) },
];
const EXPIRED_LANDING: skein_forge::api::Commit = [0xab; 32];
const LOGGED_GOALS: [BlamedGoal; 2] = [
    BlamedGoal { goal: 91, milestone: Some(81), person: Some(7) },
    BlamedGoal { goal: 92, milestone: None, person: None },
];

fn move_fixture() -> (Domain, Finding) {
    let mut d = tiers::restoring(Some(b"release"));
    let mut row = blamed_red(1, FindingState::New);
    row.project = 5;
    row.signature = Some(FindingSignature { source: b"browser".as_slice().into(), ..signature() });
    let member = LoggedChange {
        work: Some(WorkLanding {
            piece: ChangeFrom { task: PIECE, title: b"Custom work".as_slice().into() },
            inside: Some(ChangeFrom { task: ENCLOSING, title: b"Containing work".as_slice().into() }),
        }),
        task: 51,
        pull: Some(101),
        title: b"member".as_slice().into(),
        signed: Box::new([]),
        goal: Some(91),
        milestone: Some(81),
        person: Some(7),
        goal_title: None,
        draft: None,
        fixes: Box::new([]),
    };
    d.landing_logs
        .insert(
            REPO,
            LandingLog {
                attempts: Box::new([]),
                recent_main: None,
                repository: REPO,
                landings: Box::new([
                    LoggedLanding {
                        checks: None,
                        commit: EXPIRED_LANDING,
                        branch: b"release".as_slice().into(),
                        at: Wall::EPOCH,
                        tiers: Box::new([]),
                        changes: Box::new([
                            member.clone(),
                            LoggedChange { task: 52, milestone: Some(99), ..member.clone() },
                            LoggedChange { task: 53, goal: None, ..member.clone() },
                            LoggedChange { task: 54, goal: Some(92), milestone: None, person: None, ..member.clone() },
                        ]),
                    },
                    LoggedLanding {
                        checks: None,
                        commit: [0xcd; 32],
                        branch: b"release".as_slice().into(),
                        at: Wall::EPOCH,
                        tiers: Box::new([]),
                        changes: Box::new([]),
                    },
                    LoggedLanding {
                        checks: None,
                        commit: [0xef; 32],
                        branch: b"main".as_slice().into(),
                        at: Wall::EPOCH,
                        tiers: Box::new([]),
                        changes: Box::new([member]),
                    },
                ]),
            },
        )
        .unwrap();
    (d, row)
}
fn move_call(landing: Option<skein_forge::api::Commit>) -> TriageFinding {
    TriageFinding {
        project: 5,
        number: 1,
        act: Triage::Blame(BlameAct { landing, why: b"better evidence".as_slice().into() }),
    }
}
fn blame_after_retention(blame: FindingBlame) -> (Domain, Finding) {
    // The fixture has three judged landings; retain its two newest.
    const KEPT: u32 = 2;
    let (mut d, mut row) = move_fixture();
    row.blame = Some(blame);
    d.commit_finding(&LIMITS, FindingWrite { row: row.clone(), erase: None }, &mut Queue::uncapped());
    d.landing.limits.landings_kept = KEPT;
    landing_log::restored(&mut d, &mut Queue::uncapped());
    (d, row)
}

#[test]
fn blame_keeps_confirmed_goals_after_the_landing_expires() {
    let landings = Box::new([BlamedLanding {
        members: Box::new([]),
        commit: EXPIRED_LANDING,
        goals: Box::new([BlamedGoal { goal: 91, milestone: Some(81), person: Some(7) }]),
    }]);
    let previous_move = BlameMove { by: Filer::Task(40), why: b"previous evidence".as_slice().into() };
    let by = Filer::Party(7);
    for (strength, moved) in [(BlameStrength::Owned, None), (BlameStrength::Moved, Some(previous_move))] {
        let (d, mut expected) = blame_after_retention(FindingBlame { strength, landings: landings.clone(), moved });
        let write = d.prepare_triage_finding(by, move_call(Some(EXPIRED_LANDING))).unwrap();
        expected.blame = Some(FindingBlame {
            strength: BlameStrength::Moved,
            landings: landings.clone(),
            moved: Some(BlameMove { by, why: b"better evidence".as_slice().into() }),
        });
        assert_eq!(write.row, expected);
    }
}

#[test]
fn blame_still_requires_log_evidence_for_suspected_or_changed_landings() {
    const OTHER_EXPIRED: skein_forge::api::Commit = [0xff; 32];
    const WRONG_BRANCH: skein_forge::api::Commit = [0xef; 32];
    for (strength, previous, target, short) in [
        (BlameStrength::Suspected, EXPIRED_LANDING, EXPIRED_LANDING, "abababababab"),
        (BlameStrength::Owned, OTHER_EXPIRED, EXPIRED_LANDING, "abababababab"),
        (BlameStrength::Owned, WRONG_BRANCH, WRONG_BRANCH, "efefefefefef"),
    ] {
        let landings = Box::new([BlamedLanding { members: Box::new([]), commit: previous, goals: Box::new([]) }]);
        let (d, row) = blame_after_retention(FindingBlame { strength, landings, moved: None });
        let refusal = d.prepare_triage_finding(Filer::Party(7), move_call(Some(target))).unwrap_err();
        assert_eq!(
            refusal.words(row.project, row.number, b"").as_ref(),
            format!("landing {short} is not one the landing log holds on release").as_bytes()
        );
        assert_eq!(d.finding(row.project, row.number), Some(&row));
    }
}

#[test]
fn blame_replaces_only_the_blame_in_every_state_with_logged_goals_in_member_order() {
    for state in [FindingState::New, FindingState::Routed, FindingState::Backlog, FindingState::Dropped] {
        let (mut d, mut expected) = move_fixture();
        expected.state = state;
        expected.goal = Some(99);
        let mut out = Queue::uncapped();
        d.commit_finding(&LIMITS, FindingWrite { row: expected.clone(), erase: None }, &mut out);
        for (by, commit, goals) in [
            (Filer::Task(40), Some(EXPIRED_LANDING), LOGGED_GOALS.as_slice().into()),
            (Filer::Party(7), Some([0xcd; 32]), Box::default()),
            (Filer::Task(41), None, Box::default()),
        ] {
            let write = d.prepare_triage_finding(by, move_call(commit)).unwrap();
            expected.blame = Some(FindingBlame {
                strength: BlameStrength::Moved,
                moved: Some(BlameMove { by, why: b"better evidence".as_slice().into() }),
                landings: match commit {
                    Some(commit) => Box::new([BlamedLanding {
                        members: if commit == EXPIRED_LANDING { Box::new(LOGGED_MEMBERS) } else { Box::new([]) },
                        commit,
                        goals,
                    }]),
                    None => Box::default(),
                },
            });
            assert_eq!(write.row, expected, "{state:?}: every other fact is unchanged");
            assert_eq!(write.row.blamed_on(FindingsFilter::Piece(PIECE)), commit == Some(EXPIRED_LANDING));
            assert_eq!(write.row.blamed_on(FindingsFilter::Piece(53)), commit == Some(EXPIRED_LANDING));
            assert!(!write.row.blamed_on(FindingsFilter::Piece(ENCLOSING)));
            assert!(!write.row.blamed_on(FindingsFilter::Piece(99)), "the repair route confers no blame");
            let mut out = Queue::uncapped();
            d.commit_finding(&LIMITS, write, &mut out);
            assert_eq!(d.finding(5, 1), Some(&expected));
            let mut saved = false;
            for request in &out {
                saved |= matches!(request, Request::Save { record: Stored::Finding(row), .. } if row == &expected);
            }
            assert!(saved);
        }
    }
}
#[test]
fn blame_refuses_non_landed_or_cleared_findings_and_commits_not_logged_on_the_tier_branch() {
    for (kind, blame, cleared, expected) in [
        (FindingKind::Qa, true, false, "finding 5/1 has no blame: it is no red filed under landed"),
        (FindingKind::Red, false, false, "finding 5/1 has no blame: it is no red filed under landed"),
        (FindingKind::Red, true, true, "finding 5/1 is cleared"),
    ] {
        let (mut d, mut row) = move_fixture();
        row.kind = kind;
        if !blame {
            row.blame = None;
        }
        if cleared {
            row.cleared = Some(FindingCleared { run: 8, at: Wall::EPOCH });
        }
        d.commit_finding(&LIMITS, FindingWrite { row: row.clone(), erase: None }, &mut Queue::uncapped());
        for commit in [None, Some([0xab; 32])] {
            let refusal = d.prepare_triage_finding(Filer::Party(7), move_call(commit)).unwrap_err();
            assert_eq!(refusal.words(5, 1, b"").as_ref(), expected.as_bytes());
            assert_eq!(d.finding(5, 1), Some(&row));
        }
    }
    let (mut d, row) = move_fixture();
    d.commit_finding(&LIMITS, FindingWrite { row: row.clone(), erase: None }, &mut Queue::uncapped());
    for (commit, short) in [([0xef; 32], "efefefefefef"), ([0xff; 32], "ffffffffffff")] {
        let refusal = d.prepare_triage_finding(Filer::Party(7), move_call(Some(commit))).unwrap_err();
        assert_eq!(
            refusal.words(5, 1, b"").as_ref(),
            format!("landing {short} is not one the landing log holds on release").as_bytes()
        );
        assert_eq!(d.finding(5, 1), Some(&row));
    }
    assert!(d.landing_logs.remove(&REPO).is_some());
    assert_eq!(
        d.prepare_triage_finding(Filer::Party(7), move_call(Some([0xab; 32]))).unwrap_err().words(5, 1, b"").as_ref(),
        b"landing abababababab is not one the landing log holds on release"
    );
}
#[test]
fn blame_uses_todays_followed_branch_and_none_needs_no_tier() {
    for (follows, expected) in [
        (None, b"finding 5/1's tier browser has no followed branch".as_slice()),
        (Some(Follows::Goals), b"finding 5/1's tier browser has no followed branch"),
        (
            Some(Follows::Branch(b"later".as_slice().into())),
            b"landing abababababab is not one the landing log holds on later",
        ),
    ] {
        let (mut d, row) = move_fixture();
        let repositories = &mut d.landing.projects.get_mut(&5).unwrap().1;
        let tiers = &mut repositories[0].tiers;
        match follows {
            Some(follows) => tiers[0].follows = follows,
            None => *tiers = Box::new([]),
        }
        d.commit_finding(&LIMITS, FindingWrite { row: row.clone(), erase: None }, &mut Queue::uncapped());
        let why = d.prepare_triage_finding(Filer::Party(7), move_call(Some([0xab; 32]))).unwrap_err();
        assert_eq!(why.words(5, 1, b"").as_ref(), expected);
        let write = d.prepare_triage_finding(Filer::Party(7), move_call(None)).unwrap();
        assert!(write.row.blame.unwrap().landings.is_empty());
    }
}
#[test]
fn findings_filter_keys_are_bounded_invertible_and_apart_from_other_subjects() {
    let goal = FindingsFilter::Goal(820);
    let milestone = FindingsFilter::Milestone(812);
    let piece = FindingsFilter::Piece(820);
    assert_eq!(findings_subject(3, goal), Some((1_u64 << 62_u32) | (1 << 41_u32) | 0x0334));
    assert_eq!(findings_subject(3, milestone), Some((1_u64 << 62_u32) | (1 << 42_u32) | 0x032c));
    assert_eq!(findings_subject(3, piece), Some((1_u64 << 62_u32) | (1 << 43_u32) | 0x0334));
    for project in [1, u32::MAX] {
        let mut keys = List::uncapped();
        for filter in [
            goal,
            milestone,
            piece,
            FindingsFilter::Piece(0),
            FindingsFilter::Piece((1_u64 << 41_u32) - 1),
            FindingsFilter::Goal(0),
            FindingsFilter::Milestone(0),
            FindingsFilter::Goal((1_u64 << 41_u32) - 1),
            FindingsFilter::Milestone((1_u64 << 41_u32) - 1),
        ] {
            let key = findings_subject(project, filter).unwrap();
            assert_eq!(findings_filter(key, project), Some(filter));
            assert_eq!(findings_filter(key, 2), Some(filter), "task numbers are deployment-wide");
            assert!(!keys.as_slice().contains(&key));
            keys.push(key).unwrap();
        }
        for (state, code) in [
            (None, 0_u64),
            (Some(FindingState::New), 1),
            (Some(FindingState::Routed), 2),
            (Some(FindingState::Backlog), 3),
            (Some(FindingState::Dropped), 4),
            (Some(FindingState::Claimed), 5),
        ] {
            for mine in [false, true] {
                let filter = FindingsFilter::Triage { state, mine };
                let key = findings_subject(project, filter).unwrap();
                assert_eq!(
                    key,
                    (1_u64 << 59_u32) | (code << 33_u32) | (u64::from(mine) << 32_u32) | u64::from(project)
                );
                assert_eq!(findings_filter(key, project), Some(filter));
                assert_eq!(findings_filter(key, 2), None);
                assert!(!keys.as_slice().contains(&key));
                keys.push(key).unwrap();
            }
        }
        for other in [
            0,
            820,
            812,
            (1_u64 << 63_u32) | 0x0334,
            DIAL_SUBJECT,
            CHATS_SUBJECT,
            DEVICES_SUBJECT,
            DISMISSED_SUBJECT,
            APPROVALS_SUBJECT,
            decided_subject(project),
            status_subject(project),
            changes_subject(project),
            landings_subject(project, false),
            landings_subject(project, true),
            follows_subject(project),
            temper_engine_domain_trials::TRIALS_SUBJECT,
            temper_engine_domain_ways::subject(project),
        ] {
            assert!(!keys.as_slice().contains(&other), "collision with {other:x}");
            assert_eq!(findings_filter(other, project), None);
        }
    }
    for number in [1_u64 << 41_u32, (1_u64 << 41_u32) + 1, u64::MAX] {
        assert_eq!(findings_subject(3, FindingsFilter::Goal(number)), None);
        assert_eq!(findings_subject(3, FindingsFilter::Milestone(number)), None);
        assert_eq!(findings_subject(3, FindingsFilter::Piece(number)), None);
    }
    assert_eq!(findings_filter(u64::MAX, 3), None);
    assert_eq!(findings_filter((1_u64 << 62_u32) | (1 << 41_u32) | (1 << 42_u32), 3), None);
}

#[test]
fn finding_rows_keep_routing_drops_and_clearing_with_or_without_a_signature() {
    let mut row = blamed_red(1, FindingState::Dropped);
    row.goal = Some(820);
    row.reason = Some(b"duplicate".as_slice().into());
    row.cleared = Some(FindingCleared { run: 17, at: Wall::from_nanos(19) });
    for source in [None, Some(b"slow".as_slice())] {
        row.signature = match source {
            Some(source) => Some(FindingSignature {
                repository: REPO,
                source: source.into(),
                ids: Box::new([b"a::one".as_slice().into()]),
                first: Box::new([]),
                many: false,
            }),
            None => None,
        };
        let got = row.row(Holder::Party(4));
        assert_eq!(got.goal, Some(820));
        assert_eq!(got.reason.as_deref(), Some(b"duplicate".as_slice()));
        assert_eq!(
            got.cleared,
            Some(FindingClearing { tier: source.unwrap_or_default().into(), run: 17, at: Wall::from_nanos(19) })
        );
    }
    row.cleared = None;
    assert_eq!(row.row(Holder::Role(0)).cleared, None);
}

fn call() -> FileFinding {
    FileFinding {
        project: 1,
        kind: FindingKind::Qa,
        severity: Severity::High,
        area: None,
        title: b"test fails".as_slice().into(),
        body: b"reproduce".as_slice().into(),
        proof: None,
        proof_why: None,
    }
}
#[test]
fn a_full_project_erases_only_its_oldest_ended_finding_and_restore_keeps_the_bound() {
    let mut d = domain();
    let limits = Limits { findings_per_project: 3, ..LIMITS };
    let mut out = Queue::uncapped();
    for number in 1..=3 {
        let write = d.prepare_file_finding(&limits, Wall::from_nanos(number), Filer::Party(7), call()).unwrap();
        d.commit_finding(&limits, write, &mut out);
    }
    assert_eq!(
        d.prepare_file_finding(&limits, Wall::EPOCH, Filer::Task(40), call()).unwrap_err(),
        FindingRefusal::Full(3)
    );
    let ended = d
        .prepare_triage_finding(
            Filer::Party(7),
            TriageFinding { project: 1, number: 2, act: Triage::Drop(b"duplicate".as_slice().into()) },
        )
        .unwrap();
    d.commit_finding(&limits, ended, &mut out);
    let write = d.prepare_file_finding(&limits, Wall::EPOCH, Filer::Task(40), call()).unwrap();
    assert_eq!(write.erase, Some(2));
    assert_eq!(write.row.number, 4);
    d.commit_finding(&limits, write, &mut out);
    assert!(d.finding(1, 1).is_some());
    assert!(d.finding(1, 2).is_none());
    let mut restored = domain_with_limits(&limits);
    restored.restore_begin(Wall::EPOCH);
    let mut saves = List::with_capacity(3);
    for (_, row) in d.findings(1) {
        saves.push(row.clone()).unwrap();
    }
    for row in &saves {
        step(
            &mut restored,
            &env().with(limits),
            Event::Restore { record: Stored::Finding(row.clone()) },
            &mut Queue::uncapped(),
        );
    }
    assert_eq!(restored.finding(1, 4), d.finding(1, 4));
    let extra = Finding { number: 5, ..saves.as_slice().first().unwrap().clone() };
    step(&mut restored, &env().with(limits), Event::Restore { record: Stored::Finding(extra) }, &mut Queue::uncapped());
    assert!(restored.finding(1, 5).is_none());
    assert!(restored.fit_restored(&limits).is_err());
    let mut marked = false;
    for request in &out {
        if let Request::Marked { tasks } = request {
            marked |= tasks.contains(
                &findings_subject(1, FindingsFilter::Triage { state: Some(FindingState::New), mine: true }).unwrap(),
            );
        }
    }
    assert!(marked);
    let mut erased = Queue::uncapped();
    crate::findings::erase_project(&mut d, 1, &mut erased);
    assert_eq!(d.findings(1).count(), 0);
}

fn blamed_red(number: u32, state: FindingState) -> Finding {
    let d = domain();
    let mut row =
        d.prepare_file_finding(&LIMITS, Wall::from_nanos(u64::from(number)), Filer::Party(7), call()).unwrap().row;
    row.number = number;
    row.kind = FindingKind::Red;
    row.state = state;
    row.blame = Some(FindingBlame { moved: None, strength: BlameStrength::Unblamed, landings: Box::new([]) });
    row
}
#[test]
fn reds_owed_counts_each_projects_uncleared_finding_once_in_every_state() {
    let mut d = domain();
    for (number, project, milestone, state, kind, cleared, strength, landings) in [
        (1, 2, 812, FindingState::New, FindingKind::Red, false, BlameStrength::Owned, 1),
        (2, 2, 812, FindingState::New, FindingKind::Red, false, BlameStrength::Suspected, 2),
        (3, 2, 812, FindingState::Dropped, FindingKind::Red, false, BlameStrength::Owned, 1),
        (4, 2, 812, FindingState::New, FindingKind::Red, true, BlameStrength::Owned, 1),
        (5, 2, 812, FindingState::New, FindingKind::Flake, false, BlameStrength::Owned, 1),
        (6, 2, 813, FindingState::New, FindingKind::Red, false, BlameStrength::Owned, 1),
        (7, 3, 812, FindingState::New, FindingKind::Red, false, BlameStrength::Owned, 1),
    ] {
        let mut row = blamed_red(number, state);
        row.project = project;
        row.kind = kind;
        row.cleared = cleared.then_some(FindingCleared { run: 17, at: Wall::from_nanos(19) });
        let mut blamed = List::with_capacity(2);
        for landing in 0..landings {
            blamed
                .push(BlamedLanding {
                    members: Box::new([]),
                    commit: [landing; 32],
                    goals: Box::new([BlamedGoal { goal: 820, milestone: Some(milestone), person: Some(4) }]),
                })
                .expect("at most two blamed landings");
        }
        row.blame = Some(FindingBlame { strength, landings: blamed.into_boxed(), moved: None });
        d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    }
    assert_eq!(d.reds_owed(2, 812), 3);
    assert_eq!(d.reds_owed(2, 813), 1);
    assert_eq!(d.reds_owed(2, 999), 0);
}
fn blame(goal: u64, milestone: u64) -> FindingBlame {
    FindingBlame {
        moved: None,
        strength: BlameStrength::Owned,
        landings: Box::new([BlamedLanding {
            members: Box::new([]),
            commit: [1; 32],
            goals: Box::new([BlamedGoal { goal, milestone: Some(milestone), person: None }]),
        }]),
    }
}

#[test]
fn a_finding_write_marks_the_previous_written_and_evicted_blames() {
    let mut d = domain();
    for (number, goal, milestone) in [(1, 820, 812), (2, 821, 813)] {
        let mut row = blamed_red(number, FindingState::Dropped);
        row.blame = Some(blame(goal, milestone));
        row.cleared = Some(FindingCleared { run: 17, at: Wall::from_nanos(19) });
        d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    }
    let mut row = d.finding(1, 1).unwrap().clone();
    row.blame = Some(blame(822, 814));
    let mut out = Queue::uncapped();
    d.commit_finding(&LIMITS, FindingWrite { row, erase: Some(2) }, &mut out);
    assert!(d.finding(1, 2).is_none());
    for (goal, milestone) in [(820, 812), (821, 813), (822, 814)] {
        for filter in [FindingsFilter::Goal(goal), FindingsFilter::Milestone(milestone)] {
            let subject = findings_subject(1, filter).unwrap();
            let mut marks = 0u32;
            for request in &out {
                if let Request::Marked { tasks } = request {
                    assert!(tasks.len() <= skein_lib::usize_of(MARKED));
                    if tasks.contains(&subject) {
                        marks = marks.saturating_add(1);
                    }
                }
            }
            assert_eq!(marks, 1, "each old or new filtered subject: {filter:?}");
        }
        for task in [goal, milestone] {
            let mut marks = 0u32;
            for request in &out {
                if *request == (Request::PartMarked { task }) {
                    marks = marks.saturating_add(1);
                }
            }
            assert_eq!(marks, 1, "parts of task {task}");
        }
    }
}

#[test]
fn uncleared_red_requires_red_kind_blame_and_no_clearing() {
    let mut row = blamed_red(1, FindingState::Dropped);
    assert!(row.uncleared_red());
    row.blame = None;
    assert!(!row.uncleared_red());
    row.blame = Some(FindingBlame { moved: None, strength: BlameStrength::Owned, landings: Box::new([]) });
    row.cleared = Some(FindingCleared { run: 8, at: Wall::from_nanos(9) });
    assert!(!row.uncleared_red());
    row.cleared = None;
    row.kind = FindingKind::Flake;
    assert!(!row.uncleared_red());
}
#[test]
fn a_full_project_keeps_uncleared_reds_and_erases_the_oldest_erasable_by_time() {
    let limits = Limits { findings_per_project: 3, ..LIMITS };
    let mut d = domain_with_limits(&limits);
    let red = blamed_red(1, FindingState::Dropped);
    let routed = Finding { blame: None, at: Wall::from_nanos(3), ..blamed_red(2, FindingState::Routed) };
    let older_routed = Finding { blame: None, at: Wall::from_nanos(2), ..blamed_red(3, FindingState::Routed) };
    let mut out = Queue::uncapped();
    for row in [red.clone(), routed, older_routed] {
        d.commit_finding(&limits, FindingWrite { row, erase: None }, &mut out);
    }
    let write = d.prepare_file_finding(&limits, Wall::from_nanos(4), Filer::Party(7), call()).unwrap();
    assert_eq!(write.erase, Some(3));
    d.commit_finding(&limits, write, &mut out);
    assert_eq!(d.finding(1, 1), Some(&red));
    assert!(d.finding(1, 2).is_some());
    assert!(d.finding(1, 3).is_none());
    assert!(d.finding(1, 4).is_some());
}
#[test]
fn only_uncleared_reds_and_new_or_backlog_findings_leave_no_room() {
    let limits = Limits { findings_per_project: 6, ..LIMITS };
    let mut d = domain_with_limits(&limits);
    for (number, state, blame) in [
        (1, FindingState::New, true),
        (2, FindingState::Backlog, true),
        (3, FindingState::Routed, true),
        (4, FindingState::Dropped, true),
        (5, FindingState::New, false),
        (6, FindingState::Backlog, false),
    ] {
        let mut row = blamed_red(number, state);
        if !blame {
            row.blame = None;
        }
        d.commit_finding(&limits, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    }
    let why = d.prepare_file_finding(&limits, Wall::EPOCH, Filer::Party(7), call()).unwrap_err();
    assert_eq!(why, FindingRefusal::Full(2));
    assert_eq!(why.words(1, 0, b"").as_ref(), b"the project's findings are full: 2 new");
}
#[test]
fn cleared_new_reds_and_ended_reds_without_blame_can_be_erased() {
    let limits = Limits { findings_per_project: 2, ..LIMITS };
    for (state, cleared) in [(FindingState::New, true), (FindingState::Routed, false), (FindingState::Dropped, false)] {
        let mut d = domain_with_limits(&limits);
        let mut row = blamed_red(1, state);
        if cleared {
            row.cleared = Some(FindingCleared { run: 8, at: Wall::from_nanos(9) });
        } else {
            row.blame = None;
        }
        d.commit_finding(&limits, FindingWrite { row, erase: None }, &mut Queue::uncapped());
        d.commit_finding(
            &limits,
            FindingWrite { row: blamed_red(2, FindingState::Routed), erase: None },
            &mut Queue::uncapped(),
        );
        let write = d.prepare_file_finding(&limits, Wall::EPOCH, Filer::Party(7), call()).unwrap();
        assert_eq!(write.erase, Some(1), "{state:?}, cleared {cleared}");
        d.commit_finding(&limits, write, &mut Queue::uncapped());
        assert!(d.finding(1, 1).is_none());
        assert!(d.finding(1, 2).is_some());
    }
}

fn signature() -> FindingSignature {
    FindingSignature {
        repository: REPO,
        source: b"check".as_slice().into(),
        ids: Box::new([b"test a::t x".as_slice().into()]),
        first: Box::default(),
        many: false,
    }
}
fn flake(d: &Domain, limits: &Limits, project: u32, signature: FindingSignature) -> Result<CheckFlake, FindingRefusal> {
    d.prepare_check_flake(
        limits,
        Wall::EPOCH,
        Filer::Task(51),
        project,
        signature,
        b"delivery flake".as_slice().into(),
        b"log".as_slice().into(),
    )
}
#[test]
fn check_flakes_file_with_a_signature_and_count_only_equal_open_flakes_in_the_project() {
    let mut d = domain();
    let limits = Limits { findings_per_project: 1, ..LIMITS };
    let CheckFlake::Filed(write) = flake(&d, &limits, 1, signature()).unwrap() else { panic!("new filing") };
    assert_eq!(write.erase, None);
    assert_eq!(write.row.kind, FindingKind::Flake);
    assert_eq!(write.row.severity, Severity::Low);
    assert_eq!(write.row.proof, Some(ProofChoice { proof: FindingProof::Runs, why: None }));
    assert_eq!(write.row.area, None);
    assert_eq!(write.row.state, FindingState::New);
    assert_eq!(write.row.title.as_ref(), b"delivery flake");
    assert_eq!(write.row.body.as_ref(), b"log");
    assert_eq!(write.row.filer, Filer::Task(51));
    assert_eq!(write.row.at, Wall::EPOCH);
    assert_eq!(write.row.signature, Some(signature()));
    assert_eq!(write.row.seen, Some(1));
    // A flake's rate counts failed opportunities apart from `seen`.
    assert_eq!(write.row.rate, Some(FlakeRate { failed: 1, opportunities: 1, frozen: false }));
    let original = write.row.clone();
    assert!(d.finding(1, 1).is_none(), "preparation writes nothing");
    d.commit_finding(&limits, write, &mut Queue::uncapped());
    let mut different = signature();
    different.ids = Box::new([b"another key".as_slice().into()]);
    assert!(matches!(flake(&d, &limits, 1, different), Err(FindingRefusal::Full(1))));
    for state in [FindingState::New, FindingState::Backlog, FindingState::Routed] {
        d.finding_rows_mut(&limits).get_mut(&(1, 1)).unwrap().state = state;
        let CheckFlake::Counted(write) = d
            .prepare_check_flake(
                &limits,
                Wall::from_nanos(99),
                Filer::Party(4),
                1,
                signature(),
                b"ignored title".as_slice().into(),
                b"ignored body".as_slice().into(),
            )
            .unwrap()
        else {
            panic!("counted at the bound")
        };
        assert_eq!(write.erase, None);
        assert_eq!(
            write.row,
            Finding {
                seen: Some(2),
                rate: Some(FlakeRate { failed: 2, opportunities: 2, frozen: false }),
                state,
                ..original.clone()
            }
        );
    }
    assert!(matches!(flake(&d, &limits, 2, signature()).unwrap(), CheckFlake::Filed(_)), "project-local");
    let mut other = signature();
    other.repository.repository += 1;
    assert!(matches!(flake(&d, &limits, 1, other).unwrap(), CheckFlake::Filed(_)), "repository differs");
    d.finding_rows_mut(&limits).get_mut(&(1, 1)).unwrap().kind = FindingKind::Red;
    assert!(matches!(flake(&d, &limits, 1, signature()).unwrap(), CheckFlake::Filed(_)), "kind differs");
    d.finding_rows_mut(&limits).get_mut(&(1, 1)).unwrap().kind = FindingKind::Flake;
    d.finding_rows_mut(&limits).get_mut(&(1, 1)).unwrap().state = FindingState::Dropped;
    let CheckFlake::Filed(write) = flake(&d, &limits, 1, signature()).unwrap() else {
        panic!("dropped match files anew")
    };
    assert_eq!(write.erase, Some(1));
    assert_eq!(write.row.number, 2);
    assert_eq!(write.row.seen, Some(1));
    assert_eq!(write.row.rate, original.rate, "a new filing starts its own rate");
}

#[test]
fn a_backstop_page_breaks_ties_by_project_then_number() {
    let mut d = active_domain();
    let later = Wall::from_nanos(20);
    let early = Wall::from_nanos(10);
    let mut row = blamed_red(1, FindingState::New);
    let mut holding = FindingHolding::unassigned(Wall::EPOCH);
    holding.generation = 1;
    holding.holder = Some(41);
    holding.state = HoldingState::Delivered;
    for project in [2, 1] {
        for number in (1..=20).rev() {
            row.project = project;
            row.number = number;
            holding.due = Some(if (project, number) == (2, 20) { early } else { later });
            row.holding = Some(holding.clone());
            d.keep_finding_row(&LIMITS, row.clone());
        }
    }
    let mut expected = List::with_capacity(32);
    expected.push(HoldingOwner::Finding { project: 2, number: 20 }).unwrap();
    for number in 1..=20 {
        expected.push(HoldingOwner::Finding { project: 1, number }).unwrap();
    }
    for number in 1..=11 {
        expected.push(HoldingOwner::Finding { project: 2, number }).unwrap();
    }
    let out = fire_at(&mut d, &env(), later);
    let mut pages = List::with_capacity(1);
    for output in &out {
        if let Request::HoldingBackstop { owners } = output {
            pages.push(owners.as_ref()).expect("one page a fire");
        }
    }
    assert_eq!(pages.as_slice(), [expected.as_slice()]);
}

#[test]
#[expect(clippy::disallowed_types, reason = "the shared fake forge fixture takes its initial files as a Vec")]
fn one_backstop_pages_findings_and_documents_together_by_due_then_owner() {
    let due = Wall::from_nanos(20);
    let mut row = blamed_red(1, FindingState::New);
    let mut holding = FindingHolding::unassigned(Wall::EPOCH);
    holding.generation = 1;
    holding.holder = Some(41);
    holding.state = HoldingState::Delivered;
    holding.due = Some(due);
    row.holding = Some(holding.clone());
    let mut rows = List::uncapped();
    for project in [1, 2] {
        for number in 1..=20 {
            row.project = project;
            row.number = number;
            rows.push(Stored::Finding(row.clone())).unwrap();
        }
    }
    // Four unsaved documents are due before the findings; four at the same instant, after them.
    for work in 100..108_u64 {
        let mut copy = holding.clone();
        copy.holder = Some(work);
        copy.state = HoldingState::Blocked;
        copy.due = Some(if work < 104 { Wall::from_nanos(19) } else { due });
        rows.push(Stored::Documents(Documents {
            work,
            repository: skein_forge::api::Repository { forge: 1, repository: 2 },
            reference: format!("refs/temper/test/{work}/d{work}").into_bytes().into_boxed_slice(),
            head: None,
            saved: None,
            source: None,
            unsaved_holding: Some(CopyHolding { holding: copy, line: b"Documents were not saved".as_slice().into() }),
            ending: None,
        }))
        .unwrap();
    }
    let mut w = temper_revision::World::new(1, Vec::new());
    w.restart_rows(rows.as_slice());
    let mut expected = List::with_capacity(32);
    for holder in 100..104 {
        expected.push(HoldingOwner::Copy { holder, kind: CopyHoldingKind::Documents }).unwrap();
    }
    for (project, numbers) in [(1, 1..=20), (2, 1..=8)] {
        for number in numbers {
            expected.push(HoldingOwner::Finding { project, number }).unwrap();
        }
    }
    let fired = fire_at(&mut w.d, &env(), due);
    let mut pages = List::with_capacity(1);
    for output in &fired {
        if let Request::HoldingBackstop { owners } = output {
            pages.push(owners.as_ref()).expect("one page a fire");
        }
    }
    assert_eq!(
        pages.as_slice(),
        [expected.as_slice()],
        "a page is the earliest 32 by due, then findings before documents, then number"
    );
}

#[test]
fn finding_row_projects_the_holding_or_its_legacy_delivery() {
    use crate::findings::{DeferUntil, Delivery, FindingHolding, HoldingState};

    let d = domain();
    let mut finding = blamed_red(174, FindingState::New);
    let since = Wall::from_nanos(10);
    let area_holder = Holder::Party(4);
    for (state, raised) in [
        (HoldingState::Delivered, true),
        (HoldingState::Blocked, false),
        (HoldingState::Heard { attempt: 3, at: Wall::from_nanos(20) }, false),
        (
            HoldingState::Deferred {
                until: DeferUntil::Answer { question: 41 },
                words: b"grouping with 2/162".as_slice().into(),
            },
            false,
        ),
        (HoldingState::Settled, false),
    ] {
        finding.holding = Some(FindingHolding {
            holder: Some(17817),
            generation: 2,
            since,
            state: state.clone(),
            due: None,
            raised,
            heard: None,
        });
        let row = d.finding_row(&finding, area_holder);
        assert_eq!(row.holder, area_holder);
        assert_eq!(
            row.delivery,
            Some(Delivery::Held(HoldingView { task: 17817, generation: 2, since, state, raised }))
        );
    }

    finding.holding = Some(FindingHolding::unassigned(since));
    assert_eq!(d.finding_row(&finding, Holder::Task(57)).delivery, None);

    finding.holding = None;
    for (state, holder, expected) in [
        (FindingState::New, Holder::Task(57), Some(Delivery::Unknown)),
        (FindingState::New, area_holder, None),
        (FindingState::New, Holder::Role(0), None),
        (FindingState::Routed, area_holder, Some(Delivery::Unknown)),
        (FindingState::Backlog, Holder::Task(57), None),
        (FindingState::Dropped, Holder::Task(57), None),
    ] {
        finding.state = state;
        finding.goal = if state == FindingState::Routed { Some(17817) } else { None };
        assert_eq!(d.finding_row(&finding, holder).delivery, expected, "{state:?}, {holder:?}");
    }
    finding.state = FindingState::New;
    finding.cleared = Some(FindingCleared { run: 13, at: since });
    assert_eq!(d.finding_row(&finding, Holder::Task(57)).delivery, None);
}
