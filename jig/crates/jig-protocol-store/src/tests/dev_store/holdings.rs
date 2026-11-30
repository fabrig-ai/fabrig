//! Question holdings through both directions of registered store open (jig/docs/design/domain/tasks/deferrals.md, 7).
use super::*;
use skein_lib::Wall;

const ASKER: u64 = 7;
const HOLDER: u64 = 8;
const COVER: u64 = 9;
const QUESTION: u64 = 41;
const SINCE: Wall = Wall::from_nanos(20);
const HOLDING: &str = " droppable holding: option QuestionHolding = none";
const CONTEXT: &str = " droppable context: option QuestionDeferral = none";
const DEFERRAL: &str = " droppable deferral: option DeferralRefusal = none";

// The layout at the base of this change. Undo just its additions to the two
// schema texts; all other families and value types are identical.
fn previous_sets() -> OwnerSets {
    let families = crate::STORE_FAMILIES.map(|family| {
        let text = match family.name {
            "jig-store-tasks" => {
                family
                    .current
                    .lines()
                    .filter(|line| {
                        !["record Defer", "enum Defer", "record QuestionHolding", "record QuestionDeferral"]
                            .iter()
                            .any(|prefix| line.starts_with(prefix))
                    })
                    .map(|line| {
                        line.replace(HOLDING, "")
                            .replace(CONTEXT, "")
                            .replace(DEFERRAL, "")
                            .replace(", deferral_met: AnswerMessage, question_reminder: AnswerMessage", "")
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            }
            "jig-store-core" => {
                family
                    .current
                    .lines()
                    .map(|line| {
                        if line.starts_with("record CallPartSent {") {
                            "record CallPartSent { message: u64 }"
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            }
            _ => return family,
        };
        crate::KeptFamily { current: Box::leak(text.into_boxed_str()), ..family }
    });
    OwnerSets {
        sets: Box::leak(Box::new([
            crate::SKEIN_SET,
            crate::SMITH_SET,
            crate::OwnerSet { families: Box::leak(Box::new(families)), ..crate::JIG_STORE_SET },
        ])),
    }
}

fn holding(until: tasks::DeferUntil, condition: u64, met: Option<u64>) -> tasks::QuestionHolding {
    tasks::QuestionHolding {
        seen: true,
        reminder: Some(51),
        reminded: false,
        deferral: Some(tasks::QuestionDeferral {
            until,
            words: b"I need the result".as_slice().into(),
            since: SINCE,
            attempt: 2,
            condition: Some(condition),
            met,
        }),
    }
}

fn rows(marked: bool) -> [Record; 6] {
    let Record::Tasks(tasks::Stored::Live(mut holder)) = fixtures::live_task(HOLDER) else { panic!("holder") };
    let mut held = holding(tasks::DeferUntil::Task { task: COVER }, 2, Some(52));
    holder.question_lines = Box::new([tasks::QuestionLine {
        message: QUESTION,
        line: 7,
        answer: None,
        resolution: None,
        holding: marked.then(|| held.clone()),
    }]);
    holder.questions = Box::new([]);
    let Record::Tasks(tasks::Stored::Live(mut asker)) = fixtures::live_task(ASKER) else { panic!("asker") };
    let mut context = held.deferral.take().expect("first holder's deferral");
    context.condition = None;
    context.met = None;
    let mut offered = holding(tasks::DeferUntil::At { at: Wall::from_nanos(30) }, 3, None);
    offered.reminder = None;
    asker.question_lines = Box::new([]);
    asker.questions = Box::new([tasks::QuestionCredit {
        number: QUESTION,
        answerer: tasks::Party::Task(HOLDER),
        asked: tasks::Party::Task(HOLDER),
        line: 11,
        passed: None,
        offer: Some(tasks::QuestionOffer {
            holder: tasks::EscalationHolder::Task(COVER),
            since: SINCE,
            relay: Some(tasks::QuestionRelay { entry: 53, words: b"Please answer".as_slice().into() }),
            holding: marked.then_some(offered),
            context: marked.then_some(context),
        }),
    }]);
    let Record::Core(core::CoreRecord::Call(mut sent)) = fixtures::call(HOLDER, 1) else { panic!("sent") };
    sent.part = core::CallPart::Sent { message: QUESTION, deferred: marked, passed: None };
    let Record::Core(core::CoreRecord::Call(mut refused)) = fixtures::call(COVER, 2) else { panic!("refused") };
    let mut problem = tasks::Problem::new(Some(ASKER), tasks::Refusal::State);
    problem.deferral = marked.then_some(tasks::DeferralRefusal::AtBound { question: 19, bound: Wall::from_nanos(25) });
    refused.part = core::CallPart::MessageRefused(problem);
    [
        fixtures::cold_task(&holder),
        Record::Tasks(tasks::Stored::Live(holder)),
        fixtures::cold_task(&asker),
        Record::Tasks(tasks::Stored::Live(asker)),
        Record::Core(core::CoreRecord::Call(sent)),
        Record::Core(core::CoreRecord::Call(refused)),
    ]
}

// Encode a row with default metadata for the previous binary. This is a
// fixture producer, not the Keep plan on open that the tests exercise.
fn previous_bytes(store: &Store, previous: OwnerSets, row: &Record) -> Box<[u8]> {
    let parse = |text: &str| schema::parse(text.as_bytes()).unwrap();
    let earlier = previous.sets.iter().find(|set| set.name == crate::JIG_STORE_SET.name).unwrap();
    let key = key(row);
    let (current, ty) = crate::STORE_FAMILIES
        .iter()
        .find_map(|family| {
            let ty = family
                .types
                .iter()
                .find(|ty| ty.keys.iter().any(|range| key.as_ref() >= range.from && key.as_ref() < range.to))?;
            Some((family, ty))
        })
        .expect("registered fixture row");
    let older = earlier.families.iter().find(|old| old.name == current.name).unwrap();
    let current_held: Vec<_> = CURRENT.sets.iter().flat_map(|set| set.families).map(|f| parse(f.current)).collect();
    let older_held: Vec<_> = previous.sets.iter().flat_map(|set| set.families).map(|f| parse(f.current)).collect();
    let current = parse(current.current);
    let older = parse(older.current);
    let root = |schema: &schema::Schema| schema.root(ty.root.as_bytes(), ty.variant.map(str::as_bytes)).unwrap();
    let plan = Plan::between(
        Mode::Read,
        &current,
        root(&current),
        &current_held.iter().collect::<Vec<_>>(),
        &older,
        root(&older),
        &older_held.iter().collect::<Vec<_>>(),
    )
    .expect("encode defaults at the older layout");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let bytes = codec::encode(row, &store.codec_limits, &store.names).expect("fixture row fits");
    let mut out = Buffer::with_capacity(PAGE);
    plan.convert(&bytes, &mut out, &mut work).expect("fixture has no deferral metadata");
    out.as_slice().into()
}

fn commit(disk: &mut Disk, store: &mut Store, number: u64, writes: Box<[crate::Write]>) {
    let events = disk.request(store, fixtures::commit(number, writes));
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("fixture commit: {events:?}") };
    assert_eq!(*found, number);
}

#[test]
fn previous_question_rows_open_with_default_holding_and_defer_members() {
    let previous = previous_sets();
    let mut disk = Disk::new(&[]);
    let mut writer = store(&disk, previous);
    opened(&disk.open(&mut writer), false);
    commit(&mut disk, &mut writer, 1, Box::new([fixtures::header(1)]));
    let expected = rows(false);
    let mut older_rows: Vec<_> =
        expected.iter().map(|row| (key(row), previous_bytes(&writer, previous, row))).collect();
    let header = fixtures::header_record(2);
    older_rows.push((key(&header), previous_bytes(&writer, previous, &header)));
    let ops = older_rows
        .into_iter()
        .map(|(key, mut value)| {
            writer.registry.write(&key, &mut value).expect("stamp the older binary's layout id");
            skein_kv::Op::Put { key, value }
        })
        .collect();
    raw(&mut disk, &mut writer, ops);
    let mut disk = Disk::new(&disk.items());
    let mut reader = store(&disk, CURRENT);
    opened(&disk.open(&mut reader), true);
    let live = restore(&mut disk, &mut reader, Restore::Jig(Box::new(RestoreRange::LIVE)));
    for row in &expected {
        if let Record::Tasks(tasks::Stored::LiveCold { .. }) = row {
            continue;
        }
        assert!(live.contains(row), "older row opens with defaults: {row:?}; read: {live:?}");
    }
}

// Register the two real value types under opaque application keys so an older
// registry's read is not followed by the current build's Jig decoder.
fn opaque_sets(source: OwnerSets) -> OwnerSets {
    const CORE: &[crate::KeyRange] = &[crate::KeyRange { from: b"c/", to: b"c0" }];
    const TASKS: &[crate::KeyRange] = &[crate::KeyRange { from: b"t/", to: b"t0" }];
    let families = source
        .sets
        .iter()
        .flat_map(|set| set.families)
        .filter_map(|family| {
            let (variant, keys) = match family.name {
                "jig-store-core" => (Some("call"), CORE),
                "jig-store-tasks" => (None, TASKS),
                "jig-store-notes" | "smith-transcript" => (None, &[][..]),
                _ => return None,
            };
            // These fixture types use the real layout roots but are only
            // held in the map, not also in Jig's file and history ranges.
            let types: &[crate::ValueType] = if keys.is_empty() {
                &[]
            } else {
                Box::leak(Box::new([crate::ValueType { number: 128, root: "Row", variant, keys }]))
            };
            let keys =
                keys.iter().map(|key| crate::Keys { from: key.from, to: key.to, root: "Row" }).collect::<Box<[_]>>();
            Some(crate::KeptFamily { keys: Box::leak(keys), types, frames: None, retired: &[], ..*family })
        })
        .collect::<Box<[_]>>();
    OwnerSets {
        sets: Box::leak(Box::new([crate::OwnerSet {
            owner: crate::Owner::Application,
            name: "holding-layouts",
            families: Box::leak(families),
            level: Some(1),
            jobs: &[],
        }])),
    }
}

fn opaque_store(disk: &Disk, sets: OwnerSets) -> Store {
    let mut store = store(disk, sets);
    store.application.version = 0;
    store.application.value = PAGE;
    store
}

#[test]
fn going_back_drops_the_holdings_context_and_defer_call_members() {
    let previous = previous_sets();
    let mut disk = Disk::new(&[]);
    let older = opaque_sets(previous);
    let mut old = opaque_store(&disk, older);
    let events = disk.open(&mut old);
    let [Event::Opened { last: 0, .. }, Event::Census { .. }] = events.as_ref() else {
        panic!("first open of the earlier layouts: {events:?}");
    };
    let [_, old_holder, _, old_asker, old_sent, old_refused] = rows(false);
    // Keep a row at each earlier layout while committing the later layouts.
    let mut writes = vec![fixtures::header(1)];
    for (name, row) in [(b"t/0", &old_holder), (b"c/0", &old_sent)] {
        let value = previous_bytes(&old, previous, row);
        writes.push(crate::Write::Put { key: name.as_slice().into(), value });
    }
    commit(&mut disk, &mut old, 1, writes.into_boxed_slice());
    let mut disk = Disk::new(&disk.items());
    let mut current = opaque_store(&disk, opaque_sets(CURRENT));
    let upgraded = opened(&disk.open(&mut current), true);
    let switched = disk.request(&mut current, Request::Switch { owner: OWNER });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("switch: {switched:?}") };
    let [_, holder, _, asker, sent, refused] = rows(true);
    let values = [
        (b"t/1", holder, old_holder),
        (b"t/2", asker, old_asker),
        (b"c/1", sent, old_sent),
        (b"c/2", refused, old_refused),
    ];
    let mut number = upgraded;
    for pair in values.chunks(2) {
        number = number.checked_add(1).expect("next fixture commit");
        let mut writes = vec![fixtures::header(number)];
        for (name, row, _) in pair {
            let bytes = codec::encode(row, &current.codec_limits, &current.names).expect("current row fits");
            writes.push(crate::Write::Put { key: name.as_slice().into(), value: bytes });
        }
        commit(&mut disk, &mut current, number, writes.into_boxed_slice());
    }
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    for (name, _, row) in values {
        let events =
            disk.request(&mut old, Request::Get { owner: OWNER, key: Get::Application(name.as_slice().into()) });
        let [Event::Got { row: Some(Row::Application { value, .. }), .. }] = events.as_ref() else {
            panic!("older registry read: {events:?}")
        };
        let expected = previous_bytes(&old, previous, &row);
        assert!(value == &expected, "older read leaves every other member unchanged for {name:?}");
    }
}
