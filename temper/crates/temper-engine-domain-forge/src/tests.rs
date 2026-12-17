use crate::*;
use jig_domain_contract as contract;
use jig_domain_core_vocabulary::waits::{
    Reported as WaitReport, ReportedBound, Thing as WaitThing, WaitKind, WaitObject,
};

use temper_engine_domain_forge_issues as issues;
mod admission;
mod adoption;
mod applications;
mod binding;
mod brief_direct;
mod brief_document;
mod catching_up_changes;
mod catching_up_outbox;
mod catching_up_releases;
mod catching_up_repositories;
mod catching_up_state;
mod change;
#[path = "tests/temper_dir.rs"]
mod check_temper_dir;
#[path = "tests/brief.rs"]
mod ci_brief;
mod ci_checks;
pub(crate) mod ci_start;
mod close_delegate;
mod closer;
mod completed_reads;
mod connect;
mod devices;
mod dial;
mod dismissed;
mod documents;
mod drift;
mod early;
mod execution;
mod findings;
pub(crate) mod fixtures;
mod flight;
pub(crate) mod follow_check;
mod follows_waits;
mod goal_branch;
mod goal_plan;
mod goal_start;
mod held_branch;
mod history;
mod kinds;
#[path = "tests/landing.rs"]
pub(crate) mod landing_routes;
mod landing_watches;
mod limits;
mod link;
mod make;
mod making;
mod milestones;
mod outage_record;
mod outbox_room;
mod panel;
mod person_links;
mod playground;
mod port;
mod projection;
pub(crate) mod read_line;
pub(crate) mod reconcile;
pub(crate) mod records;
pub(crate) mod reds;
mod refusals;
mod release;
mod release_room;
mod removal;
pub(crate) mod repository_revision;
mod requires;
pub(crate) mod restore_fit;
mod runs;
mod saved_close;
mod seen_closed;
mod settings;
pub(crate) mod standing;
mod stopping;
pub(crate) mod temper_revision;
pub(crate) mod tiers;
mod unpushed;
mod views;
pub(crate) mod walk;
mod warm_jobs;
mod workflows;
#[path = "tests/writes.rs"]
mod write_records;
mod writer_release;
use alloc::boxed::Box;
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};

#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;

const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
pub(crate) const CLIENT: skein_forge_client::Limits = skein_forge_client::Limits {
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
pub(crate) const LIMITS: Limits = Limits {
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
    live_copies_per_person: crate::settings::LIVE_COPIES_PER_PERSON_DEFAULT,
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

pub(crate) fn env() -> Env<Limits> {
    Env { now: Time::from_nanos(100_000_000_000), wall: Wall::from_nanos(100_000_000_000), limits: LIMITS }
}

#[test]
fn client_limits_must_be_coherent_and_their_capacities_representable() {
    for (client, admitted) in [
        (CLIENT, true),
        (skein_forge_client::Limits { calls: 0, ..CLIENT }, false),
        (skein_forge_client::Limits { pending: u32::MAX, ..CLIENT }, false),
    ] {
        assert_eq!(skein_forge_client::valid(&client), admitted, "{client:?}");
    }
}

#[test]
fn the_roots_read_range_is_its_own() {
    for (serial, owner) in [
        (0, Some(1 << 61_u32)),
        (1, Some((1 << 61_u32) | 1)),
        ((1 << 59_u32) - 1, Some((1 << 61_u32) | ((1 << 59_u32) - 1))),
        (1 << 59_u32, None),
    ] {
        let read = root_read(serial);
        let expected = match owner {
            Some(raw) => Some(Token::new(raw)),
            None => None,
        };
        assert_eq!(read, expected, "serial {serial}");
        if let Some(read) = read {
            assert!(is_root_read(read), "root serial {serial}");
        }
    }
    for owner in [
        7 | (1 << 62_u32),
        7 | (1 << 61_u32) | (1 << 59_u32),
        7 | (1 << 60_u32),
        7 | (1 << 63_u32),
        7 | (1 << 59_u32),
        10_000,
    ] {
        assert!(!is_root_read(Token::new(owner)), "foreign owner {owner}");
    }
}

#[test]
fn the_connectors_own_reads_are_outside_the_roots_range() {
    use temper_engine_domain_forge_landing as policy;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.way = temper_engine_domain_forge_change::Way::Turn;
    row.pending = None;
    row.effect = temper_engine_domain_forge_change::EffectResult::None;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    fixtures::step_change(&mut d);
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_secs(7200),
        },
    ));
    outputs(
        &mut d,
        Event::Landing {
            row: LandingRow {
                direct: false,
                push: None,
                formed: None,
                read_hold: None,
                gate_hold: None,
                last_event: None,
                turn_since: None,
                step_since: None,
                waiting: None,
                follows: None,
                flake_reruns: Box::new([]),
                room: None,
                job: None,
                landing: policy::Landing {
                    last_left: None,
                    searched: None,
                    round: temper_engine_domain_forge_landing::Round::new(Box::from(b"temper/1/l61".as_slice())),

                    task: 61,
                    project: 5,
                    phase: policy::Phase::Turn { at: env().wall },
                    members: Box::new([policy::Member {
                        round: None,
                        unit: 0,
                        branch: Box::from(b"temper/1/l61".as_slice()),
                        combined: None,
                        settled: None,
                        recorded: false,
                        told: false,
                        judging: false,
                        leave_told: false,
                        left: None,
                        change: fixtures::CHANGE,
                        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
                        pull: Some(1),
                        head: Some(fixtures::HEAD),
                        base: Some(fixtures::BASE),
                        candidate: Some(fixtures::HEAD),
                        gates: Box::new([]),
                        asked: None,
                        landed: None,
                    }]),
                    preparation: 0,
                    stale_proofs: 0,
                    last_prepare: None,
                    branch: Box::from(b"main".as_slice()),
                },
                previous_asks: Box::new([]),
                entries: Box::new([]),
            },
        },
    );
    outputs(
        &mut d,
        Event::StepLanding {
            task: 61,
            entry: 91,
            heard: landing_routes::preparing_heard(Some(temper_engine_domain_forge_landing::Preparation::Idle)),
        },
    );
    assert_eq!(d.steps.len(), 1, "the change's first read is pending");
    assert_eq!(d.landing.pending.len(), 1, "the landing's first read is pending");
    for (owner, _) in &d.steps {
        assert!(!is_root_read(*owner), "step owner {owner:?}");
    }
    for (owner, _) in &d.landing.pending {
        assert!(!is_root_read(*owner), "landing owner {owner:?}");
    }
}

fn restoring_domain(started: Wall) -> Domain {
    let mut d = domain();
    d.restore_begin(started);
    d
}
pub(crate) fn domain() -> Domain {
    domain_with_limits(&LIMITS)
}
pub(crate) fn domain_with_limits(limits: &Limits) -> Domain {
    domain_with_box(limits, false)
}
fn domain_with_box(limits: &Limits, under_box: bool) -> Domain {
    Domain::new(
        limits,
        4,
        Config {
            push: None,
            namespace: Box::from(&b"test"[..]),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 7 }]),
        },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured()[..1],
        under_box,
    )
    .expect("valid connector")
}
/// Live-procedure fixtures inject records after an empty restart has finished.
pub(crate) fn active_domain_with_limits(limits: &Limits) -> Domain {
    let mut d = domain_with_limits(limits);
    let environment = env().with(*limits);
    let mut out = Queue::uncapped();
    for event in [Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }, Event::CatchUp] {
        step(&mut d, &environment, event, &mut out);
    }
    d
}
pub(crate) fn active_domain() -> Domain {
    active_domain_with_limits(&LIMITS)
}

pub(crate) fn judge_ready(d: &mut Domain, environment: &Env<Limits>, out: &mut Queue<Request>) {
    let mut pending = core::mem::replace(out, Queue::uncapped());
    while let Some(request) = pending.pop() {
        if let Request::LandingReady { task } = request {
            d.decide_landing(environment, task, true, &mut pending);
        } else if let Request::JudgeChange { task } = request {
            d.judge_change(environment, task, jig_domain_contract::settings::Budgets::On, &mut pending);
        } else {
            out.push(request);
        }
    }
}
fn step(d: &mut Domain, environment: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    crate::step(d, environment, event, out);
    judge_ready(d, environment, out);
}
fn resume(d: &mut Domain, environment: &Env<Limits>, out: &mut Queue<Request>) {
    crate::resume(d, environment, out);
    judge_ready(d, environment, out);
}
pub(crate) fn project_released(project: u32) -> Request {
    Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Released { project }))
}

pub(crate) fn outputs(d: &mut Domain, event: Event) -> Box<[Request]> {
    let catching_up = matches!(event, Event::CatchUp);
    let out = outputs_raw(d, event);
    if catching_up {
        settle_landing(d, &env());
    }
    out
}

/// The event's outputs alone: a scenario that scripts its landing branch's fresh read answers it itself.
pub(crate) fn outputs_raw(d: &mut Domain, event: Event) -> Box<[Request]> {
    if let Event::Restore { .. } = &event {
        d.restore_begin(Wall::EPOCH);
    }
    let mut out = Queue::uncapped();
    step(d, &env(), event, &mut out);
    collected(out)
}

/// Hand a request the fixture took from the client back to the scenario: a call returns to the client's
/// output, where the next `resume` finds it first.
pub(crate) fn keep(d: &mut Domain, request: Request) {
    if let Request::Call { call, repository, op } = request {
        crate::domain::warm::hand_back(d, call, repository, op);
    }
}

fn landing_unread(d: &Domain) -> bool {
    for (repository, _) in &d.repositories {
        if crate::domain::warm::fresh_landing_unread(d, *repository) {
            return true;
        }
    }
    false
}

/// Answer the restart's fresh read of each landing branch, keeping the client's other requests for the scenario.
fn settle_landing(d: &mut Domain, clock: &Env<Limits>) {
    if !landing_unread(d) {
        return;
    }
    let mut out = Queue::uncapped();
    resumed(d, clock, &mut out);
    while let Some(request) = out.pop() {
        keep(d, request);
    }
}

/// The outputs of answering every landing branch's fresh read the client has sent, the other requests kept
/// for the scenario's own `resumed`. A scenario that counts what an answer ends, `Done` of the restart's
/// reads included, takes these as its own answer's.
pub(crate) fn settled_after_answer(d: &mut Domain, clock: &Env<Limits>) -> std::vec::Vec<Request> {
    let mut extra = std::vec::Vec::new();
    for _ in 0..4 {
        if !landing_unread(d) {
            break;
        }
        let mut sent = Queue::uncapped();
        resumed_with(d, clock, &mut sent, &mut extra);
        let mut kept = false;
        while let Some(request) = sent.pop() {
            kept = true;
            keep(d, request);
        }
        if kept {
            break;
        }
    }
    extra
}

/// The client's next requests. A restart's fresh read of a landing branch that nothing else names
/// (temper/docs/design/domain/forge/warm-jobs.md, 2) is answered with the head the fixture holds, so a
/// scenario sees only its own calls; one that scripts that read takes it with `settle_landing_watch`.
pub(crate) fn resumed(d: &mut Domain, clock: &Env<Limits>, out: &mut Queue<Request>) {
    // What answering the landing read output is the fixture's, not the scenario's.
    resumed_with(d, clock, out, &mut std::vec::Vec::new());
}

fn resumed_with(d: &mut Domain, clock: &Env<Limits>, out: &mut Queue<Request>, answers: &mut std::vec::Vec<Request>) {
    // A call the fixture handed back comes first, one at a time, as the client sent it.
    if let Some((call, repository, op)) = crate::domain::warm::take_handed_back(d) {
        out.push(Request::Call { call, repository, op });
        return;
    }
    let mut sent = Queue::uncapped();
    resume(d, clock, &mut sent);
    while let Some(request) = sent.pop() {
        if let Request::Call {
            call,
            repository,
            op: skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch }),
        } = &request
            && crate::domain::warm::fresh_landing_unread(d, *repository)
            && d.repository(*repository).is_some_and(|row| row.landing == *branch)
        {
            let tip = d.branch_head(&crate::tiers::name(*repository, branch)).unwrap_or(fixtures::BASE);
            let mut answered = Queue::uncapped();
            step(
                d,
                clock,
                Event::Client(skein_forge_client::Event::Answered {
                    free: 0,
                    rate: None,
                    call: *call,
                    cost: 1,
                    result: Ok(skein_forge::api::Answer::Commit(tip)),
                }),
                &mut answered,
            );
            d.reclaim();
            while let Some(request) = answered.pop() {
                answers.push(request);
            }
        } else {
            out.push(request);
        }
    }
}

/// The requests that are not the landing branch's watch row saved as it reads (temper/docs/design/domain/forge/warm-jobs.md, 2).
pub(crate) fn beyond_client_saves(requests: Box<[Request]>) -> Box<[Request]> {
    let mut rest = requests.into_vec();
    rest.retain(|request| !matches!(request, Request::Save { record: Stored::Client(_), .. }));
    rest.into_boxed_slice()
}

pub(crate) fn collected(mut out: Queue<Request>) -> Box<[Request]> {
    let mut values = skein_lib::List::with_capacity(out.len());
    for _ in 0..out.len() {
        values.push(out.pop().expect("counted output")).expect("sized from queue");
    }
    values.into_boxed()
}
fn at_wall(clock: &Env<Limits>, wall: Wall) -> Env<Limits> {
    Env { wall, ..*clock }
}

fn advanced_wall(wall: Wall, span: Duration) -> Wall {
    Wall::from_nanos(wall.as_nanos().saturating_add(span.as_nanos()))
}

fn fire_at(d: &mut Domain, clock: &Env<Limits>, wall: Wall) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    fire(d, &at_wall(clock, wall), &mut out);
    collected(out)
}

pub(crate) fn wait_thing(what: u32, number: u64) -> WaitThing {
    WaitThing { what, number, owner: None }
}

pub(crate) fn step_wait(step: u32, since: Wall, bound: ReportedBound, things: &[WaitThing]) -> WaitReport {
    WaitReport {
        kind: WaitKind::Step,
        object: WaitObject::Procedure { step, things: skein_lib::List::from_boxed(things.into()) },
        since,
        bound,
    }
}

pub(crate) fn wait_report(requests: &[Request], task: u64) -> Option<&[WaitReport]> {
    let mut report = None;
    for request in requests {
        if let Request::Waits { task: waiter, waits } = request
            && *waiter == task
        {
            assert!(report.is_none(), "only one report per task in a step: {requests:?}");
            report = Some(waits.as_slice());
        }
    }
    report
}

fn ready(d: &mut Domain) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    resumed(d, &env(), &mut out);
    let mut values = skein_lib::List::with_capacity(out.len());
    for _ in 0..out.len() {
        values.push(out.pop().expect("counted output")).expect("sized from queue");
    }
    values.into_boxed()
}
pub(crate) fn adopted() -> Repository {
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
/// A commit status write: a set, made without a find.
pub(crate) fn status(number: u64, task: u64) -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        number,
        task,
        repository: REPO,
        effect: skein_forge_client::Effect {
            write: skein_forge::api::Write::Status {
                commit: [3; 32],
                context: Box::from(&b"test"[..]),
                check: skein_forge::api::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            },
            condition: skein_forge_client::Condition::None,
        },
        start: None,
        attempt: None,
        failures: 0,
        queued: false,
    }
}
fn branch() -> Name {
    Name { forge: 1, repository: 2, what: What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(&b"7"[..])])) }
}

