//! Project creation and its initial engine state (domain/routing.md, 1).
use super::step_start_fixture::{settle, signed_in_rows};
use crate::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request, StoreInput, StoreRequest};
use alloc::boxed::Box;
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo, Token};

const SIGN_IN: u64 = 10;

fn signed_in_root((mut domain, env): (Domain, Env<Limits>), role: Option<people::Role>) -> (Domain, Env<Limits>) {
    domain.engine.core_mut().people = people::Domain::new(&env.limits.people, Box::new([]), 1, Box::new([]));
    domain.engine.core_mut().people.start_restore(env.wall);
    let mut out = Queue::uncapped();
    for record in signed_in_rows(role, SIGN_IN) {
        people::step(
            &mut domain.engine.core_mut().people,
            &env.with(env.limits.people),
            people::Event::Restore { record },
            &mut out,
        );
    }
    let people_env = env.with(env.limits.people);
    assert!(domain.engine.core_mut().people.start_link());
    domain.engine.core_mut().people.start_sweep();
    assert!(domain.engine.core_mut().people.start_complete(&people_env));
    (domain, env)
}

fn runtime_project_root() -> (Domain, Env<Limits>) {
    // A commit's unique writes in the runtime-project fixture, including its header.
    const COMMIT_WRITES: u32 = 2120;
    let mut configured = super::resume_fixture::config_with_project_room(1, 2);
    let seed = &configured.core.seed_projects.first().unwrap().policy;
    let policy = jig_domain_core::ConfiguredPolicy {
        name: None,
        policy: seed.policy.clone(),
        permissions: seed.permissions.clone(),
        templates: seed.templates.clone(),
    };
    configured.core.defaults.policies.insert(1, policy).unwrap();
    let mut limits = super::resume_fixture::limits();
    limits.authority.projects = 2;
    limits.people.projects = 3;
    limits.journal.writes = COMMIT_WRITES;
    let (mut domain, env) = signed_in_root(
        super::resume_fixture::root_with_config_and_limits(configured, &limits),
        Some(people::Role::Owner),
    );
    // The restart fixture checks restored children; complete the tasks child's switch
    // before testing runtime project creation and its first period.
    let _requests = jig_domain_core::step(
        domain.engine.core_mut(),
        &crate::limits::environment_core(&env),
        jig_domain_core::Event::Tasks(jig_domain_tasks::Event::Restored),
    );
    (domain, env)
}

fn make_project(name: &str) -> Event {
    Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(90)),
                sign_in: SIGN_IN,
                key: [81; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MakeProject { name: name.into(), policy: 1, maker: None },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    })
}

#[test]
fn make_project_copies_policy_one_and_the_root_hears_it_only_after_commit() {
    let (mut domain, env) = runtime_project_root();
    let policy = domain.engine.core().authority.policy(1).unwrap().clone();
    crate::try_step(&mut domain, &env, make_project("Tally")).unwrap();
    let mut out = Queue::uncapped();
    let mut commit = None;
    let mut saved = false;
    for _ in 0_u32..32_u32 {
        crate::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Store(StoreRequest::Commit { number, writes }) = request {
                assert!(commit.replace(number).is_none(), "one project decision");
                for write in writes {
                    if let crate::Write::Save(crate::Record::Core(jig_domain_core::Record::People(
                        people::Stored::Policy { project, name, .. },
                    ))) = write
                    {
                        assert_eq!(project, 2);
                        assert_eq!(name.as_ref(), "Tally");
                        saved = true;
                    }
                }
            } else {
                panic!("nothing leaves the uncommitted project decision: {request:?}");
            }
        }
    }
    assert!(saved, "the new project's policy and name are durable");
    assert_eq!(domain.engine.core().authority.policy(2), Some(&policy));
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number: commit.unwrap(), fill: 0 }))
        .unwrap();
    let mut heard = false;
    let mut answered = false;
    for _ in 0_u32..32_u32 {
        crate::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::ToChild(released) = request {
                assert_eq!(
                    temper_engine_domain_boundary::released_delivery(&released),
                    &Delivery::ProjectMade { project: 2 }
                );
                assert!(!heard, "one notification");
                heard = true;
                crate::try_step(&mut domain, &env, Event::Released(released)).unwrap();
            } else if let Request::Party(PartyRequest::Deliver(Delivery::WebReply { reply, .. })) = request {
                assert_eq!(reply, people::Reply::Outcome(people::Outcome::ProjectMade { project: 2 }));
                answered = true;
            } else if let Request::Store(StoreRequest::Commit { number, .. }) = request {
                crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
            } else {
                panic!("only the root and maker hear the committed project: {request:?}");
            }
        }
    }
    assert!(heard && answered);
    assert_eq!(domain.engine.core().projects.as_slice(), &[1, 2]);
    assert_eq!(domain.engine.core().people.role(1, 2), Some(people::Role::Owner));
    assert_eq!(domain.engine.core().period(2), 1, "the new project's first period is open");
    assert!(domain.engine.core().connector_repair_authority(2).is_some(), "the first period grants repair authority");
    assert!(
        crate::route::ask_seed_for_test(
            &mut domain,
            &env,
            jig_domain_contract::procedures::SeedAsk::Repair { project: 2 },
        )
        .is_some(),
        "the new project's first period can fund deployment work"
    );
}

#[test]
fn a_taken_project_name_is_refused_without_making_a_project() {
    let (mut domain, env) = runtime_project_root();
    crate::try_step(&mut domain, &env, make_project("project 1")).unwrap();
    let requests = settle(&mut domain, &env);
    assert_eq!(
        requests.as_ref(),
        &[Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            to: ReplyTo::new(Token::new(90)),
            reply: people::Reply::Outcome(people::Outcome::refused(people::Refusal::NameTaken)),
        }))]
    );
    assert_eq!(domain.engine.core().projects.as_slice(), &[1]);
    assert!(domain.engine.core().authority.policy(2).is_none());
}
