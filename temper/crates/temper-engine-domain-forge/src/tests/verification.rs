//! Landing verification stories.
#[path = "verification/switched.rs"]
mod switched;
use super::*;
use crate::tests::fixtures::{CHANGE, HEAD, OPEN, opening_row};
use crate::*;
use jig_domain_contract as contract;
use skein_lib::{Time, Wall};
use temper_engine_domain_forge_tiers as policy;
const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
const PROJECT: u32 = 5;
const SECOND: u64 = 52;
const OLDER_REPAIR: u64 = 53;
const NEWER_REPAIR: u64 = 54;
const TIER_TASK: u64 = 61;
const FIRST: skein_forge::api::Commit = [6; 32];
const LAST: skein_forge::api::Commit = [7; 32];
const REPAIR: skein_forge::api::Commit = [8; 32];
const TIER: &[u8] = b"browser";
const BOUND: Duration = Duration::from_secs(60);
const CLIENT: skein_forge_client::Limits = skein_forge_client::Limits {
    pending: 4,
    calls: 2,
    rate: 100,
    reserve: 0,
    window: Duration::from_secs(10),
    op_bytes: 512,
    answer_bytes: 4096,
    rows: 8,
    inbox: 16,
    read_attempts: 3,
    backoff: Duration::from_secs(1),
    backoff_max: Duration::from_secs(4),
    entries: 8,
    write_attempts: 3,
    lifetime: Duration::from_secs(10),
    clock_margin: Duration::from_secs(1),
    resources: 8,
    repositories: 2,
    poll: Duration::from_secs(5),
    poll_max: Duration::from_secs(30),
    hinted: Duration::from_secs(1),
    slow: Duration::from_secs(40),
    settle: Duration::from_secs(30),
    fallback: Duration::ZERO,
    facts: 16,
};
const LIMITS: Limits = Limits {
    forges: 4,
    repositories: 2,
    tasks: 8,
    holds: 8,
    branch_reds: 64,
    red_key_bytes: 256,
    subscriptions: 8,
    entries: 8,
    named_calls: 16,
    changes: 8,
    issues: 8,
    resources_per_task: 4,
    hook_timeout_max_ms: Limits::STOCK_HOOK_TIMEOUT_MAX_MS,
    live_copies_per_person: settings::LIVE_COPIES_PER_PERSON_DEFAULT,
    role_budget: 10_000,
    paths_per_subscription: 4,
    // forge/host/owner/repository/branch/temper/root/marker-task.
    authority_segments: 8,
    authority_segment_bytes: 64,
    name_bytes: 128,
    output: 80,
    facts: 16,
    adoptions: 2,
    makings: 2,
    applications: 4,
    bindings: 4,
    collaborators: 8,
    landings: 8,
    landing_members: 2,
    rerun_processes: 4,
    landings_kept: 16,
    landings_pending: 64,
    changes_rows: 32,
    changes_landed: 8,
    changes_landed_default: 256,
    gates: 2,
    receipts_per_gate: 4,
    ignored_paths: 4,
    key_entries: 16,
    key_path_bytes: 1024,
    trees_in_flight: 2,
    tiers: TierLimits { tiers: 2, failing_tests: 16, test_id_bytes: 256 },
    judge_projects: 2,
    decided_per_project: 64,
    history_days: 14,
    history_events: 131_072,
    chat_file_bytes: 196_608,
    chat_waiting_files: 2,
    chat_waiting_bytes: 327_680,
    chat_incoming_seconds: 30,
    chat_hand_files: 2,
    chat_hand_bytes: 327_680,
    chat_kept_files: 3,
    chat_kept_bytes: 458_752,
    findings_per_project: 256,
    judge_criteria: 8,
    landing_rules: 4,
    follows: 2,
    dependencies: 4,
    follow_paths: 8,
    follow_queue: 16,
    follow_merge: 8,
    follow_commits: 8,
    follow_files: 32,
    follow_message_bytes: 512,
    follow_skips: 8,
    follow_reason_bytes: 256,
    tree_reads: 2_048,
    tree_bytes: 8_388_608,
    roles: 4,
    setting_proposals: 4,
    setting_history: 4,
    brief_sections: 32,
    brief_bytes: 4096,
    issue_policy: temper_engine_domain_forge_issues::Limits {
        plan_items: 8,
        milestones: 8,
        title_bytes: 128,
        body_bytes: 512,
        comment_bytes: 256,
        interval: Duration::from_secs(5),
    },
    waits: STANDALONE_WAIT_FIGURES,
    change_policy: temper_engine_domain_forge_change::Limits {
        reruns: 1,
        repairs: 3,
        resolutions: 3,
        updates: 3,
        questions: 4,
        tasks: 6,
        stall: Duration::from_secs(30),
        unknown_grace: Duration::from_secs(30),
        runner_wait: Duration::from_secs(240),
        gates: 8,
        clean_heads: 8,
    },
    queue_window: Duration::from_secs(30),
    sitting: SITTING,
    client: CLIENT,
};

fn env() -> Env<Limits> {
    Env { now: Time::from_nanos(100_000_000_000), wall: Wall::from_nanos(100_000_000_000), limits: LIMITS }
}
fn domain() -> Domain {
    Domain::new(
        &LIMITS,
        4,
        Config {
            push: None,
            namespace: Box::from(&b"test"[..]),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 7 }]),
        },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured()[..1],
        false,
    )
    .expect("valid connector")
}
fn configured() -> [Configured; 2] {
    [
        Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number: 1,
            kind: Kind::Forgejo,
            mode: Mode::Owned,
            asked: true,
        },
        Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number: 2,
            kind: Kind::GitHub,
            mode: Mode::Owned,
            asked: true,
        },
    ]
}
fn adopted() -> Repository {
    Repository {
        contexts: Box::new([]),
        landing: b"main".as_slice().into(),
        refusals: Box::default(),
        workflows: Box::default(),
        project: 5,
        home: true,
        provider: REPO,
        host: Box::from(&b"forge.example"[..]),
        owner: Box::from(&b"org"[..]),
        name: Box::from(&b"repo"[..]),
        prefix: Box::from(&b"temper/"[..]),
        role: Role::Owned,
        ci: true,
        checks: Box::new([]),
        kinds: Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: Protection::Absent,
        settings: skein_forge::api::Settings {
            default_branch: Box::from(&b"main"[..]),
            merge: true,
            squash: true,
            rebase: false,
        },
    }
}

