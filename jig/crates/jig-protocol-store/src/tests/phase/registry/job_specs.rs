//! Job spec ids and conversion across opens (protocol/store/job-specs.md, 8).
use super::*;
use crate::codec::job_specs::JobSpecs;
use crate::{JobSpecRoot, Restore, tasks_v13 as wire};
use jig_domain_core_vocabulary::{Key, Record, RestoreRange, engine::store as engine_store, reads};
use jig_domain_tasks as tasks;
use jig_test_layouts::layouts::{
    JOB_SPEC_CURRENT, JOB_SPEC_DROPPABLE, JOB_SPEC_ENUM, JOB_SPEC_FIRST, JOB_SPEC_LATER, JOB_SPEC_SECOND,
    JOB_SPEC_UNDERIVED,
};
use skein_lib::Duration;

const ROOT: JobSpecRoot = JobSpecRoot { root: "Spec", number: 0 };
const JOB_FAMILY: KeptFamily = KeptFamily {
    name: "jig-test-job-spec",
    current: JOB_SPEC_CURRENT,
    map: KeptMap::Store,
    keys: &[],
    frames: None,
    output: None,
    job_spec: Some(ROOT),
    types: &[],
    retired: &[],
};
const APPLICATION: OwnerSet =
    OwnerSet { owner: Owner::Application, name: "job-specs", families: &[], level: None, jobs: &[] };
const VERSION: u16 = 2; // The fixture family's version, also its first id.
const BINARY_AFTER_TWO: u16 = VERSION + 2;
const UNKNOWN: u16 = 99;
const OWNER: Token = Token::new(1);
const DEADLINE: Duration = Duration::from_secs(17);
// An unversioned record, command length in four bytes, then 'x' and the bools.
const FIRST: &[u8] = &[0, 0, 0, 1, b'x'];
const DROPPABLE: &[u8] = &[0, 0, 0, 1, b'x', 1, 1];
const ASKS: &[u8] = &[0, 0, 0, 1, b'x', 1];
const NO_ASKS: &[u8] = &[0, 0, 0, 1, b'x', 0];
const MALFORMED: &[u8] = &[0, 0, 0, 1]; // The declared command byte is absent.
const LIVE_FIRST: u64 = 10;
const LIVE_DROPPABLE: u64 = 11;
const LIVE_CURRENT: u64 = 12;
const ENDED_FIRST: u64 = 20;
const ENDED_DROPPABLE: u64 = 21;
const ENDED_CURRENT: u64 = 22;
const LIVE_ROWS: u32 = 8; // Three live jobs, plus room for their restore page.

fn binary(disk: &Disk, sets: &'static [OwnerSet]) -> Store {
    const WRITES: u32 = 5; // Header, hot and cold parts, ended row and summary.
    // The first commit also holds the spec's layout, text and order, the ended log operations,
    // and the ended-work index's layout, order and job-done row.
    const EXTRA_OPS: u32 = 8;
    let mut limits = fixtures::registered_store_limits();
    limits.commits.writes = WRITES;
    limits.store.ops += EXTRA_OPS;
    limits.store.page.rows = LIVE_ROWS;
    let mut store = disk.store_with_limits(&limits);
    store.owner_sets(OwnerSets { sets });
    store
}

fn build(disk: &Disk, text: Option<&'static str>) -> Store {
    let application = text.map_or(APPLICATION, |current| OwnerSet {
        families: Box::leak(Box::new([KeptFamily { current, ..JOB_FAMILY }])),
        ..APPLICATION
    });
    binary(disk, Box::leak(Box::new([crate::SKEIN_SET, crate::SMITH_SET, crate::JIG_STORE_SET, application])))
}

fn serving(disk: &mut Disk, text: Option<&'static str>) -> Store {
    let mut store = build(disk, text);
    let events = disk.open(&mut store);
    let [Event::Opened { pending, .. }, Event::Census { .. }] = events.as_ref() else {
        panic!("job-spec open: {events:?}")
    };
    if *pending {
        switch(disk, &mut store);
    }
    store
}

fn restart(disk: &mut Disk, text: &'static str) -> Store {
    *disk = Disk::new(&disk.items());
    serving(disk, Some(text))
}

fn commit(disk: &mut Disk, store: &mut Store, rows: Vec<Record>) {
    let number = store.stores.store.last() + 1;
    let writes = core::iter::once(fixtures::header(number)).chain(rows.into_iter().map(Write::Save)).collect();
    let events = disk.request(store, Request::Commit { number, writes });
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("job-spec commit: {events:?}") };
    assert_eq!(*found, number);
}

fn spec(bytes: &[u8]) -> tasks::JobSpec {
    tasks::JobSpec { bytes: bytes.into(), deadline: DEADLINE, worker: None }
}

