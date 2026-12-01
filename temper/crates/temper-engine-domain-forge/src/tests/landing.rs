use super::*;
use temper_client_protocol_wire::v1::Record;
use temper_engine_domain_forge_landing as policy;
#[path = "landing/claimed.rs"]
mod claimed;
#[path = "landing/conversion.rs"]
mod conversion;
#[path = "landing/flake_rerun.rs"]
mod flake_rerun;
#[path = "landing/head_trailers.rs"]
mod head_trailers;
#[path = "landing/members.rs"]
mod members;
#[path = "landing/room.rs"]
mod room;
#[path = "landing/round_ends.rs"]
mod round_ends;
#[path = "landing/temper_dir.rs"]
mod temper_dir;
#[path = "landing/unreported.rs"]
mod unreported;
#[path = "landing/wait_reports.rs"]
mod wait_reports;

#[test]
fn a_stuck_landing_names_the_member_train_or_missing_wake() {
    const CHANGE: u64 = 7;
    const STOPPING_PARTY: u64 = 1;
    let mut d = domain();
    let row = merge_landing_row(true);
    let task = row.landing.task;
    restore_landing(&mut d, row);
    let cases: &[(policy::Stuck, &[u8])] = &[
        (policy::Stuck::Train { landing: 41 }, b"cannot move: landing 41 holds its train"),
        (
            policy::Stuck::Member { change: CHANGE, held: true, party: Some(STOPPING_PARTY) },
            b"cannot move: member change 7 is held by party 1",
        ),
        (policy::Stuck::Member { change: CHANGE, held: true, party: None }, b"cannot move: member change 7 is held"),
        (policy::Stuck::Member { change: CHANGE, held: false, party: None }, b"cannot move: member change 7 has ended"),
        (policy::Stuck::Wake { on: policy::Awaited::Turn }, b"cannot move: its wait has no wake: the turn"),
    ];
    for &(cause, words) in cases {
        assert_eq!(d.landing_stuck_words(task, cause).as_deref(), Some(words));
    }
}

#[test]
fn project_landing_keeps_repository_tiers_and_settings_separate_by_project() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Format, Settings, Suspects};
    let mut d = domain();
    let tier = Tier {
        name: Box::from(b"slow".as_slice()),
        workflow: Box::from(b"slow.yml".as_slice()),
        ignored: Box::new([Box::from(b"docs".as_slice())]),
        artifact: Box::from(b"failures".as_slice()),
        format: Format::Junit,
        follows: Follows::Branch(Box::from(b"release/next".as_slice())),
        span: None,
        description: Box::default(),
    };
    let repositories = Box::new([
        RepositoryGates {
            repository: REPO,
            gates: Box::new([policy::Gate {
                name: Box::from(b"gate".as_slice()),
                workflow: Box::from(b"gate.yml".as_slice()),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }]),
            tiers: Box::new([tier.clone()]),
        },
        RepositoryGates {
            repository: skein_forge::api::Repository { repository: 3, ..REPO },
            gates: Box::new([]),
            tiers: Box::new([Tier { follows: Follows::Landing, format: Format::Lines, ..tier }]),
        },
    ]);
    let after = AfterLanding {
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        verdict: Settings { retries: 7, suspects: Suspects::Bisect },
        bound: Duration::from_millis(123_456),
    };
    assert_eq!(d.after_landing(5), None);
    let settings = policy::Project { gate_retries: 7, gate_timeout: Duration::from_secs(90) };
    assert!(d.project_landing(5, Way::Turn, repositories.clone(), settings, after));
    assert_eq!(d.landing.projects.get(&5).expect("configured project").5, settings);
    let other = AfterLanding {
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        verdict: Settings { retries: 0, suspects: Suspects::Bisect },
        bound: Duration::from_millis(456_789),
    };
    assert!(d.project_landing(
        6,
        Way::Queue,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        other
    ));
    let (way, kept, _, _, _, _, _) = d.landing.projects.get(&5).expect("configured project");
    assert_eq!(*way, Way::Turn);
    assert_eq!(kept.as_ref(), repositories.as_ref());
    assert_eq!(d.landing.gates(5, REPO), repositories[0].gates.as_ref());
    assert_eq!(d.after_landing(5), Some(after));
    assert_eq!(d.after_landing(6), Some(other));
    assert_eq!(d.after_landing(7), None);
    assert!(d.project_landing(
        5,
        Way::Queue,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        other
    ));
    assert_eq!(d.after_landing(5), Some(other));
    assert_eq!(d.after_landing(6), Some(other));
    assert_eq!((d.landing.gates(5, REPO)).len(), 0);
}

/// Merge commands belong to configured projects (temper/docs/design/protocol/configuration/engine.md).
#[test]
fn a_projects_merge_job_is_kept_per_project() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Settings, Suspects};
    const PROJECT: u32 = 5;
    const OTHER: u32 = 6;
    const UNCONFIGURED: u32 = 7;
    const COMMAND: &[u8] = b".temper/merge";
    const OTHER_COMMAND: &[u8] = b"scripts/merge";
    let after = AfterLanding {
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        verdict: Settings { retries: 2, suspects: Suspects::Bisect },
        bound: Duration::from_millis(7_200_000),
    };
    for way in [Way::Queue, Way::Turn] {
        let mut d = domain();
        assert_eq!(d.merge_job(PROJECT), None);
        assert!(!d.project_merge_job(PROJECT, COMMAND.into()));
        assert!(d.landing.projects.is_empty());
        assert!(d.project_landing(
            PROJECT,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert!(d.project_landing(
            OTHER,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert_eq!(d.landing.projects.len(), LIMITS.judge_projects);
        assert!(d.project_merge_job(PROJECT, COMMAND.into()));
        assert_eq!(d.merge_job(PROJECT), Some(COMMAND));
        assert_eq!(d.merge_job(OTHER), None);
        assert!(!d.project_landing(
            UNCONFIGURED,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert!(!d.project_merge_job(UNCONFIGURED, COMMAND.into()));
        assert_eq!(d.merge_job(UNCONFIGURED), None);
        assert_eq!(d.landing.projects.len(), LIMITS.judge_projects);
        assert!(d.project_merge_job(OTHER, OTHER_COMMAND.into()));
        assert_eq!(d.merge_job(PROJECT), Some(COMMAND));
        assert_eq!(d.merge_job(OTHER), Some(OTHER_COMMAND));
        assert!(d.project_merge_job(PROJECT, OTHER_COMMAND.into()));
        assert_eq!(d.merge_job(PROJECT), Some(OTHER_COMMAND));
        assert!(d.project_landing(
            PROJECT,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert_eq!(d.merge_job(PROJECT), None);
        assert_eq!(d.merge_job(OTHER), Some(OTHER_COMMAND));
    }
}

/// Close commands belong to configured projects (temper/docs/design/protocol/configuration/engine.md).
#[test]
fn a_projects_close_job_is_kept_per_project() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Settings, Suspects};
    const PROJECT: u32 = 5;
    const OTHER: u32 = 6;
    const UNCONFIGURED: u32 = 7;
    const COMMAND: &[u8] = b".temper/close";
    const OTHER_COMMAND: &[u8] = b"scripts/close";
    let after = AfterLanding {
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        verdict: Settings { retries: 2, suspects: Suspects::Bisect },
        bound: Duration::from_millis(7_200_000),
    };
    for way in [Way::Queue, Way::Turn] {
        let mut d = domain();
        assert_eq!(d.close_job(PROJECT), None);
        assert!(!d.project_close_job(PROJECT, COMMAND.into()));
        assert!(d.landing.projects.is_empty());
        assert!(d.project_landing(
            PROJECT,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert!(d.project_landing(
            OTHER,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert_eq!(d.landing.projects.len(), LIMITS.judge_projects);
        assert!(d.project_close_job(PROJECT, COMMAND.into()));
        assert_eq!(d.close_job(PROJECT), Some(COMMAND));
        assert_eq!(d.close_job(OTHER), None);
        assert!(!d.project_landing(
            UNCONFIGURED,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert!(!d.project_close_job(UNCONFIGURED, COMMAND.into()));
        assert_eq!(d.close_job(UNCONFIGURED), None);
        assert_eq!(d.landing.projects.len(), LIMITS.judge_projects);
        assert!(d.project_close_job(OTHER, OTHER_COMMAND.into()));
        assert_eq!(d.close_job(PROJECT), Some(COMMAND));
        assert_eq!(d.close_job(OTHER), Some(OTHER_COMMAND));
        assert!(d.project_close_job(PROJECT, OTHER_COMMAND.into()));
        assert_eq!(d.close_job(PROJECT), Some(OTHER_COMMAND));
        assert!(d.project_landing(
            PROJECT,
            way,
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        assert_eq!(d.close_job(PROJECT), None);
        assert_eq!(d.close_job(OTHER), Some(OTHER_COMMAND));
    }
}

#[test]
fn project_landing_refuses_tiers_past_the_bound_and_duplicate_check_names() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Format, Settings, Suspects};
    let tier = Tier {
        name: Box::from(b"slow".as_slice()),
        workflow: Box::from(b"slow.yml".as_slice()),
        ignored: Box::new([]),
        artifact: Box::from(b"failures".as_slice()),
        format: Format::Lines,
        follows: Follows::Landing,
        span: None,
        description: Box::default(),
    };
    let after = AfterLanding {
        wait: temper_engine_domain_forge_change::Wait::Cleared,
        verdict: Settings { retries: 2, suspects: Suspects::Bisect },
        bound: Duration::from_millis(7_200_000),
    };
    for (names, expected) in [(b"ab".as_slice(), true), (b"abc", false), (b"aa", false), (b"g", false)] {
        let mut d = domain();
        let mut tiers = skein_lib::List::with_capacity(u32::try_from(names.len()).expect("test count"));
        for name in names {
            tiers.push(Tier { name: Box::new([*name]), ..tier.clone() }).expect("test count");
        }
        assert_eq!(
            d.project_landing(
                5,
                Way::Queue,
                Box::new([RepositoryGates {
                    repository: REPO,
                    gates: Box::new([policy::Gate {
                        name: Box::from(b"g".as_slice()),
                        workflow: Box::from(b"gate.yml".as_slice()),
                        ignored: Box::new([]),
                        blocking: true,
                        base: false,
                        report: None,
                    }]),
                    tiers: tiers.into_boxed(),
                }]),
                temper_engine_domain_forge_landing::Project::DEFAULT,
                after
            ),
            expected
        );
        assert_eq!(d.after_landing(5), if expected { Some(after) } else { None });
    }
}

#[test]
fn tier_limits_are_nonzero_and_failure_lists_fit_the_store_row() {
    for (tiers, expected) in [
        (TierLimits { tiers: 0, ..LIMITS.tiers }, false),
        (TierLimits { failing_tests: 0, ..LIMITS.tiers }, false),
        (TierLimits { test_id_bytes: 0, ..LIMITS.tiers }, false),
        (TierLimits { tiers: 1, failing_tests: 1024, test_id_bytes: 1 }, true),
        (TierLimits { failing_tests: 1025, ..LIMITS.tiers }, false),
    ] {
        assert_eq!(valid(&Limits { tiers, ..LIMITS }), expected, "{tiers:?}");
    }
}

pub(crate) fn landing_fixture() -> Domain {
    landing_fixture_with(domain())
}
pub(super) fn landing_fixture_with(mut d: Domain) -> Domain {
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.repository = REPO;
    row.pull = Some(1);
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
            },
            bound: Duration::from_millis(7_200_000)
        }
    ));
    d
}

pub(crate) fn erase_landing(d: &mut Domain, task: u64) -> LandingRow {
    let row = d.landing.erase(task).expect("fixture landing");
    landing::members::end(d, &row, &mut Queue::uncapped());
    row
}

/// Install a store snapshot before testing a live row with a different sealed membership.
pub(super) fn restore_landing(d: &mut Domain, row: LandingRow) {
    d.landing.restore_row(row);
    d.landing.restore_memberships().expect("fixture landing memberships fit");
}

fn set_landing_phase(d: &mut Domain, task: u64, phase: policy::Phase) {
    let mut row = d.landing(task).expect("fixture landing").clone();
    row.landing.phase = phase;
    assert!(d.landing.remember(row).is_some());
}

fn landing_row(task: u64, phase: policy::Phase) -> LandingRow {
    LandingRow {
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: policy::Landing {
            last_left: None,
            searched: None,
            round: temper_engine_domain_forge_landing::Round::new(Box::from(b"temper/1/l61".as_slice())),

            task,
            project: 5,
            phase,
            members: Box::new([]),
            preparation: 0,
            stale_proofs: 0,
            last_prepare: None,
            branch: Box::from(b"main".as_slice()),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    }
}
#[test]
fn landing_preflight_checks_rules_and_live_room() {
    let mut d = landing_fixture();
    assert_eq!(d.landing_admits(6, &[fixtures::CHANGE]), Err(LandingRefusal::Way));
    assert_eq!(d.landing_admits(5, &[]), Err(LandingRefusal::Members));
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE; 3]), Err(LandingRefusal::Members));
    assert_eq!(d.landing_admits(5, &[999]), Err(LandingRefusal::Repository));
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE; 2]), Err(LandingRefusal::Members));
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Ok(()));
    for task in 100..108 {
        assert!(d.landing.remember(landing_row(task, policy::Phase::Preparing)).is_none());
    }
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Err(LandingRefusal::Landings));
    set_landing_phase(&mut d, 100, policy::Phase::Landed);
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Ok(()));
    let mut entry = refusals::entry(1);
    entry.task = 100;
    outputs(&mut d, Event::Restore { record: Stored::Entry { entry, held: false } });
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Err(LandingRefusal::Landings));
    d.entries.remove(&1);
    let mut flight = runs::follow();
    flight.task = 100;
    let key = ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: [7; 32] };
    d.landing.flights.insert(key.clone(), flight).unwrap();
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Err(LandingRefusal::Landings));
    d.landing.flights.remove(&key);
    assert_eq!(d.landing_admits(5, &[fixtures::CHANGE]), Ok(()));
}

#[test]
fn landing_candidate_uses_reverse_ancestry_and_waits_on_unknown() {
    use skein_forge::api::{Answer, Op, Read};
    const CANDIDATE: [u8; 32] = [9; 32];
    for complete in [true, false] {
        let mut d = landing_fixture();
        fixtures::connect(&mut d);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
            temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        member_landing(&mut d);
        let row = d.landing.rows.get_mut(&61).expect("round");
        row.landing.phase = policy::Phase::Preparing;
        row.landing.round.pull = None;
        row.landing.round.combined = None;
        let member = &mut row.landing.members[0];
        member.candidate = None;
        member.head = None;
        member.base = None;
        outputs(
            &mut d,
            Event::StepLanding {
                task: 61,
                entry: 91,
                heard: LandingHeard {
                    job: None,
                    outcomes: Box::new([]),
                    dependencies: Box::new([]),
                    held: Box::new([]),
                    ended: Box::new([]),
                    failure: Box::new([]),
                    preparation: Some(policy::Preparation::Idle),
                    released: false,
                    cancelled: false,
                    kept: Box::new([]),
                },
            },
        );
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
        fixtures::answer_next(&mut d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
        fixtures::answer_next(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/1/l61".as_slice().into() }));
        fixtures::answer(&mut d, call, Ok(Answer::Commit(CANDIDATE)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: fixtures::BASE, after: CANDIDATE, page: 1 }));
        fixtures::answer(
            &mut d,
            call,
            Ok(Answer::Commits {
                commits: Box::new([skein_forge::api::CommitMessage {
                    time: 0,
                    id: CANDIDATE,
                    parents: Box::new([fixtures::BASE, fixtures::HEAD]),
                    message: Box::new([]),
                }]),
                more: false,
            }),
        );
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: CANDIDATE, after: fixtures::HEAD, page: 1 }));
        let mut requests =
            fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: !complete }));
        if complete {
            requests = fixtures::answer_next(
                &mut d,
                Ok(Answer::Commits {
                    commits: Box::new([skein_forge::api::CommitMessage {
                        time: 0,
                        id: fixtures::HEAD,
                        parents: Box::new([]),
                        message: Box::new([]),
                    }]),
                    more: false,
                }),
            );
        }
        let mut decision = None;
        for request in requests {
            if let Request::LandingDecision { decision: found, .. } = request {
                decision = Some(found);
            }
        }
        let decision = decision.expect("decision");
        assert_eq!(d.landing(61).unwrap().waiting, if complete { None } else { Some(policy::Awaited::Read) });
        assert!(if complete {
            decision == policy::Decision::Open
        } else {
            matches!(decision, policy::Decision::Wait { .. })
        });
    }
}

