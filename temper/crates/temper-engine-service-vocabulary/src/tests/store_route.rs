use super::fixtures;
use crate::store::route::{self, CommitStop, LoadKind, LoadRefusal, LoadTable, LoadWhy, RouteStop, Up};
use ::core::mem::size_of;
use jig_domain_core as core;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::{fleet, notes, people, tasks, test_access};
use jig_protocol_store as store;
use skein_lib::{Queue, Token};
use smith_transcript::Record;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

fn load(range: engine::Range, after: Option<engine::Key>, most: u32, bytes: u32) -> engine::StoreRequest {
    engine::StoreRequest::Load { owner: fixtures::OWNER, range, after, most, bytes }
}

#[test]
fn a_frame_refusal_routes_one_named_terminal_with_all_bounds() {
    let mut routes = fixtures::routes();
    let mut out = Queue::with_capacity(2);
    route::up(&mut routes, store::Event::FrameTooLarge { number: 7, task: 11, bytes: 79, limit: 78 }, &mut out);
    let Some(Up::FrameTooLarge { number: 7, task: 11, bytes: 79, limit: 78 }) = out.pop() else {
        panic!("named terminal preserves commit, task and full-frame bounds");
    };
    assert!(out.is_empty(), "no duplicate generic uncommitted terminal");
}
#[test]
fn a_failed_commit_routes_the_stores_cause_whole() {
    let mut routes = fixtures::routes();
    route::down(&mut routes, engine::StoreRequest::Commit { number: 9, writes: Box::new([]) }).unwrap();
    let why = store::CommitFailure::Refused(skein_kv::Refusal::Full(skein_kv::Exhausted::Budget {
        used: 100,
        budget: 110,
        projected: 120,
    }));
    let mut out = Queue::uncapped();
    route::up(&mut routes, store::Event::Failed { number: 7, why }, &mut out);
    failed_commit(&mut out, 7, CommitStop::Store(why));
}

#[test]
fn open_and_secrets_refusals_name_their_route_stop_and_last_routed_commit() {
    for (event, why) in [
        (store::Event::OpenRefused { owner: fixtures::OWNER, why: store::OpenRefusal::Failed }, RouteStop::Open),
        (store::Event::SecretsNotReady { owner: fixtures::OWNER }, RouteStop::Secrets),
    ] {
        let mut routes = fixtures::routes();
        route::down(&mut routes, engine::StoreRequest::Commit { number: 7, writes: Box::new([]) }).unwrap();
        route::down(&mut routes, engine::StoreRequest::Commit { number: 9, writes: Box::new([]) }).unwrap();
        let mut out = Queue::uncapped();
        route::up(&mut routes, event, &mut out);
        failed_commit(&mut out, 9, CommitStop::Route(why));
    }
}

#[test]
fn a_page_past_the_start_that_cannot_be_cut_names_page_and_the_last_commit() {
    let mut routes = fixtures::routes();
    route::down(&mut routes, engine::StoreRequest::Commit { number: 9, writes: Box::new([]) }).unwrap();
    let Ok(store::Request::Transcript { owner, .. }) = route::down(
        &mut routes,
        load(engine::Range::Core(engine::CoreRange::Turns { task: 7, attempt: 1 }), None, 1, 1),
    ) else {
        panic!("archive load")
    };
    let mut out = Queue::uncapped();
    route::up(
        &mut routes,
        store::Event::Turns { owner, turns: Box::new([window_turn(1, 0)]), next: None, cut: None },
        &mut out,
    );
    failed_commit(&mut out, 9, CommitStop::Route(RouteStop::Page));
    assert!(routes.idle());
}

#[test]
fn a_filtered_load_that_repeats_its_cursor_names_cursor_and_the_last_commit() {
    let mut routes = fixtures::routes();
    route::down(&mut routes, engine::StoreRequest::Commit { number: 9, writes: Box::new([]) }).unwrap();
    let Ok(store::Request::Load { owner, .. }) = route::down(
        &mut routes,
        load(engine::Range::History(forge::HistoryRange::Events { project: 3 }), None, 1, 4096),
    ) else {
        panic!("history load")
    };
    let next = store::Cursor { interval: 0, after: Box::new([1]) };
    let mut out = Queue::uncapped();
    route::up(&mut routes, store::Event::Loaded { owner, rows: Box::new([]), next: Some(next.clone()) }, &mut out);
    let Some(Up::Ask(store::Request::Load { owner: continued, after: Some(after), .. })) = out.pop() else {
        panic!("the first empty page continues")
    };
    assert_eq!(continued, owner);
    assert_eq!(after, next);
    assert!(out.is_empty());
    route::up(&mut routes, store::Event::Loaded { owner, rows: Box::new([]), next: Some(next) }, &mut out);
    failed_commit(&mut out, 9, CommitStop::Route(RouteStop::Cursor));
    assert!(routes.idle());
}

fn failed_commit(out: &mut Queue<Up>, expected_number: u64, expected_why: CommitStop) {
    let Some(Up::Failed { number, why }) = out.pop() else { panic!("named failed commit") };
    assert_eq!(number, expected_number);
    assert_eq!(why, expected_why);
    assert!(out.is_empty(), "no duplicate generic Uncommitted terminal");
}

fn forge_row(commit: u8) -> store::Row {
    let row = forge::Stored::Landed { commit: [commit; 32], task: 3 };
    store::Row::Application {
        key: temper_protocol_store::keys::encode(&forge::Key::Landed([commit; 32]), u32::MAX).unwrap(),
        value: temper_protocol_store::records::encode(&row),
    }
}
fn page(out: &mut Queue<Up>) -> (Token, Box<[engine::Record]>, Option<engine::Key>) {
    let Some(Up::Root(event)) = out.pop() else { panic!("one root event") };
    let engine::Event::Store(engine::StoreInput::Loaded { owner, rows, next, .. }) = *event else { panic!("loaded") };
    (owner, rows, next)
}

#[test]
fn each_root_range_asks_the_store_as_the_table_maps_it() {
    let ranges = [
        engine::Range::Core(engine::CoreRange::Deployment),
        engine::Range::Core(engine::CoreRange::People),
        engine::Range::Core(engine::CoreRange::Tasks),
        engine::Range::Core(engine::CoreRange::Calls),
        engine::Range::Core(engine::CoreRange::RunProofs),
        engine::Range::Census(core::Census { results: Box::new([]), questions: Box::new([]) }),
        engine::Range::Forge,
        engine::Range::Core(engine::CoreRange::TaskResult { task: 7 }),
        engine::Range::Core(engine::CoreRange::Turns { task: 7, attempt: 2 }),
        engine::Range::Core(engine::CoreRange::ApplicationNotes(notes::Range::Entry { name: 5 })),
    ];
    for (index, range) in ranges.into_iter().enumerate() {
        let request = route::down(&mut fixtures::routes(), load(range, None, 4, 4096)).unwrap();
        check_range(index, request);
    }
}
fn check_range(index: usize, request: store::Request) {
    match index {
        0..=5 => {
            let store::Request::Restore {
                range: store::Restore::Jig(ranges), after: None, rows: 4, bytes: 4096, ..
            } = request
            else {
                panic!("jig row {index}")
            };
            let expected = [
                core::RestoreRange::Deployment,
                core::RestoreRange::People,
                core::RestoreRange::Tasks,
                core::RestoreRange::Core,
                core::RestoreRange::Core,
                core::RestoreRange::Census(core::Census { results: Box::new([]), questions: Box::new([]) }),
            ];
            if index == 2 {
                assert_eq!(ranges.as_ref(), [core::RestoreRange::Core, core::RestoreRange::Tasks]);
            } else {
                assert_eq!(ranges.as_ref(), [expected[index].clone()], "{index}");
            }
        }
        6 => {
            let store::Request::Restore { range: store::Restore::Application(ranges), .. } = request else {
                panic!("application")
            };
            assert_eq!(ranges.as_ref(), [skein_kv::Range { start: Box::new([]), end: Some(Box::new([128])) }]);
        }
        7 => {
            let store::Request::Get { key: store::Get::Jig(key), .. } = request else { panic!("retained row get") };
            assert_eq!(key, core::Key::Tasks(tasks::Key::Ended(7)));
        }
        8 => {
            let store::Request::Transcript { read, rows: 4, bytes: 4096, .. } = request else { panic!("transcript") };
            assert_eq!(read, store::TranscriptRead::Page { task: 7, backwards: false, after: None });
        }
        9 => {
            let store::Request::Load {
                range: store::Load::Notes(notes::Range::Entry { name: 5 }),
                after: None,
                rows: 4,
                bytes: 4096,
                ..
            } = request
            else {
                panic!("notes")
            };
        }
        _ => panic!("unknown table row"),
    }
}

#[test]
fn a_forge_commit_puts_its_encoded_key_and_row() {
    let mut routes = fixtures::routes();
    let row = forge::Stored::Landed { commit: [9; 32], task: 3 };
    let request = engine::StoreRequest::Commit {
        number: 7,
        writes: Box::new([
            engine::Write::Save(engine::Record::Forge { row: Box::new(row) }),
            engine::Write::Erase(engine::Key::Forge(forge::Key::Landed([8; 32]))),
        ]),
    };
    let Ok(store::Request::Commit { number: 7, writes }) = route::down(&mut routes, request) else { panic!("commit") };
    let store::Write::Put { key, value } = &writes[0] else { panic!("put") };
    let store::Row::Application { key: expected_key, value: expected_value } = forge_row(9) else { panic!("fixture") };
    assert_eq!(key, &expected_key);
    assert_eq!(value, &expected_value);
    let store::Write::Remove { key } = &writes[1] else { panic!("remove") };
    assert_eq!(key, &temper_protocol_store::keys::encode(&forge::Key::Landed([8; 32]), u32::MAX).unwrap());
}

