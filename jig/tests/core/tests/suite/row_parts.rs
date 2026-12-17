//! Application row parts and ended-group positions at the root's durable client seam.
use crate::read_support::request;
use jig_core_world::{
    Fault,
    client_peer::ClientPeer,
    fixtures,
    world::{Setup, World, fixture},
};
use jig_domain_contract as jig;
use jig_domain_contract::settings::Budgets;
use jig_domain_core::{self as core, documents as d, reads};
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{List, ReplyTo, Token};

mod inbox;

pub(super) fn world(seed: u64) -> World {
    configured_world(seed, root::parts::kinds())
}

fn configured_world(seed: u64, parts: Box<[d::parts::PartKind]>) -> World {
    let (mut config, mut limits) = fixture(seed, false);
    config.core.parts = parts;
    limits.engine.load_slots = 2;
    limits.engine.documents.rows = 4;
    limits.engine.views.watchers = 4;
    limits.engine.views.watchers_per_party = 4;
    limits.engine.views.subjects_per_change = 4;
    let mut world = World::new(Setup { seed, configuration: Some(config), limits, ..Setup::default() });
    world.client_peer = Some(ClientPeer::default());
    world
}

pub(super) fn query(kinds: &[u32], live: bool) -> d::TaskQuery {
    let mut parts = List::with_capacity(4);
    for kind in kinds {
        parts.push(core::PartAsk { owner: 7, kind: *kind, version: 12 }).expect("configured fixture");
    }
    d::TaskQuery { parts, phase: live.then_some(d::PhaseClass::Working), ..jig_test_profile::fixtures::own_tasks() }
}

fn read(world: &mut World, number: u64, query: d::TaskQuery) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Read {
        reader: core::reads::Reader::Party {
            reply: ReplyTo::new(Token::new(number)),
            sign_in: world.sign_in.expect("configured fixture"),
        },
        read: reads::Read::Tasks { query, live: None, ended: None },
    })));
}

fn page(world: &World, number: u64) -> &reads::TaskPage {
    deliveries(world)
        .iter()
        .rev()
        .find_map(|(_, delivery)| {
            if let root::Delivery::Party(core::engine::party::Out::Read { reply, answer: reads::Answer::Tasks(page) }) =
                delivery
                && *reply == ReplyTo::new(Token::new(number))
            {
                Some(page.as_ref())
            } else {
                None
            }
        })
        .expect("task page reached its live reply")
}

fn deliveries(world: &World) -> &[(u64, root::Delivery)] {
    &world.client_peer.as_ref().expect("configured fixture").delivered
}

pub(super) fn lines(world: &World, watcher: u64) -> &d::Lines {
    deliveries(world)
        .iter()
        .rev()
        .find_map(|(_, delivery)| {
            if let root::Delivery::Party(core::engine::party::Out::Delivery { watcher: name, document }) = delivery
                && name.raw() == watcher
                && let d::Document::Lines(lines) = document.as_ref()
            {
                Some(lines)
            } else {
                None
            }
        })
        .expect("query delivery")
}

fn count(world: &World, watcher: u64) -> usize {
    deliveries(world)
        .iter()
        .filter(|(_, delivery)| {
            matches!(delivery,
        root::Delivery::Party(core::engine::party::Out::Delivery { watcher: name, .. }) if name.raw() == watcher)
        })
        .count()
}

pub(super) fn open(world: &mut World, watcher: u64, query: d::TaskQuery) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Watch {
        watcher: Token::new(watcher),
        sign_in: world.sign_in.expect("configured fixture"),
        subject: d::Watched::Query { query },
        window: d::Window { rows: 4, after: None },
    })));
}

pub(super) fn ack(world: &mut World, watcher: u64) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Delivered {
        watcher: Token::new(watcher),
    })));
}

fn answer(world: &mut World, connector: u16, ask: &core::PartsAsk) {
    let parts = root::parts::make(ask);
    world.send(root::Event::connector_up(connector, jig::Up::Parts(jig::parts::Up::Lines { token: ask.token, parts })));
}

pub(super) fn close(world: &mut World, watcher: u64) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Unwatch {
        watcher: Token::new(watcher),
    })));
    ack(world, watcher);
}

#[test]
fn read_and_watch_parts_wait_for_each_connector_and_durability_in_query_order() {
    let mut w = world(1220);
    let ended = w.task();
    crate::parking::finish_and_close(&mut w, 0, b"ended", 59);
    let chat = fixtures::chat(&w, 1, b"live".as_slice().into());
    request(&mut w, 40, chat);
    let live = w.task();
    w.domain.script_parts();
    read(&mut w, 500, query(&[4, 99, 1], false));
    assert!(
        deliveries(&w)
            .iter()
            .all(|(_, value)| !matches!(value, root::Delivery::Party(core::engine::party::Out::Read { .. })))
    );
    let (first, a) = w.domain.take_parts().expect("connector one ask");
    let (second, b) = w.domain.take_parts().expect("connector two ask");
    assert_eq!((first, second), (1, 2));
    assert!(w.domain.take_parts().is_none(), "one ask per connector and answer");
    assert_eq!(a.rows.iter().map(|row| row.chip.number).collect::<Vec<_>>(), [live, ended]);
    assert_eq!(a.kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>(), [1]);
    assert_eq!(b.kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>(), [4]);
    answer(&mut w, second, &b);
    w.store.fault(Fault::Hold { commits: 1 });
    w.turn(1, 1, None, b"durable before a read");
    answer(&mut w, first, &a);
    assert!(
        deliveries(&w)
            .iter()
            .all(|(_, value)| !matches!(value, root::Delivery::Party(core::engine::party::Out::Read { .. })))
    );
    let commit = w.store.release_held().expect("configured fixture");
    w.send(root::Event::Committed { number: commit, fill: 0 });
    let p = page(&w, 500);
    let reads::EndedGroup::Rows { rows, .. } = &p.ended else { panic!("ended rows") };
    for (row, number) in p.live.iter().chain(rows.iter()).zip([live, ended]) {
        assert_eq!(
            row.parts.as_slice(),
            [
                core::RowPart::Made(Box::from(12_u64.to_le_bytes())),
                core::RowPart::Unknown,
                core::RowPart::Made(Box::from(number.to_le_bytes()))
            ]
        );
    }
    open(&mut w, 600, query(&[1, 4], false));
    assert_eq!(count(&w, 600), 0);
    let (first, a) = w.domain.take_parts().expect("configured fixture");
    let (second, b) = w.domain.take_parts().expect("configured fixture");
    assert_eq!(a.rows.len(), 1, "deliveries make live rows only");
    answer(&mut w, second, &b);
    assert_eq!(count(&w, 600), 0, "the other connector still owns a part");
    w.store.fault(Fault::Hold { commits: 1 });
    w.turn(2, 2, None, b"durable before a delivery");
    answer(&mut w, first, &a);
    assert_eq!(count(&w, 600), 0);
    let commit = w.store.release_held().expect("configured fixture");
    w.send(root::Event::Committed { number: commit, fill: 0 });
    assert_eq!(
        lines(&w, 600).lines.get(0).expect("configured fixture").parts.get(0),
        Some(&core::RowPart::Made(Box::from(live.to_le_bytes())))
    );
    assert!(deliveries(&w).iter().any(|(durable, value)| matches!(value,
        root::Delivery::Party(core::engine::party::Out::Delivery { watcher, .. }) if watcher.raw() == 600 && *durable >= commit)));
    // Closing a changed delivery does not start another construction.
    close(&mut w, 600);
}

