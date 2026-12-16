//! Dev's build's layouts and task logs through a writing open (protocol/store/layouts.md, 8).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "ordinary Rust disk step fixtures inspect complete registry and read answers"
)]
use super::{
    fixtures::{self, ALICE, disk::Disk},
    history_logs::append_operations,
};
use crate::{Event, Get, OwnerSets, Request, Restore, Row, Store, codec, keys, logs};
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::{self as core, Record, RestoreRange};
use jig_domain_tasks as tasks;
use skein_codec::{
    Record as _,
    layout::{Mode, Plan, Workspace},
    schema,
    value::Value,
};
use skein_lib::{Buffer, Queue, Reader, Token};

mod answers;
mod holdings;
mod layouts;

// Verbatim schema texts of the build at 13efa774615022299aea9ed57b2577df517494ad.
pub(super) const CORE_SCHEMA: &str = include_str!("fixtures/dev-core-v6.schema");
const TEXTS: [(&str, &str); 10] = [
    ("jig-store-component", include_str!("fixtures/dev-component-v3.schema")),
    ("jig-store-openings", include_str!("fixtures/dev-openings-v1.schema")),
    ("jig-store-registry", include_str!("fixtures/dev-registry-v1.schema")),
    ("jig-store-core", CORE_SCHEMA),
    ("jig-store-tasks", include_str!("fixtures/dev-tasks-v13.schema")),
    ("jig-store-people", include_str!("fixtures/dev-people-v17.schema")),
    ("jig-store-notes", include_str!("fixtures/dev-notes-v1.schema")),
    ("jig-store-accounts", include_str!("fixtures/dev-accounts-v2.schema")),
    ("jig-store-settings", include_str!("fixtures/dev-settings-v3.schema")),
    ("jig-store-secrets", include_str!("fixtures/dev-secrets-v1.schema")),
];
const SMITH: &str = include_str!("fixtures/dev-smith-transcript-v7.schema");
const TASKS: [u64; 2] = [7, 4097];
const PAGE: u32 = 65_536;
const OWNER: Token = Token::new(71);
const CURRENT: OwnerSets = OwnerSets { sets: &[crate::SKEIN_SET, crate::SMITH_SET, crate::JIG_STORE_SET] };

fn old_sets() -> OwnerSets {
    let families = crate::STORE_FAMILIES.map(|family| crate::KeptFamily {
        current: TEXTS.iter().find(|(name, _)| *name == family.name).unwrap().1,
        // Keep only the types registered by the dev binary.
        types: match family.name {
            "jig-store-core" => &family.types[..8],
            "jig-store-tasks" => fixtures::types_before_work(&family),
            "jig-store-settings" => &family.types[..7],
            _ => family.types,
        },
        keys: match family.name {
            "jig-store-core" => &family.keys[..1],
            // The kept registry text does not declare Order.
            "jig-store-registry" => &family.keys[..3],
            "jig-store-tasks" => fixtures::TASK_KEYS_BEFORE_WORK,
            "jig-store-settings" => {
                Box::leak(family.keys.iter().copied().filter(|key| key.root != "ProjectCharters").collect())
            }
            _ => family.keys,
        },
        frames: None, // The earlier map-only registry.
        output: None,
        job_spec: None,
        ..family
    });
    let smith = crate::KeptFamily { current: SMITH, frames: None, ..crate::SMITH_SET.families[0] };
    OwnerSets {
        sets: Box::leak(Box::new([
            crate::SKEIN_SET,
            crate::OwnerSet { families: Box::leak(Box::new([smith])), level: Some(0), ..crate::SMITH_SET },
            crate::OwnerSet {
                families: Box::leak(Box::new(families)),
                jobs: &crate::JIG_STORE_SET.jobs[..1], // Keep the fixture's completed decider job, not the backfills.
                ..crate::JIG_STORE_SET
            },
        ])),
    }
}
fn store(disk: &Disk, sets: OwnerSets) -> Store {
    let mut limits = fixtures::registered_store_limits();
    limits.core.tasks.message_bytes = PAGE;
    limits.store.page.bytes = PAGE;
    limits.store.record = PAGE;
    let mut store = disk.store_with_limits(&limits);
    store.owner_sets(sets);
    store
}
fn opened(events: &[Event], pending: bool) -> u64 {
    let [Event::Opened { last, pending: found, .. }, Event::Census { .. }] = events else {
        panic!("open at the binary's sets: {events:?}")
    };
    assert_eq!(*found, pending);
    *last
}
fn open_with_backfill(disk: &mut Disk, store: &mut Store, expected_rows: u64) -> u64 {
    let mut events = disk.open(store);
    let mut jobs = [crate::jobs::ENDED_WORK_BY_PROJECT, crate::jobs::ENDED_TRACKED_BY_PROJECT].into_iter();
    for _ in 0_u8..64 {
        let mut next = None;
        for (index, event) in events.iter().enumerate() {
            if let Event::Job { owner, of: crate::Owner::Jig, job, page } = event {
                let answer = crate::jobs::page(job, page, store).unwrap();
                next = Some((*owner, answer));
            } else if let Event::Ran { of: crate::Owner::Jig, job, rows, .. } = event {
                assert_eq!(Some(job.as_ref()), jobs.next());
                assert_eq!(*rows, expected_rows);
            } else if let Event::Opened { .. } = event {
                assert_eq!(jobs.next(), None);
                return opened(events.get(index..).expect("open suffix"), true);
            }
        }
        let (owner, answer) = next.unwrap_or_else(|| panic!("backfill page: {events:?}"));
        events = disk.request(store, Request::Job { owner, answer: Ok(answer) });
    }
    panic!("backfill did not reach its empty end page")
}
fn key(row: &Record) -> Box<[u8]> {
    keys::encode(&row.key(), fixtures::KEY_LIMIT).unwrap()
}
fn generic(text: &str, root: &str, bytes: &[u8]) {
    let schema = schema::parse(text.as_bytes()).unwrap();
    let mut value = Value::with_room(8192);
    value.decode(&schema, schema.root(root.as_bytes(), None).unwrap().decl, bytes.into()).unwrap();
}
/// Write a binary-encoded value at dev's layout by dropping only what dev's
/// texts do not hold.
fn at_dev(mode: Mode, family: &crate::KeptFamily, root: &str, variant: Option<&str>, value: &[u8]) -> Box<[u8]> {
    let parse = |text: &str| schema::parse(text.as_bytes()).unwrap();
    let dev = |name: &str| TEXTS.iter().find(|(held, _)| *held == name).unwrap().1;
    let binary = parse(family.current);
    let old = parse(dev(family.name));
    let held = crate::STORE_FAMILIES.iter().filter(|held| family.current.contains(&format!("holds {} ", held.name)));
    let binary_held: Vec<_> = held.clone().map(|held| parse(held.current)).collect();
    let old_held: Vec<_> = held.map(|held| parse(dev(held.name))).collect();
    let variant = variant.map(str::as_bytes);
    let plan = Plan::between(
        mode,
        &binary,
        binary.root(root.as_bytes(), variant).unwrap(),
        &binary_held.iter().collect::<Vec<_>>(),
        &old,
        old.root(root.as_bytes(), variant).unwrap(),
        &old_held.iter().collect::<Vec<_>>(),
    )
    .expect("the binary's value drops to dev's layout");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut out = Buffer::with_capacity(1_048_576);
    plan.convert(value, &mut out, &mut work).unwrap();
    out.as_slice().into()
}
#[test]
fn a_denied_call_at_devs_layout_reads_the_ceiling_finding_without_an_executor() {
    use jig_domain_authority::{Answer, Executor, Finding, Lacks, Source};
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-core").unwrap();
    let lacks = Lacks {
        tools: false,
        grants: false,
        executors: true,
        tasks: false,
        depth: false,
        spend: false,
        deadline: false,
        notes: false,
        models: false,
    };
    let row = |executor| {
        jig_protocol_store_kit::calls::call(core::CallPart::DelegationDenied {
            answer: Answer::Refuse,
            findings: Box::new([Finding::Authority { source: Source::Deployment, lacks, executor }]),
        })
    };
    let limits = fixtures::codec_limits();
    let bytes = codec::core::encode(&row(Some(Executor::Charter(19).contract())), &limits).unwrap();
    let old_bytes = at_dev(Mode::Read, family, "Row", Some("call"), &bytes);
    let old = schema::parse(CORE_SCHEMA.as_bytes()).unwrap();
    let current = schema::parse(family.current.as_bytes()).unwrap();
    let plan = Plan::derive(
        &old,
        old.root(b"Row", Some(b"call")).unwrap(),
        &[],
        &current,
        current.root(b"Row", Some(b"call")).unwrap(),
        &[],
    )
    .unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut out = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    plan.convert(&old_bytes, &mut out, &mut work).unwrap();
    assert_eq!(codec::core::decode(out.as_slice(), &limits), Ok(row(None)));
}

