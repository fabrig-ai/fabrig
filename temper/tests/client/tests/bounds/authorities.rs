use jig_client::contract as c;
use jig_client_protocol_link::{Limits, translate};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_core_kit::stories::instructions;
use jig_domain_contract::ops::party::HoldOwner;
use jig_domain_core::{self as core, documents as d, reads};
use jig_domain_tasks as tasks;
use jig_protocol_engine_clients::translate as engine;
use skein_lib::{List, Reader, Wall, Writer, usize_of};

// Standard admits 64 kinds, but the client wire holds 32.
const EXECUTOR_KINDS: u32 = 32;
// One component takes almost all of Standard's 4,096 authority bytes or 1,024 hold bytes.
const PATTERN_BYTES: usize = 4_000;
const RESOURCE_BYTES: usize = 1_000;
// Standard's document text bound; both people.words and tasks.message_bytes admit this.
const PLACED_REASON_BYTES: usize = 8_192;
const SEED: u64 = 181;
const READ: u64 = 70_001;
const CONNECTOR: u16 = 1;
const GRANT_KIND: u16 = 1;
const PROJECT: u32 = 1;
const GOAL: u64 = 2;
const PROPOSAL: u64 = 1;
const PERSON: u64 = 7;
const HOLD: u64 = 1;
const REVISION: u64 = 1;

#[test]
fn a_task_authority_keeps_all_wire_delegation_kinds() {
    let mut task = task_document();
    task.authority.executors = List::from_boxed(kinds());
    let wire = stock_wire();
    check_round_trips([("task authority", task_record(&task, &wire), expected_kinds())], &wire, |expected, value| {
        let c::ReadValue::Task(value) = value else { return false };
        value.authority.authority.delegation.kinds.as_slice() == expected.as_ref()
    });
}

#[test]
fn a_proposed_goal_keeps_all_wire_delegation_kinds() {
    let mut goal = jig_tasks_kit::task(GOAL, &[]);
    goal.authority.delegation.kinds = kinds();
    let ended = reads::Ended {
        value: reads::EndedValue::PersonProposal {
            proposal: Box::new(tasks::PersonProposal {
                number: PROPOSAL,
                proposer: PERSON,
                project: PROJECT,
                action: tasks::PersonAction::Batch(Box::new([goal])),
                reason: b"A proposed goal".as_slice().into(),
                state: tasks::PersonProposalState::Accepted { by: tasks::Party::Person(PERSON) },
            }),
            decision: None,
        },
        at: Some(Wall::EPOCH),
        by: Some(tasks::Party::Person(PERSON)),
    };
    let wire = stock_wire();
    let record = w::ReadValue::Ended(Box::new(engine::objects::ended(&ended, &[], &wire).expect("engine goal")));
    check_round_trips([("proposed goal authority", record, expected_kinds())], &wire, |expected, value| {
        let c::ReadValue::Ended(value) = value else { return false };
        let c::EndedValue::PersonProposal { proposal, .. } = &value.value else { return false };
        proposal.goal.authority.delegation.kinds.as_slice() == expected.as_ref()
    });
}

#[test]
fn grants_keep_whole_pattern_segments_and_both_end_forms() {
    let mut task = task_document();
    let long = vec![b'x'; PATTERN_BYTES].into_boxed_slice();
    let short: Box<[u8]> = b"leaf".as_slice().into();
    let wire = stock_wire();
    let rows = [
        (
            "Pattern.segments[]",
            List::from_boxed(Box::new([long.clone()])),
            d::PatternEnd::Exact(short.clone()),
            c::PatternEnd::Exact(short),
        ),
        (
            "PatternEndExact.value",
            List::with_capacity(0),
            d::PatternEnd::Exact(long.clone()),
            c::PatternEnd::Exact(long.clone()),
        ),
        ("PatternEndOpen.value", List::with_capacity(0), d::PatternEnd::Open(long.clone()), c::PatternEnd::Open(long)),
    ];
    let records = rows.into_iter().map(|(label, segments, last, expected_end)| {
        task.authority.grants = List::from_boxed(Box::new([d::GrantLine {
            connector: CONNECTOR,
            kind: GRANT_KIND,
            segments: segments.clone(),
            last,
        }]));
        (label, task_record(&task, &wire), c::Pattern { segments, last: expected_end })
    });
    check_round_trips(records, &wire, |expected, value| {
        let c::ReadValue::Task(value) = value else { return false };
        let [grant] = value.authority.authority.grants.as_slice() else { return false };
        grant.pattern == *expected
    });
}