fn all_rows(page: &reads::TaskPage) -> Vec<&d::TaskLine> {
    let mut all: Vec<_> = page.live.iter().collect();
    if let reads::EndedGroup::Rows { rows, .. } = &page.ended {
        all.extend(rows.iter());
    }
    all
}

#[test]
fn unknown_oversized_wrong_count_and_busy_parts_leave_every_row_whole() {
    let mut w = world(1221);
    crate::parking::finish_and_close(&mut w, 0, b"ended", 59);
    let chat = fixtures::chat(&w, 1, b"live".as_slice().into());
    request(&mut w, 40, chat);
    w.domain.script_parts();
    read(&mut w, 500, query(&[99], false));
    assert!(w.domain.take_parts().is_none(), "unknown kinds never ask a connector");
    assert_eq!(all_rows(page(&w, 500)).len(), 2);
    for row in all_rows(page(&w, 500)) {
        assert_eq!(row.parts.as_slice(), [core::RowPart::Unknown]);
    }
    read(&mut w, 501, query(&[2, 3], false));
    for _ in 0..2 {
        let (connector, ask) = w.domain.take_parts().expect("configured fixture");
        answer(&mut w, connector, &ask);
    }
    for row in all_rows(page(&w, 501)) {
        assert_eq!(
            row.parts.as_slice(),
            [core::RowPart::Failed(core::PartFailure::TooLarge), core::RowPart::Failed(core::PartFailure::Busy)]
        );
    }
    read(&mut w, 502, query(&[1, 2], false));
    let (connector, ask) = w.domain.take_parts().expect("configured fixture");
    assert_eq!(ask.kinds.len(), 2);
    let mut wrong = List::with_capacity(1);
    wrong.push(core::MadePart::Made(Box::new([]))).expect("configured fixture");
    w.send(root::Event::connector_up(
        connector,
        jig::Up::Parts(jig::parts::Up::Lines { token: ask.token, parts: wrong }),
    ));
    for row in all_rows(page(&w, 502)) {
        assert_eq!(
            row.parts.as_slice(),
            [
                core::RowPart::Failed(core::PartFailure::Unreadable),
                core::RowPart::Failed(core::PartFailure::Unreadable)
            ]
        );
    }
    read(&mut w, 503, query(&[2, 1], false));
    let (connector, ask) = w.domain.take_parts().expect("one connector for both kinds");
    assert_eq!(ask.kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>(), [2, 1]);
    answer(&mut w, connector, &ask);
    for row in all_rows(page(&w, 503)) {
        assert_eq!(
            row.parts.as_slice(),
            [
                core::RowPart::Failed(core::PartFailure::TooLarge),
                core::RowPart::Made(Box::from(row.chip.number.to_le_bytes()))
            ]
        );
    }
}

#[test]
fn pending_parts_hold_load_slots_and_a_closed_watch_drops_its_late_answer() {
    let mut w = world(1222);
    w.domain.script_parts();
    open(&mut w, 600, query(&[1], true));
    read(&mut w, 500, query(&[1], true));
    let (one, watch) = w.domain.take_parts().expect("configured fixture");
    let (two, read_ask) = w.domain.take_parts().expect("configured fixture");
    read(&mut w, 501, query(&[1], true));
    assert!(w.domain.take_parts().is_none(), "two pending answers fill the two load slots");
    assert!(!deliveries(&w).iter().any(|(_, value)| matches!(
        value,
        root::Delivery::Party(core::engine::party::Out::Read { reply, .. }) if *reply == ReplyTo::new(Token::new(501))
    )), "the read waits without a terminal");
    open(&mut w, 601, query(&[1, 99], true));
    assert_eq!(
        lines(&w, 601).lines.get(0).expect("busy watch row").parts.as_slice(),
        [core::RowPart::Failed(core::PartFailure::Busy), core::RowPart::Unknown]
    );
    assert!(w.domain.take_parts().is_none(), "a busy watch retains its row without asking");
    close(&mut w, 601);
    w.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Unwatch { watcher: Token::new(600) })));
    answer(&mut w, one, &watch);
    assert_eq!(count(&w, 600), 0, "no late delivery for a closed watch");
    assert!(deliveries(&w).iter().any(|(_, value)| matches!(value, root::Delivery::Party(core::engine::party::Out::WatchEnded { watcher, .. }) if watcher.raw() == 600)));
    let (source, waiting_read) = w.domain.take_parts().expect("the waiting read starts when the watch frees its slot");
    answer(&mut w, source, &waiting_read);
    assert_eq!(page(&w, 501).live.len(), 1);
    answer(&mut w, two, &read_ask);
    assert_eq!(page(&w, 500).live.len(), 1);
    let before = deliveries(&w).len();
    answer(&mut w, one, &watch);
    assert_eq!(deliveries(&w).len(), before, "a duplicate answer cannot reuse a retired slot");
    read(&mut w, 502, query(&[1], true));
    let (connector, ask) = w.domain.take_parts().expect("configured fixture");
    answer(&mut w, connector, &ask);
    assert_eq!(page(&w, 502).live.len(), 1);
    read(&mut w, 503, query(&[1], true));
    let (connector, ask) = w.domain.take_parts().expect("pending read");
    w.client_peer.as_mut().expect("reply owner").end_read(Token::new(503));
    answer(&mut w, connector, &ask);
    assert!(
        deliveries(&w).iter().all(|(_, value)| !matches!(value,
        root::Delivery::Party(core::engine::party::Out::Read { reply, .. }) if *reply == ReplyTo::new(Token::new(503)))),
        "an ended reply drops its late answer"
    );
    read(&mut w, 504, query(&[1], true));
    let (connector, ask) = w.domain.take_parts().expect("pending read");
    w.send(root::Event::Engine(core::Event::Party(core::engine::party::In::SignOut {
        reply_to: ReplyTo::new(Token::new(950)),
        sign_in: w.sign_in.expect("sign-in"),
    })));
    answer(&mut w, connector, &ask);
    assert!(deliveries(&w).iter().any(|(_, value)| matches!(value,
        root::Delivery::Party(core::engine::party::Out::Read { reply, answer: reads::Answer::None(reads::Why::SignedOut) })
            if *reply == ReplyTo::new(Token::new(504)))));
}

