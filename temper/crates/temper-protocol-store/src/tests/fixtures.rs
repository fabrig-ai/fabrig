use skein_codec::Record;
pub mod layouts;
use skein_lib::{Duration, List, Rng};
use temper_engine_domain_forge_vocabulary as top;
pub const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };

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
pub const LIMITS: top::Limits = top::Limits {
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
    hook_timeout_max_ms: top::Limits::STOCK_HOOK_TIMEOUT_MAX_MS,
    live_copies_per_person: top::settings::LIVE_COPIES_PER_PERSON_DEFAULT,
    role_budget: 10_000,
    paths_per_subscription: 4,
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
    tiers: temper_engine_domain_forge_vocabulary::TierLimits { tiers: 2, failing_tests: 16, test_id_bytes: 256 },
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
    client: CLIENT,
    issue_policy: temper_engine_domain_forge_issues::Limits {
        plan_items: 8,
        milestones: 8,
        title_bytes: 128,
        body_bytes: 512,
        comment_bytes: 256,
        interval: Duration::from_secs(5),
    },
    waits: temper_engine_domain_forge_vocabulary::limits::STANDALONE_WAIT_FIGURES,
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
    sitting: temper_engine_domain_forge_vocabulary::SITTING,
};

pub fn branch(segments: Box<[Box<[u8]>]>) -> top::Key {
    top::Key::Hold(top::Name { forge: 1, repository: 2, what: top::What::Branch(segments) })
}
fn random_bytes(random: &mut Rng) -> Box<[u8]> {
    let mut bytes = List::with_capacity(2);
    for _ in 0..random.below(3) {
        let byte = match random.below(3) {
            0 => 0,
            1 => 1,
            _ => 255,
        };
        bytes.push(byte).expect("bounded bytes");
    }
    bytes.into_boxed()
}
fn repository(random: &mut Rng) -> skein_forge::api::Repository {
    skein_forge::api::Repository {
        forge: u16::try_from(random.below(65_536)).expect("u16"),
        repository: u32::try_from(random.below(4_294_967_296)).expect("u32"),
    }
}
fn commit(random: &mut Rng) -> skein_forge::api::Commit {
    let mut commit = [0; 32];
    for byte in &mut commit {
        *byte = u8::try_from(random.below(256)).expect("byte");
    }
    commit
}
fn name(random: &mut Rng) -> top::Name {
    let repo = repository(random);
    let what = match random.below(4) {
        0 => top::What::Repository,
        1 => {
            let mut segments = List::with_capacity(2);
            for _ in 0..random.below(3) {
                segments.push(random_bytes(random)).expect("bounded segments");
            }
            top::What::Branch(segments.into_boxed())
        }
        2 => top::What::Pull(random.next_u64()),
        _ => top::What::Issue(random.next_u64()),
    };
    top::Name { forge: repo.forge, repository: repo.repository, what }
}
fn topic(random: &mut Rng) -> top::Topic {
    let repository = repository(random);
    match random.below(5) {
        4 => top::Topic::Findings { project: u32::try_from(random.below(4_294_967_296)).expect("u32") },
        0 => top::Topic::Landings { repository, branch: random_bytes(random) },
        1 => top::Topic::Ci { repository, head: commit(random) },
        2 => top::Topic::Pull { repository, number: random.next_u64() },
        _ => top::Topic::Participation { repository, number: random.next_u64() },
    }
}
fn client_key(random: &mut Rng) -> skein_forge_client::Key {
    let repository = repository(random);
    if random.below(2) == 0 {
        return skein_forge_client::Key::Repository(repository);
    }
    let what = match random.below(4) {
        0 => skein_forge_client::What::Repository,
        1 => skein_forge_client::What::Branch(random_bytes(random)),
        2 => skein_forge_client::What::Pull(random.next_u64()),
        _ => skein_forge_client::What::Issue(random.next_u64()),
    };
    skein_forge_client::Key::Live(skein_forge_client::Resource { repository, what })
}
#[expect(clippy::disallowed_macros, reason = "property inputs number canonical member addresses")]
#[expect(clippy::too_many_lines, reason = "one draw covers the durable key families")]
pub fn key(random: &mut Rng) -> top::Key {
    let number = random.next_u64();
    match random.below(45) {
        0 => top::Key::Call(top::NamedCall {
            task: number,
            attempt: random.next_u64(),
            completion: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            position: u32::try_from(random.below(4_294_967_296)).expect("u32"),
        }),
        1 => top::Key::ProposedEffect(number),
        2 => top::Key::Repository(repository(random)),
        3 => top::Key::Hold(name(random)),
        4 => top::Key::Names(number),
        5 => top::Key::Subscription { task: number, topic: topic(random) },
        6 => top::Key::BranchHead(name(random)),
        7 => top::Key::PullState(name(random)),
        8 => top::Key::Ci { repository: repository(random), head: commit(random) },
        9 => top::Key::Landed(commit(random)),
        10 => top::Key::Entry(number),
        11 => top::Key::Client(client_key(random)),
        12 => top::Key::Change(number),
        42 => top::Key::ChangeCold(number),
        43 => top::Key::ChangeHot(number),
        44 => {
            top::Key::PersonBrief { party: number, project: u32::try_from(random.below(4_294_967_296)).expect("u32") }
        }
        13 => top::Key::Issue(number),
        14 => top::Key::Release(number),
        15 => top::Key::Application(number),
        16 => top::Key::Writer(u16::try_from(random.below(65_536)).expect("u16")),
        17 => top::Key::Binding(alloc::format!("member{number}@example.com").into_bytes().into_boxed_slice()),
        18 => top::Key::Flight { task: number, entry: random.next_u64() },
        19 => top::Key::Landing(number),
        20 => top::Key::Receipt(top::ReceiptKey {
            project: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            repository: repository(random),
            check: if random.below(2) == 0 {
                top::Check::Gate(Box::from(b"gate".as_slice()))
            } else {
                top::Check::Tier(Box::from(b"tier".as_slice()))
            },
            key: commit(random),
        }),
        21 => top::Key::Forge(u16::try_from(random.below(65_536)).expect("u16")),
        22 => top::Key::ForgeNumber,
        23 => top::Key::Playground,
        24 => top::Key::Tier { repository: repository(random), tier: Box::from(b"tier".as_slice()) },
        27 => top::Key::Making(top::MakingKey {
            forge: repository(random).forge,
            org: random_bytes(random),
            name: random_bytes(random),
        }),
        30 => top::Key::ProjectFacts { project: u32::try_from(random.below(4_294_967_296)).expect("u32") },
        32 => top::Key::Dial { party: number, project: u32::try_from(random.below(4_294_967_296)).expect("u32") },
        34 => top::Key::Closer(number),
        35 => top::Key::Finding {
            project: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            number: u32::try_from(random.below(4_294_967_296)).expect("u32"),
        },
        37 => top::Key::HistoryProject { project: u32::try_from(number & u64::from(u32::MAX)).unwrap() },
        38 => top::Key::HistoryEvent {
            project: u32::try_from(number & u64::from(u32::MAX)).unwrap(),
            number: random.next_u64(),
        },
        39 => top::Key::HistoryChange {
            project: u32::try_from(number & u64::from(u32::MAX)).unwrap(),
            change: number,
            number: random.next_u64(),
        },
        40 => top::Key::HistoryLanding {
            project: u32::try_from(number & u64::from(u32::MAX)).unwrap(),
            landing: number,
            number: random.next_u64(),
        },
        41 => top::Key::HistoryLast {
            project: u32::try_from(number & u64::from(u32::MAX)).unwrap(),
            number,
            change: random.next_u64(),
        },
        36 => top::Key::Follow {
            project: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            follow: u32::try_from(random.below(4_294_967_296)).expect("u32"),
        },
        33 => top::Key::Decided {
            project: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            number: u32::try_from(random.below(4_294_967_296)).expect("u32"),
        },
        31 => top::Key::Looked { party: number, project: u32::try_from(random.below(4_294_967_296)).expect("u32") },
        29 => top::Key::LandingLog { repository: repository(random) },
        25 => top::Key::Verification { repository: repository(random), commit: commit(random) },
        26 => top::Key::Setting(top::settings::SettingKey {
            kind: u32::try_from(random.below(3).checked_add(1).expect("kind")).expect("kind"),
            scope: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            number: u32::try_from(random.below(4_294_967_296)).expect("u32"),
            slot: match random.below(4) {
                0 => top::settings::SettingSlot::Default,
                1 => top::settings::SettingSlot::Change,
                2 => top::settings::SettingSlot::Proposal(random.next_u64()),
                _ => top::settings::SettingSlot::Replaced(random.next_u64()),
            },
        }),
        _ => top::Key::Dismissed {
            party: number,
            what: top::PersonFact::ToBegin { project: u32::try_from(random.below(4_294_967_296)).expect("u32") },
        },
    }
}
pub fn core_keys() -> [jig_domain_core_vocabulary::Key; 4] {
    [
        jig_domain_core_vocabulary::Key::Core(jig_domain_core_vocabulary::CoreKey::Deployment),
        jig_domain_core_vocabulary::Key::Tasks(jig_domain_tasks::Key::Live(1)),
        jig_domain_core_vocabulary::Key::People(jig_domain_people::Key::Person(1)),
        jig_domain_core_vocabulary::Key::Notes(jig_domain_notes::Key::Entry { name: 1 }),
    ]
}
pub fn within(interval: &skein_kv::Range, tagged: &[u8]) -> bool {
    let start = jig_protocol_store::keys::application(&interval.start, u32::MAX).expect("tagged start");
    let end = match &interval.end {
        Some(end) => jig_protocol_store::keys::application(end, u32::MAX).expect("tagged end"),
        None => Box::from([3]),
    };
    tagged >= start.as_ref() && tagged < end.as_ref()
}

