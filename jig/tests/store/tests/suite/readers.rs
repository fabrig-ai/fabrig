//! Read-only restore and inventory on the simulated disk (protocol/store/loads.md and protocol/store/testing.md, 1).
use jig_domain_core as core;
use jig_protocol_store::core_v6::Record as _;
use jig_protocol_store::{
    self as store, Restore, Row, SecretOwner, SecretValue, Secrets, Write, codec, keys, restore::Item, sizes,
};
use jig_store_world::{World, root};
use skein_lib::length::len_u64;
use std::collections::BTreeMap;

const SEED: u64 = 19;
const PAGE_ROWS: u32 = 2;
const PAGE_BYTES: u64 = 65_536;

fn committed() -> World {
    let mut world = World::new(SEED);
    world.commit(root::first()).expect("first commit");
    world
}

fn inventory(world: &mut World, rows: u32, bytes: u64) -> BTreeMap<Box<[u8]>, Box<[u8]>> {
    let mut found = BTreeMap::new();
    let mut after = None;
    loop {
        let page = world.retained_page(after.as_deref(), rows, bytes).expect("retained page");
        let replay = world.retained_page(after.as_deref(), rows, bytes).expect("same exclusive place");
        assert_eq!(page.rows, replay.rows);
        assert_eq!(page.next, replay.next);
        for row in page.rows {
            assert!(after.as_deref().is_none_or(|after| row.key.as_ref() > after));
            assert!(found.insert(row.key, row.value).is_none(), "no duplicate keys");
        }
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    found
}

fn empty_wires() -> Box<[u8]> {
    use jig_protocol_store::component_v3 as wire;
    let wires = wire::Wires { wires: skein_lib::List::with_capacity(0) };
    wires.encode(&jig_protocol_store::component_v3::CEILINGS).expect("measured wires")
}

fn raw(record: &core::Record) -> (Box<[u8]>, Box<[u8]>) {
    let limits = root::limits();
    (
        keys::encode(&record.key(), limits.store.key).expect("source key"),
        codec::encode(record, &codec::limits(&limits.core).expect("source limits"), &[]).expect("source value"),
    )
}

#[test]
fn inventory_reads_component_installation_domain_and_application_without_secrets() {
    let mut world = committed();
    let application = Box::from(b"retained".as_slice());
    let value: Box<[u8]> = Box::from(b"source bytes".as_slice());
    let source = root::live_task(root::LIVE);
    world
        .commit(Box::new([Write::Save(root::header(2)), Write::Put { key: application, value: value.clone() }]))
        .expect("application commit");
    world.secret(Secrets::Keep {
        owner: SecretOwner::Application,
        number: 42,
        value: SecretValue::Application(skein_lib::Secret::new(Box::from(b"secret-map-only".as_slice()))),
    });
    let core::Record::Tasks(jig_domain_tasks::Stored::Live(task)) = &source else { panic!("live fixture") };
    let cold = root::cold_task(task);
    let before = world.contents();
    let found = inventory(&mut world, 1, PAGE_BYTES);
    let expected = BTreeMap::from([
        (
            keys::encode_own(&keys::Own::Format, root::limits().store.key).expect("format key"),
            jig_protocol_store::format::current(root::APPLICATION.version, root::DEPLOYMENT).encode().expect("format"),
        ),
        (keys::encode_own(&keys::Own::Floor, root::limits().store.key).expect("floor key"), {
            let floor = store::component_v3::Floor { number: store::FLOOR, build: Box::new([]) };
            floor.encode(&jig_protocol_store::component_v3::CEILINGS).unwrap()
        }),
        (
            keys::installation(root::limits().store.key).expect("installation key"),
            codec::accounts::Installation { id: world.installation }.encode(),
        ),
        raw(&root::header(2)),
        raw(&source),
        raw(&cold),
        raw(&root::run_proof(root::LIVE)),
        (keys::encode_own(&keys::Own::Wires, root::limits().store.key).expect("wires key"), empty_wires()),
        (keys::application(b"retained", root::limits().store.key).expect("application key"), value),
    ]);
    assert_eq!(found, expected);
    assert_eq!(world.retained(), expected, "complete collector includes every family");
    assert_eq!(world.contents(), before, "reader issues no durable effects");
    assert!(!found.values().any(|value| value.as_ref() == b"secret-map-only"));
}

#[test]
fn retained_readback_exposes_extra_missing_and_changed_commits() {
    let mut world = committed();
    let source = b"source".as_slice();
    let expected =
        BTreeMap::from([(keys::application(b"one", root::limits().store.key).expect("key"), Box::from(source))]);
    // Inspect only the independently committed application keyspace.
    for (index, mut writes) in [
        vec![Write::Put { key: Box::from(b"one".as_slice()), value: Box::from(source) }],
        vec![Write::Put { key: Box::from(b"extra".as_slice()), value: Box::from(source) }],
        vec![
            Write::Remove { key: Box::from(b"extra".as_slice()) },
            Write::Remove { key: Box::from(b"one".as_slice()) },
        ],
        vec![Write::Put { key: Box::from(b"one".as_slice()), value: Box::from(b"changed".as_slice()) }],
    ]
    .into_iter()
    .enumerate()
    {
        let number = u64::try_from(index).expect("four commits") + 2;
        writes.insert(0, Write::Save(root::header(number)));
        world.commit(writes.into_boxed_slice()).expect("variant commit");
        let found: BTreeMap<_, _> =
            world.retained().into_iter().filter(|(key, _)| key.first() == Some(&keys::APPLICATION)).collect();
        assert_eq!(found == expected, index == 0, "committed variant {index}");
    }
}

#[test]
fn restore_restore_serves_maximum_writer_rows_above_party_read_limits() {
    let mut limits = root::limits();
    limits.core.load_bytes = 1;
    let mut world = World::unopened_observed(SEED, limits, None);
    world.open().expect("open");
    world.commit(root::first()).expect("first commit");
    let first = vec![b'a'; skein_lib::length::usize_of(root::APPLICATION.key)].into_boxed_slice();
    let second = vec![b'b'; first.len()].into_boxed_slice();
    let value = vec![7; skein_lib::length::usize_of(root::APPLICATION.value)].into_boxed_slice();
    world
        .commit(Box::new([
            Write::Save(root::header(2)),
            Write::Put { key: first.clone(), value: value.clone() },
            Write::Put { key: second.clone(), value: value.clone() },
        ]))
        .expect("maximum writer rows");
    world.crash(SEED);
    world.open().expect("cold open");
    let bytes = sizes::restore_bytes(&limits).expect("writer page bytes");
    let mut after = None;
    for (index, key) in [first, second].into_iter().enumerate() {
        let page = world
            .restore_page(Restore::Application(Box::new([skein_kv::Range::prefix(b"")])), after.as_ref(), 1, bytes)
            .expect("writer row restores");
        assert!(matches!(page.items.as_ref(), [Item::Row(Row::Application { key: found, value: found_value })]
            if *found == key && *found_value == value));
        assert_eq!(page.next.is_some(), index == 0);
        after = page.next;
    }
}

#[test]
fn fixed_pages_hold_bounded_memory_as_inventory_grows() {
    let mut peaks = Vec::new();
    // Both inventories fit the existing world's 65,536-byte main map.
    for count in [10_u64, 100] {
        let mut world = committed();
        let mut writes = vec![Write::Save(root::header(2))];
        for number in 0..count {
            writes.push(Write::Put { key: number.to_be_bytes().into(), value: Box::new([42]) });
        }
        world.commit(writes.into_boxed_slice()).expect("inventory growth commits");
        let meter = skein_heap::Meter::new();
        meter.start();
        let page = world.retained_page(None, PAGE_ROWS, PAGE_BYTES).expect("bounded inventory page");
        let measured = meter.end();
        eprintln!("retained page over {count} application rows: peak {} held {}", measured.peak(), measured.held());
        assert_eq!(page.rows.len(), skein_lib::length::usize_of(PAGE_ROWS));
        peaks.push(measured.peak());
        let meter = skein_heap::Meter::new();
        meter.start();
        let restored = world
            .restore_page(Restore::Application(Box::new([skein_kv::Range::prefix(b"")])), None, PAGE_ROWS, PAGE_BYTES)
            .expect("bounded restore page");
        let measured = meter.end();
        eprintln!("restore page over {count} application rows: peak {} held {}", measured.peak(), measured.held());
        assert_eq!(restored.items.len(), skein_lib::length::usize_of(PAGE_ROWS));
        peaks.push(measured.peak());
    }
    for pair in peaks.as_chunks::<2>().0 {
        assert_eq!(&peaks[..2], pair, "page memory does not grow with the inventory");
    }
}

#[test]
fn census_pairs_with_writer_sized_payloads_fit_exact_decoded_bytes() {
    use jig_domain_tasks as tasks;
    let mut limits = root::limits();
    limits.core.load_bytes = 1;
    let core::Record::Tasks(tasks::Stored::Live(mut task)) = root::live_task(root::LIVE) else {
        panic!("task fixture")
    };
    task.spec.words = vec![b'w'; skein_lib::length::usize_of(limits.core.tasks.spec_bytes)].into_boxed_slice();
    task.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: vec![b'r'; skein_lib::length::usize_of(limits.core.tasks.result_bytes)].into_boxed_slice(),
    }));
    task.ended_at = Some(skein_lib::Wall::EPOCH);
    let ended = core::Record::Tasks(tasks::Stored::Ended(task));
    let position =
        core::Record::People(jig_domain_people::Stored::EndedRead { task: root::LIVE, party: 1, through: 1 });
    let bytes = len_u64(raw(&ended).1.len() + raw(&position).1.len());
    let mut world = World::unopened_observed(SEED, limits, None);
    world.open().expect("open");
    world
        .commit(Box::new([Write::Save(root::header(1)), Write::Save(ended.clone()), Write::Save(position.clone())]))
        .expect("writer pair commits");
    let page = world
        .restore_page(
            Restore::Jig(Box::new([core::RestoreRange::Census(core::Census {
                results: Box::new([]),
                questions: Box::new([]),
            })])),
            None,
            PAGE_ROWS,
            bytes,
        )
        .expect("exact pair bytes");
    let records: Vec<_> = page
        .items
        .into_iter()
        .map(|item| match item {
            Item::Row(Row::Jig(record)) => record,
            Item::Row(Row::Application { .. }) | Item::MissingLink { .. } => panic!("joined domain row"),
        })
        .collect();
    assert_eq!(records, [position, ended]);
    assert!(page.next.is_none());
}

