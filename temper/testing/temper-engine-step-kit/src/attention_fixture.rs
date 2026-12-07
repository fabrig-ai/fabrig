//! Signed-in party and store fixture for the forge attention routes.

#[macro_export]
macro_rules! attention_fixture {
    ($root:path) => {
        pub(crate) mod attention_fixture {
            use alloc::boxed::Box;
            use engine::{Application, Domain, Event, Limits, PartyInput, Request, StoreInput, StoreRequest};
            use jig_domain_core::engine::store as engine_store;
            use jig_domain_core::test_access;
            use jig_domain_people as people;
            use skein_lib::{Env, List, Queue, ReplyTo, Token, Wall};
            use $root as engine;

            pub(super) const PARTY: u64 = 1;
            const SIGN_IN: u64 = 10;
            pub(super) const REPLY: Token = Token::new(90);

            pub(super) fn signed_in(role: Option<people::Role>, deleting: bool) -> (Domain, Env<Limits>) {
                let mut config = super::resume_fixture::config_with_project_room(1, 2);
                let seed = config.core.seed_projects.first().unwrap();
                let first = jig_domain_core::SeedProject {
                    number: seed.number,
                    name: seed.name.clone(),
                    policy: seed.policy.clone(),
                };
                let second =
                    jig_domain_core::SeedProject { number: 2, name: "project-2".into(), policy: first.policy.clone() };
                config.core.seed_projects = Box::new([first, second]);
                let mut limits = super::resume_fixture::limits();
                limits.authority.projects = 2;
                limits.people.projects = 3;
                let mut records = List::uncapped();
                for row in [
                    people::Stored::Person {
                        number: PARTY,
                        identity: people::Identity {
                            key: people::IdentityKey { provider: 0, subject: b"member".as_slice().into() },
                            login: Box::new([]),
                            name: Box::new([]),
                        },
                    },
                    people::Stored::SignIn { number: SIGN_IN, person: PARTY, expires: Wall::from_nanos(100) },
                    people::Stored::Roles { project: 2, holdings: Box::new([]) },
                    people::Stored::Roles {
                        project: 1,
                        holdings: match role {
                            Some(role) => Box::new([people::Holding { person: PARTY, role }]),
                            None => Box::new([]),
                        },
                    },
                ] {
                    records.push(engine::Record::Core(jig_domain_core::Record::People(row))).unwrap();
                }
                if deleting {
                    records
                        .push(engine::Record::Core(jig_domain_core::Record::People(people::Stored::Deletion {
                            project: 1,
                            step: people::DeletionStep::Tasks,
                            grace: None,
                        })))
                        .unwrap();
                }
                super::resume_fixture::root_with_records(config, &limits, records.as_slice())
            }

            pub(super) fn act(scope: people::ApplicationScope, request: Application) -> Event {
                Event::Party(PartyInput::Application {
                    scope,
                    reply_to: ReplyTo::new(REPLY),
                    sign_in: SIGN_IN,
                    key: [1; 16],
                    digest: [1; 32],
                    carried: None,
                    request,
                })
            }

            pub(super) fn settle(domain: &mut Domain, env: &Env<Limits>) -> Box<[Request]> {
                let mut out = Queue::uncapped();
                let mut requests = List::uncapped();
                for _ in 0_u32..32 {
                    engine::release(domain, env, &mut out);
                    engine::release(domain, env, &mut out);
                    while let Some(request) = out.pop() {
                        if let Request::Store(StoreRequest::Commit { number, .. }) = request {
                            engine::try_step(domain, env, Event::Store(StoreInput::Committed { number, fill: 0 }))
                                .unwrap();
                        } else if let Request::ToChild(released) = request {
                            engine::try_step(domain, env, Event::Released(released)).unwrap();
                        } else if let Request::Store(StoreRequest::Engine(engine_store::Out::Load {
                            range: engine_store::Range::Read(range),
                            ..
                        })) = request
                        {
                            assert!(
                                test_access::core(&domain.engine).people.deletions().contains_key(&1),
                                "only deletion reads in this fixture"
                            );
                            assert_eq!(range.scope, jig_domain_core::reads::Scope::TaskSummaries);
                            // Leave the deletion's store walk pending while checking admission.
                        } else {
                            requests.push(request).unwrap();
                        }
                    }
                    engine::try_step(domain, env, Event::Resume).unwrap();
                }
                requests.into_boxed()
            }

            #[track_caller]
            pub(super) fn assert_role_refused(domain: &mut Domain, env: &Env<Limits>) {
                assert_eq!(
                    settle(domain, env).as_ref(),
                    [Request::Party(engine::PartyRequest::Deliver(engine::Delivery::WebReply {
                        to: ReplyTo::new(REPLY),
                        reply: people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role { held: None })),
                    }))]
                );
            }
        }
    };
}
