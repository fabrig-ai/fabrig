//! Kept repository rows meet the setup host (temper/docs/design/protocol/setup/owned-repositories.md, 2).
use super::*;

const FORGE: u16 = 1;
const ORG: &[u8] = b"work";
const NAME: &[u8] = b"copied";
const ADDRESS: &[u8] = b"https://source.invalid/upstream/starter";
// The protocol assigns the first destination id one.
const DESTINATION_ID: u64 = 1;

fn host() -> crate::Service {
    host_with(false, false)
}
fn host_with_local(keep_local: bool) -> crate::Service {
    host_with(keep_local, false)
}
/// A connected local Forgejo; with `script`, its plans played by the test.
fn host_with(keep_local: bool, script: bool) -> crate::Service {
    let mut service = configured_with(script);
    let engine = service.engine.as_mut().unwrap();
    // Connection sequencing has its own tests; making starts at its connected seam.
    if !keep_local {
        engine.setup.lifecycle.reconcile.remove(&FORGE);
    }
    root::step(
        &mut engine.domain,
        &engine.env,
        root::Event::Forge(Box::new(domain::Event::Connection {
            forge: FORGE,
            state: domain::Connection::Connected { id: 42, login: b"temper".as_slice().into() },
        })),
    );
    service
}
fn row(name: &[u8], from: domain::MakeFrom) -> domain::RepositoryMaking {
    domain::RepositoryMaking {
        key: domain::MakingKey { forge: FORGE, org: ORG.into(), name: name.into() },
        from,
        into: None,
        asked: Wall::EPOCH,
        copying: false,
        state: domain::MakingState::Waiting,
    }
}
fn copy() -> domain::RepositoryMaking {
    row(NAME, domain::MakeFrom::Copy { address: ADDRESS.into() })
}
fn restore(service: &mut crate::Service, row: domain::RepositoryMaking) {
    let engine = service.engine.as_mut().unwrap();
    root::step(
        &mut engine.domain,
        &engine.env,
        root::Event::Forge(Box::new(domain::Event::Restore { record: domain::Stored::Making(row) })),
    );
}
fn begin_row(service: &mut crate::Service, row: domain::RepositoryMaking) -> Token {
    let key = row.key.clone();
    restore(service, row);
    lifecycle::advance(service.engine.as_mut().unwrap());
    run_for(service.engine.as_ref().unwrap(), &key).unwrap()
}
fn held_row(service: &mut crate::Service) -> (Token, domain::MakingKey) {
    let row = copy();
    let key = row.key.clone();
    restore(service, row);
    let engine = service.engine.as_mut().unwrap();
    let token = engine.setup.core.name();
    engine
        .setup
        .core
        .runs_mut()
        .insert(
            token,
            Run {
                forge: FORGE,
                kind: Kind::Making,
                internal: true,
                extra: RunExtra {
                    making: Some(key.clone()),
                    words: None,
                    first: None,
                    previous: engine.domain.forge_connection(FORGE),
                },
            },
        )
        .unwrap();
    (token, key)
}
fn need(engine: &mut crate::engine::Engine, run: Token, need: host::Need) {
    engine.setup.above.push(host::Event::Need { run, need });
    advance(engine);
}
#[test]
fn copying_never_reaches_the_records() {
    let mut service = host();
    let (run, _key) = held_row(&mut service);
    let engine = service.engine.as_mut().unwrap();
    need(
        engine,
        run,
        host::Need::Write { item: skein_forge_setup::item::Item::Copying, bytes: Secret::new(Box::from([1])) },
    );
    assert!(engine.setup.writes.is_empty(), "no credential write is staged for Copying");
    assert_eq!(item_record(skein_forge_setup::item::Item::Copying), None);
    let mut found = false;
    for event in &engine.events {
        if let root::Event::Forge(event) = event
            && let domain::Event::MakingCopying { .. } = event.as_ref()
        {
            found = true;
        }
    }
    assert!(found, "Copying is sent to the connector");
}
#[test]
fn a_busy_root_does_not_lose_an_end() {
    let mut service = host();
    let engine = service.engine.as_mut().unwrap();
    let key = copy().key;
    for event in [
        Box::new(domain::Event::MakingStarted { key: key.clone() }),
        Box::new(domain::Event::MakingCopying { key: key.clone() }),
        Box::new(domain::Event::MakingMade { key: key.clone(), id: DESTINATION_ID, branch: b"main".as_slice().into() }),
        Box::new(domain::Event::MakingStopped {
            key: key.clone(),
            failed: domain::MakingFailed {
                step: domain::MakeStep::Repository,
                reason: domain::MakeFailure::Taken,
                words: Box::new([]),
            },
        }),
        Box::new(domain::Event::MakingAdopt { key }),
    ] {
        while engine.events.pop().is_some() {}
        let expected = core::mem::discriminant(event.as_ref());
        crate::route::request(engine, root::Request::Busy(event));
        let Some(root::Event::Forge(returned)) = engine.events.pop() else { panic!("busy input is retained") };
        assert_eq!(core::mem::discriminant(returned.as_ref()), expected);
        let returned_key = if let domain::Event::MakingStarted { key } = returned.as_ref() {
            key
        } else if let domain::Event::MakingCopying { key } = returned.as_ref() {
            key
        } else if let domain::Event::MakingAdopt { key } = returned.as_ref() {
            key
        } else if let domain::Event::MakingMade { key, id, branch } = returned.as_ref() {
            assert_eq!((*id, branch.as_ref()), (DESTINATION_ID, b"main".as_slice()));
            key
        } else if let domain::Event::MakingStopped { key, failed } = returned.as_ref() {
            assert_eq!(
                failed,
                &domain::MakingFailed {
                    step: domain::MakeStep::Repository,
                    reason: domain::MakeFailure::Taken,
                    words: Box::new([]),
                }
            );
            key
        } else {
            panic!("making input")
        };
        assert_eq!(returned_key, &copy().key);
    }
}
fn run_for(engine: &crate::engine::Engine, key: &domain::MakingKey) -> Option<Token> {
    for (token, run) in engine.setup.core.runs() {
        if run.extra.making.as_ref() == Some(key) {
            return Some(*token);
        }
    }
    None
}
fn assert_not_busy(engine: &crate::engine::Engine) {
    for event in &engine.setup.above {
        if let host::Event::Stop { failure, .. } = event {
            assert_ne!(failure.why, reconcile::Why::Busy, "the pull must never start Busy");
        }
    }
}

#[test]
fn a_handover_answer_waits_while_a_row_runs() {
    let mut service = host_with_local(true);
    let engine = service.engine.as_mut().unwrap();
    // The box's connection event is still waiting for the root when the row is pulled.
    lifecycle::started(engine, FORGE);
    let read = lifecycle::take_read(engine).unwrap();
    let token = begin_row(&mut service, copy());
    let engine = service.engine.as_mut().unwrap();
    lifecycle::read(engine, FORGE, read.run, Ok(None));
    lifecycle::advance(engine);
    assert_eq!(engine.setup.core.runs().get(&token).unwrap().kind, Kind::Making);
    let FileStep::Read(Ok(None)) = engine.setup.core.local(FORGE).unwrap().file else {
        panic!("the handover answer waits for the copy");
    };
    assert!(!engine.setup.lifecycle_ready(engine), "the handover answer sleeps until the copy ends");
    assert_not_busy(engine);
}
