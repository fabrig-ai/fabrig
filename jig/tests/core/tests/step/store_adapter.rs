//! The real component's durability behind the world's store face.

use jig_domain_core as core;
use jig_domain_fleet::HostKind;
use jig_domain_people as people;
use jig_test_domain as root;
use jig_test_store::{StoreOut, Up};
use jig_test_store_files::{Fault, Store};
use skein_lib::Wall;
const LIVE: u64 = 21;
fn fresh() -> Store {
    Store::new(&jig_test_profile::limits(), &[])
}
fn save(row: core::CoreRecord) -> root::Write {
    root::Write::Save(root::Record::Core(core::Record::Core(row)))
}
fn header(commits: u64) -> root::Write {
    save(core::CoreRecord::Deployment(core::Deployment {
        id: [18; 16],
        tasks: LIVE,
        people: 0,
        sign_ins: 0,
        messages: 0,
        runs: 1,
        calls: 0,
        connector_rows: 0,
        projects: 0,
        restart_wait_ms: None,
        wait_floors: None,
        budgets: jig_domain_core::settings::Budgets::On,
        applications: 0,
        commits,
    }))
}
fn first_commit() -> Box<[root::Write]> {
    Box::new([
        header(1),
        root::Write::Save(root::Record::Core(core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([]),
        }))),
    ])
}
fn committed() -> Store {
    let mut store = fresh();
    store.submit(1, first_commit(), 0);
    assert_eq!(store.tick(false), Ok(Some(1)));
    store
}
fn turn_commit(task: u64, turn: u32, bytes: &[u8]) -> Box<[root::Write]> {
    Box::new([
        header(u64::from(turn) + 1),
        save(core::CoreRecord::Turn(core::TurnRecord {
            task,
            attempt: 1,
            turn,
            opens_window: turn == 1,
            spent: 0,
            read: None,
            at: Wall::EPOCH,
            transcript: Box::from(bytes),
        })),
        save(core::CoreRecord::RunProof(core::RunProof {
            kept_part: 0,
            output: None,
            worker: None,
            charter: None,
            accounts: Box::new([]),
            placement: None,
            account_failure: None,
            account_terminal: false,
            task,
            attempt: 1,
            conversation: 1,
            endpoint: None,
            credentials: Box::new([]),
            window: Some(core::CurrentWindow { attempt: 1, turn: 1, closed: false }),
            crossed: false,
            host: HostKind::Worker,
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            turn: Some(core::TurnProof { turn, cumulative: 0, read: None }),
            terminal: None,
        })),
    ])
}
fn window_turns(store: &mut Store, task: u64) -> Vec<Box<[u8]>> {
    use core::engine::store as port;
    let load = skein_lib::Token::new(task);
    store.ask(StoreOut::Engine(port::Out::Load { load, range: port::Range::Window { task, from: (1, 1) } }));
    let mut found = Vec::new();
    for answer in store.answers() {
        if let Up::Root(root::Event::Store(port::In::Loaded {
            load: answered,
            result: port::Answer::Rows(port::Rows::Turns { turns: rows, .. }),
        })) = answer
        {
            assert_eq!(answered, load);
            found.extend(rows.into_vec().into_iter().map(|(row, _)| row.transcript));
        }
    }
    found
}
#[test]
fn a_crash_keeps_a_durable_turn_and_loses_a_held_one() {
    let mut store = committed();
    store.submit(2, turn_commit(LIVE, 1, b"kept"), 0);
    assert_eq!(store.tick(false), Ok(Some(2)));
    store.submit(3, turn_commit(LIVE, 2, b"held by the world"), 5);
    store.crash(7).expect("crash readback");
    assert_eq!(store.applied, 2);
    assert_eq!(window_turns(&mut store, LIVE), [Box::from(b"kept".as_slice())]);
}
#[test]
fn a_held_commit_is_durable_but_unacknowledged() {
    let mut store = fresh();
    store.fault(Fault::Hold { commits: 1 });
    store.submit(1, first_commit(), 0);
    assert_eq!(store.tick(false), Ok(None));
    assert_eq!(store.applied, 1);
    store.submit(2, Box::new([header(2)]), 0);
    assert_eq!(store.tick(false), Ok(None));
    assert_eq!(store.release_held(), Some(1));
    assert_eq!(store.release_held(), Some(2));
}
#[test]
fn a_failed_commit_never_reaches_the_component() {
    let mut store = fresh();
    store.fault(Fault::Fail { commit: 1 });
    store.submit(1, first_commit(), 0);
    assert_eq!(store.tick(false), Err(1));
    assert_eq!(store.applied, 0);
    assert!(store.rows.is_empty());
}
#[test]
fn slow_pages_hold_a_restore_answer_for_their_ticks() {
    use core::engine::store::{Answer, In, Out, Range, Rows};
    let mut store = committed();
    for answer in store.answers() {
        assert!(matches!(answer, Up::Root(root::Event::Store(In::Census(_)))));
    }
    store.fault(Fault::SlowPages { by: 2 });
    store.ask(StoreOut::Engine(Out::Load {
        load: skein_lib::Token::new(1),
        range: Range::Start { ranges: Box::new(core::RestoreRange::LIVE), after: None },
    }));
    assert!(store.answers().is_empty());
    store.tick(false).expect("page tick");
    assert!(store.answers().is_empty());
    store.tick(false).expect("page tick");
    assert!(store.answers().iter().any(|answer| matches!(
        answer,
        Up::Root(root::Event::Store(In::Loaded { result: Answer::Rows(Rows::Start { .. }), .. }))
    )));
}
#[test]
fn a_fork_replays_to_the_same_rows() {
    let mut store = committed();
    store.submit(2, turn_commit(LIVE, 1, b"forked"), 0);
    assert_eq!(store.tick(false), Ok(Some(2)));
    let mut fork = store.fork().expect("fork readback");
    assert_eq!(fork.rows, store.rows);
    assert_eq!(window_turns(&mut fork, LIVE), [Box::from(b"forked".as_slice())]);
}
#[test]
fn a_seeded_commit_keeps_the_header_in_step() {
    let mut store = committed();
    store.seed(Box::new([root::Record::Connector {
        number: 1,
        record: jig_test_connector::Record::Pool { path: jig_test_connector_kit::path(1, 1), slots: 2 },
    }]));
    let root::Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) =
        store.rows.get(&root::Key::Core(core::Key::Core(core::CoreKey::Deployment))).expect("header")
    else {
        panic!("header type");
    };
    assert_eq!(store.applied, 2);
    assert_eq!(header.commits, 2);
}

#[test]
fn a_dropped_transcript_leaves_no_turn_of_its_task() {
    let mut store = committed();
    store.submit(2, turn_commit(LIVE, 1, b"first"), 0);
    assert_eq!(store.tick(false), Ok(Some(2)));
    store.submit(3, turn_commit(LIVE, 2, b"second"), 0);
    assert_eq!(store.tick(false), Ok(Some(3)));
    let other = LIVE - 1;
    let mut writes = turn_commit(other, 1, b"other task").into_vec();
    writes[0] = header(4);
    store.submit(4, writes.into_boxed_slice(), 0);
    assert_eq!(store.tick(false), Ok(Some(4)));
    assert_eq!(window_turns(&mut store, LIVE).len(), 2);
    for number in [5, 6] {
        store.submit(number, Box::new([header(number), root::Write::DropTranscript { task: LIVE }]), 0);
        assert_eq!(store.tick(false), Ok(Some(number)));
        assert_eq!(window_turns(&mut store, LIVE).len(), 0);
        assert!(!store.rows.keys().any(
            |key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::Turn { task, .. })) if *task == LIVE)
        ));
        assert_eq!(window_turns(&mut store, other), [Box::from(b"other task".as_slice())]);
    }
}