fn freed(world: &mut World, connector: u16) {
    world.send(root::Event::connector_up(connector, jig::Up::Parts(jig::parts::Up::Freed)));
}

#[test]
fn a_busy_watch_retries_when_core_read_slots_are_reclaimed_without_a_commit() {
    let mut w = world(1226);
    w.domain.script_parts();
    read(&mut w, 500, query(&[1], true));
    read(&mut w, 501, query(&[1], true));
    let (connector, first) = w.domain.take_parts().expect("first held read");
    let (_, second) = w.domain.take_parts().expect("second held read");
    let commit = w.domain.core().counters.deployment().commits;
    open(&mut w, 600, query(&[1, 99], true));
    let row = lines(&w, 600).lines.get(0).expect("busy watch row");
    let task = row.chip.number;
    assert_eq!(row.parts.as_slice(), [core::RowPart::Failed(core::PartFailure::Busy), core::RowPart::Unknown]);
    ack(&mut w, 600);
    freed(&mut w, connector);
    assert!(w.domain.take_parts().is_none(), "no making while core slots are full");
    assert_eq!(count(&w, 600), 1);

    answer(&mut w, connector, &first);
    let (source, retry) = w.domain.take_parts().expect("reclaim marks the busy watch without a commit");
    assert_eq!(source, connector);
    assert!(w.domain.take_parts().is_none());
    answer(&mut w, source, &retry);
    assert_eq!(count(&w, 600), 2);
    let row = lines(&w, 600).lines.get(0).expect("retried watch row");
    assert_eq!(row.chip.number, task);
    assert_eq!(row.parts.as_slice(), [core::RowPart::Made(Box::from(task.to_le_bytes())), core::RowPart::Unknown]);
    ack(&mut w, 600);
    answer(&mut w, connector, &second);
    assert!(w.domain.take_parts().is_none(), "a successful making no longer waits on core slots");
    assert_eq!(w.domain.core().counters.deployment().commits, commit);
}

#[test]
fn a_busy_watch_yields_the_reclaimed_slot_to_a_waiting_read() {
    let mut w = world(1234);
    w.domain.script_parts();
    read(&mut w, 500, query(&[1], true));
    read(&mut w, 501, query(&[1], true));
    let (source, first) = w.domain.take_parts().expect("first held read");
    let (_, second) = w.domain.take_parts().expect("second held read");
    read(&mut w, 502, query(&[1], true));
    open(&mut w, 600, query(&[1, 99], true));
    assert_eq!(
        lines(&w, 600).lines.get(0).expect("busy row").parts.as_slice(),
        [core::RowPart::Failed(core::PartFailure::Busy), core::RowPart::Unknown,]
    );
    ack(&mut w, 600);
    assert!(w.domain.take_parts().is_none(), "nothing makes while the slots are held");

    answer(&mut w, source, &first);
    let (source, third) = w.domain.take_parts().expect("the waiting read gets the first freed slot");
    assert!(w.domain.take_parts().is_none(), "the watch cannot make yet");
    assert_eq!(count(&w, 600), 1);
    answer(&mut w, source, &third);
    assert_eq!(page(&w, 502).live.len(), 1, "the first making was the read, not the watch");
    let (source, remade) = w.domain.take_parts().expect("room with no waiting read marks the watch");
    answer(&mut w, source, &remade);
    assert_eq!(count(&w, 600), 2);
    ack(&mut w, 600);
    answer(&mut w, source, &second);
    assert!(w.domain.take_parts().is_none());
    close(&mut w, 600);
}

fn answer_part(world: &mut World, connector: u16, ask: &core::PartsAsk, part: core::MadePart) {
    assert_eq!((ask.rows.len(), ask.kinds.len()), (1, 1));
    world.send(root::Event::connector_up(
        connector,
        jig::Up::Parts(jig::parts::Up::Lines { token: ask.token, parts: List::from_boxed(Box::new([part])) }),
    ));
}