#[test]
fn a_hold_and_writer_slot_are_exclusive_until_answered() {
    let mut d = active_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let name = branch();
    let first = outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: name.clone(), from: None });
    assert_eq!(first.len(), 1);
    assert_eq!(
        first[0],
        Request::Save {
            read_afresh: Some(name.clone()),
            release: None,
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: name.clone(),
                task: 7,
                writer: None,
                drift: None
            })
        }
    );
    assert_eq!(
        outputs(&mut d, Event::Hold { entry: 0, task: 8, resource: name.clone(), from: None }).as_ref(),
        &[Request::Taken { task: 8, resource: name.clone(), by: 7 }]
    );
    outputs(
        &mut d,
        Event::Claim {
            designs: Box::new([]),
            task: 9,
            attempt: 1,
            writes: Box::new([name.clone()]),
            holders: Box::new([7]),
        },
    );
    let reported = [Pushed { tag: tag(name.forge, name.repository), commit: [2; 32], checked: true }];
    assert_eq!(d.reported_heads(&LIMITS, 9, 1, &reported).as_ref(), &[(name.clone(), [2; 32], true)]);
    assert!(d.reported_heads(&LIMITS, 9, 2, &reported).is_empty(), "another attempt cannot report this writer");
    assert!(d.reported_heads(&LIMITS, 8, 1, &reported).is_empty(), "the holder cannot report its child's writer");
    assert!(d.reported_heads(&LIMITS, 9, 1, &[Pushed { tag: 99, commit: [2; 32], checked: true }]).is_empty());
    assert_eq!(
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 10,
                attempt: 1,
                writes: Box::new([name.clone()]),
                holders: Box::new([7])
            }
        )
        .as_ref(),
        &[Request::Taken { task: 10, resource: name.clone(), by: 9 }]
    );
    outputs(&mut d, Event::Answered { task: 9, attempt: 1, pushed: Box::new([(name.clone(), [2; 32], true)]) });
    let claimed = outputs(
        &mut d,
        Event::Claim {
            designs: Box::new([]),
            task: 10,
            attempt: 1,
            writes: Box::new([name.clone()]),
            holders: Box::new([7]),
        },
    );
    assert_eq!(
        claimed.as_ref(),
        &[Request::Save {
            read_afresh: None,
            release: None,
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name,
                task: 7,
                writer: Some(Writer::Run { task: 10, attempt: 1 }),
                drift: None
            })
        }]
    );
}

#[test]
fn an_outbox_entry_waits_for_its_commit() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    assert_eq!(
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }).as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Restored })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ],
    );
    // The landing branch's fresh read ends the restart's reads (`ReadAfresh`) once answered.
    assert_eq!(
        beyond_client_saves(outputs_raw(&mut d, Event::CatchUp)).as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Settled })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ],
    );
    settle_landing(&mut d, &env());

    let entry = status(11, 7);
    assert_eq!(
        outputs(&mut d, Event::Enqueue { entry: entry.clone() }).as_ref(),
        &[Request::Save { read_afresh: None, release: Some(11), record: Stored::Entry { entry, held: false } }]
    );
    assert!(ready(&mut d).is_empty());
    outputs(&mut d, Event::Committed { entry: 11 });
    assert!(d.is_ready());
}

#[test]
#[expect(clippy::too_many_lines, reason = "one adoption test names every connector output explicitly")]
fn adoption_reads_permission_before_committing_its_role() {
    let mut d = domain();
    let request = Adoption {
        project: 5,
        home: true,
        forge: REPO.forge,
        host: Box::from(&b"forge.example"[..]),
        owner: Box::from(&b"org"[..]),
        name: Box::from(&b"repo"[..]),
        prefix: Box::from(&b"temper/"[..]),
        role: Role::Owned,
        landing: Box::from(&b"main"[..]),
        ci: true,
        checks: Box::new([]),
    };
    fixtures::begin_adoption(&mut d, Token::new(4), request);
    let sent = ready(&mut d);
    let (call, op) = match &sent[0] {
        Request::Call { call, op, .. } => (*call, op.clone()),
        Request::Resource { .. }
        | Request::LinkDisagreed { .. }
        | Request::ConversionAskDropped { .. }
        | Request::LandingUnmade { .. }
        | Request::LandingRead(_)
        | Request::StartupWarning { .. }
        | Request::HoldDropped { .. }
        | Request::LinkNoted { .. }
        | Request::PersonLinkNoted { .. }
        | Request::Waits { .. }
        | Request::CopyJudgementErased { .. }
        | Request::FollowStalled { .. }
        | Request::PartMarked { .. }
        | Request::Marked { .. }
        | Request::Adopted { .. }
        | Request::Save { .. }
        | Request::SaveTemperRevision { .. }
        | Request::Erase { .. }
        | Request::Taken { .. }
        | Request::Refused { .. }
        | Request::ResourceRefused { .. }
        | Request::HeadRefused { .. }
        | Request::LostReadFailed { .. }
        | Request::MakeFailed { .. }
        | Request::Outcome { .. }
        | Request::ContinueRelease { .. }
        | Request::ContinueGoalBranch { .. }
        | Request::Up(_)
        | Request::Retained { .. }
        | Request::ReleaseFailed { .. }
        | Request::News { .. }
        | Request::Drift { .. }
        | Request::ProjectionEffect { .. }
        | Request::StepDependents { .. }
        | Request::CloserChecked { .. }
        | Request::WakeProcedure { .. }
        | Request::ProjectAfter { .. }
        | Request::ProjectionFailed { .. }
        | Request::GoalUntopic { .. }
        | Request::LandingNews { .. }
        | Request::WorkLanded { .. }
        | Request::CopyChangeEnded { .. }
        | Request::AskDropped { .. }
        | Request::LandingReady { .. }
        | Request::JudgeChange { .. }
        | Request::LandingDecision { .. }
        | Request::ReplayJudgement { .. }
        | Request::ChangeRelayStalled { .. }
        | Request::RelayRefusal { .. }
        | Request::ChangeDecision { .. }
        | Request::OwnerApproval { .. }
        | Request::RuleApproval { .. }
        | Request::WithdrawOwnerAsk { .. }
        | Request::Reviewed { .. }
        | Request::Read { .. }
        | Request::BriefClient { .. }
        | Request::BriefReady { .. }
        | Request::BriefReadRefused { .. }
        | Request::BriefSized { .. }
        | Request::BriefTaken { .. }
        | Request::ApplicationPart { .. }
        | Request::ApplicationDone { .. }
        | Request::OfferAccepted { .. }
        | Request::CiRepairHead { .. }
        | Request::ApplicationAgain { .. }
        | Request::FollowAnswer { .. }
        | Request::FullTableFact { .. }
        | Request::UnreadableAreas { .. }
        | Request::CatchUpLanding { .. }
        | Request::CatchUpMade { .. }
        | Request::MarkedForges
        | Request::Connect { .. }
        | Request::Replace { .. }
        | Request::Manifest { .. }
        | Request::AdoptAccess { .. }
        | Request::WelcomeRepository { .. }
        | Request::Reachable { .. }
        | Request::LinkStart { .. }
        | Request::LinkFinish { .. }
        | Request::Install { .. }
        | Request::Accept { .. }
        | Request::CarriedUnused { .. }
        | Request::EraseCarried { .. }
        | Request::SetUp { .. }
        | Request::Bound { .. }
        | Request::PlaygroundActs { .. }
        | Request::ResetAct { .. }
        | Request::Settled { .. }
        | Request::ForgeKept(_)
        | Request::ForgeGone { .. }
        | Request::ChoosePlace { .. }
        | Request::BoxGroup { .. }
        | Request::BoxRemove { .. }
        | Request::StatusRun { .. }
        | Request::FollowRun { .. }
        | Request::CancelFollow { .. }
        | Request::TierRun { .. }
        | Request::WarmJob(_)
        | Request::MarkedBases
        | Request::TierDecision { .. }
        | Request::FileRedFinding { .. }
        | Request::FileVerdict { .. }
        | Request::ReturnFinding(_)
        | Request::RecheckAcceptance { .. }
        | Request::AskFinding { .. }
        | Request::SettleFindingHolding { .. }
        | Request::HoldingBackstop { .. }
        | Request::FailRepair { .. }
        | Request::MakingCopied { .. }
        | Request::MakingAct { .. }
        | Request::Decided { .. }
        | Request::LoadHistory { .. }
        | Request::HistoryPage { .. } => panic!("permission call"),
    };
    assert_eq!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Permission { user: 7 }));
    let result = outputs(
        &mut d,
        Event::Client(skein_forge_client::Event::Answered {
            free: 0,
            rate: None,
            call,
            cost: 1,
            result: Ok(skein_forge::api::Answer::Permission(skein_forge::api::UserPermission {
                user: 1,
                login: Box::from(b"".as_slice()),
                permission: skein_forge::api::Permission::Write,
            })),
        }),
    );
    assert!(result.is_empty());
    let next = ready(&mut d);
    assert_eq!(next.len(), 1);
    let branches = match &next[0] {
        Request::Call { call, op: skein_forge::api::Op::Read(skein_forge::api::Read::Branches { prefix }), .. } => {
            assert_eq!(prefix.as_ref(), b"temper/");
            *call
        }
        Request::Call { .. }
        | Request::LinkDisagreed { .. }
        | Request::ConversionAskDropped { .. }
        | Request::LandingUnmade { .. }
        | Request::LandingRead(_)
        | Request::StartupWarning { .. }
        | Request::HoldDropped { .. }
        | Request::LinkNoted { .. }
        | Request::PersonLinkNoted { .. }
        | Request::Waits { .. }
        | Request::CopyJudgementErased { .. }
        | Request::FollowStalled { .. }
        | Request::PartMarked { .. }
        | Request::Marked { .. }
        | Request::Resource { .. }
        | Request::Adopted { .. }
        | Request::Save { .. }
        | Request::SaveTemperRevision { .. }
        | Request::Erase { .. }
        | Request::Taken { .. }
        | Request::Refused { .. }
        | Request::ResourceRefused { .. }
        | Request::HeadRefused { .. }
        | Request::LostReadFailed { .. }
        | Request::MakeFailed { .. }
        | Request::Outcome { .. }
        | Request::ContinueRelease { .. }
        | Request::ContinueGoalBranch { .. }
        | Request::Up(_)
        | Request::Retained { .. }
        | Request::ReleaseFailed { .. }
        | Request::News { .. }
        | Request::Drift { .. }
        | Request::ProjectionEffect { .. }
        | Request::StepDependents { .. }
        | Request::CloserChecked { .. }
        | Request::WakeProcedure { .. }
        | Request::ProjectAfter { .. }
        | Request::ProjectionFailed { .. }
        | Request::GoalUntopic { .. }
        | Request::LandingNews { .. }
        | Request::WorkLanded { .. }
        | Request::CopyChangeEnded { .. }
        | Request::AskDropped { .. }
        | Request::LandingReady { .. }
        | Request::JudgeChange { .. }
        | Request::LandingDecision { .. }
        | Request::ReplayJudgement { .. }
        | Request::ChangeRelayStalled { .. }
        | Request::RelayRefusal { .. }
        | Request::ChangeDecision { .. }
        | Request::OwnerApproval { .. }
        | Request::RuleApproval { .. }
        | Request::WithdrawOwnerAsk { .. }
        | Request::Reviewed { .. }
        | Request::Read { .. }
        | Request::BriefClient { .. }
        | Request::BriefReady { .. }
        | Request::BriefReadRefused { .. }
        | Request::BriefSized { .. }
        | Request::BriefTaken { .. }
        | Request::ApplicationPart { .. }
        | Request::ApplicationDone { .. }
        | Request::OfferAccepted { .. }
        | Request::CiRepairHead { .. }
        | Request::ApplicationAgain { .. }
        | Request::FollowAnswer { .. }
        | Request::FullTableFact { .. }
        | Request::UnreadableAreas { .. }
        | Request::CatchUpLanding { .. }
        | Request::CatchUpMade { .. }
        | Request::MarkedForges
        | Request::Connect { .. }
        | Request::Replace { .. }
        | Request::Manifest { .. }
        | Request::AdoptAccess { .. }
        | Request::WelcomeRepository { .. }
        | Request::Reachable { .. }
        | Request::LinkStart { .. }
        | Request::LinkFinish { .. }
        | Request::Install { .. }
        | Request::Accept { .. }
        | Request::CarriedUnused { .. }
        | Request::EraseCarried { .. }
        | Request::SetUp { .. }
        | Request::Bound { .. }
        | Request::PlaygroundActs { .. }
        | Request::ResetAct { .. }
        | Request::Settled { .. }
        | Request::ForgeKept(_)
        | Request::ForgeGone { .. }
        | Request::ChoosePlace { .. }
        | Request::BoxGroup { .. }
        | Request::BoxRemove { .. }
        | Request::StatusRun { .. }
        | Request::FollowRun { .. }
        | Request::CancelFollow { .. }
        | Request::TierRun { .. }
        | Request::WarmJob(_)
        | Request::MarkedBases
        | Request::TierDecision { .. }
        | Request::FileRedFinding { .. }
        | Request::FileVerdict { .. }
        | Request::ReturnFinding(_)
        | Request::RecheckAcceptance { .. }
        | Request::AskFinding { .. }
        | Request::SettleFindingHolding { .. }
        | Request::HoldingBackstop { .. }
        | Request::FailRepair { .. }
        | Request::MakingCopied { .. }
        | Request::MakingAct { .. }
        | Request::Decided { .. }
        | Request::LoadHistory { .. }
        | Request::HistoryPage { .. } => panic!("branches call"),
    };
    assert!(
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Answered {
                free: 0,
                rate: None,
                call: branches,
                cost: 1,
                result: Ok(skein_forge::api::Answer::Branches(Box::new([]))),
            })
        )
        .is_empty()
    );
    let next = ready(&mut d);
    match &next[0] {
        Request::Call { op: skein_forge::api::Op::Read(skein_forge::api::Read::Settings), .. } => {}
        Request::Call { .. }
        | Request::LinkDisagreed { .. }
        | Request::ConversionAskDropped { .. }
        | Request::LandingUnmade { .. }
        | Request::LandingRead(_)
        | Request::StartupWarning { .. }
        | Request::HoldDropped { .. }
        | Request::LinkNoted { .. }
        | Request::PersonLinkNoted { .. }
        | Request::Waits { .. }
        | Request::CopyJudgementErased { .. }
        | Request::FollowStalled { .. }
        | Request::PartMarked { .. }
        | Request::Marked { .. }
        | Request::Resource { .. }
        | Request::Adopted { .. }
        | Request::Save { .. }
        | Request::SaveTemperRevision { .. }
        | Request::Erase { .. }
        | Request::Taken { .. }
        | Request::Refused { .. }
        | Request::ResourceRefused { .. }
        | Request::HeadRefused { .. }
        | Request::LostReadFailed { .. }
        | Request::MakeFailed { .. }
        | Request::Outcome { .. }
        | Request::ContinueRelease { .. }
        | Request::ContinueGoalBranch { .. }
        | Request::Up(_)
        | Request::Retained { .. }
        | Request::ReleaseFailed { .. }
        | Request::News { .. }
        | Request::Drift { .. }
        | Request::ProjectionEffect { .. }
        | Request::StepDependents { .. }
        | Request::CloserChecked { .. }
        | Request::WakeProcedure { .. }
        | Request::ProjectAfter { .. }
        | Request::ProjectionFailed { .. }
        | Request::GoalUntopic { .. }
        | Request::LandingNews { .. }
        | Request::WorkLanded { .. }
        | Request::CopyChangeEnded { .. }
        | Request::AskDropped { .. }
        | Request::LandingReady { .. }
        | Request::JudgeChange { .. }
        | Request::LandingDecision { .. }
        | Request::ReplayJudgement { .. }
        | Request::ChangeRelayStalled { .. }
        | Request::RelayRefusal { .. }
        | Request::ChangeDecision { .. }
        | Request::OwnerApproval { .. }
        | Request::RuleApproval { .. }
        | Request::WithdrawOwnerAsk { .. }
        | Request::Reviewed { .. }
        | Request::Read { .. }
        | Request::BriefClient { .. }
        | Request::BriefReady { .. }
        | Request::BriefReadRefused { .. }
        | Request::BriefSized { .. }
        | Request::BriefTaken { .. }
        | Request::ApplicationPart { .. }
        | Request::ApplicationDone { .. }
        | Request::OfferAccepted { .. }
        | Request::CiRepairHead { .. }
        | Request::ApplicationAgain { .. }
        | Request::FollowAnswer { .. }
        | Request::FullTableFact { .. }
        | Request::UnreadableAreas { .. }
        | Request::CatchUpLanding { .. }
        | Request::CatchUpMade { .. }
        | Request::MarkedForges
        | Request::Connect { .. }
        | Request::Replace { .. }
        | Request::Manifest { .. }
        | Request::AdoptAccess { .. }
        | Request::WelcomeRepository { .. }
        | Request::Reachable { .. }
        | Request::LinkStart { .. }
        | Request::LinkFinish { .. }
        | Request::Install { .. }
        | Request::Accept { .. }
        | Request::CarriedUnused { .. }
        | Request::EraseCarried { .. }
        | Request::SetUp { .. }
        | Request::Bound { .. }
        | Request::PlaygroundActs { .. }
        | Request::ResetAct { .. }
        | Request::Settled { .. }
        | Request::ForgeKept(_)
        | Request::ForgeGone { .. }
        | Request::ChoosePlace { .. }
        | Request::BoxGroup { .. }
        | Request::BoxRemove { .. }
        | Request::StatusRun { .. }
        | Request::FollowRun { .. }
        | Request::CancelFollow { .. }
        | Request::TierRun { .. }
        | Request::WarmJob(_)
        | Request::MarkedBases
        | Request::TierDecision { .. }
        | Request::FileRedFinding { .. }
        | Request::FileVerdict { .. }
        | Request::ReturnFinding(_)
        | Request::RecheckAcceptance { .. }
        | Request::AskFinding { .. }
        | Request::SettleFindingHolding { .. }
        | Request::HoldingBackstop { .. }
        | Request::FailRepair { .. }
        | Request::MakingCopied { .. }
        | Request::MakingAct { .. }
        | Request::Decided { .. }
        | Request::LoadHistory { .. }
        | Request::HistoryPage { .. } => panic!("settings follows collision read"),
    }
}

