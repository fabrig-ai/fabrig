use jig_domain_core::engine::store as engine_store;
use jig_domain_core::test_access;
use root::loads::{self, Limits, Loads, Request};
use skein_lib::{Queue, Token, Wall};
use temper_engine_domain::{self as root, Key, Range, Record, TurnRecord};
use temper_engine_domain_world::store::Store;

const LIMITS: Limits =
    Limits { read_bytes: 65_536, loads: 2, rows: 4, bytes: 1024, reply_bytes: 2048, transcript_bytes: 128 };

fn row(turn: u32, bytes: usize) -> Record {
    Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(TurnRecord {
        task: 1,
        attempt: 1,
        turn,
        spent: u64::from(turn),
        read: None,
        at: Wall::EPOCH,
        opens_window: false,
        transcript: vec![b'x'; bytes].into_boxed_slice(),
    })))
}

/// A window that ends while another page is coming gives up the engine load, not a root slot.
#[test]
fn an_abandoned_window_fences_its_continuation_before_reclaim() {
    use super::preparation::{parked_windows, transcript_in_flight};
    use temper_engine_domain_world::direct::{say_ask, window_reply};
    for abandon in [false, true] {
        let (mut driver, parked) = parked_windows(&[3]);
        let task = parked[0].0.task;
        driver.send(say_ask(driver.session(), task, 51));
        let load = transcript_in_flight(&mut driver, task);
        let mut pages: Vec<_> = driver.take_window_replies(load);
        assert_eq!(pages.len(), 2, "one held window spans two pages");
        assert!(matches!(
            &pages[0],
            root::Event::Store(root::StoreInput::Engine(engine_store::In::Loaded {
                result: engine_store::Answer::Rows(engine_store::Rows::Turns { more: true, .. }),
                ..
            }))
        ));
        driver.send(window_reply(Token::new(u64::MAX), engine_store::Answer::Failed(engine_store::Failure::Failed)));
        driver.send(pages.remove(0));
        assert!(
            test_access::core(driver.root.test_engine()).runs.transcript(task).is_some(),
            "foreign terminal cannot take the window"
        );
        if abandon {
            driver.send(say_ask(driver.session(), task, 52));
        }
        driver.send(pages.remove(0));
        driver.send(window_reply(load, engine_store::Answer::Failed(engine_store::Failure::Failed)));
        driver.pump();
        driver.fire_at(skein_lib::Duration::from_secs(2));
        driver.pump();
        assert_eq!(driver.last_assignment().task, task, "terminal or cancellation releases the preparation");
        assert_ne!(driver.last_assignment().attempt, parked[0].0.attempt);
        assert!(driver.root.quiescent(), "no load slot was leaked");
        assert_eq!(driver.windows.len(), if abandon { 2 } else { 1 });
        if abandon {
            assert_ne!(driver.windows[1].0, load, "the replacement has a fresh token");
        }
    }
}

