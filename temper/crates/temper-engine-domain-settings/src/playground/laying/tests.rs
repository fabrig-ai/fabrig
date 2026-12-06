//! The pure allocation and commit header, independently of restart or forge calls.
use super::*;
use forge::playground_story::{ChatKind, SeedChat, SeedTimes};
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
    }
}

#[test]
fn numbering_keeps_seed_order_and_uses_each_counter() {
    let seed = seed();
    let numbers = number(&seed, &deployment());
    assert_eq!(numbers.task(NAMED_FIRST), Some(OLD_TASKS + 1));
    assert_eq!(numbers.task(NAMED_SECOND), Some(OLD_TASKS + 2));
    assert_eq!(numbers.get(NAMED_FIRST).attempt, Some(OLD_RUNS + 1));
    assert_eq!(numbers.get(NAMED_SECOND).attempt, None);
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
    assert_eq!(kept.runs, max_run);
    assert_eq!(kept.tasks, OLD_TASKS + 2);
    assert_eq!(kept.runs, OLD_RUNS + 1);
    assert_eq!(kept.commits, OLD_COMMITS + 1);
    assert_eq!(kept.messages, OLD_MESSAGES);
}