fn configured_domain(names: &[(&[u8], Option<&[u8]>)]) -> Domain {
    let mut d = domain();
    let mut out = Queue::uncapped();
    restored(&mut d, &env(), skein_forge_client::RecoveryClock::Monotonic, &mut out);
    read_afresh(&mut d, &env(), &mut out);
    settle_outbox(&mut d, &env(), &mut out);
    configured_tiers(d, names)
}

fn configured_tiers(mut d: Domain, names: &[(&[u8], Option<&[u8]>)]) -> Domain {
    d.repositories.insert(REPO, Box::new(adopted())).expect("adoption");
    let mut tiers = List::uncapped();
    for (name, branch) in names {
        tiers
            .push(Tier {
                name: Box::from(*name),
                workflow: Box::from(b"tier.yml".as_slice()),
                ignored: Box::new([]),
                artifact: Box::from(b"report".as_slice()),
                format: policy::Format::Lines,
                results: None,
                follows: match branch {
                    Some(branch) => Follows::Branch(Box::from(*branch)),
                    None => Follows::Landing,
                },
                span: None,
                description: Box::default(),
            })
            .expect("fixture tiers");
    }
    assert!(d.project_landing(
        PROJECT,
        change::Way::Queue,
        Box::new([RepositoryGates { repository: REPO, gates: Box::new([]), tiers: tiers.into_boxed() }]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: policy::Settings { retries: 2, suspects: policy::Suspects::Bisect },
            bound: BOUND
        }
    ));
    d
}

fn add_change(d: &mut Domain, task: u64, base: &[u8]) {
    let mut row = opening_row();
    row.task = task;
    row.change.task = task;
    row.base = Box::from(base);
    row.pending = None;
    row.change.state = change::State::Landing { head: HEAD };
    d.changes.insert(task, row).expect("fixture change");
}

fn merged(d: &mut Domain, task: u64, commit: skein_forge::api::Commit) -> Queue<Request> {
    let mut out = Queue::uncapped();
    outcome_facts(
        d,
        &env(),
        OPEN,
        task,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(commit), found: false },
        &mut out,
    );
    tests::judge_ready(d, &env(), &mut out);
    out
}

fn verifying() -> Domain {
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, CHANGE, b"main");
    add_change(&mut d, SECOND, b"main");
    merged(&mut d, CHANGE, FIRST);
    merged(&mut d, SECOND, LAST);
    d
}

fn heard(cancelled: bool) -> change::Heard {
    change::Heard {
        delegate_running: false,
        flake: false,
        no_test: false,
        delegate_live: false,
        review_request: None,
        closer_waiting: false,
        start_conflict: None,
        lacking: None,
        spend: None,
        delegate: change::Status::Unknown,
        effect: change::EffectResult::None,
        released: false,
        cancelled,
    }
}

fn advance(d: &mut Domain, task: u64, wall: Wall, cancelled: bool) -> Queue<Request> {
    let mut out = Queue::uncapped();
    let mut environment = env();
    environment.wall = wall;
    step_change(
        d,
        &environment,
        StepInput {
            merge_job: false,
            task,
            entry: OPEN,
            heard: heard(cancelled),
            gates: Box::new([]),
            queue_repair_active: false,
            pending: Box::new([]),
            kept: false,
        },
        &mut out,
    );
    tests::judge_ready(d, &environment, &mut out);
    out
}

fn tier_run(d: &mut Domain, tier: &[u8], number: u64, commits: &[skein_forge::api::Commit]) -> policy::Run {
    let mut landings = List::uncapped();
    for commit in commits {
        landings.push(policy::Landing { commit: *commit, key: *commit }).expect("range");
    }
    let tip = *commits.last().expect("run tip");
    let run = policy::Run {
        number,
        tip,
        key: tip,
        landings: landings.into_boxed(),
        part: policy::Part::Whole,
        faults: 0,
        checks: None,
    };
    d.tiers
        .insert(
            (REPO, Box::from(tier)),
            TierRow {
                whole_run: None,
                whole: None,
                job_reading: None,
                job_observations: Box::new([]),
                many: None,
                posting: None,
                hold: None,
                waiting: Box::new([]),
                unkept: 0,
                observations: Box::new([]),
                repository: REPO,
                tier: Box::from(tier),
                task: None,
                requested: false,
                cancelled: false,
                purpose: None,
                pending: Box::new([]),
                baseline: None,
                branch: TierBranch::Absent,
                probe: None,
                flight: None,
                held: None,
                result: None,
                received: false,
                goals: Box::new([]),
                goal: None,
                started: None,
                record: policy::Record {
                    sequence: number,
                    last_run: None,
                    judged: None,
                    failing: policy::Failures::Tests(Box::new([])),
                    flakes: Box::new([]),
                    run: Some(run.clone()),
                },
            },
        )
        .expect("tier");
    run
}

fn judge(
    d: &mut Domain,
    tier: &[u8],
    number: u64,
    commits: &[skein_forge::api::Commit],
    blames: Box<[policy::Blame]>,
    failing: policy::Failures,
) -> Queue<Request> {
    let run = tier_run(d, tier, number, commits);
    let tip = run.tip;
    let verdict = policy::Verdict { number, tip, key: tip, failing, landings: blames, flakes: Box::new([]) };
    let mut out = Queue::uncapped();
    let row = d.tiers.get_mut(&(REPO, Box::from(tier))).expect("tier");
    row.record = policy::judged(&row.record, &verdict, &policy::Limits { failing_tests: 16, test_id_bytes: 256 });
    verification::judged(d, REPO, tier, &verdict, &run.landings, None, None, &mut out);
    out
}

fn green(d: &mut Domain, number: u64, commits: &[skein_forge::api::Commit]) -> Queue<Request> {
    let run = tier_run(d, TIER, number, commits);
    let row = d.tiers.get_mut(&(REPO, Box::from(TIER))).expect("tier");
    row.task = Some(TIER_TASK);
    row.result = Some(Receipt {
        report: ReceiptReport::Unset,
        base: None,
        jobs: Box::new([]),
        logs: Box::new([]),
        failures: None,
        passed: true,
        run: ReceiptRun { id: number, number, url: Box::new([]) },
        candidate: run.tip,
        ended: env().wall,
    });
    let mut out = Queue::uncapped();
    tiers::step(d, &env(), TIER_TASK, OPEN, TierHeard { released: false, message_bytes: 4096 }, &mut out);
    out
}

fn red(d: &mut Domain) {
    judge(
        d,
        TIER,
        1,
        &[FIRST, LAST],
        Box::new([policy::Blame::Cleared, policy::Blame::Owns(policy::Failures::Many)]),
        policy::Failures::Many,
    );
}

