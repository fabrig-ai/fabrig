use super::super::*;
use super::fixtures;
use skein_lib::Secret;

fn absent_settings() -> Settings {
    Settings { first_link: FirstLink::Absent, ..fixtures::linked_settings() }
}

#[test]
fn absent_first_link_starts_only_the_local_link() {
    let env = fixtures::env();
    let mut out = Queue::uncapped();
    let component = Component::new(absent_settings(), &env, &mut out).expect("start without a printed link");

    assert!(component.printed.live.is_none());
    let Some(Request::LocalLink { secret }) = out.pop() else { panic!("the first link is local") };
    let live = component.local.live.as_ref().expect("live local link");
    assert_eq!(live.secret, secret);
    let Some(Request::Secrets(SecretsRequest::Get { owner: SecretOwner::PublicNames })) = out.pop() else {
        panic!("startup public names lookup")
    };
    assert!(out.is_empty(), "no printed link output");
}

#[test]
fn an_unknown_secret_draws_the_missing_printed_link() {
    const EXCHANGE: Token = Token::new(99);
    let env = fixtures::env();
    let mut out = Queue::uncapped();
    let mut component = Component::new(absent_settings(), &env, &mut out).expect("start without a printed link");
    let mut out = Queue::uncapped();
    let record = w::LinkSignIn { secret: Secret::new(Box::new([9; crate::LINK_SECRET_BYTES])) };
    component.down(
        &env,
        Event::Transport(crate::FromTransport::Exchange {
            via: crate::Via::Listener,
            source: None,
            browser: false,
            exchange: EXCHANGE,
            credential: None,
            message: crate::Message::SignInLink(record.encode(&env.limits.wire).expect("bounded sign-in")),
        }),
        &mut out,
    );
    assert!(component.up(&env, &mut out));

    let Some(Request::Link { secret }) = out.pop() else { panic!("a fresh printed link") };
    let live = component.printed.live.as_ref().expect("live printed link");
    assert_eq!(live.secret, secret);
    let Some(Request::Transport(crate::ToTransport::Reply { exchange, reply: crate::Reply::Record(answer) })) =
        out.pop()
    else {
        panic!("sign-in answer")
    };
    assert_eq!(exchange, EXCHANGE);
    assert_eq!(
        w::SignInAnswer::decode(&env.limits.wire, &mut skein_lib::Reader::new(&answer)),
        Ok(w::SignInAnswer::LinkUnknown)
    );
    assert!(out.is_empty());
}

#[test]
fn absent_first_link_refuses_a_given_printed_secret() {
    let settings =
        Settings { link_secret: Some(Secret::new(Box::new([9; crate::LINK_SECRET_BYTES]))), ..absent_settings() };
    let mut out = Queue::uncapped();

    assert_eq!(Component::new(settings, &fixtures::env(), &mut out).err(), Some(Unusable::LinkSecret));
    assert!(out.is_empty());
}