#[test]
fn landing_gather_reads_each_branch_and_pull_once() {
    skein_rows::check(
        [
            ("shared base", (false, false)),
            ("shared head and pull", (true, false)),
            ("same names in another repository", (true, true)),
        ],
        landing_shared_gather_row,
    );
}
#[expect(clippy::too_many_lines, reason = "one gather follows two members through their shared and separate resources")]
fn landing_shared_gather_row((same, other_repository): (bool, bool)) {
    use skein_forge::api::{Answer, Op, Read};
    let mut d = landing_fixture();
    if other_repository {
        let mut repository = adopted();
        repository.provider.repository = 3;
        repository.home = false;
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    member_landing(&mut d);
    let mut change = d.changes.get(&fixtures::CHANGE).expect("first change").clone();
    change.task = 52;
    change.change.task = 52;
    if !same {
        change.branch = b"temper/52".as_slice().into();
        change.pull = Some(2);
    }
    if other_repository {
        change.repository.repository = 3;
    }
    let repo = change.repository;
    d.changes.insert(52, change).expect("second member");
    // A stack's gather can name one repository more than once (domain/landing-prepare.md, 1.3).
    let mut row = d.landing(61).expect("landing").clone();
    let first = row.landing.members.first().expect("first member").clone();
    let mut second = first.clone();
    second.change = 52;
    second.repository.repository = repo.repository;
    if !same {
        second.pull = 2;
    }
    row.landing.members = Box::new([first, second]);
    restore_landing(&mut d, row);

    outputs(
        &mut d,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(temper_engine_domain_forge_landing::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
    let mut branches = 0_u32;
    let mut bases = 0_u32;
    let mut pulls = 0_u32;
    let mut ended = false;
    for _ in 0..10_u32 {
        let (call, op) = fixtures::next_call(&mut d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                branches = branches.checked_add(1).expect("bounded reads");
                if branch.as_ref() == b"main" {
                    bases = bases.checked_add(1).expect("bounded reads");
                    Answer::Commit(fixtures::BASE)
                } else {
                    Answer::Commit(fixtures::HEAD)
                }
            }
            Op::Read(Read::Pull { number, ci: false }) => {
                pulls = pulls.checked_add(1).expect("bounded reads");
                let mut pull = fixtures::open_pull();
                pull.number = number;
                if number == 2 {
                    pull.head = b"temper/52".as_slice().into();
                }
                Answer::Pull(pull)
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(_) | Op::Write(_) => panic!("unexpected gather read {op:?}"),
        };
        for request in fixtures::answer(&mut d, call, Ok(answer)) {
            if let Request::LandingDecision { .. } = request {
                ended = true;
            }
        }
        if ended {
            break;
        }
    }
    assert!(ended, "gather completed");
    assert_eq!(bases, if other_repository { 2 } else { 1 }, "one base read per repository");
    assert_eq!(
        branches,
        if other_repository {
            4
        } else if same {
            2
        } else {
            3
        }
    );
    assert_eq!(pulls, if same && !other_repository { 1 } else { 2 });
}

fn busy_landing_gather() -> (Domain, Env<Limits>) {
    let mut limits = LIMITS;
    limits.client.calls = 1;
    limits.client.rate = 2;
    limits.client.reserve = 1;
    let mut d = landing_fixture_with(domain_with_limits(&limits));
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    member_landing(&mut d);
    outputs(
        &mut d,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
    let environment = Env { limits, ..env() };
    let mut sent = Queue::uncapped();
    resume(&mut d, &environment, &mut sent);
    let mut first = None;
    while let Some(request) = sent.pop() {
        if let Request::Call { call, op, .. } = request {
            assert_eq!(
                op,
                skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: b"temper/51".as_slice().into() })
            );
            first = Some(call);
        }
    }
    // A watched base is due after the foreground call spends its share. The
    // next fresh read must yield admission to that background work.
    step(
        &mut d,
        &environment,
        Event::Names {
            task: 61,
            resources: Box::new([Name {
                forge: REPO.forge,
                repository: REPO.repository,
                what: What::Branch(Box::new([Box::from(b"main".as_slice())])),
            }]),
        },
        &mut Queue::uncapped(),
    );
    let mut answered = Queue::uncapped();
    step(
        &mut d,
        &environment,
        Event::Client(skein_forge_client::Event::Answered {
            free: 0,
            rate: None,
            call: first.expect("source branch read"),
            cost: 1,
            result: Ok(skein_forge::api::Answer::Commit(fixtures::HEAD)),
        }),
        &mut answered,
    );
    d.reclaim();
    while let Some(request) = answered.pop() {
        if let Request::LandingDecision { .. } = request {
            panic!("busy admission is not the end of the gather");
        }
    }
    (d, environment)
}

#[test]
fn a_busy_landing_gather_keeps_its_prefix_until_the_read_can_be_admitted() {
    use skein_forge::api::{Answer, Op, Read};
    let (mut d, mut environment) = busy_landing_gather();
    assert!(landing::read_waiting(&d), "the main read yields to the background share");
    assert!(d.is_ready(), "the rejected read resumes without a timer or another procedure step");
    let mut ended = false;
    for _ in 0..32_u32 {
        let mut requests = Queue::uncapped();
        resume(&mut d, &environment, &mut requests);
        while let Some(request) = requests.pop() {
            if let Request::Call { call, op, .. } = request {
                let answer = match op {
                    Op::Read(Read::Branch { branch }) => {
                        assert_eq!(branch.as_ref(), b"main", "the completed source branch is not read again");
                        Answer::Commit(fixtures::BASE)
                    }
                    Op::Read(Read::Pull { number, .. }) => {
                        let mut pull = fixtures::open_pull();
                        pull.number = number;
                        Answer::Pull(pull)
                    }
                    Op::Read(Read::Reviews { .. }) => {
                        Answer::Reviews { reviews: Box::new([]), more: false, cut: false }
                    }
                    Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
                    Op::Read(Read::File { head, path, .. }) => {
                        Answer::Directory { head, path, entries: Box::new([]), truncated: false }
                    }
                    Op::Read(Read::Checks { .. }) => Answer::Checks(Box::new([])),
                    Op::Read(_) | Op::Write(_) => panic!("unexpected landing read {op:?}"),
                };
                let mut answered = Queue::uncapped();
                step(
                    &mut d,
                    &environment,
                    Event::Client(skein_forge_client::Event::Answered {
                        free: 0,
                        rate: None,
                        call,
                        cost: 1,
                        result: Ok(answer),
                    }),
                    &mut answered,
                );
                d.reclaim();
                while let Some(request) = answered.pop() {
                    if let Request::LandingDecision { task: 61, .. } = request {
                        ended = true;
                    }
                }
            }
        }
        if ended {
            break;
        }
        d.reclaim();
        if !d.is_ready()
            && let Some(at) = d.next_deadline()
        {
            environment.now = at;
            environment.wall = Wall::from_nanos(at.as_nanos());
            fire(&mut d, &environment, &mut Queue::uncapped());
        }
    }
    assert!(ended, "the gather finishes through a one-call client");
    assert!(d.landing.pending.is_empty());
}

#[test]
fn a_busy_landing_retry_yields_until_the_next_reclamation() {
    let (mut d, environment) = busy_landing_gather();
    assert!(landing::read_waiting(&d));
    landing::retry(&mut d, &environment, &mut Queue::uncapped());
    assert!(!landing::read_waiting(&d), "another rejection must not keep the same ready pass spinning");
    d.reclaim();
    assert!(landing::read_waiting(&d), "the next pass retries after reaping IO and reclaiming slots");
}

#[test]
fn settling_a_busy_landing_gather_discards_its_unadmitted_retry() {
    let (mut d, _) = busy_landing_gather();
    assert!(landing::read_waiting(&d));
    outputs(&mut d, Event::Settle);
    assert!(d.landing.pending.is_empty(), "no API call owns the refused retry at stop");
    assert!(!landing::read_waiting(&d));
}

#[test]
fn landing_merge_carries_coherent_evidence_and_veto_withdraws_it() {
    landing_merge_evidence(false);
}
#[test]
fn a_single_landing_resumes_ancestry_and_merges_its_members_pull_with_coherent_evidence() {
    landing_merge_evidence(true);
}
pub(super) fn merge_landing_row(single: bool) -> LandingRow {
    let mut row = landing_row(61, policy::Phase::Turn { at: env().wall });
    row.landing.members = Box::new([policy::Member {
        round: None,
        unit: 0,
        branch: Box::from(b"temper/1/l61".as_slice()),
        combined: None,
        recorded: false,
        told: false,
        judging: false,
        leave_told: false,
        left: None,
        change: fixtures::CHANGE,
        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
        pull: 1,
        head: Some(fixtures::HEAD),
        base: Some(fixtures::BASE),
        candidate: Some(fixtures::HEAD),
        gates: Box::new([]),
        asked: None,
        landed: None,
    }]);

    if single {
        row.landing.round = policy::Round::new(Box::new([]));
    } else {
        row.landing.round.pull = Some(2);
        row.landing.round.combined = Some(policy::Combine::Merge);
        row.landing.members[0].combined = Some(policy::Combine::Merge);
    }
    row
}
fn landing_merge_evidence(single: bool) {
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as change;
    let size = skein_forge::api::Size { files: 4, additions: 142, deletions: 18 };
    for (pull_head, pull_size, expected) in
        [(fixtures::HEAD, Some(size), Some(size)), (fixtures::HEAD, None, None), (fixtures::BASE, Some(size), None)]
    {
        let mut d = scripted_turn_repository();
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
            change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        let row = merge_landing_row(single);
        outputs(&mut d, Event::Landing { row });
        outputs(
            &mut d,
            Event::StepLanding {
                task: 61,
                entry: 91,
                heard: LandingHeard {
                    job: None,
                    outcomes: Box::new([]),
                    dependencies: Box::new([]),
                    held: Box::new([]),
                    ended: Box::new([]),
                    failure: Box::new([]),
                    preparation: Some(policy::Preparation::Idle),
                    released: false,
                    cancelled: false,
                    kept: Box::new([]),
                },
            },
        );
        let (branch_call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
        outputs(&mut d, Event::Enqueue { entry: status(92, 8) });
        outputs(&mut d, Event::Committed { entry: 92 });
        assert!(ready(&mut d).is_empty(), "the higher entry waits while the landing's lower entry is reserved");
        fixtures::answer(&mut d, branch_call, Ok(Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
        if single {
            fixtures::answer_next(&mut d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        }
        fixtures::answer_next(
            &mut d,
            Ok(Answer::Pull(skein_forge::api::Pull { commit: pull_head, size: pull_size, ..fixtures::open_pull() })),
        );
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
        let mut requests =
            fixtures::answer(&mut d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        if single {
            requests = ordinary_turn_paths(&mut d, requests);
        } else {
            requests = answer_open_round(&mut d);
        }
        assert!(ready(&mut d).is_empty(), "the higher entry waits for the landing's lower reserved entry");
        outputs(&mut d, Event::Withdraw { entry: 92 });
        let mut evidence = None;
        for request in &requests {
            if let Request::LandingDecision { evidence: Some(facts), entry: Some(91), .. } = request {
                evidence = Some(facts);
            }
        }
        assert_eq!(
            d.entries.get(&91).expect("saved merge").entry.effect.write,
            skein_forge::api::Write::Merge {
                number: if single { 1 } else { 2 },
                head: fixtures::HEAD,
                how: skein_forge::api::MergeHow::FastForwardOnly
            }
        );
        let evidence = evidence.expect("merge evidence");
        assert_eq!(evidence.first().expect("single member").change, fixtures::CHANGE);
        assert_eq!(evidence.first().expect("single member").facts.head, Some(fixtures::HEAD));
        assert_eq!(evidence.first().expect("single member").facts.size, expected, "pull at {pull_head:?}");
        assert_eq!(evidence.first().expect("single member").facts.base_tip, fixtures::BASE);
        assert_eq!(evidence.first().expect("single member").facts.contains_base, change::Status::Passed);
        assert_eq!(evidence.first().expect("single member").facts.ci, change::Status::Passed);
        assert!(evidence.first().expect("single member").facts.reviews_complete);
        let (repository, _, described) = d.describe_landing_effect(61, 91).expect("saved merge description");
        assert_eq!(repository, REPO);
        assert_eq!(described.kind, 4);
        assert_eq!(described.state, fixtures::HEAD);
        let vetoed = outputs(&mut d, Event::VetoLanding { task: 61, entry: 91 });
        assert!(vetoed.contains(&Request::Erase { key: Key::Entry(91) }));
        assert!(d.describe_landing_effect(61, 91).is_none());
        fixtures::assert_write_withdrawn(&d, 61, 91);
        assert_eq!(d.landing.results.get(&(61, 0, 0, 5)), Some(&(policy::Status::Failed, true)));
        outputs(&mut d, Event::Committed { entry: 91 });
        for request in ready(&mut d) {
            if let Request::Call { op: Op::Write(_), .. } = request {
                panic!("vetoed write reached client");
            }
        }
    }
}

// These scripts expect only the turn's reads, not the home's revision reader.
fn scripted_turn_repository() -> Domain {
    let mut d = landing_fixture();
    d.repositories.get_mut(&REPO).expect("fixture repository").home = false;
    d
}

fn turn_fixture() -> Domain {
    use temper_engine_domain_forge_change as change;
    let mut d = scripted_turn_repository();
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    let mut row = landing_row(61, policy::Phase::Turn { at: env().wall });
    row.landing.members = Box::new([policy::Member {
        round: None,
        unit: 0,
        branch: Box::from(b"temper/1/l61".as_slice()),
        combined: None,
        recorded: false,
        told: false,
        judging: false,
        leave_told: false,
        left: None,
        change: fixtures::CHANGE,
        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
        pull: 1,
        head: Some(fixtures::HEAD),
        base: Some(fixtures::BASE),
        candidate: Some(fixtures::HEAD),
        gates: Box::new([]),
        asked: None,
        landed: None,
    }]);

    row.landing.round.pull = Some(2);
    row.landing.round.combined = Some(policy::Combine::Merge);
    outputs(&mut d, Event::Landing { row });
    d
}

#[test]
fn joining_an_in_flight_train_recounts_the_waiters() {
    use temper_engine_domain_forge_change as change;
    let mut d = scripted_turn_repository();
    let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    row.change.last_head = Some(fixtures::HEAD);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let scope = jig_domain_people::ApplicationScope::Project(5);
    let status = status_subject(5);
    let Some(Document::Status(before)) = d.document(status, scope, 7, env().wall, &LIMITS) else { panic!("status") };
    assert_eq!(before.queued, 1);
    let out = member_landing_with_gates(&mut d, Box::new([]));
    let Some(Document::Status(after)) = d.document(status, scope, 7, env().wall, &LIMITS) else { panic!("status") };
    let queues = d.changes_view(5, env().wall, &LIMITS).unwrap();
    assert_eq!(queues.more, 0);
    let [group] = queues.queues.as_ref() else { panic!("in-flight-only group") };
    assert!(group.in_flight.is_some());
    assert!(group.changes.is_empty());
    assert_eq!(after.queued, 0);
    let mut marked = false;
    for request in &out {
        if let Request::Marked { tasks } = request {
            marked |= tasks.contains(&status);
        }
    }
    assert!(marked, "saving the landing removed a waiter");
}

fn turn_rule(d: &mut Domain, branch: &[u8], sets: &[u8], enforce: bool) {
    use crate::settings::{Asked, Edit, LandingRule, RuleApproval, SizedValue, Value};
    let rule = LandingRule {
        pattern: GatePattern {
            segments: Box::new([b"branch".as_slice().into()]),
            last: GateLast::Exact(branch.into()),
        },
        sets: sets.into(),
        enforce,
        ci: false,
        up_to_date: false,
        gates: Box::new([]),
        approvals: Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]),
    };
    d.keep_settings(
        &env(),
        2,
        None,
        &[Asked { kind: 2, scope: 5, number: 1, edit: Edit::Set(SizedValue { value: Value::Rule(rule), size: 128 }) }],
        &mut Queue::uncapped(),
    );
}

// Pin the turn's planned reads: a path rule adds only its comparison, after reviews.
fn turn_reviews(d: &mut Domain) -> Box<[Request]> {
    turn_reviews_at(d, 91, fixtures::BASE)
}
fn turn_reviews_at(d: &mut Domain, entry: u64, main: skein_forge::api::Commit) -> Box<[Request]> {
    use skein_forge::api::{Answer, Op, Read};
    outputs(
        d,
        Event::StepLanding {
            task: 61,
            entry,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(temper_engine_domain_forge_landing::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
    for (read, answer) in [
        (Read::Branch { branch: b"temper/51".as_slice().into() }, Answer::Commit(fixtures::HEAD)),
        (Read::Branch { branch: b"main".as_slice().into() }, Answer::Commit(main)),
        (Read::Pull { number: 1, ci: false }, Answer::Pull(fixtures::open_pull())),
    ] {
        let (call, op) = fixtures::next_call(d);
        assert_eq!(op, Op::Read(read));
        fixtures::answer(d, call, Ok(answer));
    }
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
    fixtures::answer(d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

fn open_round_pull(base: skein_forge::api::Commit) -> skein_forge::api::Pull {
    skein_forge::api::Pull {
        number: 2,
        head: b"temper/1/l61".as_slice().into(),
        base_commit: Some(base),
        ..fixtures::open_pull()
    }
}

fn answer_open_round(d: &mut Domain) -> Box<[Request]> {
    use skein_forge::api::{Answer, Op, Read};
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Pull { number: 2, ci: false }));
    let requests = fixtures::answer(d, call, Ok(Answer::Pull(open_round_pull(fixtures::BASE))));
    ordinary_turn_paths(d, requests)
}

// The scripted turn fixtures don't change or hold any `.temper/` paths.
fn ordinary_turn_paths(d: &mut Domain, requests: Box<[Request]>) -> Box<[Request]> {
    use skein_forge::api::{Answer, Error, Op, Read};
    let mut out = Queue::uncapped();
    for request in requests {
        out.push(request);
    }
    while checking_temper_dir(d) {
        let (call, op) = fixtures::next_call(d);
        let answer = match &op {
            Op::Read(Read::Tree { .. }) => Ok(Answer::Tree { entries: Box::new([]), more: false }),
            Op::Read(Read::Compare { before, after }) => Ok(Answer::Compare {
                base: None,
                before: *before,
                after: *after,
                ahead: 1,
                behind: 0,
                files: Box::new([]),
                changed: 0,
            }),
            Op::Read(Read::Branch { .. }) => Ok(Answer::Commit(fixtures::BASE)),
            Op::Read(_) | Op::Write(_) => {
                assert!(matches!(&op, Op::Read(Read::File { path, .. }) if path.as_ref() == b".temper"), "{op:?}");
                Err(Error::Missing)
            }
        };
        for request in fixtures::answer(d, call, answer) {
            out.push(request);
        }
    }
    collected(out)
}

fn checking_temper_dir(d: &Domain) -> bool {
    for (_, pending) in &d.landing.pending {
        if pending.checking_temper_dir() {
            return true;
        }
    }
    false
}

#[test]
fn a_startup_landing_read_without_a_number_does_not_hold_another_write() {
    use skein_forge::api::{Answer, Op, Read};
    let mut d = landing_fixture();
    outputs(&mut d, Event::Restore { record: Stored::Landing(merge_landing_row(false)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let (_fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
    assert!(!d.fresh_reads_in());
    let entry = status(91, 8);
    outputs(&mut d, Event::Enqueue { entry: entry.clone() });
    outputs(&mut d, Event::Committed { entry: 91 });
    let (clock, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Items { since: Time::from_nanos(u64::MAX), page: 1, kind: None, single: false }));
    fixtures::answer(&mut d, clock, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (write, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(entry.effect.write));
    fixtures::answer(&mut d, write, Ok(Answer::Done));
    assert!(!d.entries.contains_key(&91));
    assert!(!d.fresh_reads_in(), "the startup gather's unanswered read holds no write");
}

#[test]
fn a_merge_waiting_on_authority_retries_without_spending_a_send() {
    let mut d = turn_fixture();
    fixtures::connect(&mut d);
    fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
    assert!(d.repository_revision(REPO).is_some(), "the non-home repository was read at start");
    let start = 91_u64;
    let end = start + u64::from(env().limits.client.write_attempts) + 1;
    for entry in start..end {
        turn_reviews_at(&mut d, entry, fixtures::BASE);
        answer_open_round(&mut d);
        d.decide_landing(&env(), 61, true, &mut Queue::uncapped());
        assert!(d.describe_landing_effect(61, entry).is_some(), "the merge is staged afresh");
        assert_eq!(d.landing(61).unwrap().landing.round.merges, 1);
        let deferred = outputs(&mut d, Event::DeferLandingMerge { task: 61, entry });
        assert!(deferred.contains(&Request::Erase { key: Key::Entry(entry) }));
        assert!(d.describe_landing_effect(61, entry).is_none());
        fixtures::assert_write_withdrawn(&d, 61, entry);
        assert!(d.landing(61).unwrap().entries.is_empty());
        assert_eq!(d.landing(61).unwrap().landing.round.merges, 0, "waiting spends no send");
        assert!(matches!(d.landing(61).unwrap().landing.phase, policy::Phase::Turn { .. }));
        outputs(&mut d, Event::Committed { entry });
        assert!(ready(&mut d).is_empty(), "an unadmitted merge never reaches the client");
    }
}

// A turn's writes have a pull branch and pinned base from the landing, not from the outbox task.
pub(super) fn admit_turn_merge(d: &mut Domain, entry: skein_forge_client::Entry, branch: &[u8]) {
    use crate::domain::writes::outbox::{Pin, plan};
    let pin = Pin { head: Some(fixtures::HEAD), base: Some(fixtures::BASE) };
    let plan = plan(d, &env().limits, &entry, Some(branch), pin).expect("merge names");
    let mut out = Queue::uncapped();
    plan.admit(d, &entry, &mut out);
    domain::keep_entry(d, entry, None, &mut out);
}

#[test]
fn a_record_waiting_on_authority_is_unknown_not_failed() {
    let mut d = turn_fixture();
    let mut entry = status(91, 61);
    entry.effect.write = skein_forge::api::Write::Merge {
        number: 1,
        head: fixtures::HEAD,
        how: skein_forge::api::MergeHow::Recorded { commit: fixtures::HEAD },
    };
    let pull = fixtures::open_pull();
    entry.effect.condition = skein_forge_client::Condition::Merge { base: pull.base };
    admit_turn_merge(&mut d, entry, &pull.head);
    d.landing.rows.get_mut(&61).unwrap().entries = Box::new([LandingEntry {
        entry: 91,
        member: 0,
        gate: 0,
        operation: Operation::Record,
        run: None,
        preparation: Some(0),
        base: Some(fixtures::BASE),
    }]);
    d.landing.results.insert((61, 0, 0, 9), (policy::Status::Pending, false)).unwrap();
    let deferred = outputs(&mut d, Event::DeferLandingMerge { task: 61, entry: 91 });
    assert!(deferred.contains(&Request::Erase { key: Key::Entry(91) }));
    assert!(d.describe_landing_effect(61, 91).is_none());
    assert!(d.landing(61).unwrap().entries.is_empty());
    assert_eq!(d.landing(61).unwrap().landing.round.merges, 0);
    assert_eq!(d.landing.results.get(&(61, 0, 0, 9)), Some(&(policy::Status::Unknown, false)));
}

/// A restored merge is recovered by its outbox entry, not proposed again (domain/landing.md, 12).
#[test]
fn a_restored_turn_waits_for_its_existing_merge_entry() {
    let mut d = turn_fixture();
    let mut row = d.landing.rows.get(&61).expect("turn").clone();
    row.entries = Box::new([LandingEntry {
        entry: 90,
        member: 0,
        gate: 0,
        operation: Operation::Merge,
        run: None,
        preparation: Some(row.landing.preparation),
        base: Some(fixtures::BASE),
    }]);
    outputs(&mut d, Event::Restore { record: Stored::Landing(row) });
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Entry {
                entry: skein_forge_client::Entry {
                    number: 90,
                    task: 61,
                    repository: REPO,
                    effect: skein_forge_client::Effect {
                        write: skein_forge::api::Write::Merge {
                            number: 2,
                            head: fixtures::HEAD,
                            how: skein_forge::api::MergeHow::FastForwardOnly,
                        },
                        condition: skein_forge_client::Condition::Merge { base: b"main".as_slice().into() },
                    },
                    start: None,
                    attempt: None,
                    failures: 0,
                    queued: false,
                },
                held: false,
            },
        },
    );
    d.landing.restore_memberships().unwrap();
    let requests = turn_reviews(&mut d);
    let mut waiting = false;
    for request in &requests {
        if let Request::LandingDecision { decision: policy::Decision::Wait { .. }, entry: None, .. } = request {
            waiting = true;
        }
    }
    assert!(waiting, "the saved merge retains its turn: {requests:?}");
    assert_eq!(d.landing.rows.get(&61).expect("turn").entries.len(), 1);
    assert!(d.entries.get(&91).is_none(), "no second merge is proposed");
}

/// Startup's coherent read does not replace the idle procedure's lost poll (domain/landing.md, 12).
#[test]
fn a_restored_turn_keeps_a_poll_after_its_startup_read() {
    use skein_forge::api::Answer;
    let mut d = landing_fixture();
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    outputs(&mut d, Event::Restore { record: Stored::Landing(merge_landing_row(false)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let mut requests: Box<[Request]> = Box::new([]);
    for answer in [
        Answer::Commit(fixtures::HEAD),
        Answer::Commit(fixtures::BASE),
        Answer::Pull(fixtures::open_pull()),
        Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
        Answer::Pull(open_round_pull(fixtures::BASE)),
    ] {
        requests = fixtures::answer_next(&mut d, Ok(answer));
    }
    assert!(requests.contains(&Request::WakeProcedure { task: 61 }), "startup refresh: {requests:?}");

    assert!(d.landing.due.contains_key(&61), "an idle turn still needs its poll after startup's wake");
    let mut later = env();
    let until = *d.landing.due.get(&61).expect("restored poll");
    later.now = later.now.saturating_add(Duration::from_nanos(until.as_nanos().saturating_sub(later.wall.as_nanos())));
    later.wall = until;
    let mut out = Queue::uncapped();
    fire(&mut d, &later, &mut out);
    let mut woke = false;
    for request in &out {
        if *request == (Request::WakeProcedure { task: 61 }) {
            woke = true;
        }
    }
    assert!(woke, "the restored poll wakes its procedure");
}

fn merge_evidence(requests: &[Request]) -> &[LandingEvidence] {
    for request in requests {
        if let Request::LandingDecision {
            decision: policy::Decision::Merge { member: 0, candidate: fixtures::HEAD },
            entry: Some(91),
            evidence: Some(evidence),
            ..
        } = request
        {
            return evidence;
        }
    }
    panic!("turn's merge evidence: {requests:?}");
}

#[test]
fn the_turn_reads_paths_only_for_a_branch_rule_naming_sets() {
    use skein_forge::api::{Answer, Op, Read};
    for (branch, sets, compare) in [
        (None, [].as_slice(), false),
        (Some(b"main".as_slice()), [].as_slice(), false),
        (Some(b"other".as_slice()), [1].as_slice(), false),
        (Some(b"main".as_slice()), [1].as_slice(), true),
    ] {
        let mut d = turn_fixture();
        if let Some(branch) = branch {
            turn_rule(&mut d, branch, sets, false);
        }
        let requests = turn_reviews(&mut d);
        if compare {
            for request in &requests {
                if let Request::LandingDecision { .. } = request {
                    panic!("comparison must precede the decision");
                }
            }
            for object in [fixtures::BASE, fixtures::HEAD] {
                let (call, op) = fixtures::next_call(&mut d);
                assert_eq!(op, Op::Read(Read::Tree { object, page: 1 }));
                fixtures::answer(&mut d, call, Ok(Answer::Tree { entries: Box::new([]), more: false }));
            }
        }
        let requests = answer_open_round(&mut d);
        let evidence = merge_evidence(&requests);
        assert_eq!(evidence.first().expect("single member").facts.touched.whole, compare);
        assert!(ready(&mut d).is_empty(), "no further reads before authorizing the merge");
    }
}

#[test]
fn a_step_and_turn_join_the_same_walk() {
    use skein_forge::api::{Answer, Op, Read};
    let landing = turn_fixture().landing(61).expect("landing fixture").clone();
    let mut d = standing::queued_fixture();
    d.repositories.get_mut(&REPO).expect("fixture repository").home = false;
    let (review, op) = standing::gather_rule_paths(&mut d, None, false);
    assert!(matches!(op, Op::Read(Read::Reviews { .. })));
    fixtures::answer(&mut d, review, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let (base, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Tree { object: fixtures::BASE, page: 1 }));
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([]),
        policy::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_secs(7200)
        }
    ));
    outputs(&mut d, Event::Landing { row: landing });
    turn_reviews(&mut d);
    let requests = ready(&mut d);
    for request in &requests {
        assert!(
            !matches!(request, Request::Call { op: Op::Read(Read::Tree { .. }), .. }),
            "the turn should wait for the in-flight walk"
        );
    }
    let tree = Answer::Tree { entries: Box::new([]), more: false };
    fixtures::answer(&mut d, base, Ok(tree.clone()));
    let (head, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Tree { object: fixtures::HEAD, page: 1 }));
    fixtures::answer(&mut d, head, Ok(tree));
    assert!(d.change_touched(fixtures::CHANGE).whole);
    for _ in 0_u32..10 {
        let (call, op) = fixtures::next_call(&mut d);
        let answer = match op {
            Op::Read(Read::Pull { number: 2, ci: false }) => Ok(Answer::Pull(open_round_pull(fixtures::BASE))),
            Op::Read(Read::File { ref path, .. }) if path.as_ref() == b".temper" => {
                Err(skein_forge::api::Error::Missing)
            }
            Op::Read(Read::Branch { .. }) => Ok(Answer::Commit(fixtures::BASE)),
            Op::Read(_) | Op::Write(_) => panic!("expected probes and the turn pull, got {op:?}"),
        };
        let requests = fixtures::answer(&mut d, call, answer);
        for request in &requests {
            if let Request::LandingDecision { evidence: Some(evidence), .. } = request {
                assert!(evidence[0].facts.touched.whole);
                return;
            }
        }
    }
    panic!("both readers used the walk, but the turn did not decide");
}

#[test]
fn the_turn_judges_path_approvals_from_its_candidate_walk() {
    use super::walk::{Pages, Trees};
    use crate::settings::{Asked, Edit, SizedValue, Value};
    use skein_forge::api::{Error, Op, Read, Verdict};
    use temper_protocol_reaches::{Classes, PathSet};
    for (path, whole, covered) in [
        (b"src/lib.rs".as_slice(), true, true),
        (b"docs/a.md".as_slice(), true, false),
        (b"docs/a.md".as_slice(), false, true),
    ] {
        let mut d = turn_fixture();
        turn_rule(&mut d, b"main", &[1], true);
        let classes = Classes {
            items: Box::new([]),
            sets: Box::new([PathSet {
                number: 1,
                name: b"core".as_slice().into(),
                patterns: Box::new([b"src/**".as_slice().into()]),
            }]),
        };
        let size = temper_protocol_reaches::classes_record(&classes)
            .expect("classes record")
            .measure(&temper_client_protocol_wire::v1::CEILINGS)
            .expect("within ceilings");
        d.keep_settings(
            &env(),
            2,
            None,
            &[Asked {
                kind: 8,
                scope: 5,
                number: 1,
                edit: Edit::Set(SizedValue { value: Value::Classes(classes), size }),
            }],
            &mut Queue::uncapped(),
        );
        turn_reviews(&mut d);
        let mut trees = Trees::new();
        trees.put(fixtures::BASE, Box::new([]));
        let root = check_temper_dir::nest(&mut trees, path, 1);
        let folder = root.object;
        trees.put(fixtures::HEAD, Box::new([root]));
        for object in [fixtures::BASE, fixtures::HEAD]
            .into_iter()
            .take(if whole { 2 } else { 1 })
            .chain((whole && covered).then_some(folder))
        {
            let (call, op) = fixtures::next_call(&mut d);
            let read = Read::Tree { object, page: 1 };
            assert_eq!(op, Op::Read(read.clone()));
            let answer = if whole {
                Ok(trees.answer(&read, Pages::Whole))
            } else {
                Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))
            };
            fixtures::answer(&mut d, call, answer);
        }
        let requests = answer_open_round(&mut d);
        let evidence = merge_evidence(&requests);
        assert_eq!(evidence.first().expect("single member").change, fixtures::CHANGE);
        assert_eq!(evidence.first().expect("single member").facts.head, Some(fixtures::HEAD));
        assert_eq!(evidence.first().expect("single member").facts.base_tip, fixtures::BASE);
        assert_eq!(evidence.first().expect("single member").facts.touched.whole, whole);
        if !whole {
            assert_eq!(evidence.first().expect("single member").facts.touched, Touched::UNKNOWN);
        }
        let reviewer_cases: [(Box<[Reviewer]>, JudgeVerdict); 3] = [
            (Box::new([]), if covered { JudgeVerdict::Wait } else { JudgeVerdict::Met }),
            (
                Box::new([Reviewer {
                    at: Wall::from_nanos(0),
                    person: 7,
                    role: 1,
                    head: fixtures::BASE,
                    verdict: Verdict::Approve,
                }]),
                if covered { JudgeVerdict::Wait } else { JudgeVerdict::Met },
            ),
            (
                Box::new([Reviewer {
                    at: Wall::from_nanos(0),
                    person: 7,
                    role: 1,
                    head: fixtures::HEAD,
                    verdict: Verdict::Approve,
                }]),
                JudgeVerdict::Met,
            ),
        ];
        for (reviewers, expected) in reviewer_cases {
            assert_eq!(
                d.judge_landing(
                    5,
                    5,
                    0,
                    61,
                    fixtures::HEAD,
                    &evidence.first().expect("single member").facts,
                    (&reviewers, None)
                ),
                Some(expected),
                "{path:?}, complete {whole}"
            );
        }
    }
}

#[test]
fn a_members_pull_hint_wakes_its_landing_until_the_detected_merge_is_told() {
    use skein_forge::api;
    for (repository, number, landed, told, wake) in [
        (REPO, 1, Some(fixtures::HEAD), false, true),
        (api::Repository { repository: 3, ..REPO }, 1, Some(fixtures::HEAD), false, false),
        (REPO, 2, Some(fixtures::HEAD), false, false),
        (REPO, 1, None, false, true),
        (REPO, 1, Some(fixtures::HEAD), true, false),
    ] {
        let mut d = landing_fixture();
        member_landing(&mut d);
        let row = d.landing.rows.get_mut(&61).unwrap();
        row.landing.phase = policy::Phase::Turn { at: Wall::EPOCH };
        let member = row.landing.members.first_mut().unwrap();
        member.combined = Some(policy::Combine::Merge);
        member.landed = landed;
        member.told = told;
        let mut out = Queue::uncapped();
        landing::hinted(&mut d, &api::Hint { repository, change: api::Change::Item(number), key: None }, &mut out);
        assert_eq!(out.pop(), if wake { Some(Request::WakeProcedure { task: 61 }) } else { None });
        assert_eq!(out.pop(), None);
    }
}

#[test]
fn cached_merged_pull_news_wakes_a_landing_after_its_raw_hint() {
    use crate::domain::pull_changed as cache_news;
    use skein_forge::api;
    let mut d = landing_fixture();
    member_landing(&mut d);
    let row = d.landing.rows.get_mut(&61).unwrap();
    row.landing.phase = policy::Phase::Turn { at: Wall::EPOCH };
    let member = row.landing.members.first_mut().unwrap();
    member.combined = Some(policy::Combine::Merge);
    member.landed = Some(fixtures::HEAD);
    let mut hint = Queue::uncapped();
    landing::hinted(&mut d, &api::Hint { repository: REPO, change: api::Change::Item(1), key: None }, &mut hint);
    assert_eq!(hint.pop(), Some(Request::WakeProcedure { task: 61 }));
    let resource = skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Pull(1) };
    let mut pull = fixtures::open_pull();
    pull.state = api::State::Closed;
    // The object can already be closed before merged metadata arrives.
    cache_news(&mut d, &env(), resource.clone(), pull.clone(), &mut Queue::uncapped());
    pull.merged = Some(fixtures::HEAD);
    let mut out = Queue::uncapped();
    cache_news(&mut d, &env(), resource, pull, &mut out);
    let mut woke = false;
    while let Some(request) = out.pop() {
        if request == (Request::WakeProcedure { task: 61 }) {
            woke = true;
        }
    }
    assert!(woke, "the cached merged fact must wake the landing even if the hint ran before it");
}

#[test]
fn landing_deadline_wakes_once_and_an_offered_step_clears_it() {
    let mut d = landing_fixture();
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.wait_landing(&env(), 61, Some(env().wall));
    assert_eq!(d.next_wall_deadline(), Some(env().wall));
    let mut out = Queue::uncapped();
    fire(&mut d, &env(), &mut out);
    let mut wakes = 0_u32;
    while let Some(request) = out.pop() {
        if request == (Request::WakeProcedure { task: 61 }) {
            wakes = wakes.checked_add(1).expect("bounded wake count");
        }
    }
    assert_eq!(wakes, 1);
    assert_eq!(d.next_wall_deadline(), None);
    d.wait_landing(&env(), 61, None);
    d.offered_landing(61);
    assert_eq!(d.next_wall_deadline(), None);
}

#[test]
fn landing_waits_use_the_repositories_hearing_deadline() {
    skein_rows::check(
        [
            ("quiet", (false, 60, 0, false, 5)),
            ("hearing within the stall", (true, 20, 0, false, 20)),
            ("hearing past the stall", (true, 60, 0, false, 60)),
            ("poll is later", (true, 60, 58, false, 5)),
            ("expired", (true, 60, 60, false, 5)),
            ("disabled", (true, 0, 0, false, 5)),
            ("another repository", (true, 60, 0, true, 5)),
        ],
        landing_hearing_row,
    );
}
fn landing_hearing_row((hint, fallback, elapsed, other, delay): (bool, u64, u64, bool, u64)) {
    let mut d = landing_fixture();
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.offered_change(fixtures::CHANGE);
    let mut clock = env();
    clock.limits.client.fallback = Duration::from_secs(fallback);
    if hint {
        fixtures::repository_heard(
            &mut d,
            &clock,
            if other { skein_forge::api::Repository { repository: 3, ..REPO } } else { REPO },
        );
    }
    clock.now = clock.now.saturating_add(Duration::from_secs(elapsed));
    clock.wall = Wall::from_nanos(clock.wall.as_nanos().saturating_add(Duration::from_secs(elapsed).as_nanos()));
    // Age the repository's hint, not the landing's read clock.
    member_landing_at(&mut d, &clock, Box::new([]));
    let expected = Wall::from_nanos(clock.wall.as_nanos().saturating_add(Duration::from_secs(delay).as_nanos()));
    d.wait_landing(&clock, 61, None);
    assert_eq!(d.next_wall_deadline(), Some(expected), "default wait");
    d.offered_landing(61);
    d.wait_landing(&clock, 61, Some(clock.wall));
    assert_eq!(d.next_wall_deadline(), Some(clock.wall), "explicit deadlines are not stretched");
    d.offered_landing(61);
    d.changes.get_mut(&fixtures::CHANGE).expect("change").pull = None;
    let mut out = Queue::uncapped();
    step(
        &mut d,
        &clock,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(temper_engine_domain_forge_landing::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
        &mut out,
    );
    let mut until = None;
    while let Some(request) = out.pop() {
        if let Request::LandingDecision { decision: policy::Decision::Wait { until: found, on }, .. } = request {
            assert_eq!(on, policy::Awaited::Read);
            until = found;
        }
    }
    // A read wait may wake before the hearing deadline at the stall (landing-waits.md, 3).
    let stall = fixtures::wall_after(&clock, clock.limits.change_policy.stall);
    assert_eq!(until, Some(expected.min(stall)), "missing fact wait");
}

pub(crate) fn member_landing(d: &mut Domain) {
    member_landing_with_gates(d, Box::new([]));
}

fn member_landing_with_gates(d: &mut Domain, gates: Box<[policy::GateProof]>) -> Box<[Request]> {
    member_landing_at(d, &env(), gates)
}

fn member_landing_at(d: &mut Domain, clock: &Env<Limits>, gates: Box<[policy::GateProof]>) -> Box<[Request]> {
    let mut row = landing_row(61, policy::Phase::Proving);
    row.landing.members = Box::new([policy::Member {
        round: None,
        unit: 0,
        branch: Box::from(b"temper/1/l61".as_slice()),
        combined: None,
        recorded: false,
        told: false,
        judging: false,
        leave_told: false,
        left: None,
        change: fixtures::CHANGE,
        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
        pull: 1,
        head: Some(fixtures::HEAD),
        base: Some(fixtures::BASE),
        candidate: Some(fixtures::HEAD),
        gates,
        asked: None,
        landed: None,
    }]);

    row.landing.round.pull = Some(2);
    row.landing.round.combined = Some(policy::Combine::Merge);
    let mut out = Queue::uncapped();
    step(d, clock, Event::Landing { row }, &mut out);
    collected(out)
}

fn ready_train_waiter(d: &mut Domain) -> Box<[Request]> {
    outputs(d, Event::Change { row: train_waiter(TRAIN_WAITER) })
}

fn train_waiter(task: u64) -> ChangeRow {
    use temper_engine_domain_forge_change as change;
    let mut waiter = fixtures::opening_row();
    waiter.task = task;
    waiter.change.task = task;
    waiter.change.way = change::Way::Turn;
    waiter.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    waiter.change.ready_since = Some(env().wall);
    waiter.pending = None;
    waiter.pull = Some(3);
    waiter.effect = change::EffectResult::None;
    waiter
}

const TRAIN_WAITER: u64 = 62;

fn active_train() -> Domain {
    let mut d = landing_fixture_with(fixtures::connected_domain());
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d
}

#[test]
fn a_ready_change_reports_the_landing_holding_its_train() {
    use jig_domain_core_vocabulary::waits::{ReportedBound, Unbounded};
    use temper_client_protocol_wire::waits as code;
    const TRAIN_LANDING: u64 = 61; // The landing made by member_landing_with_gates.
    let mut d = active_train();
    ready_train_waiter(&mut d);
    let registered = member_landing_with_gates(&mut d, Box::new([]));
    let mut landed = d.landing.rows.get(&TRAIN_LANDING).expect("held train").clone();
    landed.landing.phase = policy::Phase::Landed;
    landing::save(&mut d, &env(), landed, &mut Queue::uncapped());
    let freed = ready(&mut d);
    assert_eq!(
        wait_report(&registered, TRAIN_WAITER),
        Some(
            [step_wait(
                code::CHANGE_READY,
                env().wall,
                ReportedBound::None(Unbounded::Behind(TRAIN_LANDING)),
                &[wait_thing(code::THING_TASK, TRAIN_LANDING)],
            )]
            .as_slice()
        )
    );
    assert_eq!(
        wait_report(&freed, TRAIN_WAITER),
        Some([step_wait(code::CHANGE_READY, env().wall, ReportedBound::None(Unbounded::NoDeadline), &[],)].as_slice())
    );
}

#[test]
fn a_ready_change_without_landing_room_has_no_deadline() {
    use jig_domain_core_vocabulary::waits::{ReportedBound, Unbounded, WaitKind};
    use temper_client_protocol_wire::waits as code;
    const FIRST_OTHER_LANDING: u64 = 70;
    let mut d = active_train();
    for task in FIRST_OTHER_LANDING..FIRST_OTHER_LANDING.saturating_add(u64::from(LIMITS.landings)) {
        assert!(d.landing.remember(landing_row(task, policy::Phase::Preparing)).is_none());
    }
    ready_train_waiter(&mut d);
    let report = refuse_train_of_waiter(&mut d, FormingRefusal::Landings);
    let mut wait = step_wait(
        code::CHANGE_READY,
        env().wall,
        ReportedBound::None(Unbounded::Behind(FIRST_OTHER_LANDING)),
        &[
            wait_thing(code::THING_LANDINGS, u64::from(LIMITS.landings)),
            wait_thing(code::THING_TASK, FIRST_OTHER_LANDING),
            wait_thing(code::THING_TASK, FIRST_OTHER_LANDING + 1),
            wait_thing(code::THING_TASK, FIRST_OTHER_LANDING + 2),
        ],
    );
    wait.kind = WaitKind::Room;
    assert_eq!(wait_report(&report, TRAIN_WAITER), Some([wait].as_slice()));
}

#[test]
fn a_ready_change_names_the_landing_make_jig_refused() {
    use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
    use temper_client_protocol_wire::waits as code;
    const REFUSED: u64 = 80;
    let retry = advanced_wall(env().wall, LIMITS.queue_window);
    let mut d = active_train();
    let mut waiter = train_waiter(TRAIN_WAITER);
    waiter.change.since = Wall::from_nanos(env().wall.as_nanos() - 1);
    outputs(&mut d, Event::Change { row: waiter });
    let report = refuse_train_of_waiter(
        &mut d,
        FormingRefusal::Jig { number: REFUSED, why: Box::from(b"Live".as_slice()), retry },
    );
    assert_eq!(
        wait_report(&report, TRAIN_WAITER),
        Some(
            [step_wait(
                code::CHANGE_READY,
                env().wall,
                ReportedBound::At { at: advanced_wall(env().wall, LIMITS.waits.step), then: AtBound::Hold },
                &[
                    wait_thing(code::THING_LANDING_MAKE, REFUSED),
                    wait_thing(code::THING_TRAIN_RETRY, retry.as_nanos()),
                ],
            )]
            .as_slice()
        )
    );
}

#[test]
fn a_refused_train_holds_its_waiter_at_the_step_figure_and_release_starts_again() {
    use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
    use temper_client_protocol_wire::waits as code;
    use temper_engine_domain_forge_change::{Cause, State};
    let mut d = active_train();
    let clock = env();
    let since = clock.wall;
    let bound = advanced_wall(since, clock.limits.waits.step);
    ready_train_waiter(&mut d);
    refuse_train_of_waiter(
        &mut d,
        FormingRefusal::Jig {
            number: 40,
            why: Box::from(b"Live".as_slice()),
            retry: advanced_wall(since, LIMITS.queue_window),
        },
    );
    // A new refusal replaces the make and retry, not the original clock.
    let retried = advanced_wall(since, LIMITS.queue_window);
    let next_try = advanced_wall(retried, LIMITS.queue_window);
    let report = refuse_train_at(&mut d, &at_wall(&clock, retried), 41, next_try);
    assert_eq!(
        wait_report(&report, TRAIN_WAITER),
        Some(
            [step_wait(
                code::CHANGE_READY,
                since,
                ReportedBound::At { at: bound, then: AtBound::Hold },
                &[wait_thing(code::THING_LANDING_MAKE, 41), wait_thing(code::THING_TRAIN_RETRY, next_try.as_nanos())],
            )]
            .as_slice()
        ),
    );
    // Consume restored wakes from the landing fixture before reading the next timer.
    fire_at(&mut d, &clock, retried);
    assert_eq!(d.next_wall_deadline(), Some(bound));
    fire_at(&mut d, &clock, Wall::from_nanos(bound.as_nanos() - 1));
    assert!(landing::waiting(&d, d.change(TRAIN_WAITER).unwrap()));
    let held = fire_at(&mut d, &clock, bound);
    let row = d.change(TRAIN_WAITER).unwrap();
    let State::Held { was, hold } = &row.change.state else { panic!("the train's waiter must hold at the figure") };
    assert_eq!((hold.cause, hold.since), (Cause::Stalled, bound));
    assert_eq!(
        hold.words.as_ref(),
        b"no progress at ready for 30 minutes: waiting for landing 41's make, refused by jig; the last answer: Project"
    );
    assert!(matches!(was.as_ref(), State::Ready { .. }));
    assert_eq!(wait_report(&held, TRAIN_WAITER), Some([].as_slice()));
    let (repository, branch) = d.empty_refused_train(&d.waiting_trains()).expect("the last waiter left its train");
    outputs(&mut d, Event::TrainRefusal { repository, branch, cause: None });
    assert!(d.forming_refusal(REPO, b"main").is_none());

    let released = advanced_wall(bound, LIMITS.queue_window);
    let mut out = Queue::uncapped();
    step(&mut d, &at_wall(&clock, released), Event::ReleaseChange { task: TRAIN_WAITER, release: None }, &mut out);
    assert_eq!(d.change(TRAIN_WAITER).unwrap().change.since, released);
    let retry = advanced_wall(released, LIMITS.queue_window);
    let report = refuse_train_at(&mut d, &at_wall(&clock, released), 42, retry);
    let next = advanced_wall(released, LIMITS.waits.step);
    assert_eq!(
        wait_report(&report, TRAIN_WAITER),
        Some(
            [step_wait(
                code::CHANGE_READY,
                released,
                ReportedBound::At { at: next, then: AtBound::Hold },
                &[wait_thing(code::THING_LANDING_MAKE, 42), wait_thing(code::THING_TRAIN_RETRY, retry.as_nanos())],
            )]
            .as_slice()
        ),
    );
}

fn refuse_train_at(d: &mut Domain, clock: &Env<Limits>, number: u64, retry: Wall) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(
        d,
        clock,
        Event::TrainRefusal {
            repository: REPO,
            branch: Box::from(b"main".as_slice()),
            cause: Some(FormingRefusal::Jig { number, why: Box::from(b"Project".as_slice()), retry }),
        },
        &mut out,
    );
    collected(out)
}

fn refuse_train_of_waiter(d: &mut Domain, cause: FormingRefusal) -> Box<[Request]> {
    let row = d.change(TRAIN_WAITER).expect("ready change");
    outputs(d, Event::TrainRefusal { repository: row.repository, branch: row.base.clone(), cause: Some(cause) })
}

fn project_landings(d: &Domain, project: u32, ended: bool) -> LandingsView {
    let clock = env();
    let Some(Document::Landings(view)) = d.document(
        landings_subject(project, ended),
        jig_domain_people::ApplicationScope::Project(project),
        1,
        clock.wall,
        &clock.limits,
    ) else {
        panic!("project landings view")
    };
    view
}

#[test]
fn a_projects_landings_list_shows_both_causes_and_clears_them() {
    const MAKE: u64 = 67;
    const FIRST_HOLDER: u64 = 70;
    const FIRST_IN_STACK: u64 = TRAIN_WAITER + 1;
    let mut d = active_train();
    let repository = adopted();
    let project = repository.project;
    ready_train_waiter(&mut d);
    let mut ahead = train_waiter(FIRST_IN_STACK);
    ahead.priority = 0_i32;
    outputs(&mut d, Event::Change { row: ahead });
    for task in FIRST_HOLDER..FIRST_HOLDER + u64::from(LIMITS.landings) {
        assert!(d.landing.remember(landing_row(task, policy::Phase::Preparing)).is_none());
    }
    let branch = b"main".as_slice();
    let aside = b"release".as_slice();
    let since = env().wall;
    let retry = advanced_wall(since, LIMITS.queue_window);
    let expected_mark =
        Request::Marked { tasks: Box::new([landings_subject(project, false), landings_subject(project, true)]) };
    let jig = FormingRefusal::Jig { number: MAKE, why: Box::from(b"Live".as_slice()), retry };
    let refused = refuse_train_of_waiter(&mut d, jig);
    assert!(refused.contains(&expected_mark), "a stored refusal marks both lists");
    let mut out = Queue::uncapped();
    train_refusal::replace(&mut d, &mut out, REPO, Box::from(aside), Some(FormingRefusal::Landings), retry);
    let view = project_landings(&d, project, false);
    assert_eq!(view.refused_more, 0);
    assert_eq!(
        view.refused.as_ref(),
        &[
            RefusedTrain {
                train: LandingTrain {
                    repository: REPO,
                    owner: repository.owner.clone(),
                    name: repository.name.clone(),
                    branch: Box::from(branch)
                },
                since,
                cause: RefusedTrainCause::Jig { make: MAKE, why: Box::from(b"Live".as_slice()), retry },
                changes: Box::new([FIRST_IN_STACK, TRAIN_WAITER]),
            },
            RefusedTrain {
                train: LandingTrain {
                    repository: REPO,
                    owner: repository.owner,
                    name: repository.name,
                    branch: Box::from(aside)
                },
                since: retry,
                cause: RefusedTrainCause::Landings {
                    landings: LIMITS.landings,
                    holders: Box::new([FIRST_HOLDER, FIRST_HOLDER + 1, FIRST_HOLDER + 2])
                },
                changes: Box::new([]),
            },
        ],
    );
    assert_eq!(project_landings(&d, project, true).refused, view.refused);
    assert!(project_landings(&d, project + 1, false).refused.is_empty());
    let replaced = refuse_train_of_waiter(&mut d, FormingRefusal::Landings);
    assert!(replaced.contains(&expected_mark), "a replaced refusal marks both lists");
    for branch in [branch, aside] {
        let cleared = outputs(&mut d, Event::TrainRefusal { repository: REPO, branch: Box::from(branch), cause: None });
        assert!(cleared.contains(&expected_mark), "a cleared refusal marks both lists");
    }
    assert!(project_landings(&d, project, false).refused.is_empty());
}

#[test]
fn the_landings_list_keeps_only_the_oldest_refusals() {
    const ROWS: u8 = 18; // Two more than landing-forming.md, 3's panel.
    const SHOWN: usize = 16;
    const FIRST: u64 = TRAIN_WAITER;
    const SHOWN_CHANGES: u64 = 8;
    const WAITING: u64 = SHOWN_CHANGES + 1;
    let mut limits = LIMITS;
    limits.changes = u32::try_from(WAITING).unwrap();
    let mut d = domain_with_limits(&limits);
    let mut repo = adopted();
    let mut refusals = skein_lib::List::with_capacity(u32::from(ROWS));
    for branch in 0..ROWS {
        refusals
            .push(TrainRefusal {
                branch: Box::new([b'a' + branch]),
                since: Wall::from_nanos(u64::from(ROWS - branch)),
                cause: FormingRefusal::Landings,
            })
            .unwrap();
    }
    repo.refusals = refusals.into_boxed();
    let project = repo.project;
    outputs(&mut d, Event::Restore { record: Stored::Repository(repo) });
    for task in FIRST..FIRST + WAITING {
        let mut waiter = train_waiter(task);
        waiter.base = Box::from(b"r".as_slice());
        d.changes.insert(task, waiter).unwrap();
    }
    let view = project_landings(&d, project, false);
    assert_eq!(view.refused.len(), SHOWN);
    assert_eq!(view.refused_more, 2);
    for (row, branch) in view.refused.iter().zip((b'c'..=b'r').rev()) {
        assert_eq!(row.train.branch.as_ref(), &[branch]);
    }
    let changes = &view.refused.first().unwrap().changes;
    assert_eq!(u64::try_from(changes.len()).unwrap(), SHOWN_CHANGES);
    for (change, expected) in changes.iter().zip(FIRST..FIRST + SHOWN_CHANGES) {
        assert_eq!(*change, expected);
    }
}

#[test]
fn a_ready_change_joined_during_its_gather_keeps_its_landing_at_the_same_head() {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_change as change;
    let mut d = landing_fixture_with(fixtures::connected_domain());
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    row.change.ready_since = Some(env().wall);
    fixtures::step_change(&mut d);
    assert!(!d.steps.is_empty(), "the change gather is in flight before joining");
    member_landing(&mut d);
    assert_eq!(d.landing_of(fixtures::CHANGE), Some(61));
    let mut finished: Box<[Request]> = Box::new([]);
    for answer in [
        Answer::Commit(fixtures::HEAD),
        Answer::Commit(fixtures::BASE),
        Answer::Pull(fixtures::open_pull()),
        fixtures::checks(skein_forge::api::Check::Passed),
        Answer::Commits { commits: Box::new([]), more: false },
        Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
    ] {
        finished = fixtures::answer_next(&mut d, Ok(answer));
    }
    let mut decided = false;
    for request in &finished {
        if let Request::ChangeDecision { .. } = request {
            decided = true;
        }
    }
    assert!(decided, "{finished:?}");
    assert!(d.steps.is_empty(), "all gather reads answered");
    let row = d.change(fixtures::CHANGE).unwrap();
    assert_eq!(row.change.state, change::State::Ready { head: fixtures::HEAD, ready_since: env().wall });
    assert_eq!(d.landing_of(row.task), Some(61));
    let members = &d.landing(61).unwrap().landing.members;
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].change, fixtures::CHANGE);
    assert_eq!(members[0].left, None);
}

fn owner_turn_pull(d: &mut Domain, task: u64) -> skein_forge::api::Pull {
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
            },
            bound: Duration::from_millis(7_200_000)
        }
    ));
    member_landing(d);
    let row = d.landing.rows.get_mut(&task).expect("landing");
    row.landing.phase = policy::Phase::Turn { at: env().wall };
    let member = row.landing.members.get_mut(0).expect("member");
    member.head = Some(fixtures::HEAD);
    member.base = Some(fixtures::BASE);
    member.candidate = Some(fixtures::HEAD);
    row.entries = Box::new([LandingEntry {
        run: None,
        preparation: None,
        base: None,
        entry: 91,
        member: 0,
        gate: 0,
        operation: Operation::Merge,
    }]);
    skein_forge::api::Pull {
        number: row.landing.round.pull.expect("round pull"),
        head: row.landing.round.branch.clone(),
        ..fixtures::open_pull()
    }
}

