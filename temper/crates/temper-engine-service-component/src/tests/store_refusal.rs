//! A refusal in the engine's store route, before anything is sent to the store.
use super::fixtures;
use crate::store::route::Up;
use crate::{CommitStop, End, LoadKind, LoadRefusal, LoadTable, LoadWhy, Note, RouteStop, Stop};
use jig_domain_core::{engine::store, reads};
use skein_lib::{Queue, Token};
use temper_engine_domain as root;

#[test]
fn a_refused_read_answers_busy_without_unlinking_the_worker() {
    let (mut service, chat) = fixtures::claimed_chat();
    let channel = Token::new(7);
    assert_eq!(service.engine_domain().expect("live engine").worker_channel(0), Some(channel));
    let engine = service.engine.as_mut().expect("live engine");
    let slots = engine.env.limits.loads.loads;
    let room = jig_domain_core::read_slots(slots).saturating_add(slots);
    // Route a whole batch without processing a store answer, including the first load past the room.
    let refused = Token::new(u64::from(room));
    for number in 0..=room {
        let request = root::StoreRequest::Engine(store::Out::Load {
            load: Token::new(u64::from(number)),
            range: store::Range::Read(Box::new(reads::Range {
                party: 1,
                scope: reads::Scope::Task { task: chat.task },
                after: None,
                backwards: false,
                rows: 1,
                bytes: 4096,
            })),
        });
        crate::route::request(engine, root::Request::Store(request));
    }
    let Some(Up::Root(answer)) = engine.store.routed.iter().next() else {
        panic!("the refused read must be queued as a root answer");
    };
    let root::Event::Store(root::StoreInput::Engine(store::In::Loaded {
        load,
        result: store::Answer::Failed(store::Failure::Busy),
    })) = answer.as_ref()
    else {
        panic!("the refused read must be answered Busy, got {answer:?}");
    };
    assert_eq!(*load, refused);
    assert_eq!(engine.store.routed.len(), 1);
    fixtures::turn(&mut service);
    assert_eq!(service.end(), None);
    assert_eq!(service.engine_domain().expect("live engine").worker_channel(0), Some(channel));
    let engine = service.engine.as_ref().expect("live engine");
    assert!(!engine.workers.host.closed());
    assert!(engine.store.routed.is_empty(), "the store answer pass took the refusal");
    let mut refusal = None;
    for note in service.notes().iter() {
        let Note::StoreRequestRefused(note) = note else { continue };
        assert!(refusal.replace(*note).is_none(), "one refusal note");
    }
    assert_eq!(
        refusal,
        Some(LoadRefusal {
            kind: LoadKind::Read,
            load: refused,
            task: Some(chat.task),
            why: LoadWhy::Full { table: LoadTable::Read, held: room, room },
        })
    );
}

#[test]
fn a_refused_commit_stops_through_the_roots_uncommitted_policy() {
    let mut service = fixtures::ready();
    service.notes().clear();
    let engine = service.engine.as_mut().expect("live engine");
    let mut issued = Queue::with_capacity(2);
    root::try_step(&mut engine.domain, &engine.env, fixtures::period(2)).expect("journal a change");
    root::release(&mut engine.domain, &engine.env, &mut issued);
    let Some(root::Request::Store(root::StoreRequest::Commit { number, .. })) = issued.pop() else {
        panic!("root issued a commit");
    };
    assert!(issued.is_empty());
    // Keep the journal's real commit number, but hand routing a write it cannot translate.
    crate::route::request(
        engine,
        root::Request::Store(root::StoreRequest::Commit {
            number,
            writes: Box::new([root::Write::Erase(root::Key::Wires)]),
        }),
    );
    assert!(engine.end.is_none(), "routing does not step the root or stop it inline");
    crate::engine::answer(engine);
    root::release(&mut engine.domain, &engine.env, &mut issued);
    let Some(root::Request::Stop) = issued.pop() else {
        panic!("Uncommitted made the root request a stop");
    };
    assert_eq!(
        service.end(),
        Some(&End::Stopped(Stop::CommitFailed { number, why: CommitStop::Route(RouteStop::Erase) }))
    );
    assert!(service.notes().is_empty(), "the commit only prints its stop line");
}
