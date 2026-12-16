use crate::engine::Peer;
use crate::engine::store as engine_store;
use crate::tests::*;

fn note_row(name: u64, scope: notes::Scope, description: &[u8]) -> crate::reads::Row {
    stored_row(
        Record::Notes(notes::Record::Entry(notes::Entry {
            name,
            scope,
            description: skein_lib::bytes::copy_of(description),
            body: Box::new(*b"whole note body"),
            references: List::with_capacity(0),
            author: notes::Author::Party { party: 1 },
            revision: 7,
            changed: Wall::from_nanos(20),
        })),
        None,
    )
}

fn scoped(scope: notes::Scope, description: Option<&[u8]>, from: Option<crate::reads::Cursor>) -> crate::reads::Read {
    let description = match description {
        Some(bytes) => Some(skein_lib::bytes::copy_of(bytes)),
        None => None,
    };
    crate::reads::Read::ScopedNotes { scope, description, from }
}

#[test]
fn scoped_note_search_pages_preserve_filtered_positions_and_whole_query_identity() {
    let (mut core, mut limits) = watch_core();
    limits.documents.rows = 2;
    let scope = notes::Scope::Goal { project: 1, goal: 1 };
    let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) =
        read_start(&mut core, &limits, 10, scoped(scope.clone(), Some(b"warm"), None))
    else {
        panic!("notes load")
    };
    assert_eq!(
        range.scope,
        crate::reads::Scope::ScopedNotes { scope: scope.clone(), description: Some(Box::new(*b"warm")) }
    );
    let rows = Box::new([
        note_row(1, notes::Scope::Project { project: 1 }, b"warm project"),
        note_row(2, scope.clone(), b"different description"),
    ]);
    let after = crate::reads::row_key(&rows[1]).unwrap();
    let crate::reads::Answer::Page(first) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: Some(after.clone()) }),
    )
    .unwrap() else {
        panic!("bounded notes page")
    };
    assert!(first.rows.is_empty());
    assert_eq!(first.next, Some(crate::reads::Cursor::Store { scope: range.scope, after: Some(after.clone()) }));
    core.reclaim();
    for changed in [
        scoped(scope.clone(), Some(b"other"), first.next.clone()),
        scoped(notes::Scope::Project { project: 1 }, Some(b"warm"), first.next.clone()),
    ] {
        let Peer::Party(crate::engine::party::Out::Read { answer, .. }) = read_start(&mut core, &limits, 10, changed)
        else {
            panic!("mismatched cursor refused")
        };
        assert_eq!(answer, crate::reads::Answer::None(crate::reads::Why::Unknown));
    }
    let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) =
        read_start(&mut core, &limits, 10, scoped(scope.clone(), Some(b"warm"), first.next))
    else {
        panic!("next page")
    };
    assert_eq!(range.after, Some(after));
    let crate::reads::Answer::Page(last) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read {
            rows: Box::new([note_row(3, scope, b"slow to warm up")]),
            next: None,
        }),
    )
    .unwrap() else {
        panic!("last page")
    };
    assert_eq!(last.rows.len(), 1);
    let crate::reads::PageRow::Note(note) = last.rows.get(0).unwrap() else { panic!("note document") };
    assert_eq!((note.number, note.revision, note.body.bytes.as_ref()), (3, 7, b"whole note body".as_slice()));
    assert_eq!(last.next, None);
}

#[test]
fn resource_note_scope_preserves_literal_segments_and_exact_or_open_end() {
    let (mut core, limits) = watch_core();
    let scope = notes::Scope::Resources {
        project: 1,
        connector: 1,
        pattern: notes::Pattern {
            segments: Box::new([Box::<[u8]>::from(b"a".as_slice())]),
            last: notes::Last::Exact(Box::new(*b"b")),
        },
    };
    let open = notes::Scope::Resources {
        project: 1,
        connector: 1,
        pattern: notes::Pattern {
            segments: Box::new([Box::<[u8]>::from(b"a".as_slice())]),
            last: notes::Last::Open(Box::new(*b"b")),
        },
    };
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(&mut core, &limits, 10, scoped(scope.clone(), None, None))
    else {
        panic!("resource scope")
    };
    let crate::reads::Answer::Page(page) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read {
            rows: Box::new([note_row(2, scope, b"description"), note_row(1, open, b"description")]),
            next: None,
        }),
    )
    .unwrap() else {
        panic!("resource notes")
    };
    assert_eq!(page.rows.len(), 1);
    let crate::reads::PageRow::Note(note) = page.rows.get(0).unwrap() else { panic!("exact scope note") };
    assert_eq!(note.number, 2);
}