fn merged_owner(turn: bool) -> (Domain, Box<[Request]>) {
    use skein_forge::api::{Answer, Op, Read, Write};
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut change = fixtures::opening_row();
    change.pull = Some(1);
    change.pending = None;
    change.change.way =
        if turn { temper_engine_domain_forge_change::Way::Turn } else { temper_engine_domain_forge_change::Way::Queue };
    d.changes.insert(fixtures::CHANGE, change).expect("member change");
    let task = if turn { 61 } else { fixtures::CHANGE };
    let pull = if turn { owner_turn_pull(&mut d, task) } else { fixtures::open_pull() };
    let mut entry = held_issue();
    entry.number = 91;
    entry.task = task;
    entry.start = None;
    entry.attempt = None;
    entry.failures = 0;
    entry.effect = skein_forge_client::Effect {
        write: Write::Merge {
            number: pull.number,
            head: fixtures::HEAD,
            how: if turn { skein_forge::api::MergeHow::FastForwardOnly } else { skein_forge::api::MergeHow::Style },
        },
        condition: skein_forge_client::Condition::Merge { base: pull.base.clone() },
    };
    if turn {
        admit_turn_merge(&mut d, entry, &pull.head);
    } else {
        outputs(&mut d, Event::Enqueue { entry });
    }
    outputs(&mut d, Event::Committed { entry: 91 });
    let mut merged = false;
    for _ in 0..8_u32 {
        let (call, op) = fixtures::next_call(&mut d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) if branch == pull.base => Answer::Commit(fixtures::BASE),
            Op::Read(Read::Branch { branch }) if branch == pull.head => Answer::Commit(fixtures::HEAD),
            Op::Read(Read::Items { .. }) => {
                Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }
            }
            Op::Read(Read::Pull { number, ci: false }) if number == pull.number => {
                let mut pull = pull.clone();
                if merged {
                    pull.state = skein_forge::api::State::Closed;
                    pull.merged = Some(fixtures::HEAD);
                }
                Answer::Pull(pull)
            }
            Op::Write(Write::Merge { head, .. }) => {
                assert_eq!(head, fixtures::HEAD);
                merged = true;
                Answer::Merged(fixtures::HEAD)
            }
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected merge call: {other:?}"),
        };
        let requests = fixtures::answer(&mut d, call, Ok(answer));
        let mut landed = false;
        for request in &requests {
            if let Request::Save { record: Stored::Landed { .. }, .. } = request {
                landed = true;
            }
        }
        if landed {
            assert!(merged, "outcome follows merge write");
            return (d, requests);
        }
    }
    panic!("merge reaches its write");
}

