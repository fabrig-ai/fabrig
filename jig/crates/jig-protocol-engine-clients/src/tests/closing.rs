use super::super::*;
use super::fixtures;
use crate::{FromApplication, ToTransport};
use skein_lib::{Reader, Secret};

fn linked_component(env: &Env<Limits>, out: &mut Queue<Request>) -> Component {
    let component = Component::new(fixtures::linked_settings(), env, out).expect("start");
    let Some(Request::Link { .. }) = out.pop() else { panic!("link") };
    let Some(Request::LocalLink { .. }) = out.pop() else { panic!("local link") };
    let Some(Request::Secrets(SecretsRequest::Get { owner: SecretOwner::PublicNames })) = out.pop() else {
        panic!("startup public names lookup")
    };
    component
}
#[test]
fn stopping_keeps_the_printed_link_live_and_unspent() {
    let env = fixtures::env();
    let mut out = Queue::with_capacity(8);
    let mut component = linked_component(&env, &mut out);
    let secret = component.printed.live.as_ref().expect("live link").secret.clone();
    let until = component.printed.live.as_ref().expect("live link").until;
    let owner = Token::new(99);
    let record = w::LinkSignIn { secret: secret.clone() };
    let mut body = skein_lib::Writer::new(skein_lib::length::usize_of(
        record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    record.write(&jig_client_protocol_wire::CEILINGS, &mut body).expect("body");
    component.down(&env, Event::Stop, &mut out);
    component.down(
        &env,
        Event::Transport(crate::FromTransport::Exchange {
            via: crate::Via::Listener,
            source: None,
            browser: false,
            exchange: owner,
            credential: None,
            message: crate::Message::SignInLink(body.finish()),
        }),
        &mut out,
    );
    let connection = component.connections.get(&owner).expect("exchange");
    let Some(crate::Reply::Record(answer)) = &connection.response else { panic!("answer") };
    assert_eq!(w::SignInAnswer::decode(&env.limits.wire, &mut Reader::new(answer)), Ok(w::SignInAnswer::NotReady));
    let live = component.printed.live.as_ref().expect("still live");
    assert_eq!(live.secret, secret);
    assert_eq!(live.until, until);
    assert!(out.is_empty(), "no core event, keep, or replacement link");
}

#[test]
fn an_application_drain_releases_exchanges_without_losing_ready_answers() {
    let mut client = fixtures::Exchange::new();
    let (_abandoned, _reply) = client.application();
    let (answered, to) = client.application();
    let events = [
        Event::Secrets(SecretsAnswer::Got {
            owner: SecretOwner::PublicNames,
            value: Some(Kept {
                digest: Secret::new(Box::new([7; 32])),
                expires: skein_lib::Wall::from_nanos(u64::MAX),
            }),
        }),
        Event::Stop,
        Event::Application(FromApplication::Answered { to, family: 9, record: Box::from(b"outcome".as_slice()) }),
        Event::Application(FromApplication::Drained),
        Event::Close,
    ];
    for event in events {
        client.component.down(&client.env, event, &mut client.out);
    }
    let passes = client.env.limits.exchanges + 1; // One turn per exchange, then Closed.
    for _ in 0..passes {
        if !client.component.up(&client.env, &mut client.out) {
            break;
        }
    }
    let Some(Request::Transport(ToTransport::Reply { exchange, reply: crate::Reply::Record(record) })) =
        client.out.pop()
    else {
        panic!("the released answer reaches the transport")
    };
    assert_eq!(exchange, answered);
    assert_eq!(
        w::KeyedAnswer::decode(&client.env.limits.wire, &mut Reader::new(&record)),
        Ok(fixtures::application_answer())
    );
    let Some(Request::Closed) = client.out.pop() else { panic!("the unanswered exchange does not hold Closed") };
    assert!(client.out.is_empty());
}

#[test]
fn a_mint_past_mint_room_names_the_full_table() {
    const MINT_ROOM: u32 = 1; // One outstanding mint fills the table.
    const FIRST: Token = Token::new(100);
    const NEXT: Token = Token::new(101);
    let mut env = fixtures::env();
    env.limits.mints = MINT_ROOM;
    env.limits.providers = 1;
    let mut settings = fixtures::linked_settings();
    let identity = settings.link.clone().expect("identity");
    settings.providers = skein_lib::List::with_capacity(1);
    settings.providers.push(identity.key.provider).expect("provider");
    let mut out = Queue::with_capacity(8);
    let mut component = Component::new(settings, &env, &mut out).expect("start");
    out = Queue::with_capacity(8);
    component.down(&env, Event::Mint { exchange: FIRST, identity: identity.clone() }, &mut out);
    let Some(Request::Party(_)) = out.pop() else { panic!("first mint admitted") };
    component.down(&env, Event::Mint { exchange: NEXT, identity }, &mut out);
    let Some(Request::MintRefused { exchange, why }) = out.pop() else { panic!("busy mint") };
    assert_eq!(
        (exchange, why),
        (NEXT, crate::MintRefusal::Full(people::TableFull { table: people::FullTable::Mints, figure: MINT_ROOM }))
    );
    assert!(out.is_empty());
}

#[test]
fn close_and_abort_drop_a_links_reservation_even_before_its_core_answer() {
    for (abort, which) in [(false, Which::Printed), (true, Which::Printed), (false, Which::Local), (true, Which::Local)]
    {
        let env = fixtures::env();
        let mut out = Queue::with_capacity(8);
        let mut component = linked_component(&env, &mut out);
        let link = component.slot_mut(which).live.take().expect("open link");
        let exchange = Token::new(1);
        component.slot_mut(which).spending = Some((exchange, link));
        component.pending.exchanges.insert(exchange, Waiting::Core { held: None }).unwrap();
        component.down(&env, if abort { Event::Abort } else { Event::Close }, &mut out);
        assert!(component.printed.live.is_none());
        assert!(component.printed.spending.is_none());
        assert!(component.local.live.is_none());
        assert!(component.local.spending.is_none());
        component.down(
            &env,
            Event::Reply { to: ReplyTo::new(exchange), reply: people::Reply::Again(people::Again::Busy) },
            &mut out,
        );
        assert!(component.printed.live.is_none(), "late retry answer cannot reopen a closing link");
        assert!(component.printed.spending.is_none());
        assert!(component.local.live.is_none());
        assert!(component.local.spending.is_none());
        assert!(out.is_empty(), "no new link, credential or core request");
    }
}