#[test]
fn ends_at_landing_names_a_later_verdict_only_on_a_followed_branch() {
    let mut d = configured_tiers(domain(), &[(TIER, None), (b"release", Some(b"release"))]);
    let mut row = opening_row();
    for (branch, wait, expected) in [
        (b"main".as_slice(), change::Wait::Landed, true),
        (b"release", change::Wait::Landed, true),
        (b"temper/goal", change::Wait::Landed, false),
        (b"main", change::Wait::Cleared, false),
    ] {
        row.base = branch.into();
        row.landing_wait = Some(wait);
        d.changes.insert(row.task, row.clone()).expect("fixture change");
        assert_eq!(d.change_ends_at_landing(row.task), expected, "{branch:?}, {wait:?}");
    }
}

#[test]
fn a_project_ending_at_landing_makes_no_verification_and_finishes_in_its_merge_step() {
    let mut d = configured_domain(&[(TIER, None)]);
    d.landing.projects.get_mut(&PROJECT).unwrap().2.wait = change::Wait::Landed;
    add_change(&mut d, CHANGE, b"main");
    let saved = merged(&mut d, CHANGE, FIRST);
    assert!(d.landing_verification(REPO, &FIRST).is_none());
    for request in &saved {
        if let Request::Save { record: Stored::Verification(_), .. } = request {
            unreachable!("a landing makes no Verification under landed");
        }
    }
    assert_eq!(d.change_verification(CHANGE), change::Verification::Unfollowed);
    let out = advance(&mut d, CHANGE, env().wall, false);
    assert!(contains(
        &out,
        &Request::ChangeDecision {
            task: CHANGE,
            decision: change::Decision::Finish { merge: FIRST },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }
    ));
    assert_eq!(d.change(CHANGE).unwrap().change.state, change::State::Landed { merge: FIRST, since: env().wall });
    for (_, row) in &d.tiers {
        assert_eq!(row.record.sequence, 0, "no tier verdict needed");
    }
}

#[test]
fn merge_saves_verification_with_landed_and_preserves_observation_time() {
    let mut d = configured_domain(&[(TIER, None), (b"release", Some(b"release"))]);
    add_change(&mut d, CHANGE, b"main");
    let out = merged(&mut d, CHANGE, FIRST);
    let expected = Verification {
        repository: REPO,
        commit: FIRST,
        changes: Box::new([CHANGE]),
        tiers: Box::new([TierVerification { tier: Box::from(TIER), verdict: None, repaired: None }]),
    };
    let mut records = List::uncapped();
    for request in &out {
        if let Request::Save { record, .. } = request {
            records.push(record.clone()).expect("saves");
        }
    }
    assert!(records.as_slice().contains(&Stored::Landed { commit: FIRST, task: CHANGE }));
    assert!(records.as_slice().contains(&Stored::Verification(expected)));
    assert_eq!(d.change_verification(CHANGE), change::Verification::Verifying);
    assert_eq!(
        d.change(CHANGE).expect("change").change.state,
        change::State::Landed { merge: FIRST, since: env().wall }
    );
}

#[test]
fn two_landings_in_one_green_run_finish_cleared() {
    let mut d = verifying();
    green(&mut d, 1, &[FIRST, LAST]);
    let mut wakes = Queue::uncapped();
    // The watcher may consume a resume before the bounded change wakes are emitted.
    for _ in 0..=LIMITS.changes {
        resume(&mut d, &env(), &mut wakes);
        if d.procedure_wakes.is_empty() {
            break;
        }
    }
    for (task, commit) in [(CHANGE, FIRST), (SECOND, LAST)] {
        assert!(contains(&wakes, &Request::WakeProcedure { task }));
        let out = advance(&mut d, task, env().wall, false);
        assert!(contains(
            &out,
            &Request::ChangeDecision {
                task,
                decision: change::Decision::Finish { merge: commit },
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }
        ));
        assert_eq!(d.change(task).expect("change").change.state, change::State::Cleared { merge: commit });
    }
}

#[test]
fn blame_reddens_only_the_second_landing() {
    let mut d = verifying();
    red(&mut d);
    advance(&mut d, CHANGE, env().wall, false);
    advance(&mut d, SECOND, env().wall, false);
    assert_eq!(d.change(CHANGE).expect("first").change.state, change::State::Cleared { merge: FIRST });
    assert_eq!(d.change(SECOND).expect("second").change.state, change::State::Red { merge: LAST, since: env().wall });
}

#[test]
fn later_green_repairs_red_without_replacing_its_verdict() {
    let mut d = verifying();
    red(&mut d);
    advance(&mut d, SECOND, env().wall, false);
    green(&mut d, 2, &[REPAIR]);
    advance(&mut d, SECOND, env().wall, false);
    let tier = &d.verifications.get(&(REPO, LAST)).expect("row").tiers[0];
    assert_eq!(tier.repaired, Some(TierRepair { run: 2, tip: REPAIR, by: None }));
    assert_eq!(tier.verdict, Some(TierVerdict { run: 1, blame: policy::Blame::Owns(policy::Failures::Many) }));
    assert_eq!(d.change(SECOND).expect("change").change.state, change::State::Cleared { merge: LAST });
    green(&mut d, 3, &[HEAD]);
    assert_eq!(
        d.verifications.get(&(REPO, LAST)).expect("row").tiers[0].repaired,
        Some(TierRepair { run: 2, tip: REPAIR, by: None })
    );
}

#[test]
fn a_held_red_change_takes_a_repair_verdict_only_after_release() {
    let mut d = verifying();
    red(&mut d);
    let since = env().wall;
    let bound = Wall::from_nanos(since.as_nanos() + LIMITS.waits.step.as_nanos());
    advance(&mut d, SECOND, since, false);
    let name = cancellation_hold(&mut d, SECOND);
    advance(&mut d, SECOND, bound, false);
    assert!(matches!(d.change(SECOND).unwrap().change.state, change::State::Held { .. }));
    assert!(d.holds.contains_key(&name));
    green(&mut d, 2, &[REPAIR]);
    assert_eq!(d.change_verification(SECOND), change::Verification::Cleared);
    advance(&mut d, SECOND, bound, false);
    assert!(matches!(d.change(SECOND).unwrap().change.state, change::State::Held { .. }));
    let released = Wall::from_nanos(bound.as_nanos() + LIMITS.queue_window.as_nanos());
    let mut out = Queue::uncapped();
    step(&mut d, &Env { wall: released, ..env() }, Event::ReleaseChange { task: SECOND, release: None }, &mut out);
    advance(&mut d, SECOND, released, false);
    assert_eq!(d.change(SECOND).unwrap().change.state, change::State::Cleared { merge: LAST });
}