#[test]
fn a_resource_wait_keeps_its_whole_path_segment() {
    let mut task = task_document();
    let segment = vec![b'x'; RESOURCE_BYTES].into_boxed_slice();
    task.wait = Some(core::Wait {
        task: task.chip.number,
        kind: core::WaitKind::Resource,
        object: core::WaitObject::Resource {
            name: tasks::Name { connector: CONNECTOR, path: Box::new([segment.clone()]) },
            holder: None,
        },
        since: Wall::EPOCH,
        bound: core::Bound::None(core::Unbounded::NoDeadline),
        hears: None,
        deferral: None,
    });
    let wire = stock_wire();
    check_round_trips([("WaitResourceName.path[]", task_record(&task, &wire), segment)], &wire, |segment, value| {
        let c::ReadValue::Task(value) = value else { return false };
        let Some(wait) = &value.wait else { return false };
        let c::WaitObject::Resource { name, .. } = &wait.object else { return false };
        name.connector == CONNECTOR && name.path.as_slice() == std::slice::from_ref(segment)
    });
}

#[test]
fn a_placed_hold_keeps_its_whole_projected_reason() {
    let mut task = task_document();
    let reason = vec![b'x'; PLACED_REASON_BYTES].into_boxed_slice();
    task.hold = Some(d::HoldPhaseLine {
        placed: Some(d::PlacedLine {
            number: HOLD,
            owner: HoldOwner::Party { person: PERSON },
            mode: tasks::Mode::Stop,
            scope: tasks::Scope::Subtree { task: task.chip.number },
            reason: reason.clone(),
            placed_at: Wall::EPOCH,
            revision: REVISION,
            lifted: false,
            may_lift: true,
        }),
        words: None,
        circle: None,
        account: None,
        source: None,
        reason: tasks::Hold::Placed { hold: HOLD },
        revision: REVISION,
        before: d::PriorPhase::Waiting,
        escalation: None,
        tries: tasks::Tries::NONE,
        hold_wait_since: None,
    });
    let wire = stock_wire();
    check_round_trips([("PlacedLine.reason", task_record(&task, &wire), reason)], &wire, |reason, value| {
        let c::ReadValue::Task(value) = value else { return false };
        value.hold.as_ref().and_then(|hold| hold.placed()).is_some_and(|placed| placed.reason == *reason)
    });
}

fn kinds() -> Box<[tasks::AuthorityExecutor]> {
    (1..=EXECUTOR_KINDS).map(tasks::AuthorityExecutor::Job).collect()
}

fn expected_kinds() -> Box<[c::AuthorityExecutor]> {
    (1..=EXECUTOR_KINDS).map(c::AuthorityExecutor::Job).collect()
}

fn task_document() -> d::Task {
    let mut engine = instructions::world(SEED);
    let task = engine.assigned.as_ref().expect("assigned task").task;
    let mut task = instructions::task_document(&mut engine, task, READ);
    task.llm = None; // There is no model catalogue in these read round trips.
    task
}

fn stock_wire() -> w::Limits {
    jig_protocol_config::stock().clients.wire
}

fn task_record(task: &d::Task, wire: &w::Limits) -> w::ReadValue {
    w::ReadValue::Task(engine::task::document(task, &[], wire).expect("engine task document"))
}

fn shells() -> [(&'static str, temper_client_domain::Limits); 4] {
    [
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ]
}

fn check_round_trips<Expected>(
    records: impl IntoIterator<Item = (&'static str, w::ReadValue, Expected)>,
    wire: &w::Limits,
    preserves: impl Fn(&Expected, &c::ReadValue) -> bool,
) {
    let shells = shells().map(|(name, preset)| {
        (name, Limits::new(preset.client.domain, preset.client.exchanges).expect("shipped link limits"))
    });
    let mut problems = Vec::new();
    for (field, record, expected) in records {
        let mut writer = Writer::new(usize_of(record.measure(wire).expect("stock wire bound")));
        record.write(wire, &mut writer).expect("encoded stock record");
        let bytes = writer.finish();
        for (shell, limits) in &shells {
            match translate::reads::value(&bytes, limits) {
                Ok(value) if preserves(&expected, &value) => (),
                Ok(_) => problems.push(format!("{shell}: {field} changed on the round trip")),
                Err(problem) => {
                    let wire = w::ReadValue::decode(limits.receiving(), &mut Reader::new(&bytes)).err();
                    problems.push(format!("{shell}: {field} refused: {problem:?} (outer codec: {wire:?})"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