fn encoded(store: &Store, row: &Record) -> logs::record::Row {
    let key = key(row);
    let family = crate::STORE_FAMILIES
        .iter()
        .find(|family| {
            family
                .types
                .iter()
                .any(|ty| ty.keys.iter().any(|range| key.as_ref() >= range.from && key.as_ref() < range.to))
        })
        .unwrap();
    let text = TEXTS.iter().find(|(name, _)| *name == family.name).unwrap().1;
    let ty = family
        .types
        .iter()
        .find(|ty| ty.keys.iter().any(|range| key.as_ref() >= range.from && key.as_ref() < range.to))
        .unwrap();
    let value = at_dev(
        Mode::Read,
        family,
        ty.root,
        ty.variant,
        &codec::encode(row, &store.codec_limits, &store.names).unwrap(),
    );
    // These values use only dev's variants, and the binary's added fields at
    // their defaults. Check the bytes against the kept schema.
    generic(text, ty.root, &value);
    assert_eq!(crate::registry::head(&value), Some(schema::parse(text.as_bytes()).unwrap().version()));
    (key, Some(value))
}
fn refused(task: u64, why: tasks::Refusal) -> Record {
    let Record::Core(core::CoreRecord::Call(mut call)) = fixtures::call(task, 1) else { panic!("call fixture") };
    call.part = core::CallPart::DelegationRefused(tasks::Problem::new(Some(task), why));
    Record::Core(core::CoreRecord::Call(call))
}
fn records(task: u64) -> Vec<Record> {
    vec![fixtures::ended_task(task), fixtures::terminal(task, 1), fixtures::history(task, 1)]
}
fn activity(store: &Store, task: u64) -> Record {
    let Record::Tasks(tasks::Stored::Activity(mut row)) = fixtures::activity_line(task, 1) else { panic!("activity") };
    let tasks::Line::Words { words, .. } = &mut row.line else { panic!("words") };
    *words = Box::new([]);
    let empty = Record::Tasks(tasks::Stored::Activity(row.clone()));
    let body = logs::record::encode(&[encoded(store, &empty)]).unwrap();
    let size = usize::try_from(PAGE).unwrap().checked_sub(body.len()).unwrap().checked_sub(32).unwrap();
    let tasks::Line::Words { words, .. } = &mut row.line else { panic!("words") };
    let mut rng = skein_lib::Rng::new(task);
    *words = (0..size).map(|_| u8::try_from(rng.below(256)).unwrap()).collect();
    let row = Record::Tasks(tasks::Stored::Activity(row));
    let body = logs::record::encode(&[encoded(store, &row)]).unwrap();
    assert_eq!(body.len(), usize::try_from(PAGE - 32).unwrap());
    let frame = store.stores.store.frame(&body).unwrap();
    assert!(
        frame.len() > u64::from(PAGE - 64) && frame.len() <= u64::from(PAGE),
        "the encoded frame too is near the fetch page"
    );
    row
}
fn raw_dev(disk: &mut Disk, store: &mut Store, mut ops: Vec<skein_kv::Op>) {
    let number = store.stores.store.last().checked_add(1).unwrap();
    let (key, value) = encoded(store, &fixtures::header_record(number));
    ops.push(skein_kv::Op::Put { key, value: value.unwrap() });
    raw(disk, store, ops);
}
fn raw(disk: &mut Disk, store: &mut Store, ops: Vec<skein_kv::Op>) {
    let number = store.stores.store.last().checked_add(1).unwrap();
    let env = crate::memory_env(store.limits.store);
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    skein_kv::down(
        &mut store.stores.store,
        &env,
        skein_kv::Request::Commit { owner: OWNER, ops: ops.into_boxed_slice() },
        &mut above,
        &mut below.store,
    );
    disk.drive(&mut below, |io, below| {
        let crate::Io::Store(arrived) = io else { panic!("raw public-map commit") };
        skein_kv::up(&mut store.stores.store, &env, arrived.event, &mut above, &mut below.store);
    });
    let Some(skein_kv::Event::Committed { number: found, .. }) = above.pop() else { panic!("raw commit: {above:?}") };
    assert_eq!(found, number);
    assert!(above.is_empty());
    store.phase = crate::Phase::Ready { next: number.checked_add(1).unwrap(), format_due: false };
}
fn registry(store: &mut Store) {
    for (family, text) in TEXTS {
        let family = crate::STORE_FAMILIES.iter().find(|held| held.name == family).unwrap();
        let schema = schema::parse(text.as_bytes()).unwrap();
        for ty in family.types {
            if schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).is_none() {
                continue;
            }
            let id = schema.version();
            let key = keys::encode_own(
                &keys::Own::Layout { family: family.name.into(), number: ty.number, id },
                fixtures::KEY_LIMIT,
            )
            .unwrap();
            let bytes = fixtures::get_kv(store, &key).unwrap();
            let row =
                crate::registry_v1::Layout::decode(&crate::registry_v1::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            assert_eq!(row.root.as_ref(), ty.root.as_bytes());
            assert_eq!(row.variant.as_deref(), ty.variant.map(str::as_bytes));
            let key = keys::encode_own(&keys::Own::Text(row.text), fixtures::KEY_LIMIT).unwrap();
            let bytes = fixtures::get_kv(store, &key).unwrap();
            let held =
                crate::registry_v1::Text::decode(&crate::registry_v1::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            assert_eq!(held.text.as_ref(), text.as_bytes());
            for digest in &row.held {
                let key = keys::encode_own(&keys::Own::Text(*digest), fixtures::KEY_LIMIT).unwrap();
                let bytes = fixtures::get_kv(store, &key).unwrap();
                let held =
                    crate::registry_v1::Text::decode(&crate::registry_v1::CEILINGS, &mut Reader::new(&bytes)).unwrap();
                assert!(
                    TEXTS.iter().any(|(_, text)| held.text.as_ref() == text.as_bytes())
                        || held.text.as_ref() == SMITH.as_bytes()
                );
            }
        }
    }
}
fn restore(disk: &mut Disk, store: &mut Store, range: Restore) -> Vec<Record> {
    let mut found = Vec::new();
    let mut after = None;
    for _ in 0_u32..128 {
        let events = disk.request(
            store,
            Request::Restore { owner: OWNER, range: range.clone(), after, rows: 4, bytes: u64::from(PAGE) },
        );
        let [Event::Page { items, next, .. }] = events.as_ref() else { panic!("restore page: {events:?}") };
        for item in items {
            let crate::restore::Item::Row(Row::Jig(row)) = item else { panic!("joined jig row: {item:?}") };
            found.push(row.clone());
        }
        after = next.clone();
        if after.is_none() {
            return found;
        }
    }
    panic!("bounded restore walk")
}
fn read_back(disk: &mut Disk, store: &mut Store, calls: &[Record], activities: &[Record]) {
    let live = restore(disk, store, Restore::Jig(Box::new(RestoreRange::LIVE)));
    let header = live
        .iter()
        .find_map(|row| if let Record::Core(core::CoreRecord::Deployment(header)) = row { Some(header) } else { None })
        .expect("deployment at dev's layout");
    assert_eq!(header.budgets, core::settings::Budgets::On);
    for call in calls {
        assert!(live.contains(call), "refused delegation restored at the binary layout");
    }
    let census = restore(
        disk,
        store,
        Restore::Jig(Box::new([RestoreRange::Census(core::Census {
            questions: Box::new([]),
            results: Box::new([core::ReadResults { party: ALICE, after: 0 }]),
        })])),
    );
    let mut expected = Vec::new();
    for task in TASKS {
        expected.push(Record::People(jig_domain_people::Stored::EndedRead { task, party: ALICE, through: 1 }));
        expected.push(fixtures::ended_task(task));
    }
    expected.extend(TASKS.map(fixtures::ended_task));
    assert_eq!(census, expected, "both ended-read and result joins fetch ended owners from their logs");
    for (task, activity) in TASKS.into_iter().zip(activities) {
        let events = disk
            .request(store, Request::Get { owner: OWNER, key: Get::Jig(core::Key::Tasks(tasks::Key::Ended(task))) });
        let [Event::Got { row: Some(Row::Jig(row)), .. }] = events.as_ref() else { panic!("ended get: {events:?}") };
        assert_eq!(*row, fixtures::ended_task(task));
        let Record::Tasks(tasks::Stored::Ended(kept_task)) = row else { panic!("ended task") };
        assert_eq!(
            (
                kept_task.suspension(),
                kept_task.run().expect("hosted fixture").suspended,
                kept_task.run().expect("hosted fixture").restarted
            ),
            (None, 0, false)
        );
        let mut range = fixtures::read(ALICE, core::reads::Scope::TaskOwnRows { task });
        range.rows = 4;
        // The fetch's encoded page and the caller's owned, decoded rows have
        // separate bounds; leave the caller room for the typed row's overhead.
        range.bytes = u64::from(PAGE).checked_mul(2).unwrap();
        let mut found = Vec::new();
        for _ in 0_u32..32 {
            let events = disk.request(store, Request::Read { owner: OWNER, range: range.clone() });
            let [Event::Read { result: engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }), .. }] =
                events.as_ref()
            else {
                panic!("own rows: {events:?}")
            };
            found.extend(rows.iter().map(|row| row.value.clone()));
            range.after = next.clone();
            if range.after.is_none() {
                break;
            }
        }
        assert!(
            range.after.is_none(),
            "own rows cursor {:?}, keys {:?}",
            range.after,
            found.iter().map(Record::key).collect::<Vec<_>>()
        );
        assert_eq!(
            found,
            [
                fixtures::terminal(task, 1),
                fixtures::history(task, 1),
                activity.clone(),
                Record::People(jig_domain_people::Stored::EndedRead { task, party: ALICE, through: 1 })
            ]
        );
    }
}
#[test]
fn dev_layouts_with_refusals_and_sharded_history_open_and_restore_twice() {
    let mut disk = Disk::new(&[]);
    let sets = old_sets();
    let mut old = store(&disk, sets);
    opened(&disk.open(&mut old), false);
    // Use the registry's first-commit writer with the kept texts, rather than
    // duplicating its layout-row and held-text construction in the fixture.
    let committed = disk.request(&mut old, fixtures::commit(1, Box::new([fixtures::header(1)])));
    let [Event::Committed { number: 1, .. }] = committed.as_ref() else { panic!("old registry: {committed:?}") };
    registry(&mut old);
    // The fixture uses today's first-commit writer. Drop the orders it wrote
    // so that the kept generation has the registry dev's build could write.
    let orders = sets
        .sets
        .iter()
        .flat_map(|set| set.families)
        .flat_map(|family| family.types.iter().map(move |ty| (family.name, ty.number)))
        .map(|(family, number)| skein_kv::Op::Erase { key: keys::order(family, number, fixtures::KEY_LIMIT).unwrap() });
    raw_dev(&mut disk, &mut old, orders.collect());
    let calls = [refused(TASKS[0], tasks::Refusal::ResourceUnavailable), refused(TASKS[1], tasks::Refusal::Busy)];
    let tasks = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").unwrap();
    let dev_tasks = TEXTS.iter().find(|(name, _)| *name == tasks.name).unwrap().1;
    let mut activities = Vec::new();
    for (task, call) in TASKS.into_iter().zip(&calls) {
        let Record::Core(core::CoreRecord::Call(call_row)) = call else { panic!("refused call") };
        let core::CallPart::DelegationRefused(problem) = &call_row.part else { panic!("refusal") };
        let bytes = codec::tasks::carried::problem(problem, &old.codec_limits.tasks).unwrap();
        let bytes = at_dev(Mode::Read, tasks, "TaskProblem", None, &bytes);
        generic(dev_tasks, "TaskProblem", &bytes);
        let mut rows: Vec<_> = records(task).iter().map(|row| encoded(&old, row)).collect();
        rows.sort_by(|left, right| left.0.cmp(&right.0));
        let mut ops = append_operations(&mut old, task, rows.into_boxed_slice(), true).into_vec();
        let Record::Tasks(tasks::Stored::Ended(ended)) = fixtures::ended_task(task) else { panic!("ended fixture") };
        let summary = tasks::TaskSummary::of(&ended);
        for row in [
            call.clone(),
            Record::Tasks(tasks::Stored::Summary(Box::new(summary))),
            fixtures::result_index(ALICE, task, task),
            Record::People(jig_domain_people::Stored::EndedRead { task, party: ALICE, through: 1 }),
        ] {
            let (key, value) = encoded(&old, &row);
            ops.push(skein_kv::Op::Put { key, value: value.unwrap() });
        }
        raw_dev(&mut disk, &mut old, ops);
        let activity = activity(&old, task);
        let row = encoded(&old, &activity);
        let ops = append_operations(&mut old, task, Box::new([row]), true).into_vec();
        raw_dev(&mut disk, &mut old, ops);
        activities.push(activity);
    }
    let source: Vec<_> = disk.contents().into_iter().filter(|(path, ..)| path.starts_with(b"generations/1/")).collect();
    let mut disk = Disk::new(&disk.items());
    let mut current = store(&disk, CURRENT);
    let last = open_with_backfill(&mut disk, &mut current, 2);
    assert!(last > old.stores.store.last(), "open registers changed binary layouts and seals a new generation");
    read_back(&mut disk, &mut current, &calls, &activities);
    for task in TASKS {
        assert_dev_summary_without_work(&mut disk, &mut current, task);
        let path = skein_kv::log_path(logs::history(task).unwrap());
        let source = [b"generations/1/store/".as_slice(), path.as_ref()].concat();
        let target = [b"generations/2/store/".as_slice(), path.as_ref()].concat();
        assert_eq!(disk.bytes(&source), disk.bytes(&target));
        assert_eq!(disk.links(&source), 2, "a new generation links every shard's history file");
    }
    let after: Vec<_> = disk.contents().into_iter().filter(|(path, ..)| path.starts_with(b"generations/1/")).collect();
    for entry in &source {
        assert!(after.contains(entry), "source file unchanged: {:?}", entry.0);
    }
    // KV recovery creates an empty segment at open, before the registry plans
    // decide whether to write in a new generation. No source data changes.
    for (path, kind, _, bytes) in &after {
        if !source.iter().any(|(before, ..)| before == path) {
            assert_eq!(*kind, skein_io::kernel::Kind::File);
            assert!(path.starts_with(b"generations/1/store/log-"));
            assert!(bytes.is_empty());
        }
    }
    let switched = disk.request(&mut current, Request::Switch { owner: OWNER });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("switch: {switched:?}") };
    assert_eq!(disk.bytes(b"active").as_ref(), b"2\n");
    let mut disk = Disk::new(&disk.items());
    let mut again = store(&disk, CURRENT);
    assert_eq!(opened(&disk.open(&mut again), false), last);
    assert!(!disk.tree().iter().any(|(path, ..)| path.starts_with(b"generations/3")));
    read_back(&mut disk, &mut again, &calls, &activities);
}

