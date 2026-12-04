//! Attempt, hold and deployment defaults (domain/tasks/lifecycle.md, 12; jig/docs/design/domain/engine/waits.md, 7).
use super::fixtures;
use crate::tasks_v13::Record as _;
use crate::{codec::core as core_codec, codec::tasks, tasks_v13 as wire};
use jig_domain_core_vocabulary::{CoreRecord, Counters, waits::WaitKind};
use jig_domain_tasks as d;
use skein_lib::{Buffer, Reader, Wall};

#[test]
fn attempts_holds_and_open_attempts_round_trip() {
    for known in [false, true] {
        let at = known.then_some(Wall::from_nanos(17));
        let end = known.then_some(d::EndKind::Failed { class: d::Class::Run, invalid_result: None, unreadable: None });
        let rows = [
            d::Stored::Attempt(d::AttemptRow {
                sources: None,
                task: 11,
                attempt: 3,
                claimed: at,
                started: at,
                ended: at,
                end: end.clone(),
                phases: known.then_some(5),
            }),
            d::Stored::Hold(d::HoldRow {
                task: 11,
                position: 9,
                at: Wall::from_nanos(17),
                held: d::Held {
                    was: d::Was::Closing(d::Closing {
                        stage: d::Stage::Run { attempt: 3 },
                        ending: d::Ending::Failed { reason: b"failed".as_slice().into() },
                    }),
                    why: d::Hold::Failures(d::Class::Run),
                    source: Some(Box::new(d::HoldSource::Preparation { words: b"reason".as_slice().into() })),
                },
            }),
        ];
        for row in rows {
            assert_eq!(saved_tasks(&row), Ok(row));
        }
        let mut record = fixtures::task_record();
        record.run_mut().expect("hosted fixture").open_attempt = known.then_some(d::OpenAttempt {
            sources: None,
            guide_limit: 0,
            attempt: 3,
            claimed: at,
            started: at,
            from: 4,
            end,
        });
        let row = d::Stored::Live(Box::new(record));
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

fn tasks_schema() -> &'static str {
    let mut text = None;
    for family in crate::JIG_STORE_SET.families {
        if family.name == "jig-store-tasks" {
            text = Some(family.current);
        }
    }
    text.expect("tasks schema")
}

#[test]
fn task_runs_written_without_open_attempt_read_with_none() {
    let text = tasks_schema();
    let old_text = text
        .replace("    open_attempt: option OpenAttempt = none\n", "")
        .replace("    open_attempt: OpenAttempt\n", "");
    assert_ne!(old_text, text);
    let old = skein_codec::schema::parse(old_text.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(text.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"TaskRun", None).unwrap(),
        &[],
        &new,
        new.root(b"TaskRun", None).unwrap(),
        &[],
    )
    .unwrap();
    let limits = tasks_limits();
    let record = tasks::record::task_record(&fixtures::task_record(), &limits, None).unwrap().record.run;
    assert!(record.open_attempt.is_none());
    let bytes = record.encode(&limits).unwrap();
    let old_bytes = bytes.get(..bytes.len() - 1).unwrap();
    let mut out = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(old_bytes, &mut out, &mut work).unwrap();
    let read = wire::TaskRun::decode(&limits, &mut Reader::new(out.as_slice())).unwrap();
    assert_eq!(read, record);
    assert!(read.open_attempt.is_none());
}

#[test]
fn attempts_from_the_previous_layout_have_no_sources() {
    let current = tasks_schema();
    let previous = current.replace(" sources: option RunSources = none", "").replace(" sources: RunSources", "");
    let previous = skein_codec::schema::parse(previous.as_bytes()).unwrap();
    let current = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &previous,
        previous.root(b"AttemptRow", None).unwrap(),
        &[],
        &current,
        current.root(b"AttemptRow", None).unwrap(),
        &[],
    )
    .unwrap();
    let limits = tasks_limits();
    let row = wire::AttemptRow {
        task: 11,
        attempt: 3,
        claimed: Some(17),
        started: None,
        ended: None,
        end: None,
        phases: None,
        sources: None,
    };
    let current_bytes = row.encode(&limits).unwrap();
    let previous_bytes = current_bytes.get(..current_bytes.len().checked_sub(1).unwrap()).unwrap();
    let mut out = Buffer::with_capacity(u32::try_from(current_bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(previous_bytes, &mut out, &mut work).unwrap();
    assert_eq!(wire::AttemptRow::decode(&limits, &mut Reader::new(out.as_slice())).unwrap(), row);
}

#[test]
fn deployments_written_without_wait_floors_read_with_none() {
    let old = skein_codec::schema::parse(super::dev_store::CORE_SCHEMA.as_bytes()).unwrap();
    let current = crate::STORE_FAMILIES.get(3).expect("core family").current;
    let new = skein_codec::schema::parse(current.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"Row", Some(b"deployment")).unwrap(),
        &[],
        &new,
        new.root(b"Row", Some(b"deployment")).unwrap(),
        &[],
    )
    .unwrap();
    let limits = fixtures::codec_limits();
    let mut deployment = Counters::bootstrap([1; 16], jig_domain_core_vocabulary::settings::Budgets::On).deployment();
    deployment.commits = 9;
    deployment.restart_wait_ms = Some(100);
    let record = CoreRecord::Deployment(deployment);
    let bytes = core_codec::encode(&record, &limits).unwrap();
    // This layout ends after the restart word, without either one-byte tag:
    // the absent wait floors and the budgets switch.
    let old_bytes = bytes.get(..bytes.len() - 2).unwrap();
    let mut out = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(old_bytes, &mut out, &mut work).unwrap();
    assert_eq!(core_codec::decode(out.as_slice(), &limits), Ok(record));
}

#[test]
fn deployment_keeps_distinct_wait_floors() {
    let limits = fixtures::codec_limits();
    let mut deployment = Counters::bootstrap([1; 16], jig_domain_core_vocabulary::settings::Budgets::On).deployment();
    assert!(deployment.set_wait_floor(WaitKind::Party, Wall::EPOCH));
    assert!(deployment.set_wait_floor(WaitKind::Question, Wall::from_nanos(17)));
    assert!(deployment.set_wait_floor(WaitKind::SignOff, Wall::from_nanos(u64::MAX)));
    let record = CoreRecord::Deployment(deployment);
    let bytes = core_codec::encode(&record, &limits).unwrap();
    assert_eq!(core_codec::decode(&bytes, &limits), Ok(record));
}

#[test]
fn change_contracts_written_without_choices_read_with_an_empty_list() {
    let text = tasks_schema();
    let old_text = text
        .replace(" words: u32 choices: list 64 Verdict = []", " words: u32")
        .replace(" words: u32 choices: list 64 Verdict", " words: u32");
    assert!(old_text != text, "old layout omits choices");
    let old = skein_codec::schema::parse(old_text.as_bytes()).unwrap();
    let new = skein_codec::schema::parse(text.as_bytes()).unwrap();
    let plan = skein_codec::layout::Plan::derive(
        &old,
        old.root(b"Contract", None).unwrap(),
        &[],
        &new,
        new.root(b"Contract", None).unwrap(),
        &[],
    )
    .unwrap();
    let limits = tasks_limits();
    let contract = d::Contract::Change { connector: 1, kind: 2, words: 32, choices: Box::new([]) };
    let value = tasks::value::contract(&contract, &limits).unwrap();
    let bytes = value.encode(&limits).unwrap();
    // The old layout ends after words; the new one appends the empty list's count.
    let old_bytes = bytes.get(..bytes.len() - 4).unwrap();
    let mut out = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(old_bytes, &mut out, &mut work).unwrap();
    let read = wire::Contract::decode(&limits, &mut Reader::new(out.as_slice())).unwrap();
    assert_eq!(tasks::value::read_contract(read, &limits), Ok(contract));
}

fn tasks_limits() -> wire::Limits {
    tasks::limits(&fixtures::TASKS_LIMITS).expect("within the schema's ceilings")
}

fn saved_tasks(row: &jig_domain_tasks::Stored) -> Result<jig_domain_tasks::Stored, wire::Problem> {
    let limits = tasks_limits();
    let bytes = tasks::encode(row, &limits, &fixtures::configured_model_names(&[b"first", b"second", b"third"]))
        .expect("within its limits");
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    if let jig_domain_tasks::Stored::Live(row) = row {
        let cold = crate::codec::encode(&fixtures::cold_task(row), &fixtures::codec_limits(), &names).unwrap();
        return tasks::decode_live(&bytes, &cold, &limits, &names);
    }
    tasks::decode(&bytes, &limits, &names)
}

#[test]
fn a_task_held_at_a_wait_bound_round_trips() {
    let mut record = fixtures::task_record();
    record.phase = d::Phase::Held {
        was: d::Was::Active(d::Active::Idle),
        why: d::Hold::Waited,
        source: Some(Box::new(d::HoldSource::Wait { words: b"Waited 24 h for news".as_slice().into() })),
    };
    let row = d::Stored::Live(Box::new(record));
    assert_eq!(saved_tasks(&row), Ok(row));
}
