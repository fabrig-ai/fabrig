//! Dev's registered layouts open by read conversion (temper/docs/design/protocol/floor.md, 6).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary Rust directory-store fixtures"
)]
use super::{
    away_dial::{self, JOB as AWAY_DIAL},
    dev_layouts::{self as dev, DEV, DEV_050B8FE3D20E, Dev},
    directory_jobs::{SETS, component, disk::Disk, header},
    fixtures,
    jobs::{B, JOB, LANDED_DRAFTS, landed_draft},
};
use jig_protocol_store::{self as store, Event, Get, OwnerSet, OwnerSets, Request, Row, Store, Write};
use skein_codec::{Record as _, schema};
use skein_lib::Token;
use temper_engine_domain_forge_vocabulary as d;

// Dev holds both change parts, but no person briefs, limit holds, branch writes, repository revisions,
// copies, documents, pending documents rows, escalations, person links, the four chat-file types or chat cards.
const NEW_TYPES: usize = 16;
const fn after_dev(from: &[u8]) -> bool {
    from.len() == 1
        && (from[0] == crate::keys::PERSON_BRIEF
            || from[0] == crate::keys::LIMIT_HOLD
            || from[0] == crate::keys::WRITES
            || from[0] == crate::keys::DOT_TEMPER_REVISION
            || from[0] == crate::keys::COPY
            || from[0] == crate::keys::KEPT_DOCUMENTS
            || from[0] == crate::keys::DOCUMENTS
            || from[0] == crate::keys::PENDING_DOCUMENTS_CHANGE
            || from[0] == crate::keys::PENDING_OFFER_DOCUMENTS
            || from[0] == crate::keys::ESCALATION
            || from[0] == crate::keys::REPOSITORY_REVISION
            || from[0] == crate::keys::PERSON_LINK
            || from[0] == crate::keys::WAITING_FILE
            || from[0] == crate::keys::WAITING_PIECE
            || from[0] == crate::keys::HANDED_FILE
            || from[0] == crate::keys::HANDED_PIECE
            || from[0] == crate::keys::CHAT_CARD)
}
const fn dev_types() -> [store::ValueType; crate::OWNER_SET.families[0].types.len() - NEW_TYPES] {
    let types = crate::OWNER_SET.families[0].types;
    let mut kept = [types[0]; crate::OWNER_SET.families[0].types.len() - NEW_TYPES];
    let mut read = 0;
    let mut written = 0;
    while read < types.len() {
        if !after_dev(types[read].keys[0].from) {
            kept[written] = away_dial::previous_type(types[read]);
            written = written.checked_add(1).unwrap();
        }
        read = read.checked_add(1).unwrap();
    }
    assert!(written == kept.len());
    kept
}
const fn dev_keys() -> [store::Keys; crate::OWNER_SET.families[0].keys.len() - NEW_TYPES] {
    let keys = crate::OWNER_SET.families[0].keys;
    let mut kept = [keys[0]; crate::OWNER_SET.families[0].keys.len() - NEW_TYPES];
    let mut read = 0;
    let mut written = 0;
    while read < keys.len() {
        if !after_dev(keys[read].from) {
            kept[written] = keys[read];
            written = written.checked_add(1).unwrap();
        }
        read = read.checked_add(1).unwrap();
    }
    assert!(written == kept.len());
    kept
}
fn dev_sets() -> OwnerSets {
    const FAMILY: store::KeptFamily =
        store::KeptFamily { current: DEV, types: &dev_types(), keys: &dev_keys(), ..crate::OWNER_SET.families[0] };
    const APPLICATION: OwnerSet =
        OwnerSet { jobs: &[], families: &[FAMILY, crate::OWNER_SET.families[1]], ..crate::OWNER_SET };
    OwnerSets { sets: &[store::SKEIN_SET, store::SMITH_SET, jig_protocol_accounts::JIG_SET, APPLICATION] }
}
fn running_sets() -> OwnerSets {
    const FAMILIES: &[store::KeptFamily] = &[
        store::KeptFamily { current: DEV_050B8FE3D20E, ..crate::OWNER_SET.families[0] },
        crate::OWNER_SET.families[1],
        crate::OWNER_SET.families[2],
    ];
    // The first commit marks the build's existing jobs done, so the upgrade
    // must write for a new layout, not for a pending job.
    const APPLICATION: OwnerSet = OwnerSet { families: FAMILIES, ..crate::OWNER_SET };
    OwnerSets { sets: &[store::SKEIN_SET, store::SMITH_SET, jig_protocol_accounts::JIG_SET, APPLICATION] }
}
fn seed_dev(disk: &mut Disk, sets: OwnerSets, rows: Vec<store::JobRow>) {
    let mut before = component(disk, sets);
    let events = disk.open(&mut before);
    let [Event::Opened { last: 0, .. }, Event::Census { .. }] = events.as_slice() else {
        panic!("first open: {events:?}")
    };
    let events = disk.request(&mut before, Request::Commit { number: 1, writes: Box::new([Write::Save(header(1))]) });
    let [Event::Committed { .. }] = events.as_slice() else { panic!("commit: {events:?}") };
    let writes = core::iter::once(Write::Save(header(2)))
        .chain(rows.into_iter().map(|row| Write::Put { key: row.key, value: row.value }))
        .collect();
    let events = disk.request(&mut before, Request::Commit { number: 2, writes });
    let [Event::Committed { .. }] = events.as_slice() else { panic!("commit: {events:?}") };
    drop(before);
    disk.restart();
}
fn unchanged_except_recovery(
    before: &alloc::collections::BTreeMap<Vec<u8>, Vec<u8>>,
    after: &alloc::collections::BTreeMap<Vec<u8>, Vec<u8>>,
    log_prefix: &[u8],
) {
    for (path, bytes) in before {
        assert!(after.get(path) == Some(bytes), "stored file unchanged: {}", String::from_utf8_lossy(path));
    }
    // KV recovery makes an empty segment before the open plans its registry.
    // It may add that file, never alter a source file or create a generation.
    for (path, bytes) in after {
        if !before.contains_key(path) {
            assert!(path.starts_with(log_prefix) && !path.ends_with(b"/"), "{}", String::from_utf8_lossy(path));
            assert!(bytes.is_empty(), "recovery only adds an empty log segment");
        }
    }
}
fn read_rows(disk: &mut Disk, store: &mut Store, expected: &[d::Stored]) {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    for expected in expected {
        let key = crate::keys::encode(&d::stored_key(expected), u32::MAX).unwrap();
        let events = disk.request(store, Request::Get { owner: Token::new(1), key: Get::Application(key.clone()) });
        let [Event::Got { row: Some(Row::Application { key: got, value }), .. }] = events.as_slice() else {
            panic!("readback: {events:?}")
        };
        assert_eq!(got, &key);
        crate::v25::Row::decode(&crate::v25::CEILINGS, &mut skein_lib::Reader::new(value)).unwrap();
        let decoded = crate::records::decode(value, &bounds).unwrap_or_else(|why| panic!("readback {key:?}: {why:?}"));
        assert_eq!(decoded, *expected);
    }
}
enum DevBuild {
    Earlier,
    Running,
}