#[test]
fn a_turn_merge_records_its_members_change_as_the_landed_owner() {
    for turn in [false, true] {
        let (d, requests) = merged_owner(turn);
        assert!(
            requests.contains(&Request::Save {
                read_afresh: None,
                release: None,
                record: Stored::Landed { commit: fixtures::HEAD, task: fixtures::CHANGE },
            }),
            "merge saves the change as owner, turn={turn}: {requests:?}"
        );
        assert_eq!(d.landed.get(&fixtures::HEAD), Some(&fixtures::CHANGE));
        for request in &requests {
            if let Request::Save { record: Stored::Landed { task, .. }, .. } = request {
                assert_ne!(*task, 61, "landing task never owns the commit");
            }
        }
    }
}

#[test]
fn a_turn_merges_landed_owner_survives_rebuild() {
    let (_, requests) = merged_owner(true);
    let mut landed = None;
    for request in &requests {
        if let Request::Save { record: row @ Stored::Landed { .. }, .. } = request {
            landed = Some(row.clone());
        }
    }
    let landed = landed.expect("durable landed owner");
    let mut restarted = landing_fixture();
    outputs(&mut restarted, Event::Restore { record: landed });
    outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut restarted, Event::CatchUp);

    assert_eq!(restarted.landed.get(&fixtures::HEAD), Some(&fixtures::CHANGE));
}
fn admit_member_push(d: &mut Domain, head: skein_forge::api::Commit) {
    let row = d.change(fixtures::CHANGE).expect("member change");
    let name = domain::writes::branch(&env().limits, row.repository, &row.branch).expect("member branch");
    d.heads.insert(name.clone(), BranchHead { name: name.clone(), commit: fixtures::HEAD, owned: true }).unwrap();
    let sender = Sender::Attempt { task: fixtures::CHANGE, attempt: 1 };
    d.admit_push(&env(), &name, Some(fixtures::HEAD), head, sender, &mut Queue::uncapped())
        .expect("the worker's push is admitted before the moved head is read");
}

fn step_departed_change(d: &mut Domain, head: [u8; 32], cancelled: bool) -> Box<[Request]> {
    use skein_forge::api::{Answer, Op, Read};
    let mut event = fixtures::change_step();
    if let Event::StepChange { heard, .. } = &mut event {
        heard.cancelled = cancelled;
    }
    let mut requests = outputs(d, event);
    for _ in 0..20_u32 {
        for request in &requests {
            if let Request::ChangeDecision { .. } = request {
                return requests;
            }
        }
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { head })
            }
            Op::Read(Read::Pull { number, .. }) => {
                let mut pull = fixtures::open_pull();
                pull.number = number;
                pull.commit = head;
                Answer::Pull(pull)
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Checks { .. }) => fixtures::checks(skein_forge::api::Check::Passed),
            Op::Read(Read::Compare { before, after }) => {
                assert_eq!((before, after), (fixtures::HEAD, head), "merge-base hint for the admitted push");
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, changed: 0, files: Box::new([]) }
            }
            Op::Read(Read::Tree { object, page: 1 }) => {
                assert!([fixtures::HEAD, head].contains(&object), "walk of the admitted push");
                Answer::Tree { entries: Box::new([]), more: false }
            }
            Op::Read(_) | Op::Write(_) => panic!("unexpected departed change read {op:?}"),
        };
        let clock = env();
        let out = fixtures::answer_at(d, &clock, call, Ok(answer));
        requests = collected(fixtures::ordinary_method_probes(d, &clock, out));
    }
    panic!("departed change decides");
}

fn departed_state(why: policy::Leave, since: Wall) -> temper_engine_domain_forge_change::State {
    use temper_engine_domain_forge_change as c;
    match why {
        policy::Leave::Blamed { .. } => c::State::Repairing {
            requested: true,
            why: c::Repair::LandingAt {
                gate: 0,
                candidate: fixtures::HEAD,
                below: Some(c::Below {
                    green: fixtures::BASE,
                    changes: [Some(c::Landed { change: OTHER_CHANGE, pull: 1 }), None, None, None],
                    by_test: false,
                    top: true,
                }),
            },
        },
        policy::Leave::TemperDir { .. } => {
            c::State::Repairing { requested: false, why: c::Repair::TemperDir { head: fixtures::HEAD } }
        }
        policy::Leave::Failed { .. } => c::State::Repairing {
            requested: true,
            why: c::Repair::LandingAt { gate: 0, candidate: fixtures::HEAD, below: None },
        },
        policy::Leave::Conflict => c::State::Resolving { requested: true, base: fixtures::BASE },
        policy::Leave::Refused { .. } => c::State::Repairing { requested: true, why: c::Repair::Gate(9) },
        policy::Leave::HeadMoved { head } => c::State::Gating { head, asked: Box::new([9]) },
        policy::Leave::Cancelled => c::State::Ended,
        policy::Leave::Held
        | policy::Leave::EarlierConflict
        | policy::Leave::Unit { .. }
        | policy::Leave::Dependency { .. } => c::State::Ready { head: fixtures::HEAD, ready_since: since },
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the scripted steps cover each kind of leave together")]
fn every_leave_drops_the_link_and_the_change_takes_its_next_step() {
    use temper_engine_domain_forge_change as c;
    const NEW: [u8; 32] = [19; 32];
    let since = Wall::from_nanos(1);
    for (why, judging) in [
        (policy::Leave::Blamed { gate: 0, run: 7, red: fixtures::HEAD, green: fixtures::BASE }, false),
        (policy::Leave::Failed { gate: 0, run: 7 }, false),
        (policy::Leave::Conflict, false),
        (policy::Leave::Conflict, true),
        (policy::Leave::EarlierConflict, false),
        (policy::Leave::HeadMoved { head: NEW }, false),
        (policy::Leave::Cancelled, false),
        (policy::Leave::Held, false),
        (policy::Leave::Refused { gate: 9 }, true),
        (policy::Leave::Unit { change: OTHER_CHANGE }, false),
        (policy::Leave::Dependency { change: OTHER_CHANGE }, false),
    ] {
        let (mut d, _, run) = clocked_gate();
        let row = d.changes.get_mut(&fixtures::CHANGE).unwrap();
        row.pending = None;
        row.effect = c::EffectResult::None;
        row.change.state = c::State::Ready { head: fixtures::HEAD, ready_since: since };
        row.change.way = c::Way::Turn;
        row.change.ready_since = Some(since);
        if why == (policy::Leave::HeadMoved { head: NEW }) || why == (policy::Leave::Refused { gate: 9 }) {
            row.change.gates = Box::new([c::Gate {
                number: 9,
                kind: c::GateKind::Agent,
                blocking: true,
                freshness: c::Freshness::Exact,
                eager: false,
            }]);
        }
        if why == (policy::Leave::Refused { gate: 9 }) {
            row.verdicts =
                Box::new([c::GateReport { revision: 0, number: 9, head: fixtures::HEAD, status: c::Status::Failed }]);
        }
        if judging {
            row.change.state = c::State::Judging {
                head: fixtures::HEAD,
                ready_since: since,
                asked: Box::new([9]),
                target: c::Judgement {
                    rule_paths: None,
                    landing: 61,
                    round: 0,
                    pull: 2,
                    branch: b"prefix".as_slice().into(),
                    base: b"main".as_slice().into(),
                    prefix: fixtures::HEAD,
                },
            };
        }
        let mut member = 0_u16;
        if let policy::Leave::Blamed { .. } = why {
            let mut green = row.clone();
            green.task = OTHER_CHANGE;
            green.change.task = OTHER_CHANGE;
            outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(green)) });
            let mut landing = d.landing(61).unwrap().clone();
            let mut green = landing.landing.members[0].clone();
            green.change = OTHER_CHANGE;
            green.candidate = Some(fixtures::BASE);
            landing.landing.members[0].unit = 1;
            landing.landing.members = Box::new([green, landing.landing.members[0].clone()]);

            // The fixture starts with a retained prefix; a formed row cannot add it.
            restore_landing(&mut d, landing);
            member = 1;
        }
        let mut landing = d.landing(61).unwrap().clone();
        landing.landing.members[usize::from(member)].left = Some(why);
        landing.landing.members[usize::from(member)].judging = true;
        if let policy::Leave::Blamed { .. } = why {
            landing.landing.round.search = Some(policy::Search { green: 1, red: 2, tests: policy::SearchTests::Whole });
        }
        assert!(d.landing.remember(landing).is_some());
        assert_eq!(step_regate(&mut d, 61, 91, &run), policy::Decision::Leave { member, why });
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(d.landing_of(row.task), None, "{why:?}");
        assert_eq!(row.change.ready_since, Some(since));
        assert!(d.landing(61).unwrap().previous_asks.is_empty(), "no slot written");
        let head = if let policy::Leave::HeadMoved { head } = why {
            admit_member_push(&mut d, head);
            head
        } else {
            fixtures::HEAD
        };
        drop(step_departed_change(&mut d, head, why == policy::Leave::Cancelled));
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.change.state, departed_state(why, since));
        assert!(row.asks.is_empty(), "taken once");
        if why == policy::Leave::EarlierConflict {
            let mut later = row.clone();
            later.task = OTHER_CHANGE;
            later.change.task = OTHER_CHANGE;
            later.change.state = c::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
            later.change.ready_since = Some(env().wall);
            outputs(&mut d, Event::Change { row: later });
            outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
            assert!(d.train_free(REPO, b"main"));
            assert_eq!(d.first_waiting(REPO, b"main", &[], env().wall), Some(fixtures::CHANGE));
        }
    }
}