fn repairing_range(older: Option<skein_forge::api::Commit>, newer: Option<skein_forge::api::Commit>) -> Domain {
    let mut d = verifying();
    red(&mut d);
    for (task, commit, repairs) in [(OLDER_REPAIR, REPAIR, older), (NEWER_REPAIR, HEAD, newer)] {
        add_change(&mut d, task, b"main");
        d.changes.get_mut(&task).expect("repair change").repairs = repairs;
        merged(&mut d, task, commit);
    }
    green(&mut d, 2, &[REPAIR, HEAD]);
    d
}

#[test]
fn later_run_attributes_repair_to_the_landing_naming_red() {
    let d = repairing_range(None, Some(LAST));
    assert_eq!(
        d.verifications.get(&(REPO, LAST)).expect("red landing").tiers[0].repaired,
        Some(TierRepair { run: 2, tip: HEAD, by: Some(HEAD) })
    );
}

#[test]
fn later_run_alone_repairs_when_no_change_names_red() {
    let d = repairing_range(None, None);
    assert_eq!(
        d.verifications.get(&(REPO, LAST)).expect("red landing").tiers[0].repaired,
        Some(TierRepair { run: 2, tip: HEAD, by: None })
    );
}

#[test]
fn newest_landing_naming_red_is_its_repairer() {
    let d = repairing_range(Some(LAST), Some(LAST));
    assert_eq!(
        d.verifications.get(&(REPO, LAST)).expect("red landing").tiers[0].repaired,
        Some(TierRepair { run: 2, tip: HEAD, by: Some(HEAD) })
    );
}

#[test]
fn repairer_precedes_newer_landings_that_do_not_name_red() {
    for newer in [None, Some(FIRST)] {
        let d = repairing_range(Some(LAST), newer);
        assert_eq!(
            d.verifications.get(&(REPO, LAST)).expect("red landing").tiers[0].repaired,
            Some(TierRepair { run: 2, tip: HEAD, by: Some(REPAIR) }),
            "newer landing repairs {newer:?}"
        );
    }
}

#[test]
fn no_verdict_at_the_project_bound_finishes_uncleared() {
    let mut d = verifying();
    let deadline = Wall::from_nanos(env().wall.as_nanos() + BOUND.as_nanos());
    let before = Wall::from_nanos(deadline.as_nanos() - 1);
    let out = advance(&mut d, CHANGE, before, false);
    assert!(contains(
        &out,
        &Request::ChangeDecision {
            task: CHANGE,
            decision: change::Decision::Wait { until: Some(deadline) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }
    ));
    d.wait_change(&env(), CHANGE, Some(deadline));
    let mut environment = env();
    environment.wall = deadline;
    let mut out = Queue::uncapped();
    // Restore-stage timers are enabled by the restart script.
    d.restore_phase = RestorePhase::Active;
    fire(&mut d, &environment, &mut out);
    assert!(contains(&out, &Request::WakeProcedure { task: CHANGE }));
    advance(&mut d, CHANGE, deadline, false);
    assert_eq!(d.change(CHANGE).expect("change").change.state, change::State::Uncleared { merge: FIRST });
}

#[test]
fn cancel_while_verifying_finishes_uncleared() {
    let mut d = verifying();
    advance(&mut d, CHANGE, env().wall, true);
    assert_eq!(d.change(CHANGE).expect("change").change.state, change::State::Uncleared { merge: FIRST });
}

#[test]
fn an_unfollowed_goal_branch_finishes_landed_at_once() {
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, CHANGE, b"temper/goal");
    merged(&mut d, CHANGE, FIRST);
    assert!(d.verifications.is_empty());
    assert_eq!(d.change_verification(CHANGE), change::Verification::Unfollowed);
    let out = advance(&mut d, CHANGE, env().wall, false);
    assert!(contains(
        &out,
        &Request::ChangeDecision {
            task: CHANGE,
            decision: change::Decision::Finish { merge: FIRST },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }
    ));
    assert_eq!(
        d.change(CHANGE).expect("change").change.state,
        change::State::Landed { merge: FIRST, since: env().wall }
    );
}

#[test]
fn a_cold_restart_keeps_red_rows_and_changes() {
    let mut before = verifying();
    red(&mut before);
    let row = before.verifications.get(&(REPO, LAST)).expect("verification").clone();
    let change = before.change(SECOND).expect("change").clone();
    let mut d = configured_domain(&[(TIER, None)]);
    d.restore_begin(Wall::EPOCH);
    restore(&mut d, &env(), Stored::Verification(row.clone()), &mut Queue::uncapped());
    restore(&mut d, &env(), Stored::Change(Box::new(change)), &mut Queue::uncapped());
    assert_eq!(d.verifications.get(&(REPO, LAST)), Some(&row));
    assert_eq!(d.change_verification(SECOND), change::Verification::Red);
}

#[test]
fn closing_the_last_change_erases_verification_and_a_late_verdict_only_saves_the_log() {
    let mut d = verifying();
    let mut out = Queue::uncapped();
    end_change(&mut d, &env(), CHANGE, &mut out);
    end_change(&mut d, &env(), SECOND, &mut out);
    assert!(contains(&out, &Request::Erase { key: Key::Verification { repository: REPO, commit: LAST } }));
    assert!(d.verifications.is_empty());
    let out = judge(
        &mut d,
        TIER,
        1,
        &[FIRST, LAST],
        Box::new([policy::Blame::Cleared, policy::Blame::Owns(policy::Failures::Many)]),
        policy::Failures::Many,
    );
    let log = d.landing_log(REPO).unwrap();
    assert_eq!(log.landings[0].tiers[0].verdict, LoggedVerdict::Cleared { run: 1, whole: None });
    assert_eq!(
        log.landings[1].tiers[0].verdict,
        LoggedVerdict::Red { run: 1, whole: None, failing: None, tests: Box::new([]), many: None }
    );
    let mut expected = Queue::uncapped();
    if let Some(subject) = views::changes_mark(&d, REPO) {
        expected.push(Request::Marked { tasks: Box::new(subject) });
    }
    expected.push(Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(log.clone()) });
    let mut out = out;
    while let Some(request) = out.pop() {
        assert_eq!(expected.pop(), Some(request));
    }
    assert!(expected.is_empty());
    assert!(d.procedure_wakes.is_empty());
    assert_eq!(d.change_verification(SECOND), change::Verification::Unfollowed);
}

