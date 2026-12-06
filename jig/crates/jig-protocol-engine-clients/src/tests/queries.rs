use super::fixtures;
use crate::translate::watches;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::{documents as d, engine::party};
use jig_domain_tasks as t;
use skein_lib::Token;
const QUERY_PROJECT: u32 = 3;
const QUERY_ROOT: u64 = 7;
const QUERY_PARENT: u64 = 8;
const QUERY_REQUESTER: u64 = 9;
const QUERY_WATCHER: Token = Token::new(11);
const QUERY_SIGN_IN: u64 = 41;
fn wire_query() -> w::TaskQuery {
    w::TaskQuery {
        parts: skein_lib::List::with_capacity(0),
        project: Some(QUERY_PROJECT),
        requester: Some(w::Requester::Person(w::RequesterPerson { value: QUERY_REQUESTER })),
        root: Some(QUERY_ROOT),
        parent: Some(QUERY_PARENT),
        label: Some(5),
        phase: Some(w::PhaseClass::Held),
        executor: Some(w::ExecutorKind::Person),
        tracked: Some(true),
        work_roots: true,
        order: w::QueryOrder::Priority,
    }
}

#[test]
fn a_task_query_subject_reaches_the_core_with_its_keys() {
    let subject = w::Subject::Tasks(w::SubjectTasks { query: wire_query(), window: 2 });
    let bytes = subject.encode(&w::CEILINGS).unwrap();
    let subject = w::Subject::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&bytes)).unwrap();
    let Some(party::In::Watch { watcher, sign_in, subject, window }) =
        watches::watch(QUERY_WATCHER, QUERY_SIGN_IN, subject, 32)
    else {
        panic!("watch")
    };
    assert_eq!((watcher, sign_in, window), (QUERY_WATCHER, QUERY_SIGN_IN, d::Window { rows: 2, after: None }));
    let d::Watched::Query { query } = subject else { panic!("task query") };
    assert_eq!(query.project, Some(QUERY_PROJECT));
    assert_eq!(query.requester, Some(t::Party::Person(QUERY_REQUESTER)));
    assert_eq!((query.root, query.parent, query.label), (Some(QUERY_ROOT), Some(QUERY_PARENT), Some(5)));
    assert_eq!(
        (query.phase, query.executor, query.tracked, query.order),
        (Some(d::PhaseClass::Held), Some(d::ExecutorKind::Person), Some(true), d::QueryOrder::Priority)
    );
    assert!(query.work_roots);
}