#[test]
fn connector_freed_marks_only_its_busy_watch_even_with_a_shared_subject() {
    let mut w = world(1227);
    w.domain.script_parts();
    let commit = w.domain.core().counters.deployment().commits;
    let ask = query(&[1, 3], true);
    open(&mut w, 600, ask.clone());
    let (one, first) = w.domain.take_parts().expect("busy watch's other connector");
    let (two, busy) = w.domain.take_parts().expect("refusing connector");
    assert_ne!(one, two);
    answer(&mut w, two, &busy);
    open(&mut w, 601, ask);
    let (one_again, healthy_one) = w.domain.take_parts().expect("same query's first connector");
    let (two_again, healthy_two) = w.domain.take_parts().expect("same query's second connector");
    assert_eq!((one_again, two_again), (one, two));
    answer(&mut w, one, &healthy_one);
    let made = core::MadePart::Made(Box::from([9]));
    answer_part(&mut w, two, &healthy_two, made.clone());
    ack(&mut w, 601);

    assert_eq!(count(&w, 600), 0, "the first making still awaits its other connector");
    answer(&mut w, one, &first);
    let row = lines(&w, 600).lines.get(0).expect("partial delivery");
    assert_eq!(row.parts.get(1), Some(&core::RowPart::Failed(core::PartFailure::Busy)));
    ack(&mut w, 600);
    assert!(w.domain.take_parts().is_none(), "no new making before Freed");
    freed(&mut w, one);
    assert!(w.domain.take_parts().is_none(), "another connector cannot free the refusal");

    freed(&mut w, two);
    let (one_again, retry_one) = w.domain.take_parts().expect("Freed marks the busy watch");
    let (two_again, retry_two) = w.domain.take_parts().expect("the busy part is remade");
    assert_eq!((one_again, two_again), (one, two));
    assert!(w.domain.take_parts().is_none(), "no making for the healthy watch on that same query");
    answer(&mut w, one, &retry_one);
    answer_part(&mut w, two, &retry_two, made);
    let row = lines(&w, 600).lines.get(0).expect("retried watch row");
    assert_eq!(row.parts.get(1), Some(&core::RowPart::Made(Box::from([9]))));
    ack(&mut w, 600);
    freed(&mut w, two);
    assert!(w.domain.take_parts().is_none(), "neither watch is waiting after success");
    assert_eq!((count(&w, 600), count(&w, 601)), (2, 1));
    assert_eq!(w.domain.core().counters.deployment().commits, commit);
}

#[test]
fn connector_freed_does_not_remake_a_completed_read() {
    let mut w = world(1228);
    w.domain.script_parts();
    read(&mut w, 500, query(&[3], true));
    let (connector, ask) = w.domain.take_parts().expect("read asks the connector once");
    answer(&mut w, connector, &ask);
    assert!(w.domain.take_parts().is_none(), "a busy read must not ask again");
    assert_eq!(page(&w, 500).live.get(0).unwrap().parts.as_slice(), [core::RowPart::Failed(core::PartFailure::Busy)]);
    let deliveries_before = deliveries(&w).len();
    freed(&mut w, connector);
    assert!(w.domain.take_parts().is_none());
    assert_eq!(deliveries(&w).len(), deliveries_before);
}

#[test]
fn a_nothing_part_is_distinct_from_a_failed_load() {
    let mut w = world(1229);
    w.domain.script_parts();
    read(&mut w, 500, query(&[5, 4], true));
    let (connector, ask) = w.domain.take_parts().expect("one connector for both parts");
    let mut parts = root::parts::make(&ask);
    *parts.get_mut(1).unwrap() = core::MadePart::Failed(core::PartFailure::Unreadable);
    w.send(root::Event::connector_up(connector, jig::Up::Parts(jig::parts::Up::Lines { token: ask.token, parts })));
    assert_eq!(
        page(&w, 500).live.get(0).unwrap().parts.as_slice(),
        [core::RowPart::Nothing, core::RowPart::Failed(core::PartFailure::Unreadable)]
    );
}

pub(super) fn note(world: &mut World, task: u64, name: u64, recalled: Option<u32>) {
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::notes_input(notes::Event::Write {
        owner: Token::new(800 + name),
        recalled,
        entry: notes::New {
            name,
            scope: notes::Scope::Goal { project: 1, goal: task },
            description: b"a part input".as_slice().into(),
            body: b"note".as_slice().into(),
            references: List::with_capacity(0),
            author: notes::Author::Party { party: 1 },
        },
    })));
}

#[test]
fn notes_and_connector_records_mark_only_the_queries_naming_their_inputs_without_activity() {
    let mut w = world(1223);
    let task = w.task();
    open(&mut w, 600, query(&[1], true));
    open(&mut w, 601, query(&[4], true));
    ack(&mut w, 600);
    ack(&mut w, 601);
    let activity = fixtures::live_row(&w, task).last_activity;
    note(&mut w, task, 700, None);
    assert_eq!(count(&w, 600), 2);
    assert_eq!(count(&w, 601), 1, "no notes input");
    ack(&mut w, 600);
    note(&mut w, task, 700, Some(1));
    assert_eq!(count(&w, 600), 3, "edited notes mark too");
    ack(&mut w, 600);
    w.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::notes_input(notes::Event::Edit {
        owner: Token::new(1500),
        party: 1,
        name: 700,
        scope: notes::Scope::Goal { project: 1, goal: task },
        change: notes::Change::Delete { recalled: 2 },
    })));
    assert_eq!(count(&w, 600), 4, "deleted notes mark too");
    ack(&mut w, 600);
    let mut numbers = List::with_capacity(1);
    numbers.push(task).expect("configured fixture");
    w.send(root::Event::connector_up(2, jig::Up::Parts(jig::parts::Up::Marked { tasks: numbers.clone() })));
    assert_eq!(count(&w, 600), 4, "another connector cannot mark this kind's records");
    w.send(root::Event::connector_up(1, jig::Up::Parts(jig::parts::Up::Marked { tasks: numbers })));
    assert_eq!(count(&w, 600), 5);
    assert_eq!(count(&w, 601), 1);
    assert_eq!(fixtures::live_row(&w, task).last_activity, activity, "notes never move task activity");
    close(&mut w, 600);
    close(&mut w, 601);
}