#[test]
fn a_verdict_waits_for_all_tiers_and_red_takes_precedence() {
    const OTHER: &[u8] = b"fuzzy";
    let mut d = configured_domain(&[(TIER, None), (OTHER, None)]);
    add_change(&mut d, CHANGE, b"main");
    merged(&mut d, CHANGE, FIRST);
    green(&mut d, 1, &[FIRST]);
    assert_eq!(d.change_verification(CHANGE), change::Verification::Verifying);
    assert!(d.procedure_wakes.contains_key(&CHANGE));
    judge(
        &mut d,
        OTHER,
        1,
        &[FIRST],
        Box::new([policy::Blame::Suspect(policy::Failures::Many)]),
        policy::Failures::Many,
    );
    assert_eq!(d.change_verification(CHANGE), change::Verification::Red);
    judge(&mut d, OTHER, 2, &[REPAIR], Box::new([policy::Blame::Cleared]), policy::Failures::Tests(Box::new([])));
    assert_eq!(d.change_verification(CHANGE), change::Verification::Cleared);
}

#[test]
fn a_shared_row_lives_until_its_last_change_closes() {
    let mut d = verifying();
    verification::released(&mut d, SECOND, &mut Queue::uncapped());
    merged(&mut d, SECOND, FIRST);
    let mut out = Queue::uncapped();
    end_change(&mut d, &env(), CHANGE, &mut out);
    assert_eq!(d.verifications.get(&(REPO, FIRST)).expect("shared row").changes.as_ref(), &[SECOND]);
    end_change(&mut d, &env(), SECOND, &mut out);
    assert!(d.verifications.is_empty());
}

#[test]
fn a_replayed_merge_keeps_its_first_verdict_and_clock() {
    let mut d = verifying();
    red(&mut d);
    advance(&mut d, SECOND, env().wall, false);
    let expected = d.verifications.get(&(REPO, LAST)).expect("row").clone();
    let mut environment = env();
    environment.wall = Wall::from_nanos(env().wall.as_nanos() + BOUND.as_nanos());
    let mut out = Queue::uncapped();
    outcome_facts(
        &mut d,
        &environment,
        OPEN,
        SECOND,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(LAST), found: true },
        &mut out,
    );
    tests::judge_ready(&mut d, &environment, &mut out);
    assert_eq!(d.verifications.get(&(REPO, LAST)), Some(&expected));
    assert_eq!(d.change(SECOND).expect("change").change.state, change::State::Red { merge: LAST, since: env().wall });
}

#[test]
fn a_late_red_stays_on_the_tier_after_uncleared_closes() {
    let mut d = verifying();
    advance(&mut d, SECOND, Wall::from_nanos(env().wall.as_nanos() + BOUND.as_nanos()), false);
    end_change(&mut d, &env(), SECOND, &mut Queue::uncapped());
    red(&mut d);
    assert_eq!(d.change(SECOND).expect("closed change").change.state, change::State::Uncleared { merge: LAST });
    assert!(!d.verifications.contains_key(&(REPO, LAST)));
    assert!(!d.procedure_wakes.contains_key(&SECOND));
    assert_eq!(d.tiers.get(&(REPO, Box::from(TIER))).expect("tier").record.failing, policy::Failures::Many);
}

#[test]
fn a_repository_without_tiers_creates_no_row() {
    let mut d = configured_domain(&[]);
    add_change(&mut d, CHANGE, b"main");
    merged(&mut d, CHANGE, FIRST);
    assert!(d.verifications.is_empty());
    assert_eq!(d.change_verification(CHANGE), change::Verification::Unfollowed);
}

#[test]
fn a_tier_follows_its_explicit_branch() {
    let mut d = configured_domain(&[(TIER, Some(b"release"))]);
    add_change(&mut d, CHANGE, b"release");
    merged(&mut d, CHANGE, FIRST);
    assert_eq!(d.change_verification(CHANGE), change::Verification::Verifying);
}

fn contains(out: &Queue<Request>, expected: &Request) -> bool {
    for request in out {
        if request == expected {
            return true;
        }
    }
    false
}

const PULL: u64 = 2;
const CLEANUP: u64 = 91;

fn cancellation_hold(d: &mut Domain, task: u64) -> Name {
    let row = d.changes.get_mut(&task).expect("change");
    row.pull = Some(PULL);
    let name = from_client(
        &skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Branch(row.branch.clone()) },
        &LIMITS,
    )
    .expect("branch name");
    d.holds
        .insert(
            name.clone(),
            Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: name.clone(),
                task,
                writer: None,
                drift: None,
            },
        )
        .expect("hold");
    name
}

fn cancel_effects(d: &mut Domain, task: u64) -> Queue<Request> {
    let mut out = Queue::uncapped();
    step(d, &env(), Event::SettleEffects { task, root: CHANGE, ending: ReleaseEnding::Cancelled }, &mut out);
    no_pull_cancellation(&out);
    out
}

fn cancel_release(d: &mut Domain, task: u64) -> Queue<Request> {
    let mut out = Queue::uncapped();
    step(
        d,
        &env(),
        Event::Release {
            task,
            root: CHANGE,
            ending: ReleaseEnding::Cancelled,
            reason: Some(b"walk done".as_slice().into()),
            entry: CLEANUP,
        },
        &mut out,
    );
    out
}

fn deleted_branch(d: &mut Domain, task: u64, name: &Name) {
    let entry = d.entries.get(&CLEANUP).expect("branch cleanup");
    assert_eq!(
        entry.entry.effect.write,
        skein_forge::api::Write::DeleteBranch { branch: d.changes.get(&task).expect("change").branch.clone() }
    );
    let mut out = Queue::uncapped();
    release_outcome(
        d,
        &env(),
        CLEANUP,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Set, found: false },
        &mut out,
    );
    d.entries.remove(&CLEANUP);
    continue_release(d, &env(), task, CLEANUP + 1, &mut out);
    assert!(contains(&out, &Request::Up(contract::Up::Effects(contract::effects::Up::Released { task }))));
    no_pull_cancellation(&out);
    assert!(!d.holds.contains_key(name));
    assert_eq!(d.landed.get(&LAST), Some(&task));
}