#[test]
fn ending_a_landing_frees_members_and_keeps_their_queued_results() {
    use temper_engine_domain_forge_change as c;
    for cancelled in [false, true] {
        let (mut d, key, run) = clocked_gate();
        d.landing.flights.remove(&key);
        let mut original = d.change(fixtures::CHANGE).unwrap().clone();
        original.pending = None;
        original.effect = c::EffectResult::None;
        original.change.state = c::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        original.change.way = c::Way::Turn;
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(original.clone())) });
        for task in [OTHER_CHANGE, OTHER_CHANGE + 1] {
            let mut other = original.clone();
            other.task = task;
            other.change.task = task;
            outputs(&mut d, Event::Change { row: other });
        }
        let mut row = d.landing(61).unwrap().clone();
        let mut left = row.landing.members[0].clone();
        left.change = OTHER_CHANGE;
        left.unit = 1;
        left.left = Some(policy::Leave::Conflict);
        left.leave_told = true;
        row.landing.members[0].landed = Some(fixtures::HEAD);
        row.landing.members = Box::new([row.landing.members[0].clone(), left]);
        let task = row.landing.task;
        let round = row.landing.preparation;
        restore_landing(&mut d, row);
        let mut departed = d.change(OTHER_CHANGE).unwrap().clone();
        departed.handed = 1;
        departed.asks =
            Box::new([c::Handed { number: 1, landing: task, round, ask: c::Ask::Resolve { base: fixtures::BASE } }]);
        d.changes.insert(OTHER_CHANGE, departed).unwrap();
        let mut original = d.change(fixtures::CHANGE).unwrap().clone();
        original.handed = 1;
        original.asks =
            Box::new([c::Handed { number: 1, landing: task, round, ask: c::Ask::Landed { prefix: fixtures::HEAD } }]);
        d.changes.insert(fixtures::CHANGE, original).unwrap();
        if cancelled {
            outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
        } else {
            assert_eq!(step_regate(&mut d, 61, 91, &run), policy::Decision::Finish);
        }
        for (task, _) in &d.changes {
            assert_ne!(d.landing_of(*task), Some(61));
        }
        assert!(d.landing(61).unwrap().previous_asks.is_empty());
        assert_eq!(d.change(OTHER_CHANGE).unwrap().asks[0].ask, c::Ask::Resolve { base: fixtures::BASE });
        assert_eq!(d.change(fixtures::CHANGE).unwrap().asks[0].ask, c::Ask::Landed { prefix: fixtures::HEAD });
        let waiting = d.waiting_changes(REPO, b"main");
        assert_eq!(waiting.len(), 1, "handed-over landing results must be consumed before a change can wait again");
        assert_eq!(waiting.first().unwrap().task, OTHER_CHANGE + 1);
        assert_eq!(d.first_waiting(REPO, b"main", &[], env().wall), Some(OTHER_CHANGE + 1));
        drop(step_departed_change(&mut d, fixtures::HEAD, false));
        assert!(
            matches!(d.change(fixtures::CHANGE).unwrap().change.state, c::State::Landed { merge, .. } if merge == fixtures::HEAD)
        );
        assert!(d.change(fixtures::CHANGE).unwrap().asks.is_empty());
    }
}

#[test]
fn cancelling_a_landing_leaves_its_change_live_and_detached() {
    let mut d = landing_fixture();
    member_landing(&mut d);
    let requests = outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
    assert_eq!(d.landing(61).expect("cancelled landing").landing.phase, policy::Phase::Cancelled);
    assert_eq!(d.landing_of(fixtures::CHANGE), None);
    for request in &requests {
        if let Request::Save { record: Stored::Release(row), .. } = request {
            assert_ne!(row.task, fixtures::CHANGE, "member is not cancelled");
        }
    }
}
#[test]
fn cancelling_a_landing_wakes_only_its_own_train_and_its_former_members() {
    use temper_engine_domain_forge_change as change;
    let mut d = across_fixture();
    member_landing(&mut d);
    let member = d.changes.get_mut(&fixtures::CHANGE).expect("member");
    member.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    d.landing.rows.get_mut(&61).expect("landing").landing.members[0].landed = Some(fixtures::HEAD);
    for (task, repository, base) in [
        (53, REPO, b"main".as_slice()),
        (54, REPO, b"goal".as_slice()),
        (OTHER_CHANGE, OTHER_REPOSITORY, b"main".as_slice()),
    ] {
        let mut row = fixtures::opening_row();
        row.task = task;
        row.change.task = task;
        row.repository = repository;
        row.base = base.into();
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    }
    let requests = outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
    assert!(requests.contains(&Request::WakeProcedure { task: fixtures::CHANGE }), "former member wakes");
    assert!(requests.contains(&Request::WakeProcedure { task: 53 }), "own train's waiter wakes");
    assert!(!requests.contains(&Request::WakeProcedure { task: 54 }), "another branch's waiter stays asleep");
    assert!(
        !requests.contains(&Request::WakeProcedure { task: OTHER_CHANGE }),
        "another repository's waiter stays asleep"
    );
}

#[test]
fn cancelling_a_member_retains_its_identity_for_the_rounds_cleanup() {
    let mut d = landing_fixture();
    member_landing(&mut d);
    let requests = outputs(
        &mut d,
        Event::SettleEffects { task: fixtures::CHANGE, root: fixtures::CHANGE, ending: ReleaseEnding::Cancelled },
    );
    let member = &d.landing(61).expect("landing").landing.members[0];
    assert_eq!(member.change, fixtures::CHANGE);
    assert_eq!(member.left, Some(policy::Leave::Cancelled));
    assert!(requests.contains(&Request::WakeProcedure { task: 61 }));
}

const OTHER_CHANGE: u64 = fixtures::CHANGE + 1;
const OTHER_REPOSITORY: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 3 };

fn across_fixture() -> Domain {
    let mut d = landing_fixture();
    let mut repository = adopted();
    repository.provider = OTHER_REPOSITORY;
    repository.name = b"lib".as_slice().into();
    repository.home = false;
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let mut change = fixtures::opening_row();
    change.task = OTHER_CHANGE;
    change.change.task = OTHER_CHANGE;
    change.repository = OTHER_REPOSITORY;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change)) });
    d
}

#[test]
fn a_dependency_closure_is_upstream_first_and_stops_at_a_formed_landing() {
    let mut d = across_fixture();
    let graph = [ChangeDependencies { change: fixtures::CHANGE, pending: Box::new([OTHER_CHANGE]) }];
    assert_eq!(d.joined_changes(5, fixtures::CHANGE, &graph).as_ref(), [OTHER_CHANGE, fixtures::CHANGE]);
    assert_eq!(d.joined_changes(5, OTHER_CHANGE, &graph).as_ref(), [OTHER_CHANGE, fixtures::CHANGE]);
    let mut third = d.changes.get(&fixtures::CHANGE).expect("change").clone();
    third.task = 53;
    third.change.task = 53;
    d.changes.insert(53, third).expect("third change");
    let graph = [
        ChangeDependencies { change: fixtures::CHANGE, pending: Box::new([OTHER_CHANGE]) },
        ChangeDependencies { change: OTHER_CHANGE, pending: Box::new([53]) },
    ];
    assert_eq!(d.joined_changes(5, fixtures::CHANGE, &graph).as_ref(), [53, OTHER_CHANGE, fixtures::CHANGE]);
    assert_eq!(d.landing_admits(5, &[53, fixtures::CHANGE]), Ok(()));
    member_landing(&mut d);
    assert_eq!(d.joined_changes(5, OTHER_CHANGE, &graph).as_ref(), [53, OTHER_CHANGE]);
}

#[test]
fn a_formed_landing_is_sealed_against_ordering() {
    let mut d = across_fixture();
    member_landing(&mut d);
    let key = [7; 32];
    d.landing.rows.get_mut(&61).expect("landing").entries = Box::new([LandingEntry {
        run: None,
        preparation: None,
        base: None,
        entry: 91,
        member: 0,
        gate: 0,
        operation: Operation::Dispatch,
    }]);
    d.landing.results.insert((61, 0, 0, 1), (policy::Status::Pending, false)).expect("result room");
    d.landing.keys.insert((61, 0, 0), (fixtures::HEAD, None, key)).expect("key room");
    d.landing.keys.insert((62, 0, 0), (fixtures::HEAD, None, key)).expect("other landing key room");
    d.landing.results.insert((61, 0, 0, 5), (policy::Status::Passed, false)).expect("merge result room");
    let before = d.landing(61).expect("formed landing").clone();
    outputs(&mut d, Event::OrderLanding { task: 61, changes: Box::new([OTHER_CHANGE, fixtures::CHANGE]) });
    assert_eq!(d.landing(61), Some(&before));
    assert_eq!(d.landing_of(OTHER_CHANGE), None);
    assert_eq!(d.landing.results.get(&(61, 0, 0, 1)), Some(&(policy::Status::Pending, false)));
    assert_eq!(d.landing.keys.get(&(61, 0, 0)), Some(&(fixtures::HEAD, None, key)));
    assert_eq!(d.landing.keys.get(&(62, 0, 0)), Some(&(fixtures::HEAD, None, key)));
    assert_eq!(d.landing.results.get(&(61, 0, 0, 5)), Some(&(policy::Status::Passed, false)));
    outputs(&mut d, Event::SettleEffects { task: OTHER_CHANGE, root: OTHER_CHANGE, ending: ReleaseEnding::Cancelled });
    let row = d.landing(61).expect("remaining landing");
    assert_eq!(row.landing.members[0].change, fixtures::CHANGE);
    assert_eq!(row.entries[0].member, 0);
    assert_eq!(d.landing.results.get(&(61, 0, 0, 1)), Some(&(policy::Status::Pending, false)));
    assert_eq!(d.landing.keys.get(&(61, 0, 0)), Some(&(fixtures::HEAD, None, key)));
    assert_eq!(d.landing.keys.get(&(62, 0, 0)), Some(&(fixtures::HEAD, None, key)));
    assert_eq!(d.landing.results.get(&(61, 0, 0, 5)), Some(&(policy::Status::Passed, false)));
}

#[test]
fn project_tiers_require_a_nonempty_explicit_branch_only() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_tiers::{Format, Settings, Suspects};
    for (follows, expected) in [
        (Follows::Landing, true),
        (Follows::Goals, true),
        (Follows::Branch(Box::new([])), false),
        (Follows::Branch(b"release/next".as_slice().into()), true),
    ] {
        let mut d = domain();
        assert_eq!(
            d.project_landing(
                5,
                Way::Queue,
                Box::new([RepositoryGates {
                    repository: REPO,
                    gates: Box::new([]),
                    tiers: Box::new([Tier {
                        name: b"g".as_slice().into(),
                        workflow: b"g.yml".as_slice().into(),
                        ignored: Box::new([]),
                        artifact: b"report".as_slice().into(),
                        format: Format::Lines,
                        follows,
                        span: None,
                        description: Box::default(),
                    }]),
                }]),
                temper_engine_domain_forge_landing::Project::DEFAULT,
                AfterLanding {
                    wait: temper_engine_domain_forge_change::Wait::Cleared,
                    verdict: Settings { retries: 2, suspects: Suspects::Bisect },
                    bound: Duration::from_secs(7200),
                }
            ),
            expected
        );
    }
}