#[test]
fn scoped_note_reads_bound_the_query_before_retaining_it_and_recheck_the_role() {
    let (mut core, limits) = watch_core();
    let mut too_long = List::with_capacity(limits.notes.description_bytes + 1);
    for _ in 0..=limits.notes.description_bytes {
        too_long.push(0).unwrap();
    }
    let too_long = too_long.into_boxed();
    let mut too_many_segments = List::with_capacity(limits.notes.pattern_bytes + 1);
    for _ in 0..=limits.notes.pattern_bytes {
        too_many_segments.push(Box::<[u8]>::from([])).unwrap();
    }
    let too_many = notes::Scope::Resources {
        project: 1,
        connector: 1,
        pattern: notes::Pattern { segments: too_many_segments.into_boxed(), last: notes::Last::Exact(Box::new([])) },
    };
    for read in [scoped(notes::Scope::Project { project: 1 }, Some(&too_long), None), scoped(too_many, None, None)] {
        let Peer::Party(crate::engine::party::Out::Read { answer, .. }) = read_start(&mut core, &limits, 10, read)
        else {
            panic!("oversized query refused")
        };
        assert_eq!(answer, crate::reads::Answer::None(crate::reads::Why::Busy));
        assert!(core.loads.is_empty());
    }
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(&mut core, &limits, 10, scoped(notes::Scope::Deployment, None, None))
    else {
        panic!("deployment role admits")
    };
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Roles { project: people::DEPLOYMENT, holdings: Box::new([]) },
        &mut out,
    );
    assert_eq!(
        loaded_answer(
            &mut core,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Read {
                rows: Box::new([note_row(1, notes::Scope::Deployment, b"deployment")]),
                next: None
            })
        ),
        Some(crate::reads::Answer::None(crate::reads::Why::Unknown))
    );
}

#[test]
fn each_inbox_kind_selects_its_owner_objects_and_the_cursor_keeps_that_kind() {
    let (mut core, mut limits) = watch_core();
    limits.people.inbox_entries = 8;
    limits.documents.rows = 2;
    let reply_to = || ReplyTo::new(Token::new(1));
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: reply_to(), task: 1 });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            account: None,
            reply_to: reply_to(),
            task: 1,
            attempt: 7,
            resumed: false,
            budget: 10,
            writes: Box::new([]),
        },
    );
    send_task(
        &mut core,
        &limits,
        tasks::Event::Turn {
            refused: Box::new([]),
            reply_to: reply_to(),
            task: 1,
            attempt: 7,
            turn: 1,
            read: None,
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            cumulative: 1,
        },
    );
    assert_eq!(core.tasks.task(1).unwrap().replies().len(), 1, "the reply has an owner-issued activity position");
    let mut out = Queue::uncapped();
    let kinds = [
        people::EntryKind::Proposal { proposer: Proposer::Task(1), number: 1 },
        people::EntryKind::Escalation { revision: 1 },
        people::EntryKind::Question { message: 1 },
        people::EntryKind::PersonTask,
        people::EntryKind::Reply { message: 1 },
    ];
    let mut entries = List::with_capacity(5);
    for (i, kind) in kinds.into_iter().enumerate() {
        entries
            .push(people::Entry {
                task: 1,
                project: 1,
                whom: people::Whom::Person(1),
                kind,
                at: Wall::from_nanos(u64::try_from(i).unwrap() + 1),
            })
            .unwrap();
    }
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Waiting {
            first_questions: 0,
            source: people::NeedSource::Task(1),
            entries: entries.into_boxed(),
        },
        &mut out,
    );
    core.people.remember_result(
        &limits.people,
        1,
        people::ResultRef { task: 100, project: 1, at: Wall::from_nanos(6), position: 1, forgettable: None },
    );
    for (group, expected) in [
        (crate::reads::Group::Proposals, InboxObject::Proposal { proposer: Proposer::Task(1), number: 1 }),
        (crate::reads::Group::Escalations, InboxObject::Escalation { revision: 1 }),
        (crate::reads::Group::Questions, InboxObject::Question { message: 1 }),
        (crate::reads::Group::PersonTasks, InboxObject::PersonTask),
        (crate::reads::Group::Results, InboxObject::Result { position: 1 }),
        (crate::reads::Group::Replies, InboxObject::Reply { message: 1 }),
    ] {
        let mut from = None;
        let mut found = List::with_capacity(8);
        for _ in 0_u32..8 {
            let held = read_start(
                &mut core,
                &limits,
                10,
                crate::reads::Read::Inbox {
                    group,
                    filter: crate::reads::Filter { project: Some(1), goal: None },
                    from,
                },
            );
            let Peer::Party(crate::engine::party::Out::Read { answer: crate::reads::Answer::Page(page), .. }) = held
            else {
                assert!(group.updates(), "needs never load a store page");
                break;
            };
            for row in &page.rows {
                let crate::reads::PageRow::Inbox(entry) = row else { panic!("inbox row") };
                found.push(entry.object).unwrap();
            }
            from = page.next;
            match &from {
                Some(crate::reads::Cursor::Live { .. }) => {}
                Some(crate::reads::Cursor::Store { .. }) => {
                    assert!(group.updates(), "needs end without a store continuation");
                    break;
                }
                Some(
                    crate::reads::Cursor::Waits { .. }
                    | crate::reads::Cursor::Processes { .. }
                    | crate::reads::Cursor::Output { .. },
                ) => panic!("an inbox read cannot give another query's cursor"),
                None => break,
            }
        }
        assert_eq!(found.into_boxed().as_ref(), [expected], "{group:?} selects its exact owner kind");
    }
}