#[test]
fn cancelling_a_red_landing_releases_its_branch_without_touching_its_pull() {
    for held in [false, true] {
        let mut d = verifying();
        red(&mut d);
        advance(&mut d, SECOND, env().wall, false);
        let name = cancellation_hold(&mut d, SECOND);
        if held {
            let bound = Wall::from_nanos(env().wall.as_nanos() + LIMITS.waits.step.as_nanos());
            advance(&mut d, SECOND, bound, false);
            assert!(matches!(d.change(SECOND).unwrap().change.state, change::State::Held { .. }));
        }
        assert!(contains(
            &cancel_effects(&mut d, SECOND),
            &Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: SECOND }))
        ));
        no_pull_cancellation(&cancel_release(&mut d, SECOND));
        deleted_branch(&mut d, SECOND, &name);
        assert_eq!(d.change(SECOND).expect("change").change.state, change::State::Uncleared { merge: LAST });
    }
}

/// A cancelled direct change has no pull: its cleanup deletes its branch and writes nothing else.
#[test]
fn cancelling_a_direct_change_deletes_its_branch_and_touches_no_pull() {
    const CLEANUP_STEPS: u8 = 4; // Allows an extra write and its settlement to be seen.
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, SECOND, b"temper/1/g1");
    let name = cancellation_hold(&mut d, SECOND);
    let row = d.changes.get_mut(&SECOND).expect("change");
    row.direct = true;
    row.pull = None;
    row.change.state = change::State::First { head: HEAD, ready_since: Wall::EPOCH };
    assert!(contains(
        &cancel_effects(&mut d, SECOND),
        &Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: SECOND }))
    ));
    let mut writes = List::uncapped();
    let mut released = false;
    let mut out = cancel_release(&mut d, SECOND);
    for _ in 0..CLEANUP_STEPS {
        for request in &out {
            if let Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: SECOND })) = request {
                released = true;
            }
        }
        let Some(entry) = d.entries.get(&CLEANUP) else { break };
        writes.push(entry.entry.effect.write.clone()).expect("room for test writes");
        out = finish_cleanup(&mut d);
    }
    let branch = d.change(SECOND).expect("change").branch.clone();
    assert_eq!(writes.as_slice(), [skein_forge::api::Write::DeleteBranch { branch }], "the branch alone is written");
    assert!(released, "the cancellation releases");
    assert!(!d.holds.contains_key(&name));
}

fn no_pull_cancellation(out: &Queue<Request>) {
    for request in out {
        if let Request::ReleaseFailed { .. } = request {
            unreachable!("cleanup must release its change: {request:?}");
        }
        if let Request::Save { record: Stored::Entry { entry, .. }, .. } = request
            && let skein_forge::api::Write::Post { number, .. } | skein_forge::api::Write::Close { number } =
                &entry.effect.write
        {
            assert_ne!(*number, PULL, "{request:?}");
        }
    }
}

#[test]
fn cancelling_a_verifying_landing_leaves_its_pull_untouched() {
    for settle in [false, true] {
        let mut d = verifying();
        let name = cancellation_hold(&mut d, SECOND);
        if settle {
            cancel_effects(&mut d, SECOND);
        }
        no_pull_cancellation(&cancel_release(&mut d, SECOND));
        deleted_branch(&mut d, SECOND, &name);
        assert_eq!(d.change(SECOND).expect("change").change.state, change::State::Uncleared { merge: LAST });
    }
}

#[test]
fn a_merge_settling_during_cancellation_leaves_its_pull_untouched() {
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, SECOND, b"main");
    let name = cancellation_hold(&mut d, SECOND);
    keep_entry(&mut d, merging_entry(), None, &mut Queue::uncapped());
    let settling = cancel_effects(&mut d, SECOND);
    assert!(!contains(&settling, &Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: SECOND }))));
    assert_eq!(d.releases.get(&SECOND).expect("release").close_pull, Some(PULL));
    merged(&mut d, SECOND, LAST);
    d.entries.remove(&OPEN);
    assert!(contains(
        &cancel_effects(&mut d, SECOND),
        &Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: SECOND }))
    ));
    no_pull_cancellation(&cancel_release(&mut d, SECOND));
    deleted_branch(&mut d, SECOND, &name);
    assert_eq!(d.change(SECOND).expect("change").change.state, change::State::Uncleared { merge: LAST });
}

#[test]
fn resumed_cancellation_discards_a_landed_pulls_cleanup() {
    let mut d = verifying();
    let name = cancellation_hold(&mut d, SECOND);
    let mut row = release_row(SECOND, CHANGE, ReleaseEnding::Cancelled, Some(PULL), true, true);
    row.comment = Some(b"walk done".as_slice().into());
    d.restore_begin(Wall::EPOCH);
    restore(&mut d, &env(), Stored::Release(row), &mut Queue::uncapped());
    let mut out = Queue::uncapped();
    step(&mut d, &env(), Event::ContinueRelease { task: SECOND, entry: CLEANUP }, &mut out);
    no_pull_cancellation(&out);
    deleted_branch(&mut d, SECOND, &name);
}

#[test]
fn changing_an_ending_to_cancelled_leaves_a_landed_pull_untouched() {
    for settle in [false, true] {
        let mut d = verifying();
        let name = cancellation_hold(&mut d, SECOND);
        let row = release_row(SECOND, CHANGE, ReleaseEnding::Done, None, true, false);
        d.releases.insert(SECOND, row).expect("release row");
        if settle {
            cancel_effects(&mut d, SECOND);
        }
        no_pull_cancellation(&cancel_release(&mut d, SECOND));
        deleted_branch(&mut d, SECOND, &name);
    }
}

fn finish_cleanup(d: &mut Domain) -> Queue<Request> {
    let mut out = Queue::uncapped();
    release_outcome(
        d,
        &env(),
        CLEANUP,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Set, found: false },
        &mut Queue::uncapped(),
    );
    d.entries.remove(&CLEANUP);
    continue_release(d, &env(), SECOND, CLEANUP, &mut out);
    out
}