#[test]
fn committing_a_merge_drops_its_changes_review_facts_and_marks_the_wait_and_panel() {
    use crate::settings::{Asked, Edit, RuleApproval, SizedValue, Value};
    use jig_domain_people::ApplicationScope;
    use skein_forge::api::{MergeHow, Write};
    for (turn, merge) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut d = landing_fixture();
        if turn {
            member_landing(&mut d);
        }
        let repository = adopted();
        let rule = crate::settings::LandingRule {
            sets: Box::new([]),
            pattern: GatePattern {
                segments: Box::new([
                    b"forge".as_slice().into(),
                    repository.host,
                    repository.owner,
                    repository.name,
                    b"branch".as_slice().into(),
                ]),
                last: GateLast::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            gates: Box::new([]),
            approvals: Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]),
        };
        d.keep_settings(
            &env(),
            2,
            None,
            &[Asked {
                kind: 1,
                scope: 0,
                number: 1,
                edit: Edit::Set(SizedValue { value: Value::Rule(rule), size: 128 }),
            }],
            &mut Queue::uncapped(),
        );
        let facts = ReviewFacts {
            size: None,
            head: Some(fixtures::HEAD),
            reviews_complete: true,
            reviewers: Box::new([]),
            unmapped: Box::new([]),
        };
        assert!(d.keep_review_facts(env().wall, fixtures::CHANGE, facts.clone()));
        let mut other = fixtures::opening_row();
        other.task = 52;
        other.change.task = 52;
        d.changes.insert(52, other).expect("unrelated change");
        assert!(d.keep_review_facts(env().wall, 52, facts.clone()));
        let panel = d.panel(fixtures::CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).expect("panel");
        assert_eq!(panel.approvals[0].read, ReviewRead::Complete);
        let mut entry = held_issue();
        entry.number = 91;
        entry.task = if turn { 61 } else { fixtures::CHANGE };
        entry.start = None;
        entry.attempt = None;
        if merge {
            let pull = fixtures::open_pull();
            let (number, how) = if turn {
                let round = &d.landing(61).expect("landing").landing.round;
                (round.pull.expect("round pull"), MergeHow::FastForwardOnly)
            } else {
                (pull.number, MergeHow::Style)
            };
            entry.effect = skein_forge_client::Effect {
                write: Write::Merge { number, head: fixtures::HEAD, how },
                condition: skein_forge_client::Condition::Merge { base: pull.base },
            };
        }
        if turn && merge {
            let branch = d.landing(61).expect("landing").landing.round.branch.clone();
            admit_turn_merge(&mut d, entry, &branch);
        } else {
            outputs(&mut d, Event::Enqueue { entry });
        }
        let requests = outputs(&mut d, Event::Committed { entry: 91 });
        let mark = Request::Marked { tasks: Box::new([APPROVALS_SUBJECT, fixtures::CHANGE]) };
        assert_eq!(requests.contains(&mark), merge, "turn={turn}, merge={merge}: {requests:?}");
        assert_eq!(d.review_facts.get(&fixtures::CHANGE), if merge { None } else { Some(&facts) });
        assert_eq!(d.review_since(fixtures::CHANGE), if merge { None } else { Some(env().wall) });
        let panel = d.panel(fixtures::CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).expect("panel");
        assert_eq!(panel.approvals[0].read, if merge { ReviewRead::Unread } else { ReviewRead::Complete });
        assert_eq!(d.review_facts.get(&52), Some(&facts), "another change keeps its facts");
        assert_eq!(d.review_since(52), Some(env().wall));
        assert!(!outputs(&mut d, Event::Committed { entry: 91 }).contains(&mark), "no repeated drop mark");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one landing world drives both filtered-key bounds through the same read chain"
)]
fn filtered_tree_key_refusals_keep_the_bound_and_measured_usage() {
    use skein_forge::api::{Answer, Op, Read, TreeEntry, TreeEntryKind};
    for (member, entries, path_bytes, configured, needed) in
        [("forge.key_entries", 2, 1024, 2, 3), ("forge.key_path_bytes", 16, 4, 4, 6)]
    {
        let mut d = landing_fixture();
        fixtures::connect(&mut d);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        d.changes.get_mut(&fixtures::CHANGE).unwrap().change.state =
            temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        let after = d.after_landing(5).unwrap();
        assert!(d.project_landing(
            5,
            temper_engine_domain_forge_change::Way::Turn,
            Box::new([RepositoryGates {
                repository: REPO,
                tiers: Box::new([]),
                gates: Box::new([policy::Gate {
                    name: b"gate".as_slice().into(),
                    workflow: b"gate.yml".as_slice().into(),
                    ignored: Box::new([b"dir/skip".as_slice().into()]),
                    blocking: true,
                    base: false,
                    report: None,
                }])
            }]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            after
        ));
        member_landing_with_gates(
            &mut d,
            Box::new([policy::GateProof { proof: policy::Proof::Unkeyed, posted: policy::Posted::Nothing, faults: 0 }]),
        );
        let mut env = env();
        env.limits.key_entries = entries;
        env.limits.key_path_bytes = path_bytes;
        let mut out = Queue::uncapped();
        step(
            &mut d,
            &env,
            Event::StepLanding {
                task: 61,
                entry: 91,
                heard: LandingHeard {
                    job: None,
                    outcomes: Box::new([]),
                    dependencies: Box::new([]),
                    held: Box::new([]),
                    ended: Box::new([]),
                    failure: Box::new([]),
                    preparation: Some(temper_engine_domain_forge_landing::Preparation::Idle),
                    released: false,
                    cancelled: false,
                    kept: Box::new([]),
                },
            },
            &mut out,
        );
        assert!(!d.landing.pending.is_empty(), "initial {out:?}");
        let mut refused = false;
        for _ in 0..10_u32 {
            let (call, op) = fixtures::next_at(&mut d, &env);
            let seen = op.clone();
            let answer = match op {
                Op::Read(Read::Branch { branch }) => {
                    Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
                }
                Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
                Op::Read(Read::Pull { .. }) => Answer::Pull(fixtures::open_pull()),
                Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
                Op::Read(Read::Tree { object, .. }) => {
                    let entries = if object == [9; 32] {
                        Box::new([
                            TreeEntry {
                                name: b"a".as_slice().into(),
                                mode: 0o100_644,
                                kind: TreeEntryKind::Blob,
                                object: [7; 32],
                            },
                            TreeEntry {
                                name: b"b".as_slice().into(),
                                mode: 0o100_644,
                                kind: TreeEntryKind::Blob,
                                object: [8; 32],
                            },
                        ])
                    } else {
                        Box::new([
                            TreeEntry {
                                name: b"dir".as_slice().into(),
                                mode: 0o040_000,
                                kind: TreeEntryKind::Tree,
                                object: [9; 32],
                            },
                            TreeEntry {
                                name: b"x".as_slice().into(),
                                mode: 0o100_644,
                                kind: TreeEntryKind::Blob,
                                object: [7; 32],
                            },
                        ])
                    };
                    Answer::Tree { entries, more: false }
                }
                Op::Read(_) | Op::Write(_) => panic!("unexpected key read {op:?}"),
            };
            let out = fixtures::answer_at(&mut d, &env, call, Ok(answer));
            for request in &out {
                if let Request::ResourceRefused { task: 61, cause, .. } = request {
                    assert_eq!(*cause, RefusalCause::Limit { member, configured, needed });
                    refused = true;
                }
                assert!(!matches!(request, Request::Refused { .. }), "a key bound is not structural: {out:?}");
            }
            assert!(refused || !d.landing.pending.is_empty(), "chain ended after {seen:?}: {out:?}");
            if refused {
                break;
            }
        }
        assert!(refused, "filtered key must name {member}");
    }
}

#[test]
fn waiting_train_order_uses_priority_age_ready_time_and_task() {
    use temper_engine_domain_forge_change as c;
    let mut d = landing_fixture();
    let template = d.change(fixtures::CHANGE).expect("change").clone();
    for (older_priority, later_priority, older, later, now, expected) in [
        (9_i32, 0_i32, 100, 101, 102, OTHER_CHANGE),
        (9_i32, 0_i32, 100, 131, 131, fixtures::CHANGE),
        (0_i32, 0_i32, 100, 101, 102, fixtures::CHANGE),
        (0_i32, 0_i32, 100, 100, 102, fixtures::CHANGE),
    ] {
        for (task, priority, since) in
            [(fixtures::CHANGE, older_priority, older), (OTHER_CHANGE, later_priority, later)]
        {
            let mut row = template.clone();
            row.task = task;
            row.change.task = task;
            row.priority = priority;
            row.change.way = c::Way::Turn;
            row.change.state =
                c::State::Ready { head: fixtures::HEAD, ready_since: Wall::from_nanos(since * 1_000_000_000) };
            row.change.ready_since = Some(Wall::from_nanos(since * 1_000_000_000));
            d.changes.insert(task, row).expect("room");
        }
        let now = Wall::from_nanos(now * 1_000_000_000);
        assert_eq!(d.first_waiting(REPO, b"main", &[], now), Some(expected));
        let other = if expected == fixtures::CHANGE { OTHER_CHANGE } else { fixtures::CHANGE };
        assert_eq!(d.first_waiting(REPO, b"main", &[expected], now), Some(other), "kept tasks are not candidates");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test builds independent hexadecimal input expectations")]
fn dispatch_inputs_add_only_an_opted_in_base_at_the_forges_commit_width() {
    use skein_forge::api::Input;
    let key = [0xab; 32];
    for width in [20, 32] {
        let mut candidate = [0; 32];
        candidate[..width].fill(0xcd);
        let mut base = [0; 32];
        base[..width].fill(0xef);
        let expected = [
            Input { name: b"temper_commit".as_slice().into(), value: b"cd".repeat(width).into_boxed_slice() },
            Input { name: b"temper_key".as_slice().into(), value: b"ab".repeat(32).into_boxed_slice() },
        ];
        for base in [None, Some(base)] {
            for probe in [false, true] {
                let mut expected = expected.to_vec();
                if base.is_some() {
                    expected.push(Input {
                        name: b"temper_base".as_slice().into(),
                        value: b"ef".repeat(width).into_boxed_slice(),
                    });
                }
                if probe {
                    expected.push(Input { name: b"temper_probe".as_slice().into(), value: b"yes".as_slice().into() });
                }
                let inputs = landing::inputs(candidate, key, base, probe);
                assert_eq!(inputs.as_ref(), expected.as_slice());
                assert!(inputs.len() <= skein_forge::api::INPUTS);
            }
        }
    }
}

#[test]
fn a_train_is_held_from_forming_through_a_hold_until_its_landing_ends() {
    let mut d = landing_fixture();
    member_landing(&mut d);
    for (phase, free) in [
        (policy::Phase::Waiting, false),
        (policy::Phase::Preparing, false),
        (policy::Phase::Proving, false),
        (policy::Phase::Proved { at: env().wall }, false),
        (policy::Phase::Turn { at: env().wall }, false),
        (
            policy::Phase::Held {
                was: Box::new(policy::Phase::Preparing),
                why: policy::Hold::Faults { member: 0, gate: 0 },
            },
            false,
        ),
        (policy::Phase::Landed, true),
        (policy::Phase::Cancelled, true),
    ] {
        set_landing_phase(&mut d, 61, phase);
        assert_eq!(d.train_free(REPO, b"main"), free);
        assert!(d.train_free(REPO, b"temper/g1"));
        assert!(d.train_free(OTHER_REPOSITORY, b"main"));
    }
}

#[test]
fn a_landing_uses_its_projects_gate_retry_setting() {
    use temper_engine_domain_forge_change as change;
    const KEY: policy::Key = [7; 32];
    for retries in [0, 3] {
        let mut d = landing_fixture();
        fixtures::connect(&mut d);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
            change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        let after = d.after_landing(5).expect("configured project");
        assert!(d.project_landing(
            5,
            change::Way::Turn,
            Box::new([RepositoryGates {
                repository: REPO,
                gates: Box::new([policy::Gate {
                    name: b"gate".as_slice().into(),
                    workflow: b"gate.yml".as_slice().into(),
                    ignored: Box::new([]),
                    blocking: true,
                    base: false,
                    report: None,
                }]),
                tiers: Box::new([]),
            }]),
            policy::Project { gate_retries: retries, ..policy::Project::DEFAULT },
            after
        ));
        member_landing_with_gates(
            &mut d,
            Box::new([policy::GateProof {
                proof: policy::Proof::Dispatched { key: KEY, try_: 1 },
                posted: policy::Posted::Pending,
                faults: 0,
            }]),
        );
        let row = d.landing.rows.get_mut(&61).expect("landing");
        row.landing.phase = policy::Phase::Proving;
        let member = &mut row.landing.members[0];
        member.head = Some(fixtures::HEAD);
        member.base = Some(fixtures::BASE);
        member.candidate = Some(fixtures::HEAD);
        d.landing.main_keys.insert((REPO, b"gate".as_slice().into()), (fixtures::BASE, KEY)).expect("main key");
        let mut flight = runs::follow();
        flight.outcome = Some(policy::Verdict::Fault(policy::Fault::Lost));
        d.landing
            .flights
            .insert(
                ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: KEY },
                flight,
            )
            .expect("flight");
        let decision = gate_decision(&mut d);
        let expected = if retries == 0 {
            policy::Decision::Hold(policy::Hold::Faults { member: 0, gate: 0 })
        } else {
            policy::Decision::Retry { member: 0, gate: 0, key: KEY, try_: 2 }
        };
        assert_eq!(decision, Some(expected));
    }
}

fn gate_decision(d: &mut Domain) -> Option<policy::Decision> {
    use skein_forge::api::{Answer, Op, Read, TreeEntry, TreeEntryKind};
    let mut out = offer_clocked_gate(d, &env());
    for _ in 0..10_u32 {
        for request in &out {
            if let Request::LandingDecision { decision, .. } = request {
                return Some(*decision);
            }
        }
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Pull { .. }) => Answer::Pull(fixtures::open_pull()),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Tree { object, .. }) => Answer::Tree {
                entries: Box::new([TreeEntry {
                    name: b"src".as_slice().into(),
                    mode: 0o100_644,
                    kind: TreeEntryKind::Blob,
                    object,
                }]),
                more: false,
            },
            Op::Read(_) | Op::Write(_) => panic!("unexpected gather read {op:?}"),
        };
        out = fixtures::answer_at(d, &env(), call, Ok(answer));
    }
    None
}

#[path = "landing/ci_file.rs"]
mod ci_file;

fn connected_member_landing() -> Domain {
    let mut d = landing_fixture();
    fixtures::connect(&mut d);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    member_landing(&mut d);
    d
}

pub(super) fn clocked_gate() -> (Domain, ReceiptKey, skein_forge::api::Run) {
    clocked_gate_with(None)
}

fn clocked_gate_with(ci: Option<&[u8]>) -> (Domain, ReceiptKey, skein_forge::api::Run) {
    use skein_forge::api as a;
    let mut d = clocked_gate_domain(ci);
    let row = d.landing.rows.get_mut(&61).expect("landing");
    row.entries = Box::new([LandingEntry {
        entry: 9,
        member: 0,
        gate: 0,
        operation: Operation::Dispatch,
        preparation: Some(row.landing.preparation),
        base: Some(fixtures::BASE),
        run: None,
    }]);
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    let inputs = Box::new([
        a::Input { name: b"temper_commit".as_slice().into(), value: commit_text(&fixtures::HEAD) },
        a::Input { name: b"temper_key".as_slice().into(), value: commit_text(&[7; 32]) },
    ]);
    outputs(
        &mut d,
        Event::Enqueue {
            entry: skein_forge_client::Entry {
                number: 9,
                task: 61,
                repository: REPO,
                effect: skein_forge_client::Effect {
                    write: a::Write::Dispatch {
                        workflow: b"gate.yml".as_slice().into(),
                        branch: b"temper/1/l61".as_slice().into(),
                        inputs: inputs.clone(),
                    },
                    condition: skein_forge_client::Condition::None,
                },
                start: Some(skein_forge_client::Position {
                    at: Time::from_nanos(10),
                    comment: 0,
                    review: 0,
                    review_page: 1,
                }),
                attempt: Some(skein_forge_client::Attempt {
                    sent: Time::from_nanos(10),
                    deadline: Time::from_nanos(20),
                    wall: Wall::from_nanos(10),
                    expires: Wall::from_nanos(20),
                }),
                failures: 0,
                queued: false,
            },
        },
    );
    d.flights.remove(&(61, 9));
    let key = ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: [7; 32] };
    d.landing.main_keys.insert((REPO, b"gate".as_slice().into()), (fixtures::BASE, key.key)).expect("main key");
    let mut flight = runs::follow();
    flight.inputs = inputs;
    let run = a::Run {
        id: 7,
        number: 8,
        workflow: b"gate.yml".as_slice().into(),
        commit: fixtures::HEAD,
        event: a::Event::Dispatch,
        actor: *d.writers.get(&REPO.forge).expect("writer"),
        state: a::RunState::Waiting,
        conclusion: None,
        url: b"https://forge/run/7".as_slice().into(),
        created: Time::from_nanos(20),
        jobs: Box::new([]),
    };
    d.landing.flights.insert(key.clone(), flight).expect("gate flight");
    (d, key, run)
}

fn clocked_gate_domain(ci: Option<&[u8]>) -> Domain {
    let proof = policy::GateProof {
        proof: policy::Proof::Dispatched { key: [7; 32], try_: 1 },
        posted: policy::Posted::Pending,
        faults: 0,
    };
    if let Some(file) = ci {
        let mut d = ci_file::started(file, 2);
        member_landing_with_gates(&mut d, Box::new([proof]));
        d
    } else {
        let mut d = connected_member_landing();
        let after = d.after_landing(5).expect("project");
        assert!(d.project_landing(
            5,
            temper_engine_domain_forge_change::Way::Turn,
            Box::new([RepositoryGates {
                repository: REPO,
                gates: Box::new([policy::Gate {
                    name: b"gate".as_slice().into(),
                    workflow: b"gate.yml".as_slice().into(),
                    ignored: Box::new([]),
                    blocking: true,
                    base: false,
                    report: None,
                }]),
                tiers: Box::new([])
            }]),
            policy::Project { gate_timeout: Duration::from_secs(5), ..policy::Project::DEFAULT },
            after
        ));
        d.landing.rows.get_mut(&61).expect("landing").landing.members[0].gates = Box::new([proof]);
        d
    }
}

fn poll_clocked_gate(d: &mut Domain, clock: &Env<Limits>, run: &skein_forge::api::Run) -> policy::Decision {
    poll_clocked_gate_with_report(d, clock, run).0
}

fn assert_panel_wait(
    d: &Domain,
    clock: &Env<Limits>,
    task: u64,
    on: LandingWaitFor,
    report: Option<&jig_domain_core_vocabulary::waits::Reported>,
) {
    use jig_domain_core_vocabulary::waits::{Bound, ReportedBound};
    use jig_domain_people::ApplicationScope;
    let project = d.landing(task).unwrap().landing.project;
    let scope = ApplicationScope::Project(project);
    let Some(Document::Landing(panel)) = d.document(task, scope, 1, clock.wall, &clock.limits) else {
        panic!("landing panel")
    };
    let wait = panel.waits.expect("live landing's wait");
    assert_eq!(wait.on, on);
    let (since, bound) = match report {
        Some(report) => {
            let bound = match report.bound {
                ReportedBound::At { at, then } => Bound::At { at, then },
                ReportedBound::None(reason) => Bound::None(reason),
                ReportedBound::Figure(_) => panic!("landing reports have no jig figure"),
            };
            (Some(report.since), Some(bound))
        }
        None => (None, None),
    };
    assert_eq!((wait.since, wait.bound), (since, bound), "timing for {on:?}");
    let Some(Document::Landings(list)) =
        d.document(landings_subject(project, false), scope, 1, clock.wall, &clock.limits)
    else {
        panic!("landings panel")
    };
    for line in &list.landings {
        if line.task == task {
            assert_eq!(line.waits.as_ref(), Some(&wait));
            return;
        }
    }
    panic!("live line missing");
}

fn owned_wait_report(out: &[Request], task: u64) -> Option<Box<[jig_domain_core_vocabulary::waits::Reported]>> {
    match wait_report(out, task) {
        Some(report) => Some(report.into()),
        None => None,
    }
}

fn poll_clocked_gate_with_report(
    d: &mut Domain,
    clock: &Env<Limits>,
    run: &skein_forge::api::Run,
) -> (policy::Decision, Option<Box<[jig_domain_core_vocabulary::waits::Reported]>>) {
    offer_clocked_gate(d, clock);
    finish_clocked_gate(d, clock, run)
}

fn offer_clocked_gate(d: &mut Domain, clock: &Env<Limits>) -> Queue<Request> {
    let mut out = Queue::uncapped();
    step(
        d,
        clock,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
        &mut out,
    );
    out
}

fn finish_clocked_gate(
    d: &mut Domain,
    clock: &Env<Limits>,
    run: &skein_forge::api::Run,
) -> (policy::Decision, Option<Box<[jig_domain_core_vocabulary::waits::Reported]>>) {
    use skein_forge::api::{Answer, Op, Read};
    for _ in 0..20_u32 {
        let (call, op) = fixtures::next_at(d, clock);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Pull { .. }) => Answer::Pull(fixtures::open_pull()),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Runs { .. }) => Answer::Runs { runs: Box::new([run.clone()]), more: false },
            Op::Read(Read::Run { run: id }) => {
                assert_eq!(id, run.id);
                Answer::Run(run.clone())
            }
            Op::Read(_) | Op::Write(_) => panic!("unexpected gate read {op:?}"),
        };
        let answered = collected(fixtures::answer_at(d, clock, call, Ok(answer)));
        for request in &answered {
            if let Request::LandingDecision { decision, .. } = request {
                return (*decision, owned_wait_report(&answered, 61));
            }
        }
    }
    panic!("a gate poll decides");
}

#[test]
fn a_queued_gate_only_expires_after_its_running_time_passes_the_bound() {
    let (mut d, key, mut run) = clocked_gate();
    let mut clock = env();
    clock.limits.change_policy.stall = Duration::from_secs(2);
    for seconds in [100, 110, 120] {
        clock.now = Time::from_nanos(seconds * 1_000_000_000);
        clock.wall = Wall::from_nanos(clock.now.as_nanos());
        assert!(matches!(
            poll_clocked_gate(&mut d, &clock, &run),
            policy::Decision::Wait { on: policy::Awaited::Run { .. }, .. }
        ));
        assert_eq!(d.inspection_landing_bound(61), None, "the gate's clock owns the wait");
        assert_eq!(d.landing.flights.get(&key).unwrap().clock.unwrap().ran(clock.wall), Duration::ZERO);
    }
    run.state = skein_forge::api::RunState::Running;
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    clock.now = Time::from_nanos(125_000_000_000);
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    assert!(
        matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }),
        "the running bound is strict"
    );
    clock.now = Time::from_nanos(125_000_000_001);
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    assert_eq!(
        poll_clocked_gate(&mut d, &clock, &run),
        policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: 8 })
    );
    assert_eq!(d.landing_hold_words(61).unwrap().as_ref(), b"gate gate of org/repo: run 8 running past its bound");
}

#[test]
fn a_gate_only_times_out_for_running_outside_its_forges_outage() {
    use skein_forge::api::RunState;
    // The clocked gate has a five-second timeout. Two seconds run before the outage.
    const BEFORE: Duration = Duration::from_secs(2);
    const REMAINING: Duration = Duration::from_secs(3);
    const OUTAGE: Duration = Duration::from_secs(30);
    const PAST: Duration = Duration::from_nanos(1);
    let (mut d, key, mut run) = clocked_gate();
    let mut clock = fixtures::gather_clock();
    run.state = RunState::Running;
    poll_clocked_gate(&mut d, &clock, &run);
    fixtures::advance(&mut d, &mut clock, BEFORE);
    fixtures::away_and_back(&mut d, &mut clock, OUTAGE);

    let resumed = poll_clocked_gate(&mut d, &clock, &run);
    let counted = d.landing.flights.get(&key).unwrap().clock;
    assert!(
        matches!(resumed, policy::Decision::Wait { on: policy::Awaited::Run { .. }, .. }),
        "{resumed:?}: {counted:?}"
    );
    fixtures::advance(&mut d, &mut clock, REMAINING);
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    fixtures::advance(&mut d, &mut clock, PAST);
    assert_eq!(
        poll_clocked_gate(&mut d, &clock, &run),
        policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: run.number })
    );
}

#[test]
fn a_gate_waiting_past_its_runner_bound_names_the_wait() {
    let (mut d, _, run) = clocked_gate();
    let mut clock = env();
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    clock.now = clock.now.saturating_add(clock.limits.change_policy.runner_wait);
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    assert_eq!(
        poll_clocked_gate(&mut d, &clock, &run),
        policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: 8 })
    );
    assert_eq!(
        d.landing_hold_words(61).unwrap().as_ref(),
        b"gate gate of org/repo: run 8 waiting for a runner past its bound"
    );
}

#[test]
fn a_rebuilt_landing_counts_on_from_its_saved_run_clock() {
    let (mut d, key, mut run) = clocked_gate();
    let mut clock = env();
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    run.state = skein_forge::api::RunState::Running;
    clock.now = clock.now.saturating_add(Duration::from_secs(10));
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    let saved = d.landing.rows.get(&61).unwrap().entries[0].run.unwrap().clock.unwrap();
    assert_eq!(saved, d.landing.flights.get(&key).unwrap().clock.unwrap());
    d.landing.flights.remove(&key);
    landing::rebuild(&mut d);
    assert_eq!(d.landing.flights.get(&key).unwrap().clock, Some(saved));
    assert!(!d.landing.flights.get(&key).unwrap().waiting, "rebuilt flight: {:?}", d.landing.flights.get(&key));
    clock.now = clock.now.saturating_add(Duration::from_secs(6));
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    let decision = poll_clocked_gate(&mut d, &clock, &run);
    assert_eq!(
        decision,
        policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: 8 }),
        "rebuilt flight: {:?}",
        d.landing.flights.get(&key)
    );
}

#[test]
fn a_prepare_result_survives_a_busy_read_before_its_prefix_is_judged() {
    let mut d = connected_member_landing();
    let row = d.landing.rows.get_mut(&61).expect("round");
    row.landing.phase = policy::Phase::Preparing;
    row.landing.round.pull = None;
    row.landing.round.combined = None;
    row.landing.members[0].candidate = None;
    let report = br#"{"combined":[{"member":1,"by":"merge"}],"conflicts":[]}"#;
    let prepared = preparation::outcomes(report, LIMITS.landing_members).expect("prepare report");
    outputs(
        &mut d,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: prepared.clone(),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: report.as_slice().into(),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Busy));
    let row = d.landing.rows.get(&61).expect("waiting round");
    assert_eq!(preparation::outcomes(&row.landing.round.failure, LIMITS.landing_members), Some(prepared));
}

fn preparing_landing() -> Domain {
    let mut d = connected_member_landing();
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    let row = d.landing.rows.get_mut(&61).expect("round");
    row.landing.phase = policy::Phase::Preparing;
    row.landing.round.pull = None;
    row.landing.round.combined = None;
    row.landing.members[0].candidate = None;
    row.landing.members[0].asked = Some(row.landing.preparation);
    d
}

pub(super) fn preparing_heard(preparation: Option<policy::Preparation>) -> LandingHeard {
    LandingHeard {
        job: None,
        outcomes: Box::new([]),
        dependencies: Box::new([]),
        held: Box::new([]),
        ended: Box::new([]),
        failure: Box::new([]),
        preparation,
        released: false,
        cancelled: false,
        kept: Box::new([]),
    }
}