#[test]
fn stored_inbox_kind_filter_keeps_an_empty_page_cursor_and_refuses_a_different_kind() {
    let (mut core, limits) = watch_core();
    let mut owner = core.tasks.task(1).unwrap().clone();
    owner.number = 100;
    owner.requester = tasks::Party::Person(1);
    owner.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::new([]),
    }));
    owner.result_position = 1;
    owner.ended_at = Some(Wall::from_nanos(10));
    let object = InboxObject::Result { position: 1 };
    let update = tasks::Update { party: 1, at: Wall::from_nanos(10), task: 100, object: tasks::UpdateObject::Result };
    let mut row = stored_row(Record::Tasks(tasks::Stored::Update(update)), Some(owner));
    row.inbox = Some(Cursor::Inbox { task: 100, object, at: Some(Wall::from_nanos(10)) });
    let position = crate::reads::row_key(&row).unwrap();
    let filter = crate::reads::Filter { project: Some(1), goal: None };
    let scope = crate::reads::Scope::Inbox { group: crate::reads::Group::Replies, filter };
    let Peer::Store(engine_store::Out::Load { load, .. }) = read_start(
        &mut core,
        &limits,
        10,
        crate::reads::Read::Inbox {
            group: crate::reads::Group::Replies,
            filter,
            from: Some(crate::reads::Cursor::Store { scope, after: None }),
        },
    ) else {
        panic!("stored replies")
    };
    let crate::reads::Answer::Page(first) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: Some(position.clone()) }),
    )
    .unwrap() else {
        panic!("filtered page")
    };
    assert!(first.rows.is_empty());
    core.reclaim();
    let Peer::Party(crate::engine::party::Out::Read { answer, .. }) = read_start(
        &mut core,
        &limits,
        10,
        crate::reads::Read::Inbox { group: crate::reads::Group::Results, filter, from: first.next.clone() },
    ) else {
        panic!("different query refused")
    };
    assert_eq!(answer, crate::reads::Answer::None(crate::reads::Why::Unknown));
    let Peer::Store(engine_store::Out::Load { range: engine_store::Range::Read(range), .. }) = read_start(
        &mut core,
        &limits,
        10,
        crate::reads::Read::Inbox { group: crate::reads::Group::Replies, filter, from: first.next },
    ) else {
        panic!("same query continues")
    };
    assert_eq!(range.after, Some(position));
}

#[test]
fn a_read_before_the_people_child_is_ready_stays_unknown() {
    let (mut core, limits) = watch_core();
    core.people =
        people::Domain::new(&limits.people, Box::new([]), core.settings.configured().deployment_provider, Box::new([]));
    core.people.start_restore(Wall::EPOCH);
    let Peer::Party(crate::engine::party::Out::Read { answer, .. }) =
        read_start(&mut core, &limits, 10, crate::reads::Read::Frame)
    else {
        panic!("read refused before people restore")
    };
    assert_eq!(answer, crate::reads::Answer::None(crate::reads::Why::Unknown));
}