fn assert_dev_summary_without_work(disk: &mut Disk, store: &mut Store, task: u64) {
    let events =
        disk.request(store, Request::Get { owner: OWNER, key: Get::Jig(core::Key::Tasks(tasks::Key::Summary(task))) });
    let [Event::Got { row: Some(Row::Jig(Record::Tasks(tasks::Stored::Summary(summary)))), .. }] = events.as_ref()
    else {
        panic!("dev summary: {events:?}");
    };
    assert_eq!(summary.work, 0, "the dev layout predates work");
    let index = tasks::EndedWorkByProject { project: summary.project, ended_at: summary.ended_at, task };
    let events = disk.request(store, Request::Get { owner: OWNER, key: Get::Jig(core::Key::Tasks(index.key())) });
    let [Event::Got { row: None, .. }] = events.as_ref() else { panic!("no work to index: {events:?}") };
}

pub(super) fn first_frame_commit(disk: &mut Disk) -> Store {
    let mut store = store(disk, CURRENT);
    assert_eq!(opened(&disk.open(&mut store), false), 0);
    let events = disk.request(&mut store, fixtures::commit(1, Box::new([fixtures::header(1)])));
    let [Event::Committed { number: 1, .. }] = events.as_ref() else { panic!("first commit: {events:?}") };
    store
}