#[test]
fn a_forge_page_reaches_the_root_decoded_with_its_last_key() {
    let mut routes = fixtures::routes();
    let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(engine::Range::Forge, None, 4, 4096))
    else {
        panic!("restore")
    };
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(Box::new([forge_row(9)])),
            next: Some(store::Cursor {
                interval: 0,
                after: store::keys::application(
                    &temper_protocol_store::keys::encode(&forge::Key::Landed([9; 32]), u32::MAX).unwrap(),
                    u32::MAX,
                )
                .unwrap(),
            }),
        },
        &mut out,
    );
    let (root, rows, next) = page(&mut out);
    assert_eq!(root, fixtures::OWNER);
    assert_eq!(
        rows.as_ref(),
        [engine::Record::Forge { row: Box::new(forge::Stored::Landed { commit: [9; 32], task: 3 }) }]
    );
    assert_eq!(next, Some(engine::Key::Forge(forge::Key::Landed([9; 32]))));
    assert!(routes.idle());
}

#[test]
fn a_continued_forge_load_asks_from_its_tagged_cursor() {
    let last = forge::Key::Landed([9; 32]);
    let Ok(store::Request::Restore {
        range: store::Restore::Application(intervals), after: Some(cursor), rows: 4, ..
    }) = route::down(
        &mut fixtures::routes(),
        load(engine::Range::Forge, Some(engine::Key::Forge(last.clone())), 4, 4096),
    )
    else {
        panic!("forge restore")
    };
    assert_eq!(intervals.as_ref(), [temper_protocol_store::interval()]);
    let relative = temper_protocol_store::keys::encode(&last, u32::MAX).unwrap();
    let tagged = store::keys::application(&relative, u32::MAX).unwrap();
    assert_eq!(cursor, store::Cursor { interval: 0, after: tagged });
}

#[test]
fn startup_row_and_byte_cuts_fail_the_original_load_before_delivering_any_prefix() {
    let one_row = u32::try_from(size_of::<engine::Record>()).unwrap();
    for (most, bytes) in [(1, 8192), (4, one_row), (4, one_row - 1)] {
        let mut routes = fixtures::routes();
        let Ok(store::Request::Restore { owner, .. }) =
            route::down(&mut routes, load(engine::Range::Forge, None, most, bytes))
        else {
            panic!("restore")
        };
        let mut out = Queue::with_capacity(2);
        route::up(
            &mut routes,
            store::Event::Page { owner, items: items(Box::new([forge_row(8), forge_row(9)])), next: None },
            &mut out,
        );
        failed_load(&mut routes, owner, &mut out);
    }
}

#[test]
fn a_corrupt_store_answer_fails_its_original_load_once() {
    let mut routes = fixtures::routes();
    let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(engine::Range::Forge, None, 4, 4096))
    else {
        panic!("restore")
    };
    assert_ne!(owner, fixtures::OWNER, "store tokens differ from root owners");
    let mut out = Queue::with_capacity(2);
    route::up(&mut routes, store::Event::PageRefused { owner, failure: refused_page() }, &mut out);
    assert_eq!(routes.page_failure(), Some(&refused_page()));
    failed_load(&mut routes, owner, &mut out);
}

#[test]
fn a_row_that_does_not_decode_fails_its_original_load_once() {
    let rows = [
        store::Row::Application {
            key: temper_protocol_store::keys::encode(&forge::Key::Flight { task: 3, entry: 8 }, u32::MAX).unwrap(),
            value: Box::new([255]),
        },
        store::Row::Application {
            key: temper_protocol_store::keys::encode(&forge::Key::Landed([8; 32]), u32::MAX).unwrap(),
            value: temper_protocol_store::records::encode(&forge::Stored::Landed { commit: [9; 32], task: 3 }),
        },
    ];
    for (row, family) in rows.into_iter().zip([(21, "Flight"), (9, "Landed")]) {
        let store::Row::Application { key, .. } = &row else { panic!("application row") };
        let expected = crate::UnreadableRow { key: key.clone(), lowered: None };
        let mut routes = fixtures::routes();
        route::down(&mut routes, engine::StoreRequest::Commit { number: 7, writes: Box::new([]) }).unwrap();
        let Ok(store::Request::Restore { owner, .. }) =
            route::down(&mut routes, load(engine::Range::Forge, None, 4, 4096))
        else {
            panic!("restore")
        };
        assert_ne!(owner, fixtures::OWNER, "store tokens differ from root owners");
        let mut out = Queue::with_capacity(2);
        route::up(
            &mut routes,
            store::Event::Page { owner, items: items(Box::new([forge_row(7), row])), next: None },
            &mut out,
        );
        assert_eq!(routes.row_failure(), Some(&expected));
        assert_eq!(routes.row_failure().unwrap().family(), Some(family));
        failed_load(&mut routes, owner, &mut out);
        assert_eq!(routes.row_failure(), Some(&expected), "late answers cannot replace the refused row");
    }
}

#[test]
fn a_lowered_forge_codec_cause_survives_the_page_route() {
    let (mut root, _, _) = fixtures::store_limits();
    let stock = temper_protocol_store::bounds(&root.forge, root.tasks.spec_bytes).unwrap();
    root.forge.client.op_bytes = 200;
    let bounds = temper_protocol_store::bounds(&root.forge, root.tasks.spec_bytes).unwrap().with_stock(&stock);
    let mut routes = route::Routes::new(
        &root,
        bounds,
        skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).unwrap(),
    );
    let row = forge::Stored::Release(forge::ReleaseRow {
        task: 1,
        room: None,
        root: 2,
        ending: forge::ReleaseEnding::Cancelled,
        close_pull: None,
        comment: Some(Box::new([b'x'; 300])),
        pending: None,
        failed: false,
        effects_settled: true,
        releasing: true,
    });
    let key = temper_protocol_store::keys::encode(&forge::stored_key(&row), u32::MAX).unwrap();
    let value = temper_protocol_store::records::encode(&row);
    let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(engine::Range::Forge, None, 4, 4096))
    else {
        panic!("restore")
    };
    let mut out = Queue::uncapped();
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(Box::new([store::Row::Application { key: key.clone(), value }])),
            next: None,
        },
        &mut out,
    );
    assert_eq!(
        routes.row_failure(),
        Some(&crate::UnreadableRow {
            key,
            lowered: Some(store::codec::Lowered { name: b"forge.client.op_bytes", configured: 200, held: 300 }),
        })
    );
    failed_load(&mut routes, owner, &mut out);
}

fn failed_load(routes: &mut route::Routes, owner: Token, out: &mut Queue<Up>) {
    let Some(Up::Root(event)) = out.pop() else { panic!("failed load terminal") };
    let engine::Event::Store(engine::StoreInput::Unloaded { owner: root }) = *event else {
        panic!("failed load terminal: {event:?}")
    };
    assert_eq!(root, fixtures::OWNER);
    assert!(out.is_empty(), "one terminal, without a generic uncommitted event");
    assert!(routes.idle(), "failed load retired");
    route::up(routes, store::Event::PageRefused { owner, failure: refused_page() }, out);
    route::up(routes, store::Event::Unread { owner }, out);
    route::up(routes, store::Event::Page { owner, items: items(Box::new([forge_row(8)])), next: None }, out);
    assert!(out.is_empty(), "late load answers have no owner or duplicate terminal");
    assert!(routes.idle());
}

fn call_row() -> core::Record {
    core::Record::Core(core::CoreRecord::Call(core::CallRecord {
        key: core::CallKey { task: 1, attempt: 1, completion: 1, position: 1 },
        part: core::CallPart::Unavailable,
        settled: None,
    }))
}

#[test]
fn account_continuations_stay_in_jigs_restore_interval() {
    use jig_domain_accounts::Key;
    for (key, interval) in [
        (Key::Issued { number: 2 }, 0),
        (Key::Next, 1),
        (Key::Account { number: 3 }, 1),
        (Key::Source { account: 1, number: 0 }, 1),
        (Key::Source { account: 3, number: 2 }, 1),
    ] {
        let key = core::Key::Accounts(key);
        let Ok(store::Request::Restore { after: Some(cursor), .. }) = route::down(
            &mut fixtures::routes(),
            load(engine::Range::Core(engine::CoreRange::Accounts), Some(engine::Key::Core(key.clone())), 2, 8192),
        ) else {
            panic!("account continuation")
        };
        assert_eq!(cursor.interval, interval, "{key:?}");
        assert_eq!(store::keys::decode(&cursor.after), Some(key));
    }
}

