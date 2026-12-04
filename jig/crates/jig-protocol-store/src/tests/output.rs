//! Output records and their layout ids (protocol/store/output.md, 8).
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "ordinary Rust builds fixture bytes and rows")]
use super::{
    dev_store::first_frame_commit,
    fixtures::{self, disk::Disk},
};
use crate::{Event, Frames, KeptFamily, KeptMap, Owner, OwnerSet, OwnerSets, Purpose, Request, Store, keys, output};
use alloc::vec::Vec;
use jig_domain_core_vocabulary::{
    OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRecord, OutputRun,
};
use jig_test_layouts::layouts;
use skein_codec::Record as _;
use skein_lib::{List, Reader, Token, Wall};

const STARTED: u64 = 1_764_806_400_000;

fn record(at: u64, part: OutputPart) -> OutputRecord {
    OutputRecord { attempt: 1, process: 2, at, part }
}

pub(super) fn begin(at: u64, label: &[u8]) -> OutputRecord {
    record(
        at,
        OutputPart::Begin(OutputBegin { label: label.into(), started: Wall::from_nanos(1_764_806_400_000_000_000) }),
    )
}

fn chunk(at: u64, bytes: &[u8], runs: &[OutputRun]) -> OutputRecord {
    record(at, OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs: runs.into() }))
}

#[test]
fn output_record_bytes_are_frozen_in_both_directions() {
    let mut disk = Disk::new(&[]);
    let mut store = first_frame_commit(&mut disk);
    #[expect(clippy::disallowed_macros, reason = "the fixture pins the store's exact record bytes")]
    let mut golden = Reader::new(include_bytes!("golden/output-records.bin"));
    let read = |store: &mut Store, golden: &mut Reader<'_>, value: OutputRecord| {
        let len = golden.u32().expect("big-endian record length");
        let bytes = golden.bytes(len).expect("whole golden record");
        assert_eq!(output::stored(store, &value).unwrap().as_ref(), bytes);
        assert_eq!(output::read(store, &mut bytes.to_vec()), Some(value));
    };
    for value in [
        begin(0, b"hook `.temper/hooks/close`"),
        chunk(
            0,
            b"hello\nwarn\n",
            &[OutputRun { pipe: OutputPipe::Stdout, length: 6 }, OutputRun { pipe: OutputPipe::Stderr, length: 5 }],
        ),
        record(11, OutputPart::Gap(OutputGap { bytes: 1000 })),
        chunk(1011, b"done\n", &[OutputRun { pipe: OutputPipe::Stdout, length: 5 }]),
    ] {
        read(&mut store, &mut golden, value);
    }
    for ending in [
        OutputEnding::Exited { code: 0 },
        OutputEnding::Signalled { signal: 9 },
        OutputEnding::Deadline,
        OutputEnding::Cancelled,
    ] {
        let value = record(
            1016,
            OutputPart::End(OutputEnd {
                ending,
                ended: Wall::from_nanos(1_764_806_401_000_000_000),
                read: 1016,
                dropped: 1000,
            }),
        );
        read(&mut store, &mut golden, value);
    }
    assert!(golden.is_empty());
}

const FAMILY: KeptFamily = KeptFamily {
    name: "fixture-output",
    map: KeptMap::Store,
    keys: &[],
    current: layouts::OUTPUT_CURRENT,
    types: &[],
    retired: &[],
    frames: None,
    output: Some(Frames { root: "OutputRecord", number: 10 }),
    job_spec: None,
};
const SETS: OwnerSets = OwnerSets {
    sets: &[OwnerSet {
        owner: Owner::Jig,
        name: jig_test_layouts::FIXTURE_JIG_OWNER,
        families: &[FAMILY],
        level: None,
        jobs: &[],
    }],
};

fn layout(id: u16, text: &str) -> [skein_kv::Op; 2] {
    let output = FAMILY.output.unwrap();
    let [schema, row] = fixtures::frame_layout(FAMILY.name, output.root, output.number, text);
    let skein_kv::Op::Put { value, .. } = row else { panic!("layout row") };
    let key = keys::encode_own(
        &keys::Own::Layout { family: FAMILY.name.into(), number: output.number, id },
        fixtures::KEY_LIMIT,
    )
    .unwrap();
    [schema, skein_kv::Op::Put { key, value }]
}