pub fn named_branch() -> top::Name {
    top::Name { forge: 1, repository: 2, what: top::What::Branch(Box::new([Box::from([0, 1, 255]), Box::from([1])])) }
}
pub fn adopted(protection: top::Protection) -> top::Stored {
    top::Stored::Repository(top::Repository {
        contexts: Box::new([]),
        landing: b"main".as_slice().into(),
        refusals: Box::default(),
        workflows: Box::new([Box::from(b"ci.yml".as_slice()), Box::from(b"lint.yml".as_slice())]),
        project: 3,
        home: true,
        provider: REPO,
        host: Box::from(b"forge".as_slice()),
        owner: Box::from(b"owner".as_slice()),
        name: Box::from(b"repo".as_slice()),
        prefix: Box::from(b"temper/".as_slice()),
        role: top::Role::Owned,
        ci: true,
        checks: Box::new([1, 2, 3, 4, 5, 6, 7, 8]),
        kinds: top::Kinds {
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
        protection,
        settings: skein_forge::api::Settings {
            default_branch: Box::from(b"main".as_slice()),
            merge: true,
            squash: true,
            rebase: true,
        },
    })
}
fn initial_rows(name: &top::Name) -> [(&'static str, top::Stored); 8] {
    [
        ("repository unknown", adopted(top::Protection::Unknown)),
        ("repository absent", adopted(top::Protection::Absent)),
        (
            "repository rule",
            adopted(top::Protection::Rule(skein_forge::api::Protection {
                queue: false,
                signatures: false,
                linear: false,
                code_owners: false,
                bypass: skein_forge::api::Bypass::Never,

                branch: Box::from(b"main".as_slice()),
                contexts: Box::new([Box::from(b"test".as_slice()), Box::from(b"build".as_slice())]),
                approvals: 2,
                dismiss_stale: true,
            })),
        ),
        (
            "names",
            top::Stored::Names {
                task: 1,
                resources: Box::new([
                    name.clone(),
                    top::Name { forge: 1, repository: 2, what: top::What::Repository },
                    top::Name { forge: 1, repository: 2, what: top::What::Pull(3) },
                    top::Name { forge: 1, repository: 2, what: top::What::Issue(4) },
                ]),
            },
        ),
        (
            "branch head",
            top::Stored::BranchHead(top::BranchHead { name: name.clone(), commit: [255; 32], owned: true }),
        ),
        (
            "pull state",
            top::Stored::PullState(top::PullState {
                name: name.clone(),
                head: [255; 32],
                ci: skein_forge::api::Ci::Passed,
                state: skein_forge::api::State::Closed,
            }),
        ),
        (
            "ci",
            top::Stored::Ci(top::CiState { repository: REPO, head: [255; 32], status: skein_forge::api::Ci::Failed }),
        ),
        ("landed", top::Stored::Landed { commit: [255; 32], task: u64::MAX }),
    ]
}
fn add_holds(name: &top::Name, rows: &mut List<(&'static str, top::Stored)>) {
    for (label, writer, change) in [
        (
            "run branch",
            top::Writer::Run { task: 1, attempt: 2 },
            top::DriftChange::Branch { expected: [0; 32], observed: Some([255; 32]) },
        ),
        ("lost pull", top::Writer::Lost { task: 1, attempt: 2 }, top::DriftChange::PullClosed { number: 3 }),
        (
            "entry retargeted",
            top::Writer::Entry(4),
            top::DriftChange::Retargeted {
                number: 3,
                before: Box::from(b"main".as_slice()),
                after: Box::from(b"next".as_slice()),
            },
        ),
    ] {
        rows.push((
            label,
            top::Stored::Hold(top::Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: top::DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: name.clone(),
                task: 1,
                writer: Some(writer),
                drift: Some(top::Drift { at: skein_lib::Wall::from_nanos(99), change }),
            }),
        ))
        .expect("fixture rows fit");
    }
}
fn add_subscriptions(_name: &top::Name, rows: &mut List<(&'static str, top::Stored)>) {
    for (label, topic) in [
        ("landings", top::Topic::Landings { repository: REPO, branch: Box::from(b"main".as_slice()) }),
        ("ci topic", top::Topic::Ci { repository: REPO, head: [255; 32] }),
        ("pull", top::Topic::Pull { repository: REPO, number: 3 }),
        ("participation", top::Topic::Participation { repository: REPO, number: 4 }),
    ] {
        rows.push((
            label,
            top::Stored::Subscription(top::Subscriber {
                named: false,
                task: 1,
                number: 2,
                topic,
                own_change: Some(3),
                goal_tasks: Some(Box::new([1, 2, 3, 4, 5, 6, 7, 8])),
                paths: Box::new([
                    Box::from(b"a".as_slice()),
                    Box::from(b"b".as_slice()),
                    Box::from(b"c".as_slice()),
                    Box::from(b"d".as_slice()),
                ]),
            }),
        ))
        .expect("fixture rows fit");
    }
}
fn add_releases(name: &top::Name, rows: &mut List<(&'static str, top::Stored)>) {
    for (label, ending) in [
        ("done", top::ReleaseEnding::Done),
        ("failed", top::ReleaseEnding::Failed),
        ("cancelled", top::ReleaseEnding::Cancelled),
    ] {
        rows.push((
            label,
            top::Stored::Release(top::ReleaseRow {
                room: None,
                task: 1,
                root: 2,
                ending,
                close_pull: Some(3),
                comment: Some(Box::from(b"cancel reason".as_slice())),
                pending: Some((4, Some(name.clone()))),
                failed: true,
                effects_settled: true,
                releasing: true,
            }),
        ))
        .expect("fixture rows fit");
    }
}
pub fn names_holds_and_topics() -> Box<[(&'static str, top::Stored)]> {
    let name = named_branch();
    let mut rows = List::with_capacity(18);
    for row in initial_rows(&name) {
        rows.push(row).expect("fixture rows fit");
    }
    add_holds(&name, &mut rows);
    add_subscriptions(&name, &mut rows);
    add_releases(&name, &mut rows);
    rows.into_boxed()
}

pub fn entry(write: skein_forge::api::Write, condition: skein_forge_client::Condition) -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        queued: false,
        number: 3,
        task: 4,
        repository: REPO,
        effect: skein_forge_client::Effect { write, condition },
        start: Some(skein_forge_client::Position {
            at: skein_lib::Time::from_nanos(11),
            comment: 12,
            review: 13,
            review_page: 14,
        }),
        attempt: Some(skein_forge_client::Attempt {
            sent: skein_lib::Time::from_nanos(15),
            deadline: skein_lib::Time::from_nanos(16),
            wall: skein_lib::Wall::from_nanos(17),
            expires: skein_lib::Wall::from_nanos(18),
        }),
        failures: 19,
    }
}
pub fn writes() -> [(&'static str, skein_forge::api::Write); 13] {
    use skein_forge::api::{Check, Verdict, Write};
    [
        ("issue", Write::CreateIssue { key: Box::new([0, 1]), title: Box::new([2]), body: Box::new([3]) }),
        (
            "pull",
            Write::OpenPull { title: Box::new([1]), body: Box::new([2]), head: Box::new([3]), base: Box::new([4]) },
        ),
        ("post", Write::Post { number: 1, key: Box::new([2]), body: Box::new([3]) }),
        (
            "review",
            Write::Review { number: 1, key: Box::new([2]), verdict: Verdict::RequestChanges, body: Box::new([3]) },
        ),
        ("edit", Write::Edit { number: 1, title: Some(Box::new([2])), body: Some(Box::new([3])) }),
        ("reviewers", Write::SetReviewers { number: 1, reviewers: Box::new([2, 3]) }),
        ("close", Write::Close { number: 1 }),
        ("reopen", Write::Reopen { number: 2 }),
        ("merge", Write::Merge { number: 1, head: [3; 32], how: skein_forge::api::MergeHow::Style }),
        ("update", Write::Update { number: 1, style: skein_forge::api::UpdateStyle::Merge }),
        (
            "status",
            Write::Status {
                commit: [1; 32],
                context: Box::new([2]),
                check: Check::Failed,
                description: Box::new([]),
                link: Box::new([]),
            },
        ),
        ("create branch", Write::CreateBranch { branch: Box::new([2]), commit: [3; 32] }),
        ("delete branch", Write::DeleteBranch { branch: Box::new([2]) }),
    ]
}
pub fn conditions() -> [skein_forge_client::Condition; 4] {
    [
        skein_forge_client::Condition::None,
        skein_forge_client::Condition::Merge { base: Box::new([0, 255]) },
        skein_forge_client::Condition::Update { head: [2; 32], base: [3; 32] },
        skein_forge_client::Condition::Review { head: [4; 32] },
    ]
}

pub fn errors() -> [(skein_forge::api::Error, u8); 23] {
    use skein_forge::api::Error;
    [
        (Error::Unavailable, 0),
        (Error::Timeout, 1),
        (Error::RateLimited { after: Duration::from_secs(1) }, 2),
        (Error::Forbidden, 3),
        (Error::Missing, 4),
        (Error::MissingJob, 5),
        (Error::TooLarge(skein_forge::api::Excess::unnamed()), 6),
        (Error::TooLarge(skein_forge::api::Excess::exact(skein_forge::api::Bound::OpBytes, 32, 44)), 6),
        (Error::TooLarge(skein_forge::api::Excess::at_least(skein_forge::api::Bound::AnswerBytes, 65_536, 70_000)), 6),
        (Error::TooLarge(skein_forge::api::Excess::exact(skein_forge::api::Bound::Rows, 8, 9)), 6),
        (
            Error::TooLarge(skein_forge::api::Excess::exact(
                skein_forge::api::Bound::Forge,
                u64::from(u32::MAX),
                1_u64 << 32,
            )),
            6,
        ),
        (Error::TooLarge(skein_forge::api::Excess::at_least(skein_forge::api::Bound::Forge, 0, 0)), 6),
        (Error::Empty, 7),
        (Error::Full, 8),
        (Error::Exists, 9),
        (Error::NothingToMerge, 10),
        (Error::Closed, 11),
        (Error::Stale, 12),
        (Error::Conflict, 13),
        (Error::Protected, 14),
        (Error::Refused, 15),
        (Error::InvalidAnswer, 16),
        (Error::Busy, 17),
    ]
}
pub fn named_call(answer: top::CallPayload) -> top::Stored {
    top::Stored::Call { key: top::NamedCall { task: 1, attempt: 2, completion: 3, position: 4 }, answer }
}
pub fn payloads() -> List<top::CallPayload> {
    use skein_forge_client::{Made, Outcome};
    let mut rows = List::with_capacity(80);
    for took in [None, Some(Box::from(b"chosen".as_slice()))] {
        for reach in [
            None,
            Some(temper_protocol_reaches::Reach {
                kind: temper_protocol_reaches::Kind::Wording,
                class: temper_protocol_reaches::Class::Decide,
                reason: temper_protocol_reaches::Reason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: temper_protocol_reaches::Dial::AsSet,
                words: None,
            }),
        ] {
            rows.push(top::CallPayload::Decided { took: took.clone(), reach, feedback: None }).expect("fixture room");
        }
    }
    for made in [
        Made::Created(1),
        Made::Commented(2),
        Made::Reviewed(3),
        Made::Merged([4; 32]),
        Made::Updated([5; 32]),
        Made::Branch([6; 32]),
        Made::Set,
    ] {
        for found in [false, true] {
            rows.push(payload(Some(Outcome::Made { made, found }))).expect("fixture room");
        }
        rows.push(payload(Some(Outcome::Raced { made, why: skein_forge::api::Error::Stale }))).expect("fixture room");
    }
    for outcome in [
        Some(Outcome::Failed(skein_forge::api::Error::Timeout)),
        Some(Outcome::Uncertain),
        Some(Outcome::Held),
        Some(Outcome::Withdrawn),
        None,
    ] {
        rows.push(payload(outcome)).expect("fixture room");
    }
    for (error, _) in errors() {
        rows.push(top::CallPayload::Refused(error)).expect("fixture room");
        rows.push(top::CallPayload::Read(Box::new(Err(error)))).expect("fixture room");
    }
    rows
}
fn payload(outcome: Option<skein_forge_client::Outcome>) -> top::CallPayload {
    top::CallPayload::Effect { entry: 8, deadline: skein_lib::Wall::from_nanos(123), outcome }
}
pub fn answers_without_item_pieces() -> [skein_forge::api::Answer; 19] {
    use skein_forge::api::{Answer, BranchCreation, JobAttempt, Permission, Protection, Settings};
    [
        Answer::Pull(pull()),
        Answer::Commit([9; 32]),
        Answer::Branches(Box::new([Box::new([0, 255]), Box::new([1])])),
        Answer::Job {
            attempt: JobAttempt { head: [10; 32], run: 11, job: 12, attempt: 13 },
            step: Some(skein_forge::api::Step { number: 21, name: Box::new([22]) }),
            log: Box::new([14]),
            truncated: true,
        },
        Answer::Job {
            attempt: JobAttempt { head: [10; 32], run: 11, job: 12, attempt: 13 },
            step: None,
            log: Box::new([14]),
            truncated: false,
        },
        Answer::File { head: [15; 32], path: Box::new([16]), bytes: Box::new([17]), truncated: true },
        Answer::Protection(Some(Protection {
            queue: false,
            signatures: false,
            linear: false,
            code_owners: false,
            bypass: skein_forge::api::Bypass::Never,

            branch: Box::new([18]),
            contexts: Box::new([Box::new([19]), Box::new([])]),
            approvals: 20,
            dismiss_stale: true,
        })),
        Answer::Protection(None),
        Answer::Settings(Settings { default_branch: Box::new([21]), merge: true, squash: false, rebase: true }),
        Answer::Permission(skein_forge::api::UserPermission {
            user: 3,
            login: Box::from(b"".as_slice()),
            permission: Permission::None,
        }),
        Answer::Permission(skein_forge::api::UserPermission {
            user: 7,
            login: Box::from(b"ada".as_slice()),
            permission: Permission::Admin,
        }),
        Answer::Created(22),
        Answer::Commented(23),
        Answer::Reviewed(24),
        Answer::Merged([25; 32]),
        Answer::Branch(BranchCreation::Created),
        Answer::Branch(BranchCreation::Exists),
        Answer::Done,
        Answer::Located { repository: 27 },
    ]
}
pub fn encoded(value: &crate::v25::Error) -> Box<[u8]> {
    value.encode(&crate::v25::CEILINGS).expect("measured room")
}

pub fn summary() -> skein_forge::api::Summary {
    skein_forge::api::Summary {
        labels: Box::new([Box::new([0, 255]), Box::new([1])]),
        number: 2,
        kind: skein_forge::api::Kind::Pull,
        state: skein_forge::api::State::Closed,
        author: 3,
        key: Some(Box::new([4])),
        title: Box::new([5]),
        body: Box::new([6]),
        updated: skein_lib::Time::from_nanos(7),
    }
}
pub fn comment() -> skein_forge::api::Comment {
    skein_forge::api::Comment {
        id: 1,
        provenance: skein_forge::api::Provenance::Revised,
        author: 2,
        created: skein_lib::Time::from_nanos(3),
        revision: 4,
        key: Some(Box::new([5])),
        body: Box::new([6]),
    }
}
pub fn review() -> skein_forge::api::Review {
    skein_forge::api::Review {
        id: 1,
        provenance: skein_forge::api::Provenance::Unknown,
        revision: 2,
        author: 3,
        verdict: skein_forge::api::Verdict::Comment,
        commit: [4; 32],
        key: Some(Box::new([5])),
        body: Box::new([6]),
        at: skein_lib::Time::from_nanos(7),
        official: true,
    }
}
pub fn item_answers() -> [skein_forge::api::Answer; 4] {
    use skein_forge::api::Answer;
    [
        Answer::Items {
            cut: false,
            items: Box::new([summary(), summary()]),
            more: true,
            now: skein_lib::Time::from_nanos(9),
        },
        Answer::Items { cut: true, items: Box::new([summary()]), more: true, now: skein_lib::Time::from_nanos(9) },
        Answer::Item { item: summary(), comments: Box::new([comment(), comment()]), more: true },
        Answer::Reviews { reviews: Box::new([review(), review()]), more: true, cut: false },
    ]
}
pub fn encoded_row(row: &crate::v25::Row) -> Box<[u8]> {
    row.encode(&crate::v25::CEILINGS).expect("measured room")
}
pub fn item_piece_row(items: Box<[u8]>) -> crate::v25::Row {
    use crate::v25 as w;
    let answer = w::Answer::Items(w::ItemsAnswer { items, more: false, now: 1, cut: false });
    let result = w::ReadResult::Answer(Box::new(w::AnswerValue { answer }));
    let answer = w::CallPayload::Read(w::CallRead { result });
    let key = w::NamedCall { task: 1, attempt: 2, completion: 3, position: 4 };
    let value = w::Value::Call(w::Call { key, answer });
    w::Row { value }
}

pub fn status() -> skein_forge::api::Status {
    skein_forge::api::Status {
        at: skein_lib::Time::from_nanos(2),
        context: Box::new([3]),
        check: skein_forge::api::Check::Passed,
        description: Box::new([4]),
        url: Box::new([5]),
        job: Some(skein_forge::api::JobAttempt { head: [6; 32], run: 7, job: 8, attempt: 9 }),
    }
}
pub fn file() -> skein_forge::api::File {
    skein_forge::api::File { path: Box::new([1]), before: Some(Box::new([2])), after: Some(Box::new([3])) }
}
pub fn remaining_answers() -> [skein_forge::api::Answer; 6] {
    use skein_forge::api::{Answer, Ci, Collaborator, Permission, Remark};
    [
        Answer::Statuses { ci: Ci::Failed, statuses: Box::new([status(), status()]), more: true },
        Answer::Remarks {
            remarks: Box::new([Remark { id: 1, author: 2, path: Box::new([3]), line: 4, body: Box::new([5]) }]),
            more: true,
            cut: false,
        },
        Answer::PullFiles {
            head: [6; 32],
            files: Box::new([
                file(),
                skein_forge::api::File { path: Box::new([7]), before: None, after: Some(Box::new([8])) },
            ]),
            more: true,
            cut: false,
        },
        compare(None),
        Answer::Checks(Box::new([status(), skein_forge::api::Status { job: None, ..status() }])),
        Answer::Collaborators {
            collaborators: Box::new([
                Collaborator { user: 15, permission: Permission::Read },
                Collaborator { user: 16, permission: Permission::Write },
            ]),
            more: true,
        },
    ]
}

pub fn compare(base: Option<skein_forge::api::Commit>) -> skein_forge::api::Answer {
    skein_forge::api::Answer::Compare {
        base,
        before: [9; 32],
        after: [10; 32],
        files: Box::new([file().path, Box::new([11])]),
        ahead: 22,
        behind: 3,
        changed: 12,
    }
}

pub fn pull() -> skein_forge::api::Pull {
    use skein_forge::api::{Ci, State};
    skein_forge::api::Pull {
        reviewers: Box::new([1, 2]),
        number: 3,
        state: State::Closed,
        head: Box::new([4]),
        base: Box::new([5]),
        commit: [6; 32],
        base_commit: Some([7; 32]),
        merge_base: None,
        merged: Some([8; 32]),
        mergeable: true,
        ci: Ci::Passed,
        queued: None,
        dequeued: None,
        size: None,
    }
}

pub fn live(what: skein_forge_client::What) -> skein_forge_client::LiveRecord {
    skein_forge_client::LiveRecord {
        watch: skein_forge_client::Watch {
            resource: skein_forge_client::Resource { repository: REPO, what },
            participating: true,
        },
        position: entry(skein_forge::api::Write::Close { number: 1 }, skein_forge_client::Condition::None)
            .start
            .expect("fixture position"),
        listed: skein_lib::Time::from_nanos(2),
        comment_after: 3,
        comment_page: 4,
        comment_scanning: true,
        comment_repair: false,
        review_page: 5,
        comments: Box::new([skein_forge_client::Delivery { id: 6, revision: 7 }]),
        reviews: Box::new([skein_forge_client::Delivery { id: 8, revision: 9 }]),
        cached: Box::new(skein_forge_client::Cached { item: Some(summary()), pull: Some(pull()), tip: Some([10; 32]) }),
        pushed: Some([11; 32]),
        echoes: Box::new([skein_forge_client::Echo::Comment(12), skein_forge_client::Echo::Review(13)]),
    }
}
pub fn client_rows() -> List<top::Stored> {
    let mut rows = List::with_capacity(6);
    for what in [
        skein_forge_client::What::Repository,
        skein_forge_client::What::Branch(Box::new([0, 255])),
        skein_forge_client::What::Pull(1),
        skein_forge_client::What::Issue(2),
    ] {
        rows.push(top::Stored::Client(skein_forge_client::Stored::Live(live(what)))).expect("fixture room");
    }
    for mark in [None, Some(skein_lib::Time::from_nanos(1))] {
        rows.push(top::Stored::Client(skein_forge_client::Stored::Repository(skein_forge_client::RepositoryRecord {
            repository: REPO,
            mark,
            clock: skein_lib::Time::from_nanos(2),
        })))
        .expect("fixture room");
    }
    rows
}

pub fn change_hot(row: top::ChangeRow) -> top::Stored {
    top::Stored::ChangeHot(Box::new(row.split().1))
}
pub(super) fn recorded_way_policy() -> top::change_way::ChangeWay {
    use top::change_way::{ChangeShare, ChangeWay, LandingCombine, WayCharter, WayGate, WayPathRule, WayRequirements};
    let landing = WayRequirements {
        ci: true,
        up_to_date: false,
        approvals: Box::new([top::settings::RuleApproval {
            role: 0,
            people: 1,
            freshness: top::JudgeFreshness::Exact,
        }]),
    };
    ChangeWay {
        way: Some(b"night-batch".as_slice().into()),
        priority: Some(3),
        share: Some(ChangeShare {
            alone: false,
            with: Some(Box::new([b"night-batch".as_slice().into()])),
            at_most: Some(4),
            combine: Some(LandingCombine::Squash),
        }),
        producer: Some(WayCharter::Project(b"implementer".as_slice().into())),
        producer_recipe: None,
        producer_doing: None,
        landing: landing.clone(),
        gates: Box::new([WayGate {
            name: b"review".as_slice().into(),
            defaults: true,
            path_only: true,
            llm: Some(jig_domain_tasks::LlmChoice {
                main: Some(jig_domain_tasks::ModelEffort {
                    model: 2,
                    effort: Some(1),
                    speed: Some(skein_lib::Name::from_checked(b"fast").unwrap()),
                }),
                subagents: Some(Box::new([jig_domain_tasks::ModelEffort { model: 0, effort: None, speed: None }])),
                account: None,
                later: None,
            }),
            blocking: false,
            freshness: temper_engine_domain_forge_change::Freshness::Clean,
            lens: Some(b"data safety".as_slice().into()),
            max_verdicts: None,
            doing: None,
            charter: WayCharter::Composed { way: b"test".as_slice().into(), recipe: b"review".as_slice().into() },
        }]),
        rules: Box::new([WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            landing,
            unless_only: true,
            gates: Box::new([b"review".as_slice().into()]),
        }]),
    }
}

pub fn change_cold(row: top::ChangeRow) -> top::Stored {
    top::Stored::ChangeCold(Box::new(row.split().0))
}
#[expect(clippy::too_many_lines, reason = "the fixture names every field in the stored change")]
pub fn change_row(state: temper_engine_domain_forge_change::State) -> top::ChangeRow {
    use temper_engine_domain_forge_change::{
        Cause, Change, Delegate, EffectResult, Freshness, Gate, GateKind, GateReport, Status,
    };
    top::ChangeRow {
        direct: false,
        landing_wait: None,
        work: None,
        settling: false,
        behind_wait: None,
        room: None,
        opened_source: None,
        handed_documents: None,
        source: None,
        source_head: None,
        prepared_base: None,
        goal_base_released: false,
        goal_branch_landing: None,
        kept: None,
        copy_update: None,
        copy_landing_repair: None,
        checks: None,
        regate: None,
        ci_recheck: None,
        task_release: Some(top::TaskRelease { revision: 3, at: skein_lib::Wall::from_nanos(7), measure: false }),
        job: None,
        signed: Box::new([]),
        task: 1,
        repository: REPO,
        branch: Box::new([2]),
        base: Box::new([3]),
        title: Box::new([4]),
        claims: Box::default(),
        reverts: Box::default(),
        body: Box::new([5]),
        priority: -6,
        ci: None,
        asks: Box::new([]),
        handed: 0,
        previous: None,
        change: Change {
            ended_held: None,
            early: temper_engine_domain_forge_change::Early::None,
            way: temper_engine_domain_forge_change::Way::Queue,
            task: 1,
            state,
            gates: Box::new([Gate {
                number: 7,
                kind: GateKind::Check,
                blocking: true,
                freshness: Freshness::Clean,
                eager: true,
            }]),
            clean: Box::new([[8; 32], [9; 32]]),
            gate_failures: Box::new([temper_engine_domain_forge_change::GateFailure { number: 7, count: 1 }]),
            capped_reviews: Box::new([]),
            released_resolution: true,
            released: Some(Cause::Failed),
            repairs: 10,
            resolutions: 11,
            updates: 12,
            stale: None,
            since: skein_lib::Wall::from_nanos(13),
            ready_since: Some(skein_lib::Wall::from_nanos(14)),
            owns_turn: true,
            last_head: Some([15; 32]),
            last_checked: None,
            last_checked_by: None,
            clock: None,
        },
        pull: Some(16),
        pending: Some(17),
        effect: EffectResult::Made,
        delegate: Some((18, Delegate::Gate { number: 19, head: [20; 32] })),
        delegate_status: Status::Passed,
        spec_revision: 0,
        gate_revision: 0,
        delegate_flake: false,
        delegate_no_test: false,
        delegate_head: None,
        delegate_words: None,
        verdicts: Box::new([GateReport { revision: 0, number: 21, head: [22; 32], status: Status::Failed }]),
        milestone: None,
        person: None,
        goal_title: None,
        draft: None,
        goal: None,
        ending: None,
        repair_tasks: Box::new([]),
        child_recipes: Box::new([]),
        raised: top::RaisedLines::default(),
        resolution_tasks: Box::new([]),
        result: top::ChangeResult::empty(),
        gate_remarks: Box::new([top::GateRemark { number: 23, head: [24; 32], words: Box::new([25]) }]),
        drift: Some(Cause::BranchMoved),
        base_repair: true,
        queue_repair: Some(26),
        queue_repairs: 27,
        way_policy: None,
        producing_charter: 2,
        review_charter: 4,
        producing_llm: None,
        review_llm: None,

        questions: temper_engine_domain_forge_change::Questions::default(),
        effect_account: None,
        producer_failure: None,
        temper_dir_fault: None,
        owner_ask: None,
        owner_signed: None,
        owner_words: None,
        direct_approvals: None,
        runner_ci: None,
        close_at: None,
        close_failures: None,
        close_refresh: None,
        report: Box::new([]),
        repairs: Some([28; 32]),
        follows: None,
        catch_up: None,
        close: None,
        merge_result: None,
        land: None,
        history: None,
        follow_check: None,
    }
}
/// A close refused against known tips, before saving its hot part.
pub fn refused_close_row() -> top::ChangeRow {
    use temper_engine_domain_forge_change::{Cause, CloseAt, CloseRefused, Hold, State};
    let mut row = change_row(State::Held {
        was: Box::new(State::Producing { requested: true }),
        hold: Hold::new(Cause::CloseRefused, skein_lib::Wall::EPOCH),
    });
    row.close_at = Some(CloseAt {
        branch: [3; 32],
        landing: [4; 32],
        asked: true,
        refused: Some(CloseRefused { counts: Some([5; 32]) }),
        outdated: None,
    });
    row
}

/// A merge job with its catch-up commit and retained result (temper/docs/design/domain/forge/change/repairs.md).
pub fn merge_change_row(from: Option<[u8; 32]>) -> top::ChangeRow {
    use temper_engine_domain_forge_change::{Delegate, State};
    let mut row = change_row(State::Resolving { requested: true, base: [28; 32] });
    row.delegate = Some((18, Delegate::Merge { base: [28; 32], from }));
    row.catch_up = Some([29; 32]);
    row.merge_result = Some(Box::from(b"settled known conflicts".as_slice()));
    row
}

pub fn change_states() -> List<temper_engine_domain_forge_change::State> {
    use temper_engine_domain_forge_change::{Cause, Hold, Judged, Repair, State};
    let mut states = List::with_capacity(25);
    for state in [
        State::Taking { requested: true },
        State::Producing { requested: true },
        State::Opening { requested: false },
        State::Recreating { head: [1; 32] },
        State::Reopening { requested: true, retarget: false },
        State::Checking { head: [2; 32] },
        State::Gating { head: [3; 32], asked: Box::new([4, 5]) },
        State::CancellingGates { head: [3; 32] },
        State::Queued { head: [6; 32], ready_since: skein_lib::Wall::from_nanos(7) },
        State::First { head: [8; 32], ready_since: skein_lib::Wall::from_nanos(9) },
        State::Updating { from: [10; 32], base: [11; 32], ready_since: skein_lib::Wall::from_nanos(12) },
        State::WaitingProducer { base: [12; 32] },
        State::Resolving { requested: true, base: [13; 32] },
        State::Repairing { requested: true, why: Repair::Gate(14) },
        State::Repairing { requested: true, why: Repair::Review { head: [7; 32] } },
        State::Landing { head: [15; 32] },
        State::Landed { merge: [16; 32], since: skein_lib::Wall::from_nanos(17) },
        State::Red { merge: [18; 32], since: skein_lib::Wall::from_nanos(19) },
        State::Cleared { merge: [20; 32] },
        State::Uncleared { merge: [21; 32] },
        State::Ended,
        State::Repairing { requested: false, why: Repair::Ci },
        State::Repairing { requested: true, why: Repair::Semantic },
    ] {
        states.push(state).expect("fixture room");
    }
    states
        .push(State::Held {
            was: Box::new(State::Checking { head: [17; 32] }),
            hold: Hold::new(Cause::Stalled, skein_lib::Wall::EPOCH),
        })
        .expect("fixture room");
    states
        .push(State::Held {
            was: Box::new(State::Repairing { requested: false, why: Repair::Ci }),
            hold: Hold {
                cause: Cause::RedStands,
                since: skein_lib::Wall::from_nanos(18),
                words: b"the red stands at the same head and spec".as_slice().into(),
                judged: Some(Judged { head: [15; 32], spec: 0 }),
            },
        })
        .expect("fixture room");
    states
}

pub fn issue_row() -> top::IssueRow {
    use temper_engine_domain_forge_issues::{GoalView, Milestone, MilestoneKey, Phase, PlanItem, Projected};
    let keys = [
        MilestoneKey::Lifecycle { task: 1, position: 2 },
        MilestoneKey::TaskRevision { task: 3, revision: 4 },
        MilestoneKey::PlanAccepted,
        MilestoneKey::Revision(5),
        MilestoneKey::ChangeLanded(6),
        MilestoneKey::ChangeHeld(7),
        MilestoneKey::Report(8),
        MilestoneKey::Finished,
    ];
    let mut milestones = List::with_capacity(8);
    for key in keys {
        milestones.push(Milestone { key, text: "milestone λ".into() }).expect("fixture room");
    }
    let mut plan = List::with_capacity(7);
    for phase in
        [Phase::Waiting, Phase::Active, Phase::Settling, Phase::Held, Phase::Done, Phase::Failed, Phase::Cancelled]
    {
        plan.push(PlanItem { text: "task λ".into(), phase }).expect("fixture room");
    }
    let state = Projected {
        opened: true,
        digest: Some([9; 32]),
        last_body: Some(skein_lib::Wall::from_nanos(10)),
        body_revision: 11,
        milestones: Box::new(keys),
        closed: true,
    };
    top::IssueRow {
        goal: 12,
        repository: REPO,
        state: state.clone(),
        number: Some(13),
        pending: Some(14),
        before: Some(state),
        failed: true,
        desired: Some(GoalView {
            phase: Phase::Done,
            goal: 12,
            repository: 2,
            title: "goal λ".into(),
            goal_text: "goal text λ".into(),
            plan: plan.into_boxed(),
            milestones: milestones.into_boxed(),
            finished: Some("finished λ".into()),
        }),
    }
}

pub fn forge_record() -> top::ForgeRecord {
    top::ForgeRecord {
        person: None,
        git_program: Some(b"/data/bin/git".as_slice().into()),
        link_client: None,
        number: u16::MAX,
        kind: top::Kind::Forgejo,
        mode: top::Mode::Connected,
        state: top::ForgeState::Kept,
        place: top::Place {
            api: top::Address {
                host: b"forge.example".as_slice().into(),
                port: 443,
                tls: Some(b"forge.example".as_slice().into()),
            },
            git: b"https://forge.example".as_slice().into(),
            web: Some(b"https://forge.example".as_slice().into()),
        },
        read_only: false,
        bot: top::Bot {
            login: b"bot".as_slice().into(),
            name: b"Temper".as_slice().into(),
            email: b"bot@example.com".as_slice().into(),
        },
        asked: true,
        first: Some(top::FirstIntent::Empty(top::EmptyIntent {
            playground: true,
            sample: false,
            org: b"playground".as_slice().into(),
            repository: b"widget".as_slice().into(),
            label: b"playground".as_slice().into(),
        })),
    }
}

/// A policy row with every bounded collection full.
pub(super) const CHECKS: top::ChecksRevision = top::ChecksRevision { number: 17, commit: [29; 32] };

pub(super) fn tier_with_checks(checks: Option<top::ChecksRevision>) -> top::Stored {
    let mut row = tier_row();
    row.record.run.as_mut().expect("fixture run").checks = checks;
    top::Stored::Tier(row)
}

pub fn tier_row() -> top::TierRow {
    use temper_engine_domain_forge_tiers as p;
    let mut tests = List::with_capacity(LIMITS.tiers.failing_tests);
    let mut flakes = List::with_capacity(LIMITS.tiers.failing_tests);
    for n in 0..LIMITS.tiers.failing_tests {
        let mut test = skein_lib::bytes::zeroed(usize::try_from(LIMITS.tiers.test_id_bytes).unwrap());
        test.fill(u8::try_from(n.checked_add(1).unwrap()).unwrap());
        flakes.push(p::Flake { test: test.clone(), count: u32::MAX }).unwrap();
        tests.push(test).unwrap();
    }
    let tests = tests.into_boxed();
    let failures = p::Failures::Tests(tests.clone());
    let mut landings = List::with_capacity(2 * LIMITS.changes + 1);
    let mut blamed = List::with_capacity(landings.capacity());
    for n in 0..landings.capacity() {
        landings
            .push(p::Landing { commit: [u8::try_from(n).unwrap(); 32], key: [u8::try_from(n).unwrap(); 32] })
            .unwrap();
        blamed.push(p::Blame::Owns(failures.clone())).unwrap();
    }
    let landings = landings.into_boxed();
    let pending = tier_pending(&landings);
    let mut waiting = List::with_capacity(2 * LIMITS.changes + 1);
    for _ in 0..waiting.capacity() {
        let mut places = List::with_capacity(LIMITS.tiers.failing_tests);
        for place in 0..LIMITS.tiers.failing_tests {
            places.push(u16::try_from(place).unwrap()).unwrap();
        }
        waiting
            .push(p::Group {
                low: 0,
                high: u32::try_from(landings.len().checked_sub(1).unwrap()).unwrap(),
                tests: places.into_boxed(),
            })
            .unwrap();
    }
    top::TierRow {
        whole_run: None,
        whole: None,
        job_reading: None,
        job_observations: Box::new([]),
        many: None,
        posting: None,
        hold: None,
        waiting: Box::new([]),
        unkept: 0,
        observations: Box::new([b'o'; 8192]),
        requested: true,
        cancelled: true,
        purpose: Some(top::purpose::EffectPurpose::Tier { repository: REPO, tier: 0, run: 3, operation: 1, part: 2 }),
        pending,
        baseline: Some(top::TierLanding { commit: [1; 32], key: Some([2; 32]) }),
        branch: top::TierBranch::Pending { entry: 17 },
        probe: Some(top::TierProbeBranch { landing: 1, branch: top::TierBranch::Pending { entry: 19 } }),
        flight: Some(tier_flight()),
        held: Some(top::TierHeld::Faults(temper_engine_domain_forge_landing::Fault::Cancelled)),
        result: Some(top::Receipt {
            report: temper_engine_domain_forge::ReceiptReport::Unset,
            base: None,
            jobs: Box::new([]),
            logs: Box::new([b'l'; 8192]),
            passed: false,
            failures: Some(failures.clone()),
            candidate: [4; 32],
            ended: skein_lib::Wall::EPOCH,
            run: top::ReceiptRun { id: 71, number: 1, url: Box::new([b'u'; 2048]) },
        }),
        received: true,
        goals: Box::new([]),
        goal: None,
        started: None,
        repository: REPO,
        tier: Box::new([b'a'; 32]),
        task: Some(51),
        record: p::Record {
            sequence: 2,
            last_run: None,
            judged: Some(p::Judged { tip: [2; 32], key: [3; 32] }),
            failing: failures.clone(),
            flakes: flakes.into_boxed(),
            run: Some(p::Run {
                checks: None,
                number: 3,
                tip: [4; 32],
                key: [5; 32],
                faults: 2,
                part: p::Part::Probe {
                    landing: 1,
                    low: 0,
                    high: u32::try_from(landings.len().checked_sub(1).unwrap()).unwrap(),
                    waiting: waiting.into_boxed(),
                    tests: p::Selection::Tests(tests.clone()),
                    finding: p::Finding { failing: failures.clone(), flakes: tests, blamed: blamed.into_boxed() },
                },
                landings,
            }),
        },
    }
}

pub fn tier_posting(failing: &temper_engine_domain_forge_tiers::Failures) -> top::TierPosting {
    use temper_engine_domain_forge_tiers as p;
    let bound = LIMITS.changes.checked_mul(2).unwrap().checked_add(1).unwrap();
    let mut landings = List::with_capacity(bound);
    for _ in 0..bound {
        landings
            .push(top::TierPostedLanding {
                commit: [1; 32],
                blame: p::Blame::Owns(failing.clone()),
                change: Some(u64::MAX),
            })
            .unwrap();
    }
    let mut comments = List::with_capacity(top::tiers::posting_comments(&LIMITS).unwrap());
    for _ in 0..comments.capacity() {
        comments
            .push(top::TierComment {
                pull: u64::MAX,
                landing: [1; 32],
                kind: top::TierCommentKind::Repaired { by: Some(u64::MAX) },
            })
            .unwrap();
    }
    top::TierPosting {
        number: u64::MAX,
        tip: [1; 32],
        link: Box::new([b'u'; 2048]),
        check: skein_forge::api::Check::Failed,
        description: Box::new([b'd'; 140]),
        landings: landings.into_boxed(),
        comments: comments.into_boxed(),
        next: 0,
        entry: Some(u64::MAX),
        part: 0,
        op_bytes: LIMITS.client.op_bytes,
    }
}

fn tier_pending(landings: &[temper_engine_domain_forge_tiers::Landing]) -> Box<[top::TierLanding]> {
    let mut pending = List::with_capacity(u32::try_from(landings.len()).unwrap());
    for landing in landings {
        pending.push(top::TierLanding { commit: landing.commit, key: Some(landing.key) }).unwrap();
    }
    pending.into_boxed()
}

fn tier_flight() -> top::TierFlight {
    let mut jobs = List::with_capacity(LIMITS.client.rows);
    for id in 0..LIMITS.client.rows {
        jobs.push(skein_forge::api::JobAttempt { head: [4; 32], run: 71, job: u64::from(id), attempt: 1 }).unwrap();
    }
    top::TierFlight {
        clock: None,
        entry: 18,
        start: Some(skein_lib::Time::ZERO),
        since: Some(skein_lib::Time::ZERO),
        waiting: true,
        next: Some(skein_lib::Time::ZERO),
        run: Some(71),
        pending: jobs.into_boxed(),
        fault: Some(temper_engine_domain_forge_landing::Fault::Lost),
        report: Some(top::ReceiptRun { id: 71, number: 1, url: Box::new([b'u'; 2048]) }),
    }
}

pub fn tier_goals() -> Box<[top::TierGoal]> {
    let mut goals = List::with_capacity(LIMITS.holds);
    let failures = tier_row().record.failing;
    for goal in 0..LIMITS.holds {
        goals
            .push(top::TierGoal {
                goal: u64::from(goal),
                branch: Box::new([b'g'; 4096]),
                tip: Some([6; 32]),
                ran: Some([7; 32]),
                failing: failures.clone(),
                started: Some(skein_lib::Time::from_nanos(u64::MAX)),
            })
            .unwrap();
    }
    goals.into_boxed()
}

pub fn finding() -> top::Finding {
    let mut ids = List::with_capacity(64);
    for number in 0_u8..64 {
        let mut id: Box<[u8]> = Box::new([b'k'; 512]);
        *id.last_mut().expect("nonempty signature key") = number;
        ids.push(id).expect("bounded signature ids");
    }
    let mut goals = List::with_capacity(64);
    for _ in 0_u32..64 {
        goals
            .push(top::BlamedGoal { goal: u64::MAX, milestone: Some(u64::MAX), person: Some(u64::MAX) })
            .expect("bounded blamed goals");
    }
    let mut members = List::with_capacity(64);
    for _ in 0_u32..64 {
        members.push(top::BlamedMember { change: u64::MAX, piece: Some(u64::MAX) }).unwrap();
    }
    let landing = top::BlamedLanding { members: members.into_boxed(), commit: [255; 32], goals: goals.into_boxed() };
    let mut landings = List::with_capacity(256);
    for _ in 0_u32..256 {
        landings.push(landing.clone()).expect("bounded blamed landings");
    }
    top::Finding {
        filed_tests: Some(64),
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: u32::MAX,
        number: u32::MAX,
        kind: top::FindingKind::Feedback,
        severity: top::Severity::High,
        area: Some(Box::new([b'a'; 32])),
        state: top::FindingState::Dropped,
        title: Box::new([b't'; 200]),
        body: Box::new([b'b'; 4096]),
        filer: top::Filer::Task(u64::MAX),
        at: skein_lib::Wall::from_nanos(u64::MAX),
        why: Some(Box::new([b'w'; 200])),
        hander: Some(top::Filer::Party(u64::MAX)),
        goal: Some(u64::MAX),
        reason: Some(Box::new([b'r'; 400])),
        signature: Some(top::FindingSignature {
            repository: REPO,
            source: Box::new([b's'; 64]),
            ids: ids.clone().into_boxed(),
            first: Box::new([b'f'; 512]),
            many: false,
        }),
        seen: Some(u32::MAX),
        blame: Some(top::FindingBlame {
            strength: top::BlameStrength::Moved,
            landings: landings.into_boxed(),
            moved: Some(top::BlameMove { by: top::Filer::Party(u64::MAX), why: Box::new([b'w'; 200]) }),
        }),
        repair: Some(top::FindingRepair {
            answered: false,
            goal: u64::MAX,
            made: true,
            attempts: u8::MAX,
            cancelled: true,
            failing: ids.into_boxed(),
            until: Some(skein_lib::Wall::from_nanos(u64::MAX)),
            judging: Some(top::RepairJudging::Landing([255; 32])),
        }),
        cleared: Some(top::FindingCleared { run: u64::MAX, at: skein_lib::Wall::from_nanos(u64::MAX) }),
    }
}
