//! Link a signed-in person's Forgejo account, with the service exchange scripted by the world.
use super::approval_identity::{
    approval_forge, approval_rule, box_owner, hello_approval_worker, post_approval, settle, stock_waiting_change,
    world_with_owner,
};
use super::{Key, Record, World, engine, forge_top as forge, forge_world, people};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain_world::{
    forge_routes::{LinkExchange, Until},
    kinds,
};

const FORGE: u16 = forge_world::REPO.forge;
const PROJECT: u32 = 1;
const WRITER: u64 = 1; // The sole collaborator at adoption in world_with_owner.
const ADA: u64 = 7;
const SAM: u64 = 8;
const HOST: &[u8] = b"forge.example";
const WEB: &[u8] = b"https://forge.example";
const CLIENT: &[u8] = b"person-link-client";
const ADDRESS: &[u8] = b"https://forge.example/login/oauth/authorize?state=fixture";
const LOGIN: &[u8] = b"ada";
const CODE: &[u8] = b"AAAAA-AAAAA";
const REPLACE: &[u8] = b"AAAAA-AAAAB";
const WRITER_CODE: &[u8] = b"AAAAA-AAAAC";
const UNKNOWN: &[u8] = b"AAAAA-AAAAD";
const TAKE: &[u8] = b"AAAAA-AAAAE";
const APP_TICKS: u32 = 200; // The world's settle bound.

fn sign_in_party(world: &World, sign_in: u64) -> u64 {
    let Some(Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { person, .. }))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::SignIn(sign_in))))
    else {
        panic!("durable signed-in party")
    };
    *person
}

fn world() -> (World, u64, u64) {
    let mut world = world_with_owner(box_owner());
    let mut forge = approval_forge(forge::Mode::Connected, None);
    forge.place.web = Some(WEB.into());
    world.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Forge(forge.clone())) }]), Box::new([]));
    world.restart_same();
    settle(&mut world);
    let sign_in = world.signed_in.expect("owner's session");
    let person = sign_in_party(&world, sign_in);
    world.link_exchange = Some(LinkExchange {
        forge: FORGE,
        client: CLIENT.into(),
        place: forge.place,
        address: ADDRESS.into(),
        starts: Vec::new(),
        evidence: std::collections::BTreeMap::new(),
    });
    (world, sign_in, person)
}

fn application(world: &mut World, sign_in: u64, call: u8, request: engine::Application) -> forge::LinkAccountAnswer {
    let reply = Token::new(u64::from(call));
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Deployment,
        reply_to: ReplyTo::new(reply),
        sign_in,
        key: [call; 16],
        digest: [call; 32],
        carried: None,
        request,
    }));
    for _ in 0..APP_TICKS {
        if let Some((_, answer)) = world.link_answers.iter().find(|(to, _)| *to == reply) {
            return answer.clone();
        }
        world.tick();
    }
    panic!("link request {call} did not answer: {:?}", world.web_replies);
}

fn keep_client(world: &mut World, owner: u64) -> forge::LinkAccountAnswer {
    application(
        world,
        owner,
        121,
        engine::Application::Forge(forge::Ask::LinkClient { forge: FORGE, client: Some(CLIENT.into()) }),
    )
}

fn own_link(world: &mut World, sign_in: u64, call: u8, code: Option<&[u8]>) -> forge::LinkAccountAnswer {
    application(
        world,
        sign_in,
        call,
        engine::Application::LinkAccount(forge::LinkAccount { forge: FORGE, code: code.map(Box::from) }),
    )
}

fn evidence(world: &mut World, person: u64, code: &[u8], user: u64) {
    world
        .link_exchange
        .as_mut()
        .expect("scripted exchange")
        .evidence
        .insert((person, code.into()), (user, LOGIN.into()));
}

fn linked(user: u64, was: Option<u64>, from: Option<u64>) -> forge::LinkAccountAnswer {
    forge::LinkAccountAnswer::Linked { forge: FORGE, user, login: LOGIN.into(), host: HOST.into(), was, from }
}

fn linked_users(world: &World) -> Vec<(u64, u64)> {
    world
        .store
        .rows
        .values()
        .filter_map(|row| {
            let Record::Forge { row } = row else { return None };
            let forge::Stored::PersonLink(link) = row.as_ref() else { return None };
            Some((link.person, link.user))
        })
        .collect()
}

#[test]
fn an_owner_links_through_the_requests_and_their_approval_counts() {
    let (mut world, owner, person) = world();
    assert_eq!(keep_client(&mut world, owner), forge::LinkAccountAnswer::ClientKept);
    assert_eq!(
        own_link(&mut world, owner, 122, None),
        forge::LinkAccountAnswer::Link(forge::LinkStartAddress(ADDRESS.into()))
    );
    assert_eq!(world.link_exchange.as_ref().expect("scripted exchange").starts, [person]);
    evidence(&mut world, person, CODE, ADA);
    assert_eq!(own_link(&mut world, owner, 123, Some(CODE)), linked(ADA, None, None));
    let revision = kinds::revision(&world.store.rows);
    world.send(kinds::change(owner, revision, 124, Box::new([kinds::item(PROJECT, 0, 1, &approval_rule(0, 1))])));
    settle(&mut world);
    assert_eq!(kinds::revision(&world.store.rows), revision + 1, "a linked owner can fulfill the approval requirement");
    hello_approval_worker(&mut world);
    let change = stock_waiting_change(&mut world);
    post_approval(&mut world, change, ADA);
    assert_eq!(world.merges, 1, "the linked owner's forge approval counted");
    world.close();
}

#[test]
fn finish_replaces_links_but_refuses_the_writer_and_unknown_codes() {
    let (mut world, owner, person) = world();
    keep_client(&mut world, owner);
    evidence(&mut world, person, CODE, ADA);
    own_link(&mut world, owner, 122, Some(CODE));
    evidence(&mut world, person, REPLACE, SAM);
    assert_eq!(own_link(&mut world, owner, 123, Some(REPLACE)), linked(SAM, Some(ADA), None));
    evidence(&mut world, person, WRITER_CODE, WRITER);
    assert_eq!(
        own_link(&mut world, owner, 124, Some(WRITER_CODE)),
        forge::LinkAccountAnswer::Refused(forge::LinkRefusal::Writer)
    );
    assert_eq!(
        own_link(&mut world, owner, 125, Some(UNKNOWN)),
        forge::LinkAccountAnswer::Refused(forge::LinkRefusal::UnknownCode)
    );
    assert_eq!(linked_users(&world), [(person, SAM)]);
    world.close();
}

#[test]
fn finish_gives_a_roleless_person_the_other_persons_user() {
    let (mut world, owner, person) = world();
    keep_client(&mut world, owner);
    evidence(&mut world, person, CODE, ADA);
    own_link(&mut world, owner, 122, Some(CODE));
    world.signed_in = None;
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(126)),
        identity: people::Identity {
            key: people::IdentityKey { provider: 3, subject: b"person-b".as_slice().into() },
            login: b"second".as_slice().into(),
            name: b"Second person".as_slice().into(),
        },
    }));
    world.until(Until::SignedIn);
    let other = world.signed_in.expect("other session");
    let new_holder = sign_in_party(&world, other);
    evidence(&mut world, new_holder, TAKE, ADA);
    assert_eq!(own_link(&mut world, other, 127, Some(TAKE)), linked(ADA, None, Some(person)));
    assert_eq!(linked_users(&world), [(new_holder, ADA)]);
    world.close();
}
