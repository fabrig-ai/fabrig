//! Look admission (temper/docs/design/domain/forge/attention.md, 2).
use super::resume_fixture::{assert_attention_role_refused, attention_request, attention_root, settle_attention};
use crate::{Application, Delivery, Domain, Event, Limits, PartyRequest, Request};
use jig_domain_people as people;
use skein_lib::{Env, ReplyTo, Token};

const REPLY: Token = Token::new(90);

fn looked(scope: people::ApplicationScope, project: u32) -> Event {
    attention_request(scope, REPLY, Application::Looked { project })
}

fn refused(domain: &mut Domain, env: &Env<Limits>, project: u32) {
    crate::try_step(domain, env, looked(people::ApplicationScope::Project(1), project)).unwrap();
    assert_attention_role_refused(domain, env, REPLY);
    assert!(domain.application.is_none());
}
#[test]
fn a_look_is_of_the_project_it_names() {
    let (mut domain, env) = attention_root(Some(people::Role::Observer), false);
    refused(&mut domain, &env, 2);
    for scope in
        [people::ApplicationScope::Own, people::ApplicationScope::Deployment, people::ApplicationScope::Project(2)]
    {
        let (mut domain, env) = attention_root(Some(people::Role::Observer), false);
        crate::try_step(&mut domain, &env, looked(scope, 1)).unwrap();
        assert_eq!(
            settle_attention(&mut domain, &env).as_ref(),
            [Request::Party(PartyRequest::Deliver(Delivery::Application {
                to: ReplyTo::new(REPLY),
                outcome: Some(crate::ApplicationAnswer::Looked(temper_engine_domain_forge::LookedAnswer::Looked)),
            }))]
        );
    }
}
#[test]
fn a_party_with_no_role_is_refused() {
    let (mut domain, env) = attention_root(None, false);
    refused(&mut domain, &env, 1);
}
#[test]
fn a_project_being_deleted_refuses_a_look() {
    let (mut domain, env) = attention_root(Some(people::Role::Observer), true);
    refused(&mut domain, &env, 1);
}