fn live(number: u64, bytes: &[u8]) -> Box<tasks::TaskRecord> {
    let Record::Tasks(tasks::Stored::Live(mut task)) = fixtures::live_task(number) else { panic!("live fixture") };
    task.spec.job = Some(Box::new(spec(bytes)));
    task
}

fn save_jobs(disk: &mut Disk, store: &mut Store, live_number: u64, ended_number: u64, bytes: &[u8]) {
    let task = live(live_number, bytes);
    let cold = fixtures::cold_task(&task);
    let Record::Tasks(tasks::Stored::Ended(mut ended)) = fixtures::ended_task(ended_number) else {
        panic!("ended fixture")
    };
    ended.spec.job = Some(Box::new(spec(bytes)));
    let summary = tasks::TaskSummary::of(&ended);
    commit(
        disk,
        store,
        vec![
            Record::Tasks(tasks::Stored::Live(task)),
            cold,
            Record::Tasks(tasks::Stored::Ended(ended)),
            Record::Tasks(tasks::Stored::Summary(Box::new(summary))),
        ],
    );
}

fn get(disk: &mut Disk, store: &mut Store, task: tasks::Key) -> Record {
    get_record(disk, store, Key::Tasks(task))
}

fn get_record(disk: &mut Disk, store: &mut Store, key: Key) -> Record {
    let events = disk.request(store, Request::Get { owner: OWNER, key: Get::Jig(key) });
    let [Event::Got { row: Some(Row::Jig(record)), .. }] = events.as_ref() else { panic!("job-spec get: {events:?}") };
    record.clone()
}

fn job(record: &Record) -> &tasks::JobSpec {
    let spec = match record {
        Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task)) => &task.spec,
        Record::Tasks(tasks::Stored::LiveCold { spec, .. }) => spec,
        _ => panic!("fixture task or cold row: {record:?}"),
    };
    spec.job.as_deref().expect("job spec was kept")
}

fn read_live_page(disk: &mut Disk, store: &mut Store) -> Vec<Record> {
    let events = disk.request(
        store,
        Request::Restore {
            owner: OWNER,
            range: Restore::Jig(Box::new(RestoreRange::LIVE)),
            after: None,
            rows: LIVE_ROWS,
            bytes: u64::from(store.limits.store.page.bytes),
        },
    );
    let [Event::Page { items, next: None, .. }] = events.as_ref() else { panic!("job-spec restart page: {events:?}") };
    items
        .iter()
        .filter_map(|item| match item {
            crate::restore::Item::Row(Row::Jig(row @ Record::Tasks(tasks::Stored::Live(_)))) => Some(row.clone()),
            _ => None,
        })
        .collect()
}

fn read_ended_page(disk: &mut Disk, store: &mut Store) -> Vec<Record> {
    let range = fixtures::read(fixtures::ALICE, reads::Scope::EndedTasks);
    let events = disk.request(store, Request::Read { owner: OWNER, range });
    let [Event::Read { result: engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }), .. }] =
        events.as_ref()
    else {
        panic!("job-spec ended page: {events:?}")
    };
    rows.iter().map(|row| row.value.clone()).collect()
}

fn layout(store: &mut Store, id: u16) -> crate::registry_v1::Layout {
    let key = crate::keys::Own::Layout { family: JOB_FAMILY.name.into(), number: ROOT.number, id };
    let key = crate::keys::encode_own(&key, fixtures::KEY_LIMIT).unwrap();
    let kept = fixtures::get_kv(store, &key).expect("registered spec layout");
    crate::registry_v1::Layout::decode(&crate::registry_v1::CEILINGS, &mut Reader::new(&kept)).unwrap()
}

fn kept_cold(store: &mut Store, task: u64) -> wire::JobSpec {
    use wire::Record as _;
    let key = crate::keys::encode(&Key::Tasks(tasks::Key::LiveCold(task)), fixtures::KEY_LIMIT).unwrap();
    let bytes = fixtures::get_kv(store, &key).expect("kept cold part");
    let wire::Value::LiveCold(cold) = wire::Row::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).unwrap().value
    else {
        panic!("cold part")
    };
    cold.spec.job.expect("kept spec")
}

fn put_cold_with_id(disk: &mut Disk, store: &mut Store, task: u64, bytes: &[u8], id: u16) {
    let row = fixtures::cold_task(&live(task, bytes));
    let key = crate::keys::encode(&row.key(), fixtures::KEY_LIMIT).unwrap();
    let mut value =
        crate::codec::encode_with_specs(&row, &store.codec_limits, &store.names, JobSpecs::Write(id)).unwrap();
    store.registry.write(&key, &mut value).unwrap();
    raw(disk, store, vec![skein_kv::Op::Put { key, value }]);
}