#[test]
fn delegate_notes_mark_the_requester_and_delegate_lines_touch_its_row() {
    let mut kinds = root::parts::kinds();
    kinds[0].inputs.notes = false;
    kinds[0].inputs.delegates = false;
    kinds[3].inputs.delegates = true;
    let mut w = configured_world(1225, kinds);
    let assigned = w.assigned.as_ref().expect("parent");
    let run = (assigned.task, assigned.attempt);
    let mut member = fixtures::member(&w, tasks::Executor::Agent { charter: 1 }, b"delegate");
    member.tracked = Some(1);
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let child = fixtures::delegate(&mut w, run, 1, member);
    open(&mut w, 600, query(&[1], true));
    open(&mut w, 601, query(&[4], true));
    assert_eq!(lines(&w, 600).lines.get(0).expect("requester's row").chip.number, run.0);
    ack(&mut w, 600);
    ack(&mut w, 601);
    note(&mut w, child, 701, None);
    assert_eq!(count(&w, 600), 2, "the requester declares delegate_notes, not notes");
    assert_eq!(count(&w, 601), 1, "a delegate's notes are not its line");
    ack(&mut w, 600);
    note(&mut w, child, 701, Some(1));
    assert_eq!(count(&w, 600), 3);
    ack(&mut w, 600);
    w.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::notes_input(notes::Event::Edit {
        owner: Token::new(1501),
        party: 1,
        name: 701,
        scope: notes::Scope::Goal { project: 1, goal: child },
        change: notes::Change::Delete { recalled: 2 },
    })));
    assert_eq!(count(&w, 600), 4);
    ack(&mut w, 600);
    request(
        &mut w,
        42,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task: child, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    assert_eq!(count(&w, 601), 2, "a delegate touched marks its requester's row for delegates");
    ack(&mut w, 600);
    ack(&mut w, 601);
    request(
        &mut w,
        43,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: child,
                reason: b"end delegate".as_slice().into(),
                grace: None,
            },
        ),
    );
    assert!(w.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(child)))));
    ack(&mut w, 600);
    ack(&mut w, 601);
    let received = count(&w, 600);
    note(&mut w, child, 702, None);
    assert_eq!(count(&w, 600), received + 1, "an ended delegate's notes still mark its live requester");
    close(&mut w, 600);
    close(&mut w, 601);
}

mod gathering {
    use super::*;
    use jig_core_world::fixtures::{CONNECTOR, PROJECT, ask};
    use jig_domain_authority as authority;
    use jig_domain_people as people;
    use jig_test_profile::fixtures::people_member;

    const PREVIEW: u32 = 16; // The gathering's bounded delegate line prefix.
    const PAST_PREVIEW: u32 = PREVIEW + 1;
    const DEPENDENCY_PAIR: u32 = 2; // The prerequisite and its dependent.
    const EXECUTOR_KINDS: u32 = 3; // Agent, application procedure and gathering.
    const BATCH: u32 = 8; // The party store's batch ceiling.
    const DELEGATE_BUDGET: u64 = 10; // Room for the fixture agent to run.
    const PROCEDURE: u32 = 1;
    const GATHERING_LABEL: u32 = 73;
    const WATCH: u64 = 600;
    const READ: u64 = 500;
    const CREATE: u8 = 40;
    const DELEGATE: u8 = 41;
    const PART: u32 = 1; // The fixture kind that observes delegate changes.

    fn make(world: &mut World, key: u8, op: jig::ops::Op) -> (u64, u64) {
        ask(world, key, people::PartyIntent::one(jig::requests::ApplicationScope::Project(PROJECT), op));
        let Some(people::Reply::Outcome(people::Outcome::Created { first, last, .. })) = world.people_answers.last()
        else {
            panic!("the party's tasks were not made: {:?}", world.people_answers.last());
        };
        (*first, *last)
    }

