//! Live rows' writes, joins and missing parts (protocol/store/parts.md, 2 and 5).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "ordinary Rust live-parts assertions"
)]
use super::fixtures;
use crate::tasks_v13::Record as _;
use crate::{Event, Get, Request, Restore, Row, Write, codec, commits, keys, restore, tasks_v13 as wire};
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::{Key, Record, RestoreRange, reads};
use jig_domain_tasks::{self as tasks, Stored};
use skein_codec::{
    layout::{Misconverted, Mode, Plan, Refused, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader, Token};

fn live() -> tasks::TaskRecord {
    let mut row = fixtures::task_record();
    row.number = 7;
    row.proposal = None;
    row.authority.models = tasks::Models::All;
    row
}
fn raw(key: tasks::Key) -> Box<[u8]> {
    keys::encode(&Key::Tasks(key), fixtures::KEY_LIMIT).unwrap()
}
fn hot(row: &tasks::TaskRecord) -> Write {
    Write::Save(Record::Tasks(Stored::Live(Box::new(row.clone()))))
}
fn cold(row: &tasks::TaskRecord) -> Write {
    Write::Save(fixtures::cold_task(row))
}
fn get(store: &mut crate::Store) -> Record {
    let events =
        fixtures::run(store, Request::Get { owner: Token::new(9), key: Get::Jig(Key::Tasks(tasks::Key::Live(7))) });
    let [Event::Got { row: Some(Row::Jig(record)), .. }] = events.as_ref() else { panic!("get: {events:?}") };
    record.clone()
}
fn operations(store: &mut crate::Store, number: u64, writes: Box<[Write]>) -> Box<[skein_kv::Op]> {
    commits::operations(store, number, writes, false).unwrap().ops
}
fn put_value(ops: &[skein_kv::Op], wanted: tasks::Key) -> wire::Value {
    let key = raw(wanted);
    let value = ops
        .iter()
        .find_map(|op| match op {
            skein_kv::Op::Put { key: found, value } if *found == key => Some(value),
            _ => None,
        })
        .expect("part put");
    wire::Row::decode(&wire::CEILINGS, &mut Reader::new(value)).unwrap().value
}

#[test]
fn making_claiming_and_ending_put_only_their_parts_and_reads_join_whole() {
    let mut store = fixtures::opened();
    let mut row = live();
    row.charters = u64::from(u32::MAX) + 1;
    let made = operations(&mut store, 1, Box::new([hot(&row), cold(&row)]));
    assert_eq!(made.len(), 2);
    assert!(match put_value(&made, tasks::Key::Live(7)) {
        wire::Value::LiveHot(_) => true,
        _ => false,
    });
    assert!(match put_value(&made, tasks::Key::LiveCold(7)) {
        wire::Value::LiveCold(_) => true,
        _ => false,
    });
    assert_eq!(raw(tasks::Key::LiveCold(7)).as_ref(), &[1, 1, 24, 0, 0, 0, 0, 0, 0, 0, 7]);
    fixtures::plant(&mut store.stores, &made);
    let before_cold = fixtures::get_kv(&mut store, &raw(tasks::Key::LiveCold(7)));
    row.attempt = 8;
    row.phase = tasks::Phase::Active(tasks::Active::Claimed { attempt: 8 });
    let claimed = operations(&mut store, 2, Box::new([hot(&row)]));
    assert_eq!(claimed.len(), 1);
    assert!(match put_value(&claimed, tasks::Key::Live(7)) {
        wire::Value::LiveHot(_) => true,
        _ => false,
    });
    fixtures::plant(&mut store.stores, &claimed);
    assert_eq!(fixtures::get_kv(&mut store, &raw(tasks::Key::LiveCold(7))), before_cold);
    let expected = Record::Tasks(Stored::Live(Box::new(row.clone())));
    assert_eq!(get(&mut store), expected);
    let loaded = restore::page(&mut store, Restore::Jig(Box::new([RestoreRange::Tasks])), None, 8, u64::MAX).unwrap();
    let [restore::Item::Row(Row::Jig(restored))] = loaded.items.as_ref() else { panic!("restart: {loaded:?}") };
    assert_eq!(restored, &expected);
    let events = fixtures::run(
        &mut store,
        Request::Read { owner: Token::new(9), range: fixtures::read(fixtures::ALICE, reads::Scope::Task { task: 7 }) },
    );
    let [Event::Read { result: engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }), .. }] =
        events.as_ref()
    else {
        panic!("point: {events:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].value, expected);
    let ended = Record::Tasks(Stored::Ended(Box::new(row)));
    let ended_ops = operations(
        &mut store,
        3,
        Box::new([
            Write::Erase(Key::Tasks(tasks::Key::Live(7))),
            Write::Erase(Key::Tasks(tasks::Key::LiveCold(7))),
            Write::Save(ended.clone()),
        ]),
    );
    assert_eq!(ended_ops.len(), 3);
    for key in [tasks::Key::Live(7), tasks::Key::LiveCold(7)] {
        assert!(ended_ops.iter().any(|op| match op {
            skein_kv::Op::Erase { key: found } => *found == raw(key),
            skein_kv::Op::Put { .. } | skein_kv::Op::Append { .. } | skein_kv::Op::Drop { .. } => false,
        }));
    }
    assert!(match put_value(&ended_ops, tasks::Key::Ended(7)) {
        wire::Value::EndedTalk(_) => true,
        _ => false,
    });
    fixtures::plant(&mut store.stores, &ended_ops);
    assert_eq!(fixtures::get_kv(&mut store, &raw(tasks::Key::Live(7))), None);
    assert_eq!(fixtures::get_kv(&mut store, &raw(tasks::Key::LiveCold(7))), None);
    let bytes = fixtures::get_kv(&mut store, &raw(tasks::Key::Ended(7))).unwrap();
    assert_eq!(codec::decode(&ended.key(), &bytes, &store.codec_limits, &[]), Some(ended));
}

#[test]
fn a_hot_task_without_its_cold_part_is_a_decode_failure() {
    let mut store = fixtures::opened();
    let ops = operations(&mut store, 1, Box::new([hot(&live())]));
    fixtures::plant(&mut store.stores, &ops);
    let error =
        restore::page(&mut store, Restore::Jig(Box::new([RestoreRange::Tasks])), None, 8, u64::MAX).unwrap_err();
    assert_eq!(error.cause, restore::Cause::Decode(restore::DecodeFailure::Value));
    assert_eq!(error.row.unwrap().key, raw(tasks::Key::Live(7)));
    let events = fixtures::run(
        &mut store,
        Request::Get { owner: Token::new(9), key: Get::Jig(Key::Tasks(tasks::Key::Live(7))) },
    );
    assert!(match events.as_ref() {
        [Event::Corrupt { .. }] => true,
        _ => false,
    });
}

#[test]
fn generated_live_records_split_and_join_with_each_parts_own_model_names() {
    let names = fixtures::configured_model_names(&[b"z", b"a", b"m"]);
    let now = fixtures::configured_model_names(&[b"m", b"z", b"a"]);
    let mut rng = skein_lib::Rng::new(0x5701_0016);
    for _ in 0_u32..64 {
        let mut row = fixtures::recurring_task_record();
        row.number = rng.next_u64();
        row.phase = tasks::Phase::Held { why: tasks::Hold::Stalled, was: tasks::Was::Waiting, source: None };
        row.phase_since = skein_lib::Wall::from_nanos(80);
        row.held_since = Some(skein_lib::Wall::from_nanos(40));
        row.spec.words = vec![b'w'; 4096].into();
        row.authority.models = tasks::Models::Named(1);
        for member in
            &mut row.procedure_mut().expect("procedure task fixture").recurring.as_mut().unwrap().template.batch
        {
            member.authority.models = tasks::Models::Named(2);
        }
        let stored = Stored::Live(Box::new(row.clone()));
        let Record::Tasks(cold) = fixtures::cold_task(&row) else { unreachable!() };
        let hot_bytes = codec::tasks::encode(&stored, &wire::CEILINGS, &names).unwrap();
        let cold_bytes = codec::tasks::encode(&cold, &wire::CEILINGS, &names).unwrap();
        assert_eq!(codec::tasks::decode_cold(row.number, &cold_bytes, &wire::CEILINGS, &names), Ok(cold.clone()));
        assert_eq!(cold.key(), tasks::Key::LiveCold(row.number));
        assert_eq!(codec::tasks::decode_live(&hot_bytes, &cold_bytes, &wire::CEILINGS, &names), Ok(stored.clone()));
        let mut expected = stored;
        let mut moved = [0; 64];
        moved[0] = 2;
        moved[1] = 4;
        moved[2] = 1;
        expected.remap_models(&moved);
        assert_eq!(codec::tasks::decode_live(&hot_bytes, &cold_bytes, &wire::CEILINGS, &now), Ok(expected));
        let hot = wire::Row::decode(&wire::CEILINGS, &mut Reader::new(&hot_bytes)).unwrap();
        let cold = wire::Row::decode(&wire::CEILINGS, &mut Reader::new(&cold_bytes)).unwrap();
        assert_eq!(cold.models.len(), 1);
        assert_eq!(hot.models.len(), 1, "nested recurring authorities stay hot");
        assert_eq!(hot.models.as_slice()[0].value.as_ref(), b"a");
        assert_eq!(cold.models.as_slice()[0].value.as_ref(), b"z");
        // EndedTalk keeps the whole payload.
        let whole = codec::tasks::encode(&Stored::Ended(Box::new(row)), &wire::CEILINGS, &names).unwrap();
        assert!(hot_bytes.len() < whole.len());
    }
}

fn assert_effort_layout(without_names: &Stored, bound: &Stored, declaration: &str, cold: &[u8]) {
    let previous = schema::parse(include_bytes!("fixtures/dev-tasks-v13.schema")).unwrap();
    let current = schema::parse(jig_protocol_store_tasks::SCHEMA.as_bytes()).unwrap();
    let variant = match without_names {
        Stored::History(_) => Some(b"history".as_slice()),
        // Both task definitions live under the whole registered Row root.
        _ => None,
    };
    let before = previous.root(b"Row", variant).unwrap();
    let now = current.root(b"Row", variant).unwrap();
    let keep = Plan::between(Mode::Keep, &current, now, &[], &previous, before, &[]).unwrap();
    let upgrade = Plan::derive(&previous, before, &[], &current, now, &[]).unwrap();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let encode = |row| codec::tasks::encode(row, &limits, &names).unwrap();
    let mut buffer = Buffer::with_capacity(65_536);
    let mut work = Workspace::new();
    assert!(work.fit(&keep));
    keep.convert(&encode(without_names), &mut buffer, &mut work).expect("an absent vocabulary fits the older layout");
    let old = buffer.as_slice().to_vec();
    buffer.clear();
    assert!(work.fit(&upgrade));
    upgrade.convert(&old, &mut buffer, &mut work).expect("older bytes get the absent default");
    let restored = if let Stored::Live(_) = without_names {
        codec::tasks::decode_live(buffer.as_slice(), cold, &limits, &names)
    } else {
        codec::tasks::decode(buffer.as_slice(), &limits, &names)
    };
    assert_eq!(restored.as_ref(), Ok(without_names));

    buffer.clear();
    assert!(work.fit(&keep));
    let Err(Misconverted::Refused(index)) = keep.convert(&encode(bound), &mut buffer, &mut work) else {
        panic!("Keep must not discard {declaration}.effort_names");
    };
    assert_eq!(keep.refusal(index), Some((Refused::Field, declaration, "effort_names")));
}

#[test]
fn registered_effort_members_default_on_upgrade_and_refuse_loss_on_rollback() {
    let main = tasks::ModelEffort { model: 1, effort: Some(0), speed: None };
    let choice = tasks::LlmChoice { main: Some(main), subagents: Some(Box::new([])), later: None, account: None };
    let saved = [tasks::SavedEffort {
        model: main.model,
        position: main.effort,
        name: skein_lib::Name::from_checked(b"medium"),
        held_default: false,
    }];
    let mut row = live();
    row.agent_mut().unwrap().llm = Some(choice.clone());
    let Record::Tasks(cold) = fixtures::cold_task(&row) else { panic!("cold task fixture") };
    let cold = codec::tasks::encode(&cold, &wire::CEILINGS, &[]).unwrap();
    let mut bound = row.clone();
    bound.agent_mut().unwrap().effort_names = Some(Box::new(saved));
    assert_effort_layout(
        &Stored::Live(Box::new(row.clone())),
        &Stored::Live(Box::new(bound.clone())),
        "HotDefinition",
        &cold,
    );
    let phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::from(b"ended".as_slice()) });
    row.phase = phase.clone();
    bound.phase = phase;
    assert_effort_layout(&Stored::Ended(Box::new(row)), &Stored::Ended(Box::new(bound)), "TaskDefinition", &[]);

    let mut history = jig_protocol_store_kit::task_history();
    let amendment = history.amendment.as_mut().unwrap();
    amendment.before.llm = Some(choice.clone());
    amendment.after.llm = Some(choice);
    let without_names = Stored::History(history.clone());
    for after in [false, true] {
        let mut bound = history.clone();
        let amendment = bound.amendment.as_mut().unwrap();
        let snapshot = if after { &mut amendment.after } else { &mut amendment.before };
        snapshot.effort_names = Some(Box::new(saved));
        assert_effort_layout(&without_names, &Stored::History(bound), "Settings", &[]);
    }
}