#[test]
fn people_and_task_continuations_cross_into_jigs_later_interval() {
    use people::{ActKey, Key as People, RequestKey};
    use tasks::Key as Tasks;
    // The same two-row, 8 KiB page as the account continuation fixture above.
    const PAGE_ROWS: u32 = 2;
    const PAGE_BYTES: u32 = 8192;
    for (range, keys, intervals) in [
        (
            engine::CoreRange::People,
            [
                core::Key::People(People::Answer(RequestKey { person: 1, key: [255; 16] })),
                core::Key::People(People::Acted(ActKey { connector: 1, key: [0; 16] })),
            ],
            [0, 1], // Ordinary people rows, then acted rows (tag 8).
        ),
        (
            engine::CoreRange::Tasks,
            [core::Key::Tasks(Tasks::Live(1)), core::Key::Tasks(Tasks::PlacedHold(1))],
            [2, 3], // Core's projections and parts, then live tasks and placed holds (tag 21).
        ),
    ] {
        let mut routes = fixtures::routes();
        for (key, interval) in keys.into_iter().zip(intervals) {
            let Ok(store::Request::Restore { range: store::Restore::Jig(ranges), after: Some(cursor), .. }) =
                route::down(
                    &mut routes,
                    load(
                        engine::Range::Core(range.clone()),
                        Some(engine::Key::Core(key.clone())),
                        PAGE_ROWS,
                        PAGE_BYTES,
                    ),
                )
            else {
                panic!("core continuation");
            };
            let bytes = store::keys::encode(&key, u32::MAX).expect("bounded fixture key");
            assert_eq!(Some(cursor.clone()), store::intervals::cursor(&ranges, &bytes));
            assert_eq!(cursor.interval, interval, "{range:?}, {key:?}");
        }
    }
}

#[test]
fn a_task_page_keeps_projections_then_live_tasks_and_drops_calls() {
    let projection = projection_row();
    let task = core::Record::Tasks(tasks::Stored::Live(Box::new(fixtures::task_record(1))));
    let mut routes = fixtures::routes();
    let Ok(store::Request::Restore { owner, .. }) =
        route::down(&mut routes, load(engine::Range::Core(engine::CoreRange::Tasks), None, 4, 8192))
    else {
        panic!("tasks")
    };
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(Box::new([
                store::Row::Jig(projection.clone()),
                store::Row::Jig(call_row()),
                store::Row::Jig(task.clone()),
            ])),
            next: None,
        },
        &mut out,
    );
    let (_, rows, next) = page(&mut out);
    assert_eq!(rows.as_ref(), [engine::Record::Core(projection), engine::Record::Core(task)]);
    assert_eq!(next, None);
    let after = engine::Key::Core(core::Key::Tasks(tasks::Key::Live(1)));
    let Ok(store::Request::Restore { after: Some(cursor), .. }) =
        route::down(&mut routes, load(engine::Range::Core(engine::CoreRange::Tasks), Some(after), 4, 8192))
    else {
        panic!("task continuation")
    };
    assert_eq!(cursor.interval, 2);
}

#[test]
fn a_filtered_page_that_keeps_nothing_asks_again_from_jigs_cursor() {
    let mut routes = fixtures::routes();
    let Ok(store::Request::Restore { owner, .. }) =
        route::down(&mut routes, load(engine::Range::Core(engine::CoreRange::RunProofs), None, 4, 8192))
    else {
        panic!("proofs")
    };
    let cursor = store::Cursor { interval: 0, after: store::keys::encode(&call_row().key(), u32::MAX).unwrap() };
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page { owner, items: items(Box::new([store::Row::Jig(call_row())])), next: Some(cursor.clone()) },
        &mut out,
    );
    let Some(Up::Ask(store::Request::Restore { owner: continued, after, rows: 4, bytes: 8192, .. })) = out.pop() else {
        panic!("continue filtered page")
    };
    assert_eq!(continued, owner);
    assert_eq!(after, Some(cursor));
    assert!(out.is_empty());
    assert!(!routes.idle());
    route::up(&mut routes, store::Event::Page { owner, items: items(Box::new([])), next: None }, &mut out);
    let (_, rows, next) = page(&mut out);
    assert!(rows.is_empty());
    assert_eq!(next, None);
    assert!(routes.idle());
}

#[test]
fn a_census_cursor_is_its_index_rows_key_and_interval() {
    let census = core::Census {
        results: Box::new([core::ReadResults { party: 4, after: 0 }, core::ReadResults { party: 8, after: 0 }]),
        questions: Box::new([]),
    };
    let index = core::Key::Tasks(tasks::Key::Result { party: 8, position: 2 });
    let mut routes = fixtures::routes();
    let Ok(store::Request::Restore { owner, after: Some(cursor), .. }) =
        route::down(&mut routes, load(engine::Range::Census(census), Some(engine::Key::Core(index.clone())), 4, 8192))
    else {
        panic!("census continuation")
    };
    assert_eq!(cursor.interval, 2);
    assert_eq!(cursor.after, store::keys::encode(&index, u32::MAX).unwrap());
    let rows = Box::new([ended_row(5), ended_row(5), ended_row(3)]);
    let last = core::Key::Tasks(tasks::Key::Result { party: 8, position: 5 });
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(rows),
            next: Some(store::Cursor { interval: 2, after: store::keys::encode(&last, u32::MAX).unwrap() }),
        },
        &mut out,
    );
    let (_, rows, next) = page(&mut out);
    assert_eq!(rows.len(), 3);
    for (row, number) in rows.iter().zip([5, 5, 3]) {
        assert_eq!(row.key(), engine::Key::Core(core::Key::Tasks(tasks::Key::Ended(number))));
    }
    assert_eq!(next, Some(engine::Key::Core(last)));
}

fn ended_row(number: u64) -> store::Row {
    store::Row::Jig(core::Record::Tasks(tasks::Stored::Ended(Box::new(fixtures::task_record(number)))))
}

fn projection_row() -> core::Record {
    core::Record::Core(core::CoreRecord::Projection(core::ProjectionRecord::TaskHot {
        goal: 1,
        task: core::ProjectionTaskHot {
            number: 1,
            requester: tasks::Party::Deployment { project: 1 },
            phase: tasks::Phase::Waiting,
        },
    }))
}

const TASK: u64 = 7;
const PROPOSAL: u64 = 19;
const REVISION: u64 = 3;
const LOAD_OUTPUTS: u32 = 2;

struct DecidedRows {
    live: Option<tasks::TaskRecord>,
    history: Option<core::Record>,
    expected: Box<[core::Record]>,
}
#[test]
fn a_task_proposal_load_follows_the_live_owners_history_pointer() {
    let history = fixtures::withdrawn_history(TASK, PROPOSAL);
    assert_decided_load(DecidedRows {
        live: Some(proposal_owner()),
        history: Some(history.clone()),
        expected: Box::new([history]),
    });
}
#[test]
fn a_task_proposal_load_without_its_owner_is_empty() {
    assert_decided_load(DecidedRows {
        live: None,
        history: Some(fixtures::withdrawn_history(TASK, PROPOSAL)),
        expected: Box::new([]),
    });
}
#[test]
fn a_task_proposal_load_without_its_pointer_is_empty() {
    assert_decided_load(DecidedRows {
        live: Some(fixtures::task_record(TASK)),
        history: Some(fixtures::withdrawn_history(TASK, PROPOSAL)),
        expected: Box::new([]),
    });
}
#[test]
fn a_task_proposal_load_without_its_history_is_empty() {
    assert_decided_load(DecidedRows { live: Some(proposal_owner()), history: None, expected: Box::new([]) });
}
fn proposal_owner() -> tasks::TaskRecord {
    let mut live = fixtures::task_record(TASK);
    live.proposal_rows = Box::new([tasks::ProposalRow { proposal: PROPOSAL, revision: REVISION }]);
    live
}
#[test]
fn shared_read_room_fits_both_senders_at_once() {
    let (limits, _, _) = fixtures::store_limits();
    assert_eq!(limits.loads.loads, 2, "stock root load slots");
    // Four engine reads (including erasure's room) and two joined part reads.
    for order in [
        [false, false, false, false, true, true],
        [true, true, false, false, false, false],
        [false, true, false, true, false, false],
    ] {
        let mut routes = fixtures::routes();
        let mut issued = skein_lib::List::with_capacity(6);
        for (number, parts) in (91_u64..).zip(order) {
            let reader = Token::new(number);
            let owner = issue_read(&mut routes, reader, parts);
            issued.push((owner, reader, parts)).expect("six reads");
        }
        let mut out = Queue::with_capacity(1);
        for &(owner, reader, parts) in &issued {
            route::up(&mut routes, store::Event::Read { owner, result: empty_read() }, &mut out);
            let result = read_answer(&mut out, reader, parts);
            let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }) = result else {
                panic!("empty read result, got {result:?}");
            };
            assert!(rows.is_empty());
            assert!(out.is_empty());
        }
        assert!(routes.idle());
    }
}

#[test]
fn a_failed_read_answers_its_reader_once_and_frees_room() {
    use engine_store::{Answer, Failure};
    for parts in [false, true] {
        for failure in 0_u8..3 {
            let mut routes = fixtures::routes();
            let reader = Token::new(91);
            let owner = issue_read(&mut routes, reader, parts);
            for (number, other_parts) in (92_u64..).zip([false, false, false, true, !parts]) {
                issue_read(&mut routes, Token::new(number), other_parts);
            }
            let next_reader = Token::new(97);
            assert!(route::down(&mut routes, read_request(next_reader, parts)).is_err(), "read room full");
            let event = if failure == 0 {
                store::Event::Corrupt { owner }
            } else if failure == 1 {
                store::Event::Unread { owner }
            } else {
                store::Event::WindowFailed { owner }
            };
            let mut out = Queue::with_capacity(1);
            route::up(&mut routes, event, &mut out);
            let result = read_answer(&mut out, reader, parts);
            let Answer::Failed(Failure::Failed) = result else { panic!("read failure, got {result:?}") };
            let next = issue_read(&mut routes, next_reader, parts);
            route::up(&mut routes, store::Event::Read { owner, result: empty_read() }, &mut out);
            assert!(out.is_empty(), "late terminal for the failed read");
            route::up(&mut routes, store::Event::Read { owner: next, result: empty_read() }, &mut out);
            let result = read_answer(&mut out, next_reader, parts);
            let Answer::Rows(engine_store::Rows::Read { rows, next: None }) = result else {
                panic!("empty replacement read result, got {result:?}");
            };
            assert!(rows.is_empty());
            assert!(out.is_empty());
        }
    }
}