#[test]
fn the_first_commit_registers_only_binary_frame_layouts() {
    let mut disk = Disk::new(&[]);
    let mut store = first_frame_commit(&mut disk);
    for (family, root, number, text) in [
        ("jig-store-core", "TurnRecord", 9, jig_protocol_store_core::SCHEMA),
        ("jig-store-core", "OutputRecord", 10, jig_protocol_store_core::SCHEMA),
        ("smith-transcript", "Turn", 0, smith_transcript::SCHEMA),
    ] {
        let [text, row] = fixtures::frame_layout(family, root, number, text);
        for op in [text, row] {
            let skein_kv::Op::Put { key, value } = op else { panic!("registry put") };
            assert_eq!(fixtures::get_kv(&mut store, &key), Some(value));
        }
    }
    let old = keys::Own::Layout { family: "smith-transcript".into(), number: 0, id: 7 };
    let key = keys::encode_own(&old, fixtures::KEY_LIMIT).unwrap();
    assert!(fixtures::get_kv(&mut store, &key).is_none());
}

#[test]
fn dev_frames_read_through_their_registered_six_seven_and_eight_heads() {
    use crate::transcripts;
    use skein_fake_machine::Item;

    fn fixed_turn(text: &str, name: &str) -> Box<[u8]> {
        skein_codegen::fixed_values(&skein_codegen::parse(text).expect("kept schema"))
            .into_iter()
            .find(|value| value.name == name)
            .expect("fixed turn")
            .bytes
            .into_boxed_slice()
    }

    let older = fixed_turn(SMITH, "record_turn_smallest.bin");
    let binary = fixed_turn(smith_transcript::SCHEMA, "record_turn_full.bin");
    let task = TASKS[0];
    let mut disk = Disk::new(&[]);
    let mut stored = first_frame_commit(&mut disk);
    let mut bytes = Vec::new();
    for (index, turn) in [&older, &binary].into_iter().enumerate() {
        let turn = fixtures::window_turn(task, 1, u32::try_from(index + 1).expect("turn number"), turn);
        let frame = transcripts::frame::encode(&turn, &stored.codec_limits).expect("frame at stored ids");
        assert_eq!(&transcripts::frame::body(&frame).unwrap()[..2], &6_u16.to_be_bytes());
        bytes.extend_from_slice(&frame);
    }
    let own = |own| keys::encode_own(&own, fixtures::KEY_LIMIT).expect("component key");
    let mut ops = fixtures::frame_layout("smith-transcript", "Turn", 0, SMITH).to_vec();
    ops.extend([
        fixtures::header_put(fixtures::DEPLOYMENT, 2),
        skein_kv::Op::Put {
            key: own(keys::Own::Transcript { task }),
            value: codec::component::Transcript { length: skein_lib::len_u64(bytes.len()), window: 0 }
                .encode()
                .expect("places"),
        },
        skein_kv::Op::Put {
            key: own(keys::Own::Attempt { task, attempt: 1 }),
            value: codec::component::Attempt { first: 0 }.encode().expect("attempt"),
        },
    ]);
    raw(&mut disk, &mut stored, ops);
    let path = [b"transcripts/".as_slice(), &transcripts::path(task)].concat();
    let mut items = disk.items();
    items.push(Item::directory(b"transcripts/0000000000000000").mode(0o700));
    items.push(Item::file(&path, &bytes).mode(0o600));
    let mut disk = Disk::new(&items);
    let mut current = store(&disk, CURRENT);
    assert_eq!(opened(&disk.open(&mut current), false), 2);
    let events = disk.request(
        &mut current,
        Request::Transcript {
            owner: OWNER,
            read: crate::TranscriptRead::Page { task, backwards: false, after: None },
            rows: 2,
            bytes: u64::from(PAGE),
        },
    );
    let [Event::Turns { turns, cut: None, next: None, .. }] = events.as_ref() else { panic!("dev turns: {events:?}") };
    let [first, second] = turns.as_ref() else { panic!("two dev turns: {turns:?}") };
    let converted = fixed_turn(smith_transcript::SCHEMA, "record_turn_smallest.bin");
    assert_ne!(converted, binary);
    assert_eq!((first.turn, first.transcript.as_ref()), (1, converted.as_ref()));
    assert_eq!((second.turn, second.transcript.as_ref()), (2, binary.as_ref()));
    assert_eq!(disk.bytes(&path).as_ref(), bytes);
}