#[test]
fn an_ended_unlanded_pull_posts_its_words_then_closes_it() {
    for (ending, words, settle) in [
        (ReleaseEnding::Cancelled, b"walk done".as_slice(), false),
        (ReleaseEnding::Done, b"The landing branch already contains its head 0303030303030303030303030303030303030303030303030303030303030303.".as_slice(), false),
        (ReleaseEnding::Done, b"The landing branch already contains its head 0303030303030303030303030303030303030303030303030303030303030303.".as_slice(), true),
    ] {
    let mut d = configured_domain(&[(TIER, None)]);
    add_change(&mut d, SECOND, b"main");
    let name = cancellation_hold(&mut d, SECOND);
    if ending == ReleaseEnding::Done {
        d.changes.get_mut(&SECOND).expect("change").change.state = change::State::NoChange { words: words.into() };
    }
    if settle {
        step(&mut d, &env(), Event::SettleEffects { task: SECOND, root: CHANGE, ending }, &mut Queue::uncapped());
    }
    step(&mut d, &env(), Event::Release { task: SECOND, root: CHANGE, ending, reason: Some(b"walk done".as_slice().into()), entry: CLEANUP }, &mut Queue::uncapped());
    let write = &d.entries.get(&CLEANUP).expect("reason entry").entry.effect.write;
    let skein_forge::api::Write::Post { number, body, .. } = write else {
        unreachable!("cancellation posts its reason before closing");
    };
    assert_eq!(*number, PULL);
    assert_eq!(body.as_ref(), words);
    finish_cleanup(&mut d);
    assert_eq!(
        d.entries.get(&CLEANUP).expect("close entry").entry.effect.write,
        skein_forge::api::Write::Close { number: PULL }
    );
    finish_cleanup(&mut d);
    assert_eq!(
        d.entries.get(&CLEANUP).expect("branch entry").entry.effect.write,
        skein_forge::api::Write::DeleteBranch { branch: d.change(SECOND).expect("change").branch.clone() }
    );
    let out = finish_cleanup(&mut d);
    assert!(contains(&out, &Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: SECOND }))));
    assert!(!d.holds.contains_key(&name));
    if ending == ReleaseEnding::Done {
        assert_eq!(d.change(SECOND).expect("retained panel").change.state, change::State::NoChange { words: words.into() });
        assert_eq!(d.change(SECOND).expect("retained panel").ending, Some(Ending::NoChange));
    }
    }
}

fn merging_entry() -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        number: OPEN,
        task: SECOND,
        repository: REPO,
        effect: skein_forge_client::Effect {
            write: skein_forge::api::Write::Merge { number: PULL, head: HEAD, how: skein_forge::api::MergeHow::Style },
            condition: skein_forge_client::Condition::None,
        },
        start: None,
        attempt: Some(skein_forge_client::Attempt {
            sent: env().now,
            deadline: env().now,
            wall: env().wall,
            expires: env().wall,
        }),
        failures: 0,
        queued: false,
    }
}

#[test]
fn goal_tiers_leave_goal_landings_unfollowed_and_main_verified() {
    let mut d = configured_domain(&[(TIER, None), (b"g", None)]);
    d.landing.projects.get_mut(&PROJECT).expect("configured project").1[0].tiers[1].follows = Follows::Goals;
    add_change(&mut d, CHANGE, b"temper/1/g1");
    merged(&mut d, CHANGE, FIRST);
    assert!(d.verifications.is_empty());
    assert_eq!(d.change_verification(CHANGE), change::Verification::Unfollowed);
    let out = advance(&mut d, CHANGE, env().wall, false);
    assert!(contains(
        &out,
        &Request::ChangeDecision {
            task: CHANGE,
            decision: change::Decision::Finish { merge: FIRST },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }
    ));
    assert_eq!(
        d.change(CHANGE).expect("goal landing").change.state,
        change::State::Landed { merge: FIRST, since: env().wall }
    );
    add_change(&mut d, SECOND, b"main");
    merged(&mut d, SECOND, LAST);
    assert_eq!(d.change_verification(SECOND), change::Verification::Verifying);
    let verification = d.verifications.get(&(REPO, LAST)).expect("main verification");
    assert_eq!(verification.tiers.as_ref(), &[TierVerification { tier: TIER.into(), verdict: None, repaired: None }]);
    green(&mut d, 1, &[LAST]);
    advance(&mut d, SECOND, env().wall, false);
    assert_eq!(d.change_verification(SECOND), change::Verification::Cleared);
    assert_eq!(d.change(SECOND).expect("main landing").change.state, change::State::Cleared { merge: LAST });
}

#[test]
fn landing_red_is_unknown_without_a_live_landing_in_the_repository() {
    let d = verifying();
    assert_eq!(d.landing_red(REPO, &REPAIR, b"main"), LandingRed::Unknown);
    assert_eq!(
        d.landing_red(
            skein_forge::api::Repository { forge: REPO.forge, repository: REPO.repository + 1 },
            &FIRST,
            b"main"
        ),
        LandingRed::Unknown
    );
}

#[test]
fn landing_red_names_the_first_live_changes_other_branch() {
    let mut d = verifying();
    red(&mut d);
    d.verifications.get_mut(&(REPO, LAST)).unwrap().changes = Box::new([99, SECOND]);
    assert_eq!(d.landing_red(REPO, &LAST, b"release"), LandingRed::Elsewhere { branch: Box::from(b"main".as_slice()) });
}

#[test]
fn landing_red_is_not_red_after_green_and_after_repair() {
    let mut d = verifying();
    assert_eq!(d.landing_red(REPO, &LAST, b"main"), LandingRed::NotRed);
    green(&mut d, 1, &[FIRST, LAST]);
    assert_eq!(d.landing_red(REPO, &LAST, b"main"), LandingRed::NotRed);
    let mut d = verifying();
    red(&mut d);
    green(&mut d, 2, &[REPAIR]);
    assert_eq!(d.landing_red(REPO, &LAST, b"main"), LandingRed::NotRed);
}

#[test]
fn landing_red_is_red_for_unrepaired_owns_and_suspect_verdicts() {
    let mut d = verifying();
    red(&mut d);
    assert_eq!(d.landing_red(REPO, &FIRST, b"main"), LandingRed::NotRed);
    assert_eq!(d.landing_red(REPO, &LAST, b"main"), LandingRed::Red);
    let mut d = verifying();
    judge(
        &mut d,
        TIER,
        1,
        &[FIRST],
        Box::new([policy::Blame::Suspect(policy::Failures::Many)]),
        policy::Failures::Many,
    );
    assert_eq!(d.landing_red(REPO, &FIRST, b"main"), LandingRed::Red);
}