    fn scenario(seed: u64, count: u32) -> (World, u64, u64, u64) {
        let (mut config, mut limits) = fixture(seed, false);
        config.core.parts = root::parts::kinds();
        let engine = &mut limits.engine;
        let delegate_room = count.max(DEPENDENCY_PAIR);
        let tree_tasks = delegate_room + 1; // The gathering also lives in its tree.
        engine.tasks.tasks = tree_tasks + 1; // The initial chat is a separate root.
        engine.tasks.project_tasks = engine.tasks.tasks;
        engine.tasks.tree_tasks = tree_tasks;
        engine.tasks.delegates = delegate_room;
        engine.tasks.batch = BATCH.min(count);
        engine.tasks.inbox_messages = engine.tasks.tasks;
        engine.tasks.inbox_bytes = engine.tasks.inbox_messages * engine.tasks.result_bytes;
        engine.people.batch = engine.tasks.batch;
        engine.authority.batch = engine.tasks.batch;
        engine.authority.executors = EXECUTOR_KINDS;
        engine.tasks.executor_kinds = EXECUTOR_KINDS;
        engine.documents.executors = EXECUTOR_KINDS;
        jig_core_world::peers::journal(&mut limits);

        let delegation = authority::Delegation {
            kinds: Box::new([
                authority::Executor::Charter(1),
                authority::Executor::Procedure(PROCEDURE),
                authority::Executor::Procedure(core::GATHERING),
            ]),
            tasks: tree_tasks,
            depth: 2, // The party creates a gathering which can delegate once.
        };
        config.core.defaults.rules.ceiling.delegation.clone_from(&delegation);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        policy.ceiling.delegation.clone_from(&delegation);
        policy.roles[0].authority.delegation = delegation;
        let mut world = World::new(Setup { seed, configuration: Some(config), limits, ..Setup::default() });
        fixtures::finish_chat(&mut world, 0, b"free the worker for the prerequisite");

        // Fund the ordinary delegates and leave room for application work.
        let budget = u64::from(delegate_room + 1) * DELEGATE_BUDGET;
        let mut parent = people_member(b"gather goals", budget);
        parent.executor = people::TaskExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING };
        parent.flags.ended_by = people::EndedBy::Requester;
        parent.label = GATHERING_LABEL;
        parent.authority.delegation = people::Delegation {
            kinds: Box::new([people::Executor::Charter(1), people::Executor::Procedure(PROCEDURE)]),
            tasks: delegate_room,
            depth: 1,
        };
        let (task, _) =
            make(&mut world, CREATE, jig::ops::Op::Create { batch: jig::ops::Batch::People(Box::new([parent])) });
        let batch = Box::new([people_member(b"prerequisite", DELEGATE_BUDGET)]);
        let (first, _) = make(&mut world, DELEGATE, jig::ops::Op::Delegate { task, batch });
        let mut dependent = people_member(b"dependent", DELEGATE_BUDGET);
        dependent.dependencies = Box::new([people::Dependency::Existing(first)]);
        let mut last = first;
        let mut key = DELEGATE;
        let mut remaining = count - 1;
        while remaining != 0 {
            key += 1;
            let size = remaining.min(BATCH);
            let batch = vec![dependent.clone(); skein_lib::usize_of(size)].into_boxed_slice();
            (_, last) = make(&mut world, key, jig::ops::Op::Delegate { task, batch });
            remaining -= size;
        }
        (world, task, first, last)
    }

    fn gathering_query() -> d::TaskQuery {
        d::TaskQuery { label: Some(GATHERING_LABEL), ..query(&[PART], true) }
    }

    fn read_ask(world: &mut World) -> core::PartsAsk {
        world.domain.script_parts();
        read(world, READ, gathering_query());
        let (connector, ask) = world.domain.take_parts().expect("gathering parts ask");
        answer(world, connector, &ask);
        ask
    }

    fn row_facts(ask: &core::PartsAsk, gathering: u64) -> &jig::parts::TaskFacts {
        ask.facts.iter().find(|facts| facts.task == gathering).expect("the gathering's facts")
    }

    fn delegate_facts(facts: &jig::parts::TaskFacts, task: u64) -> &jig::parts::RelatedTask {
        facts.delegates.iter().find(|delegate| delegate.number == task).expect("delegate facts")
    }

    #[test]
    fn gathering_parts_report_waiting_past_the_line_preview() {
        let (mut world, gathering, active, outside_preview) = scenario(1239, PAST_PREVIEW);
        let ask = read_ask(&mut world);
        let facts = row_facts(&ask, gathering);
        assert_eq!(facts.delegate_lines.len(), PREVIEW);
        assert!(!facts.delegate_lines.iter().any(|line| line.chip.number == outside_preview));
        assert!(delegate_facts(facts, outside_preview).waiting);
        assert!(!delegate_facts(facts, active).waiting);
    }

    #[test]
    fn a_dependency_result_clears_waiting_on_the_next_parts_ask() {
        let (mut world, gathering, _, dependent) = scenario(1238, DEPENDENCY_PAIR);
        world.client_peer = Some(ClientPeer::default());
        world.domain.script_parts();
        open(&mut world, WATCH, gathering_query());
        let (connector, before) = world.domain.take_parts().expect("initial watch ask");
        answer(&mut world, connector, &before);
        ack(&mut world, WATCH);
        fixtures::finish_chat(&mut world, 0, b"done");
        let (connector, after) = world.domain.take_parts().expect("refreshed watch ask");
        assert_eq!(
            [&before, &after].map(|ask| delegate_facts(row_facts(ask, gathering), dependent).waiting),
            [true, false]
        );
        answer(&mut world, connector, &after);
        close(&mut world, WATCH);
    }

    fn application_delegate(world: &mut World, gathering: u64) -> u64 {
        let env = world.env();
        let seed = jig_core_world::test_support::request_seed(
            world.domain.engine_mut(),
            &env.with(env.limits.engine),
            CONNECTOR,
            jig::procedures::SeedAsk::Repair { project: PROJECT },
        )
        .expect("a funded procedure seed");
        let number = seed.number();
        let context = world.domain.core().tasks.delegation(gathering).expect("gathering delegation");
        let child = fixtures::member(
            world,
            tasks::Executor::Procedure { connector: CONNECTOR, code: PROCEDURE },
            b"application work",
        );
        let mut make = seed
            .delegate(gathering, &context, CONNECTOR, PROCEDURE, child.spec, child.contract, Budgets::On)
            .expect("application delegate");
        let jig::procedures::Up::MakeApplicationDelegate { reply, .. } = &mut make else { panic!("a seeded delegate") };
        *reply = None;
        world.hold_procedures = true;
        world.send(root::Event::connector_up(CONNECTOR, jig::Up::Procedures(make)));
        number
    }

    #[test]
    fn gathering_parts_distinguish_application_delegates_without_counting_them() {
        const PARTY_DELEGATES: u32 = 1; // Only the prerequisite, no dependent.
        let (mut world, gathering, ordinary, _) = scenario(1240, PARTY_DELEGATES);
        let application = application_delegate(&mut world, gathering);
        let ask = read_ask(&mut world);
        let facts = row_facts(&ask, gathering);
        assert!(!delegate_facts(facts, ordinary).application_delegate);
        assert!(delegate_facts(facts, application).application_delegate);
        assert_eq!(facts.live_delegates, PARTY_DELEGATES);
    }
}

#[test]
fn a_read_keeps_the_mark_from_before_an_ending_its_store_snapshot_missed() {
    let mut w = world(1226);
    w.client_peer = None;
    w.reads = Some(jig_core_world::reads::Parties::new(w.store.applied));
    jig_core_world::reads::ask(&mut w, 500, reads::Read::Tasks { query: query(&[1], false), live: None, ended: None });
    let reads::Answer::Tasks(first) = jig_core_world::reads::latest(&w) else { panic!("first page") };
    let before = first.ended_mark;
    w.reads.as_mut().expect("read party").hold_loads = true;
    jig_core_world::reads::ask(&mut w, 501, reads::Read::Tasks { query: query(&[1], false), live: None, ended: None });
    for request in w.reads.as_mut().expect("read party").complete() {
        w.store.ask(request);
    }
    // Take the real store's answer, then let the ending commit before that answer reaches the core.
    let mut snapshot = w.store.answers();
    assert_eq!(snapshot.len(), 1);
    let jig_test_store::Up::Root(answer) = snapshot.pop().expect("store snapshot") else { panic!("read terminal") };
    crate::parking::finish_and_close(&mut w, 0, b"ended after the snapshot", 59);
    w.send(answer);
    let reads::Answer::Tasks(page) = jig_core_world::reads::latest(&w) else { panic!("snapshot page") };
    assert_eq!(page.ended_mark, before);
    let reads::EndedGroup::Rows { rows, .. } = &page.ended else { panic!("ended snapshot") };
    assert!(rows.is_empty(), "this load missed the ending");
    w.reads.as_mut().expect("read party").hold_loads = false;
    jig_core_world::reads::ask(&mut w, 502, reads::Read::Tasks { query: query(&[1], false), live: None, ended: None });
    let reads::Answer::Tasks(after) = jig_core_world::reads::latest(&w) else { panic!("current page") };
    assert!(after.ended_mark > before);
}

