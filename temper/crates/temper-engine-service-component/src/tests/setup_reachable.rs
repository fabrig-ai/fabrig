//! Picker host routing, with the same scripted HTTP face as the writing plans.

use super::*;
use temper_client_protocol_wire::v1::Record;

fn reached(service: &mut crate::Service) -> domain::ReachableAnswer {
    for _ in 0_u32..service.engine.as_ref().unwrap().events.len() {
        if let Some(root::Event::Forge(event)) = service.engine.as_mut().unwrap().events.pop()
            && let domain::Event::ReachableAnswered { answer, .. } = *event
        {
            return answer;
        }
    }
    panic!(
        "reachable terminal: runs {:?}, queued {:?}",
        service.engine.as_ref().unwrap().setup.core.runs(),
        service.engine.as_ref().unwrap().events
    )
}
/// One repository of the picker's page, as the Reachable plan hands it back.
fn reached_row(id: u64, name: &[u8], private: bool) -> skein_forge_setup::reachable::Reached {
    skein_forge_setup::reachable::Reached {
        id,
        owner_id: 10,
        owner: b"acme".as_slice().into(),
        name: name.into(),
        private,
    }
}
// What a picker page does on the forge (the admin's check, the token it lists with, the page and limit it asks,
// the rows without push access it drops, `more` read before the drop) is skein's: skein-forge-setup's reachable
// tests (with_no_admin_token_the_api_token_reads_the_cap_then_one_page,
// a_row_without_push_is_dropped_and_the_rest_keep_their_order, more_is_read_before_the_rows_are_dropped,
// listing_page_sizes_obey_configured_and_advertised_bounds). temper's part is the plan it asks for, the limit its
// Given holds, what it answers the plan's reads with, and the page it makes of the plan's end.
#[test]
fn reachable_on_a_connected_forgejo_reads_its_kept_tokens_and_answers_the_plans_page() {
    use skein_forge_setup::item::Item as I;
    let mut config = picker_config();
    config.limits.picker.page = 2;
    let mut service =
        fixtures::configured_service(config, &fixtures::seeds(), None, fixtures::forge_runtime()).unwrap();
    fixtures::replace_store(&mut service, fixtures::records_store());
    Plays::script(&mut service);
    load_records(service.engine.as_mut().unwrap());
    advance(service.engine.as_mut().unwrap());
    let engine = service.engine.as_mut().unwrap();
    let host::Kind::Forgejo(given) = &engine.setup.served.get(&1).unwrap().kind else { panic!("Forgejo") };
    assert_eq!(given.limits.reachable, 2, "the picker's page size is the plan's limit");
    public::reachable(engine, 1, Token::new(90), None, 1);
    let (run, plan) = Plays::next(&mut service);
    assert_eq!(
        plan,
        host::Plan::Reachable { forge: 1, installation: None, page: core::num::NonZeroU32::new(1).unwrap() }
    );
    // No admin token is kept on a connected forge: the plan falls back to the API token.
    assert!(Plays::read(&mut service, run, I::AdminToken).is_none());
    assert_eq!(Plays::read(&mut service, run, I::ApiToken).unwrap().expose(), b"api-token");
    // The plan dropped the row without push access, and read `more` before it did.
    let rows = Box::new([reached_row(41, b"app", true)]);
    Plays::end(&mut service, host::Event::Done { run, outcome: reconcile::Outcome::Reachable { rows, more: true } });
    let domain::ReachableAnswer::Page(page) = reached(&mut service) else { panic!("Forgejo page") };
    assert_eq!(page.rows.len(), 1);
    assert!(page.more);
    assert_eq!((page.rows[0].id, page.rows[0].owner_id, page.rows[0].private), (41, 10, true));
    assert_eq!((page.rows[0].owner.as_ref(), page.rows[0].name.as_ref()), (b"acme".as_slice(), b"app".as_slice()));
    assert!(service.engine.as_ref().unwrap().setup.core.runs().is_empty());
}