fn opened() -> Store {
    open_with_layouts(fixtures::stores())
}

pub(super) fn open_with_layouts(mut maps: crate::Stores) -> Store {
    let mut ops = Vec::from([
        fixtures::format_put(fixtures::DEPLOYMENT),
        fixtures::header_put(fixtures::DEPLOYMENT, 1),
        fixtures::installation_put(fixtures::INSTALLATION),
    ]);
    let mut order = crate::registry_v1::Order { layouts: List::with_capacity(3) };
    for (id, text) in [(6, layouts::OUTPUT_KEPT), (7, layouts::OUTPUT_CURRENT), (8, layouts::OUTPUT_LATER)] {
        let rows = layout(id, text);
        let [_, skein_kv::Op::Put { value, .. }] = &rows else { panic!("layout row") };
        let row = crate::registry_v1::Layout::decode(&crate::registry_v1::CEILINGS, &mut Reader::new(value)).unwrap();
        order.layouts.push(row.layout).unwrap();
        ops.extend(rows);
    }
    ops.push(skein_kv::Op::Put {
        key: keys::order(FAMILY.name, FAMILY.output.unwrap().number, fixtures::KEY_LIMIT).unwrap(),
        value: order.encode(&crate::registry_v1::CEILINGS).unwrap(),
    });
    fixtures::plant(&mut maps, &ops);
    let mut store = fixtures::over(maps);
    store.owner_sets(SETS);
    let events = fixtures::run(
        &mut store,
        Request::Open {
            purpose: Purpose::Serve,
            owner: Token::new(1),
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    let Some(Event::Opened { pending: false, .. }) = events.first() else { panic!("output fixture open: {events:?}") };
    store
}

pub(super) fn begin_body(id: u16, at: &[u8], label: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_be_bytes().to_vec();
    bytes.extend(1_u64.to_be_bytes());
    bytes.extend(2_u32.to_be_bytes());
    bytes.extend_from_slice(at);
    bytes.push(0); // Begin
    bytes.extend(u32::try_from(label.len()).unwrap().to_be_bytes());
    bytes.extend_from_slice(label);
    bytes.extend(STARTED.to_be_bytes());
    bytes
}

#[test]
fn output_records_use_their_own_layouts_on_read_and_write() {
    let mut store = opened();
    let label = b"pre-merge";
    let older = &mut begin_body(6, &42_u32.to_be_bytes(), label);
    let current = &mut begin_body(7, &42_u64.to_be_bytes(), label);
    let value = begin(42, label);
    assert_eq!(output::read(&mut store, older), Some(value.clone()), "older layout widens the offset");
    assert_eq!(
        output::stored(&store, &value).unwrap().as_ref(),
        current.as_slice(),
        "binary layout id, not family version"
    );
    assert_eq!(output::read(&mut store, current), Some(value));
    assert_eq!(*current, begin_body(6, &42_u64.to_be_bytes(), label), "the binary id changes only the head");
    assert_eq!(output::read(&mut store, &mut begin_body(9, &42_u64.to_be_bytes(), label)), None, "no layout row");

    let fits = [b'x'; 256];
    let past = [b'x'; 257];
    let version = store.registry.frame_version(crate::registry::Frame::Output, 8);
    assert_eq!(version, Ok(None), "later layout needs a conversion, not just a rehead");
    assert_eq!(output::read(&mut store, &mut begin_body(8, &42_u64.to_be_bytes(), &fits)), Some(begin(42, &fits)));
    let mut past = begin_body(8, &42_u64.to_be_bytes(), &past);
    assert!(store.registry.convert_frame(crate::registry::Frame::Output, 8, &past, &mut store.frame_work).is_none());
    assert_eq!(output::read(&mut store, &mut past), None, "the later label exceeds the binary's bound");
}