#[test]
fn a_registered_person_wait_opens_with_its_offer_or_the_older_default() {
    use skein_lib::{Duration, Wall};
    const WAITING: u64 = 7;
    const ADDRESS: u64 = 6;
    const HOLDER: u64 = 5;
    let offer = tasks::PersonOffer { holder: tasks::PersonAddress::Person(HOLDER), since: Wall::from_nanos(20) };
    for (sets, expected, older) in [(old_sets(), None, true), (CURRENT, Some(offer), false)] {
        let mut disk = Disk::new(&[]);
        let mut writer = store(&disk, sets);
        opened(&disk.open(&mut writer), false);
        let commit = disk.request(&mut writer, fixtures::commit(1, Box::new([fixtures::header(1)])));
        let [Event::Committed { number: 1, .. }] = commit.as_ref() else { panic!("registry commit: {commit:?}") };
        let Record::Tasks(tasks::Stored::Live(mut row)) = fixtures::live_task(WAITING) else { panic!("live row") };
        row.part = tasks::ExecutorPart::new(tasks::Executor::Person(tasks::PersonAddress::Person(ADDRESS)));
        row.phase = tasks::Phase::Active(tasks::Active::Due);
        let wait = tasks::PersonWait {
            since: Wall::from_nanos(10),
            stall: Duration::from_nanos(10),
            deadline: Wall::from_nanos(20),
            notice: Some(tasks::PersonStallNotice { message: 4, at: Wall::from_nanos(20), activity: 4 }),
            offer: expected,
        };
        row.person_mut().expect("person task fixture").person_wait = Some(wait);
        let cold = fixtures::cold_task(&row);
        let hot = Record::Tasks(tasks::Stored::Live(row));
        if older {
            let ops = [hot, cold]
                .iter()
                .map(|row| {
                    let (key, value) = encoded(&writer, row);
                    skein_kv::Op::Put { key, value: value.unwrap() }
                })
                .collect();
            raw_dev(&mut disk, &mut writer, ops);
        } else {
            let commit = disk.request(
                &mut writer,
                fixtures::commit(2, Box::new([fixtures::header(2), fixtures::save(hot), fixtures::save(cold)])),
            );
            let [Event::Committed { number: 2, .. }] = commit.as_ref() else {
                panic!("offered wait commit: {commit:?}")
            };
        }
        let mut disk = Disk::new(&disk.items());
        let mut reader = store(&disk, CURRENT);
        if older {
            open_with_backfill(&mut disk, &mut reader, 0);
        } else {
            opened(&disk.open(&mut reader), false);
        }
        let live = restore(&mut disk, &mut reader, Restore::Jig(Box::new(RestoreRange::LIVE)));
        let row = live
            .iter()
            .find_map(|row| {
                if let Record::Tasks(tasks::Stored::Live(row)) = row
                    && row.number == WAITING
                {
                    Some(row)
                } else {
                    None
                }
            })
            .expect("restored person task");
        assert_eq!(row.person_wait(), Some(wait));
        assert_eq!(row.parked_result(), None);
        assert_eq!(row.inbox.first().expect("restored word").passed, None);
    }
}

#[test]
fn going_back_drops_the_passed_mark_but_keeps_the_word() {
    const VARIANT: &str = "live_hot";
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").unwrap();
    let previous = TEXTS.iter().find(|(name, _)| *name == family.name).unwrap().1;
    let current = schema::parse(family.current.as_bytes()).unwrap();
    let old = schema::parse(previous.as_bytes()).unwrap();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.proposal = None;
    let unmarked = codec::tasks::encode(&tasks::Stored::Live(Box::new(row.clone())), &limits, &names).unwrap();
    row.inbox.first_mut().expect("fixture word").passed = Some(tasks::Passed { task: 7, requester: true });
    let marked = codec::tasks::encode(&tasks::Stored::Live(Box::new(row)), &limits, &names).unwrap();
    assert_ne!(marked, unmarked, "the newer write holds the mark");

    let kept = at_dev(Mode::Keep, family, "Row", Some(VARIANT), &marked);
    let old_root = old.root(b"Row", Some(VARIANT.as_bytes())).unwrap();
    let new_root = current.root(b"Row", Some(VARIANT.as_bytes())).unwrap();
    let upgrade = Plan::derive(&old, old_root, &[], &current, new_root, &[]).expect("read dev's layout");
    assert_eq!(convert_layout(&upgrade, &kept), unmarked, "only the passed mark is lost");
}