#[test]
fn a_full_read_room_answers_busy_to_the_engine_or_the_part_waiter() {
    let mut routes = fixtures::routes();
    for (number, parts) in (91_u64..).zip([false, false, false, false, true, true]) {
        issue_read(&mut routes, Token::new(number), parts);
    }
    let mut out = Queue::with_capacity(1);
    for (reader, parts, kind) in [(97, false, LoadKind::Read), (98, true, LoadKind::PartRead)] {
        let load = Token::new(reader);
        let (answer, note) = route::down(&mut routes, read_request(load, parts)).unwrap_err().answer();
        out.push(answer);
        let engine_store::Answer::Failed(engine_store::Failure::Busy) = read_answer(&mut out, load, parts) else {
            panic!("a saturated read route answers Busy");
        };
        assert_eq!(
            note,
            Some(LoadRefusal {
                kind,
                load,
                task: Some(7),
                why: LoadWhy::Full { table: LoadTable::Read, held: 6, room: 6 },
            })
        );
    }
}

fn read_request(reader: Token, parts: bool) -> engine::StoreRequest {
    let range = Box::new(core::reads::Range {
        party: 1,
        scope: core::reads::Scope::Task { task: 7 },
        after: None,
        backwards: false,
        rows: 1,
        bytes: 4096,
    });
    if parts {
        engine::StoreRequest::PartRead { waiter: reader, range }
    } else {
        engine::StoreRequest::Engine(engine_store::Out::Load { load: reader, range: engine_store::Range::Read(range) })
    }
}

fn issue_read(routes: &mut route::Routes, reader: Token, parts: bool) -> Token {
    let Ok(store::Request::Read { owner, .. }) = route::down(routes, read_request(reader, parts)) else {
        panic!("room for read {reader:?} (joined part: {parts})");
    };
    owner
}

fn empty_read() -> engine_store::Answer {
    engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: None })
}

fn read_answer(out: &mut Queue<Up>, reader: Token, parts: bool) -> engine_store::Answer {
    let Some(Up::Root(event)) = out.pop() else { panic!("one read terminal") };
    if parts {
        let engine::Event::Store(engine::StoreInput::PartLoaded { waiter, result }) = *event else {
            panic!("joined part read terminal, got {event:?}");
        };
        assert_eq!(waiter, reader);
        result
    } else {
        let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result })) = *event else {
            panic!("engine read terminal, got {event:?}");
        };
        assert_eq!(load, reader);
        result
    }
}

fn point(range: engine_store::Range) -> engine::StoreRequest {
    engine::StoreRequest::Engine(engine_store::Out::Load { load: fixtures::OWNER, range })
}

fn point_answer(out: &mut Queue<Up>) -> (Token, engine_store::Answer) {
    let Some(Up::Root(event)) = out.pop() else { panic!("one root event") };
    let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result })) = *event else {
        panic!("point load answer")
    };
    (load, result)
}

#[test]
fn a_full_point_room_answers_failed_to_records_and_proposals() {
    let mut routes = fixtures::routes();
    let record = |task| engine_store::Range::Record(core::Key::Tasks(tasks::Key::Ended(task)));
    route::down(&mut routes, point(record(7))).expect("first point slot");
    route::down(&mut routes, point(record(8))).expect("second point slot");
    let mut out = Queue::with_capacity(1);
    for (range, kind) in
        [(record(9), LoadKind::Record), (engine_store::Range::Proposal { task: 9, proposal: 2 }, LoadKind::Proposal)]
    {
        let (answer, note) = route::down(&mut routes, point(range)).unwrap_err().answer();
        out.push(answer);
        let (load, result) = point_answer(&mut out);
        assert_eq!(load, fixtures::OWNER);
        let engine_store::Answer::Failed(engine_store::Failure::Failed) = result else {
            panic!("a refused load is Failed, got {result:?}");
        };
        assert_eq!(
            note,
            Some(LoadRefusal {
                kind,
                load,
                task: Some(9),
                why: LoadWhy::Full { table: LoadTable::Point, held: 2, room: 2 },
            })
        );
    }
}

#[test]
fn point_keys_are_gets_and_an_unreadable_record_answers_once() {
    for key in [
        core::Key::Tasks(tasks::Key::Ended(7)),
        core::Key::People(people::Key::EndedRead { task: 7, party: 8 }),
        core::Key::Core(core::CoreKey::ProposalDecision { proposer: people::Proposer::Party(8), proposal: 9 }),
        core::Key::Core(core::CoreKey::EscalationDecision { task: 7, revision: 2 }),
    ] {
        let mut routes = fixtures::routes();
        let Ok(store::Request::Get { owner, key: store::Get::Jig(found) }) =
            route::down(&mut routes, point(engine_store::Range::Record(key.clone())))
        else {
            panic!("point get")
        };
        assert_eq!(key, found);
        let mut out = Queue::with_capacity(LOAD_OUTPUTS);
        route::up(&mut routes, store::Event::Corrupt { owner }, &mut out);
        let (load, result) = point_answer(&mut out);
        assert_eq!(load, fixtures::OWNER);
        let engine_store::Answer::Failed(engine_store::Failure::Failed) = result else { panic!("typed failure") };
        route::up(&mut routes, store::Event::Corrupt { owner }, &mut out);
        assert!(out.is_empty());
        assert!(routes.idle());
    }
}

fn assert_decided_load(rows: DecidedRows) {
    let mut routes = fixtures::routes();
    let range = engine_store::Range::Proposal { task: TASK, proposal: PROPOSAL };
    let Ok(store::Request::Get { owner, key }) = route::down(&mut routes, point(range)) else { panic!("live lookup") };
    let store::Get::Jig(key) = key else { panic!("jig owner") };
    assert_eq!(key, core::Key::Tasks(tasks::Key::Live(TASK)));
    let mut out = Queue::with_capacity(LOAD_OUTPUTS);
    let live = stored_live(rows.live);
    route::up(&mut routes, store::Event::Got { owner, row: live }, &mut out);
    if let Some(Up::Ask(store::Request::Get { owner: history_owner, key })) = out.iter().next() {
        assert_eq!(*history_owner, owner, "retained route");
        let store::Get::Jig(key) = key else { panic!("jig history") };
        assert_eq!(*key, core::Key::Tasks(tasks::Key::History { task: TASK, revision: REVISION }));
        out.pop().expect("history lookup");
        let history = stored_history(rows.history);
        route::up(&mut routes, store::Event::Got { owner, row: history }, &mut out);
    }
    let (load, result) = point_answer(&mut out);
    let engine_store::Answer::Rows(engine_store::Rows::Records { records, more: false }) = result else {
        panic!("records answer")
    };
    assert_eq!((load, records.as_ref()), (fixtures::OWNER, rows.expected.as_ref()));
    assert!(out.is_empty());
    assert!(routes.idle());
}

fn stored_live(row: Option<tasks::TaskRecord>) -> Option<store::Row> {
    Some(store::Row::Jig(core::Record::Tasks(tasks::Stored::Live(Box::new(row?)))))
}
fn stored_history(row: Option<core::Record>) -> Option<store::Row> {
    Some(store::Row::Jig(row?))
}

fn load_window(from: (u64, u32)) -> engine::StoreRequest {
    engine::StoreRequest::Engine(engine_store::Out::Load {
        load: fixtures::OWNER,
        range: engine_store::Range::Window { task: 7, from },
    })
}

fn window_reply(out: &mut Queue<Up>) -> engine_store::Answer {
    let Some(Up::Root(event)) = out.pop() else { panic!("answer must precede the continuation") };
    let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result })) = *event else {
        panic!("window answered by its own port: {event:?}");
    };
    assert_eq!(load, fixtures::OWNER);
    result
}