#[test]
fn dev_rows_open_in_a_new_generation_and_reopen_without_writing() {
    check_dev_rows(DevBuild::Earlier);
}

#[test]
fn running_dev_rows_open_in_a_new_generation_and_reopen_without_writing() {
    check_dev_rows(DevBuild::Running);
}

fn seed_family(application: &OwnerSet) -> store::KeptFamily {
    let family = application.families[0];
    let text = schema::parse(family.current.as_bytes()).unwrap();
    for ty in family.types {
        assert!(text.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).is_some(), "{} {:?}", ty.root, ty.variant);
    }
    family
}

fn check_dev_rows(build: DevBuild) {
    let (sets, earlier) = match build {
        DevBuild::Earlier => (dev_sets(), true),
        DevBuild::Running => (running_sets(), false),
    };
    let application = sets.sets.iter().find(|set| set.owner == store::Owner::Application).unwrap();
    let family = seed_family(application);
    // Leave room for the first commit's done row for each application job.
    let mut disk = Disk::with_extra_commit_ops(u32::try_from(application.jobs.len()).unwrap());
    let mut dev = Dev::with_layout(family.current);
    let mut rows = Vec::new();
    let mut expected = Vec::new();
    let mut finding = dev::finding();
    if !earlier {
        // The earlier layout drops `many`; at the running layout a `many`
        // signature must omit the list of individual test IDs.
        let d::Stored::Finding(row) = &mut finding.0 else { panic!("a finding row") };
        row.signature.as_mut().unwrap().ids = Box::new([]);
    }
    for ((stored, defaults), variant) in [dev::landing_log(), dev::change_cold(), finding, dev::tier()]
        .into_iter()
        .zip(["landing_log", "change_cold", "finding", "tier"])
    {
        rows.push(dev.row(&stored, variant));
        expected.push(if earlier { defaults } else { stored });
    }
    // The cleanup job must find this repository present and keep its tier/log.
    let repository = fixtures::adopted(d::Protection::Absent);
    rows.push(dev.row(&repository, "repository"));
    expected.push(repository);
    let draft = landed_draft(B, b"draft.md");
    let draft_row = dev.row(&draft, "landed_draft");
    let draft_key = draft_row.key.clone();
    rows.push(draft_row);
    if !earlier {
        expected.push(draft);
    }
    for (party, project, off, position) in
        [(7, 1, None, d::DialPosition::HandsOff), (7, 2, Some(99), d::DialPosition::AsSet)]
    {
        let dial = d::Stored::Dial(d::Dial { party, project, position });
        rows.push(if earlier {
            away_dial::away_row(family.current, party, project, None, off)
        } else {
            dev.row(&dial, "dial")
        });
        expected.push(dial);
    }
    expected.extend(dev_history(&mut dev, &mut rows));
    if !earlier {
        for (row, stored) in dev::running_dev_settings(&mut dev) {
            rows.push(row);
            expected.push(stored);
        }
    }
    seed_dev(&mut disk, sets, rows);
    assert_eq!(disk.bytes(b"active"), b"1\n");
    let source = disk.snapshot(b"generations/1");
    assert!(!source.is_empty());
    let mut current = component(&disk, SETS);
    let (last, ran) = open_upgrade(&mut disk, &mut current);
    // The engine's Link step uses this flag; it isn't a store job.
    assert_eq!(crate::introduced_branch_writes(&current), earlier);
    assert_eq!(current.introduced_value_type("temper-store", 53), earlier);
    if earlier {
        assert_eq!(
            ran.iter().map(AsRef::as_ref).collect::<Vec<&str>>(),
            [
                "test-ids-landing",
                "test-ids-receipt",
                "test-ids-tier",
                "test-ids-verification",
                JOB,
                LANDED_DRAFTS,
                AWAY_DIAL
            ]
        );
    } else {
        assert!(ran.is_empty(), "the running build's jobs are already done: {ran:?}");
    }
    let events = disk.request(&mut current, Request::Switch { owner: Token::new(1) });
    let [Event::Switched { .. }] = events.as_slice() else { panic!("switch: {events:?}") };
    assert_eq!(disk.bytes(b"active"), b"2\n", "registration writes a new generation");
    if earlier {
        let events =
            disk.request(&mut current, Request::Get { owner: Token::new(1), key: Get::Application(draft_key) });
        let [Event::Got { row: None, .. }] = events.as_slice() else {
            panic!("dev's landed draft is gone: {events:?}")
        };
    }
    unchanged_except_recovery(&source, &disk.snapshot(b"generations/1"), b"generations/1/store/log-");
    read_rows(&mut disk, &mut current, &expected);
    let opened = disk.snapshot(b"generations");
    drop(current);
    disk.restart();
    let mut again = component(&disk, SETS);
    let events = disk.open(&mut again);
    let [Event::Opened { last: found, pending: false, .. }, Event::Census { .. }] = events.as_slice() else {
        panic!("second open writes no jobs or registry: {events:?}")
    };
    assert_eq!(*found, last);
    assert!(!crate::introduced_branch_writes(&again));
    assert!(!again.introduced_value_type("temper-store", 53));
    assert_eq!(disk.bytes(b"active"), b"2\n");
    unchanged_except_recovery(&opened, &disk.snapshot(b"generations"), b"generations/2/store/log-");
    read_rows(&mut disk, &mut again, &expected);
}