#[test]
fn adoption_without_ci_refuses_an_empty_check_policy() {
    let mut d = domain();
    let request = Adoption {
        project: 5,
        home: true,
        forge: REPO.forge,
        host: Box::from(&b"forge.example"[..]),
        owner: Box::from(&b"org"[..]),
        name: Box::from(&b"repo"[..]),
        prefix: Box::from(&b"temper/"[..]),
        role: Role::Owned,
        landing: Box::from(&b"main"[..]),
        ci: false,
        checks: Box::new([]),
    };
    assert_eq!(
        fixtures::begin_adoption(&mut d, Token::new(5), request).as_ref(),
        &[Request::Adopted { reply_to: Token::new(5), result: Err(skein_forge::api::Error::Refused) }]
    );
    assert!(ready(&mut d).is_empty());
}

#[test]
fn restored_ci_subscriptions_are_read_in_the_fresh_step_and_delay_its_completion() {
    let mut d = domain();
    let repository = Repository { home: false, ..adopted() };
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Subscription(Subscriber {
                named: false,
                task: 7,
                number: 1,
                topic: Topic::Ci { repository: REPO, head: [4; 32] },
                own_change: None,
                goal_tasks: None,
                paths: Box::new([]),
            }),
        },
    );
    assert_eq!(
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }).as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Restored })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ]
    );
    let fresh = beyond_client_saves(outputs_raw(&mut d, Event::CatchUp));
    assert_eq!(
        fresh.as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Settled })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ],
        "the subscription read delays only the fresh half"
    );
    let calls = ready(&mut d);
    let Request::Call { call, op: skein_forge::api::Op::Read(skein_forge::api::Read::Checks { commit }), .. } =
        &calls[0]
    else {
        panic!("CI checks requested in fresh step")
    };
    assert_eq!(*commit, [4; 32]);
    // The landing branch's fresh read is the other half, answered as the client sends it.
    let done = fixtures::answer(&mut d, *call, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    assert!(done.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: RestartStage::ReadAfresh
    }))));
}

#[test]
fn ci_reads_retry_and_a_forge_answer_refreshes_only_its_subscriptions() {
    use skein_forge::api::{Error, Op, Read};
    let mut d = Domain::new(
        &LIMITS,
        4,
        Config {
            push: None,
            namespace: b"test".as_slice().into(),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 7 }]),
        },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured(),
        false,
    )
    .expect("two forges");
    let mut env = env();
    env.limits.client.read_attempts = 1;
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut second = adopted();
    second.provider.forge = 2;
    second.home = false;
    outputs(&mut d, Event::Restore { record: Stored::Repository(second) });
    for (number, repository, head) in [
        (1, REPO, fixtures::HEAD),
        (2, REPO, fixtures::BASE),
        (3, skein_forge::api::Repository { forge: 2, repository: 2 }, [5; 32]),
    ] {
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Subscription(Subscriber {
                    named: false,
                    task: 7,
                    number,
                    topic: Topic::Ci { repository, head },
                    own_change: None,
                    goal_tasks: None,
                    paths: Box::new([]),
                }),
            },
        );
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    for _ in 0_u32..3 {
        let (call, _) = fixtures::next_at(&mut d, &env);
        fixtures::answer_at(&mut d, &env, call, Ok(fixtures::checks(skein_forge::api::Check::Pending)));
    }

    outputs(
        &mut d,
        Event::Hint {
            hint: skein_forge::api::Hint {
                repository: REPO,
                change: skein_forge::api::Change::Commit(fixtures::HEAD),
                key: None,
            },
        },
    );
    let (failed, op) = fixtures::next_at(&mut d, &env);
    assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::HEAD }));
    fixtures::answer_at(&mut d, &env, failed, Err(Error::Unavailable));
    fixtures::advance(&mut d, &mut env, CLIENT.backoff);
    let (retried, retry_op) = fixtures::next_at(&mut d, &env);
    assert_eq!(retry_op, op, "a failed Checks stays pending");
    let green = fixtures::answer_at(&mut d, &env, retried, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    let mut passed = false;
    for request in &green {
        if let Request::Save { record: Stored::Ci(CiState { status: skein_forge::api::Ci::Passed, .. }), .. } = request
        {
            passed = true;
        }
    }
    assert!(passed, "green is read without a delivery: {green:?}");
    // Recovery rereads every head on this forge, including the subscription
    // without an outstanding read, but never the other forge.
    let mut refreshed = skein_lib::List::with_capacity(6);
    for _ in 0_u32..6 {
        let mut out = Queue::uncapped();
        resume(&mut d, &env, &mut out);
        for request in &out {
            if let Request::Call { call, repository, op: Op::Read(Read::Checks { commit }) } = request {
                refreshed.push((*repository, *commit)).expect("one recovery refresh per head");
                fixtures::answer_at(&mut d, &env, *call, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
            }
        }
    }
    assert!(refreshed.as_slice().contains(&(REPO, fixtures::BASE)), "forge back rereads its other head: {refreshed:?}");
    for (repo, _) in &refreshed {
        assert_eq!(repo.forge, REPO.forge, "another forge is not refreshed");
    }
}

#[test]
fn ci_recovery_rereads_an_older_checks_snapshot_after_it_finishes() {
    use skein_forge::api::{Check, Error, Op, Read};
    let mut d = domain();
    let mut env = env();
    env.limits.client.read_attempts = 1;
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for (number, head) in [(1, fixtures::HEAD), (2, fixtures::BASE)] {
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Subscription(Subscriber {
                    named: false,
                    task: 7,
                    number,
                    topic: Topic::Ci { repository: REPO, head },
                    own_change: None,
                    goal_tasks: None,
                    paths: Box::new([]),
                }),
            },
        );
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let (failed, failed_op) = fixtures::next_at(&mut d, &env);
    let (older, older_op) = fixtures::next_at(&mut d, &env);
    fixtures::answer_at(&mut d, &env, failed, Err(Error::Unavailable));
    fixtures::advance(&mut d, &mut env, CLIENT.backoff);
    let (again, op) = fixtures::next_at(&mut d, &env);
    assert_eq!(op, failed_op);
    fixtures::answer_at(&mut d, &env, again, Ok(fixtures::checks(Check::Passed)));
    fixtures::answer_at(&mut d, &env, older, Ok(fixtures::checks(Check::Pending)));
    let mut refreshed = skein_lib::List::with_capacity(2);
    for _ in 0_u32..2 {
        let (call, op) = fixtures::next_at(&mut d, &env);
        assert!(matches!(op, Op::Read(Read::Checks { .. })));
        refreshed.push(op).expect("both subscriptions read after recovery");
        fixtures::answer_at(&mut d, &env, call, Ok(fixtures::checks(Check::Passed)));
    }
    assert!(refreshed.as_slice().contains(&failed_op));
    assert!(refreshed.as_slice().contains(&older_op), "an old pending snapshot cannot stand in for a recovery read");
}

#[test]
fn a_never_sent_write_is_committed_again_with_the_same_identity_after_growing_waits() {
    use skein_forge::api::{Answer, Error, Op};
    let (mut d, mut call) = fixtures::opening();
    let mut env = env();
    env.limits.client.write_attempts = 1;
    let original = d.entries.get(&fixtures::OPEN).expect("opening entry").entry.clone();
    for seconds in [1, 2, 4] {
        let out = fixtures::answer_at(&mut d, &env, call, Err(Error::Unavailable));
        for request in &out {
            assert!(
                !matches!(request, Request::Outcome { .. } | Request::ChangeDecision { .. }),
                "no task failure: {out:?}"
            );
        }
        assert_eq!(d.change(fixtures::CHANGE).expect("change").pending, Some(fixtures::OPEN));
        let ready = fixtures::advance(&mut d, &mut env, Duration::from_secs(seconds));
        for request in &ready {
            if let Request::Save { release: Some(entry), .. } = request {
                let mut out = Queue::uncapped();
                step(&mut d, &env, Event::Committed { entry: *entry }, &mut out);
            }
        }
        let (clock, op) = fixtures::next_at(&mut d, &env);
        assert!(matches!(op, Op::Read(_)), "a new never-sent entry reads its clock");
        fixtures::answer_at(
            &mut d,
            &env,
            clock,
            Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env.now }),
        );
        let (next, op) = fixtures::next_at(&mut d, &env);
        assert_eq!(op, Op::Write(original.effect.write.clone()), "same purpose and key");
        call = next;
    }
    let out = fixtures::answer_at(&mut d, &env, call, Ok(Answer::Created(1)));
    let mut made = false;
    for request in &out {
        if let Request::Outcome { outcome: skein_forge_client::Outcome::Made { .. }, .. } = request {
            made = true;
        }
    }
    assert!(made, "one opening effect completes");
    assert_eq!(
        d.change(fixtures::CHANGE).expect("opened").effect,
        temper_engine_domain_forge_change::EffectResult::Made
    );
    assert_eq!(d.change(fixtures::CHANGE).expect("opened").pending, None);
}

#[test]
fn remaking_a_never_sent_entry_keeps_later_entry_numbers_and_makes_each_once() {
    use skein_forge::api::{Answer, Error, Op};
    let (mut d, first) = fixtures::opening();
    let mut env = env();
    env.limits.client.write_attempts = 1;
    let reset = fixtures::answer_at(&mut d, &env, first, Err(Error::Unavailable));
    let mut saved_reset = false;
    for request in &reset {
        if let Request::Save { release: None, record: Stored::Entry { entry, held: false }, .. } = request {
            assert_eq!(entry.number, fixtures::OPEN);
            assert_eq!((entry.start, entry.attempt, entry.failures), (None, None, 0));
            saved_reset = true;
        }
    }
    assert!(saved_reset, "restart cannot find a known-never-sent attempt");
    let later = fixtures::OPEN + 1;
    outputs(&mut d, Event::Enqueue { entry: status(later, 7) });
    outputs(&mut d, Event::Committed { entry: later });
    let (clock, _) = fixtures::next_at(&mut d, &env);
    fixtures::answer_at(
        &mut d,
        &env,
        clock,
        Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env.now }),
    );
    let (later_call, later_op) = fixtures::next_at(&mut d, &env);
    assert_eq!(later_op, Op::Write(status(later, 7).effect.write));
    let due = fixtures::advance(&mut d, &mut env, CLIENT.backoff);
    let mut commit = false;
    for request in &due {
        if let Request::Save { release: Some(number), .. } = request {
            assert_eq!(*number, fixtures::OPEN);
            commit = true;
        }
    }
    assert!(commit);
    let mut out = Queue::uncapped();
    step(&mut d, &env, Event::Committed { entry: fixtures::OPEN }, &mut out);
    let (clock, _) = fixtures::next_at(&mut d, &env);
    fixtures::answer_at(
        &mut d,
        &env,
        clock,
        Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env.now }),
    );
    let (first_call, first_op) = fixtures::next_at(&mut d, &env);
    assert!(matches!(first_op, Op::Write(skein_forge::api::Write::OpenPull { .. })));
    let first = fixtures::answer_at(&mut d, &env, first_call, Ok(Answer::Created(1)));
    let second = fixtures::answer_at(&mut d, &env, later_call, Ok(Answer::Done));
    let mut made = skein_lib::List::with_capacity(2);
    for requests in [&first, &second] {
        for request in requests {
            if let Request::Outcome { entry, outcome: skein_forge_client::Outcome::Made { .. }, .. } = request {
                made.push(*entry).expect("one effect each");
            }
        }
    }
    assert_eq!(made.as_slice(), &[fixtures::OPEN, later]);
    assert!(d.entries.is_empty());
}

#[test]
fn workspace_items_are_sized_context_is_read_only_and_saved_work_starts_the_next_run() {
    let mut d = domain();
    let mut repository = adopted();
    repository.role = Role::Context;
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let item = d
        .workspace_item(items::Seed {
            project: 5,
            modify: false,
            task: 7,
            parent: None,
            repository: REPO,
            run_branch: Box::from(&b"temper/7/r7"[..]),
            saved_branch: Some(Box::from(&b"temper/7/s7"[..])),
        })
        .expect("item");
    assert_eq!(item.start, items::Start::Saved(Box::from(&b"temper/7/s7"[..])));
    assert!(item.push.is_none());
    assert!(item.bytes > 0);
    assert_eq!(d.context_repositories(5, 1).expect("bounded context").len(), 1);
    assert!(d.context_repositories(5, 0).is_none());
}

// Each repository's git identity is the configured credential of its forge
// (protocol/credentials.md; brief D10).
#[test]
fn a_workspace_item_names_its_forges_git_identity() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let item = d
        .workspace_item(items::Seed {
            project: 5,
            modify: false,
            task: 7,
            parent: None,
            repository: REPO,
            run_branch: Box::from(&b"temper/7/r7"[..]),
            saved_branch: None,
        })
        .expect("item");
    assert_eq!(item.credential, Some(1));
}

#[test]
fn named_resource_reports_distinguish_private_branches_context_and_shared_landings() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let private = branch();
    assert_eq!(d.resource_facts(&private), Some((Access::Owned, resources::HoldKind::Exclusive { wait: true })));
    let shared = Name { what: What::Branch(Box::new([Box::from(&b"main"[..])])), ..private.clone() };
    assert_eq!(d.resource_facts(&shared), Some((Access::Participant, resources::HoldKind::Shared)));
    let report = outputs(&mut d, Event::Names { task: 7, resources: Box::new([private.clone()]) });
    assert!(report.contains(&Request::Resource {
        project: 5,
        name: private.clone(),
        role: Access::Owned,
        hold: resources::HoldKind::Exclusive { wait: true }
    }));
    let mut context = adopted();
    context.role = Role::Context;
    outputs(&mut d, Event::Restore { record: Stored::Repository(context) });
    assert_eq!(d.resource_facts(&private), Some((Access::Context, resources::HoldKind::Shared)));
    assert_eq!(
        outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: private, from: None }).as_ref(),
        &[Request::Refused { task: 7 }]
    );
}

#[test]
fn native_effect_rows_keep_the_clients_recovery_promises() {
    use skein_forge::api::Write;
    let empty = || Box::<[u8]>::default();
    let writes = [
        (3, EffectForm::Creation, Write::OpenPull { title: empty(), body: empty(), head: empty(), base: empty() }),
        (10, EffectForm::Set, Write::Edit { number: 1, title: None, body: None }),
        (11, EffectForm::Transition, Write::Update { number: 1, style: skein_forge::api::UpdateStyle::Merge }),
        (4, EffectForm::Transition, Write::Merge { number: 1, head: [1; 32], how: skein_forge::api::MergeHow::Style }),
        (12, EffectForm::Set, Write::Close { number: 1 }),
        (12, EffectForm::Set, Write::Reopen { number: 1 }),
        (
            5,
            EffectForm::Creation,
            Write::Review { number: 1, key: empty(), verdict: skein_forge::api::Verdict::Approve, body: empty() },
        ),
        (7, EffectForm::Creation, Write::Post { number: 1, key: empty(), body: empty() }),
        (
            6,
            EffectForm::Set,
            Write::Status {
                commit: [1; 32],
                context: empty(),
                check: skein_forge::api::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            },
        ),
        (8, EffectForm::Creation, Write::CreateIssue { key: empty(), title: empty(), body: empty() }),
        (13, EffectForm::Set, Write::Edit { number: 1, title: None, body: None }),
        (13, EffectForm::Set, Write::Close { number: 1 }),
        (13, EffectForm::Set, Write::Reopen { number: 1 }),
        (14, EffectForm::Set, Write::SetReviewers { number: 1, reviewers: Box::new([]) }),
        (9, EffectForm::Creation, Write::CreateBranch { branch: empty(), commit: [1; 32] }),
        (15, EffectForm::Set, Write::DeleteBranch { branch: empty() }),
    ];
    for (kind, expected_form, write) in writes {
        let (form, recovery) = effect_shape(kind).expect("native effect kind");
        assert_eq!(form, expected_form, "kind {kind}");
        let expected = match skein_forge_client::recovery(&write) {
            skein_forge_client::Recovery::Keyed => Recovery::Keyed,
            skein_forge_client::Recovery::Conditional => Recovery::Conditional,
            skein_forge_client::Recovery::Idempotent => Recovery::Idempotent,
            skein_forge_client::Recovery::Unrecoverable => Recovery::Unrecoverable,
        };
        assert_eq!(recovery, expected, "kind {kind}");
    }
}