fn read_preparing_member(d: &mut Domain) -> Box<[Request]> {
    use skein_forge::api::Answer;
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
    fixtures::answer_next(d, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::answer_next(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

fn read_absent_prefix(d: &mut Domain) -> Box<[Request]> {
    use skein_forge::api::{Answer, Error, Op, Read};
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/1/l61".as_slice().into() }));
    fixtures::answer(d, call, Err(Error::Missing));
    fixtures::answer_next(
        d,
        Ok(Answer::Commits {
            commits: Box::new([skein_forge::api::CommitMessage {
                time: 0,
                id: fixtures::HEAD,
                parents: Box::new([]),
                message: Box::new([]),
            }]),
            more: false,
        }),
    )
}

#[test]
fn a_start_read_failure_wakes_the_landing_without_a_decision() {
    use skein_forge::api::{Error, Op, Read};
    let mut d = preparing_landing();
    let mut out = Queue::uncapped();
    landing::refresh(&mut d, &env(), &mut out);
    assert_eq!(d.landing.pending.iter().next().expect("start read").1.heard.preparation, None);
    while let Some(request) = out.pop() {
        assert!(!matches!(request, Request::LandingDecision { .. }));
    }
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: fixtures::opening_row().branch }));
    let requests = fixtures::answer(&mut d, call, Err(Error::Missing));
    assert!(requests.contains(&Request::WakeProcedure { task: 61 }));
    for request in requests {
        assert!(!matches!(request, Request::LandingDecision { .. }));
    }
}

#[test]
fn a_start_leaves_a_real_steps_entry_and_absent_preparation_to_decide() {
    let mut d = preparing_landing();
    let heard = preparing_heard(Some(policy::Preparation::Absent));
    outputs(&mut d, Event::StepLanding { task: 61, entry: 91, heard: heard.clone() });
    let mut out = Queue::uncapped();
    landing::refresh(&mut d, &env(), &mut out);
    assert!(out.is_empty(), "the start leaves the pending gather untouched");
    let pending = d.landing.pending.iter().next().expect("real step's gather").1;
    assert_eq!(pending.entry, 91);
    assert_eq!(pending.heard, heard);
    read_preparing_member(&mut d);
    let requests = read_absent_prefix(&mut d);
    assert!(!requests.contains(&Request::WakeProcedure { task: 61 }));
    let mut decision = None;
    for request in requests {
        if let Request::LandingDecision { task, entry, decision: found, .. } = request {
            assert!(decision.is_none(), "one decision for the real step");
            decision = Some((task, entry, found));
        }
    }
    assert_eq!(
        decision,
        Some((61, None, policy::Decision::Prepare { member: 0, head: fixtures::HEAD, main: fixtures::BASE })),
        "the real step decides with its hearing and no outbox effect"
    );
}

#[test]
fn a_prepare_asked_twice_before_a_restart_holds_at_its_next_absence() {
    let mut d = preparing_landing();
    let mut row = d.landing.rows.get(&61).expect("round").clone();
    row.landing.last_prepare = Some(policy::LastPrepare {
        member: 0,
        head: fixtures::HEAD,
        main: fixtures::BASE,
        suffix: Box::new([0]),
        asks: 2,
        again: None,
    });
    assert!(d.landing.remember(row).is_some());
    let heard = preparing_heard(Some(policy::Preparation::Absent));
    outputs(&mut d, Event::StepLanding { task: 61, entry: 91, heard });
    read_preparing_member(&mut d);
    let mut decision = None;
    for request in read_absent_prefix(&mut d) {
        if let Request::LandingDecision { task: 61, decision: found, .. } = request {
            decision = Some(found);
        }
    }
    assert_eq!(decision, Some(policy::Decision::Hold(policy::Hold::Prepare)));
}

#[test]
fn a_start_at_a_stale_round_reads_no_members_prefix() {
    let mut d = preparing_landing();
    d.landing.rows.get_mut(&61).expect("round").landing.round.ending = Some(policy::RoundEnd::Stale);
    let mut out = Queue::uncapped();
    landing::refresh(&mut d, &env(), &mut out);
    let requests = read_preparing_member(&mut d);
    assert!(d.landing.pending.is_empty(), "no prefix read remains at the stale round");
    assert!(requests.contains(&Request::WakeProcedure { task: 61 }));
    for request in requests {
        assert!(!matches!(request, Request::LandingDecision { .. }));
    }
}

#[test]
fn a_hearing_without_preparation_reaches_policy_as_running() {
    let mut d = preparing_landing();
    d.landing.rows.get_mut(&61).expect("round").landing.members[0].asked = None;
    outputs(&mut d, Event::StepLanding { task: 61, entry: 91, heard: preparing_heard(None) });
    read_preparing_member(&mut d);
    let requests = read_absent_prefix(&mut d);
    let mut decision = None;
    for request in &requests {
        if let Request::LandingDecision { task: 61, decision: found, .. } = request {
            decision = Some(*found);
        }
    }
    assert_eq!(
        decision,
        Some(policy::Decision::Wait { until: None, on: policy::Awaited::Prepare }),
        "the policy waits on a running prepare"
    );
    assert_eq!(d.landing.rows.get(&61).expect("waiting round").landing.phase, policy::Phase::Preparing);
    assert!(wait_report(&requests, 61).is_none());
    assert_panel_wait(&d, &env(), 61, LandingWaitFor::Prepare, None);
}

#[test]
fn a_start_read_of_a_cancelled_landing_wakes_instead_of_taking_its_step() {
    let mut d = preparing_landing();
    let mut out = Queue::uncapped();
    set_landing_phase(&mut d, 61, policy::Phase::Cancelled);
    landing::step(&mut d, &env(), 61, 0, preparing_heard(None), &mut out);
    assert_eq!(out.pop(), Some(Request::WakeProcedure { task: 61 }));
    assert!(out.is_empty());
}

#[test]
fn a_busy_landing_read_retries_before_the_hearing_fallback() {
    let mut d = connected_member_landing();
    let mut clock = env();
    clock.limits.client.fallback = Duration::from_secs(300);
    fixtures::repository_heard(&mut d, &clock, REPO);
    let mut out = Queue::uncapped();
    step(
        &mut d,
        &clock,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
        &mut out,
    );
    let owner = *d.landing.pending.iter().next().expect("landing read").0;
    landing::answered(&mut d, &clock, owner, Err(skein_forge::api::Error::Busy), &mut out);
    while let Some(request) = out.pop() {
        assert!(
            !matches!(request, Request::LandingDecision { .. }),
            "busy admission retains the gather rather than waiting for the repository fallback"
        );
    }
    assert!(!landing::read_waiting(&d), "the rejected read yields the current ready pass");
    d.reclaim();
    assert!(landing::read_waiting(&d), "client admission retries without advancing the clock to the fallback");
    assert!(d.is_ready(), "the retained read is immediately runnable after reclamation");
}

/// A successor reads the key's run even after its dispatcher ends (domain/landing-proof.md, 1 and 2).
#[test]
fn a_waiting_landing_reads_and_takes_a_departed_landings_run() {
    use skein_forge::api::{Answer, Op, Read};
    const KEY: policy::Key = [7; 32];
    let mut d = connected_member_landing();
    let after = d.after_landing(5).expect("project");
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([RepositoryGates {
            repository: REPO,
            gates: Box::new([policy::Gate {
                name: b"gate".as_slice().into(),
                workflow: b"gate.yml".as_slice().into(),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }]),
            tiers: Box::new([])
        }]),
        policy::Project::DEFAULT,
        after
    ));
    d.landing.rows.get_mut(&61).expect("dispatcher").landing.members[0].gates = Box::new([policy::GateProof {
        proof: policy::Proof::Keyed { key: KEY },
        posted: policy::Posted::Nothing,
        faults: 0,
    }]);
    let mut successor = d.landing.rows.get(&61).expect("dispatcher").clone();
    successor.landing.task = 62;
    set_landing_phase(&mut d, 61, policy::Phase::Landed);
    assert!(d.landing.remember(successor).is_none());
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    let key = ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: KEY };
    d.landing.main_keys.insert((REPO, b"gate".as_slice().into()), (fixtures::BASE, KEY)).expect("main key");
    let mut flight = runs::follow();
    flight.commit = fixtures::HEAD;
    d.landing.flights.insert(key.clone(), flight).expect("shared flight");
    outputs(
        &mut d,
        Event::StepLanding { task: 62, entry: 91, heard: preparing_heard(Some(policy::Preparation::Idle)) },
    );
    let run = skein_forge::api::Run {
        id: 7,
        number: 8,
        workflow: b"gate.yml".as_slice().into(),
        commit: fixtures::HEAD,
        event: skein_forge::api::Event::Dispatch,
        actor: *d.writers.get(&REPO.forge).expect("writer"),
        state: skein_forge::api::RunState::Completed,
        conclusion: Some(skein_forge::api::Conclusion::Success),
        url: b"https://forge/run/7".as_slice().into(),
        created: Time::from_nanos(20),
        jobs: Box::new([]),
    };
    let mut taken = false;
    for _ in 0..7_u32 {
        let (call, op) = fixtures::next_call(&mut d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Pull { .. }) => Answer::Pull(fixtures::open_pull()),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Runs { commit, .. }) => {
                assert_eq!(commit, fixtures::HEAD);
                Answer::Runs { runs: Box::new([run.clone()]), more: false }
            }
            Op::Read(Read::Run { run: id }) => {
                assert_eq!(id, run.id);
                taken = true;
                Answer::Run(run.clone())
            }
            Op::Read(_) | Op::Write(_) => panic!("unexpected read {op:?}"),
        };
        fixtures::answer(&mut d, call, Ok(answer));
        if taken {
            break;
        }
    }
    assert!(taken, "a waiter follows the shared flight");
    let receipt = d.receipt(&key).expect("receipt shared by key");
    assert!(receipt.passed);
    assert_eq!((receipt.candidate, receipt.run.id), (fixtures::HEAD, run.id));
    assert!(!d.landing.flights.contains_key(&key));
}

#[test]
fn failed_receipt_jobs_keep_ids_attempts_and_bounded_names_in_run_order() {
    use skein_forge::api::{Conclusion, RunJob, RunState};
    let mut jobs = vec![RunJob {
        id: 1,
        attempt: 1,
        name: b"passed".as_slice().into(),
        state: RunState::Completed,
        conclusion: Some(Conclusion::Success),
        steps: 1,
        step: None,
    }];
    for id in 2..20 {
        jobs.push(RunJob {
            id,
            attempt: u32::try_from(id + 1).unwrap(),
            name: vec![b'x'; 257].into_boxed_slice(),
            state: RunState::Completed,
            conclusion: Some(Conclusion::Failure),
            steps: 1,
            step: None,
        });
    }
    let kept = landing::receipt_jobs(&jobs);
    assert_eq!(kept.len(), 16);
    for (index, job) in kept.iter().enumerate() {
        assert_eq!(job.job, u64::try_from(index).unwrap() + 2);
        assert_eq!(job.attempt, u32::try_from(index).unwrap() + 3);
        assert_eq!(job.name.as_ref(), &[b'x'; 256]);
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one failed run preserves repair evidence and probe ids from its single report read"
)]
fn refusing_gate_reports_supply_the_receipt_and_probe_ids() {
    use skein_forge::api::{self, Answer};
    use temper_engine_domain_forge_tiers::{Failures, Format};
    let xml = br#"<testsuite name="skein-lib::suite"><testcase name="fuzzy::a" classname="skein-lib::suite"><failure/></testcase><testcase name="b" classname="skein-lib::suite"><failure/></testcase></testsuite>"#;
    let tests = ReceiptReport::Tests(ReceiptTests {
        tests: Box::new([
            ReceiptTest { key: b"test skein-lib::suite b".as_slice().into(), matched: false },
            ReceiptTest { key: b"test skein-lib::suite fuzzy::a".as_slice().into(), matched: true },
        ]),
        matched: None,
        rest: None,
    });
    let mut lines = skein_lib::List::with_capacity(1024);
    for n in 0..=LIMITS.tiers.failing_tests {
        for part in [b"test binary fuzzy::".as_slice(), skein_lib::Decimal::of(u64::from(n)).as_bytes(), b"\n"] {
            for byte in part {
                lines.push(*byte).unwrap();
            }
        }
    }
    for (format, bytes, truncated, expected, failures, interrupted) in [
        (
            Format::Junit,
            xml.as_slice(),
            false,
            tests,
            Some(Failures::Tests(Box::new([
                b"skein-lib::suite.b".as_slice().into(),
                b"skein-lib::suite.fuzzy::a".as_slice().into(),
            ]))),
            false,
        ),
        (
            Format::Lines,
            b"test binary fuzzy::a\ntest binary b\n".as_slice(),
            false,
            ReceiptReport::Tests(ReceiptTests {
                tests: Box::new([
                    ReceiptTest { key: b"test binary b".as_slice().into(), matched: false },
                    ReceiptTest { key: b"test binary fuzzy::a".as_slice().into(), matched: true },
                ]),
                matched: None,
                rest: None,
            }),
            Some(Failures::Tests(Box::new([
                b"test binary b".as_slice().into(),
                b"test binary fuzzy::a".as_slice().into(),
            ]))),
            false,
        ),
        (
            Format::Lines,
            lines.as_slice(),
            false,
            ReceiptReport::Many { bound: LIMITS.tiers.failing_tests },
            Some(Failures::Many),
            false,
        ),
        (
            Format::Junit,
            b"cut".as_slice(),
            true,
            ReceiptReport::Many { bound: LIMITS.tiers.failing_tests },
            Some(Failures::Many),
            false,
        ),
        (
            Format::Lines,
            b"test binary b\n".as_slice(),
            false,
            ReceiptReport::Tests(ReceiptTests {
                tests: Box::new([ReceiptTest { key: b"test binary b".as_slice().into(), matched: false }]),
                matched: None,
                rest: None,
            }),
            Some(Failures::Tests(Box::new([b"test binary b".as_slice().into()]))),
            true,
        ),
    ] {
        let (mut d, key, mut run) = reporting_failed_gate(format);
        if interrupted {
            // A cancelled run can still show a workflow red beside a job that failed in set-up.
            run.conclusion = Some(api::Conclusion::Cancelled);
            run.jobs = Box::new([
                run.jobs[0].clone(),
                api::RunJob {
                    id: 10,
                    attempt: 1,
                    name: b"lint".as_slice().into(),
                    state: api::RunState::Completed,
                    conclusion: Some(api::Conclusion::Failure),
                    steps: 3,
                    step: Some(api::Step { number: 0, name: b"Set up job".as_slice().into() }),
                },
            ]);
        }
        let mut reads = 0_u32;
        let mut jobs = 0_usize;
        let mut decided = false;
        for _ in 0..12_u32 {
            let (call, op) = fixtures::next_call(&mut d);
            let answer = match op {
                api::Op::Read(api::Read::Branch { branch }) => {
                    Ok(Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD }))
                }
                api::Op::Read(api::Read::Commits { .. }) => Ok(Answer::Commits { commits: Box::new([]), more: false }),
                api::Op::Read(api::Read::Pull { .. }) => Ok(Answer::Pull(fixtures::open_pull())),
                api::Op::Read(api::Read::Reviews { .. }) => {
                    Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false })
                }
                api::Op::Read(api::Read::Runs { .. }) => {
                    Ok(Answer::Runs { runs: Box::new([run.clone()]), more: false })
                }
                api::Op::Read(api::Read::Run { run: id }) => {
                    assert_eq!(id, run.id);
                    Ok(Answer::Run(run.clone()))
                }
                api::Op::Read(api::Read::Artifact { run: id, name, .. }) => {
                    assert_eq!((id, name.as_ref()), (run.id, b"report".as_slice()));
                    assert!(d.receipt(&key).is_none(), "receipt waits for the report");
                    reads += 1;
                    Ok(Answer::File {
                        head: fixtures::HEAD,
                        path: b"report.xml".as_slice().into(),
                        bytes: bytes.into(),
                        truncated,
                    })
                }
                api::Op::Read(api::Read::Job { attempt, .. }) => {
                    assert_eq!(reads, 1, "the report is read before the failed jobs");
                    assert_eq!((attempt.head, attempt.run, attempt.job), (run.commit, run.id, run.jobs[jobs].id));
                    assert!(d.receipt(&key).is_none(), "receipt also waits for the job");
                    jobs += 1;
                    Err(api::Error::Missing)
                }
                api::Op::Read(_) | api::Op::Write(_) => panic!("unexpected failed gate read {op:?}"),
            };
            for request in fixtures::answer(&mut d, call, answer) {
                assert!(!matches!(request, Request::Refused { .. }), "a report read never refuses the landing");
                if let Request::LandingDecision { decision, .. } = request {
                    assert!(reads > 0, "gather decided before reading the failed run report: {decision:?}");
                    assert!(
                        !matches!(decision, policy::Decision::Retry { .. } | policy::Decision::Hold(_)),
                        "a report naming failures keeps the red: {decision:?}"
                    );
                    decided = true;
                }
            }
            if decided {
                break;
            }
        }
        assert!(decided);
        assert_eq!((reads, jobs), (1, run.jobs.len()));
        let receipt = d.receipt(&key).expect("failed receipt");
        assert!(!receipt.passed);
        assert_eq!(receipt.report, expected);
        assert_eq!(receipt.failures, failures, "the same artifact also supplies safe probe ids");
        assert_eq!((receipt.run.id, receipt.base, receipt.jobs[0].job), (run.id, Some(fixtures::BASE), 9));
        assert!(!d.landing.flights.contains_key(&key), "no retry for a refusing report");
    }
}

#[test]
fn a_failed_gate_receipt_keeps_the_labels_and_prefix_match() {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_tiers::Format;
    let slow = Some(Box::<[u8]>::from(b"slow".as_slice()));
    let quick = Some(Box::<[u8]>::from(b"quick".as_slice()));
    for (matched, rest) in [(slow.clone(), quick), (None, None), (slow, None)] {
        let (mut d, key, run) = reporting_failed_gate(Format::Lines);
        let report = d.landing.projects.get_mut(&5).unwrap().1[0].gates[0].report.as_mut().unwrap();
        report.fuzzy = Some(b"slow::".as_slice().into());
        report.matched = matched.clone();
        report.rest = rest.clone();
        unreported::gather_requests(
            &mut d,
            &run,
            Ok(Answer::File {
                head: run.commit,
                path: b"report".as_slice().into(),
                bytes: b"test binary slow::a\ntest binary b\n".as_slice().into(),
                truncated: false,
            }),
        );
        let receipt = d.receipt(&key).expect("failed receipt");
        assert!(!receipt.passed);
        assert_eq!(
            receipt.report,
            ReceiptReport::Tests(ReceiptTests {
                tests: Box::new([
                    ReceiptTest { key: b"test binary b".as_slice().into(), matched: false },
                    ReceiptTest { key: b"test binary slow::a".as_slice().into(), matched: true },
                ]),
                matched,
                rest,
            })
        );
    }
}

fn reporting_failed_gate(
    format: temper_engine_domain_forge_tiers::Format,
) -> (Domain, ReceiptKey, skein_forge::api::Run) {
    let (mut d, key, run) = reporting_gate(format);
    begin_reporting_gate(&mut d, 91);
    (d, key, run)
}

fn reporting_gate(format: temper_engine_domain_forge_tiers::Format) -> (Domain, ReceiptKey, skein_forge::api::Run) {
    use skein_forge::api::{self, Conclusion, RunState};
    const KEY: policy::Key = [7; 32];
    let mut d = connected_member_landing();
    let after = d.after_landing(5).unwrap();
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([RepositoryGates {
            repository: REPO,
            tiers: Box::new([]),
            gates: Box::new([policy::Gate {
                name: b"gate".as_slice().into(),
                workflow: b"gate.yml".as_slice().into(),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: Some(GateReport {
                    artifact: b"report".as_slice().into(),
                    format,
                    fuzzy: Some(b"fuzzy::".as_slice().into()),
                    matched: None,
                    rest: None,
                }),
            }]),
        }]),
        policy::Project::DEFAULT,
        after
    ));
    d.landing.rows.get_mut(&61).unwrap().landing.members[0].gates = Box::new([policy::GateProof {
        proof: policy::Proof::Dispatched { key: KEY, try_: 1 },
        posted: policy::Posted::Pending,
        faults: 0,
    }]);
    d.changes.get_mut(&fixtures::CHANGE).unwrap().change.state =
        temper_engine_domain_forge_change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    let key = ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: KEY };
    d.landing.main_keys.insert((REPO, b"gate".as_slice().into()), (fixtures::BASE, KEY)).unwrap();
    let mut flight = runs::follow();
    flight.task = 61;
    flight.commit = fixtures::HEAD;
    flight.purpose = purpose::EffectPurpose::Landing {
        task: 61,
        member: 0,
        gate: 0,
        operation: 1,
        preparation: d.landing.rows.get(&61).unwrap().landing.preparation,
        attempt: 1,
    }
    .identity()
    .unwrap();
    flight.inputs = landing::inputs(fixtures::HEAD, key.key, None, false);
    let row = d.landing.rows.get_mut(&61).unwrap();
    row.follows = Some(Box::new([saved_dispatch(row, &flight, 0, 1)]));
    d.landing.flights.insert(key.clone(), flight).unwrap();
    let run = api::Run {
        id: 7,
        number: 8,
        workflow: b"gate.yml".as_slice().into(),
        commit: fixtures::HEAD,
        event: api::Event::Dispatch,
        actor: *d.writers.get(&REPO.forge).unwrap(),
        state: RunState::Completed,
        conclusion: Some(Conclusion::Failure),
        url: b"https://forge/run/7".as_slice().into(),
        created: Time::from_nanos(20),
        jobs: Box::new([api::RunJob {
            id: 9,
            attempt: 2,
            name: b"test".as_slice().into(),
            state: RunState::Completed,
            conclusion: Some(Conclusion::Failure),
            steps: 3,
            step: Some(api::Step { number: 1, name: b"tests".as_slice().into() }),
        }]),
    };
    (d, key, run)
}