fn ended_record(number: u64) -> Record {
    use temper_engine_domain_world::walking::{Settings, World};
    let mut world = World::new(Settings::calm(65));
    world.run();
    let mut record = world
        .store
        .rows
        .values()
        .find_map(|row| {
            if let Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Ended(record))) = row {
                Some(record.clone())
            } else {
                None
            }
        })
        .expect("story ended its task");
    record.number = number;
    Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Ended(record)))
}
fn census_range() -> Range {
    Range::Census(jig_domain_core::Census {
        results: Box::new([
            jig_domain_core::ReadResults { party: 8, after: 0 },
            jig_domain_core::ReadResults { party: 4, after: 0 },
        ]),
        questions: Box::new([]),
    })
}
fn result_key(party: u64, position: u64) -> Key {
    Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Result { party, position }))
}
#[test]
fn a_census_page_takes_repeated_owners_and_an_index_cursor() {
    let mut store = Store::new();
    for number in [5, 3] {
        let record = ended_record(number);
        store.seed(Box::new([record]), Box::new([]));
    }
    for (party, position, task) in [(8, 1, 5), (8, 2, 5), (8, 3, 3), (4, 1, 3)] {
        let record = Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Result(
            jig_domain_tasks::ResultRow { party, position, task },
        )));
        store.seed(Box::new([record]), Box::new([]));
    }
    let limits = Limits { bytes: 16_384, reply_bytes: 16_384, transcript_bytes: 16_384, ..LIMITS };
    let mut loads = Loads::new(&limits);
    let mut out = Queue::with_capacity(1);
    let owner = loads::begin(&mut loads, STARTUP, census_range(), None, 3, &mut out).expect("census admitted");
    out.pop();
    let (rows, next) = store.page(&census_range(), None, 3);
    assert_eq!(next, Some(result_key(8, 3)));
    loads::loaded(&mut loads, owner, rows, next, &mut out);
    let Some(Request::Loaded { rows, next, cut: None, .. }) = out.pop() else { panic!("census page") };
    assert_eq!(
        rows.iter().map(Record::key).collect::<Vec<_>>(),
        [5, 5, 3].map(|number| Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Ended(number))))
    );
    assert_eq!(next, Some(result_key(8, 3)));
    let (rows, next) = store.page(&census_range(), Some(&result_key(8, 3)), 3);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key(), Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Ended(3))));
    assert_eq!(next, None);
}

#[test]
fn a_forge_row_survives_the_real_store_byte_for_byte() {
    let (driver, _) = temper_engine_domain_world::direct::Driver::chat();
    let mut store = driver.store.fork();
    assert_eq!(store.page(&Range::Forge, None, 8).0.len(), 0, "a chat's store holds no forge row");
    let row = Record::Forge { row: Box::new(temper_engine_domain_forge::Stored::Landed { commit: [7; 32], task: 3 }) };
    store.seed(Box::new([row.clone()]), Box::new([]));
    let (rows, next) = store.page(&Range::Forge, None, 8);
    assert_eq!((rows.as_ref(), next), ([row].as_slice(), None));
}

fn ended_read_key(task: u64, party: u64) -> Key {
    Key::Core(jig_domain_core::Key::People(jig_domain_people::Key::EndedRead { task, party }))
}

#[test]
fn a_census_page_takes_an_ended_read_position_then_its_task() {
    let mut store = Store::new();
    let position = Record::Core(jig_domain_core::Record::People(jig_domain_people::Stored::EndedRead {
        task: 5,
        party: 8,
        through: 1,
    }));
    store.seed(
        Box::new([
            position.clone(),
            ended_record(5),
            Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Result(
                jig_domain_tasks::ResultRow { party: 8, position: 1, task: 5 },
            ))),
        ]),
        Box::new([]),
    );
    let limits = Limits { bytes: 16_384, reply_bytes: 16_384, transcript_bytes: 16_384, ..LIMITS };
    let mut loads = Loads::new(&limits);
    let mut out = Queue::with_capacity(1);
    let owner = loads::begin(&mut loads, STARTUP, census_range(), None, 2, &mut out).expect("census admitted");
    out.pop();
    let (rows, next) = store.page(&census_range(), None, 2);
    assert_eq!(rows, Box::new([position, ended_record(5)]) as Box<[Record]>);
    assert_eq!(next, Some(ended_read_key(5, 8)));
    loads::loaded(&mut loads, owner, rows.clone(), next.clone(), &mut out);
    assert_eq!(out.pop(), Some(Request::Loaded { waiter: STARTUP, rows, next: next.clone(), cut: None }));
    let (rows, next) = store.page(&census_range(), next.as_ref(), 2);
    assert_eq!(rows, Box::new([ended_record(5)]) as Box<[Record]>);
    assert_eq!(next, None);
}