/// temper/docs/design/domain/root.md, 7: size cuts retain the turn's fields and length.
#[test]
fn window_turns_past_store_row_or_page_room_are_carried_cut() {
    let (limits, _, _) = fixtures::store_limits();
    for (name, store_cut, bytes, page_bound, prefix, more) in [
        ("store terminal", true, 17, limits.loads.bytes, false, false),
        ("store continuation", true, 17, limits.loads.bytes, false, true),
        ("root row", false, limits.loads.transcript_bytes + 1, limits.loads.bytes, false, false),
        ("root page", false, 3, u32::try_from(size_of::<engine::Record>()).unwrap() + 2, false, false),
        ("later row", false, limits.loads.transcript_bytes + 1, limits.loads.bytes, true, false),
        ("later page", false, 3, u32::try_from(size_of::<engine::Record>()).unwrap() + 2, true, false),
    ] {
        let mut limits = limits;
        limits.loads.bytes = page_bound;
        let bounds = temper_protocol_store::bounds(&limits.forge, limits.tasks.spec_bytes).unwrap();
        let mut routes = route::Routes::new(
            &limits,
            bounds,
            skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).unwrap(),
        );
        let Ok(store::Request::Transcript { owner, read, rows, bytes: budget }) =
            route::down(&mut routes, load_window((1, 1)))
        else {
            panic!("{name}: window read");
        };
        let page = store::WindowPage {
            row_bytes: limits.loads.transcript_bytes,
            bytes: page_bound,
            turn_overhead: u32::try_from(size_of::<engine::Record>()).unwrap(),
        };
        assert_eq!(
            read,
            store::TranscriptRead::Window { task: 7, attempt: 1, turn: 1, after: None, limits: Some(page) }
        );
        assert_eq!((rows, budget), (limits.loads.rows, u64::from(limits.loads.reply_bytes)));
        let mut out = Queue::uncapped();
        if prefix {
            // The component stops the page ahead of a row that would not fit.
            route::up(
                &mut routes,
                store::Event::Turns { owner, turns: Box::new([window_turn(1, 1)]), next: Some(450), cut: None },
                &mut out,
            );
            let engine_store::Answer::Rows(engine_store::Rows::Turns { turns, more: true }) = window_reply(&mut out)
            else {
                panic!("{name}: a fitting prefix ends before the large row");
            };
            assert_eq!(turns.as_ref(), [(window_turn(1, 1), None)]);
            let Some(Up::Ask(store::Request::Transcript { owner: resumed, read, .. })) = out.pop() else {
                panic!("next page")
            };
            assert_eq!(resumed, owner);
            assert_eq!(
                read,
                store::TranscriptRead::Window { task: 7, attempt: 1, turn: 1, after: Some(450), limits: Some(page) }
            );
            assert!(!routes.idle() && out.is_empty());
        }
        let mut expected = window_turn(if prefix { 2 } else { 1 }, if store_cut { 0 } else { bytes });
        route::up(
            &mut routes,
            store::Event::Turns {
                owner,
                turns: Box::new([expected.clone()]),
                next: more.then_some(900),
                cut: store_cut.then_some(bytes),
            },
            &mut out,
        );
        let engine_store::Answer::Cut { turn, bytes: length, more: continues } = window_reply(&mut out) else {
            panic!("{name}: a cut, never failed")
        };
        expected.transcript = Box::new([]);
        assert_eq!(turn, expected, "{name}: fields preserved, body empty");
        assert_eq!(length, u64::from(bytes), "{name}: length kept");
        assert_eq!(continues, more);
        if more {
            let Some(Up::Ask(store::Request::Transcript { owner: resumed, read, .. })) = out.pop() else {
                panic!("store cut's continuation")
            };
            assert_eq!(resumed, owner);
            assert_eq!(
                read,
                store::TranscriptRead::Window { task: 7, attempt: 1, turn: 1, after: Some(900), limits: Some(page) }
            );
            assert!(!routes.idle());
            let mut second = window_turn(2, 1);
            second.transcript = assistant_turn(b"continued");
            route::up(
                &mut routes,
                store::Event::Turns { owner, turns: Box::new([second.clone()]), cut: None, next: None },
                &mut out,
            );
            let engine_store::Answer::Rows(engine_store::Rows::Turns { turns, more: false }) = window_reply(&mut out)
            else {
                panic!("final page")
            };
            assert_eq!(turns[0].0, second);
            assert_eq!(turns[0].1.as_deref().unwrap(), b"assistant: continued\n");
        }
        assert!(out.is_empty() && routes.idle(), "{name}: terminal retires its flight");
    }
}
fn window_turn(turn: u32, bytes: u32) -> core::TurnRecord {
    let mut transcript = skein_lib::bytes::zeroed(usize::try_from(bytes).unwrap());
    transcript.fill(b'x');
    core::TurnRecord {
        task: 7,
        attempt: 1,
        turn,
        spent: 3,
        read: Some(2),
        opens_window: turn == 1,
        at: skein_lib::Wall::EPOCH,
        transcript,
    }
}

#[test]
fn unread_and_corrupt_window_pages_still_fail_the_load_once() {
    for kind in [0_u8, 1, 2] {
        let mut routes = fixtures::routes();
        let Ok(store::Request::Transcript { owner, .. }) = route::down(&mut routes, load_window((1, 1))) else {
            panic!("window read")
        };
        let mut out = Queue::uncapped();
        let event = match kind {
            0 => store::Event::Unread { owner },
            1 => store::Event::Corrupt { owner },
            _ => store::Event::WindowFailed { owner },
        };
        route::up(&mut routes, event, &mut out);
        let failure = window_reply(&mut out);
        if kind == 0 {
            let engine_store::Answer::Failed(engine_store::Failure::Unread) = failure else {
                panic!("absent first turn was unread")
            };
        } else {
            let engine_store::Answer::Failed(engine_store::Failure::Failed) = failure else {
                panic!("store error fails the window")
            };
        }
        assert!(out.is_empty() && routes.idle());
        route::up(&mut routes, store::Event::WindowFailed { owner }, &mut out);
        assert!(out.is_empty(), "one terminal per window");
    }
}

#[test]
fn a_cut_with_extra_rows_or_a_body_fails_at_the_store_route() {
    for (rows, bytes) in [(2, 0), (1, 1)] {
        let mut routes = fixtures::routes();
        let Ok(store::Request::Transcript { owner, .. }) = route::down(&mut routes, load_window((1, 1))) else {
            panic!("window read")
        };
        let mut turns = skein_lib::List::with_capacity(rows);
        for turn in 1..=rows {
            turns.push(window_turn(turn, bytes)).unwrap();
        }
        let mut out = Queue::uncapped();
        route::up(
            &mut routes,
            store::Event::Turns { owner, turns: turns.into_boxed(), next: Some(2), cut: Some(1) },
            &mut out,
        );
        let engine_store::Answer::Failed(engine_store::Failure::Failed) = window_reply(&mut out) else {
            panic!("malformed cut must fail the window")
        };
        assert!(out.is_empty() && routes.idle(), "malformed pages never continue");
    }
}

fn assistant_turn(words: &[u8]) -> Box<[u8]> {
    use smith_transcript::v8 as wire;

    let mut blocks = skein_lib::List::with_capacity(1);
    blocks.push(wire::Block::Text(wire::Text { text: words.into(), replay: None })).unwrap();
    let mut messages = skein_lib::List::with_capacity(1);
    messages.push(wire::Message { role: wire::Role::Assistant, blocks }).unwrap();
    let usage = wire::Usage { input: None, output: None, cache_read: None, cache_write: None, reasoning: None };
    let turn = wire::Turn {
        system: None,
        kind: wire::TurnKind::Ordinary,
        opening: None,
        endpoint: b"fake".as_slice().into(),
        model: b"small".as_slice().into(),
        effort: None,
        dialect: fixtures::DIALECT,
        place: 1,
        usage,
        spent: 0,
        jobs: 0,
        messages,
    };
    let mut writer = skein_lib::Writer::new(
        usize::try_from(turn.measure(&smith_transcript::CEILINGS).expect("bounded transcript")).unwrap(),
    );
    turn.write(&smith_transcript::CEILINGS, &mut writer).unwrap();
    writer.finish()
}

fn loaded_tail(transcript: Box<[u8]>) -> Box<[u8]> {
    let mut routes = fixtures::routes();
    let request = route::down(&mut routes, load_window((1, 1))).unwrap();
    let store::Request::Transcript { owner, .. } = request else { panic!("window load") };
    let mut out = Queue::with_capacity(1);
    route::up(
        &mut routes,
        store::Event::Turns {
            cut: None,
            owner,
            turns: Box::new([core::TurnRecord {
                task: 7,
                attempt: 1,
                turn: 1,
                spent: 0,
                read: None,
                opens_window: true,
                at: skein_lib::Wall::EPOCH,
                transcript,
            }]),
            next: None,
        },
        &mut out,
    );
    brief_tail(window_reply(&mut out))
}

fn brief_tail(answer: engine_store::Answer) -> Box<[u8]> {
    let engine_store::Answer::Rows(engine_store::Rows::Turns { turns, more: false }) = answer else {
        panic!("transcript loads carry protocol renderings: {answer:?}")
    };
    assert_eq!(turns.len(), 1, "one rendering per stored turn");
    let settings = fixtures::engine();
    let config = jig_protocol_config::core(&settings.jig, [7; 16], 7);
    let mut declarations = skein_lib::List::with_capacity(u32::try_from(config.connectors.len()).unwrap());
    for connector in &config.connectors {
        declarations.push(jig_domain_contract::Declaration::empty(jig_domain_contract::Connector(*connector))).unwrap();
    }
    let mut jig = core::engine::Engine::new(config, declarations.as_slice(), &settings.jig.limits.core).unwrap();
    test_access::core_mut(&mut jig).begin_transcript(7, 1, None);
    test_access::core_mut(&mut jig).runs.transcript_mut(7).unwrap().window = Some((1, 1));
    for (turn, text) in turns {
        assert!(test_access::core_mut(&mut jig).append_transcript(7, turn, text));
    }
    core::read_brief_part(
        test_access::core(&jig),
        core::BriefTextLimits { parts: 1, read_bytes: 2048, brief_bytes: 4096 },
        7,
        core::BriefPart::TranscriptTail,
    )
    .unwrap()
}

#[test]
fn a_loaded_smith_turn_reaches_the_fresh_tail_as_assistant_text() {
    assert_eq!(
        loaded_tail(assistant_turn(b"words from the earlier attempt")).as_ref(),
        b"assistant: words from the earlier attempt\n"
    );
}

#[test]
fn a_broken_loaded_turn_reaches_the_fresh_tail_as_an_unreadable_line() {
    assert_eq!(loaded_tail(Box::new([0xff, 0x80])).as_ref(), b"[a turn not readable as text]\n");
}