#[test]
fn live_and_ended_reads_convert_jobs_across_layouts() {
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_FIRST));
    save_jobs(&mut disk, &mut first, LIVE_FIRST, ENDED_FIRST, FIRST);
    let mut second = restart(&mut disk, JOB_SPEC_DROPPABLE);
    save_jobs(&mut disk, &mut second, LIVE_DROPPABLE, ENDED_DROPPABLE, DROPPABLE);
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);
    save_jobs(&mut disk, &mut current, LIVE_CURRENT, ENDED_CURRENT, NO_ASKS);
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);

    let live = read_live_page(&mut disk, &mut current);
    let ended = read_ended_page(&mut disk, &mut current);
    for (number, past, expected) in [
        (LIVE_FIRST, ENDED_FIRST, NO_ASKS),
        (LIVE_DROPPABLE, ENDED_DROPPABLE, ASKS),
        (LIVE_CURRENT, ENDED_CURRENT, NO_ASKS),
    ] {
        let expected = spec(expected);
        for (page, key) in [(&live, tasks::Key::Live(number)), (&ended, tasks::Key::Ended(past))] {
            let row = page.iter().find(|row| row.key() == Key::Tasks(key)).unwrap_or_else(|| {
                panic!("missing {key:?} from {:?}", page.iter().map(Record::key).collect::<Vec<_>>())
            });
            assert_eq!(job(row), &expected, "page: {key:?}");
            assert_eq!(job(&get(&mut disk, &mut current, key)), &expected, "get: {key:?}");
        }
        assert_eq!(job(&get(&mut disk, &mut current, tasks::Key::LiveCold(number))), &expected);
    }
}

fn terminal_with_delegate(bytes: &[u8]) -> Record {
    let mut terminal = fixtures::core_rows::terminal();
    let mut delegate = jig_protocol_store_kit::task_creation(LIVE_FIRST);
    delegate.spec.job = Some(Box::new(spec(bytes)));
    terminal.end = tasks::End::FinishedWithFollowups {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: Box::new([]) },
        followups: tasks::ResultFollowups::Delegates(Box::new([delegate])),
    };
    Record::Core(jig_domain_core_vocabulary::CoreRecord::Terminal(terminal))
}

#[test]
fn job_specs_convert_inside_framed_delegates_of_core_terminals() {
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_FIRST));
    let record = terminal_with_delegate(FIRST);
    let key = record.key();
    commit(&mut disk, &mut first, vec![record]);
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);
    assert_eq!(get_record(&mut disk, &mut current, key), terminal_with_delegate(NO_ASKS));
}

#[test]
fn unstamped_specs_use_the_first_declared_familys_version() {
    let mut disk = Disk::new(&[]);
    let mut undeclared = serving(&mut disk, None);
    save_jobs(&mut disk, &mut undeclared, LIVE_FIRST, ENDED_FIRST, FIRST);
    let mut first = restart(&mut disk, JOB_SPEC_FIRST);
    let kept = layout(&mut first, VERSION);
    assert_eq!((kept.root.as_ref(), kept.text, kept.held.is_empty()), (b"Spec".as_slice(), hash(JOB_SPEC_FIRST), true));
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);
    assert_eq!(job(&get(&mut disk, &mut current, tasks::Key::Live(LIVE_FIRST))), &spec(NO_ASKS));
}

#[test]
fn task_puts_stamp_the_binary_id_not_the_version() {
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_FIRST));
    save_jobs(&mut disk, &mut first, LIVE_FIRST, ENDED_FIRST, FIRST);
    let mut second = restart(&mut disk, JOB_SPEC_DROPPABLE);
    commit(&mut disk, &mut second, vec![]);
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);
    let read = get(&mut disk, &mut current, tasks::Key::Live(LIVE_FIRST));
    let Record::Tasks(tasks::Stored::Live(task)) = read else { panic!("live fixture") };
    commit(&mut disk, &mut current, vec![fixtures::cold_task(&task)]);
    let kept = kept_cold(&mut current, LIVE_FIRST);
    assert_eq!((kept.layout, kept.bytes.as_ref()), (Some(BINARY_AFTER_TWO), NO_ASKS));
}

#[test]
fn a_store_without_a_declaration_keeps_opaque_spec_bytes() {
    let mut disk = Disk::new(&[]);
    let mut store = serving(&mut disk, None);
    save_jobs(&mut disk, &mut store, LIVE_FIRST, ENDED_FIRST, FIRST);
    let kept = kept_cold(&mut store, LIVE_FIRST);
    assert_eq!((kept.layout, kept.bytes.as_ref()), (None, FIRST));
    put_cold_with_id(&mut disk, &mut store, LIVE_FIRST, DROPPABLE, UNKNOWN);
    assert_eq!(job(&get(&mut disk, &mut store, tasks::Key::Live(LIVE_FIRST))), &spec(DROPPABLE));
}

