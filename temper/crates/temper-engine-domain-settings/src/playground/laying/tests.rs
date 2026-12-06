//! The pure allocation and commit header, independently of restart or forge calls.
use super::*;
use forge::playground_story::{
    ChatKind, SeedChat, SeedCheck, SeedOffer, SeedPiece, SeedResult, SeedTimes, SeedTriager,
};
use jig::tasks as t;
use jig_domain_contract::ops::party::TemplateExecutor;

// Deliberately unequal nonzero marks; each family must advance independently.
const OLD_TASKS: u64 = 47;
const OLD_RUNS: u64 = 19;
const OLD_MESSAGES: u64 = 91;
const OLD_COMMITS: u64 = 32;
const NAMED_FIRST: &[u8] = b"z-first";
const NAMED_SECOND: &[u8] = b"a-second";
const FIRST_BODY: &[u8] = b"an opaque worker turn";

fn deployment() -> Deployment {
    Deployment {
        tasks: OLD_TASKS,
        runs: OLD_RUNS,
        messages: OLD_MESSAGES,
        commits: OLD_COMMITS,
        ..Counters::bootstrap([1; 16], jig_domain_contract::settings::Budgets::Off).deployment()
    }
}

fn chat(name: &[u8], bodies: Box<[Box<[u8]>]>) -> SeedChat {
    SeedChat {
        name: name.into(),
        kind: ChatKind::AskTemper,
        words: b"Ask".as_slice().into(),
        offer: None,
        conversation: bodies,
        times: SeedTimes { created: Duration::ZERO, activity: Duration::ZERO },
    }
}

fn seed() -> Seed {
    Seed {
        chats: Box::new([chat(NAMED_FIRST, Box::new([FIRST_BODY.into()])), chat(NAMED_SECOND, Box::new([]))]),
        pieces: Box::new([]),
        triager: None,
        brief: None,
    }
}

#[test]
fn numbering_keeps_seed_order_and_uses_each_counter() {
    let seed = seed();
    let numbers = number(&seed, &deployment());
    assert_eq!(numbers.task(NAMED_FIRST), Some(OLD_TASKS + 1));
    assert_eq!(numbers.task(NAMED_SECOND), Some(OLD_TASKS + 2));
    assert_eq!(numbers.get(NAMED_FIRST).attempt, Some(OLD_RUNS + 1));
    assert_eq!(numbers.get(NAMED_SECOND).attempt, Some(OLD_RUNS + 2));
}

fn piece(name: &[u8], way: &[u8], requester: Requester, state: PieceState) -> SeedPiece {
    SeedPiece {
        name: name.into(),
        way: way.into(),
        title: name.into(),
        words: Box::new([]),
        requester,
        after: Box::new([]),
        spend: None,
        conversation: Box::new([]),
        times: SeedTimes { created: Duration::ZERO, activity: Duration::ZERO },
        state,
    }
}

fn landed() -> PieceState {
    PieceState::Landed { files: Box::new([]), report: None }
}

fn built() -> PieceState {
    PieceState::Ended { result: SeedResult::Change }
}

fn checking() -> PieceState {
    PieceState::Checking {
        files: Box::new([]),
        checks: Box::new([SeedCheck::Running { left: Duration::from_secs(5) }]),
    }
}