#[test]
fn a_loaded_turn_larger_than_the_tail_budget_keeps_its_texts_end() {
    let mut words = [b'a'; 4096];
    words[4000..].fill(b'z');
    let tail = loaded_tail(assistant_turn(&words));
    assert_eq!(tail.len(), usize::try_from(engine::TRANSCRIPT_TAIL_BYTES).unwrap(), "one whole tail");
    assert!(tail.starts_with(b"[earlier text cut]\n"), "the cut is marked");
    assert!(tail.ends_with(b"\n"), "the rendering's own line end");
    assert!(tail[..tail.len() - 1].ends_with(&words[4000..]), "the newest words are kept");
}

fn stored_window(transcript: Box<[u8]>, payload: u32) -> engine_store::Answer {
    use jig_protocol_store_kit::{DEPLOYMENT, header_record};
    use jig_test_store_files::Directory;
    use skein_lib::{Env, Time, Wall};

    let (mut root, _, profile) = fixtures::store_limits();
    let (checked, application) = crate::store::limits_with_application(&root, &root.forge, &profile).unwrap();
    let limits = *checked.limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut disk = Directory::new(&limits);
    let mut component = store::Store::on_directory(&checked, application, &[], disk.seeded());
    component.owner_sets(crate::store::OWNER_SETS);
    let owner = fixtures::OWNER;
    let mut events = Queue::uncapped();
    disk.request(
        &mut component,
        &env,
        store::Request::Open { owner, root: disk.root(), installation: DEPLOYMENT, purpose: store::Purpose::Serve },
        &mut events,
    );
    let Some(store::Event::Opened { last: 0, pending: false, .. }) = events.pop() else {
        panic!("window store opened")
    };
    events.clear();
    let turn = core::TurnRecord { transcript, ..window_turn(1, 0) };
    disk.request(
        &mut component,
        &env,
        store::Request::Commit {
            number: 1,
            writes: Box::new([
                store::Write::Save(header_record(1)),
                store::Write::Save(core::Record::Core(core::CoreRecord::Turn(turn))),
            ]),
        },
        &mut events,
    );
    let Some(store::Event::Committed { number: 1, .. }) = events.pop() else { panic!("window turn committed") };
    assert!(events.is_empty());

    root.loads.transcript_bytes = payload;
    root.loads.bytes = payload.checked_add(u32::try_from(size_of::<engine::Record>()).unwrap()).unwrap();
    let mut routes = route::Routes::new(
        &root,
        temper_protocol_store::bounds(&root.forge, root.tasks.spec_bytes).unwrap(),
        skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).unwrap(),
    );
    let request = route::down(&mut routes, load_window((1, 1))).unwrap();
    disk.request(&mut component, &env, request, &mut events);
    let mut out = Queue::with_capacity(1);
    route::up(&mut routes, events.pop().expect("one store window terminal"), &mut out);
    assert!(events.is_empty() && routes.idle());
    window_reply(&mut out)
}

#[test]
fn a_committed_display_summary_cannot_cut_the_exact_window_or_its_saturated_brief() {
    use smith_protocol_channel_fixtures::transcript::{SUMMARY_MARKER, responses_turn};

    let mut words = skein_lib::bytes::zeroed(usize::try_from(engine::TRANSCRIPT_TAIL_BYTES).unwrap());
    words.fill(b'w');
    let ordinary = responses_turn(&words, "", 1);
    let row_bytes = u32::try_from(ordinary.len()).unwrap();
    let expected = brief_tail(stored_window(ordinary.clone(), row_bytes));
    let answer = stored_window(responses_turn(&words, SUMMARY_MARKER, 1), row_bytes);
    let engine_store::Answer::Rows(engine_store::Rows::Turns { turns, more: false }) = &answer else {
        panic!("ordinary window fits: {answer:?}");
    };
    assert_eq!(turns.first().unwrap().0.transcript, ordinary);
    let got = brief_tail(answer);
    assert_eq!(got, expected);
    assert!(got.starts_with(b"[earlier text cut]\n"), "tail is saturated");
    assert!(skein_lib::bytes::find(&got, SUMMARY_MARKER.as_bytes()).is_none());
}

#[test]
fn job_pages_reach_their_owners_and_progress_is_not_a_root_event() {
    let (root, core, mut limits) = fixtures::store_limits();
    limits.core = core;
    let application = temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).unwrap();
    let mut component = store::Store::over(
        &store::check(&limits).expect("route fixture limits"),
        application,
        &[],
        store::Stores {
            store: skein_kv::Store::memory(&limits.store),
            secrets: skein_kv::Store::memory(&limits.secrets),
        },
    );
    let mut routes = fixtures::routes();
    let mut out = Queue::with_capacity(4);
    for (of, words) in [(store::Owner::Jig, "no such jig job"), (store::Owner::Application, "no such temper job")] {
        route::job(
            &mut routes,
            &mut component,
            store::Event::Job {
                owner: fixtures::OWNER,
                of,
                job: "unknown-job".into(),
                page: store::JobPage {
                    rows: Box::new([]),
                    end: true,
                    layout: None,
                    room: store::JobRoom { writes: 0, bytes: 0 },
                },
            },
            &mut out,
        );
        let Some(Up::Ask(store::Request::Job { owner, answer: Err(why) })) = out.pop() else { panic!("job reply") };
        assert_eq!(owner, fixtures::OWNER);
        assert_eq!(why.why.as_ref(), words);
        assert!(why.key.is_none());
        route::up(
            &mut routes,
            store::Event::Ran { owner, of, job: "unknown-job".into(), rows: 3, commits: 2, counts: Box::new([]) },
            &mut out,
        );
        assert!(out.is_empty());
    }
}

#[test]
fn startup_calls_and_proofs_with_zero_identities_reach_the_root_unchanged() {
    let call = core::Record::Core(core::CoreRecord::Call(core::CallRecord {
        key: core::CallKey { task: 0, attempt: 0, completion: 0, position: 0 },
        part: core::CallPart::Unavailable,
        settled: None,
    }));
    let proof = core::Record::Core(core::CoreRecord::RunProof(core::RunProof {
        kept_part: 0,
        output: None,
        worker: None,
        task: 0,
        attempt: 0,
        conversation: 0,
        endpoint: None,
        credentials: Box::new([]),
        accounts: Box::new([]),
        placement: None,
        account_failure: None,
        account_terminal: false,
        window: None,
        crossed: false,
        host: fleet::HostKind::Engine,
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        turn: None,
        terminal: None,
    }));
    for (range, record) in [(engine::CoreRange::Calls, call), (engine::CoreRange::RunProofs, proof)] {
        let mut routes = fixtures::routes();
        let range = engine::Range::Core(range);
        assert!(!range.contains(&engine::Key::Core(record.key())), "archive predicate remains unchanged");
        let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(range, None, 4, 8192)) else {
            panic!("startup")
        };
        let mut out = Queue::with_capacity(2);
        route::up(
            &mut routes,
            store::Event::Page { owner, items: items(Box::new([store::Row::Jig(record.clone())])), next: None },
            &mut out,
        );
        let expected: Box<[engine::Record]> = Box::new([engine::Record::Core(record)]);
        assert_eq!(page(&mut out), (fixtures::OWNER, expected, None));
        assert!(out.is_empty());
    }
}

#[test]
fn startup_preserves_rows_before_the_cursor_and_uses_the_stores_continuation() {
    let mut routes = fixtures::routes();
    let after = engine::Key::Forge(forge::Key::Landed([8; 32]));
    let Ok(store::Request::Restore { owner, .. }) =
        route::down(&mut routes, load(engine::Range::Forge, Some(after), 4, 8192))
    else {
        panic!("restore")
    };
    let next = engine::Key::Forge(forge::Key::Landed([9; 32]));
    let relative = temper_protocol_store::keys::encode(&forge::Key::Landed([9; 32]), u32::MAX).unwrap();
    let cursor = store::Cursor { interval: 0, after: store::keys::application(&relative, u32::MAX).unwrap() };
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(Box::new([forge_row(7), forge_row(7), forge_row(6)])),
            next: Some(cursor),
        },
        &mut out,
    );
    let (_, rows, found) = page(&mut out);
    assert_eq!(rows.len(), 3);
    for (row, number) in rows.iter().zip([7, 7, 6]) {
        assert_eq!(row.key(), engine::Key::Forge(forge::Key::Landed([number; 32])));
    }
    assert_eq!(found, Some(next));
}

#[test]
fn startup_census_cuts_and_cursor_decode_errors_fail_the_original_load_once() {
    for (most, bytes, next) in
        [(1, 8192, None), (4, 1, None), (4, 8192, Some(store::Cursor { interval: 0, after: Box::new([255]) }))]
    {
        let mut routes = fixtures::routes();
        let range = engine::Range::Census(core::Census {
            results: Box::new([core::ReadResults { party: 8, after: 0 }]),
            questions: Box::new([]),
        });
        let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(range, None, most, bytes)) else {
            panic!("census")
        };
        let mut out = Queue::with_capacity(2);
        route::up(
            &mut routes,
            store::Event::Page { owner, items: items(Box::new([ended_row(5), ended_row(5)])), next },
            &mut out,
        );
        failed_load(&mut routes, owner, &mut out);
    }
}