#[test]
fn an_older_live_inbox_defaults_to_ordinary_news() {
    const EACH: &str = " droppable each: bool = false";
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").unwrap();
    let current = schema::parse(family.current.as_bytes()).unwrap();
    let previous = schema::parse(family.current.replace(EACH, "").as_bytes()).unwrap();
    let now = current.root(b"Row", Some(b"live_hot")).unwrap();
    let before = previous.root(b"Row", Some(b"live_hot")).unwrap();
    let downgrade = Plan::between(Mode::Keep, &current, now, &[], &previous, before, &[]).unwrap();
    let upgrade = Plan::derive(&previous, before, &[], &current, now, &[]).unwrap();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.inbox[0].kind = tasks::MessageKind::News { subscription: 5, class: tasks::NewsClass::Kept };
    let Record::Tasks(cold) = fixtures::cold_task(&row) else { panic!("cold task fixture") };
    let cold = codec::tasks::encode(&cold, &limits, &names).unwrap();
    row.inbox[0].each = true;
    let hot = codec::tasks::encode(&tasks::Stored::Live(Box::new(row.clone())), &limits, &names).unwrap();
    let restored = codec::tasks::decode_live(&hot, &cold, &limits, &names).unwrap();
    let tasks::Stored::Live(restored) = restored else { panic!("live task") };
    assert_eq!(restored.inbox, row.inbox);

    let old = convert_layout(&downgrade, &hot);
    let upgraded = convert_layout(&upgrade, &old);
    let restored = codec::tasks::decode_live(&upgraded, &cold, &limits, &names).unwrap();
    let tasks::Stored::Live(restored) = restored else { panic!("live task") };
    row.inbox[0].each = false;
    assert_eq!(restored.inbox, row.inbox);
}

#[test]
fn task_parts_read_a_nonzero_former_question_watermark_without_keeping_it() {
    const DROPPED: &str = "dropped question_woken: u64 = 0";
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").expect("tasks family");
    let previous = TEXTS.iter().find(|(name, _)| *name == family.name).expect("dev tasks schema").1;
    let current = schema::parse(family.current.as_bytes()).expect("current tasks schema");
    let old_layout = schema::parse(previous.as_bytes()).expect("previous layout");
    let nonzero = schema::parse(family.current.replace(DROPPED, "dropped question_woken: u64 = 37").as_bytes())
        .expect("fixture writer supplies the previous field at a nonzero value");
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).expect("within the schema's ceilings");
    let mut record = fixtures::task_record();
    record.proposal = None;
    for (variant, row) in [
        (b"live_hot".as_slice(), tasks::Stored::Live(Box::new(record.clone()))),
        (b"ended_talk".as_slice(), tasks::Stored::Ended(Box::new(record))),
    ] {
        let current_bytes = codec::tasks::encode(&row, &limits, &names).expect("current record fits");
        let old_root = old_layout.root(b"Row", Some(variant)).expect("old variant");
        let new_root = current.root(b"Row", Some(variant)).expect("new variant");
        let back = Plan::between(Mode::Keep, &current, new_root, &[], &old_layout, old_root, &[])
            .expect("the tombstone supplies a downgrade default");
        let write_nonzero = Plan::between(
            Mode::Keep,
            &nonzero,
            nonzero.root(b"Row", Some(variant)).expect("fixture variant"),
            &[],
            &old_layout,
            old_root,
            &[],
        )
        .expect("encode an old value with the field present and nonzero");
        let zero_bytes = convert_layout(&back, &current_bytes);
        let old_bytes = convert_layout(&write_nonzero, &current_bytes);
        assert_ne!(old_bytes, zero_bytes, "the fixture really stores 37 rather than 0");
        assert_eq!(old_bytes.len(), zero_bytes.len());
        let upgrade = Plan::derive(&old_layout, old_root, &[], &current, new_root, &[])
            .expect("the store can read the previous layout");
        assert_eq!(convert_layout(&upgrade, &old_bytes), current_bytes);
    }
}

fn convert_layout(plan: &Plan, bytes: &[u8]) -> Box<[u8]> {
    const ROW_BYTES: u32 = 2048;
    let mut work = Workspace::new();
    assert!(work.fit(plan));
    let mut out = Buffer::with_capacity(ROW_BYTES);
    plan.convert(bytes, &mut out, &mut work).expect("convert layout");
    out.as_slice().into()
}

#[test]
fn old_stop_compound_and_leave_answers_open_with_the_default_reason() {
    use jig_domain_people as people;
    let mut disk = Disk::new(&[]);
    let mut old = store(&disk, old_sets());
    opened(&disk.open(&mut old), false);
    let events = disk.request(&mut old, fixtures::commit(1, Box::new([fixtures::header(1)])));
    let [Event::Committed { number: 1, .. }] = events.as_ref() else { panic!("first commit: {events:?}") };
    let mut operations = skein_lib::List::with_capacity(1);
    operations.push(jig_domain_contract::ops::Op::Stop { task: 8, reason: Box::new([]) }).unwrap();
    let old_asks = [
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(3),
            jig_domain_contract::ops::Op::Stop { task: 8, reason: Box::new([]) },
        ),
        jig_domain_people::PartyIntent {
            scope: jig_domain_contract::requests::ApplicationScope::Project(3),
            ops: operations,
            compound: true,
        },
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(3),
            jig_domain_contract::ops::Op::Leave { task: 8 },
        ),
    ];
    let rows = old_asks
        .into_iter()
        .enumerate()
        .map(|(index, ask)| {
            Record::People(people::Stored::Answer {
                key: people::RequestKey { person: ALICE, key: [u8::try_from(index).unwrap(); 16] },
                intent: Box::new(ask),
                models: Box::new([]),
                outcome: people::Outcome::Stopped { task: 8 },
                at: skein_lib::Wall::EPOCH,
            })
        })
        .collect::<Vec<_>>();
    let ops = rows
        .iter()
        .map(|row| {
            let (key, value) = encoded(&old, row);
            skein_kv::Op::Put { key, value: value.unwrap() }
        })
        .collect();
    raw_dev(&mut disk, &mut old, ops);
    let mut disk = Disk::new(&disk.items());
    let mut current = store(&disk, CURRENT);
    open_with_backfill(&mut disk, &mut current, 0);
    assert_eq!(restore(&mut disk, &mut current, Restore::Jig(Box::new([RestoreRange::People]))), rows);
}