#[test]
fn retained_tier_runs_survive_later_verdicts_restart_and_shared_change_release() {
    const OTHER: &[u8] = b"fuzzy";
    let mut d = configured_domain(&[(TIER, None), (OTHER, None)]);
    add_change(&mut d, CHANGE, b"main");
    merged(&mut d, CHANGE, FIRST);
    green(&mut d, 2, &[FIRST, LAST]);
    judge(
        &mut d,
        OTHER,
        4,
        &[FIRST, LAST],
        Box::new([policy::Blame::Owns(policy::Failures::Many), policy::Blame::Cleared]),
        policy::Failures::Many,
    );
    judge(&mut d, OTHER, 5, &[REPAIR], Box::new([policy::Blame::Cleared]), policy::Failures::Tests(Box::new([])));
    green(&mut d, 6, &[HEAD]);
    let expected = [d.change_verdicts(CHANGE)[0].clone(), d.change_verdicts(CHANGE)[1].clone()];
    assert_eq!(expected[0].verdict.as_ref().unwrap().run, 2);
    assert_eq!(expected[1].verdict.as_ref().unwrap().run, 4);
    assert_eq!(expected[1].repaired.unwrap().run, 5);
    let row = d.verifications.get(&(REPO, FIRST)).unwrap().clone();
    let mut restored = configured_domain(&[(TIER, None), (OTHER, None)]);
    restored.restore_begin(Wall::EPOCH);
    restore(&mut restored, &env(), Stored::Verification(row), &mut Queue::uncapped());
    assert_eq!(restored.change_verdicts(CHANGE), expected);
    assert_eq!((restored.change_verdicts(SECOND)).len(), 0);
    add_change(&mut restored, SECOND, b"main");
    merged(&mut restored, SECOND, FIRST);
    verification::released(&mut restored, CHANGE, &mut Queue::uncapped());
    assert_eq!((restored.change_verdicts(CHANGE)).len(), 0);
    assert_eq!(restored.change_verdicts(SECOND), expected);
    verification::released(&mut restored, SECOND, &mut Queue::uncapped());
    assert_eq!((restored.change_verdicts(SECOND)).len(), 0);
}

#[path = "landing_log.rs"]
mod landing_log_tests;

#[path = "status.rs"]
mod status_tests;

#[path = "red_passes.rs"]
mod red_pass_tests;

#[test]
fn the_verdict_keeps_each_logged_landing_and_saves_it_with_the_tier() {
    let mut d = verifying();
    let out = green(&mut d, 1, &[FIRST, LAST]);
    let log = d.landing_log(REPO).unwrap();
    for landing in &log.landings {
        assert_eq!(
            landing.tiers.as_ref(),
            &[LoggedTier { tier: TIER.into(), verdict: LoggedVerdict::Cleared { run: 1, whole: None } }]
        );
    }
    assert!(contains(
        &out,
        &Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(log.clone()) }
    ));
    let mut saved_tier = false;
    for request in &out {
        if let Request::Save { record: Stored::Tier(row), .. } = request {
            saved_tier |=
                row.record.sequence == 1 && row.record.judged == Some(policy::Judged { tip: LAST, key: LAST });
        }
    }
    assert!(saved_tier);

    for blame in [
        policy::Blame::Owns(policy::Failures::Tests(Box::new([
            b"suite::b".as_slice().into(),
            b"suite::a".as_slice().into(),
            b"suite::a".as_slice().into(),
        ]))),
        policy::Blame::Suspect(policy::Failures::Tests(Box::new([
            b"suite::a".as_slice().into(),
            b"suite::b".as_slice().into(),
        ]))),
        policy::Blame::Owns(policy::Failures::Many),
        policy::Blame::Suspect(policy::Failures::Many),
    ] {
        let mut d = verifying();
        d.landing_logs.get_mut(&REPO).unwrap().landings[1].tiers = Box::new([]);
        let failing = match &blame {
            policy::Blame::Owns(failing) | policy::Blame::Suspect(failing) => failing.clone(),
            policy::Blame::Cleared => unreachable!("red fixture"),
        };
        let count = if failing == policy::Failures::Many { None } else { Some(2) };
        let out = judge(&mut d, TIER, 3, &[FIRST, LAST], Box::new([policy::Blame::Cleared, blame]), failing);
        let log = d.landing_log(REPO).unwrap();
        assert_eq!(log.landings[0].tiers[0].verdict, LoggedVerdict::Cleared { run: 3, whole: None });
        assert_eq!(
            log.landings[1].tiers.as_ref(),
            &[LoggedTier {
                tier: TIER.into(),
                verdict: LoggedVerdict::Red {
                    run: 3,
                    whole: None,
                    failing: count,
                    tests: if count.is_some() {
                        Box::new([b"suite::a".as_slice().into(), b"suite::b".as_slice().into()])
                    } else {
                        Box::new([])
                    },
                    many: None,
                }
            }]
        );
        assert!(contains(
            &out,
            &Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(log.clone()) }
        ));
    }
}

#[test]
fn logged_red_ids_are_bounded_without_losing_the_count_or_many_remainder() {
    for count in [2, 70] {
        let mut names = List::with_capacity(count);
        for at in (0..count).rev() {
            names.push(Box::from(format!("suite::t{at:02}").as_bytes())).unwrap();
        }
        let names = names.into_boxed();
        let mut sorted = names.clone();
        sorted.sort();
        let expected: Box<[policy::TestId]> = Box::from(sorted.get(..skein_lib::usize_of(count.min(64))).unwrap());
        for suspected in [false, true] {
            for many in [false, true] {
                let mut d = verifying();
                let failures = if many { policy::Failures::Many } else { policy::Failures::Tests(names.clone()) };
                let blame = if suspected {
                    policy::Blame::Suspect(failures.clone())
                } else {
                    policy::Blame::Owns(failures.clone())
                };
                let verdict = policy::Verdict {
                    number: 7,
                    tip: LAST,
                    key: LAST,
                    failing: failures,
                    landings: Box::new([policy::Blame::Cleared, blame]),
                    flakes: Box::new([]),
                };
                let run_names = policy::ManyTests { tests: names.clone(), more: 21, cut: true };
                let landings =
                    [policy::Landing { commit: FIRST, key: FIRST }, policy::Landing { commit: LAST, key: LAST }];
                let mut out = Queue::uncapped();
                landing_log::judged(&mut d, REPO, TIER, &verdict, &landings, Some(&run_names), None, &mut out);
                let log = d.landing_log(REPO).unwrap();
                assert_eq!(log.landings[0].tiers[0].verdict, LoggedVerdict::Cleared { run: 7, whole: None });
                assert_eq!(
                    log.landings[1].tiers[0].verdict,
                    LoggedVerdict::Red {
                        run: 7,
                        whole: None,
                        failing: if many { None } else { Some(count) },
                        tests: if many { Box::new([]) } else { expected.clone() },
                        many: if many {
                            Some(policy::ManyTests {
                                tests: expected.clone(),
                                more: 21 + count.saturating_sub(64),
                                cut: true,
                            })
                        } else {
                            None
                        },
                    }
                );
                assert!(contains(
                    &out,
                    &Request::Save { read_afresh: None, release: None, record: Stored::LandingLog(log.clone()) }
                ));
            }
        }
    }
}