#[test]
fn startup_deep_byte_cut_fails_before_any_fitting_prefix_is_handed_off() {
    let (mut limits, _, _) = fixtures::store_limits();
    // A smaller per-record entrance exercises the cut without raising any budget.
    limits.loads.transcript_bytes = 1;
    let bounds = temper_protocol_store::bounds(&limits.forge, limits.tasks.spec_bytes).unwrap();
    let mut routes = route::Routes::new(
        &limits,
        bounds,
        skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).unwrap(),
    );
    let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(engine::Range::Forge, None, 4, 8192))
    else {
        panic!("restore")
    };
    let row = forge::Stored::Binding { address: b"a@b".as_slice().into(), subject: Box::new([]) };
    let key = temper_protocol_store::keys::encode(&forge::stored_key(&row), 511).unwrap();
    let value = temper_protocol_store::records::encode(&row);
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: items(Box::new([forge_row(7), store::Row::Application { key, value }])),
            next: None,
        },
        &mut out,
    );
    failed_load(&mut routes, owner, &mut out);
}

#[test]
fn archive_turn_pages_keep_the_longest_prefix_and_its_exact_resume_key() {
    let one_row = u32::try_from(size_of::<engine::Record>()).unwrap();
    for (most, bytes, count) in [(1, 8192, 1), (4, one_row, 1), (4, 8192, 2)] {
        let mut routes = fixtures::routes();
        let range = engine::Range::Core(engine::CoreRange::Turns { task: 1, attempt: 1 });
        let Ok(store::Request::Transcript { owner, .. }) = route::down(&mut routes, load(range, None, most, bytes))
        else {
            panic!("archive")
        };
        let mut rows = skein_lib::List::with_capacity(2);
        for turn in 1..=2 {
            rows.push(store::Row::Jig(core::Record::Core(core::CoreRecord::Turn(engine::TurnRecord {
                task: 1,
                attempt: 1,
                turn,
                spent: 0,
                at: skein_lib::Wall::EPOCH,
                read: None,
                opens_window: false,
                transcript: Box::new([]),
            }))))
            .expect("two-row archive fixture");
        }
        let rows = rows.into_boxed();
        let mut out = Queue::with_capacity(2);
        route::up(&mut routes, store::Event::Loaded { owner, rows, next: None }, &mut out);
        let (_, rows, next) = page(&mut out);
        assert_eq!(rows.len(), count);
        assert_eq!(next, if count == 1 { Some(rows[0].key()) } else { None });
        assert!(out.is_empty());
    }
}

#[test]
fn bulk_task_drops_and_decision_erases_reach_the_store() {
    let escalation = core::Key::Core(core::CoreKey::EscalationDecision { task: 7, revision: 2 });
    let proposal =
        core::Key::Core(core::CoreKey::ProposalDecision { proposer: people::Proposer::Party(3), proposal: 9 });
    let request = engine::StoreRequest::Commit {
        number: 4,
        writes: Box::new([
            engine::Write::DropTranscript { task: 7 },
            engine::Write::DropHistory { task: 7 },
            engine::Write::Erase(engine::Key::Core(escalation.clone())),
            engine::Write::Erase(engine::Key::Core(proposal.clone())),
        ]),
    };
    let Ok(store::Request::Commit { number, writes }) = route::down(&mut fixtures::routes(), request) else {
        panic!("whole erasure reaches the store adapter");
    };
    assert_eq!(number, 4);
    let [
        store::Write::DropTranscript { task: 7 },
        store::Write::DropHistory { task: 7 },
        store::Write::Erase(actual_escalation),
        store::Write::Erase(actual_proposal),
    ] = writes.as_ref()
    else {
        panic!("the whole erasure retains its writes and order");
    };
    assert_eq!(*actual_escalation, escalation);
    assert_eq!(*actual_proposal, proposal);
}

fn items(rows: Box<[store::Row]>) -> Box<[store::restore::Item]> {
    let mut items = skein_lib::List::with_capacity(u32::try_from(rows.len()).unwrap());
    for row in rows {
        items.push(store::restore::Item::Row(row)).unwrap();
    }
    items.into_boxed()
}

fn refused_page() -> store::restore::Failure {
    store::restore::Failure { cause: store::restore::Cause::Decode(store::restore::DecodeFailure::Value), row: None }
}

#[test]
fn a_missing_owner_reaches_the_root_before_its_page() {
    let mut routes = fixtures::routes();
    let range = engine::Range::Census(core::Census { results: Box::new([]), questions: Box::new([]) });
    let Ok(store::Request::Restore { owner, .. }) = route::down(&mut routes, load(range, None, 4, 8192)) else {
        panic!("startup census")
    };
    let record = core::Key::Tasks(tasks::Key::Result { party: 7, position: 1 });
    let target = core::Key::Tasks(tasks::Key::Ended(5));
    let mut out = Queue::uncapped();
    route::up(
        &mut routes,
        store::Event::Page {
            owner,
            items: Box::new([
                store::restore::Item::MissingLink { record: record.clone(), target: target.clone() },
                store::restore::Item::Row(ended_row(5)),
            ]),
            next: None,
        },
        &mut out,
    );
    let Some(Up::Root(event)) = out.pop() else { panic!("missing link first") };
    let engine::Event::Store(engine::StoreInput::MissingLink { owner, record: found, target: need }) = *event else {
        panic!("missing link first")
    };
    assert_eq!(owner, fixtures::OWNER);
    assert_eq!(found, record);
    assert_eq!(need, target);
    let (owner, rows, next) = page(&mut out);
    assert_eq!(owner, fixtures::OWNER);
    assert_eq!(rows.len(), 1);
    assert_eq!(next, None);
    assert!(out.is_empty());
}

#[test]
fn the_sweep_load_selects_only_people() {
    let request =
        route::down(&mut fixtures::routes(), load(engine::Range::Core(engine::CoreRange::Sweep), None, 4, 8192))
            .unwrap();
    let store::Request::Restore { range: store::Restore::Jig(ranges), .. } = request else { panic!("startup sweep") };
    assert_eq!(ranges.as_ref(), [core::RestoreRange::People]);
}

#[test]
fn an_opening_write_routes_every_statement_field_and_the_roots_wall_time() {
    let job = jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(4),
        spec: 16_384,
        result: 512,
        deadline: skein_lib::Duration::from_secs(600),
    };
    let opening = engine::WorkerOpening {
        worker: "w1".into(),
        statement: engine::WorkerStatement {
            wires: Box::new([engine::OpenedWire {
                name: "example-wire".into(),
                layout: [4; 32],
                text: b"worker-stated wire text".as_slice().into(),
            }]),
            output: 4096,
            terms: Box::new([engine::OpenedTerm { kind: 12, largest: 34 }]),
            jobs: Box::new([job]),
        },
        at: skein_lib::Wall::from_nanos(123),
    };
    let request = route::down(
        &mut fixtures::routes(),
        engine::StoreRequest::Commit { number: 7, writes: Box::new([engine::Write::Opening(opening)]) },
    )
    .expect("opening translates");
    let store::Request::Commit { number, writes } = request else { panic!("store commit") };
    assert_eq!(number, 7);
    let [store::Write::Opening(opening)] = writes.as_ref() else { panic!("one opening write") };
    assert_eq!(
        *opening,
        store::WorkerOpening {
            worker: "w1".into(),
            wires: Box::new([store::OpenedWire {
                name: "example-wire".into(),
                layout: [4; 32],
                text: b"worker-stated wire text".as_slice().into()
            }]),
            output: 4096,
            terms: Box::new([store::OpenedTerm { kind: 12, largest: 34 }]),
            jobs: Box::new([job]),
            at: skein_lib::Wall::from_nanos(123),
        }
    );
}

#[test]
fn history_loads_use_application_intervals_and_continue_past_the_exact_index_key() {
    use forge::HistoryRange as H;
    fn prefix(family: u8, fields: &[u64]) -> skein_kv::Range {
        let mut bytes = skein_lib::Writer::new(1 + fields.len() * 8);
        bytes.put(&[family]).unwrap();
        for field in fields {
            bytes.put(&field.to_be_bytes()).unwrap();
        }
        skein_kv::Range::prefix(&bytes.finish())
    }
    let cases: [(H, Box<[skein_kv::Range]>); 6] = [
        (H::Events { project: 3 }, Box::new([prefix(128, &[3])])),
        (H::Change { project: 3, change: 9 }, Box::new([prefix(129, &[3, 9])])),
        (H::ChangeWall { project: 3, change: 9 }, Box::new([prefix(133, &[3, 9])])),
        (H::Landing { project: 3, landing: 9 }, Box::new([prefix(130, &[3, 9])])),
        (H::Last { project: 3 }, Box::new([prefix(131, &[3])])),
        (
            H::Numbers { project: 3, numbers: Box::new([9, 4, 9]) },
            Box::new([prefix(128, &[3, 4]), prefix(128, &[3, 9])]),
        ),
    ];
    for (range, expected) in cases {
        let request = route::down(&mut fixtures::routes(), load(engine::Range::History(range), None, 2, 4096)).unwrap();
        let store::Request::Load {
            range: store::Load::Application(intervals), after: None, rows: 2, bytes: 4096, ..
        } = request
        else {
            panic!("history is a child load, not restore")
        };
        assert_eq!(intervals, expected);
    }
    let key = forge::Key::HistoryChange { project: 3, change: 9, number: 4 };
    let request = route::down(
        &mut fixtures::routes(),
        load(
            engine::Range::History(H::Change { project: 3, change: 9 }),
            Some(engine::Key::Forge(key.clone())),
            2,
            4096,
        ),
    )
    .unwrap();
    let store::Request::Load { range: store::Load::Application(intervals), after: Some(cursor), .. } = request else {
        panic!("continued history")
    };
    assert_eq!(intervals.as_ref(), [prefix(129, &[3, 9])]);
    assert_eq!(cursor.interval, 0);
    assert_eq!(
        cursor.after,
        store::keys::application(&temper_protocol_store::keys::encode(&key, u32::MAX).unwrap(), u32::MAX).unwrap()
    );
    let request = route::down(
        &mut fixtures::routes(),
        load(
            engine::Range::History(H::Numbers { project: 3, numbers: Box::new([9, 4]) }),
            Some(engine::Key::Forge(forge::Key::HistoryEvent { project: 3, number: 9 })),
            2,
            4096,
        ),
    )
    .unwrap();
    let store::Request::Load { after: Some(cursor), .. } = request else { panic!("numbers continuation") };
    assert_eq!(cursor.interval, 1, "the cursor names its sorted Numbers interval");
    route::down(
        &mut fixtures::routes(),
        load(engine::Range::History(H::Numbers { project: 3, numbers: Box::new([1; 33]) }), None, 2, 4096),
    )
    .expect_err("oversized history range");
}