/// An issue creation whose lifetime ran out unanswered: unrecoverable, it
/// is held for a person (domain/forge/effects.md, 1).
fn held_issue() -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        queued: false,
        number: 11,
        task: 7,
        repository: REPO,
        effect: skein_forge_client::Effect {
            write: skein_forge::api::Write::CreateIssue {
                key: Box::from(&b"k"[..]),
                title: Box::from(&b"Finding"[..]),
                body: Box::from(&b"Fix"[..]),
            },
            condition: skein_forge_client::Condition::None,
        },
        start: Some(skein_forge_client::Position { at: Time::from_nanos(1), comment: 0, review: 0, review_page: 1 }),
        attempt: Some(skein_forge_client::Attempt {
            sent: Time::from_nanos(1),
            deadline: Time::from_nanos(2),
            wall: Wall::from_nanos(1),
            expires: Wall::from_nanos(2),
        }),
        failures: 1,
    }
}

/// A forge restored with the held issue creation, before its restart runs.
fn held_restored() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Entry { entry: held_issue(), held: true } });
    d
}

/// A restarted forge whose held issue creation waits for a person.
fn held_creation() -> Domain {
    let mut d = held_restored();
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d
}

#[test]
fn a_held_effect_survives_a_restart_out_of_the_clients_outbox() {
    let mut d = held_restored();
    assert_eq!(
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }).as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Restored })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ]
    );
    // The landing branch's fresh read ends the restart's reads (`ReadAfresh`) once answered.
    assert_eq!(
        beyond_client_saves(outputs_raw(&mut d, Event::CatchUp)).as_ref(),
        &[
            Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done { stage: RestartStage::Settled })),
            Request::MarkedForges,
            Request::Marked { tasks: Box::new([changes_subject(5)]) },
        ]
    );
    settle_landing(&mut d, &env());
    // Nothing is looked for: the client never had the held entry.

    assert!(ready(&mut d).is_empty());
    let mut limits = LIMITS;
    limits.entries = 1;
    assert!(!d.effect_room(&limits), "the held entry keeps its room");
}

#[test]
fn a_held_effect_settled_as_not_made_is_erased_and_reported() {
    let mut d = held_creation();
    assert_eq!(
        outputs(&mut d, Event::Resolve { entry: 11, again: false }).as_ref(),
        &[
            Request::Erase { key: Key::Entry(11) },
            Request::Up(contract::Up::Effects(contract::effects::Up::Outbox {
                entry: 11,
                task: 7,
                outcome: contract::effects::OutboxOutcome::NotMade,
                account: None,
            }))
        ]
    );
}

#[test]
fn a_held_effect_asked_again_is_looked_for_first_even_with_an_otherwise_full_outbox() {
    let mut d = held_creation();
    for number in 12..19 {
        outputs(&mut d, Event::Enqueue { entry: status(number, 8) });
        outputs(&mut d, Event::Committed { entry: number });
    }
    assert!(!d.effect_room(&LIMITS), "the outbox is full");
    assert_eq!(
        outputs(&mut d, Event::Resolve { entry: 11, again: true }).as_ref(),
        &[Request::Save {
            read_afresh: None,
            release: None,
            record: Stored::Entry { entry: held_issue(), held: false }
        }]
    );
    assert_eq!(
        ready(&mut d).as_ref(),
        &[Request::Call {
            // The landing branch's fresh read took the first.
            call: Token::new(2),
            repository: REPO,
            op: skein_forge::api::Op::Read(skein_forge::api::Read::Items {
                single: false,
                since: Time::from_nanos(1),
                page: 1,
                kind: Some(skein_forge::api::Kind::Issue),
            }),
        }]
    );
}

fn settling_release(comment: Option<Box<[u8]>>) -> ReleaseRow {
    ReleaseRow {
        room: None,
        task: 7,
        root: 7,
        ending: ReleaseEnding::Done,
        close_pull: None,
        comment,
        pending: None,
        failed: false,
        effects_settled: false,
        releasing: false,
    }
}

// Measured peak: 42 bytes; 25% headroom, rounded up to two significant digits.
const COMMENT_AND_BRANCH_HEAP_CEILING: u64 = 53;

#[test]
fn a_release_payload_counts_its_comment_and_pending_branch() {
    const COMMENT_BYTES: u64 = 3; // "why".
    let meter = skein_world::domain::heap::Meter::new();
    meter.start();
    let mut row = settling_release(Some(Box::from(b"why".as_slice())));
    assert_eq!(stored_bytes(&Stored::Release(row.clone())), Some(COMMENT_BYTES));
    row.pending = Some((20, Some(run_branch(b"7"))));
    let measured = meter.end();
    meter.check(measured, COMMENT_AND_BRANCH_HEAP_CEILING, &"release payload");
    core::hint::black_box(&row);
}

#[test]
fn closing_a_task_settles_its_held_effect_not_made_and_frees_its_room() {
    let mut d = held_creation();
    for number in 12..19 {
        outputs(&mut d, Event::Enqueue { entry: status(number, 8) });
    }
    let row = settling_release(None);
    assert_eq!(
        outputs(&mut d, Event::SettleEffects { task: 7, root: 7, ending: ReleaseEnding::Done }).as_ref(),
        &[
            Request::Save { read_afresh: None, release: None, record: Stored::Release(row.clone()) },
            Request::Erase { key: Key::Entry(11) },
            Request::Up(contract::Up::Effects(contract::effects::Up::Outbox {
                entry: 11,
                task: 7,
                outcome: contract::effects::OutboxOutcome::NotMade,
                account: None,
            })),
            Request::ContinueRelease { task: 7 },
        ]
    );
    assert_eq!(
        outputs(&mut d, Event::Enqueue { entry: status(19, 8) }).as_ref(),
        &[Request::Save {
            read_afresh: None,
            release: Some(19),
            record: Stored::Entry { entry: status(19, 8), held: false }
        }]
    );
    let settled = ReleaseRow { effects_settled: true, ..row };
    assert_eq!(
        outputs(&mut d, Event::ContinueRelease { task: 7, entry: 20 }).as_ref(),
        &[
            Request::Save { read_afresh: None, release: None, record: Stored::Release(settled) },
            Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task: 7 })),
        ]
    );
}

fn run_branch(task: &[u8]) -> Name {
    Name { forge: 1, repository: 2, what: What::Branch(Box::new([Box::from(&b"temper"[..]), Box::from(task)])) }
}

/// A ready forge whose run 9 writes four branches the forge last saw at
/// commit 2, each held by its own task: their reads fill the client's table.
fn four_writers() -> Domain {
    let mut d = active_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for (holder, task) in [(7, b"7".as_slice()), (8, b"8"), (10, b"10"), (11, b"11")] {
        let name = run_branch(task);
        let head = BranchHead { name: name.clone(), commit: [2; 32], owned: true };
        outputs(&mut d, Event::Restore { record: Stored::BranchHead(head) });
        outputs(&mut d, Event::Hold { entry: 0, task: holder, resource: name.clone(), from: None });
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 9,
                attempt: 1,
                writes: Box::new([name]),
                holders: Box::new([holder]),
            },
        );
    }
    d
}

fn press_lost_reads(d: &mut Domain) -> Token {
    outputs(
        d,
        Event::Client(skein_forge_client::Event::Read {
            owner: Token::new(50),
            repository: REPO,
            read: skein_forge::api::Read::Branch { branch: b"other".as_slice().into() },
        }),
    );
    outputs(d, Event::Lost { task: 9, attempt: 1 });
    assert_eq!(d.inspection_lost_read_waiters().as_ref(), &[9]);
    let (first, op) = fixtures::next_call(d);
    assert_eq!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: b"other".as_slice().into() }));
    first
}

fn admit_waiting_slot_read(d: &mut Domain, first: Token) -> Token {
    let commit = Ok(skein_forge::api::Answer::Commit([2; 32]));
    fixtures::answer(d, first, commit.clone());
    for _ in 0..CLIENT.pending.saturating_mul(2) {
        for request in ready(d) {
            if let Request::Call { call, op, .. } = request {
                if op
                    == skein_forge::api::Op::Read(skein_forge::api::Read::Branch {
                        branch: b"temper/8".as_slice().into(),
                    })
                {
                    return call;
                }
                fixtures::answer(d, call, commit.clone());
            }
        }
    }
    panic!("the waiting slot's read must be admitted when room frees")
}

// A lost writer's slot is freed only once its branch is read afresh
// (jig's domain/tasks/holds.md, 3): a read refused for want of room in the
// client waits, and is asked again once room frees, rather than given up.
#[test]
fn a_lost_writers_read_refused_for_room_is_asked_again_when_room_frees() {
    let mut d = four_writers();
    let first = press_lost_reads(&mut d);
    admit_waiting_slot_read(&mut d, first);
    assert!(d.inspection_lost_read_waiters().is_empty());
}

#[test]
fn a_lost_writers_fresh_read_releases_the_slot_but_proves_no_unadmitted_write() {
    use skein_forge::api::{Answer, Error, Op, Read};
    for result in [Ok(Answer::Commit(fixtures::HEAD)), Err(Error::Missing), Err(Error::Refused)] {
        let mut d = active_domain();
        let name = run_branch(b"7");
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::BranchHead(BranchHead { name: name.clone(), commit: fixtures::BASE, owned: true }),
            },
        );
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    name: name.clone(),
                    task: 7,
                    writer: Some(Writer::Run { task: 9, attempt: 1 }),
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    drift: None,
                }),
            },
        );
        outputs(&mut d, Event::Lost { task: 9, attempt: 1 });
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/7".as_slice().into() }));
        let failed = result == Err(Error::Refused);
        let requests = fixtures::answer(&mut d, call, result);
        let hold = d.hold(&name).expect("hold");
        assert_eq!(hold.writer, if failed { Some(Writer::Lost { task: 9, attempt: 1 }) } else { None });
        assert!(hold.drift.is_none());
        assert_eq!(d.branch_head(&name), Some(fixtures::BASE));
        let mut failure = false;
        for request in requests {
            if let Request::LostReadFailed { task: 9, .. } = request {
                failure = true;
            }
        }
        assert_eq!(failure, failed);
        assert!(ready(&mut d).is_empty(), "no follow-up forward comparison");
    }
}

#[test]
fn a_release_waits_for_its_lost_writers_reread_even_after_restart() {
    for restart in [false, true] {
        for refused in [false, true] {
            let mut d = domain();
            outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
            outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
            outputs(&mut d, Event::CatchUp);

            let name = run_branch(b"7");
            outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: name.clone(), from: None });
            outputs(
                &mut d,
                Event::Claim {
                    designs: Box::new([]),
                    task: 9,
                    attempt: 1,
                    writes: Box::new([name.clone()]),
                    holders: Box::new([7]),
                },
            );
            outputs(&mut d, Event::Lost { task: 9, attempt: 1 });
            let (mut call, _) = fixtures::next_call(&mut d);
            assert_eq!(d.hold(&name).unwrap().writer, Some(Writer::Lost { task: 9, attempt: 1 }));
            let closing = outputs(
                &mut d,
                Event::Release { task: 7, root: 7, ending: ReleaseEnding::Done, reason: None, entry: 20 },
            );
            assert!(!release_failed(&closing, 7), "wait for the reread");
            if restart {
                let hold = d.hold(&name).unwrap().clone();
                d = domain();
                outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
                outputs(&mut d, Event::Restore { record: Stored::Hold(hold) });
                for request in closing {
                    if let Request::Save { record: row @ Stored::Release(_), .. } = request {
                        outputs(&mut d, Event::Restore { record: row });
                    }
                }
                outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
                outputs(&mut d, Event::CatchUp);
                (call, _) = fixtures::next_call(&mut d);
            }
            let error = if refused { skein_forge::api::Error::Refused } else { skein_forge::api::Error::Missing };
            let answered = fixtures::answer(&mut d, call, Err(error));
            if refused {
                assert!(release_failed(&answered, 7));
                assert!(!answered.contains(&Request::ContinueRelease { task: 7 }));
            } else {
                assert!(!release_failed(&answered, 7));
                assert!(answered.contains(&Request::ContinueRelease { task: 7 }));
                assert_eq!(d.hold(&name).unwrap().writer, None);
                let continued = outputs(&mut d, Event::ContinueRelease { task: 7, entry: 21 });
                let mut deleting = false;
                for request in continued {
                    if let Request::Save { record: Stored::Entry { entry, .. }, .. } = request
                        && let skein_forge::api::Write::DeleteBranch { branch } = entry.effect.write
                    {
                        assert_eq!(entry.task, 7);
                        assert_eq!(branch.as_ref(), b"temper/7");
                        deleting = true;
                    }
                }
                assert!(deleting, "release enqueues its branch deletion");
            }
        }
    }
}

/// Restart rebuilds the fresh read from the durable lost writer alone.
fn restarted_lost_writer() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: run_branch(b"7"),
                task: 7,
                writer: Some(Writer::Lost { task: 9, attempt: 1 }),
                drift: None,
            }),
        },
    );
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d
}

#[test]
fn a_failed_goals_lost_writer_reports_its_read_failure() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let name = run_branch(b"7");
    outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: name.clone(), from: None });
    outputs(
        &mut d,
        Event::Claim {
            designs: Box::new([]),
            task: 7,
            attempt: 4,
            writes: Box::new([name.clone()]),
            holders: Box::new([]),
        },
    );
    assert!(d.change(7).is_none(), "a goal has no change procedure");
    outputs(&mut d, Event::Lost { task: 7, attempt: 4 });
    let answered = fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Refused));
    assert!(!answered.contains(&Request::Refused { task: 7 }), "a failed run needs its reread cause");
    assert!(answered.contains(&Request::LostReadFailed {
        task: 7,
        attempt: 4,
        resource: name.clone(),
        reason: Box::from(b"forge policy refused the operation".as_slice()),
    }));
    assert_eq!(d.hold(&name).unwrap().writer, Some(Writer::Lost { task: 7, attempt: 4 }));
}

#[test]
fn a_task_can_claim_its_own_stale_writer() {
    for lost in [false, true] {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let name = run_branch(b"7");
        outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: name.clone(), from: None });
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 7,
                attempt: 4,
                writes: Box::new([name.clone()]),
                holders: Box::new([]),
            },
        );
        if lost {
            outputs(&mut d, Event::Lost { task: 7, attempt: 4 });
        }
        let claimed = outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 7,
                attempt: 5,
                writes: Box::new([name.clone()]),
                holders: Box::new([]),
            },
        );
        assert!(!claimed.contains(&Request::Taken { task: 7, resource: name.clone(), by: 7 }));
        assert_eq!(d.hold(&name).unwrap().writer, Some(Writer::Run { task: 7, attempt: 5 }));
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 7,
                attempt: 4,
                writes: Box::new([name.clone()]),
                holders: Box::new([]),
            },
        );
        assert_eq!(d.hold(&name).unwrap().writer, Some(Writer::Run { task: 7, attempt: 5 }));
        let other = outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 8,
                attempt: 1,
                writes: Box::new([name.clone()]),
                holders: Box::new([7]),
            },
        );
        assert!(other.contains(&Request::Taken { task: 8, resource: name.clone(), by: 7 }));
        if lost {
            let answered = fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Refused));
            assert!(!answered.contains(&Request::Refused { task: 7 }), "an old reread cannot hold the new run");
            assert!(!answered.contains(&Request::LostReadFailed {
                task: 7,
                attempt: 4,
                resource: name.clone(),
                reason: Box::from(b"forge policy refused the operation".as_slice()),
            }));
            assert_eq!(d.hold(&name).unwrap().writer, Some(Writer::Run { task: 7, attempt: 5 }));
        }
    }
}