#[test]
fn forgetting_and_retention_advance_the_ended_mark_when_the_index_rows_go() {
    for forgotten in [true, false] {
        let mut w = crate::retention::world(1227, forgotten);
        let record = crate::retention::finish(&mut w);
        w.client_peer = Some(ClientPeer::default());
        open(&mut w, 600, query(&[], false));
        let before = lines(&w, 600).ended_mark;
        ack(&mut w, 600);
        crate::retention::read(&mut w, &record);
        if !forgotten {
            crate::retention::at(&mut w, &record, 31);
            crate::retention::pass(&mut w);
            crate::retention::at(&mut w, &record, 366);
            crate::retention::pass(&mut w);
        }
        assert_eq!(crate::retention::indexes(&w, record.number), 0);
        assert!(lines(&w, 600).ended_mark > before, "erased ended index: forgotten={forgotten}");
        close(&mut w, 600);
    }
}

fn ended_work_query() -> d::TaskQuery {
    d::TaskQuery { phase: Some(d::PhaseClass::Ended), ..crate::ended_indexes::work_query() }
}

#[test]
fn project_work_marks_follow_unlisted_puts_and_erases() {
    const WATCH: u64 = 600;
    const READ: u64 = 500;
    const SEED: u64 = 1228;
    const OTHER_PROJECT: u32 = 2;
    for (indexed, forgotten) in [(true, true), (true, false), (false, true)] {
        let mut w = if !forgotten {
            crate::retention::work_world_in_two_projects(SEED)
        } else if indexed {
            crate::retention::work_world(SEED, forgotten)
        } else {
            crate::retention::world(SEED, forgotten)
        };
        w.client_peer = Some(ClientPeer::default());
        let query = ended_work_query();
        let listed = d::TaskQuery { work_roots: false, ..query.clone() };
        read(&mut w, READ, listed.clone());
        let listed_before = page(&w, READ).ended_mark;
        open(&mut w, WATCH, query.clone());
        let before = lines(&w, WATCH).ended_mark;

        let record = crate::retention::finish(&mut w);
        assert!(!record.flags.listed);
        let index = crate::retention::work_index(&record);
        assert_eq!(w.store.rows.contains_key(&index), indexed);
        read(&mut w, READ, query.clone());
        let after_put = page(&w, READ).ended_mark;
        assert_eq!(count(&w, WATCH), 1, "changes wait behind the first delivery");
        ack(&mut w, WATCH);
        assert_eq!(after_put, lines(&w, WATCH).ended_mark);
        assert_eq!(after_put > before, indexed);
        let rows = all_rows(page(&w, READ));
        assert_eq!(rows.len(), usize::from(indexed));
        let full = rows.first().map(|line| (**line).clone());
        read(&mut w, READ, listed.clone());
        assert_eq!(page(&w, READ).ended_mark, listed_before);

        crate::retention::read(&mut w, &record);
        let before_erase = if forgotten {
            ack(&mut w, WATCH);
            after_put
        } else {
            let full = full.expect("indexed work root before shrink");
            assert!(!full.summary_only);
            ack(&mut w, WATCH);
            let own = jig_test_profile::fixtures::own_tasks();
            read(&mut w, READ, own.clone());
            let own_before = page(&w, READ).ended_mark;
            let other = d::TaskQuery { project: Some(OTHER_PROJECT), ..query.clone() };
            read(&mut w, READ, other.clone());
            let other_before = page(&w, READ).ended_mark;

            crate::retention::at(&mut w, &record, 31);
            crate::retention::pass(&mut w);
            assert!(!crate::retention::has(&w, record.number));
            assert!(w.store.rows.contains_key(&index), "the summary is still indexed");
            let after_shrink = lines(&w, WATCH).ended_mark;
            assert!(after_shrink > after_put, "watch reports the shrink before the next page read");
            read(&mut w, READ, query.clone());
            assert_eq!(page(&w, READ).ended_mark, after_shrink);
            let rows = all_rows(page(&w, READ));
            let [summary] = rows.as_slice() else { panic!("one indexed work root after shrink") };
            assert!(summary.summary_only);
            assert_eq!(summary.chip.number, record.number);
            assert_eq!(summary.chip.title, full.chip.title);
            assert_eq!(summary.chip.details.ending, full.chip.details.ending);
            assert_eq!(summary.ended_at, full.ended_at);
            assert_summary_line_on_wire(summary);
            read(&mut w, READ, own);
            assert!(page(&w, READ).ended_mark > own_before, "the requester group also changes");
            let rows = all_rows(page(&w, READ));
            let [own_line] = rows.as_slice() else { panic!("one indexed task for the requester") };
            assert!(own_line.summary_only);
            read(&mut w, READ, listed.clone());
            assert_eq!(page(&w, READ).ended_mark, listed_before);
            read(&mut w, READ, other.clone());
            assert_eq!(page(&w, READ).ended_mark, other_before);

            ack(&mut w, WATCH);
            crate::retention::at(&mut w, &record, 366);
            crate::retention::pass(&mut w);
            read(&mut w, READ, other);
            assert_eq!(page(&w, READ).ended_mark, other_before);
            after_shrink
        };
        assert!(!w.store.rows.contains_key(&index));
        read(&mut w, READ, query);
        let after_erase = page(&w, READ).ended_mark;
        assert!(after_erase > before_erase, "erase advances the work mark, even for an absent key");
        assert_eq!(after_erase, lines(&w, WATCH).ended_mark);
        let no_rows: [&d::TaskLine; 0] = [];
        assert_eq!(all_rows(page(&w, READ)), no_rows);
        if indexed {
            read(&mut w, READ, listed);
            assert_eq!(page(&w, READ).ended_mark, listed_before);
        }
        close(&mut w, WATCH);
    }
}