#[test]
fn history_application_rows_decode_as_stored_without_entering_the_restart() {
    let mut routes = fixtures::routes();
    let key = forge::Key::HistoryChange { project: 3, change: 9, number: 4 };
    let row = forge::Stored::HistoryChange(forge::history::ChangeIndex {
        project: 3,
        change: 9,
        number: 4,
        landing: Some(7),
        at: Some(skein_lib::Wall::from_nanos(42)),
    });
    let request = route::down(
        &mut routes,
        load(engine::Range::History(forge::HistoryRange::Change { project: 3, change: 9 }), None, 2, 4096),
    )
    .unwrap();
    let store::Request::Load { owner, .. } = request else { panic!("load") };
    let encoded_key = temper_protocol_store::keys::encode(&key, u32::MAX).unwrap();
    let next = store::Cursor { interval: 0, after: store::keys::application(&encoded_key, u32::MAX).unwrap() };
    let mut out = Queue::with_capacity(2);
    route::up(
        &mut routes,
        store::Event::Loaded {
            owner,
            rows: Box::new([store::Row::Application {
                key: encoded_key,
                value: temper_protocol_store::records::encode(&row),
            }]),
            next: Some(next),
        },
        &mut out,
    );
    let (owner, rows, next) = page(&mut out);
    assert_eq!(owner, fixtures::OWNER);
    assert_eq!(rows.as_ref(), [engine::Record::Forge { row: Box::new(row) }]);
    assert_eq!(next, Some(engine::Key::Forge(key)));
    assert!(out.is_empty());
}

#[test]
fn the_components_census_is_handed_to_the_root_whole() {
    let mut routes = fixtures::routes();
    let mut out = Queue::uncapped();
    let census =
        Box::new(core::documents::StoreCensus { commit: 23, since: 7, keyspaces: skein_lib::List::with_capacity(0) });
    route::up(&mut routes, store::Event::Census { census: census.clone() }, &mut out);
    let Some(Up::Root(event)) = out.pop() else { panic!("census reaches the root") };
    let engine::Event::Store(engine::StoreInput::Census(found)) = *event else { panic!("root census") };
    assert_eq!(found, census);
    assert!(out.is_empty(), "one report");
}

#[test]
fn an_engine_notes_page_keeps_its_cursor_flag_and_refuses_an_oversized_row() {
    let (mut root, _, _) = fixtures::store_limits();
    root.notes.load_rows = 1;
    root.loads.rows = 2;
    root.loads.transcript_bytes = 16;
    let bounds = temper_protocol_store::bounds(&root.forge, root.tasks.spec_bytes).expect("family bounds");
    let mut routes = route::Routes::new(
        &root,
        bounds,
        skein_lib::CryptoRng::new(&skein_lib::Secret::new(Box::new([7; 32])), 1).unwrap(),
    );
    let load = Token::new(41);
    let scope = notes::Scope::Deployment;
    let range = notes::Range::Lines { scope: scope.clone(), after: None };
    let cases = [(b"tag".as_slice(), true, false), (b"too long for 16 B".as_slice(), false, true)];
    let mut out = Queue::uncapped();
    for (description, more, failed) in cases {
        let request = route::down(
            &mut routes,
            engine::StoreRequest::Engine(engine_store::Out::Load {
                load,
                range: engine_store::Range::Notes(range.clone()),
            }),
        )
        .expect("notes route");
        let store::Request::Load { owner, range: store::Load::Notes(asked), after: None, rows, bytes } = request else {
            panic!("notes page request")
        };
        assert_eq!(asked, range);
        assert_eq!(rows, 1);
        assert_eq!(bytes, u64::from(root.loads.bytes));
        let row = core::Record::Notes(notes::Record::Line(notes::Line {
            scope: scope.clone(),
            name: 7,
            description: description.into(),
            revision: 1,
        }));
        let next = more.then_some(store::Cursor { interval: 0, after: Box::new([7]) });
        route::up(
            &mut routes,
            store::Event::Loaded { owner, rows: Box::new([store::Row::Jig(row.clone())]), next },
            &mut out,
        );
        let Some(Up::Root(event)) = out.pop() else { panic!("one engine answer") };
        let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load: answered, result })) =
            *event
        else {
            panic!("notes terminal")
        };
        assert_eq!(answered, load);
        if failed {
            let engine_store::Answer::Failed(engine_store::Failure::Failed) = result else {
                panic!("oversized notes page fails")
            };
        } else {
            let engine_store::Answer::Rows(engine_store::Rows::Records { records, more: continued }) = result else {
                panic!("notes records")
            };
            assert_eq!(records.as_ref(), [row]);
            assert_eq!(continued, more);
        }
        assert!(out.is_empty(), "the engine chooses whether to ask the next page");
        assert!(routes.idle());
    }
}

#[test]
fn a_page_that_does_not_translate_unloads_its_owner_with_the_cause() {
    let mut routes = fixtures::routes();
    let cursor =
        load(engine::Range::Core(engine::CoreRange::Turns { task: 7, attempt: 1 }), Some(engine::Key::Wires), 1, 4096);
    let range = load(
        engine::Range::History(forge::HistoryRange::Numbers { project: 3, numbers: Box::new([1; 33]) }),
        None,
        1,
        4096,
    );
    for (request, task, why) in [(cursor, Some(7), LoadWhy::Cursor), (range, None, LoadWhy::Range)] {
        assert_unloaded(&mut routes, request, task, why);
        assert!(routes.idle(), "an untranslatable page does not keep a flight");
    }
}

fn assert_unloaded(routes: &mut route::Routes, request: engine::StoreRequest, task: Option<u64>, why: LoadWhy) {
    let (answer, note) = route::down(routes, request).unwrap_err().answer();
    let Up::Root(event) = answer else { panic!("a refused page has a root terminal") };
    let engine::Event::Store(engine::StoreInput::Unloaded { owner }) = *event else {
        panic!("a refused page is Unloaded, got {event:?}");
    };
    assert_eq!(owner, fixtures::OWNER);
    assert_eq!(note, Some(LoadRefusal { kind: LoadKind::Page, load: owner, task, why }));
}

#[test]
fn a_full_page_room_unloads_the_page_owner() {
    let mut routes = fixtures::routes();
    let page = |task| load(engine::Range::Core(engine::CoreRange::TaskResult { task }), None, 1, 4096);
    route::down(&mut routes, page(7)).expect("first page slot");
    route::down(&mut routes, page(8)).expect("second page slot");
    assert_unloaded(&mut routes, page(9), Some(9), LoadWhy::Full { table: LoadTable::Page, held: 2, room: 2 });
}

#[test]
fn exhausted_load_tokens_fail_windows_and_notes() {
    let mut routes = fixtures::routes();
    routes.exhaust_tokens();
    let mut out = Queue::with_capacity(1);
    for (range, kind, task) in [
        (engine_store::Range::Window { task: 7, from: (1, 1) }, LoadKind::Window, Some(7)),
        (engine_store::Range::Notes(notes::Range::Entry { name: 7 }), LoadKind::Notes, None),
    ] {
        let (answer, note) = route::down(&mut routes, point(range)).unwrap_err().answer();
        out.push(answer);
        let (load, result) = point_answer(&mut out);
        assert_eq!(load, fixtures::OWNER);
        let engine_store::Answer::Failed(engine_store::Failure::Failed) = result else {
            panic!("a refused load is Failed, got {result:?}");
        };
        assert_eq!(note, Some(LoadRefusal { kind, load, task, why: LoadWhy::Tokens }));
        assert!(routes.idle(), "no slot was taken without an owner token");
    }
}

#[test]
fn an_unencodable_forge_key_names_the_refused_commit() {
    let invalid = forge::Key::PersonLink { forge: 1, person: 0 };
    let mut routes = fixtures::routes();
    route::down(&mut routes, engine::StoreRequest::Commit { number: 9, writes: Box::new([]) }).unwrap();
    let (answer, note) = route::down(
        &mut routes,
        engine::StoreRequest::Commit {
            number: 10,
            writes: Box::new([engine::Write::Wires, engine::Write::Erase(engine::Key::Forge(invalid))]),
        },
    )
    .unwrap_err()
    .answer();
    let mut out = Queue::with_capacity(1);
    out.push(answer);
    failed_commit(&mut out, 10, CommitStop::Route(RouteStop::Key));
    assert_eq!(note, None, "only the commit stop line");
}