fn arrived() -> Seed {
    use PieceState::{Asking, Ended, Landed, Running, Waiting};
    use Requester::{Chat, Person, Piece, Triager};

    let mut copy = chat(b"copy", Box::new([]));
    copy.kind = ChatKind::Copy;
    copy.offer = Some(SeedOffer {
        way: b"land".as_slice().into(),
        title: b"Land the copy".as_slice().into(),
        words: Box::new([]),
        accepted: true,
    });
    Seed {
        chats: Box::new([copy]),
        pieces: Box::new([
            piece(b"g", b"goal", Person, Landed { files: Box::new([]), report: Some(b"Done".as_slice().into()) }),
            piece(b"g/change", b"change", Piece(b"g".as_slice().into()), landed()),
            piece(b"g/change/build", b"build", Piece(b"g/change".as_slice().into()), built()),
            piece(b"v", b"change", Person, landed()),
            piece(b"v/build", b"build", Piece(b"v".as_slice().into()), built()),
            piece(
                b"v/review",
                b"review",
                Piece(b"v".as_slice().into()),
                Ended { result: SeedResult::Approved { words: b"Looks good".as_slice().into() } },
            ),
            piece(b"ask", b"goal", Person, Asking { question: b"Which?".as_slice().into(), choices: Box::new([]) }),
            piece(b"wait", b"goal", Person, Waiting),
            piece(b"triaged", b"change", Triager, checking()),
            piece(b"triaged/build", b"build", Piece(b"triaged".as_slice().into()), built()),
            piece(b"milestone", b"milestone", Person, Running),
            piece(b"land", b"land", Chat(b"copy".as_slice().into()), checking()),
        ]),
        triager: Some(SeedTriager {
            name: b"triager".as_slice().into(),
            words: b"Triage".as_slice().into(),
            now: b"One in flight\nChecking the change.".as_slice().into(),
            conversation: Box::new([]),
            times: SeedTimes { created: Duration::ZERO, activity: Duration::ZERO },
        }),
        brief: None,
    }
}

#[test]
fn numbering_the_arrival_reserves_runs_and_history_before_rows() {
    let seed = arrived();
    let old = deployment();
    let numbers = number(&seed, &old);
    let entries: [(&[u8], Option<u64>); 14] = [
        (b"copy", Some(1)),
        (b"g", Some(2)),
        (b"g/change", None),
        (b"g/change/build", Some(3)),
        (b"v", None),
        (b"v/build", Some(4)),
        (b"v/review", Some(5)),
        (b"ask", Some(6)),
        (b"wait", None),
        (b"triaged", None),
        (b"triaged/build", Some(7)),
        (b"milestone", None),
        (b"land", None),
        (b"triager", Some(8)),
    ];
    let mut expected = old.tasks;
    for (name, run) in entries {
        expected = expected.checked_add(1).expect("fixture task fits");
        assert_eq!(numbers.task(name), Some(expected), "{name:?}");
        let attempt = if let Some(delta) = run { old.runs.checked_add(delta) } else { None };
        assert_eq!(numbers.get(name).attempt, attempt, "{name:?}");
    }
    assert_eq!(numbers.branch(b"g"), Some(b"temper/49/g49".as_slice()));
    assert_eq!(numbers.branch(b"g/change"), Some(b"temper/49/c50".as_slice()));
    assert_eq!(numbers.branch(b"v"), Some(b"temper/52/c52".as_slice()));
    assert_eq!(numbers.branch(b"ask"), Some(b"temper/55/g55".as_slice()));
    assert_eq!(numbers.branch(b"wait"), None);
    assert_eq!(numbers.branch(b"triaged"), Some(b"temper/61/c57".as_slice()));
    assert_eq!(numbers.branch(b"land"), Some(b"temper/60/c60".as_slice()));
    assert_eq!(numbers.branch(b"triaged/build"), None);
    assert_eq!(numbers.offer(b"copy"), Some(1));
    assert_eq!(numbers.offer(b"g"), None);
    assert_eq!(numbers.note(b"g"), Some(old.messages + 1));
    assert_eq!(numbers.note(b"v"), None);
    assert_eq!(numbers.question(b"ask"), Some(old.messages + 8));
    assert_eq!(numbers.question(b"wait"), None);
    assert_eq!(numbers.note(b"triager"), Some(old.messages + 10));
    for (name, delta) in [
        (b"g".as_slice(), 2),
        (b"g/change", 3),
        (b"g/change/build", 4),
        (b"v", 5),
        (b"v/build", 6),
        (b"v/review", 7),
        (b"triaged/build", 9),
    ] {
        assert_eq!(numbers.get(name).result_position, Some(old.messages + delta), "{name:?}");
    }
    let chain = numbers.get(b"g").closer.as_ref().expect("landed goal has closer numbers");
    assert_eq!((chain.closer.task, chain.closer.result_position), (old.tasks + 15, old.messages + 11));
    assert_eq!((chain.close.task, chain.close.result_position), (old.tasks + 16, old.messages + 12));
    assert_eq!((chain.land.task, chain.land.result_position), (old.tasks + 17, old.messages + 13));
    let (previous, moved) = numbers.deployments();
    assert_eq!(previous, old);
    assert_eq!(
        moved,
        Deployment {
            tasks: old.tasks + 17,
            runs: old.runs + 8,
            messages: old.messages + 13,
            commits: old.commits + 1,
            ..old
        }
    );
}