#[test]
fn a_lost_writers_read_answered_not_connected_is_asked_again_when_its_forge_connects() {
    for result in [
        Err(skein_forge::api::Error::Missing),
        Ok(skein_forge::api::Answer::Commit([2; 32])),
        Err(skein_forge::api::Error::Refused),
    ] {
        let mut d = restarted_lost_writer();
        let waiting = fixtures::answer_next(&mut d, Err(skein_forge::api::Error::NotConnected));
        assert!(!waiting.contains(&Request::Refused { task: 9 }));
        assert_eq!(d.hold(&run_branch(b"7")).unwrap().writer, Some(Writer::Lost { task: 9, attempt: 1 }));
        assert!(!d.is_ready(), "a connection wait has no ready work");
        assert!(ready(&mut d).is_empty(), "nothing asked while disconnected");
        outputs(
            &mut d,
            Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: Box::from(b"bot".as_slice()) } },
        );
        assert!(d.is_ready());
        assert!(ready(&mut d).is_empty(), "resume first admits the waiting read");
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(
            op,
            skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: Box::from(b"temper/7".as_slice()) })
        );
        assert_eq!(d.hold(&run_branch(b"7")).unwrap().writer, Some(Writer::Lost { task: 9, attempt: 1 }));
        let refused = result == Err(skein_forge::api::Error::Refused);
        let answered = fixtures::answer(&mut d, call, result);
        assert_eq!(
            answered.contains(&Request::LostReadFailed {
                task: 9,
                attempt: 1,
                resource: run_branch(b"7"),
                reason: Box::from(b"forge policy refused the operation".as_slice()),
            }),
            refused
        );
        assert_eq!(d.hold(&run_branch(b"7")).unwrap().writer.is_some(), refused);
    }
}

#[test]
fn a_superseded_lost_attempts_proved_push_pins_only_its_undrifted_delegates_head() {
    for (writer, drifted, records, comparing) in [
        (Writer::Run { task: 9, attempt: 2 }, false, true, false),
        (Writer::Run { task: 9, attempt: 2 }, false, true, true),
        (Writer::Run { task: 9, attempt: 2 }, true, false, false),
        (Writer::Run { task: 9, attempt: 1 }, false, false, false),
        (Writer::Run { task: 8, attempt: 2 }, false, false, false),
    ] {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let name = run_branch(b"51");
        let mut row = fixtures::opening_row();
        row.change.last_head = Some([1; 32]);
        row.delegate = Some((9, temper_engine_domain_forge_change::Delegate::Resolve { base: fixtures::BASE }));
        outputs(&mut d, Event::Change { row });
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    name: name.clone(),
                    task: fixtures::CHANGE,
                    writer: Some(Writer::Run { task: 9, attempt: 1 }),
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    drift: None,
                }),
            },
        );
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::BranchHead(BranchHead { name: name.clone(), commit: [1; 32], owned: true }),
            },
        );
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        d.admit_push(
            &env(),
            &name,
            Some([1; 32]),
            [99; 32],
            Sender::Attempt { task: 9, attempt: 1 },
            &mut Queue::uncapped(),
        )
        .unwrap();
        outputs(&mut d, Event::Lost { task: 9, attempt: 1 });
        let (slot, _) = fixtures::next_call(&mut d);
        let hold = d.holds.get_mut(&name).expect("hold");
        hold.writer = Some(writer);
        hold.drift = drifted.then_some(Drift {
            at: env().wall,
            change: DriftChange::Branch { expected: [1; 32], observed: Some([88; 32]) },
        });
        let mut answered = skein_lib::List::uncapped();
        for request in fixtures::answer(&mut d, slot, Ok(skein_forge::api::Answer::Commit([99; 32]))) {
            answered.push(request).unwrap();
        }
        outputs(&mut d, Event::Finished { task: 9, attempt: 1, lost: true });
        if comparing {
            fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Commit([100; 32])));
            for request in fixtures::answer_next(
                &mut d,
                Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: false }),
            ) {
                answered.push(request).unwrap();
            }
        } else {
            for request in fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Commit([99; 32]))) {
                answered.push(request).unwrap();
            }
        }
        assert_eq!(
            d.change(fixtures::CHANGE).expect("change").change.last_head,
            Some(if records { [99; 32] } else { [1; 32] }),
            "{writer:?}, drifted={drifted}"
        );
        assert_eq!(d.hold(&name).expect("hold").writer, Some(writer));
        assert_eq!(d.hold(&name).expect("hold").drift.is_some(), drifted);
        for request in answered.as_slice() {
            assert!(
                !matches!(request, Request::Save { record: Stored::Hold(_), .. }),
                "the later slot is neither freed nor rewritten"
            );
        }
    }
}

#[test]
fn a_lost_writers_outage_keeps_the_release_waiting_without_a_hold() {
    let mut d = restarted_lost_writer();
    let mut env = env();
    env.limits.client.read_attempts = 1;
    let (call, op) = fixtures::next_at(&mut d, &env);
    let out = fixtures::answer_at(&mut d, &env, call, Err(skein_forge::api::Error::Unavailable));
    for request in &out {
        assert!(!matches!(request, Request::LostReadFailed { .. } | Request::ReleaseFailed { .. }), "{out:?}");
    }
    let releasing =
        outputs(&mut d, Event::Release { task: 7, root: 7, ending: ReleaseEnding::Cancelled, reason: None, entry: 20 });
    assert!(!release_failed(&releasing, 7));
    assert!(!releasing.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 7 }))));
    fixtures::advance(&mut d, &mut env, CLIENT.backoff);
    let (again, asked) = fixtures::next_at(&mut d, &env);
    assert_eq!(asked, op);
    let out = fixtures::answer_at(&mut d, &env, again, Err(skein_forge::api::Error::Missing));
    assert_eq!(d.hold(&run_branch(b"7")).expect("holder").writer, None);
    let mut continued = false;
    for request in &out {
        if let Request::ContinueRelease { task: 7 } = request {
            continued = true;
        }
    }
    assert!(continued, "absence answers the lost read and resumes its release");
}

#[test]
fn a_release_waits_for_its_lost_writers_read_until_its_forge_connects() {
    let mut d = restarted_lost_writer();
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::NotConnected));
    let closing =
        outputs(&mut d, Event::Release { task: 7, root: 7, ending: ReleaseEnding::Cancelled, reason: None, entry: 20 });
    assert!(!release_failed(&closing, 7));
    assert!(!closing.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 7 }))));
    assert!(outputs(&mut d, Event::ContinueRelease { task: 7, entry: 20 }).is_empty());
    assert!(!d.is_ready());
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: Box::from(b"bot".as_slice()) } },
    );
    assert!(ready(&mut d).is_empty(), "resume first admits the waiting read");
    let answered = fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Missing));
    assert!(!release_failed(&answered, 7));
    assert!(answered.contains(&Request::ContinueRelease { task: 7 }));
    let deleting = outputs(&mut d, Event::ContinueRelease { task: 7, entry: 20 });
    let mut enqueued = false;
    for request in &deleting {
        if let Request::Save { record: Stored::Entry { entry, .. }, .. } = request {
            assert_eq!(entry.task, 7);
            assert_eq!(
                entry.effect.write,
                skein_forge::api::Write::DeleteBranch { branch: Box::from(b"temper/7".as_slice()) }
            );
            enqueued = true;
        }
    }
    assert!(enqueued, "release enqueues its branch deletion");
    outputs(&mut d, Event::Committed { entry: 20 });
    // The outbox looks for this cleanup effect before making it.
    fixtures::answer_next(
        &mut d,
        Ok(skein_forge::api::Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(
        op,
        skein_forge::api::Op::Write(skein_forge::api::Write::DeleteBranch {
            branch: Box::from(b"temper/7".as_slice())
        })
    );
    let deleted = fixtures::answer(&mut d, call, Ok(skein_forge::api::Answer::Done));
    assert!(deleted.contains(&Request::ContinueRelease { task: 7 }));
    assert!(
        outputs(&mut d, Event::ContinueRelease { task: 7, entry: 21 })
            .contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 7 })))
    );
    assert!(d.hold(&run_branch(b"7")).is_none());
}

#[test]
fn another_forges_connection_does_not_ask_a_lost_writers_read_again() {
    let mut d = restarted_lost_writer();
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::NotConnected));
    outputs(
        &mut d,
        Event::Connection { forge: 2, state: Connection::Connected { id: 8, login: Box::from(b"other".as_slice()) } },
    );
    assert!(!d.is_ready());
    assert!(ready(&mut d).is_empty());
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::Connecting });
    assert!(!d.is_ready());
    assert!(ready(&mut d).is_empty());
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: Box::from(b"bot".as_slice()) } },
    );
    assert!(d.is_ready(), "its own forge's connection makes the read ready");
    assert!(ready(&mut d).is_empty(), "resume first admits the waiting read");
    let (_, op) = fixtures::next_call(&mut d);
    assert_eq!(
        op,
        skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: Box::from(b"temper/7".as_slice()) })
    );
}

#[test]
fn a_release_waits_while_its_lost_writer_is_waiting_for_read_room() {
    let mut d = four_writers();
    let first = press_lost_reads(&mut d);
    let closing =
        outputs(&mut d, Event::Release { task: 8, root: 8, ending: ReleaseEnding::Done, reason: None, entry: 20 });
    assert!(!release_failed(&closing, 8));
    assert!(!closing.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 8 }))));
    let call = admit_waiting_slot_read(&mut d, first);
    let answered = fixtures::answer(&mut d, call, Ok(skein_forge::api::Answer::Commit([2; 32])));
    assert!(answered.contains(&Request::ContinueRelease { task: 8 }));
}

#[test]
fn a_holders_release_waits_for_a_running_writer_or_a_lost_writer_without_a_read() {
    for writer in [Writer::Run { task: 9, attempt: 1 }, Writer::Lost { task: 9, attempt: 1 }] {
        let mut d = active_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    name: run_branch(b"7"),
                    task: 7,
                    writer: Some(writer),
                    drift: None,
                }),
            },
        );
        let closing =
            outputs(&mut d, Event::Release { task: 7, root: 7, ending: ReleaseEnding::Done, reason: None, entry: 20 });
        assert!(!release_failed(&closing, 7));
        assert!(!closing.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: 7 }))));
        assert_eq!(d.hold(&run_branch(b"7")).unwrap().writer, Some(writer));
    }
}

#[test]
fn bounded_words_keep_the_requested_edge() {
    for (tail, gathered, cut) in [(true, b"cdefghij", b"ghij"), (false, b"abcdefgh", b"abcd")] {
        let mut words = brief::BriefWords::with_capacity(8, tail);
        brief::append(&mut words, b"abcdefghij");
        assert_eq!(
            brief::brief_part(&words, 1, 8),
            BriefRead::Got { bytes: Box::from(&gathered[..]), left: 2 },
            "Tail: {tail}",
        );
        assert_eq!(
            brief::brief_part(&words, 1, 4),
            BriefRead::Got { bytes: Box::from(&cut[..]), left: 6 },
            "Tail: {tail}",
        );
    }
}

fn routing_domain() -> Domain {
    Domain::new(
        &LIMITS,
        4,
        Config { push: None, namespace: Box::from(b"test".as_slice()), writers: Box::new([]) },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured(),
        false,
    )
    .unwrap()
}

#[test]
fn routing_connection_states_are_volatile_and_connected_gives_the_writer_once() {
    let mut d = routing_domain();
    assert_eq!(d.connection(1), Connection::NotConnected);
    for state in [Connection::Connecting, Connection::Stopped { reason: Box::from(b"key refused".as_slice()) }] {
        assert_eq!(
            outputs(&mut d, Event::Connection { forge: 1, state: state.clone() }).as_ref(),
            [Request::MarkedForges]
        );
        assert_eq!(d.connection(1), state);
    }
    let state = Connection::Connected { id: 7, login: Box::from(b"writer".as_slice()) };
    let first = outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
    assert_eq!(
        first.as_ref(),
        [
            Request::Save {
                record: Stored::Writer(skein_forge_client::Writer { forge: 1, author: 7 }),
                release: None,
                read_afresh: None
            },
            Request::MarkedForges
        ]
    );
    assert_eq!(d.connection(1), state);
    assert_eq!(
        outputs(&mut d, Event::Connection { forge: 1, state }).as_ref(),
        [Request::MarkedForges],
        "writer given twice saves once"
    );
    let mut restarted = domain();
    outputs(
        &mut restarted,
        Event::Restore { record: Stored::Writer(skein_forge_client::Writer { forge: 1, author: 7 }) },
    );
    assert_eq!(restarted.connection(1), Connection::NotConnected, "restored writer is no connection claim");
}

fn fetching_domain() -> Domain {
    let mut d = setup_domain(&configured(), true);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Fetch) } });
    outputs(&mut d, Event::Connection { forge: 2, state: Connection::NotSetUp });
    d
}

#[test]
fn a_fetched_line_is_on_the_row_while_the_step_is_fetch() {
    let mut d = fetching_domain();
    let connection = Connection::SettingUp { step: Some(SetUpStep::Fetch) };
    for fetched in [
        SetUpFetched { binary: SetUpBinary::Forgejo, done: 10, total: Some(100) },
        SetUpFetched { binary: SetUpBinary::Forgejo, done: 20, total: Some(100) },
        SetUpFetched { binary: SetUpBinary::Runner, done: 30, total: None },
    ] {
        assert_eq!(outputs(&mut d, Event::Fetched { forge: 1, fetched }).as_ref(), [Request::MarkedForges]);
        let expected = Forges {
            full: Box::new([]),
            rows: Box::new([
                Row { fetched: Some(fetched), ..setup_row(1, Kind::Forgejo, connection.clone(), Offer::Offered, 0) },
                setup_row(2, Kind::GitHub, Connection::NotSetUp, Offer::Offered, 1),
            ]),
        };
        assert_eq!(d.forges(), expected);
        outputs(&mut d, Event::Connection { forge: 2, state: Connection::NotSetUp });
        assert_eq!(d.forges(), expected, "another forge's connection keeps this line");
    }
    let restarted = setup_domain(&configured(), true);
    for row in &restarted.forges().rows {
        assert_eq!(row.fetched, None);
    }
}

#[test]
fn a_fetched_line_at_another_step_changes_nothing() {
    let fetched = SetUpFetched { binary: SetUpBinary::Forgejo, done: 10, total: Some(100) };
    let mut d = setup_domain(&configured(), true);
    assert!(outputs(&mut d, Event::Fetched { forge: 1, fetched }).is_empty());
    for state in [
        Connection::NotConnected,
        Connection::NotSetUp,
        Connection::SettingUp { step: None },
        Connection::SettingUp { step: Some(SetUpStep::Prepare) },
        Connection::SettingUp { step: Some(SetUpStep::Run) },
        Connection::SetUpFailed { why: b"failed".as_slice().into() },
        Connection::Connecting,
        Connection::Connected { id: 7, login: b"writer".as_slice().into() },
        Connection::Stopped { reason: b"stopped".as_slice().into() },
    ] {
        outputs(&mut d, Event::Connection { forge: 1, state });
        let before = d.forges();
        assert!(outputs(&mut d, Event::Fetched { forge: 1, fetched }).is_empty());
        assert_eq!(d.forges(), before);
    }
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Fetch) } });
    let mut ended = removal::record(1, Mode::Owned);
    ended.state = ForgeState::Ended { secrets_erased: false, box_removed: false };
    d.records.insert(1, ended).unwrap();
    let before = d.forges();
    assert!(outputs(&mut d, Event::Fetched { forge: 1, fetched }).is_empty(), "an ended forge ignores fetch lines");
    assert_eq!(d.forges(), before);
}

#[test]
fn the_next_step_a_failure_and_connecting_each_drop_it() {
    for state in [
        Connection::SettingUp { step: Some(SetUpStep::Prepare) },
        Connection::SettingUp { step: Some(SetUpStep::Run) },
        Connection::SetUpFailed { why: b"failed".as_slice().into() },
        Connection::Connecting,
        Connection::SettingUp { step: Some(SetUpStep::Fetch) },
        Connection::SettingUp { step: None },
        Connection::NotConnected,
        Connection::NotSetUp,
        Connection::Connected { id: 7, login: b"writer".as_slice().into() },
        Connection::Stopped { reason: b"stopped".as_slice().into() },
    ] {
        let mut d = fetching_domain();
        let fetch = Connection::SettingUp { step: Some(SetUpStep::Fetch) };
        let fetched = SetUpFetched { binary: SetUpBinary::Runner, done: 10, total: None };
        outputs(&mut d, Event::Fetched { forge: 1, fetched });
        assert_eq!(
            outputs(&mut d, Event::Connection { forge: 1, state: state.clone() }).as_ref(),
            [Request::MarkedForges]
        );
        let row = d.forges().rows.first().unwrap().clone();
        assert_eq!(row.connection, state);
        assert_eq!(row.fetched, None);
        outputs(&mut d, Event::Connection { forge: 1, state: fetch });
        assert_eq!(d.forges().rows.first().unwrap().fetched, None, "a new fetch cannot revive the old line");
    }
}