#[test]
fn an_ended_conversation_query_joins_its_owner_and_read_position_after_restart() {
    use jig_domain_core::{self as core, reads};
    use jig_domain_tasks as tasks;
    const PARTY: u64 = 1;
    const TASK: u64 = 1;
    let mut store = Store::new();
    let owner = ended_record(TASK);
    let Record::Core(core::Record::Tasks(tasks::Stored::Ended(task))) = &owner else { panic!("ended fixture") };
    let index = core::Record::Tasks(tasks::Stored::EndedByParty(tasks::EndedByParty {
        party: PARTY,
        task: TASK,
        label: task.label,
        ended_at: task.ended_at.expect("ended time"),
    }));
    store.seed(Box::new([owner, Record::Core(index.clone())]), Box::new([]));
    store.crash(71);
    let loaded = store.read(Box::new(reads::Range {
        party: PARTY,
        scope: reads::Scope::Tasks {
            query: core::documents::TaskQuery {
                parts: skein_lib::List::with_capacity(0),
                project: None,
                requester: Some(tasks::Party::Person(PARTY)),
                root: None,
                parent: None,
                label: None,
                phase: None,
                executor: None,
                tracked: None,
                work_roots: false,
                order: core::documents::QueryOrder::Number,
            },
        },
        after: None,
        backwards: false,
        rows: 4,
        bytes: 65_536,
    }));
    let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) = loaded else {
        panic!("ended query page")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].value, index);
    assert_eq!(rows[0].owner.as_ref().map(|owner| owner.number), Some(TASK));
    assert_eq!(next, None);
}

// The diagnosis's unanswered question identity, already written in tasks v9.
const QUESTION_TASK: u64 = 6;
const QUESTION_LINE: u64 = 13;
const RESULT_PARTY: u64 = 1;
const QUESTION_PAGE: u32 = 1; // One exact question activity row.
fn question_census() -> Range {
    Range::Census(jig_domain_core::Census {
        questions: Box::new([(QUESTION_TASK, QUESTION_LINE)]),
        results: Box::new([jig_domain_core::ReadResults { party: RESULT_PARTY, after: 0 }]),
    })
}

fn question_activity(task: u64, position: u64) -> Record {
    use jig_domain_tasks as tasks;
    Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine {
        task,
        position,
        at: Wall::EPOCH,
        line: tasks::Line::Words {
            message: 1,
            by: tasks::Party::Task(7),
            kind: tasks::MessageKind::Question,
            words: b"ship?".as_slice().into(),
        },
    })))
}

/// The real store gives a restarted census its named question activity back; the loads seam's admission of it
/// is a unit test of the store crate.
#[test]
fn a_census_restores_a_preexisting_question_activity() {
    let record = question_activity(QUESTION_TASK, QUESTION_LINE);
    let mut store = Store::new();
    store.seed(Box::new([record.clone()]), Box::new([]));
    store.crash(71);
    let (rows, next) = store.page(&question_census(), None, QUESTION_PAGE);
    assert_eq!((rows.as_ref(), next), ([record].as_slice(), None));
}

#[test]
fn real_writer_store_walk_rejects_wrong_family_duplicates_order_and_cursor_mutations() {
    use temper_engine_domain_world::store::page_rules;
    let (mut driver, _) = temper_engine_domain_world::direct::Driver::chat();
    let range = Range::Core(root::CoreRange::Tasks);
    let (rows, next) = driver.store.page(&range, None, 4);
    assert!(!rows.is_empty());
    page_rules(&range, None, &rows, next.as_ref()).expect("valid bounded fixture");
    assert!(page_rules(&range, None, &[row(1, 0)], None).is_err());
    let duplicate = vec![rows[0].clone(), rows[0].clone()];
    assert!(page_rules(&range, None, &duplicate, None).is_err());
    assert!(page_rules(&range, Some(&rows[0].key()), &rows[..1], None).is_err());
}

const STARTUP: Token = Token::new(u64::MAX);