fn site() -> Site {
    let project = 1;
    let person = 2;
    let ask = jig::Template {
        number: 5,
        name: None,
        shown: Box::new([]),
        resources: Box::new([]),
        executor: TemplateExecutor::Charter(11),
        contract: t::Contract::Report { words: 256 },
        shallower: 1,
        budget: t::TemplateBudget::AsAllowed { cap: None },
        deadline: t::TemplateDeadline::None,
        tracked: None,
        flags: t::Flags {
            conversation: true,
            listed: true,
            retention: t::Retention::Kept,
            ended_by: t::EndedBy::Result,
        },
        label: 1,
        grace: None,
        llm: None,
    };
    Site {
        repository: skein_forge::api::Repository { forge: 1, repository: 1 },
        project,
        landing: b"main".as_slice().into(),
        person,
        connector: 1,
        settings: 1,
        charters: 0,
        authority: jig_tasks_kit::authority(),
        funding: t::FundingRecord {
            funder: t::Funder::Period { project, period: 1 },
            period: Some(t::PeriodTimes { began: Wall::EPOCH, next: None }),
            parent: None,
            made: 0,
            closed: false,
            numbers: t::Numbers { budget: 10_000, reserved: 0, spent: 0, spent_below: 0 },
        },
        last_decision: 0,
        ask,
        triager: None,
        transcript_endpoint: 1,
        limits: jig_tasks_kit::LIMITS,
        ways: Box::new([]),
        checking: None,
        review_charter: 4,
    }
}

#[test]
fn commit_rows_keep_the_moved_header_past_all_ids() {
    let seed = seed();
    let numbers = number(&seed, &deployment()).at_site(site());
    let rows = rows(&seed, &numbers, &Forged { home: [0; 32], changes: Box::new([]) }, Wall::EPOCH);
    let mut header = None;
    let mut max_task = 0;
    let mut max_run = 0;
    for record in &rows {
        match record {
            Record::Core(jig::Record::Core(jig::CoreRecord::Deployment(row))) => {
                assert!(header.replace(*row).is_none());
            }
            Record::Core(jig::Record::Tasks(t::Stored::Live(row))) => {
                max_task = max_task.max(row.number);
                max_run = max_run.max(row.attempt);
            }
            Record::Core(jig::Record::Tasks(t::Stored::LiveCold { number, .. })) => max_task = max_task.max(*number),
            Record::Core(jig::Record::Core(jig::CoreRecord::Turn(turn))) => {
                max_task = max_task.max(turn.task);
                max_run = max_run.max(turn.attempt);
            }
            Record::Core(jig::Record::Core(jig::CoreRecord::RunProof(proof))) => {
                max_task = max_task.max(proof.task);
                max_run = max_run.max(proof.attempt);
            }
            Record::Core(jig::Record::Core(jig::CoreRecord::Terminal(terminal))) => {
                max_task = max_task.max(terminal.task);
                max_run = max_run.max(terminal.attempt);
            }
            Record::Core(jig::Record::Tasks(t::Stored::Activity(activity))) => max_task = max_task.max(activity.task),
            Record::Core(jig::Record::Tasks(t::Stored::Ledger(_))) => {}
            Record::Core(_) | Record::Forge { .. } => panic!("unexpected row for two Ask temper chats: {record:?}"),
        }
    }
    let kept = header.expect("the header is saved in the same commit");
    assert_eq!(kept.tasks, max_task);
    assert_eq!(max_run, OLD_RUNS + 1, "only the rendered conversation has a run on disk");
    assert_eq!(kept.tasks, OLD_TASKS + 2);
    assert_eq!(kept.runs, OLD_RUNS + 2);
    assert_eq!(kept.commits, OLD_COMMITS + 1);
    assert_eq!(kept.messages, OLD_MESSAGES);
}