fn saved_dispatch(row: &LandingRow, flight: &crate::runs::Follow, member: u16, try_number: u16) -> LandingFollow {
    LandingFollow {
        checks: None,
        entry: LandingEntry {
            preparation: Some(row.landing.preparation),
            base: Some(fixtures::BASE),
            entry: flight.entry,
            member,
            gate: 0,
            operation: Operation::Dispatch,
            run: None,
        },
        dispatch: Some(LandingDispatch {
            workflow: flight.workflow.clone(),
            branch: flight.branch.clone(),
            inputs: flight.inputs.clone(),
        }),
        start: flight.start,
        since: flight.since,
        wall: flight.wall,
        try_number,
        failed: false,
        reruns: Box::new([]),
    }
}

fn begin_reporting_gate(d: &mut Domain, entry: u64) {
    outputs(
        d,
        Event::StepLanding {
            task: 61,
            entry,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
}

pub(super) fn regate_landing() -> (Domain, ReceiptKey, skein_forge::api::Run) {
    let (mut d, key, mut run) = clocked_gate();
    d.landing.flights.remove(&key);
    d.entries.remove(&9);
    let row = d.landing.rows.get_mut(&61).unwrap();
    row.entries = Box::new([]);
    row.landing.members[0].gates[0].proof = policy::Proof::Keyed { key: key.key };
    row.landing.members[0].gates[0].posted = policy::Posted::Nothing;
    let receipt = Receipt {
        passed: false,
        run: ReceiptRun { id: 41, number: 42, url: b"https://forge/run/41".as_slice().into() },
        candidate: fixtures::HEAD,
        ended: env().wall,
        base: Some(fixtures::BASE),
        jobs: Box::new([]),
        logs: Box::new([]),
        report: ReceiptReport::Unset,
        failures: None,
    };
    d.landing.receipts.insert(key.clone(), receipt).unwrap();
    d.changes.get_mut(&fixtures::CHANGE).unwrap().regate = Some(Regate { receipt: key.clone(), run: 41, taken: None });
    run.id = 57;
    run.number = 58;
    run.created = env().now.saturating_add(Duration::from_secs(1));
    run.url = b"https://forge/run/57".as_slice().into();
    run.state = skein_forge::api::RunState::Completed;
    run.conclusion = Some(skein_forge::api::Conclusion::Success);
    (d, key, run)
}

pub(super) fn step_regate(d: &mut Domain, task: u64, entry: u64, run: &skein_forge::api::Run) -> policy::Decision {
    step_regate_with_report(d, task, entry, run).0
}

fn step_regate_with_report(
    d: &mut Domain,
    task: u64,
    entry: u64,
    run: &skein_forge::api::Run,
) -> (policy::Decision, Option<Box<[jig_domain_core_vocabulary::waits::Reported]>>) {
    use skein_forge::api::{Answer, Op, Read};
    let mut requests = outputs(
        d,
        Event::StepLanding {
            task,
            entry,
            heard: LandingHeard {
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    );
    for _ in 0..20_u32 {
        for request in &requests {
            if let Request::LandingDecision { decision, .. } = request {
                return (*decision, owned_wait_report(&requests, task));
            }
        }
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Pull { number, .. }) => Answer::Pull(skein_forge::api::Pull {
                number,
                head: match number {
                    2 => b"temper/1/l61".as_slice().into(),
                    3 => b"temper/52".as_slice().into(),
                    4 => b"temper/1/l62".as_slice().into(),
                    _ => fixtures::open_pull().head,
                },
                ..fixtures::open_pull()
            }),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Runs { commit, .. }) => {
                assert_eq!(commit, fixtures::HEAD);
                Answer::Runs { runs: Box::new([run.clone()]), more: false }
            }
            Op::Read(Read::Run { run: id }) => {
                assert_eq!(id, run.id);
                Answer::Run(run.clone())
            }
            Op::Read(Read::Job { attempt, .. }) => {
                assert_eq!((attempt.head, attempt.run), (fixtures::HEAD, run.id));
                requests = fixtures::answer(d, call, Err(skein_forge::api::Error::Missing));
                continue;
            }
            Op::Read(Read::Artifact { run: id, .. }) => {
                assert_eq!(id, run.id);
                Answer::File {
                    head: run.commit,
                    path: b"report".as_slice().into(),
                    bytes: b"test a::t x\n".as_slice().into(),
                    truncated: false,
                }
            }
            Op::Read(_) | Op::Write(_) => panic!("unexpected regate read {op:?}"),
        };
        requests = fixtures::answer(d, call, Ok(answer));
    }
    panic!("regate landing decides");
}

pub(super) fn commit_gate_effect(d: &mut Domain, entry: u64) {
    use skein_forge::api::{Answer, Op, Read};
    outputs(d, Event::Committed { entry });
    for _ in 0..4_u32 {
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Items { .. }) => {
                Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }
            }
            Op::Write(_) => {
                fixtures::answer(d, call, Ok(Answer::Done));
                return;
            }
            Op::Read(_) => panic!("unexpected gate effect read {op:?}"),
        };
        fixtures::answer(d, call, Ok(answer));
    }
    panic!("gate effect written");
}

pub(super) fn dispatch_regate(d: &mut Domain, key: &ReceiptKey, run: &skein_forge::api::Run) {
    assert_eq!(step_regate(d, 61, 91, run), policy::Decision::Dispatch { member: 0, gate: 0, key: key.key, try_: 1 });
    assert_eq!(
        d.entries.get(&91).unwrap().entry.effect.write,
        skein_forge::api::Write::Dispatch {
            workflow: b"gate.yml".as_slice().into(),
            branch: b"temper/1/l61".as_slice().into(),
            inputs: Box::new([
                skein_forge::api::Input {
                    name: b"temper_commit".as_slice().into(),
                    value: commit_text(&fixtures::HEAD)
                },
                skein_forge::api::Input { name: b"temper_key".as_slice().into(), value: commit_text(&key.key) },
            ]),
        }
    );
    assert_eq!(d.receipt(key).unwrap().run.id, 41, "the failed receipt stands until the new run ends");
    commit_gate_effect(d, 91);
    assert_eq!(
        step_regate(d, 61, 92, run),
        policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Pending }
    );
    commit_gate_effect(d, 92);
}

#[test]
fn a_regate_dispatches_at_the_same_candidate_and_replaces_the_failed_receipt_with_a_pass() {
    let (mut d, key, run) = regate_landing();
    dispatch_regate(&mut d, &key, &run);
    assert_eq!(
        step_regate(&mut d, 61, 93, &run),
        policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Ran { passed: true } }
    );
    let receipt = d.receipt(&key).unwrap();
    assert!(receipt.passed);
    assert_eq!((receipt.run.id, receipt.candidate), (57, fixtures::HEAD));
    commit_gate_effect(&mut d, 93);
    assert_eq!(step_regate(&mut d, 61, 94, &run), policy::Decision::Proved);
    assert_eq!(
        d.changes.get(&fixtures::CHANGE).unwrap().regate,
        Some(Regate { receipt: key, run: 41, taken: Some(57) })
    );
}

fn regate_successor(d: &mut Domain, key: &ReceiptKey, regate: Option<Regate>) {
    use temper_engine_domain_forge_change as change;
    let mut change = fixtures::opening_row();
    change.task = 52;
    change.change.task = 52;
    change.change.way = change::Way::Turn;
    change.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    change.branch = b"temper/52".as_slice().into();
    change.pull = Some(3);
    change.pending = None;
    change.effect = change::EffectResult::None;
    change.regate = regate;
    outputs(d, Event::Change { row: change });

    let mut row = landing_row(62, policy::Phase::Proving);
    row.landing.round.branch = b"temper/1/l62".as_slice().into();
    row.landing.round.pull = Some(4);
    row.landing.round.combined = Some(policy::Combine::Merge);
    row.landing.members = Box::new([policy::Member {
        round: None,
        unit: 0,
        branch: row.landing.round.branch.clone(),
        combined: None,
        recorded: false,
        told: false,
        judging: false,
        leave_told: false,
        left: None,
        change: 52,
        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
        pull: 3,
        head: Some(fixtures::HEAD),
        base: Some(fixtures::BASE),
        candidate: Some(fixtures::HEAD),
        gates: Box::new([policy::GateProof {
            proof: policy::Proof::Keyed { key: key.key },
            posted: policy::Posted::Nothing,
            faults: 0,
        }]),
        asked: None,
        landed: None,
    }]);
    outputs(d, Event::Landing { row });
}

#[test]
fn an_owed_regate_dispatches_over_another_landings_receipt() {
    use skein_forge::api::{Conclusion, RunJob, RunState, Step};
    let (mut d, key, mut run) = regate_landing();
    run.conclusion = Some(Conclusion::Failure);
    run.jobs = Box::new([RunJob {
        id: 9,
        attempt: 1,
        name: b"test".as_slice().into(),
        state: RunState::Completed,
        conclusion: Some(Conclusion::Failure),
        steps: 3,
        step: Some(Step { number: 1, name: b"tests".as_slice().into() }),
    }]);
    dispatch_regate(&mut d, &key, &run);
    let repair = step_regate(&mut d, 61, 93, &run);
    assert_eq!(repair, policy::Decision::Leave { member: 0, why: policy::Leave::Failed { gate: 0, run: 58 } });
    assert!(!d.receipt(&key).unwrap().passed);
    assert_eq!(d.receipt(&key).unwrap().run.id, 57);
    outputs(&mut d, Event::SettleEffects { task: 61, root: 61, ending: ReleaseEnding::Cancelled });
    // A different ready change still names the old receipt, not run 57.
    regate_successor(&mut d, &key, Some(Regate { receipt: key.clone(), run: 41, taken: None }));
    assert_eq!(
        step_regate(&mut d, 62, 94, &run),
        policy::Decision::Dispatch { member: 0, gate: 0, key: key.key, try_: 1 }
    );
    assert_eq!(d.changes.get(&52).unwrap().regate.as_ref().unwrap().taken, None);
    assert_eq!(d.receipt(&key).unwrap().run.id, 57);
}

#[test]
fn a_regate_in_flight_is_rebuilt_from_saved_rows_and_followed_without_another_dispatch() {
    let (mut d, key, run) = regate_landing();
    dispatch_regate(&mut d, &key, &run);
    let mut restarted = landing_fixture();
    let (cold, hot) = d.changes.get(&fixtures::CHANGE).unwrap().clone().split();
    outputs(&mut restarted, Event::Restore { record: Stored::ChangeCold(Box::new(cold)) });
    outputs(&mut restarted, Event::Restore { record: Stored::ChangeHot(Box::new(hot)) });
    let (way, gates, _, _, _, settings, _) = d.landing.projects.get(&5).unwrap();
    assert!(restarted.project_landing(5, *way, gates.clone(), *settings, d.after_landing(5).unwrap()));
    outputs(&mut restarted, Event::Restore { record: Stored::Landing(d.landing.rows.get(&61).unwrap().clone()) });
    outputs(
        &mut restarted,
        Event::Restore { record: Stored::Receipt { key: key.clone(), receipt: d.receipt(&key).unwrap().clone() } },
    );
    assert!(!d.entries.contains_key(&91), "the made regate follows from its landing row");
    fixtures::connect(&mut restarted);
    outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut restarted, Event::CatchUp);

    assert!(
        restarted.landing.flights.contains_key(&key),
        "the standing failed receipt does not hide the saved dispatch"
    );
    restarted.landing.main_keys.insert((REPO, b"gate".as_slice().into()), (fixtures::BASE, key.key)).unwrap();
    assert_eq!(
        step_regate(&mut restarted, 61, 93, &run),
        policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Ran { passed: true } }
    );
    assert_eq!(restarted.receipt(&key).unwrap().run.id, 57);
    assert!(restarted.receipt(&key).unwrap().passed);
}

#[test]
fn only_an_owed_regate_matching_the_whole_key_supersedes_it() {
    for mismatch in 0..7_u32 {
        let (mut d, key, run) = regate_landing();
        let regate = d.changes.get_mut(&fixtures::CHANGE).unwrap().regate.as_mut().unwrap();
        match mismatch {
            0 => d.changes.get_mut(&fixtures::CHANGE).unwrap().regate = None,
            1 => regate.taken = Some(57),
            2 => regate.receipt.key = [8; 32],
            3 => regate.receipt.project = 6,
            4 => regate.receipt.repository.repository += 1,
            5 => regate.receipt.check = Check::Gate(b"other".as_slice().into()),
            6 => regate.receipt.check = Check::Tier(b"gate".as_slice().into()),
            _ => unreachable!(),
        }
        assert_eq!(
            step_regate(&mut d, 61, 91, &run),
            policy::Decision::Leave { member: 0, why: policy::Leave::Failed { gate: 0, run: 42 } }
        );
        assert_eq!(d.receipt(&key).unwrap().run.id, 41);
        assert!(!d.landing.flights.contains_key(&key));
    }
}

#[test]
fn a_landing_without_a_regate_waits_for_the_keys_superseding_run_then_reads_its_receipt() {
    use jig_domain_core_vocabulary::waits::{Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
    use temper_client_protocol_wire::waits::{LANDING_RECEIPT, THING_TASK};
    let (mut d, key, mut run) = regate_landing();
    dispatch_regate(&mut d, &key, &run);
    run.state = skein_forge::api::RunState::Running;
    run.conclusion = None;
    // Cancel the member, not its landing: the empty landing finishes and frees
    // the train, but its round's dispatch is still followed for the receipt.
    outputs(
        &mut d,
        Event::SettleEffects { task: fixtures::CHANGE, root: fixtures::CHANGE, ending: ReleaseEnding::Cancelled },
    );
    assert_eq!(step_regate(&mut d, 61, 95, &run), policy::Decision::Leave { member: 0, why: policy::Leave::Cancelled });
    assert_eq!(step_regate(&mut d, 61, 96, &run), policy::Decision::Close);
    commit_gate_effect(&mut d, 96);
    assert!(matches!(
        step_regate(&mut d, 61, 97, &run),
        policy::Decision::Wait { on: policy::Awaited::Run { member: 0, gate: 0 }, .. }
    ));
    assert_eq!(d.landing(61).unwrap().landing.phase, policy::Phase::Landed);
    regate_successor(&mut d, &key, None);
    let (decision, report) = step_regate_with_report(&mut d, 62, 93, &run);
    assert!(matches!(decision, policy::Decision::Wait { on: policy::Awaited::Receipt { .. }, .. }));
    assert_eq!(d.inspection_landing_bound(62), None, "another landing owns the run");
    assert_eq!(
        report.as_deref(),
        Some(
            [Reported {
                kind: WaitKind::Step,
                object: WaitObject::Procedure {
                    step: LANDING_RECEIPT,
                    things: skein_lib::List::from_boxed(Box::new([Thing {
                        what: THING_TASK,
                        number: 61,
                        owner: None
                    }])),
                },
                since: env().wall,
                bound: ReportedBound::None(Unbounded::Behind(61)),
            }]
            .as_slice()
        )
    );
    assert_panel_wait(&d, &env(), 62, LandingWaitFor::Receipt, Some(&report.unwrap()[0]));
    assert_eq!(d.receipt(&key).unwrap().run.id, 41);
    run.state = skein_forge::api::RunState::Completed;
    run.conclusion = Some(skein_forge::api::Conclusion::Success);
    assert_eq!(
        step_regate(&mut d, 62, 94, &run),
        policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Received }
    );
    assert_eq!(d.receipt(&key).unwrap().run.id, 57);
    assert!(d.receipt(&key).unwrap().passed);
}

#[test]
fn the_tops_held_wait_names_its_release() {
    let mut d = landing_fixture();
    assert!(d.landing.remember(landing_row(61, policy::Phase::Waiting)).is_none());
    d.landing.held = true;
    let out = outputs(&mut d, Event::StepLanding { task: 61, entry: 91, heard: preparing_heard(None) });
    let mut decision = None;
    for request in &out {
        if let Request::LandingDecision { decision: found, .. } = request {
            decision = Some(*found);
        }
    }
    assert_eq!(decision, Some(policy::Decision::Wait { until: None, on: policy::Awaited::Release }));
    assert_eq!(d.landing(61).unwrap().waiting, Some(policy::Awaited::Release));
}

fn has_landing_decision(requests: &[Request], expected: policy::Decision) -> bool {
    for request in requests {
        if let Request::LandingDecision { decision, .. } = request
            && *decision == expected
        {
            return true;
        }
    }
    false
}

#[test]
fn unknown_merge_outcomes_read_the_open_pull_ask_again_and_land() {
    use skein_forge::api::{Answer, Error, Op, Read};
    use skein_forge_client::Outcome;
    for outcome in [
        Outcome::Held,
        Outcome::Failed(Error::Timeout),
        Outcome::Failed(Error::Unavailable),
        Outcome::Failed(Error::InvalidAnswer),
    ] {
        let mut d = turn_fixture();
        turn_reviews(&mut d);
        assert!(has_landing_decision(
            &answer_open_round(&mut d),
            policy::Decision::Merge { member: 0, candidate: fixtures::HEAD }
        ));
        assert_eq!(d.landing(61).expect("turn").landing.round.merges, 1);
        // Script the client's terminal answer, including the uncertain-only Held.
        let mut outputs = Queue::uncapped();
        domain::scripted_outcome(&mut d, &env(), 91, 61, outcome, &mut outputs);
        let mut settled = false;
        while let Some(request) = outputs.pop() {
            if let Request::Outcome { entry: 91, account: None, .. } = request {
                settled = true;
            }
        }
        assert!(settled, "the policy owns {outcome:?}");
        assert!(!d.entries.contains_key(&91), "a merge held uncertain is retired, not kept for a person");
        if outcome == Outcome::Held {
            // The unsettled pull and train records each look for the merge.
            // The open pull settles neither, so the turn still reads it itself.
            answer_open_round(&mut d);
            answer_open_round(&mut d);
        }
        turn_reviews_at(&mut d, 92, fixtures::BASE);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Pull { number: 2, ci: false }));
        let requests = fixtures::answer(&mut d, call, Ok(Answer::Pull(open_round_pull(fixtures::BASE))));
        let requests = ordinary_turn_paths(&mut d, requests);
        assert!(
            has_landing_decision(&requests, policy::Decision::Merge { member: 0, candidate: fixtures::HEAD }),
            "{requests:?}"
        );
        assert!(d.entries.contains_key(&92));
        let row = d.landing(61).expect("turn");
        assert_eq!(row.landing.round.merges, 2);
        assert_eq!(row.landing.preparation, 0);
        assert!(matches!(row.landing.phase, policy::Phase::Turn { .. }));
        let requests = turn_reviews_at(&mut d, 93, fixtures::HEAD);
        assert!(
            has_landing_decision(&requests, policy::Decision::Landed { member: 0, prefix: fixtures::HEAD }),
            "{requests:?}"
        );
        assert_eq!(d.landing(61).expect("landed member").landing.members[0].landed, Some(fixtures::HEAD));
    }
}

#[test]
fn a_regate_runner_fault_retries_without_taking_the_measurement() {
    let (mut d, key, mut run) = regate_landing();
    run.conclusion = Some(skein_forge::api::Conclusion::Cancelled);
    dispatch_regate(&mut d, &key, &run);
    assert_eq!(
        step_regate(&mut d, 61, 93, &run),
        policy::Decision::Retry { member: 0, gate: 0, key: key.key, try_: 2 }
    );
    assert_eq!(d.changes.get(&fixtures::CHANGE).unwrap().regate.as_ref().unwrap().taken, None);
    assert_eq!(d.receipt(&key).unwrap().run.id, 41);
}