#[test]
fn selected_open_stays_within_the_small_profile_open_ceiling() {
    let limits = jig_protocol_config_fixtures::small().store;
    let meter = skein_heap::Meter::new();
    meter.start();
    let mut world = World::unopened_observed(SEED, limits, None);
    let opened = world.open();
    let measured = meter.end();
    // The existing small-profile construction/open ceiling (orphan_memory.rs).
    let peak = meter.check(measured, 96_000, &"selected small store construction through open");
    assert_eq!(opened, Some(0));
    eprintln!("selected small store construction through open: {peak} bytes (ceiling 96000)");
}

fn complete_turns(world: &mut World, backwards: bool) -> Vec<core::TurnRecord> {
    use jig_protocol_store::{Event, Request, TranscriptRead};
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let events = world.request(Request::Transcript {
            owner: skein_lib::Token::new(901),
            read: TranscriptRead::Page { task: root::LIVE, backwards, after },
            rows: PAGE_ROWS,
            bytes: u64::from(root::limits().store.page.bytes),
        });
        let [Event::Turns { turns, next, .. }] = events.as_slice() else { panic!("complete frame read: {events:?}") };
        if backwards {
            found.extend(turns.iter().rev().cloned());
        } else {
            found.extend(turns.iter().cloned());
        }
        let Some(next) = next else { return found };
        assert!(!turns.is_empty());
        assert!(after.is_none_or(|after| if backwards { *next < after } else { *next > after }));
        after = Some(*next);
    }
}

