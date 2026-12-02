//! `PersonFact` admission and durability (temper/docs/design/domain/forge/attention.md, 1).
use super::attention_fixture::{PARTY, REPLY, act, assert_role_refused, settle, signed_in};
use crate::{
    Application, ApplicationAnswer, Delivery, Domain, Event, Limits, PartyRequest, Request, StoreInput, StoreRequest,
};
use alloc::boxed::Box;
use jig_domain_core::test_access;
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo};
use temper_engine_domain_forge as forge;

fn dismiss(project: u32) -> Event {
    act(people::ApplicationScope::Project(1), Application::Dismiss { what: forge::PersonFact::ToBegin { project } })
}

fn refused(domain: &mut Domain, env: &Env<Limits>, project: u32) {
    crate::try_step(domain, env, dismiss(project)).unwrap();
    assert_role_refused(domain, env);
    assert!(domain.forge.dismissals(PARTY).is_empty());
    assert!(domain.application.is_none());
}
#[test]
fn a_dismissal_is_of_the_project_it_names() {
    let (mut domain, env) = signed_in(Some(people::Role::Observer), false);
    assert_eq!(test_access::core(&domain.engine).people.role(PARTY, 1), Some(people::Role::Observer));
    assert_eq!(test_access::core(&domain.engine).people.role(PARTY, 2), None);
    refused(&mut domain, &env, 2);

    let what = forge::PersonFact::Ways { project: 2 };
    let event = act(people::ApplicationScope::Project(1), Application::Dismiss { what });
    crate::try_step(&mut domain, &env, event).unwrap();
    assert_role_refused(&mut domain, &env);
    assert!(domain.forge.dismissals(PARTY).is_empty());

    let (mut domain, env) = signed_in(Some(people::Role::Observer), false);
    let what = forge::PersonFact::Ways { project: 1 };
    let event = act(people::ApplicationScope::Project(2), Application::Dismiss { what });
    crate::try_step(&mut domain, &env, event).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(REPLY),
            outcome: Some(ApplicationAnswer::Dismiss(forge::DismissAnswer::Dismissed)),
        }))]
    );
    assert_eq!(domain.forge.dismissals(PARTY).as_ref(), [what]);
}
#[test]
fn a_party_with_no_role_is_refused_before_the_connector() {
    let (mut domain, env) = signed_in(None, false);
    refused(&mut domain, &env, 1);
}
#[test]
fn a_project_being_deleted_refuses_a_dismissal() {
    let (mut domain, env) = signed_in(Some(people::Role::Observer), true);
    assert!(test_access::core(&domain.engine).people.deletions().contains_key(&1));
    refused(&mut domain, &env, 1);
}
#[test]
fn a_dismissal_is_answered_only_once_its_row_is_durable() {
    let (mut domain, env) = signed_in(Some(people::Role::Observer), false);
    crate::try_step(&mut domain, &env, dismiss(1)).unwrap();
    let row = forge::Stored::Dismissed { party: PARTY, what: forge::PersonFact::ToBegin { project: 1 } };
    let mut out = Queue::uncapped();
    let mut commit = None;
    for _ in 0_u32..8 {
        crate::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            let Request::Store(StoreRequest::Commit { number, writes }) = request else {
                panic!("dismissal before durable commit: {request:?}");
            };
            assert!(writes.contains(&crate::Write::Save(crate::Record::Forge { row: Box::new(row.clone()) })));
            commit = Some(number);
        }
    }
    let number = commit.expect("dismissal commit issued");
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(REPLY),
            outcome: Some(ApplicationAnswer::Dismiss(forge::DismissAnswer::Dismissed)),
        })),]
    );
    assert_eq!(domain.forge.dismissals(PARTY).as_ref(), [forge::PersonFact::ToBegin { project: 1 }]);
    crate::try_step(&mut domain, &env, dismiss(1)).unwrap();
    assert_eq!(
        settle(&mut domain, &env).as_ref(),
        [Request::Party(PartyRequest::Deliver(Delivery::Application {
            to: ReplyTo::new(REPLY),
            outcome: Some(ApplicationAnswer::Dismiss(forge::DismissAnswer::Dismissed)),
        })),]
    );
}