#[test]
fn earlier_task_parts_default_to_no_work_and_current_parts_keep_the_work() {
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").unwrap();
    let previous = TEXTS.iter().find(|(name, _)| *name == family.name).unwrap().1;
    let current = schema::parse(family.current.as_bytes()).unwrap();
    let old = schema::parse(previous.as_bytes()).unwrap();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.proposal = None;
    let Record::Tasks(cold) = fixtures::cold_task(&row) else { panic!("cold task fixture") };
    let hot = tasks::Stored::Live(Box::new(row.clone()));
    let mut parts = Vec::new();
    for (variant, part) in [(b"live_hot".as_slice(), hot), (b"live_cold".as_slice(), cold)] {
        let from = current.root(b"Row", Some(variant)).unwrap();
        let before = old.root(b"Row", Some(variant)).unwrap();
        let downgrade = Plan::between(Mode::Keep, &current, from, &[], &old, before, &[]).unwrap();
        let upgrade = Plan::derive(&old, before, &[], &current, from, &[]).unwrap();
        let now = codec::tasks::encode(&part, &limits, &names).unwrap();
        let old_bytes = convert_layout(&downgrade, &now);
        parts.push(convert_layout(&upgrade, &old_bytes));
    }
    let restored = codec::tasks::decode_live(&parts[0], &parts[1], &limits, &names).unwrap();
    let tasks::Stored::Live(restored) = restored else { panic!("live task") };
    assert_eq!((restored.work, &restored.recipe), (0, &None));

    let name: Box<[u8]> = b"start".as_slice().into();
    row.work = row.number;
    row.recipe = Some(name.clone());
    row.recipe_counts = Box::new([tasks::RecipeCount { recipe: name.clone(), made: 1 }]);
    let work = work_record(&row, b"Change");
    let bytes = codec::tasks::encode(&work, &limits, &names).unwrap();
    assert_eq!(codec::tasks::decode(&bytes, &limits, &names).unwrap(), work);
    let Record::Tasks(cold) = fixtures::cold_task(&row) else { panic!("cold task fixture") };
    let cold = codec::tasks::encode(&cold, &limits, &names).unwrap();
    let hot = codec::tasks::encode(&tasks::Stored::Live(Box::new(row.clone())), &limits, &names).unwrap();
    let restored = codec::tasks::decode_live(&hot, &cold, &limits, &names).unwrap();
    let tasks::Stored::Live(restored) = restored else { panic!("live task") };
    assert_eq!((restored.work, restored.recipe), (row.work, row.recipe));
    assert_eq!(restored.recipe_counts, row.recipe_counts);
}

fn work_record(row: &tasks::TaskRecord, shown: &[u8]) -> tasks::Stored {
    let name: Box<[u8]> = b"start".as_slice().into();
    let recipes = Box::new(tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: shown.into(),
        source: Box::new([255, 0]),
        revision: 7,
        parameters: Box::new([]),
        recipes: Box::new([tasks::Recipe {
            name,
            delegates: Box::new([]),
            gathers: None,
            kinds: Box::new([]),
            parameters: Box::new([]),
            template: tasks::RecipeTemplate {
                executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
                contract: tasks::Contract::Report { words: 1 },
                shallower: 1,
                budget: tasks::TemplateBudget::Given,
                deadline: tasks::TemplateDeadline::Given,
                tracked: None,
                flags: tasks::Flags::PLAIN,
                label: 2,
                grace: None,
                llm: None,
                resources: Box::new([tasks::Symbol { connector: 1, symbol: 2 }]),
                wake: Some(tasks::WakePolicy::DEFAULT),
            },
        }]),
    });
    tasks::Stored::Work(Box::new(tasks::WorkRecord {
        root: row.work,
        project: row.project,
        charters: 8,
        start: b"start".as_slice().into(),
        recipes,
    }))
}

#[test]
fn a_work_at_the_previous_layout_defaults_its_shown_name() {
    const DECLARATION: &str = "\nrecord Recipes {";
    let text = jig_protocol_store_tasks::SCHEMA;
    let (before, rest) = text.split_once(DECLARATION).expect("recipes declaration");
    let (_, after) = rest.split_once('\n').expect("rest of the tasks text");
    let previous = format!(
        "{before}{DECLARATION} name: bytes 32 source: bytes 256 revision: u64 parameters: list 64 Parameter recipes: list 8 Recipe }}\n{after}"
    );
    let old = schema::parse(previous.as_bytes()).expect("previous tasks layout");
    let current = schema::parse(text.as_bytes()).expect("current tasks layout");
    let before = old.root(b"Row", Some(b"work")).expect("previous work root");
    let now = current.root(b"Row", Some(b"work")).expect("current work root");
    let downgrade = Plan::between(Mode::Read, &current, now, &[], &old, before, &[]).expect("omit shown");
    let upgrade = Plan::derive(&old, before, &[], &current, now, &[]).expect("shown has an empty default");

    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.work = row.number;
    let bytes = codec::tasks::encode(&work_record(&row, b"Change"), &limits, &names).unwrap();
    let old_bytes = convert_layout(&downgrade, &bytes);
    let restored = convert_layout(&upgrade, &old_bytes);
    assert_eq!(codec::tasks::decode(&restored, &limits, &names).unwrap(), work_record(&row, b""));
}

#[test]
fn a_work_origin_round_trips_and_defaults_to_none_at_the_previous_layout() {
    use jig_domain_contract::recipes::WorkOrigin;
    let text = jig_protocol_store_tasks::SCHEMA;
    let (before_origin, origin) = text.split_once("\nrecord WorkOrigin {").expect("origin declaration");
    let (_, recipes) = origin.split_once("\nrecord Recipes {").expect("recipes declaration");
    let (fields, tail) = recipes.split_once(" origin:").expect("origin field");
    let (_, after) = tail.split_once(" }\n").expect("rest of the tasks text");
    let previous = format!("{before_origin}\nrecord Recipes {{{fields} }}\n{after}");
    let old = schema::parse(previous.as_bytes()).expect("previous tasks layout");
    let current = schema::parse(text.as_bytes()).expect("current tasks layout");
    let before = old.root(b"Row", Some(b"work")).expect("previous work root");
    let now = current.root(b"Row", Some(b"work")).expect("current work root");
    let downgrade = Plan::between(Mode::Read, &current, now, &[], &old, before, &[]).expect("omit origin");
    let upgrade = Plan::derive(&old, before, &[], &current, now, &[]).expect("origin has a default");

    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.work = row.number;
    let mut stored = work_record(&row, b"Change");
    let tasks::Stored::Work(work) = &mut stored else { unreachable!("work fixture") };
    work.recipes.origin = Some(WorkOrigin { task: 31, party: 8, title: "Réparer le sommaire".as_bytes().into() });
    let bytes = codec::tasks::encode(&stored, &limits, &names).unwrap();
    assert_eq!(codec::tasks::decode(&bytes, &limits, &names).unwrap(), stored);
    let restored = convert_layout(&upgrade, &convert_layout(&downgrade, &bytes));
    assert_eq!(codec::tasks::decode(&restored, &limits, &names).unwrap(), work_record(&row, b"Change"));
}