#[test]
fn complete_collector_memory_includes_expected_raw_decoded_and_frame_outputs() {
    let mut held = Vec::new();
    for (count, turns) in [(10_u64, 3_u32), (100, 30)] {
        let mut world = committed();
        let mut writes = vec![Write::Save(root::header(2))];
        for number in 0..count {
            writes.push(Write::Put { key: number.to_be_bytes().into(), value: Box::new([42]) });
        }
        world.commit(writes.into_boxed_slice()).expect("inventory");
        for turn in 1..=turns {
            world.commit(root::turn_commit(u64::from(turn) + 2, root::LIVE, turn, b"measured turn")).expect("frame");
        }
        let before = world.contents();
        let changes = world.changes().len();
        // The world and its original writer model predate this meter. Count an
        // expected snapshot explicitly, beside every collected output.
        let meter = skein_heap::Meter::new();
        meter.start();
        let expected = world.model.prefixes[&world.model.acknowledged].clone();
        let expected_heap = meter.end();
        meter.start();
        let raw = world.retained();
        let raw_heap = meter.end();
        meter.start();
        let mut decoded = BTreeMap::new();
        let mut application = BTreeMap::new();
        for key in raw.keys() {
            if let Some(key) = keys::decode(key) {
                let row = world.get(key.clone());
                assert_eq!(row.key(), key);
                assert!(decoded.insert(key, row).is_none());
            } else if let Some(key) = keys::of_application(key) {
                let events = world.request(jig_protocol_store::Request::Get {
                    owner: skein_lib::Token::new(901),
                    key: jig_protocol_store::Get::Application(key.into()),
                });
                let [jig_protocol_store::Event::Got { row: Some(Row::Application { key, value }), .. }] =
                    events.as_slice()
                else {
                    panic!("present discovered application Get")
                };
                assert!(application.insert(key.clone(), value.clone()).is_none());
            }
        }
        let decoded_heap = meter.end();
        meter.start();
        let forwards = complete_turns(&mut world, false);
        let mut backwards = complete_turns(&mut world, true);
        backwards.reverse();
        let frame_heap = meter.end();
        assert_eq!(decoded, expected.rows);
        assert_eq!(application, expected.application);
        assert_eq!(forwards, expected.turns[&root::LIVE]);
        assert_eq!(forwards, backwards);
        eprintln!(
            "whole collectors applications={count} frames={turns}: expected peak/held={}/{}; +raw (page/cursor included)={}/{}; +decoded (Get temporaries included)={}/{}; +both frame vectors={}/{}; raw entries={} decoded entries={} application entries={}",
            expected_heap.peak(),
            expected_heap.held(),
            raw_heap.peak(),
            raw_heap.held(),
            decoded_heap.peak(),
            decoded_heap.held(),
            frame_heap.peak(),
            frame_heap.held(),
            raw.len(),
            decoded.len(),
            application.len(),
        );
        held.push(frame_heap.held());
        assert_eq!(world.changes().len(), changes, "collectors issue no writes or cleanup");
        assert_eq!(world.contents(), before, "all source bytes remain unchanged");
    }
    assert!(held[1] > held[0], "complete outputs grow with inventory; page bounds are separate");
}