#[test]
fn a_closed_pipe_drops_it() {
    let mut d = fetching_domain();
    let fetch = Connection::SettingUp { step: Some(SetUpStep::Fetch) };
    let fetched = SetUpFetched { binary: SetUpBinary::Forgejo, done: 10, total: Some(100) };
    outputs(&mut d, Event::Fetched { forge: 1, fetched });
    assert_eq!(outputs(&mut d, Event::BoxClosed).as_ref(), [Request::MarkedForges]);
    assert_eq!(d.fetched, None);
    assert_eq!(
        d.forges().rows.as_ref(),
        [
            Row {
                failed: Some(FailedStep::Fetch),
                ..setup_row(
                    1,
                    Kind::Forgejo,
                    Connection::SetUpFailed { why: b"the box closed the pipe".as_slice().into() },
                    Offer::NotUnderTheBox,
                    0,
                )
            },
            setup_row(2, Kind::GitHub, Connection::NotSetUp, Offer::NotUnderTheBox, 1),
        ]
    );
    assert!(outputs(&mut d, Event::Fetched { forge: 1, fetched }).is_empty());
    outputs(&mut d, Event::Connection { forge: 1, state: fetch });
    assert_eq!(d.forges().rows.first().unwrap().fetched, None);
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
fn setup_domain(forges: &[Configured], under_box: bool) -> Domain {
    Domain::new(
        &LIMITS,
        4,
        Config {
            push: None,
            namespace: Box::from(b"test".as_slice()),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 7 }]),
        },
        &[],
        forges,
        under_box,
    )
    .unwrap()
}
#[test]
fn a_configured_git_base_is_bounded_by_its_priced_pull_address_bytes() {
    let base = [b'g'; 2049];
    for length in [2048, 2049] {
        let mut forge = configured()[0].clone();
        forge.git = base.get(..length).unwrap().into();
        let result = Domain::new(
            &LIMITS,
            4,
            Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) },
            &[],
            &[forge],
            false,
        );
        if length == 2048 {
            assert!(result.is_ok(), "the priced base is admitted");
        } else {
            assert_eq!(
                result.err(),
                Some(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::exact(
                    skein_forge::api::Bound::Forge,
                    2048,
                    2049
                ))),
                "a larger base is refused before retaining it"
            );
        }
    }
}

fn setup_row(number: u16, kind: Kind, connection: Connection, offer: Offer, installation_revision: u64) -> Row {
    Row {
        catching_up: None,
        starts_with: StartsWith::Repository,
        host: Box::new([]),
        number,
        kind,
        mode: Mode::Owned,
        connection,
        failed: None,
        fetched: None,
        offer,
        first: None,
        installations: Box::new([]),
        installation_revision,
        ended: None,
        app: None,
        web: None,
        repositories: Box::new([]),
        makings: Box::new([]),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    }
}
#[test]
fn setup_rows_and_answers_agree_in_every_connection_state() {
    let not_offered = (Offer::NotOffered, Some(SetUpRefusal::NotOffered));
    let offered = (Offer::Offered, None);
    let busy = (Offer::Offered, Some(SetUpRefusal::Busy));
    let no_box = (Offer::NotUnderTheBox, Some(SetUpRefusal::NotUnderTheBox));
    let rows = [
        (Connection::NotConnected, [not_offered, not_offered]),
        (Connection::NotSetUp, [offered, no_box]),
        (Connection::SetUpFailed { why: b"failed".as_slice().into() }, [offered, no_box]),
        (Connection::SettingUp { step: None }, [busy, no_box]),
        (Connection::SettingUp { step: Some(SetUpStep::Fetch) }, [busy, no_box]),
        (Connection::SettingUp { step: Some(SetUpStep::Prepare) }, [busy, no_box]),
        (Connection::SettingUp { step: Some(SetUpStep::Run) }, [busy, no_box]),
        (Connection::Connecting, [not_offered, not_offered]),
        (Connection::Connected { id: 7, login: b"writer".as_slice().into() }, [not_offered, not_offered]),
        (Connection::Stopped { reason: b"stopped".as_slice().into() }, [not_offered, not_offered]),
    ];
    for (state, expected) in rows {
        for (under_box, (offer, refusal)) in [true, false].into_iter().zip(expected) {
            let mut d = setup_domain(&configured()[..1], under_box);
            outputs(&mut d, Event::Connection { forge: 1, state: state.clone() });
            assert_eq!(d.forges().rows.as_ref(), [setup_row(1, Kind::Forgejo, state.clone(), offer, 0)]);
            let request = Token::new(91);
            let token = Token::new(92);
            let emitted = outputs(&mut d, setup_application(1, request, token));
            match refusal {
                None => {
                    assert_eq!(
                        emitted.as_ref(),
                        [
                            Request::MarkedForges,
                            Request::SetUp {
                                forge: 1,
                                request,
                                first: SetUpFirst::Empty {
                                    playground: false,
                                    sample: false,
                                    org: b"work".as_slice().into(),
                                    repository: b"hello".as_slice().into()
                                }
                            }
                        ]
                    );
                    outputs(&mut d, Event::SetUpAnswered { forge: 1, request, answer: SetUpAnswer::SettingUp });
                    assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::SettingUp)));
                }
                Some(why) => {
                    assert_eq!(emitted.as_ref(), [Request::ApplicationDone { request, token }]);
                    assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::Refused(why))));
                }
            }
        }
    }
}
#[test]
fn setup_is_not_offered_without_owned_asked_configuration() {
    let rows: [Box<[Configured]>; 5] = [
        Box::new([Configured { mode: Mode::Connected, ..configured()[0].clone() }]),
        Box::new([Configured { mode: Mode::Managed, ..configured()[0].clone() }]),
        Box::new([Configured { mode: Mode::Fake, ..configured()[0].clone() }]),
        Box::new([Configured { asked: false, ..configured()[0].clone() }]),
        Box::new([]),
    ];
    for forges in rows {
        let mut d = setup_domain(&forges, true);
        outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
        let token = Token::new(91);
        assert_eq!(d.offer(1), Offer::NotOffered);
        assert_eq!(
            outputs(&mut d, setup_application(1, token, token)).as_ref(),
            [Request::ApplicationDone { request: token, token }]
        );
        assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::NotOffered))));
    }
}
#[test]
fn a_setup_on_another_forge_keeps_the_offer_but_answers_busy() {
    let mut d = setup_domain(&configured(), true);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Run) } });
    outputs(&mut d, Event::Connection { forge: 2, state: Connection::NotSetUp });
    let token = Token::new(91);
    assert_eq!(d.offer(2), Offer::Offered);
    assert_eq!(
        outputs(&mut d, setup_application(2, token, token)).as_ref(),
        [Request::ApplicationDone { request: token, token }]
    );
    assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::Busy))));
}
#[test]
fn closing_the_box_fails_setup_and_marks_every_offer_unavailable() {
    let mut d = setup_domain(&configured(), true);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Run) } });
    outputs(&mut d, Event::Connection { forge: 2, state: Connection::NotSetUp });
    assert_eq!(outputs(&mut d, Event::BoxClosed).as_ref(), [Request::MarkedForges]);
    assert_eq!(
        d.forges().rows.as_ref(),
        [
            Row {
                starts_with: StartsWith::Repository,
                host: Box::new([]),
                failed: Some(FailedStep::Run),
                ..setup_row(
                    1,
                    Kind::Forgejo,
                    Connection::SetUpFailed { why: b"the box closed the pipe".as_slice().into() },
                    Offer::NotUnderTheBox,
                    0,
                )
            },
            setup_row(2, Kind::GitHub, Connection::NotSetUp, Offer::NotUnderTheBox, 1),
        ]
    );
    let token = Token::new(91);
    assert_eq!(
        outputs(&mut d, setup_application(1, token, token)).as_ref(),
        [Request::ApplicationDone { request: token, token }]
    );
    assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::NotUnderTheBox))));
}
#[test]
fn configured_forges_are_bounded_at_construction() {
    fn config() -> Config {
        Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) }
    }
    let count = usize::try_from(LIMITS.forges).unwrap();
    let mut forges = skein_lib::List::with_capacity(LIMITS.forges.checked_add(1).unwrap());
    for number in 0..=count {
        forges
            .push(Configured { owned: None, number: u16::try_from(number).unwrap(), ..configured()[0].clone() })
            .unwrap();
    }
    Domain::new(&LIMITS, 4, config(), &[], &forges.as_slice()[..count], false).unwrap();
    assert_eq!(
        Domain::new(&LIMITS, 4, config(), &[], forges.as_slice(), false).unwrap_err(),
        skein_forge::api::Error::TooLarge(skein_forge::api::Excess::exact(skein_forge::api::Bound::Forge, 4, 5))
    );
}

#[test]
fn set_up_states_are_kept_as_told_and_give_no_writer() {
    let mut d = routing_domain();
    for state in [
        Connection::NotSetUp,
        Connection::SettingUp { step: None },
        Connection::SettingUp { step: Some(SetUpStep::Prepare) },
        Connection::SetUpFailed { why: Box::from(b"the box closed the pipe".as_slice()) },
    ] {
        assert_eq!(
            outputs(&mut d, Event::Connection { forge: 1, state: state.clone() }).as_ref(),
            [Request::MarkedForges]
        );
        assert_eq!(d.connection(1), state);
    }
}

#[test]
fn routing_installations_keep_their_stray_and_suspended_states_without_durable_rows() {
    let mut d = domain();
    let state = Installation { account: Some((42, Box::from(b"account".as_slice()))), stray: true, suspended: true };
    for _ in 0_u32..2 {
        assert_eq!(
            outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: Some(state.clone()) }).as_ref(),
            [Request::MarkedForges]
        );
    }
    assert_eq!(d.installation(1, 11), Some(&state));
    assert_eq!(
        outputs(&mut d, Event::Installation { forge: 1, installation: 11, state: None }).as_ref(),
        [Request::MarkedForges]
    );
    assert_eq!(d.installation(1, 11), None);
}

#[test]
fn routing_tables_take_every_installation_with_the_connection_components_bounds() {
    let mut d = domain();
    d.connection_limits(2, 8);
    for forge in 1..=2 {
        for installation in 1..=8 {
            let state = Installation { account: None, stray: true, suspended: false };
            assert_eq!(
                outputs(&mut d, Event::Installation { forge, installation, state: Some(state) }).as_ref(),
                [Request::MarkedForges]
            );
        }
    }
    assert!(d.installation(2, 8).unwrap().stray);
    assert!(crate::limits::connection_valid(2, 8));
    assert!(!crate::limits::connection_valid(u32::MAX, u32::MAX));
}

fn setup_application(forge: u16, request: Token, token: Token) -> Event {
    Event::Application {
        role: None,
        carried: None,
        request,
        token,
        retention: Duration::from_secs(60),
        ask: Ask::SetUp {
            forge: Making::Kept(forge),
            first: SetUpFirst::Empty {
                playground: false,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
            },
        },
    }
}

#[test]
fn a_setup_answer_finishes_its_application_without_a_durable_record() {
    let mut d = setup_domain(&configured(), true);
    let request = Token::new(91);
    let token = Token::new(92);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    outputs(&mut d, setup_application(1, request, token));
    assert_eq!(d.application_answer(token), None);
    let answer = SetUpAnswer::SettingUp;
    assert_eq!(
        outputs(&mut d, Event::SetUpAnswered { forge: 1, request, answer }).as_ref(),
        [Request::ApplicationDone { request, token }]
    );
    assert_eq!(d.application_answer(token), Some(Answered::SetUp(answer)));
    assert_eq!(d.connection(1), Connection::NotSetUp);
    assert_eq!(domain().application_answer(token), None, "restart keeps no setup outcome");
}

#[test]
fn a_connection_change_keeps_the_latest_setup_answer() {
    let mut d = setup_domain(&configured(), true);
    let request = Token::new(91);
    let token = Token::new(92);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    outputs(&mut d, setup_application(1, request, token));
    outputs(&mut d, Event::SetUpAnswered { forge: 1, request, answer: SetUpAnswer::SettingUp });
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SettingUp { step: Some(SetUpStep::Fetch) } });
    assert_eq!(d.application_answer(token), Some(Answered::SetUp(SetUpAnswer::SettingUp)));
}

#[test]
fn setup_answers_reserve_room_until_retention_ends() {
    let mut d = setup_domain(&configured(), true);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    for number in 1..=u64::from(LIMITS.applications) {
        let request = Token::new(number);
        outputs(&mut d, setup_application(1, request, request));
    }
    let request = Token::new(99);
    assert_eq!(
        outputs(&mut d, setup_application(1, request, request)).as_ref(),
        [Request::ApplicationAgain { request, why: jig_domain_people::Again::Busy }]
    );
    outputs(
        &mut d,
        Event::SetUpAnswered {
            forge: 1,
            request: Token::new(1),
            answer: SetUpAnswer::Refused(SetUpRefusal::NotOffered),
        },
    );
    assert_eq!(
        outputs(&mut d, setup_application(1, request, request)).as_ref(),
        [Request::ApplicationAgain { request, why: jig_domain_people::Again::Busy }]
    );
    let mut later = env();
    later.wall = Wall::from_nanos(later.wall.as_nanos() + Duration::from_secs(60).as_nanos());
    let mut out = Queue::uncapped();
    step(&mut d, &later, setup_application(1, request, request), &mut out);
    assert_eq!(d.application_answer(Token::new(1)), None, "expired answer released");
    assert_eq!(out.pop(), Some(Request::MarkedForges));
    assert_eq!(
        out.pop(),
        Some(Request::SetUp {
            forge: 1,
            request,
            first: SetUpFirst::Empty {
                playground: false,
                sample: false,
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into()
            }
        })
    );
    assert!(out.is_empty());
}

#[test]
fn a_refused_second_setup_keeps_the_first_tokens_answer() {
    let mut d = setup_domain(&configured(), true);
    d.connection_limits(2, 1);
    for forge in [1, 2] {
        outputs(&mut d, Event::Connection { forge, state: Connection::NotSetUp });
        let token = Token::new(u64::from(forge));
        outputs(&mut d, setup_application(forge, token, token));
        outputs(&mut d, Event::SetUpAnswered { forge, request: token, answer: SetUpAnswer::SettingUp });
    }
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    let request = Token::new(3);
    let requests = outputs(&mut d, setup_application(1, request, request));
    assert_eq!(requests.as_ref(), [Request::ApplicationDone { request, token: request }]);
    let answer = SetUpAnswer::Refused(SetUpRefusal::NotOffered);
    assert_eq!(d.application_answer(Token::new(1)), Some(Answered::SetUp(SetUpAnswer::SettingUp)));
    assert_eq!(d.application_answer(request), Some(Answered::SetUp(answer)));
    assert_eq!(d.application_answer(Token::new(2)), Some(Answered::SetUp(SetUpAnswer::SettingUp)));
}

#[test]
fn unconfigured_forges_keep_each_refusal_beside_the_configured_forges() {
    let mut d = setup_domain(&configured()[..1], true);
    d.connection_limits(1, 1);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    for forge in [1, 2, 3] {
        let request = Token::new(u64::from(forge));
        outputs(&mut d, setup_application(forge, request, request));
        outputs(
            &mut d,
            Event::SetUpAnswered {
                forge,
                request,
                answer: if forge == 1 {
                    SetUpAnswer::SettingUp
                } else {
                    SetUpAnswer::Refused(SetUpRefusal::NotOffered)
                },
            },
        );
    }
    assert_eq!(d.application_answer(Token::new(1)), Some(Answered::SetUp(SetUpAnswer::SettingUp)));
    assert_eq!(
        d.application_answer(Token::new(2)),
        Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::NotOffered)))
    );
    assert_eq!(
        d.application_answer(Token::new(3)),
        Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::NotOffered)))
    );
    assert_eq!(d.forges().rows.len(), 1);
}