#[test]
fn a_works_recipe_kinds_round_trip_and_default_to_empty_at_the_previous_layout() {
    let text = jig_protocol_store_tasks::SCHEMA;
    let (before, kinds) = text.split_once(" kinds: list 4 u16").expect("alternate kinds field");
    let (_, after) = kinds.split_once(" }\n").expect("rest of the tasks text");
    let previous = format!("{before} }}\n{after}");
    let old = schema::parse(previous.as_bytes()).expect("previous tasks layout");
    let current = schema::parse(text.as_bytes()).expect("current tasks layout");
    let before = old.root(b"Row", Some(b"work")).expect("previous work root");
    let now = current.root(b"Row", Some(b"work")).expect("current work root");
    let downgrade = Plan::between(Mode::Read, &current, now, &[], &old, before, &[]).expect("omit kinds");
    let upgrade = Plan::derive(&old, before, &[], &current, now, &[]).expect("kinds has an empty default");

    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut row = fixtures::task_record();
    row.work = row.number;
    let mut stored = work_record(&row, b"Change");
    let tasks::Stored::Work(work) = &mut stored else { unreachable!("work fixture") };
    let recipe = &mut work.recipes.recipes[0];
    recipe.template.contract = tasks::Contract::Change { connector: 1, kind: 1, words: 1, choices: Box::new([]) };
    let mut with_kinds = stored.clone();
    let tasks::Stored::Work(work) = &mut with_kinds else { unreachable!("work fixture") };
    work.recipes.recipes[0].kinds = Box::new([2]);
    let bytes = codec::tasks::encode(&with_kinds, &limits, &names).unwrap();
    assert_eq!(codec::tasks::decode(&bytes, &limits, &names).unwrap(), with_kinds);
    let restored = convert_layout(&upgrade, &convert_layout(&downgrade, &bytes));
    assert_eq!(codec::tasks::decode(&restored, &limits, &names).unwrap(), stored);
}

fn dev_task_layouts() -> (schema::Schema, schema::Schema) {
    let family = crate::STORE_FAMILIES.iter().find(|family| family.name == "jig-store-tasks").unwrap();
    let previous = TEXTS.iter().find(|(name, _)| *name == family.name).unwrap().1;
    (schema::parse(previous.as_bytes()).unwrap(), schema::parse(family.current.as_bytes()).unwrap())
}

fn through_dev_task_layout(old: &schema::Schema, current: &schema::Schema, variant: &[u8], bytes: &[u8]) -> Box<[u8]> {
    let from = current.root(b"Row", Some(variant)).unwrap();
    let before = old.root(b"Row", Some(variant)).unwrap();
    let downgrade = Plan::between(Mode::Keep, current, from, &[], old, before, &[]).unwrap();
    let upgrade = Plan::derive(old, before, &[], current, from, &[]).unwrap();
    let old_bytes = convert_layout(&downgrade, bytes);
    convert_layout(&upgrade, &old_bytes)
}

#[test]
fn old_task_rows_default_names_and_closer_facts_and_current_rows_keep_them() {
    let (old, current) = dev_task_layouts();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let mut live = fixtures::task_record();
    live.proposal = None;
    let Record::Tasks(cold) = fixtures::cold_task(&live) else { panic!("cold task fixture") };
    let cold = codec::tasks::encode(&cold, &limits, &names).unwrap();
    let mut ended = live.clone();
    ended.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: Box::from(b"ended".as_slice()) });
    ended.ended_at = Some(skein_lib::Wall::from_nanos(10));
    for (variant, mut row) in [(b"live_hot".as_slice(), live), (b"ended_talk".as_slice(), ended)] {
        let encode = |row: tasks::TaskRecord| {
            let row = if variant == b"live_hot" {
                tasks::Stored::Live(Box::new(row))
            } else {
                tasks::Stored::Ended(Box::new(row))
            };
            codec::tasks::encode(&row, &limits, &names).unwrap()
        };
        let decode = |bytes: &[u8]| {
            let restored = if variant == b"live_hot" {
                codec::tasks::decode_live(bytes, &cold, &limits, &names)
            } else {
                codec::tasks::decode(bytes, &limits, &names)
            };
            let (tasks::Stored::Live(row) | tasks::Stored::Ended(row)) = restored.unwrap() else { panic!("task row") };
            let closer = row.is_closer();
            let cadence = row.cadence();
            (row.name, closer, row.ordinary_endings, cadence)
        };
        let restored = through_dev_task_layout(&old, &current, variant, &encode(row.clone()));
        assert_eq!(decode(&restored), (None, false, None, None));

        let name = Some(Box::from(b"Away mode".as_slice()));
        let ordinary = Some(tasks::SummaryEndings { done: 1, failed: 2 });
        row.name = name.clone();
        row.purpose = tasks::TaskPurpose::Closer;
        row.ordinary_endings = ordinary;
        assert_eq!(decode(&encode(row)), (name, true, ordinary, None));
    }
}

#[test]
fn an_older_task_summary_defaults_its_name_and_closer_facts() {
    let (old, current) = dev_task_layouts();
    let limits = codec::tasks::limits(&fixtures::TASKS_LIMITS).unwrap();
    let Record::Tasks(tasks::Stored::Ended(ended)) = fixtures::ended_task(TASKS[0]) else { panic!("ended fixture") };
    let mut ended = ended;
    ended.ended_delegates = tasks::Endings { done: 3, failed: 2, cancelled: 1 };
    let row = tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&ended)));
    let bytes = codec::tasks::encode(&row, &limits, &[]).unwrap();
    let restored = through_dev_task_layout(&old, &current, b"summary", &bytes);
    let tasks::Stored::Summary(summary) = codec::tasks::decode(&restored, &limits, &[]).unwrap() else {
        panic!("summary row")
    };
    assert_eq!(summary.name, None);
    assert!(!summary.is_closer());
    assert_eq!(summary.ordinary_endings, None);
    assert_eq!((summary.ordinary_delegates().done, summary.ordinary_delegates().total), (3, 5));

    ended.purpose = tasks::TaskPurpose::Closer;
    ended.ordinary_endings = Some(tasks::SummaryEndings { done: 3, failed: 1 });
    let row = tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&ended)));
    let bytes = codec::tasks::encode(&row, &limits, &[]).unwrap();
    assert_eq!(codec::tasks::decode(&bytes, &limits, &[]), Ok(row));
}