#[test]
fn files_collectors_measure_complete_outputs_beside_the_expected_mirror() {
    for goal in [false, true] {
        let mut world = jig_core_kit::world::World::new(jig_core_kit::world::Setup {
            seed: SEED,
            configuration: Some(jig_test_profile::config(SEED)),
            limits: jig_test_profile::limits(),
            walking: Some(if goal { jig_core_kit::world::Scenario::Goal } else { jig_core_kit::world::Scenario::Chat }),
            ..jig_core_kit::world::Setup::default()
        });
        world.drain();
        let task = world.walking.as_ref().expect("walking peer").chat.expect("scripted task");
        let meter = skein_heap::Meter::new();
        meter.start();
        let expected = world.store.rows.clone();
        let expected_heap = meter.end();
        meter.start();
        let raw = world.store.retained().expect("complete readback");
        let raw_heap = meter.end();
        meter.start();
        let decoded = world.store.readback().expect("complete readback");
        let decoded_heap = meter.end();
        meter.start();
        let forwards = world.store.transcript(task, false).expect("complete readback");
        let mut backwards = world.store.transcript(task, true).expect("complete readback");
        backwards.reverse();
        let frames_heap = meter.end();
        assert_eq!(decoded, expected);
        assert_eq!(world.store.rows, expected, "complete readback never updates the mirror");
        assert_eq!(forwards, backwards);
        assert_eq!(world.store.retained().expect("complete readback"), raw, "no main-map writes or cleanup");
        eprintln!(
            "files collectors goal={goal} raw entries={} decoded entries={} task frames={}: expected peak/held={}/{}; +raw={}/{}; +readback (internal raw map, decoded map, metadata, Get temporaries and bidirectional vectors)={}/{}; +external frame vectors={}/{}",
            raw.len(),
            decoded.len(),
            forwards.len(),
            expected_heap.peak(),
            expected_heap.held(),
            raw_heap.peak(),
            raw_heap.held(),
            decoded_heap.peak(),
            decoded_heap.held(),
            frames_heap.peak(),
            frames_heap.held(),
        );
    }
}

#[test]
fn retained_inventory_keeps_the_openings_layout_and_text() {
    let mut world = committed();
    let text = b"opaque wire schema\0bytes".as_slice();
    let opening = store::WorkerOpening {
        worker: "worker".into(),
        wires: Box::new([store::OpenedWire { name: "wire".into(), layout: [9; 32], text: text.into() }]),
        output: 2048,
        terms: Box::new([]),
        jobs: Box::new([]),
        at: skein_lib::Wall::from_nanos(12),
    };
    world.commit(Box::new([Write::Save(root::header(2)), Write::Opening(opening)])).expect("worker opened");
    let key = keys::encode_own(&keys::Own::Opening("worker".into()), root::limits().store.key).expect("opening key");
    let rows = inventory(&mut world, PAGE_ROWS, PAGE_BYTES);
    let bytes = &rows[&key];
    assert_eq!(&bytes[..2], &3_u16.to_be_bytes());
    let row =
        store::openings_v3::WorkerOpening::decode(&store::openings_v3::CEILINGS, &mut skein_lib::Reader::new(bytes))
            .expect("retained row at the current version");
    assert_eq!(row.worker.as_ref(), b"worker");
    let [wire] = row.wires.as_slice() else { panic!("one kept wire") };
    assert_eq!(wire.name.as_ref(), b"wire");
    assert_eq!(wire.layout, [9; 32]);
    assert_eq!(wire.text.as_ref(), text);
}