#[test]
fn the_forges_document_orders_connections_and_every_connection_marks_it() {
    let mut d = setup_domain(&[configured()[1].clone(), configured()[0].clone()], true);
    d.connection_limits(2, 1);
    let expected = [
        setup_row(1, Kind::Forgejo, Connection::Connecting, Offer::NotOffered, 0),
        setup_row(2, Kind::GitHub, Connection::NotSetUp, Offer::Offered, 1),
    ];
    for (forge, state) in [(2, Connection::NotSetUp), (1, Connection::Connecting)] {
        assert_eq!(outputs(&mut d, Event::Connection { forge, state }).as_ref(), [Request::MarkedForges]);
    }
    assert_eq!(d.forges().rows.as_ref(), expected);
    assert_eq!(
        outputs(&mut d, Event::Connection { forge: 2, state: Connection::NotSetUp }).as_ref(),
        [Request::MarkedForges]
    );
    assert_eq!(d.forges().rows.as_ref(), expected, "the same connection marks the document without a new revision");
}

#[test]
fn a_configured_forge_without_routing_input_reads_not_connected() {
    let d = setup_domain(&configured()[..1], true);
    assert_eq!(d.forges().rows.as_ref(), [setup_row(1, Kind::Forgejo, Connection::NotConnected, Offer::NotOffered, 0)]);
}

#[test]
fn a_first_repository_is_admitted_and_retained_until_it_is_made() {
    let mut d = setup_domain(&configured(), true);
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    let request = Token::new(91);
    let token = Token::new(92);
    let emitted = outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request,
            token,
            retention: Duration::from_secs(60),
            ask: Ask::SetUp {
                forge: Making::Kept(1),
                first: SetUpFirst::Empty {
                    playground: false,
                    sample: false,
                    org: b"work".as_slice().into(),
                    repository: b"hello".as_slice().into(),
                },
            },
        },
    );
    assert_eq!(
        emitted.as_ref(),
        [
            Request::MarkedForges,
            Request::SetUp {
                forge: 1,
                request,
                first: SetUpFirst::Empty {
                    playground: false,
                    sample: false,
                    org: b"work".as_slice().into(),
                    repository: b"hello".as_slice().into()
                }
            }
        ]
    );
    assert!(d.application_answer(token).is_none());
}
#[test]
fn setup_names_are_validated_at_admission_on_both_sides_of_the_name_bound() {
    use skein_forge_setup::{given, host, limits};
    for domain_bound in [4, LIMITS.name_bytes] {
        let mut env = env();
        env.limits.name_bytes = domain_bound;
        for org in [true, false] {
            let kit_bound = if org { 40 } else { 100 };
            let bound = domain_bound.min(kit_bound);
            let mut cases = skein_lib::List::with_capacity(11);
            for length in [0, 1, bound, bound + 1, kit_bound, kit_bound + 1] {
                let mut bytes = skein_lib::Writer::new(usize::try_from(length).unwrap());
                for _ in 0..length {
                    bytes.put(b"x").unwrap();
                }
                cases.push(bytes.finish()).unwrap();
            }
            for name in [b".".as_slice(), b"..", b"a/b", b"-a", b"a._-9"] {
                cases.push(Box::from(name)).unwrap();
            }
            for name in cases.as_slice() {
                let mut d = setup_domain(&configured(), true);
                outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
                let request = Token::new(91);
                let token = Token::new(92);
                let org_name: Box<[u8]> = if org { name.clone() } else { b"o".as_slice().into() };
                let repository: Box<[u8]> = if org { b"r".as_slice().into() } else { name.clone() };
                let plan = host::Plan::Create {
                    forge: 1,
                    org: org_name.clone(),
                    repository: repository.clone(),
                    files: Box::new([]),
                };
                let kit_limits = limits::Limits {
                    orgs: 1,
                    repositories: 1,
                    reachable: 1,
                    files: 1,
                    file_bytes: 4096,
                    deadline: Duration::from_secs(120),
                    copy_deadline: Duration::from_secs(1800),
                    backoff: Duration::from_millis(100),
                    backoff_max: Duration::from_secs(5),
                };
                let accepted = given::check_create(&kit_limits, domain_bound, &plan).is_ok();
                let ask = Ask::SetUp {
                    forge: Making::Kept(1),
                    first: SetUpFirst::Empty {
                        playground: false,
                        sample: false,
                        org: org_name.clone(),
                        repository: repository.clone(),
                    },
                };
                let mut emitted = Queue::uncapped();
                step(
                    &mut d,
                    &env,
                    Event::Application {
                        role: None,
                        carried: None,
                        request,
                        token,
                        retention: Duration::from_secs(60),
                        ask,
                    },
                    &mut emitted,
                );
                if accepted {
                    assert_eq!(emitted.pop(), Some(Request::MarkedForges));
                    assert_eq!(
                        emitted.pop(),
                        Some(Request::SetUp {
                            forge: 1,
                            request,
                            first: SetUpFirst::Empty { playground: false, sample: false, org: org_name, repository }
                        })
                    );
                    assert_eq!(d.forges().rows[0].first.as_ref().unwrap().state, FirstState::Making);
                } else {
                    assert_eq!(emitted.pop(), Some(Request::ApplicationDone { request, token }));
                    assert_eq!(
                        d.application_answer(token),
                        Some(Answered::SetUp(SetUpAnswer::Refused(SetUpRefusal::Invalid)))
                    );
                    assert!(d.forges().rows[0].first.is_none());
                }
                assert!(emitted.is_empty());
            }
        }
    }
}
#[test]
fn admitted_setup_projects_its_fields_as_making_and_the_next_admission_replaces_them() {
    let mut d = setup_domain(&configured(), true);
    for (number, org, repository) in [(91, b"work".as_slice(), b"hello".as_slice()), (93, b"team", b"widget")] {
        outputs(
            &mut d,
            Event::Connection { forge: 1, state: Connection::SetUpFailed { why: b"retry".as_slice().into() } },
        );
        let request = Token::new(number);
        let token = Token::new(number + 1);
        let first = First {
            playground: false,
            sample: number == 91,
            org: org.into(),
            repository: repository.into(),
            state: FirstState::Making,
            label: Box::from(b"temper-host".as_slice()),
        };
        let ask = Ask::SetUp {
            forge: Making::Kept(1),
            first: SetUpFirst::Empty {
                playground: false,
                sample: number == 91,
                org: first.org.clone(),
                repository: first.repository.clone(),
            },
        };
        assert_eq!(
            outputs(
                &mut d,
                Event::Application {
                    role: None,
                    carried: None,
                    request,
                    token,
                    retention: Duration::from_secs(60),
                    ask
                }
            )
            .as_ref(),
            [
                Request::MarkedForges,
                Request::SetUp {
                    forge: 1,
                    request,
                    first: SetUpFirst::Empty {
                        playground: false,
                        sample: number == 91,
                        org: org.into(),
                        repository: repository.into()
                    }
                }
            ]
        );
        assert_eq!(d.forges().rows[0].first, Some(first));
        outputs(&mut d, Event::SetUpAnswered { forge: 1, request, answer: SetUpAnswer::SettingUp });
    }
}

#[test]
fn first_repository_tells_mark_made_failed_and_retry_and_ignore_absent_intents() {
    let mut d = setup_domain(&configured(), true);
    for forge in [1, 99] {
        assert!(outputs(&mut d, Event::FirstMade { forge, id: 42 }).is_empty());
        assert!(outputs(&mut d, Event::FirstFailed { forge, step: CreateStep::File }).is_empty());
    }
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::NotSetUp });
    outputs(&mut d, setup_application(1, Token::new(91), Token::new(92)));
    assert_eq!(outputs(&mut d, Event::FirstMade { forge: 1, id: 42 }).as_ref(), [Request::MarkedForges]);
    assert_eq!(d.forges().rows[0].first.as_ref().unwrap().state, FirstState::Made { id: 42 });
    for step in [CreateStep::Admin, CreateStep::Org, CreateStep::Repository, CreateStep::File] {
        assert_eq!(outputs(&mut d, Event::FirstFailed { forge: 1, step }).as_ref(), [Request::MarkedForges]);
        assert_eq!(d.forges().rows[0].first.as_ref().unwrap().state, FirstState::Failed { step });
    }
    outputs(&mut d, Event::Connection { forge: 1, state: Connection::SetUpFailed { why: b"file".as_slice().into() } });
    outputs(&mut d, setup_application(1, Token::new(93), Token::new(94)));
    assert_eq!(d.forges().rows[0].first.as_ref().unwrap().state, FirstState::Making);
}

#[test]
fn a_tag_round_trips_its_pair_at_each_halfs_bound() {
    assert_eq!(tag(1, 1), 4_294_967_297);
    assert_eq!(tag(3, 1), 12_884_901_889);
    assert_eq!(tag(u16::MAX, u32::MAX), 0x0000_ffff_ffff_ffff);
    for forge in [0, u16::MAX] {
        for repository in [0, u32::MAX] {
            assert_eq!(untag(tag(forge, repository)), Some((forge, repository)));
        }
    }
    assert_eq!(untag(0x0001_0000_0000_0000), None, "bit 48 is outside the forge identity");
    assert_eq!(untag(u64::MAX), None);
}

#[test]
fn two_forges_repositories_with_one_id_resolve_apart() {
    let mut d = domain();
    for forge in [1, 3] {
        let mut repository = adopted();
        repository.provider.forge = forge;
        repository.home = forge == 1;
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository.clone()) });
        assert_eq!(d.repository_tag(5, tag(forge, REPO.repository)).as_ref(), Some(&repository));
    }
    for forge in [1, 3] {
        let provider = skein_forge::api::Repository { forge, repository: REPO.repository };
        assert_eq!(d.repository_tag(5, tag(forge, REPO.repository)).expect("adopted repository").provider, provider);
        assert_eq!(d.repository_tag(6, tag(forge, REPO.repository)), None, "another project");
    }
    assert_eq!(d.repository_tag(5, u64::from(REPO.repository)), None, "a bare forge-local id");
    assert_eq!(d.repository_tag(5, 0x0001_0001_0000_0002), None, "invalid forge width");
}

#[test]
fn pushed_heads_match_their_own_forge_only() {
    let mut d = active_domain();
    for forge in [1, 3] {
        let mut repository = adopted();
        repository.provider.forge = forge;
        repository.home = forge == 1;
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
        let mut name = branch();
        name.forge = forge;
        outputs(&mut d, Event::Hold { entry: 0, task: 7, resource: name.clone(), from: None });
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: 9,
                attempt: 1,
                writes: Box::new([name]),
                holders: Box::new([7]),
            },
        );
    }
    for forge in [1, 3] {
        let mut expected = branch();
        expected.forge = forge;
        assert_eq!(
            d.reported_heads(
                &LIMITS,
                9,
                1,
                &[Pushed { tag: tag(forge, REPO.repository), commit: [2; 32], checked: true }]
            )
            .as_ref(),
            &[(expected, [2; 32], true)]
        );
    }
    assert!(
        d.reported_heads(&LIMITS, 9, 1, &[Pushed { tag: 0x0001_0001_0000_0002, commit: [2; 32], checked: true }])
            .is_empty()
    );
}

#[test]
fn forges_lists_web_and_only_each_forges_adoptions_for_every_kind() {
    for kind in [Kind::Forgejo, Kind::GitHub] {
        let mut d = setup_domain(
            &[Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                number: 1,
                kind,
                mode: Mode::Connected,
                asked: false,
                git: Box::new([]),
                web: Some(Box::from(b"https://forge.example".as_slice())),
                read_only: false,
            }],
            false,
        );
        let own = adopted();
        outputs(&mut d, Event::Restore { record: Stored::Repository(own.clone()) });
        let second = Repository {
            name: b"other".as_slice().into(),
            provider: skein_forge::api::Repository { repository: 3, ..own.provider },
            home: false,
            landing: b"trunk".as_slice().into(),
            ..own.clone()
        };
        outputs(&mut d, Event::Restore { record: Stored::Repository(second.clone()) });
        let mut elsewhere = own.clone();
        elsewhere.provider.forge = 2;
        outputs(&mut d, Event::Restore { record: Stored::Repository(elsewhere) });
        let rows = d.forges();
        let [row] = rows.rows.as_ref() else { panic!("one configured forge") };
        assert_eq!(row.web.as_deref(), Some(b"https://forge.example".as_slice()));
        assert_eq!(
            row.repositories.as_ref(),
            &[
                AdoptedRow {
                    owner: own.owner,
                    name: own.name,
                    project: own.project,
                    landing: Some(b"main".as_slice().into())
                },
                AdoptedRow {
                    owner: second.owner,
                    name: second.name,
                    project: second.project,
                    landing: Some(b"trunk".as_slice().into())
                },
            ],
        );
    }
}

#[test]
fn forgetting_or_restoring_an_adoption_publishes_the_forges_row() {
    let mut d = setup_domain(&[Configured { mode: Mode::Connected, ..configured()[0].clone() }], false);
    let own = adopted();
    outputs(&mut d, Event::Restore { record: Stored::Repository(own.clone()) });
    let out = outputs(&mut d, Event::ForgetAdoption { repository: own.provider, restore: None });
    assert!(out.contains(&Request::MarkedForges), "{out:?}");
    assert!(d.forges().rows[0].repositories.is_empty());
    let out = outputs(&mut d, Event::ForgetAdoption { repository: own.provider, restore: Some(own.clone()) });
    assert!(out.contains(&Request::MarkedForges), "{out:?}");
    assert_eq!(d.forges().rows[0].repositories.len(), 1);
}

#[test]
fn forges_carry_owned_startup_details_for_the_owned_row_alone() {
    let owned = Owned {
        forgejo: b"17.0.0".as_slice().into(),
        runner: Some(b"13.2.0".as_slice().into()),
        password: b"/fake/forge/person_password".as_slice().into(),
    };
    let configs = [
        Configured { owned: Some(owned.clone()), ..configured()[0].clone() },
        Configured { owned: None, mode: Mode::Managed, ..configured()[1].clone() },
    ];
    let domain = setup_domain(&configs, true);
    let rows = domain.forges().rows;
    assert_eq!(rows[0].owned, Some(owned));
    assert_eq!(rows[1].owned, None);
}

#[test]
fn setup_failures_name_the_held_step_until_state_changes() {
    let tell = |state| Event::Connection { forge: 1, state };
    let failure = Connection::SetUpFailed { why: b"stopped".as_slice().into() };
    let fetch = Connection::SettingUp { step: Some(SetUpStep::Fetch) };
    let prepare = Connection::SettingUp { step: Some(SetUpStep::Prepare) };
    let run = Connection::SettingUp { step: Some(SetUpStep::Run) };
    let connected = Connection::Connected { id: 7, login: b"temper".as_slice().into() };
    let stopped = Connection::Stopped { reason: b"stopped".as_slice().into() };
    let rows: [(Box<[Event]>, Option<FailedStep>); 22] = [
        (Box::new([tell(Connection::NotConnected), tell(failure.clone())]), None),
        (Box::new([tell(Connection::NotSetUp), tell(failure.clone())]), None),
        (Box::new([tell(Connection::SettingUp { step: None }), tell(failure.clone())]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone())]), Some(FailedStep::Fetch)),
        (Box::new([tell(prepare.clone()), tell(failure.clone())]), Some(FailedStep::Prepare)),
        (Box::new([tell(run.clone()), tell(failure.clone())]), Some(FailedStep::Run)),
        (Box::new([tell(Connection::Connecting), tell(failure.clone())]), Some(FailedStep::Connect)),
        (Box::new([tell(connected.clone()), tell(failure.clone())]), None),
        (Box::new([tell(stopped.clone()), tell(failure.clone())]), None),
        (Box::new([tell(failure.clone()), tell(failure.clone())]), None),
        (Box::new([tell(run.clone()), Event::BoxClosed]), Some(FailedStep::Run)),
        (
            Box::new([tell(prepare.clone()), tell(failure.clone()), Event::BoxClosed, tell(failure.clone())]),
            Some(FailedStep::Prepare),
        ),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(Connection::NotConnected)]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(Connection::NotSetUp)]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(Connection::SettingUp { step: None })]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(prepare.clone())]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(run.clone())]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(Connection::Connecting)]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(connected)]), None),
        (Box::new([tell(fetch.clone()), tell(failure.clone()), tell(stopped)]), None),
        (Box::new([tell(prepare), tell(failure.clone()), tell(run), tell(failure.clone())]), Some(FailedStep::Run)),
        (
            Box::new([tell(fetch), tell(failure.clone()), tell(Connection::Connecting), tell(failure)]),
            Some(FailedStep::Connect),
        ),
    ];
    for (index, (events, expected)) in rows.into_iter().enumerate() {
        let mut d = setup_domain(&configured()[..1], true);
        for event in events {
            outputs(&mut d, event);
        }
        assert_eq!(d.forges().rows[0].failed, expected, "row {index}");
    }
}