fn picker_client(service: &mut crate::Service, bearer: &[u8]) -> fixtures::http::Peer {
    use jig_client_protocol_wire as j;
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let engine = service.engine.as_mut().unwrap();
    let limits = &engine.clients.env.limits.wire;
    let request =
        w::Requesting { request: w::Request::Reachable(w::Reachable { forge: 1, installation: None, page: 1 }) };
    let family = j::FamilyRequest { scope: j::Scope::Deployment, record: wire::requesting(&request) };
    let mut bytes = skein_lib::Writer::new(usize::try_from(family.measure(limits).expect("bounded fixture")).unwrap());
    family.write(limits, &mut bytes).unwrap();
    let request = j::Keyed {
        key: [90; 16],
        owner: j::Owner::Family(j::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        request: bytes.finish(),
        value: None,
    };
    let mut bytes = skein_lib::Writer::new(usize::try_from(request.measure(limits).expect("bounded fixture")).unwrap());
    request.write(limits, &mut bytes).unwrap();
    let mut client = fixtures::http::Peer::new(engine, b"POST", b"/jig/v1/request", &bytes.finish(), Some(bearer));
    client.pump(engine, true);
    client
}
fn picker_outcome(service: &crate::Service, client: &fixtures::http::Peer) -> temper_client_protocol_wire::v1::Outcome {
    use jig_client_protocol_wire as j;
    use temper_client_protocol_wire::v1 as w;
    let engine = service.engine.as_ref().unwrap();
    let at = skein_lib::bytes::find(client.received(), b"\r\n\r\n").unwrap().checked_add(4).unwrap();
    let mut reader = skein_lib::Reader::new(&client.received()[at..]);
    let j::KeyedAnswer::FinalAnswer(answer) =
        j::KeyedAnswer::decode(&engine.clients.env.limits.wire, &mut reader).unwrap()
    else {
        panic!("final answer")
    };
    assert_eq!(
        answer.version,
        temper_client_protocol_wire::CLIENT_VERSION,
        "core terminal: {:?}",
        j::Final::decode(&engine.clients.env.limits.wire, &mut skein_lib::Reader::new(answer.record.as_ref()))
    );
    let answer = w::Answer::decode(&w::CEILINGS, &mut skein_lib::Reader::new(answer.record.as_ref())).unwrap();
    answer.outcome
}
#[test]
fn the_same_key_answers_the_same_page_without_a_run_and_is_unknown_after_store_restart() {
    use fixtures::http as peer;
    use jig_client_protocol_wire as j;
    use temper_client_protocol_wire::v1 as w;
    let mut service = local_service(picker_config(), local_store(false));
    restore_local(&mut service);
    let link = service.links().pop().unwrap();
    let engine = service.engine.as_mut().unwrap();
    let body = peer::link_body(&link);
    let mut sign_in = peer::Peer::new(engine, b"POST", b"/jig/v1/sign-in/link", &body, None);
    sign_in.pump(engine, true);
    let j::SignInAnswer::SignedIn(answer) = sign_in.sign_in_answer(engine) else { panic!("owner sign in") };
    let bearer = peer::bearer(answer.token.as_ref().unwrap().expose());
    // This small store fixture gives the first link only its project role. Seed
    // its deployment role explicitly, as the root's public-forge fixtures do.
    let mut header = engine.domain.deployment();
    header.commits = header.commits.checked_add(1).unwrap();
    let number = header.commits;
    let mut store = core::mem::replace(&mut engine.store, fixtures::records_store());
    store
        .down(root::StoreRequest::Commit {
            number,
            writes: Box::new([
                root::Write::Save(root::Record::Core(jig_domain_core::Record::Core(
                    jig_domain_core::CoreRecord::Deployment(header),
                ))),
                root::Write::Save(root::Record::Core(jig_domain_core::Record::People(
                    jig_domain_people::Stored::Roles {
                        project: 0,
                        holdings: Box::new([jig_domain_people::Holding {
                            person: 1,
                            role: jig_domain_people::Role::Owner,
                        }]),
                    },
                ))),
            ]),
        })
        .expect("fixture store request admitted");
    let _kept = store.host.above.pop().unwrap();
    let mut service = local_service(picker_config(), store);
    Plays::script(&mut service);
    restore_local(&mut service);
    let engine = service.engine.as_mut().unwrap();
    engine.step(root::Event::Forge(Box::new(domain::Event::Connection {
        forge: 1,
        state: domain::Connection::Connected { id: 42, login: b"temper".as_slice().into() },
    })));
    let mut client = picker_client(&mut service, &bearer);
    assert!(
        !service.engine.as_ref().unwrap().setup.core.runs().is_empty(),
        "picker admitted: {:?}",
        picker_outcome(&service, &client)
    );
    let (run, plan) = Plays::next(&mut service);
    assert_eq!(
        plan,
        host::Plan::Reachable { forge: 1, installation: None, page: core::num::NonZeroU32::new(1).unwrap() }
    );
    assert!(Plays::read(&mut service, run, skein_forge_setup::item::Item::AdminToken).is_none());
    assert_eq!(Plays::read(&mut service, run, skein_forge_setup::item::Item::ApiToken).unwrap().expose(), b"api-token");
    let row = reached_row(41, b"app", true);
    Plays::end(
        &mut service,
        host::Event::Done { run, outcome: reconcile::Outcome::Reachable { rows: Box::new([row]), more: false } },
    );
    client.pump(service.engine.as_mut().unwrap(), true);
    let first = picker_outcome(&service, &client);
    let w::Outcome::Page(_) = &first else { panic!("page: {first:?}") };
    let again = picker_client(&mut service, &bearer);
    assert_eq!(picker_outcome(&service, &again), first);
    assert!(service.engine.as_ref().unwrap().setup.core.runs().is_empty());
    assert!(service.engine.as_ref().unwrap().setup.io.is_empty());
    let store = core::mem::replace(&mut service.engine.as_mut().unwrap().store, fixtures::records_store());
    let mut restarted = local_service(picker_config(), store);
    restore_local(&mut restarted);
    let client = picker_client(&mut restarted, &bearer);
    assert_eq!(picker_outcome(&restarted, &client), w::Outcome::Unknown);
    assert!(restarted.engine.as_ref().unwrap().setup.core.runs().is_empty());
}

fn picker_config() -> fixtures::ConfiguredEngine {
    let mut config = fixtures::configured_engine();
    fixtures::fill_files(&mut config);
    config
}