#[test]
fn task_reads_keep_bytes_when_spec_conversion_cannot_run() {
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_FIRST));
    save_jobs(&mut disk, &mut first, LIVE_FIRST, ENDED_FIRST, FIRST);
    save_jobs(&mut disk, &mut first, LIVE_DROPPABLE, ENDED_DROPPABLE, FIRST);
    for (task, bytes, id) in [(LIVE_FIRST, MALFORMED, VERSION), (LIVE_DROPPABLE, FIRST, UNKNOWN)] {
        put_cold_with_id(&mut disk, &mut first, task, bytes, id);
    }
    let mut current = restart(&mut disk, JOB_SPEC_CURRENT);
    // Neither unconvertible payload is at the binary layout, even its length.
    current.codec_limits.tasks.job_spec_bytes = u32::try_from(MALFORMED.len() - 1).unwrap();
    for (task, bytes) in [(LIVE_FIRST, MALFORMED), (LIVE_DROPPABLE, FIRST)] {
        assert_eq!(job(&get(&mut disk, &mut current, tasks::Key::Live(task))), &spec(bytes));
    }
}

#[test]
fn an_older_underived_job_spec_layout_refuses_open() {
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_UNDERIVED));
    commit(&mut disk, &mut first, vec![]);
    let mut disk = Disk::new(&disk.items());
    let mut store = build(&disk, Some(JOB_SPEC_CURRENT));
    let events = disk.open(&mut store);
    let [
        Event::OpenRefused {
            why: OpenRefusal::Layout { family, value_type, id, values: None, why: Unplanned::Underived(_) },
            ..
        },
    ] = events.as_ref()
    else {
        panic!("underived job-spec layout: {events:?}")
    };
    assert_eq!((family.as_ref(), *value_type, *id), (JOB_FAMILY.name, ROOT.number, VERSION));
}

#[test]
fn later_job_specs_drop_nondefault_fields_in_read_mode() {
    const LATER_WITH_HINT: &[u8] = &[0, 0, 0, 1, b'x', 1, 1];
    let mut disk = Disk::new(&[]);
    let mut first = serving(&mut disk, Some(JOB_SPEC_CURRENT));
    commit(&mut disk, &mut first, vec![]);
    let mut later = restart(&mut disk, JOB_SPEC_LATER);
    save_jobs(&mut disk, &mut later, LIVE_FIRST, ENDED_FIRST, LATER_WITH_HINT);
    let mut earlier = restart(&mut disk, JOB_SPEC_CURRENT);
    earlier.codec_limits.tasks.job_spec_bytes = u32::try_from(ASKS.len()).unwrap();
    assert_eq!(job(&get(&mut disk, &mut earlier, tasks::Key::Live(LIVE_FIRST))), &spec(ASKS));
}

fn refused_set(owner: Owner, families: &'static [KeptFamily]) {
    let mut disk = Disk::new(&[]);
    let mut store = binary(&disk, Box::leak(Box::new([OwnerSet { owner, families, ..APPLICATION }])));
    let events = disk.open(&mut store);
    let [Event::OpenRefused { why: OpenRefusal::Set { owner: refused }, .. }] = events.as_ref() else {
        panic!("job-spec set refusal: {events:?}")
    };
    assert_eq!(*refused, owner);
}

#[test]
fn two_job_spec_families_refuse_the_application_set() {
    refused_set(
        Owner::Application,
        &[JOB_FAMILY, KeptFamily { name: "jig-test-second-spec", current: JOB_SPEC_SECOND, ..JOB_FAMILY }],
    );
}

#[test]
fn a_nonapplication_owner_cannot_declare_a_job_spec() {
    refused_set(Owner::Jig, &[JOB_FAMILY]);
}

#[test]
fn job_specs_refuse_keys_frames_and_map_value_types() {
    const RANGE: KeyRange = KeyRange { from: b"a", to: b"b" };
    for family in [
        KeptFamily { keys: &[Keys { from: RANGE.from, to: RANGE.to, root: ROOT.root }], ..JOB_FAMILY },
        KeptFamily { frames: Some(crate::Frames { root: ROOT.root, number: 1 }), ..JOB_FAMILY },
        KeptFamily { types: &[ValueType { number: 1, root: ROOT.root, keys: &[RANGE], variant: None }], ..JOB_FAMILY },
    ] {
        refused_set(Owner::Application, Box::leak(Box::new([family])));
    }
}

#[test]
fn a_job_spec_root_must_name_a_current_record() {
    for family in [
        KeptFamily { current: JOB_SPEC_ENUM, ..JOB_FAMILY },
        KeptFamily { job_spec: Some(JobSpecRoot { root: "command", ..ROOT }), ..JOB_FAMILY },
    ] {
        refused_set(Owner::Application, Box::leak(Box::new([family])));
    }
}