fn open_upgrade(disk: &mut Disk, current: &mut Store) -> (u64, Vec<Box<str>>) {
    let bounds = crate::bounds(&fixtures::LIMITS, disk.limits().core.tasks.spec_bytes).unwrap();
    let mut events = alloc::collections::VecDeque::from(disk.open(current));
    let mut ran = Vec::new();
    let mut last = None;
    while let Some(event) = events.pop_front() {
        match event {
            Event::Job { owner, of: store::Owner::Application, job, page } => {
                let present = if job.as_ref() == JOB {
                    crate::jobs::read_present(current, &bounds).unwrap()
                } else {
                    crate::jobs::Present::default()
                };
                let answer = crate::jobs::page(&job, &page, &present, &bounds);
                events.extend(disk.request(current, Request::Job { owner, answer }));
            }
            Event::Ran { of: store::Owner::Application, job, counts, .. } => {
                let declaration = crate::OWNER_SET.jobs.iter().find(|decl| decl.name == job.as_ref()).unwrap();
                assert_eq!(counts.iter().map(|count| count.name.as_ref()).collect::<Vec<_>>(), declaration.counts);
                if job.as_ref() == LANDED_DRAFTS {
                    assert_eq!(&*counts, [store::JobCount { name: "dropped".into(), count: 1 }]);
                } else if job.as_ref() == AWAY_DIAL {
                    assert_eq!(&*counts, [store::JobCount { name: "hands-off".into(), count: 1 }]);
                } else {
                    assert!(counts.iter().all(|count| count.count == 0), "{job}: {counts:?}");
                }
                ran.push(job);
            }
            Event::Opened { pending: true, last: number, .. } => {
                assert!(last.replace(number).is_none());
            }
            Event::Census { .. } => {}
            other => panic!("dev open: {other:?}; {:?}", current.start_open_failure()),
        }
    }
    (last.expect("opened with pending registry/job writes"), ran)
}

fn dev_history(dev: &mut Dev, rows: &mut Vec<store::JobRow>) -> Vec<d::Stored> {
    let history = [(1, 200), (2, 400), (3, 200)].map(|(number, wall)| d::history::Event {
        project: 5,
        number,
        at: skein_lib::Wall::from_nanos(wall),
        source_at: None,
        change: 51,
        repository: fixtures::REPO,
        landing: None,
        head: None,
        base: None,
        operation: number,
        attempt: 0,
        what: d::history::What::Ready,
        destination: None,
    });
    let mut kept = Vec::new();
    for event in history {
        let index = d::Stored::HistoryChange(event.change_index());
        let event = d::Stored::HistoryEvent(event);
        rows.push(dev.row(&event, "history_event"));
        rows.push(dev.row(&index, "history_change"));
        kept.extend([event, index]);
    }
    kept
}
