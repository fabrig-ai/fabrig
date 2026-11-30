//! Look admission (temper/docs/design/domain/forge/attention.md, 2).
use super::attention_fixture::{REPLY, act, settle, signed_in};
use crate::{Application, Delivery, Domain, Event, Limits, PartyRequest, Request};
use jig_domain_people as people;
use skein_lib::{Env, ReplyTo};

fn looked(scope: people::ApplicationScope, project: u32) -> Event {
    act(scope, Application::Looked { project })
}

fn refused(domain: &mut Domain, env: &Env<Limits>, project: u32) {
    crate::try_step(domain, env, looked(people::ApplicationScope::Project(1), project)).unwrap();
    assert_eq!(
        settle(domain, env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            to: ReplyTo::new(REPLY),
            reply: people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role { held: None })),
        })),]
    );
    assert!(domain.application.is_none());
}
#[test]
fn a_look_is_of_the_project_it_names() {
    let (mut domain, env) = signed_in(Some(people::Role::Observer), false);
    refused(&mut domain, &env, 2);
    for scope in
        [people::ApplicationScope::Own, people::ApplicationScope::Deployment, people::ApplicationScope::Project(2)]
    {
        let (mut domain, env) = signed_in(Some(people::Role::Observer), false);
        crate::try_step(&mut domain, &env, looked(scope, 1)).unwrap();
        assert_eq!(
            settle(&mut domain, &env).as_ref(),
            [Request::Party(PartyRequest::Deliver(Delivery::Application {
                to: ReplyTo::new(REPLY),
                outcome: Some(crate::ApplicationAnswer::Looked(temper_engine_domain_forge::LookedAnswer::Looked)),
            }))]
        );
    }
}
#[test]
fn a_party_with_no_role_is_refused() {
    let (mut domain, env) = signed_in(None, false);
    refused(&mut domain, &env, 1);
}
#[test]
fn a_project_being_deleted_refuses_a_look() {
    let (mut domain, env) = signed_in(Some(people::Role::Observer), true);
    refused(&mut domain, &env, 1);
}
