//! Delivery-log admission and poll state.
use super::fixtures as f;
use crate::{
    Limits,
    puller::{Action, Puller},
};
use skein_forge::github::log;
use skein_lib::{Duration, Env, Time, Wall};

#[test]
fn log_limits_are_positive_and_smallest_values_are_admitted() {
    for limits in [
        Limits { log_poll: Duration::ZERO, ..f::limits() },
        Limits { log_catch_up: Duration::ZERO, ..f::limits() },
        Limits { log_pages: 0, ..f::limits() },
        Limits { delivery_bytes: 0, ..f::limits() },
    ] {
        f::admission(f::github_settings(), &limits, Err(crate::Unusable::Zero), b"zero log limit");
    }
    let limits = Limits {
        log_poll: Duration::from_nanos(1),
        log_catch_up: Duration::from_nanos(1),
        log_pages: 1,
        delivery_bytes: 1,
        ..f::limits()
    };
    f::admission(f::github_settings(), &limits, Ok(()), b"positive log limits");
}

fn begin_poll(puller: &mut Puller, env: &mut Env<Limits>) {
    assert!(!puller.fire(env));
    env.now = env.now.saturating_add(env.limits.log_poll);
    assert!(puller.fire(env));
    assert!(puller.request().is_some());
}

#[test]
fn a_known_empty_log_survives_pause() {
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: f::limits() };
    let mut puller = Puller::new();
    begin_poll(&mut puller, &mut env);
    puller.page(log::Page { rows: Box::from([]), next: None, validator: None });
    match puller.local(&env) {
        Action::Finished { gap, .. } => assert!(!gap),
        Action::Idle | Action::Progress | Action::Installations | Action::Hint(_) => panic!("expected a finished poll"),
    }
    assert_eq!(puller.newest(), None);

    puller.pause();
    begin_poll(&mut puller, &mut env);
    puller.page(log::Page {
        rows: Box::from([log::Row {
            id: 1,
            guid: [1; 16],
            event: Box::from(b"issues".as_slice()),
            action: None,
            installation_id: None,
            repository_id: None,
            status_code: 200,
            delivered_at: env.wall,
            redelivery: false,
        }]),
        next: None,
        validator: None,
    });
    let _action = puller.local(&env);
    assert!(puller.request().is_some(), "the first delivery is new, not a startup baseline");
    assert_eq!(puller.newest(), None, "the newest guid is not kept until the poll ends");
}
