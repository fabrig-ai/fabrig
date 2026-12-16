//! The production job spec declaration and its first store open (temper/docs/design/protocol/floor.md, 3).
use super::fixtures;
use crate::store::OWNER_SETS;
use jig_domain_core::{Key, Record, tasks};
use jig_protocol_store::{self as protocol, Event, Get, Request, Row, Write, keys, registry_v1};
use jig_protocol_store_kit::{DEPLOYMENT, LIVE, cold_task, header_record, live_task};
use jig_test_store_files::Directory;
use skein_codec::Record as _;
use skein_lib::{Duration, Env, Queue, Reader, Time, Wall};
use temper_protocol_worker_wire::{v1, wire};

const FAMILY: &str = "temper-worker-wire";
const ROOT: &str = "JobSpec";
const NUMBER: u16 = 0;

#[test]
fn production_sets_declare_only_the_temper_job_spec() {
    let mut declared = None;
    for set in OWNER_SETS.sets {
        for family in set.families {
            if let Some(spec) = family.job_spec {
                assert!(declared.replace((family, spec)).is_none(), "only one family declares a job spec");
            }
        }
    }
    let (family, spec) = declared.expect("production declares a job spec");
    assert_eq!((family.name, family.current), (FAMILY, wire::TEXT));
    assert!(family.keys.is_empty() && family.frames.is_none() && family.types.is_empty());
    assert_eq!((spec.root, spec.number), (ROOT, NUMBER));
}

#[test]
fn a_fresh_store_registers_and_round_trips_the_job_spec() {
    const FIRST_COMMIT: u64 = 1;
    const JOB_KIND: u32 = 1;
    const DEADLINE: Duration = Duration::from_secs(30);
    let (root, _, profile) = fixtures::store_limits();
    let (checked, application) = crate::store::limits_with_application(&root, &root.forge, &profile).unwrap();
    let limits = *checked.limits();
    let mut disk = Directory::new(&limits);
    let mut store = protocol::Store::on_directory(&checked, application, &[], disk.seeded());
    store.owner_sets(OWNER_SETS);
    store.prepared_schemas(fixtures::prepared_schemas());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut events = Queue::uncapped();
    let owner = fixtures::OWNER;
    disk.request(
        &mut store,
        &env,
        Request::Open { owner, root: disk.root(), installation: DEPLOYMENT, purpose: protocol::Purpose::Serve },
        &mut events,
    );
    let Some(Event::Opened { last: 0, pending: false, .. }) = events.pop() else {
        panic!("production sets admit an empty store");
    };
    events.clear();

    let bytes = v1::JobSpec {
        command: Box::from(b"prepare".as_slice()),
        request: Box::from(b"{}".as_slice()),
        refusal: false,
        result: temper_protocol_worker_wire::DEFAULT_JOB_RESULT_BYTES,
        outdated: false,
    }
    .encode(&v1::CEILINGS)
    .unwrap();
    let spec = tasks::JobSpec { bytes, deadline: DEADLINE, worker: None };
    let Record::Tasks(tasks::Stored::Live(mut task)) = live_task(LIVE) else { panic!("live task fixture") };
    task.part = tasks::ExecutorPart::new(tasks::Executor::Job { kind: JOB_KIND });
    task.spec.job = Some(Box::new(spec.clone()));
    let cold = cold_task(&task);
    disk.request(
        &mut store,
        &env,
        Request::Commit {
            number: FIRST_COMMIT,
            writes: Box::new([
                Write::Save(header_record(FIRST_COMMIT)),
                Write::Save(Record::Tasks(tasks::Stored::Live(task))),
                Write::Save(cold),
            ]),
        },
        &mut events,
    );
    let Some(Event::Committed { number: FIRST_COMMIT, .. }) = events.pop() else { panic!("first commit is durable") };
    events.clear();

    // The first commit persists the registry built on the empty open. Start
    // just before this value type's first possible layout id.
    let layout_key = |id| {
        keys::encode_own(&keys::Own::Layout { family: FAMILY.into(), number: NUMBER, id }, limits.store.key).unwrap()
    };
    let after = layout_key(wire::VERSION.checked_sub(1).unwrap());
    let page = store.retained_page(Some(&after), 1, u64::from(limits.store.page.bytes)).unwrap();
    let [row] = page.rows.as_ref() else { panic!("first registered job spec layout") };
    assert_eq!(row.key, layout_key(wire::VERSION), "initial job spec layout id is the wire version");
    let layout = registry_v1::Layout::decode(&registry_v1::CEILINGS, &mut Reader::new(&row.value)).unwrap();
    let schema = skein_codec::schema::parse(wire::TEXT.as_bytes()).unwrap();
    let fingerprint = schema.layout(schema.root(ROOT.as_bytes(), None).unwrap(), &[]).unwrap().digest();
    assert_eq!((layout.root.as_ref(), layout.layout), (ROOT.as_bytes(), fingerprint));

    disk.request(
        &mut store,
        &env,
        Request::Get { owner, key: Get::Jig(Key::Tasks(tasks::Key::Live(LIVE))) },
        &mut events,
    );
    let Some(Event::Got { row: Some(Row::Jig(Record::Tasks(tasks::Stored::Live(task)))), .. }) = events.pop() else {
        panic!("live job task reads back");
    };
    assert_eq!(task.spec.job.as_deref(), Some(&spec));
}