fn assert_summary_line_on_wire(line: &d::TaskLine) {
    use jig_client_protocol_wire::{self as wire, Record as _};
    let encoded = jig_protocol_engine_clients::translate::task_line(line, &wire::CEILINGS)
        .expect("summary translates")
        .encode(&wire::CEILINGS)
        .expect("summary encodes");
    let decoded =
        wire::TaskLine::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&encoded)).expect("summary decodes");
    assert!(decoded.summary_only);
}

#[test]
fn project_tracked_marks_follow_unlisted_puts_and_erases() {
    use crate::retention;
    use skein_lib::Duration;

    const READ: u64 = 500;
    const WATCH: u64 = 600;
    for forgotten in [true, false] {
        let mut w = retention::tracked_work_world(1230, forgotten, Duration::from_nanos(800 * retention::DAY));
        w.client_peer = Some(ClientPeer::default());
        let query = crate::ended_indexes::tracked_query(1);
        open(&mut w, WATCH, query.clone());
        let before = lines(&w, WATCH).ended_mark;

        let record = retention::finish(&mut w);
        assert!(!record.flags.listed);
        let index = retention::tracked_index(&record);
        assert!(w.store.rows.contains_key(&index));
        read(&mut w, READ, query.clone());
        let put = page(&w, READ).ended_mark;
        assert!(put > before);
        ack(&mut w, WATCH);
        assert_eq!(lines(&w, WATCH).ended_mark, put);

        retention::read(&mut w, &record);
        ack(&mut w, WATCH);
        let before_erase = if forgotten {
            put
        } else {
            retention::at(&mut w, &record, 31);
            retention::pass(&mut w);
            assert!(w.store.rows.contains_key(&index));
            read(&mut w, READ, query.clone());
            let shrunk = page(&w, READ).ended_mark;
            assert!(shrunk > put);
            assert_eq!(lines(&w, WATCH).ended_mark, shrunk);
            ack(&mut w, WATCH);
            retention::at(&mut w, &record, 366);
            retention::pass(&mut w);
            shrunk
        };
        assert!(!w.store.rows.contains_key(&index));
        read(&mut w, READ, query);
        let erased = page(&w, READ).ended_mark;
        assert!(erased > before_erase, "forgotten={forgotten}");
        assert_eq!(lines(&w, WATCH).ended_mark, erased);
        close(&mut w, WATCH);
        if forgotten {
            retention::pass(&mut w);
        }
    }
}

#[test]
fn a_shown_recipe_name_change_advances_the_ended_work_mark() {
    const WATCH: u64 = 600;
    const READ: u64 = 500;
    let mut w = crate::retention::work_world(1229, false);
    let task = w.task();
    w.hold_procedures = true;
    w.delegate();
    let child = w.procedure.expect("a live work member");
    let scope = jig::requests::ApplicationScope::Project(1);
    request(
        &mut w,
        75,
        jig_domain_people::PartyIntent::one(scope, jig::ops::Op::Move { task: child, reason: Box::new([]) }),
    );
    let moved = fixtures::live_row(&w, child);
    assert_eq!((moved.requester, moved.work), (tasks::Party::Person(1), task));
    crate::retention::finish(&mut w);
    let mut recipes = w.domain.core().work(task).expect("detached member keeps the recipes live").clone();
    w.client_peer = Some(ClientPeer::default());
    let query = ended_work_query();
    open(&mut w, WATCH, query.clone());
    let before = lines(&w, WATCH).ended_mark;
    ack(&mut w, WATCH);
    read(&mut w, READ, query.clone());
    let initial = all_rows(page(&w, READ));
    assert_eq!(initial[0].recipes.as_ref().expect("shown names").shown, recipes.shown);
    assert_eq!(page(&w, READ).ended_mark, before);

    recipes.revision += 1;
    recipes.shown = b"New work name".as_slice().into();
    w.send(root::Event::Engine(core::Event::Application(core::engine::application::In::MoveRecipes {
        root: task,
        recipes: Box::new(recipes),
    })));
    read(&mut w, READ, query);
    let after = page(&w, READ);
    let rows = all_rows(after);
    assert_eq!(rows[0].recipes.as_ref().expect("moved names").shown.as_ref(), b"New work name");
    assert!(after.ended_mark > before);
    assert_eq!(after.ended_mark, lines(&w, WATCH).ended_mark);
    close(&mut w, WATCH);
}

#[test]
fn ended_marks_cover_endings_between_deliveries_ended_inputs_and_restart() {
    let mut w = world(1224);
    open(&mut w, 600, query(&[1], false));
    let first = lines(&w, 600).ended_mark;
    let ended = w.task();
    crate::parking::finish_and_close(&mut w, 0, b"ended", 59);
    let chat = fixtures::chat(&w, 1, b"transient".as_slice().into());
    request(&mut w, 41, chat);
    crate::parking::finish_and_close(&mut w, 0, b"ended between deliveries", 60);
    assert_eq!(count(&w, 600), 1, "changes coalesce behind the first delivery");
    ack(&mut w, 600);
    let ended_mark = lines(&w, 600).ended_mark;
    assert!(ended_mark > first);
    assert!(lines(&w, 600).lines.is_empty());
    ack(&mut w, 600);
    note(&mut w, ended, 700, None);
    let input_mark = lines(&w, 600).ended_mark;
    assert!(input_mark > ended_mark, "an ended row's notes move its group mark");
    ack(&mut w, 600);
    w.send(root::Event::connector_up(
        1,
        jig::Up::Parts(jig::parts::Up::Marked { tasks: List::from_boxed(Box::new([ended])) }),
    ));
    let records_mark = lines(&w, 600).ended_mark;
    assert!(records_mark > input_mark, "an ended row's records move its group mark");
    close(&mut w, 600);
    read(&mut w, 500, query(&[], true));
    assert_eq!(page(&w, 500).ended_mark, 0, "no ended group");
    let floor = w.domain.core().counters.deployment().commits + 1;
    let (mut config, _) = fixture(1224, false);
    config.core.parts = root::parts::kinds();
    w.restart_with(config);
    read(&mut w, 501, query(&[1], false));
    assert!(page(&w, 501).ended_mark >= floor);
    assert!(page(&w, 501).ended_mark >= records_mark);
}