#[test]
fn a_task_query_rejects_live_and_ended_cursors_for_the_other_selector() {
    use jig_domain_core_vocabulary::reads;
    for work_roots in [false, true] {
        let query = w::TaskQuery { work_roots, ..wire_query() };
        let mut exchange = fixtures::read_exchange();
        let (_, _, read) =
            exchange.read(&w::Read::Tasks(w::ReadTasks { query: query.clone(), live: None, ended: None }));
        let reads::Read::Tasks { query: core_query, .. } = read else { panic!("tasks read") };
        assert_eq!(core_query.work_roots, work_roots);
        let scope = reads::Scope::Tasks { query: core_query.clone() };
        for cursor in [
            reads::Cursor::Live {
                scope: scope.clone(),
                after: d::Cursor::Number { number: QUERY_ROOT },
                store_after: None,
            },
            reads::Cursor::Store { scope, after: None },
        ] {
            let held =
                w::Cursor { value: crate::translate::cursor::encode(&cursor, w::CEILINGS.cursor_value).unwrap() };
            let (live, ended) =
                if let reads::Cursor::Live { .. } = &cursor { (Some(held), None) } else { (None, Some(held)) };
            let mut matching = fixtures::read_exchange();
            let (_, _, read) = matching.read(&w::Read::Tasks(w::ReadTasks {
                query: query.clone(),
                live: live.clone(),
                ended: ended.clone(),
            }));
            let (live_cursor, ended_cursor) = if live.is_some() { (Some(cursor), None) } else { (None, Some(cursor)) };
            assert_eq!(read, reads::Read::Tasks { query: core_query.clone(), live: live_cursor, ended: ended_cursor });

            let mismatched = w::Read::Tasks(w::ReadTasks {
                query: w::TaskQuery { work_roots: !work_roots, ..query.clone() },
                live,
                ended,
            });
            let mut exchange = fixtures::read_exchange();
            let owner = exchange.send(crate::Message::Read(fixtures::owned_read(
                w::Owner::Jig,
                jig_client_protocol_wire::VERSION,
                fixtures::encoded_read(&mismatched),
            )));
            exchange.authenticate();
            assert!(exchange.out.is_empty(), "a mismatched cursor did not reach core");
            assert_eq!(exchange.read_answer(owner), fixtures::read_none(w::ReadNone::Unknown));
        }
    }
}
#[test]
fn the_listed_work_cursor_still_decodes_but_only_the_work_key_can_resume() {
    use crate::translate::{cursor, reads as wire_reads};
    use jig_domain_core_vocabulary::{Key, reads};

    // A previous request body: project 3, work_roots on, number order, no live
    // cursor. The held v2 owner cursor has a listed key for label 5 at time 30.
    let previous = b"\x00\x01\x00\x00\x00\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\
        \x00\x01\x00\x00\x00\x63\x00\x02\
        \x9b\x3d\x7f\xc1\x92\xdb\x7f\xcf\x0d\xee\x9a\xe2\x0b\x39\x90\x20\
        \xf0\x5a\x80\xe5\xec\x3e\x2d\x99\x32\x67\x30\x93\xd2\x5b\x72\xe2\
        \x00\x01\x0f\x01\x00\x00\x00\x03\x00\x00\x00\x00\x00\x00\x00\
        \x00\x00\x00\x00\x00\x00\x00\x00\x01\x01\x00\x00\x00\x00\x23\
        \x01\x01\x14\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x00\x00\x00\x00\x00\x05\
        \xff\xff\xff\xff\xff\xff\xff\xe1\x00\x00\x00\x00\x00\x00\x00\x08";
    let query = d::TaskQuery {
        parts: skein_lib::List::with_capacity(0),
        project: Some(QUERY_PROJECT),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: true,
        order: d::QueryOrder::Number,
    };
    let listed =
        Key::Tasks(t::Key::EndedByProject { project: QUERY_PROJECT, label: 5, ended_at: t::Newest::of(30), task: 8 });
    let scope = reads::Scope::Tasks { query: query.clone() };
    let old = reads::Cursor::Store { scope: scope.clone(), after: Some(reads::Position::Owner(listed.clone())) };
    assert_eq!(
        wire_reads::decode(previous, &w::CEILINGS),
        Ok(reads::Read::Tasks { query: query.clone(), live: None, ended: Some(old.clone()) })
    );
    assert!(!reads::ended::position(&query, &listed), "the core rejects the position, not the wire decoder");

    let key = Key::Tasks(t::Key::EndedWorkByProject { project: QUERY_PROJECT, ended_at: t::Newest::of(30), task: 8 });
    assert!(reads::ended::position(&query, &key));
    let work = reads::Cursor::Store { scope, after: Some(reads::Position::Owner(key)) };
    let old = cursor::encode(&old, w::CEILINGS.cursor_value).unwrap();
    let new = cursor::encode(&work, w::CEILINGS.cursor_value).unwrap();
    let header = size_of::<u16>() + crate::cursor_v2::LAYOUT.len();
    assert_eq!(old.as_ref(), &previous[previous.len() - old.len()..]);
    assert_eq!(new[..header], old[..header]);
    assert_eq!(cursor::decode(&new), Some(work));
}

#[test]
fn a_tracked_index_position_round_trips_in_a_task_cursor() {
    use crate::translate::cursor;
    use jig_domain_core_vocabulary::{Key, reads};

    let query = d::TaskQuery {
        parts: skein_lib::List::with_capacity(0),
        project: Some(QUERY_PROJECT),
        requester: None,
        root: None,
        parent: None,
        label: Some(5),
        phase: Some(d::PhaseClass::Ended),
        executor: None,
        tracked: Some(true),
        work_roots: false,
        order: d::QueryOrder::Ended,
    };
    let key =
        Key::Tasks(t::Key::EndedTrackedByProject { project: QUERY_PROJECT, ended_at: t::Newest::of(30), task: 8 });
    let tracked =
        reads::Cursor::Store { scope: reads::Scope::Tasks { query }, after: Some(reads::Position::Owner(key)) };
    let encoded = cursor::encode(&tracked, w::CEILINGS.cursor_value).expect("encode tracked cursor");
    assert_eq!(cursor::decode(&encoded), Some(tracked));
}