#[test]
fn a_census_missing_owner_is_a_typed_link_on_open_and_after_crash() {
    use jig_domain_core as core;
    use jig_domain_tasks as tasks;
    let mut store = Store::new();
    store.seed(
        Box::new([Record::Core(core::Record::Tasks(tasks::Stored::Result(tasks::ResultRow {
            party: 8,
            position: 1,
            task: 5,
        })))]),
        Box::new([]),
    );
    for crash in [false, true] {
        if crash {
            store.crash(91);
        }
        let (rows, next) = store.page(&census_range(), None, 3);
        assert!(rows.is_empty());
        assert_eq!(next, None);
        let owner = Token::new(81);
        let links = store.take_missing(owner);
        let [root::StoreInput::MissingLink { owner: found, record, target }] = links.as_slice() else {
            panic!("one typed missing owner");
        };
        assert_eq!(*found, owner);
        assert_eq!(*record, core::Key::Tasks(tasks::Key::Result { party: 8, position: 1 }));
        assert_eq!(*target, core::Key::Tasks(tasks::Key::Ended(5)));
        assert!(store.take_missing(owner).is_empty(), "one handoff per missing owner");
    }
}

#[test]
fn paged_walks_repeat_on_open_and_after_crash() {
    use jig_domain_core as core;
    use jig_domain_core::settings as s;
    use jig_domain_people as people;
    let model = s::CatalogueModel {
        first_read: None,
        number: 1,
        model: temper_engine_domain_world::walking::charter().policy.model,
        shown: None,
        description: None,
        picker: true,
        withdrawn: false,
        source: s::ModelSource::Stock,
        estimated: false,
    };
    let settings = [
        s::Record::Application {
            setting: s::Setting::Application { kind: 1, scope: 0, number: 1 },
            state: s::application::State { follows: s::application::Follows::Default, size: 0, charters: Box::new([]) },
        },
        s::Record::Changed {
            setting: s::Setting::Model(1),
            changed: s::Changed { value: Some(s::Value::Model(Box::new(model))), revision: 1 },
        },
        // Keep the model page nonterminal so startup checks its continuation against the application's.
        s::Record::Extent { oldest: 1, keys: 2 },
    ]
    .map(|record| Record::Core(core::Record::Core(core::CoreRecord::Settings(record))));
    let cases = [
        (
            vec![
                Record::Core(core::Record::People(people::Stored::ReadResults { party: 1, through: 2 })),
                Record::Core(core::Record::People(people::Stored::ReadResults { party: 2, through: 3 })),
            ],
            vec![Range::Core(root::CoreRange::People), Range::Core(root::CoreRange::Sweep)],
        ),
        (settings.into(), vec![Range::Core(root::CoreRange::Settings)]),
    ];
    let limits = Limits { bytes: 16_384, reply_bytes: 16_384, transcript_bytes: 16_384, ..LIMITS };
    for (records, ranges) in cases {
        let mut store = Store::new();
        store.seed(records.clone().into_boxed_slice(), Box::new([]));
        for crash in [false, true] {
            if crash {
                store.crash(91);
            }
            for range in &ranges {
                let mut loads = Loads::new(&limits);
                let mut out = Queue::with_capacity(1);
                let mut after = None;
                for (index, record) in records.iter().enumerate() {
                    let owner = loads::begin(&mut loads, STARTUP, range.clone(), after.clone(), 1, &mut out)
                        .expect("startup page admitted");
                    assert_eq!(
                        out.pop(),
                        Some(Request::Load {
                            owner,
                            range: range.clone(),
                            after: after.clone(),
                            most: 1,
                            bytes: limits.reply_bytes,
                        })
                    );
                    let (rows, next) = store.page(range, after.as_ref(), 1);
                    assert_eq!(rows.as_ref(), std::slice::from_ref(record));
                    assert_eq!(next, if index + 1 == records.len() { None } else { Some(record.key()) });
                    loads::loaded(&mut loads, owner, rows.clone(), next.clone(), &mut out);
                    assert_eq!(
                        temper_engine_domain_world::store::page_rules(range, after.as_ref(), &rows, next.as_ref()),
                        Ok(())
                    );
                    assert_eq!(
                        out.pop(),
                        Some(Request::Loaded { waiter: STARTUP, rows, next: next.clone(), cut: None })
                    );
                    assert!(out.is_empty());
                    assert!(store.take_missing(owner).is_empty());
                    loads::reclaim(&mut loads);
                    after = next;
                }
                assert_eq!(after, None);
            }
        }
    }
}