/// A merge job keeps its repository's name (temper/docs/design/domain/worker/jobs.md).
#[test]
fn a_merge_delegate_asks_for_a_merge_in_progress_named_as_its_repository() {
    use temper_engine_domain_forge_change as change;
    const CHILD: u64 = 90;
    // project (7), forge.example (13), org (3), and the push branch temper/51 (9).
    const FIXED_ITEM_BYTES: usize = 32;
    for (from, branch) in [(Some(fixtures::HEAD), b"temper/51".as_slice()), (None, b"main".as_slice())] {
        let mut d = domain();
        let mut repository = adopted();
        repository.name = Box::from(b"project".as_slice());
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
        let mut row = fixtures::opening_row();
        row.delegate = Some((CHILD, change::Delegate::Merge { base: fixtures::BASE, from }));
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        let item = d
            .workspace_item(items::Seed {
                project: 5,
                modify: false,
                task: CHILD,
                parent: Some(fixtures::CHANGE),
                repository: REPO,
                run_branch: Box::from(b"run".as_slice()),
                saved_branch: None,
            })
            .expect("merge item");
        assert_eq!(item.provider, REPO);
        assert_eq!(item.name.as_ref(), b"project");
        assert_eq!(item.start, items::Start::Merge { branch: Box::from(branch), base: fixtures::BASE });
        assert_eq!(item.push.as_deref(), Some(b"temper/51".as_slice()));
        assert_eq!(item.holder, Some(fixtures::CHANGE));
        assert_eq!(item.landing, None);
        let payload = FIXED_ITEM_BYTES + branch.len();
        assert_eq!(item.bytes, u64::try_from(size_of::<items::Item>() + payload).expect("sized merge item"));
    }
}

#[test]
fn a_writable_task_without_a_goal_branch_starts_at_the_adopted_landing() {
    let mut d = active_domain();
    let mut repository = adopted();
    repository.landing = b"staging".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    let item = d
        .workspace_item(items::Seed {
            project: 5,
            modify: true,
            task: 90,
            parent: None,
            repository: REPO,
            run_branch: b"run".as_slice().into(),
            saved_branch: None,
        })
        .expect("writable task item");
    assert_eq!(item.start, items::Start::Base(b"staging".as_slice().into()));
    assert_eq!(item.push.as_deref(), Some(b"run".as_slice()));
}

#[test]
#[expect(clippy::too_many_lines, reason = "the workspace matrix checks each start and byte size together")]
fn workspace_landing_is_for_every_writable_producer_start() {
    use temper_engine_domain_forge_change as change;
    for kind in [
        change::Delegate::Produce,
        change::Delegate::Repair(change::Repair::Gate(1)),
        change::Delegate::Resolve { base: [1; 32] },
        change::Delegate::Merge { base: [1; 32], from: Some([2; 32]) },
        change::Delegate::Gate { number: 1, head: [1; 32] },
    ] {
        for (existing, saved, early) in [
            (false, false, false), // Base
            (false, false, true),  // Merged
            (false, true, false),  // Saved
            (false, true, true),   // Saved with the landing tip merged in
            (true, false, false),  // Branch
            (true, false, true),   // Merge
            (true, true, false),   // Saved over an existing producer branch
            (true, true, true),    // Saved over an existing early producer branch
        ] {
            for writable in [false, true] {
                let mut d = active_domain();
                let mut repo = adopted();
                repo.kinds.push = writable;
                outputs(&mut d, Event::Restore { record: Stored::Repository(repo) });
                let mut row = fixtures::opening_row();
                row.delegate = Some((90, kind.clone()));
                if early {
                    row.change.early =
                        change::Early::Started(Box::new([change::StartedFrom { task: 41, head: fixtures::HEAD }]));
                    outputs(
                        &mut d,
                        Event::Restore {
                            record: Stored::BranchHead(BranchHead {
                                name: Name {
                                    forge: REPO.forge,
                                    repository: REPO.repository,
                                    what: What::Branch(Box::new([Box::from(b"main".as_slice())])),
                                },
                                commit: fixtures::BASE,
                                owned: false,
                            }),
                        },
                    );
                }
                let task = row.task;
                let branch = row.branch.clone();
                let base = row.base.clone();
                outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
                if existing {
                    let name = run_branch(b"51");
                    assert!(items::branch_matches(&name, &branch), "the fixture's producer branch");
                    outputs(
                        &mut d,
                        Event::Restore {
                            record: Stored::BranchHead(BranchHead { name, commit: [1; 32], owned: true }),
                        },
                    );
                }
                let item = d
                    .workspace_item(items::Seed {
                        project: 5,
                        modify: false,
                        task: 90,
                        parent: Some(task),
                        repository: REPO,
                        run_branch: Box::from(&b"run"[..]),
                        saved_branch: if saved { Some(Box::from(&b"saved"[..])) } else { None },
                    })
                    .expect("item");
                let eligible = kind == change::Delegate::Produce && writable;
                assert_eq!(item.landing.as_deref(), if eligible { Some(base.as_ref()) } else { None });
                let start: &[u8] = match &item.start {
                    items::Start::Commit(_) => b"",
                    items::Start::Base(b)
                    | items::Start::Branch(b)
                    | items::Start::Saved(b)
                    | items::Start::Merged { branch: b, .. }
                    | items::Start::Merge { branch: b, .. }
                    | items::Start::Replay { branch: b, .. } => b,
                };
                let pushed = match &item.push {
                    Some(branch) => branch.len(),
                    None => 0,
                };
                let landing = match &item.landing {
                    Some(branch) => branch.len(),
                    None => 0,
                };
                let heads = match &item.start {
                    items::Start::Merged { heads, .. } => heads.len() * size_of::<skein_forge::api::Commit>(),
                    items::Start::Commit(_)
                    | items::Start::Base(_)
                    | items::Start::Branch(_)
                    | items::Start::Saved(_)
                    | items::Start::Merge { .. }
                    | items::Start::Replay { .. } => 0,
                };
                let payload: usize =
                    item.name.len() + item.host.len() + item.owner.len() + start.len() + pushed + landing + heads;
                assert_eq!(item.bytes, u64::try_from(size_of::<items::Item>() + payload).expect("sized item"));
            }
        }
    }
}

fn failed_issue() -> (Domain, issues::GoalView) {
    const GOAL: u64 = 7;
    let mut d = active_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let view = issues::GoalView {
        phase: issues::Phase::Active,
        goal: GOAL,
        repository: u64::from(REPO.repository),
        title: "Work".into(),
        goal_text: "Complete the work".into(),
        plan: Box::new([]),
        milestones: Box::new([]),
        finished: None,
    };
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Issue(IssueRow {
                goal: GOAL,
                repository: REPO,
                state: issues::Projected::default(),
                number: None,
                pending: None,
                before: None,
                failed: true,
                desired: Some(view.clone()),
            }),
        },
    );
    (d, view)
}

fn has_projection_effect(requests: &[Request]) -> bool {
    for request in requests {
        let Request::ProjectionEffect { .. } = request else { continue };
        return true;
    }
    false
}

#[test]
fn a_failed_projection_waits_but_changed_facts_retry_immediately() {
    const ENTRY: u64 = 40;
    let (mut d, mut view) = failed_issue();
    let when = Wall::from_nanos(env().wall.as_nanos() + LIMITS.issue_policy.interval.as_nanos());
    d.projection_after(view.goal, when);
    let waiting = outputs(&mut d, Event::ProjectDesired { entry: ENTRY, goal: view.goal });
    assert!(waiting.contains(&Request::ProjectAfter { goal: view.goal, when: Some(when) }));
    assert!(!has_projection_effect(&waiting));
    view.goal_text = "New committed goal words".into();
    let retry = outputs(&mut d, Event::Project { entry: ENTRY, repository: REPO, view });
    assert!(has_projection_effect(&retry));
}

#[test]
fn a_closing_failed_projection_settles_and_keeps_its_failed_row() {
    const ENTRY: u64 = 40;
    let (mut d, mut view) = failed_issue();
    view.finished = Some("Goal finished".into());
    let goal = view.goal;
    let settled = outputs(&mut d, Event::Project { entry: ENTRY, repository: REPO, view });
    assert!(settled.contains(&Request::Up(contract::Up::Projections(contract::projections::Up::Settled { goal }))));
    assert!(!has_projection_effect(&settled));
    outputs(&mut d, Event::ForgetProjection { goal });
    assert!(d.issue(goal).expect("retained diagnostic").failed);
}

#[test]
fn an_untranslatable_closing_feed_settles_a_failed_projection() {
    const GOAL: u64 = 7;
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let settled = outputs(&mut d, Event::FailProjection { goal: GOAL, repository: REPO, closing: true });
    assert!(settled.contains(&Request::ProjectionFailed { goal: GOAL }));
    assert!(
        settled.contains(&Request::Up(contract::Up::Projections(contract::projections::Up::Settled { goal: GOAL })))
    );
    assert!(d.issue(GOAL).expect("failed diagnostic").failed);
}

#[test]
fn landing_and_baseline_purposes_have_their_fixed_bytes() {
    use crate::purpose::EffectPurpose;
    assert_eq!(
        EffectPurpose::Landing { task: 1, member: 2, gate: 3, operation: 4, preparation: 5, attempt: 6 }
            .identity()
            .as_deref(),
        Some([6, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 3, 4, 0, 5, 0, 6].as_slice())
    );
    assert_eq!(
        EffectPurpose::Baseline { repository: REPO, gate: 3, key: [4; 8] }.identity().as_deref(),
        Some([7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 3, 4, 4, 4, 4, 4, 4, 4, 4].as_slice())
    );
    assert_eq!(effect_shape(16), Some((EffectForm::Creation, Recovery::Unrecoverable)));
    assert_eq!(effect_shape(17), Some((EffectForm::Transition, Recovery::Unrecoverable)));
}

#[test]
fn turn_refuses_github_but_queue_remains_available() {
    use temper_engine_domain_forge_change::Way;
    for (forge, way, expected) in [(1, Way::Turn, true), (2, Way::Turn, false), (2, Way::Queue, true)] {
        let mut d = setup_domain(&configured(), false);
        assert_eq!(
            d.project_landing(
                5,
                way,
                Box::new([RepositoryGates {
                    tiers: Box::new([]),
                    repository: skein_forge::api::Repository { forge, repository: 2 },
                    gates: Box::new([])
                }]),
                temper_engine_domain_forge_landing::Project::DEFAULT,
                AfterLanding {
                    wait: temper_engine_domain_forge_change::Wait::Cleared,
                    verdict: temper_engine_domain_forge_tiers::Settings {
                        retries: 2,
                        suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
                    },
                    bound: Duration::from_millis(7_200_000)
                }
            ),
            expected
        );
    }
}

#[test]
fn repository_gate_and_ignored_path_counts_hold_at_their_bounds() {
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_forge_landing::Gate;
    for (gate_count, ignored_count, expected) in [(2, 4, true), (3, 4, false), (2, 5, false)] {
        let mut d = domain();
        let mut gates = skein_lib::List::with_capacity(gate_count);
        for number in 0..gate_count {
            let mut ignored = skein_lib::List::with_capacity(ignored_count);
            for _ in 0..ignored_count {
                ignored.push(Box::from(b"docs".as_slice())).expect("test paths");
            }
            gates
                .push(Gate {
                    name: Box::new([b'a' + u8::try_from(number).expect("small count")]),
                    workflow: Box::from(b"gate.yml".as_slice()),
                    ignored: ignored.into_boxed(),
                    blocking: true,
                    base: false,
                    report: None,
                })
                .expect("test gates");
        }
        assert_eq!(
            d.project_landing(
                5,
                Way::Turn,
                Box::new([RepositoryGates { tiers: Box::new([]), repository: REPO, gates: gates.into_boxed() }]),
                temper_engine_domain_forge_landing::Project::DEFAULT,
                AfterLanding {
                    wait: temper_engine_domain_forge_change::Wait::Cleared,
                    verdict: temper_engine_domain_forge_tiers::Settings {
                        retries: 2,
                        suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
                    },
                    bound: Duration::from_millis(7_200_000)
                }
            ),
            expected
        );
    }
}

#[test]
fn another_landing_owns_the_key_while_a_faulted_owner_waits() {
    use temper_engine_domain_forge_landing::{Fault, Flight, Verdict};
    let mut d = domain();
    let key =
        ReceiptKey { project: 5, repository: REPO, check: Check::Gate(Box::from(b"gate".as_slice())), key: [3; 32] };
    let mut fault = runs::follow();
    fault.outcome = Some(Verdict::Fault(Fault::Lost));
    d.landing.faults.insert((61, 0, 0), fault).expect("fault room");
    let mut other = runs::follow();
    other.task = 62;
    d.landing.flights.insert(key.clone(), other).expect("flight room");
    assert_eq!(landing::flight_fact(&d.landing, &key, (61, 0, 0)), Flight::Other);
}

fn release_account(requests: &[Request], task: u64, entry: Option<u64>, parts: &[&str]) {
    let mut found = false;
    for request in requests {
        if let Request::ReleaseFailed { task: owner, entry: source, words } = request
            && *owner == task
        {
            assert!(!found, "one failure per release: {requests:?}");
            assert_eq!(*source, entry);
            for part in parts {
                assert!(has_words(words, part.as_bytes()), "{part:?} missing from {requests:?}");
            }
            found = true;
        }
    }
    assert!(found, "no release failure for task {task}: {requests:?}");
}

fn has_words(words: &[u8], part: &[u8]) -> bool {
    for window in words.windows(part.len()) {
        if window == part {
            return true;
        }
    }
    false
}

fn release_failed(requests: &[Request], task: u64) -> bool {
    for request in requests {
        if let Request::ReleaseFailed { task: owner, .. } = request
            && *owner == task
        {
            return true;
        }
    }
    false
}

#[test]
fn a_kept_forge_supplies_its_workspace_credential_after_restore() {
    let mut d = domain();
    d.identities.remove(&1);
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Forge(ForgeRecord {
                person: None,
                git_program: None,
                link_client: None,
                number: 1,
                kind: Kind::Forgejo,
                mode: Mode::Managed,
                state: ForgeState::Kept,
                place: Place {
                    api: Address {
                        host: b"forge.example".as_slice().into(),
                        port: 443,
                        tls: Some(b"forge.example".as_slice().into()),
                    },
                    git: b"https://forge.example".as_slice().into(),
                    web: None,
                },
                read_only: false,
                bot: Bot { login: b"temper".as_slice().into(), name: b"Temper".as_slice().into(), email: Box::new([]) },
                asked: false,
                first: None,
            }),
        },
    );
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let item = d
        .workspace_item(items::Seed {
            project: 5,
            modify: false,
            task: 7,
            parent: None,
            repository: REPO,
            run_branch: b"temper/7/r7".as_slice().into(),
            saved_branch: None,
        })
        .expect("kept forge's workspace");
    assert_eq!(item.credential, Some(1));
}

#[test]
fn an_open_write_with_an_empty_title_uses_the_default() {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.title = Box::new([]);
    row.pending = None;
    row.effect = temper_engine_domain_forge_change::EffectResult::None;
    row.change.state = temper_engine_domain_forge_change::State::Opening { requested: false };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    fixtures::missing_pull(&mut d);
    let built = fixtures::finish_missing(&mut d);
    let mut entry = None;
    for request in &built {
        if let Request::ChangeDecision { entry: Some(number), .. } = request {
            entry = Some(*number);
            break;
        }
    }
    let entry = entry.expect("open effect built");
    outputs(&mut d, Event::Committed { entry });
    fixtures::answer_next(
        &mut d,
        Ok(skein_forge::api::Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
    let (_, op) = fixtures::next_call(&mut d);
    let skein_forge::api::Op::Write(skein_forge::api::Write::OpenPull { title, .. }) = op else { panic!("open pull") };
    assert_eq!(title.as_ref(), b"Update repository");
}