#[test]
fn a_task_query_without_the_key_converts_to_default_off() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;
    let query = w::TaskQuery { work_roots: false, ..wire_query() };
    let read =
        crate::translate::reads::read(w::Read::Tasks(w::ReadTasks { query: query.clone(), live: None, ended: None }))
            .unwrap();
    let jig_domain_core_vocabulary::reads::Read::Tasks { query: core_query, .. } = read else { panic!("tasks query") };
    let cursor = crate::generated::cursor::query_to_record(&core_query).unwrap();
    for (text, name, field, current_bytes) in [
        (w::CLIENT_SCHEMA, b"TaskQuery".as_slice(), " work_roots:", query.encode(&w::CEILINGS).unwrap()),
        (
            jig_protocol_engine_clients_codec::SCHEMA,
            b"Query".as_slice(),
            ", work_roots:",
            cursor.encode(&crate::cursor_v2::CEILINGS).unwrap(),
        ),
    ] {
        // Both add the bool at the end of the record. Remove the declaration and its byte.
        let (before, tail) = text.split_once(field).unwrap();
        let end = tail.find(['}', '\n']).unwrap();
        let mut previous = Buffer::with_capacity(u32::try_from(text.len()).unwrap());
        previous.put(before.as_bytes()).unwrap();
        previous.put(&tail.as_bytes()[end..]).unwrap();
        let previous = schema::parse(previous.as_slice()).unwrap();
        let current = schema::parse(text.as_bytes()).unwrap();
        let old_root = previous.root(name, None).unwrap();
        let new_root = current.root(name, None).unwrap();
        let plan = Plan::between(Mode::Read, &previous, old_root, &[], &current, new_root, &[]).unwrap();
        let mut work = Workspace::new();
        assert!(work.fit(&plan));
        let (last, old_bytes) = current_bytes.split_last().unwrap();
        assert_eq!(*last, 0, "default-off encoding");
        let mut converted = Buffer::with_capacity(u32::try_from(current_bytes.len()).unwrap());
        plan.convert(old_bytes, &mut converted, &mut work).unwrap();
        assert_eq!(converted.as_slice(), current_bytes.as_ref(), "absent key writes false");
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one passage follows admission, both row groups, delivery and continuation")]
fn task_parts_keep_their_places_across_pages_deliveries_and_continuations() {
    use crate::translate;
    use jig_domain_core_vocabulary::reads;
    use skein_lib::{List, Reader};
    let limits = fixtures::wire();
    let asks = List::from_boxed(Box::new([
        d::PartAsk { owner: 99, kind: 1, version: 2 },
        d::PartAsk { owner: 9, kind: 1, version: 2 },
        d::PartAsk { owner: 9, kind: 2, version: 2 },
        d::PartAsk { owner: 9, kind: 1, version: 3 },
    ]));
    let expected_query = d::TaskQuery {
        parts: asks.clone(),
        work_roots: true,
        order: d::QueryOrder::Number,
        ..fixtures::tasks_document().query
    };
    let mut wire_asks = List::with_capacity(4);
    for ask in &asks {
        wire_asks
            .push(w::PartAsk { owner: w::Family { number: ask.owner }, kind: ask.kind, version: ask.version })
            .unwrap();
    }
    let query = w::TaskQuery {
        parts: wire_asks,
        project: expected_query.project,
        requester: None,
        root: expected_query.root,
        parent: expected_query.parent,
        label: expected_query.label,
        phase: None,
        executor: None,
        tracked: expected_query.tracked,
        work_roots: expected_query.work_roots,
        order: w::QueryOrder::Number,
    };
    let value = w::Read::Tasks(w::ReadTasks { query: query.clone(), live: None, ended: None });
    for (core_parts, expected_parts) in [
        (
            [d::RowPart::Made(Box::from([255, 0, 1])), d::RowPart::Unknown],
            [
                w::RowPart::Value(w::Owned {
                    owner: w::Owner::Family(w::Family { number: 9 }),
                    version: 2,
                    record: Box::from([255, 0, 1]),
                }),
                w::RowPart::Unknown,
            ],
        ),
        (
            [d::RowPart::Failed(d::PartFailure::Busy), d::RowPart::Failed(d::PartFailure::TooLarge)],
            [
                w::RowPart::Failed(w::PartFailed { why: w::PartFailure::Busy }),
                w::RowPart::Failed(w::PartFailed { why: w::PartFailure::TooLarge }),
            ],
        ),
        (
            [d::RowPart::Failed(d::PartFailure::Unreadable), d::RowPart::Unknown],
            [w::RowPart::Failed(w::PartFailed { why: w::PartFailure::Unreadable }), w::RowPart::Unknown],
        ),
        ([d::RowPart::Nothing, d::RowPart::Unknown], [w::RowPart::Nothing, w::RowPart::Unknown]),
    ] {
        let mut exchange = fixtures::read_exchange();
        let (owner, reply, core_read) = exchange.read(&value);
        let reads::Read::Tasks { query: core_query, .. } = core_read else { panic!("task query") };
        assert_eq!(
            core_query.parts.as_slice(),
            &[d::PartAsk { owner: 9, kind: 1, version: 2 }, d::PartAsk { owner: 9, kind: 2, version: 2 },]
        );
        let mut lines = fixtures::tasks_document();
        lines.query = core_query.clone();
        lines.ended_mark = 73;
        lines.lines.get_mut(0).unwrap().parts = List::from_boxed(Box::new(core_parts));
        let cursor = reads::Cursor::Live {
            scope: reads::Scope::Tasks { query: core_query.clone() },
            after: d::Cursor::Number { number: 7 },
            store_after: None,
        };
        exchange.release_read(
            reply,
            reads::Answer::Tasks(Box::new(reads::TaskPage {
                live: lines.lines.clone(),
                live_next: Some(cursor.clone()),
                ended_mark: 73,
                ended: reads::EndedGroup::Rows { rows: lines.lines.clone(), next: Some(cursor), cut: false },
            })),
        );
        let w::ReadAnswer::Value(answer) = exchange.read_answer(owner) else { panic!("value") };
        let w::ReadValue::Tasks(page) =
            w::ReadValue::decode(&limits, &mut Reader::new(answer.record.as_ref())).unwrap()
        else {
            panic!("tasks")
        };
        assert_eq!(page.ended_mark, 73);
        let w::EndedGroup::Rows(ended) = &page.ended else { panic!("ended group") };
        let slots = translate::parts::plan(&asks, &fixtures::settings());
        let w::DeliveryValue::Tasks(delivery) =
            watches::delivery(&d::Document::Lines(lines), 2, &[], &slots, &limits).unwrap()
        else {
            panic!("delivery")
        };
        assert_eq!(delivery.ended_mark, 73);
        for bytes in [page.live.as_ref(), ended.rows.as_ref(), delivery.rows.as_ref()] {
            let mut reader = Reader::new(bytes);
            let bytes = skein_codec::piece::split(&mut reader).unwrap().unwrap();
            let row = w::TaskLine::decode(&limits, &mut Reader::new(&bytes)).unwrap();
            let [w::RowPart::NotServed(first), a, b, w::RowPart::NotServed(last)] = row.parts.as_slice() else {
                panic!("parts in order")
            };
            assert_eq!([a, b], [&expected_parts[0], &expected_parts[1]]);
            assert_eq!((&first.owner), &w::Owner::Family(w::Family { number: 99 }));
            assert_eq!((&last.owner), &w::Owner::Family(w::Family { number: 9 }));
            let ranges = &first.served;
            assert_eq!(ranges, (&last.served));
            assert_eq!(ranges.len(), 2);
            let family = ranges.get(1).unwrap();
            assert_eq!(((&family.owner), family.first, family.last), ((&last.owner), 2, 2));
        }
        let continuation = page.live_after.as_ref().unwrap().clone();
        let reads::Cursor::Live { scope: reads::Scope::Tasks { query: held }, .. } =
            translate::cursor::decode(continuation.value.as_ref()).unwrap()
        else {
            panic!("query cursor")
        };
        assert_eq!(held, expected_query);
        let next = w::Read::Tasks(w::ReadTasks { query: query.clone(), live: Some(continuation), ended: None });
        let (_, _, read) = exchange.read(&next);
        let reads::Read::Tasks {
            query: next_query,
            live: Some(reads::Cursor::Live { scope: reads::Scope::Tasks { query: next_scope }, .. }),
            ..
        } = read
        else {
            panic!("continuation")
        };
        assert_eq!(next_query, core_query);
        assert_eq!(next_scope, core_query);
    }
}

const WAITING_ROLE: u32 = 2;
#[test]
fn a_task_document_carries_its_label_flags_activity_and_oldest_waiting_entry() {
    let limits = fixtures::wire_limits();
    let mut source = fixtures::task_with_hold();
    source.label = 5;
    source.flags = t::Flags {
        ended_by: t::EndedBy::Result,
        conversation: true,
        listed: true,
        retention: t::Retention::ForgottenOnceRead,
    };
    source.last_activity = skein_lib::Wall::from_nanos(13);
    source.waits_on = d::WaitsOn::Party {
        whom: jig_domain_people::Whom::Role { project: QUERY_PROJECT, role: WAITING_ROLE },
        entries: 3,
        task: QUERY_ROOT,
        kind: jig_domain_people::EntryKind::Question { message: fixtures::NUMBER },
    };
    let value = crate::translate::task::document(&source, &[], &limits).unwrap();
    assert_eq!(
        (value.label, value.flags.conversation, value.flags.listed, (&value.flags.retention), value.last_activity),
        (5, true, true, &w::Retention::ForgottenOnceRead, 13)
    );
    let w::WaitsOn::Party(wait) = &value.waits_on else { panic!("party") };
    let w::Whom::Role(whom) = &wait.whom else { panic!("role") };
    assert_eq!((whom.project, whom.role), (QUERY_PROJECT, WAITING_ROLE));
    assert_eq!((wait.entries, wait.task, (&wait.kind)), (3, QUERY_ROOT, &w::WaitedFor::Question));
}

#[test]
fn a_task_line_carries_the_first_wait_and_the_independent_nearest_bound() {
    use jig_domain_core_vocabulary::{AtBound, Bound, Nearest, Wait, WaitKind, WaitObject};
    use jig_domain_people::EntryKind;
    use skein_lib::Wall;

    let mut source = fixtures::tasks_document();
    let line = source.lines.get_mut(0).unwrap();
    line.wait = Some(Wait {
        task: 71,
        kind: WaitKind::Party,
        object: WaitObject::Entry { kind: EntryKind::PersonTask, at: t::EscalationHolder::Person(29) },
        since: Wall::from_nanos(31),
        bound: Bound::At { at: Wall::from_nanos(101), then: AtBound::PassUp },
        hears: Some(t::EscalationHolder::Task(73)),
        deferral: None,
    });
    line.nearest = Some(Nearest { at: Wall::from_nanos(59), then: AtBound::Hold, kind: WaitKind::Resource });
    let record = crate::translate::queries::line(line, &fixtures::wire_limits()).unwrap();
    assert_eq!(
        record.wait,
        Some(w::Wait {
            task: 71,
            kind: w::WaitKind::Party,
            object: w::WaitObject::Entry(w::WaitEntry {
                kind: w::WaitedFor::PersonTask,
                number: 71,
                at: w::EscalationHolder::Person(w::EscalationHolderPerson { value: 29 }),
            }),
            since: 31,
            bound: w::WaitBound::At(w::WaitAtBound { at: 101, then: w::AtBound::PassUp }),
            hears: Some(w::EscalationHolder::Task(w::EscalationHolderTask { value: 73 })),
            deferral: None,
        })
    );
    assert_eq!(record.nearest, Some(w::Nearest { at: 59, then: w::AtBound::Hold, kind: w::WaitKind::Resource }));
}

#[test]
fn task_line_work_names_and_closer_facts_reach_the_client_through_the_wire() {
    use jig_client_domain::contract as c;
    use skein_lib::Reader;
    let mut source = fixtures::tasks_document();
    let line = source.lines.get_mut(0).unwrap();
    let names = d::task_tree::WorkRecipes {
        name: b"review".as_slice().into(),
        source: Box::new([255, 0]),
        revision: 37,
        shown: "Révision".as_bytes().into(),
    };
    line.work = line.chip.number;
    line.recipe = Some(b"start".as_slice().into());
    line.recipes = Some(names.clone());
    let limits = fixtures::wire_limits();
    line.closer = true;
    line.ordinary_delegates = d::OrdinaryDelegates { done: 2, running: 1, waiting: 3, total: 7 };
    let bytes = crate::translate::task_line(line, &limits).unwrap().encode(&limits).unwrap();
    let decoded = w::TaskLine::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    let client = jig_client_protocol_link::translate::queries::line(&decoded, &fixtures::client_limits()).unwrap();
    assert!(!client.summary_only, "a live line with recipe names is not a summary");
    assert_eq!((client.work, client.recipe), (line.work, line.recipe.clone()));
    assert!(client.closer);
    assert_eq!(client.ordinary_delegates, c::OrdinaryDelegates { done: 2, running: 1, waiting: 3, total: 7 });
    assert_eq!(
        client.recipes,
        Some(c::WorkRecipes { name: names.name, source: names.source, revision: names.revision, shown: names.shown })
    );

    let old = jig_client_test_records::task_line_record();
    let client = jig_client_protocol_link::translate::queries::line(&old, &fixtures::client_limits()).unwrap();
    assert!(!client.closer);
    assert_eq!(
        client.ordinary_delegates,
        c::OrdinaryDelegates { done: old.delegates_done, total: old.delegates_total, ..c::OrdinaryDelegates::ZERO }
    );
}

#[test]
fn a_summary_only_task_line_crosses_both_client_layouts() {
    use jig_client_protocol_link::translate::queries;
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};

    let mut source = fixtures::tasks_document();
    let line = source.lines.get_mut(0).unwrap();
    line.chip.phase = d::PhaseLine::Ended;
    line.ended_at = Some(line.changed);
    line.chip.details.ended_at = line.ended_at;
    line.summary_only = true;
    let limits = fixtures::wire_limits();
    let client_limits = fixtures::client_limits();
    let bytes = crate::translate::task_line(line, &limits).unwrap().encode(&limits).unwrap();
    let row = w::TaskLine::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    let summary = queries::line(&row, &client_limits).unwrap();
    assert!(summary.summary_only, "the client can distinguish the retained summary");

    let text = w::CLIENT_SCHEMA;
    let tail = " summary_only: bool = false }";
    let previous = text.replace(tail, " }");
    assert_ne!(previous, text, "TaskLine appends a default-false flag");
    let previous = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(text.as_bytes()).unwrap();
    let old = previous.root(b"TaskLine", None).unwrap();
    let new = current.root(b"TaskLine", None).unwrap();
    let to_old = Plan::between(Mode::Read, &current, new, &[], &previous, old, &[]).unwrap();
    let to_new = Plan::between(Mode::Read, &previous, old, &[], &current, new, &[]).unwrap();
    let mut work = Workspace::new();
    let room = u32::try_from(bytes.len()).unwrap();
    let mut prior = Buffer::with_capacity(room);
    assert!(work.fit(&to_old));
    to_old.convert(&bytes, &mut prior, &mut work).unwrap();
    assert_eq!(prior.as_slice(), &bytes[..bytes.len() - 1], "an old reader gets the rest of the line unchanged");
    let mut upgraded = Buffer::with_capacity(room);
    assert!(work.fit(&to_new));
    to_new.convert(prior.as_slice(), &mut upgraded, &mut work).unwrap();
    let row = w::TaskLine::decode(&limits, &mut Reader::new(upgraded.as_slice())).unwrap();
    let client = queries::line(&row, &client_limits).unwrap();
    assert!(!client.summary_only, "the old layout supplies false for the missing flag");
    assert_eq!(client, jig_client_domain::contract::TaskLine { summary_only: false, ..summary });
}
