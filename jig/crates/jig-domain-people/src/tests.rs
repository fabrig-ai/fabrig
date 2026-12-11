#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    reason = "step tests are ordinary Rust (testing-strategy.md, section 4)"
)]
mod arrivals;
mod contract;
mod fixtures;
mod names;
mod projects;
mod services;
use crate::*;
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};

pub(crate) const LIMITS: Limits = Limits {
    operations: 2,
    batch: 2,
    people: 4,
    inbox_entries: 2,
    inbox_tasks: 16,
    inbox_recipients: 64,
    sign_ins: 4,
    projects: 3,
    holdings: 4,
    initial_owners: 3,
    requests: 4,
    pending: 2,
    waiters: 2,
    program_hosts: 65,
    program_host_name_bytes: 32,
    act_grants: 2,
    identity_bytes: 16,
    words: 8,
    spec_bytes: 8,
    amendment_bytes: 256,
    sign_in_lifetime: Duration::from_secs(60),
    request_retention: Duration::from_secs(120),
    room_refusals: 2,
    facts: 8,
};

// The 60 s lifetime plus its half-lifetime step (renewed-sign-ins, 3).
const SIGN_IN_WINDOW: Duration = Duration::from_secs(90);

#[test]
fn application_parts_use_party_admission_and_preserve_the_original_key() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) });
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Application { connector: 7, digest: [8; 32] },
    );
    let request = route(&test.request(10, 1, ask.clone()));
    let observer_part =
        PartyIntent::one(ApplicationScope::Project(1), jig_domain_contract::ops::Op::SetPool { person: 1, budget: 20 });
    assert_eq!(
        application_part(&mut test.d, &test.env, request, observer_part.clone()),
        Ok(Request::Route {
            models: Box::new([]),
            request,
            person: 1,
            project: 1,
            role: Some(Role::Observer),
            intent: Box::new(observer_part)
        })
    );
    application_part_done(&mut test.d, request);
    assert_eq!(
        application_part(
            &mut test.d,
            &test.env,
            request,
            PartyIntent::one(
                ApplicationScope::Project(2),
                jig_domain_contract::ops::Op::SetPool { person: 1, budget: 20 }
            )
        ),
        Err(Outcome::refused(Refusal::Unknown))
    );
    assert_eq!(
        application_part(&mut test.d, &test.env, request, ask.clone()),
        Err(Outcome::refused(Refusal::NotOffered))
    );
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });
    let part = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([Holding { person: 1, role: Role::Owner }]) },
    );
    assert_eq!(
        application_part(&mut test.d, &test.env, request, part.clone()),
        Ok(Request::Route {
            models: Box::new([]),
            request,
            person: 1,
            project: 1,
            role: Some(Role::Owner),
            intent: Box::new(part)
        })
    );
    let to = test.to();
    let applied = test.send(Event::ApplyRoles { reply_to: to, request });
    assert!(applied.iter().any(|row| if let Request::RolesApplied { result, .. } = row {
        result.is_ok()
    } else {
        false
    }));
    application_part_done(&mut test.d, request);
    assert!(test.request(10, 1, ask.clone()).is_empty(), "same digest still joins the original flight");
    let outcome = Outcome::Applied { connector: 7, token: Token::new(40) };
    let completed = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&completed), Reply::Outcome(outcome.clone()));
    assert_eq!(
        saved_answer(&completed),
        Stored::Answer {
            models: Box::new([]),
            key: RequestKey { person: 1, key: [1; 16] },
            intent: Box::new(ask.clone()),
            outcome: outcome.clone(),
            at: Wall::EPOCH
        }
    );
    assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(outcome.clone()));
}

#[test]
fn application_parts_refuse_explicit_model_selectors_before_routing() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });
    let application = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Application { connector: 7, digest: [8; 32] },
    );
    let request = route(&test.request(10, 1, application));
    for models in [Models::Named(1), Models::NONE, Models::ALL] {
        let mut member = fixtures::member(b"part");
        member.authority.models = Some(models);
        let mut amendment = fixtures::unchanged(b"part");
        amendment.authority = Some(member.authority.clone());
        let mut operations = List::with_capacity(1);
        operations
            .push(jig_domain_contract::ops::Op::Amend {
                task: 1,
                revision: 1,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment.clone()),
                    release: None,
                },
            })
            .unwrap();
        for ask in [
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(Box::new([member.clone()])),
                },
            ),
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Amend {
                    task: 1,
                    revision: 1,
                    change: jig_domain_contract::ops::Amending::People {
                        amendment: Box::new(amendment.clone()),
                        release: None,
                    },
                },
            ),
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Propose {
                    reason: b"part".as_slice().into(),
                    as_holder: false,
                    proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(
                        Box::new([member.clone()]),
                    )),
                },
            ),
            PartyIntent { scope: ApplicationScope::Project(1), ops: operations, compound: true },
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::ChangePolicy {
                    change: PolicyChange::Role(PolicyRole {
                        number: 4,
                        authority: member.authority,
                        period_spend: 1,
                        requests: 0,
                        decides: 0,
                    }),
                },
            ),
        ] {
            assert_eq!(
                application_part(&mut test.d, &test.env, request, ask),
                Err(Outcome::refused(Refusal::Authority { lacking: Lack::Models, proposable: None }))
            );
        }
    }
    // Refusing a part leaves the application flight available for an omitted selector.
    application_part(&mut test.d, &test.env, request, create_request(1, b"part".as_slice().into())).unwrap();
}

#[test]
fn a_full_answer_table_still_routes_seen() {
    let mut test = Test::new(Limits { requests: 1, sign_in_lifetime: Duration::from_secs(180), ..LIMITS });
    test.member();
    let request = route(&test.request(10, 1, ask(1)));
    let ordinary = Outcome::Created { first: 90, last: 90, given: None };
    test.send(Event::Decided { request, outcome: ordinary.clone() });
    assert_eq!(
        reply(&test.request(10, 2, ask(1))),
        Reply::Again(Again::Full { held: 1, room_at: Wall::from_nanos(120_000_000_000) })
    );
    let seen = Seen::Results { through: 1 };
    for outcome in [
        Outcome::MarkedSeen { seen },
        Outcome::refused(Refusal::Role { held: None }),
        Outcome::refused(Refusal::Unknown),
    ] {
        let rows =
            test.request(10, 3, PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }));
        let request = route(&rows);
        let completed = test.send(Event::Decided { request, outcome: outcome.clone() });
        assert_eq!(reply(&completed), Reply::Outcome(outcome));
        assert!(!completed.iter().any(is_answer));
        assert_eq!(completed.iter().filter(|row| is_reply(row)).count(), 1);
        assert_eq!(
            reply(&test.request(10, 2, ask(1))),
            Reply::Again(Again::Full { held: 1, room_at: Wall::from_nanos(120_000_000_000) })
        );
        assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::Outcome(ordinary.clone()));
        assert_eq!(
            reply(&test.request(
                10,
                1,
                PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen })
            )),
            Reply::Refused(Refusal::KeyConflict)
        );
    }
    // Only the original ordinary key has an answer expiry alarm.
    test.env.now = Time::from_nanos(Duration::from_secs(120).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());
    let mut out = Queue::uncapped();
    fire(&mut test.d, &test.env, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Answer(RequestKey { person: 1, key: [1; 16] }) }));
    fire(&mut test.d, &test.env, &mut out);
    assert!(out.is_empty(), "Seen left no answer alarm");
    let _request = route(&test.request(10, 3, ask(1)));
}

#[test]
fn seen_and_ordinary_flights_use_independent_room_in_both_completion_orders() {
    for seen_first in [false, true] {
        for finish_seen_first in [false, true] {
            let mut test = Test::new(Limits { requests: 1, ..LIMITS });
            test.member();
            let seen = Seen::Results { through: 1 };
            let mark = PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen });
            let (seen_request, ordinary_request) = if seen_first {
                let seen_request = route(&test.request(10, 1, mark.clone()));
                (seen_request, route(&test.request(10, 2, ask(1))))
            } else {
                let ordinary_request = route(&test.request(10, 2, ask(1)));
                (route(&test.request(10, 1, mark.clone())), ordinary_request)
            };
            let Reply::Again(Again::Full { held: 1, .. }) = reply(&test.request(10, 3, ask(1))) else {
                panic!("full answer table")
            };
            assert_eq!(test.d.capacity_refusals().get(0).unwrap().cause, CapacityCause::Requests { limit: 1 });
            assert!(test.request(10, 1, mark.clone()).is_empty(), "the duplicate joins without routing");
            let last_waiter = test.serial;
            assert_eq!(
                reply(&test.request(10, 1, mark.clone())),
                Reply::Again(Again::TableFull(TableFull { table: FullTable::Waiters, figure: LIMITS.waiters }))
            );
            assert_eq!(test.d.capacity_refusals().get(0).unwrap().cause, CapacityCause::Waiters { limit: 2 });
            assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::Refused(Refusal::KeyConflict));
            assert_eq!(
                reply(&test.request(10, 4, mark)),
                Reply::Again(Again::TableFull(TableFull { table: FullTable::PendingKeys, figure: LIMITS.pending }))
            );
            assert_eq!(test.d.capacity_refusals().get(0).unwrap().cause, CapacityCause::Pending { limit: 2 });
            let decided = Event::Decided { request: ordinary_request, outcome: Outcome::refused(Refusal::Unknown) };
            if !finish_seen_first {
                assert!(test.send(decided).iter().any(is_answer));
            }
            let completed = test.send(Event::Decided { request: seen_request, outcome: Outcome::MarkedSeen { seen } });
            assert!(!completed.iter().any(is_answer));
            let replies: Vec<_> =
                completed
                    .into_iter()
                    .filter_map(|row| {
                        if let Request::Reply { to, reply } = row { Some((to.into_token(), reply)) } else { None }
                    })
                    .collect();
            let first = if seen_first { 2 } else { 3 };
            // member() signs in once; its role update has no reply destination.
            assert_eq!(
                replies,
                [
                    (Token::new(first), Reply::Outcome(Outcome::MarkedSeen { seen })),
                    (Token::new(last_waiter), Reply::Outcome(Outcome::MarkedSeen { seen })),
                ]
            );
            let Reply::Again(Again::Full { held: 1, .. }) = reply(&test.request(10, 3, ask(1))) else {
                panic!("full answer table")
            };
            if finish_seen_first {
                let completed = test
                    .send(Event::Decided { request: ordinary_request, outcome: Outcome::refused(Refusal::Unknown) });
                assert!(completed.iter().any(is_answer));
            }
            assert_eq!(reply(&test.request(10, 2, ask(1))), Reply::Outcome(Outcome::refused(Refusal::Unknown)));
            let request = route(&test.request(
                10,
                1,
                PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }),
            ));
            test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Unknown) });
        }
    }
}

#[test]
fn a_completed_seen_key_accepts_a_different_ordinary_ask() {
    let mut test = Test::new(Limits { requests: 1, ..LIMITS });
    test.member();
    let seen = Seen::Results { through: 1 };
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }),
    ));
    test.send(Event::Decided { request, outcome: Outcome::MarkedSeen { seen } });
    let request = route(&test.request(10, 1, ask(1)));
    let completed = test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Unknown) });
    assert!(completed.iter().any(is_answer));
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::Outcome(Outcome::refused(Refusal::Unknown)));
    assert_eq!(
        reply(&test.request(10, 2, ask(1))),
        Reply::Again(Again::Full { held: 1, room_at: Wall::from_nanos(120_000_000_000) })
    );
}

#[test]
fn kept_seen_answers_are_skipped_and_erased_at_start() {
    let limits = Limits { requests: 1, ..LIMITS };
    let seen = Seen::Conversation { task: 99, through: 3 };
    for outcome in [Outcome::MarkedSeen { seen }, Outcome::refused(Refusal::Role { held: None })] {
        let mut test = Test::new(limits);
        test.d = Domain::new(&limits, Box::new([]), 2, Box::new([]));
        test.d.start_restore(test.env.wall);
        let key = RequestKey { person: 1, key: [1; 16] };
        let record = Stored::Answer {
            key,
            intent: Box::new(PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen })),
            models: Box::new([]),
            outcome: outcome.clone(),
            at: Wall::EPOCH,
        };
        assert!(test.send(Event::Restore { record: record.clone() }).is_empty(), "load does not erase");
        test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
        test.send(Event::Restore { record: Stored::Roles { project: 1, holdings: Box::new([]) } });
        test.send(Event::Restore {
            record: Stored::SignIn {
                number: 10,
                person: 1,
                expires: Wall::from_nanos(Duration::from_secs(180).as_nanos()),
            },
        });
        assert!(test.d.start_link());
        test.d.start_sweep();
        let mut swept = Queue::uncapped();
        test.d.start_sweep_row(&test.env, &record, &mut swept);
        assert_eq!(swept.pop(), Some(Request::Erase { key: Key::Answer(key) }));
        assert!(swept.is_empty());
        assert!(test.d.start_complete(&test.env));
        assert!(test.d.ready());
        // The freed key checks current authority, and a retained request can use the only place.
        let request = route(&test.request(
            10,
            1,
            PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }),
        ));
        let completed = test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Unknown) });
        assert_eq!(reply(&completed), Reply::Outcome(Outcome::refused(Refusal::Unknown)));
        assert!(!completed.iter().any(is_answer));
        let request = route(&test.request(10, 1, ask(1)));
        let completed = test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Role { held: None }) });
        assert!(completed.iter().any(is_answer), "ordinary answers use the freed place");
    }
}

#[test]
fn only_keyed_mark_seen_moves_results_and_restores_the_position() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
    for (task, position) in [(4, 4), (3, 3), (1, 1), (2, 2)] {
        test.d.remember_result(
            &LIMITS,
            1,
            ResultRef { task, project: 1, at: Wall::EPOCH, position, forgettable: None },
        );
    }
    assert_eq!(test.d.cached_results(1).unwrap().len(), 3, "one overflow witness beyond the count limit");
    assert_eq!(test.d.counts(&LIMITS, 1), Some(Counts { needs: 0, unread: 2, more_unread: true }));
    assert_eq!(test.d.results_seen(1), Some(0));
    let seen = Seen::Results { through: 3 };
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }),
    ));
    let outputs = test.send(Event::Decided { request, outcome: Outcome::MarkedSeen { seen } });
    assert_eq!(test.d.results_seen(1), Some(3));
    assert_eq!(
        test.d.cached_results(1),
        Some(&[ResultRef { task: 4, project: 1, at: Wall::EPOCH, position: 4, forgettable: None }][..])
    );
    assert!(outputs.contains(&Request::Save { record: Stored::ReadResults { party: 1, through: 3 } }));
    assert!(!outputs.iter().any(is_answer));
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen }),
    ));
    let repeated = test.send(Event::Decided { request, outcome: Outcome::MarkedSeen { seen } });
    assert_eq!(repeated.len(), 1, "an unchanged position emits only its reply");
    assert_eq!(reply(&repeated), Reply::Outcome(Outcome::MarkedSeen { seen }));
    let backwards = Seen::Results { through: 1 };
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen: backwards }),
    ));
    let repeated = test.send(Event::Decided { request, outcome: Outcome::MarkedSeen { seen: backwards } });
    assert_eq!(repeated.len(), 1, "a smaller mark under the freed key writes nothing");
    assert_eq!(reply(&repeated), Reply::Outcome(Outcome::MarkedSeen { seen: backwards }));
    assert_eq!(test.d.results_seen(1), Some(3));
    let mut restored = Test::new(LIMITS);
    restored.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    restored.d.start_restore(restored.env.wall);
    restored.send(Event::Restore { record: Stored::ReadResults { party: 1, through: 3 } });
    restored.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    restored.complete();
    assert_eq!(restored.d.results_seen(1), Some(3));
}

#[test]
fn waiting_cache_keeps_newest_references_and_removes_one_task() {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: LIMITS };
    let mut out = Queue::uncapped();
    let mut domain = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    domain.start_restore(env.wall);
    step(
        &mut domain,
        &env,
        Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } },
        &mut out,
    );
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env));
    for task in 1..=3 {
        let entry = Entry { task, project: 1, whom: Whom::Person(1), kind: EntryKind::PersonTask, at: Wall::EPOCH };
        step(
            &mut domain,
            &env,
            Event::Waiting { first_questions: 0, source: NeedSource::Task(task), entries: Box::new([entry]) },
            &mut out,
        );
    }
    let cached = domain.cached_waiting(&LIMITS, 1).expect("restored person");
    assert_eq!(cached.iter().map(|entry| entry.task).collect::<Vec<_>>(), [3, 2]);
    step(
        &mut domain,
        &env,
        Event::Waiting { first_questions: 0, source: NeedSource::Task(3), entries: Box::new([]) },
        &mut out,
    );
    let cached = domain.cached_waiting(&LIMITS, 1).expect("restored person");
    assert_eq!(cached.iter().map(|entry| entry.task).collect::<Vec<_>>(), [2]);
}

fn identity(provider: u16, subject: u64) -> Identity {
    Identity {
        key: IdentityKey { provider, subject: subject.to_be_bytes().into() },
        login: Box::new(*b"l"),
        name: Box::new(*b"n"),
    }
}

#[test]
fn a_members_name_is_its_name_or_login_only_in_its_project() {
    for (login, name, expected) in [
        (b"owner".as_slice(), b"A Person".as_slice(), b"A Person".as_slice()),
        (b"owner".as_slice(), b"".as_slice(), b"owner".as_slice()),
        (b"".as_slice(), b"".as_slice(), b"".as_slice()),
        (b"owner".as_slice(), b"A\n\0\x7f".as_slice(), b"A\n\0\x7f".as_slice()),
    ] {
        let mut test = Test::new(LIMITS);
        test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
        assert_eq!(test.d.member_name(1, 1), None);
        test.d.start_restore(test.env.wall);
        test.send(Event::Restore {
            record: Stored::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) },
        });
        assert_eq!(test.d.member_name(1, 1), None, "a holding without an identity has no name");
        let person = Stored::Person {
            number: 1,
            identity: Identity {
                key: IdentityKey { provider: 0, subject: Box::new([1]) },
                login: login.into(),
                name: name.into(),
            },
        };
        test.send(Event::Restore { record: person });
        test.send(Event::Restore { record: Stored::Person { number: 2, identity: identity(0, 2) } });
        assert_eq!(test.d.member_name(1, 1), Some(expected), "readable during restoration");
        assert!(test.complete());
        assert_eq!(test.d.member_name(1, 1), Some(expected));
        assert_eq!(test.d.member_name(2, 1), None, "a project without roles has no member name");
        assert_eq!(test.d.member_name(1, 2), None, "an identity without a holding has no member name");
    }

    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    let person = Stored::Person { number: 1, identity: identity(0, 1) };
    test.send(Event::Restore { record: person });
    test.send(Event::Restore {
        record: Stored::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) },
    });
    assert_eq!(test.d.member_name(1, 1), Some(b"n".as_slice()));
    let mut oversized = identity(0, 3);
    oversized.name = Box::new([0; 17]);
    test.send(Event::Restore { record: Stored::Person { number: 3, identity: oversized } });
    assert!(test.d.restore_failure().is_some());
    assert_eq!(test.d.member_name(1, 1), None, "failed restoration makes people unreadable");
}

#[test]
fn an_owner_routes_a_connector_resource_adoption_once_by_its_key() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Adopt {
            adoption: Adoption {
                resource: ResourceName { connector: 7, path: Box::new([b"resource".as_slice().into()]) },
                role: ResourceRole::Context,
                options: Box::new([b"read".as_slice().into()]),
            },
        },
    );
    let request = route(&test.request(10, 1, ask.clone()));
    assert_eq!(
        reply(&test.send(Event::Decided { request, outcome: Outcome::Adopted { project: 1 } })),
        Reply::Outcome(Outcome::Adopted { project: 1 })
    );
    assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(Outcome::Adopted { project: 1 }));
}

#[test]
fn owner_makes_a_service_which_can_request_work() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });

    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::MakeService { name: b"builder".as_slice().into(), role: Role::Member },
    );
    let request = route(&test.request(10, 1, ask.clone()));
    let made = test.send(Event::MakeService { request, person: 2 });
    let mut person_saved = false;
    let mut roles_saved = false;
    let mut service_made = false;
    for row in &made {
        if let Request::Save { record: Stored::Person { number: 2, .. } } = row {
            person_saved = true;
        }
        if let Request::Save { record: Stored::Roles { project: 1, .. } } = row {
            roles_saved = true;
        }
        if let Request::ServiceMade { outcome: Outcome::ServiceMade { person: 2 }, .. } = row {
            service_made = true;
        }
    }
    assert!(person_saved && roles_saved && service_made);
    let decided = test.send(Event::Decided { request, outcome: Outcome::ServiceMade { person: 2 } });
    assert_eq!(reply(&decided), Reply::Outcome(Outcome::ServiceMade { person: 2 }));
    assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(Outcome::ServiceMade { person: 2 }));

    let unknown_to = test.to();
    let unknown = test.send(Event::SignedIn {
        until: None,
        held: None,
        reply_to: unknown_to,
        person: 3,
        sign_in: 20,
        identity: identity(2, 3),
        kind: Kind::Service,
    });
    assert_eq!(reply(&unknown), Reply::SignedOut);
    let service_to = test.to();
    let service = test.send(Event::SignedIn {
        until: None,
        held: None,
        reply_to: service_to,
        person: 4,
        sign_in: 21,
        identity: identity(2, 2),
        kind: Kind::Service,
    });
    assert_eq!(reply(&service), Reply::SignedIn { person: 2, sign_in: 21, expires: Wall::from_nanos(90_000_000_000) });
    let routed = test.request(21, 3, create_request(1, Box::new([])));
    let mut service_routed = false;
    for row in &routed {
        if let Request::Route { person, .. } = row {
            assert_eq!(*person, 2);
            service_routed = true;
        }
    }
    assert!(service_routed);
}

fn ask(project: u32) -> PartyIntent {
    create_request(project, Box::new([1]))
}
fn create_request(project: u32, words: Box<[u8]>) -> PartyIntent {
    PartyIntent::one(
        ApplicationScope::Project(project),
        jig_domain_contract::ops::Op::Create {
            batch: jig_domain_contract::ops::Batch::People(Box::new([fixtures::member(&words)])),
        },
    )
}

struct Test {
    d: Domain,
    env: Env<Limits>,
    serial: u64,
}

impl Test {
    fn new(limits: Limits) -> Test {
        let mut test = Test {
            d: Domain::new(&limits, Box::new([]), 2, Box::new([])),
            env: Env { limits, now: Time::ZERO, wall: Wall::EPOCH },
            serial: 0,
        };
        test.d.start_restore(test.env.wall);
        assert!(test.complete());
        test
    }

    fn complete(&mut self) -> bool {
        if !self.d.start_link() {
            return false;
        }
        self.d.start_sweep();
        self.d.start_complete(&self.env)
    }

    fn to(&mut self) -> ReplyTo {
        self.serial += 1;
        ReplyTo::new(Token::new(self.serial))
    }

    fn send(&mut self, event: Event) -> Vec<Request> {
        let mut out = Queue::uncapped();
        step(&mut self.d, &self.env, event, &mut out);
        let mut requests = Vec::new();
        while let Some(request) = out.pop() {
            requests.push(request);
        }
        self.d.reclaim();
        requests
    }

    fn send_bounded(&mut self, event: Event) -> List<Request> {
        let mut out = Queue::uncapped();
        step(&mut self.d, &self.env, event, &mut out);
        let capacity = out.len();
        let mut requests = List::with_capacity(capacity);
        for _ in 0..capacity {
            let Some(request) = out.pop() else {
                break;
            };
            requests.push(request).expect("one bounded output snapshot");
        }
        assert!(out.is_empty());
        self.d.reclaim();
        requests
    }

    fn signin_bounded(&mut self, person: u64, sign_in: u64, identity: Identity) -> List<Request> {
        let reply_to = self.to();
        self.send_bounded(Event::SignedIn {
            until: None,
            held: None,
            reply_to,
            person,
            sign_in,
            identity,
            kind: Kind::Person,
        })
    }

    fn request_bounded(&mut self, sign_in: u64, key: u8, ask: PartyIntent) -> List<Request> {
        let reply_to = self.to();
        self.send_bounded(Event::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key: [key; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            models: Box::new([]),
        })
    }

    fn signin(&mut self, person: u64, sign_in: u64, identity: Identity) -> Vec<Request> {
        let reply_to = self.to();
        self.send(Event::SignedIn { until: None, held: None, reply_to, person, sign_in, identity, kind: Kind::Person })
    }

    fn request(&mut self, sign_in: u64, key: u8, ask: PartyIntent) -> Vec<Request> {
        let reply_to = self.to();
        self.send(Event::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key: [key; 16] },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            models: Box::new([]),
        })
    }

    fn member(&mut self) {
        self.signin(1, 10, identity(0, 1));
        self.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
    }
}

fn reply(rows: &[Request]) -> Reply {
    rows.iter()
        .find_map(|r| match r {
            Request::Reply { reply, .. } => Some(reply.clone()),
            Request::Save { .. }
            | Request::Erase { .. }
            | Request::Route { .. }
            | Request::ReadingLost { .. }
            | Request::RolesApplied { .. }
            | Request::RolesRefused { .. }
            | Request::ServiceMade { .. }
            | Request::Act { .. }
            | Request::Acted { .. }
            | Request::ConnectorActed { .. }
            | Request::NeedArrived { .. }
            | Request::RestoreRefused { .. } => None,
        })
        .expect("reply emitted")
}

fn route(rows: &[Request]) -> Token {
    rows.iter()
        .find_map(|r| match r {
            Request::Route { request, .. } => Some(*request),
            Request::Save { .. }
            | Request::Erase { .. }
            | Request::Reply { .. }
            | Request::ReadingLost { .. }
            | Request::RolesApplied { .. }
            | Request::RolesRefused { .. }
            | Request::ServiceMade { .. }
            | Request::Act { .. }
            | Request::Acted { .. }
            | Request::ConnectorActed { .. }
            | Request::NeedArrived { .. }
            | Request::RestoreRefused { .. } => None,
        })
        .expect("route emitted")
}

fn saved_answer(rows: &[Request]) -> Stored {
    rows.iter()
        .find_map(|row| match row {
            Request::Save { record } => match record {
                Stored::Answer { .. } => Some(record.clone()),
                Stored::Person { .. }
                | Stored::ReadResults { .. }
                | Stored::EndedRead { .. }
                | Stored::ReadConversation { .. }
                | Stored::SignIn { .. }
                | Stored::Roles { .. }
                | Stored::Acted { .. }
                | Stored::Deleted { .. }
                | Stored::Deletion { .. }
                | Stored::Public { .. }
                | Stored::Policy { .. } => None,
            },
            Request::Reply { .. }
            | Request::Erase { .. }
            | Request::Route { .. }
            | Request::ReadingLost { .. }
            | Request::RolesApplied { .. }
            | Request::RolesRefused { .. }
            | Request::ServiceMade { .. }
            | Request::Act { .. }
            | Request::Acted { .. }
            | Request::ConnectorActed { .. }
            | Request::NeedArrived { .. }
            | Request::RestoreRefused { .. } => None,
        })
        .expect("keyed answer saved")
}

#[test]
fn provider_and_subject_identify_a_party_independent_of_display_fields() {
    let mut test = Test::new(LIMITS);
    assert_eq!(signed_person(reply(&test.signin(1, 10, identity(0, 1)))), Some(1));
    let mut renamed = identity(0, 1);
    renamed.login = b"new".as_slice().into();
    assert_eq!(signed_person(reply(&test.signin(2, 11, renamed))), Some(1));
    assert_eq!(signed_person(reply(&test.signin(3, 12, identity(1, 1)))), Some(3));
    assert_eq!(reply(&test.signin(4, 10, identity(0, 4))), Reply::SignedOut);
    let directory = Identity {
        key: IdentityKey { provider: 1, subject: b"alice".as_slice().into() },
        login: b"a".as_slice().into(),
        name: b"A".as_slice().into(),
    };
    assert_eq!(signed_person(reply(&test.signin(4, 13, directory))), Some(4));
}

#[test]
fn all_roles_route_to_the_core_and_its_refusals_are_saved() {
    for role in [Role::Owner, Role::Maintainer, Role::Member, Role::Observer, Role::Policy { role: 4 }] {
        let mut test = Test::new(LIMITS);
        test.member();
        test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role }]) });
        let rows = test.request(10, 1, ask(1));
        let request = route(&rows);
        assert!(rows.iter().any(|row| if let Request::Route { role: Some(held), .. } = row {
            *held == role
        } else {
            false
        }));
        if role == Role::Observer {
            let refused =
                test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Role { held: Some(role) }) });
            assert_eq!(reply(&refused), Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(role) })));
            assert!(refused.iter().any(is_answer));
            assert_eq!(
                reply(&test.request(10, 1, ask(1))),
                Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(role) }))
            );
        }
    }
    let mut test = Test::new(LIMITS);
    test.member();
    test.send(Event::Roles { project: 2, holdings: Box::new([]) });
    let request = route(&test.request(10, 1, ask(2)));
    let out = test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Role { held: None }) });
    assert_eq!(reply(&out), Reply::Outcome(Outcome::refused(Refusal::Role { held: None })));
}

#[test]
fn policy_role_receives_shared_waiting_and_replays_its_key_after_restart() {
    let mut live = Test::new(LIMITS);
    live.signin(1, 10, identity(0, 1));
    live.signin(2, 20, identity(0, 2));
    let holdings = Box::new([
        Holding { person: 1, role: Role::Policy { role: 4 } },
        Holding { person: 2, role: Role::Policy { role: 4 } },
    ]);
    live.send(Event::Roles { project: 1, holdings: holdings.clone() });
    let entry = Entry {
        task: 7,
        project: 1,
        whom: Whom::Role { project: 1, role: 4 },
        kind: EntryKind::PersonTask,
        at: Wall::EPOCH,
    };
    live.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(7), entries: Box::new([entry]) });
    assert_eq!(live.d.cached_waiting(&LIMITS, 1).as_deref(), Some(&[entry][..]));
    assert_eq!(live.d.cached_waiting(&LIMITS, 2).as_deref(), Some(&[entry][..]));
    let ask = PartyIntent::one(ApplicationScope::Project(1), jig_domain_contract::ops::Op::TakePerson { task: 7 });
    let request = route(&live.request(10, 1, ask.clone()));
    let answered = live.send(Event::Decided { request, outcome: Outcome::PersonTaken { task: 7 } });
    let saved = saved_answer(&answered);
    live.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(7), entries: Box::new([]) });
    assert_eq!(live.d.cached_waiting(&LIMITS, 1).as_deref(), Some(&[][..]));
    assert_eq!(live.d.cached_waiting(&LIMITS, 2).as_deref(), Some(&[][..]));

    let mut cold = Test::new(LIMITS);
    cold.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    cold.d.start_restore(cold.env.wall);
    cold.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    cold.send(Event::Restore { record: Stored::Person { number: 2, identity: identity(0, 2) } });
    cold.send(Event::Restore { record: Stored::Roles { project: 1, holdings } });
    cold.send(Event::Restore {
        record: Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
    });
    cold.send(Event::Restore { record: saved });
    cold.complete();
    assert_eq!(reply(&cold.request(10, 1, ask)), Reply::Outcome(Outcome::PersonTaken { task: 7 }));
}

#[test]
fn a_note_edit_routes_its_membership_and_retains_the_core_refusal() {
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::EditNote {
            name: 9,
            change: Box::new(NoteChange::Delete { recalled: 1 }),
            place: Box::new(jig_domain_contract::ops::NotePlace::People(NoteScope::Project)),
        },
    );
    let mut member = Test::new(LIMITS);
    member.member();
    let request = route(&member.request(10, 14, ask.clone()));
    let refused = member.send(Event::Decided { request, outcome: Outcome::refused(Refusal::NotOffered) });
    assert!(refused.iter().any(is_answer));
    assert_eq!(reply(&member.request(10, 14, ask.clone())), Reply::Outcome(Outcome::refused(Refusal::NotOffered)));

    let mut observer = Test::new(LIMITS);
    observer.member();
    observer.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) });
    let request = route(&observer.request(10, 14, ask.clone()));
    let refused = observer
        .send(Event::Decided { request, outcome: Outcome::refused(Refusal::Role { held: Some(Role::Observer) }) });
    assert_eq!(reply(&refused), Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Observer) })));
    assert!(refused.iter().any(is_answer));
    assert_eq!(
        reply(&observer.request(10, 14, ask)),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Observer) }))
    );
}

#[test]
fn only_held_policy_roles_consume_inbox_cache_room() {
    let mut test = Test::new(Limits { holdings: 1, ..LIMITS });
    test.member();
    test.send(Event::Roles {
        project: 1,
        holdings: Box::new([Holding { person: 1, role: Role::Policy { role: 99 } }]),
    });
    let absent = Entry {
        task: 7,
        project: 1,
        whom: Whom::Role { project: 1, role: 100 },
        kind: EntryKind::PersonTask,
        at: Wall::EPOCH,
    };
    test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(7), entries: Box::new([absent]) });
    let held = Entry { task: 8, whom: Whom::Role { project: 1, role: 99 }, ..absent };
    test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(8), entries: Box::new([held]) });
    assert_eq!(test.d.cached_waiting(&test.env.limits, 1).as_deref(), Some(&[held][..]));
    test.send(Event::Roles { project: 1, holdings: Box::new([]) });
    assert_eq!(test.d.cached_waiting(&test.env.limits, 1).as_deref(), Some(&[][..]));
}

#[test]
fn pending_duplicates_share_one_route_and_reserve_answer_room() {
    let mut test = Test::new(Limits { requests: 1, ..LIMITS });
    test.member();
    let routed = test.request(10, 1, ask(1));
    let token = route(&routed);
    assert_eq!(test.request(10, 1, ask(1)).len(), 0);
    assert_eq!(
        reply(&test.request(10, 1, ask(1))),
        Reply::Again(Again::TableFull(TableFull { table: FullTable::Waiters, figure: LIMITS.waiters }))
    );
    assert_eq!(reply(&test.request(10, 2, ask(1))), Reply::Again(Again::Full { held: 1, room_at: Wall::EPOCH }));
    assert_eq!(reply(&test.request(10, 1, ask(2))), Reply::Refused(Refusal::KeyConflict));
    let completed =
        test.send(Event::Decided { request: token, outcome: Outcome::Created { first: 90, last: 90, given: None } });
    assert_eq!(completed.iter().filter(|r| is_reply(r)).count(), 2);
    assert_eq!(
        reply(&test.request(10, 1, ask(1))),
        Reply::Outcome(Outcome::Created { first: 90, last: 90, given: None })
    );
}

#[test]
fn answered_keys_follow_people_across_signins_and_role_changes() {
    let mut test = Test::new(LIMITS);
    test.member();
    let rows = test.request(10, 1, ask(1));
    let token = route(&rows);
    test.send(Event::Decided { request: token, outcome: Outcome::Created { first: 90, last: 90, given: None } });
    let reply_to = test.to();
    test.send(Event::SignOut { reply_to, sign_in: 10 });
    test.signin(2, 11, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) });
    assert_eq!(
        reply(&test.request(11, 1, ask(1))),
        Reply::Outcome(Outcome::Created { first: 90, last: 90, given: None })
    );
    assert_eq!(reply(&test.request(11, 1, ask(2))), Reply::Refused(Refusal::KeyConflict));
}

#[test]
fn completed_key_replays_until_its_deadline_then_can_be_reused() {
    let mut test = Test::new(LIMITS);
    test.member();
    let token = route(&test.request(10, 1, ask(1)));
    test.send(Event::Decided { request: token, outcome: Outcome::Created { first: 90, last: 90, given: None } });
    assert_eq!(
        reply(&test.request(10, 1, ask(1))),
        Reply::Outcome(Outcome::Created { first: 90, last: 90, given: None })
    );
    test.env.now = Time::from_nanos(Duration::from_secs(120).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());
    // The old sign-in has expired too; a new sign-in still belongs to the same person.
    test.signin(2, 11, identity(0, 1));
    let fresh = test.request(11, 1, ask(1));
    assert!(fresh.contains(&Request::Erase { key: Key::Answer(RequestKey { person: 1, key: [1; 16] }) }));
    let token = route(&fresh);
    assert_ne!(token, Token::new(0));
}

#[test]
fn expired_completed_key_is_erased_in_sweep_and_frees_its_slot() {
    let limits = Limits { requests: 1, ..LIMITS };
    let mut test = Test::new(limits);
    test.d = Domain::new(&limits, Box::new([]), 2, Box::new([]));
    test.env.now = Time::from_nanos(Duration::from_secs(120).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());
    test.d.start_restore(test.env.wall);
    let key = RequestKey { person: 1, key: [1; 16] };
    let record = Stored::Answer {
        models: Box::new([]),
        key,
        intent: Box::new(ask(1)),
        outcome: Outcome::Created { first: 90, last: 90, given: None },
        at: Wall::EPOCH,
    };
    assert_eq!(test.send(Event::Restore { record: record.clone() }).len(), 0);
    test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    test.send(Event::Restore {
        record: Stored::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Member }]) },
    });
    test.send(Event::Restore {
        record: Stored::SignIn {
            number: 10,
            person: 1,
            expires: Wall::from_nanos(Duration::from_secs(180).as_nanos()),
        },
    });
    assert!(test.d.start_link());
    test.d.start_sweep();
    let mut out = Queue::uncapped();
    test.d.start_sweep_row(&test.env, &record, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Answer(key) }));
    assert!(out.is_empty());
    assert!(test.d.start_complete(&test.env));
    assert!(test.d.ready());
    let _routed = route(&test.request(10, 1, ask(1)));
}

#[test]
fn every_admission_point_refuses_without_partial_state() {
    let mut test =
        Test::new(Limits { people: 1, sign_ins: 1, projects: 1, holdings: 1, words: 1, spec_bytes: 1, ..LIMITS });
    test.member();
    assert_eq!(
        reply(&test.signin(2, 11, identity(0, 2))),
        Reply::Full { sign_ins: 1, earliest: Wall::from_nanos(SIGN_IN_WINDOW.as_nanos()) }
    );
    let reply_to = test.to();
    test.send(Event::SignOut { reply_to, sign_in: 10 });
    assert_eq!(reply(&test.signin(2, 11, identity(0, 2))), Reply::Again(Again::Busy));
    assert_eq!(signed_person(reply(&test.signin(3, 11, identity(0, 1)))), Some(1));
    let big = create_request(1, Box::new([1, 2]));
    assert_eq!(reply(&test.request(11, 1, big)), Reply::Refused(Refusal::Limit { which: LimitKind::Words }));
    let roles = test.send(Event::Roles { project: 2, holdings: Box::new([]) });
    assert_eq!(roles, [Request::RolesRefused { project: 2, outcome: Outcome::Again(Again::Busy) }]);
    let roles = test.send(Event::Roles {
        project: 1,
        holdings: Box::new([Holding { person: 1, role: Role::Owner }, Holding { person: 2, role: Role::Member }]),
    });
    assert_eq!(
        roles,
        [Request::RolesRefused { project: 1, outcome: Outcome::refused(Refusal::Limit { which: LimitKind::Roles }) }]
    );
}

#[test]
fn expiry_is_monotonic_even_when_wall_clock_moves_back() {
    let mut test = Test::new(LIMITS);
    test.member();
    test.env.now = Time::from_nanos(SIGN_IN_WINDOW.as_nanos());
    test.env.wall = Wall::EPOCH;
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::SignedOut);
    let mut out = Queue::uncapped();
    fire(&mut test.d, &test.env, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::SignIn(10) }));
}

#[test]
fn result_query_checks_monotonic_expiry_before_fire_after_backward_wall_jump() {
    let mut test = Test::new(LIMITS);
    test.env.wall = Wall::from_nanos(Duration::from_secs(100).as_nanos());
    test.member();
    assert_eq!(test.d.person(10, test.env.now, test.env.wall), Some(1));
    test.env.now = Time::from_nanos(SIGN_IN_WINDOW.as_nanos());
    test.env.wall = Wall::EPOCH;
    assert_eq!(test.d.person(10, test.env.now, test.env.wall), None);
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::SignedOut);
}

#[test]
fn restore_order_is_independent_and_bad_or_oversized_records_refuse_start() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.send(Event::Restore {
        record: Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
    });
    test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    test.complete();
    assert!(test.d.ready());
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.send(Event::Restore { record: Stored::SignIn { number: 10, person: 99, expires: Wall::from_nanos(1) } });
    assert!(!test.d.start_link());
    assert_eq!(
        test.d.restore_failure(),
        Some(RestoreFailure { key: Key::SignIn(10), cause: RestoreCause::Link { target: Key::Person(99) } })
    );
    assert!(!test.d.ready());
    test.env.limits.people = 0;
    test.d = Domain::new(&test.env.limits, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    assert_eq!(
        test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } }),
        [Request::RestoreRefused { key: Key::Person(1), refusal: Refusal::Limit { which: LimitKind::Restore } }]
    );
}

#[test]
fn replacing_a_roster_without_dropping_holders_only_saves_it() {
    const PROJECT: u32 = 1;
    const HOLDER: u64 = 1;
    let mut test = Test::new(LIMITS);
    test.send(Event::Roles { project: PROJECT, holdings: Box::new([Holding { person: HOLDER, role: Role::Member }]) });
    let holdings = Box::<[Holding]>::from([Holding { person: HOLDER, role: Role::Observer }]);
    assert_eq!(
        test.send(Event::Roles { project: PROJECT, holdings: holdings.clone() }),
        [Request::Save { record: Stored::Roles { project: PROJECT, holdings } }]
    );
}

#[test]
fn role_success_restores_before_identities_and_replays_after_roster_changes() {
    let mut live = Test::new(LIMITS);
    live.signin_bounded(1, 10, identity(0, 1));
    live.signin_bounded(2, 20, identity(0, 2));
    live.send_bounded(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::SetRoles { holdings: Box::new([Holding { person: 2, role: Role::Member }]) },
    );
    let request = route(live.request_bounded(10, 7, ask.clone()).as_slice());
    let reply_token = live.to().into_token();
    assert_eq!(
        live.send_bounded(Event::ApplyRoles { reply_to: ReplyTo::new(reply_token), request }).as_slice(),
        [
            Request::Save {
                record: Stored::Roles { project: 1, holdings: Box::new([Holding { person: 2, role: Role::Member }]) }
            },
            Request::ReadingLost { project: 1, parties: Box::new([1]) },
            Request::RolesApplied { reply_to: ReplyTo::new(reply_token), request, result: Ok(()) },
        ]
    );
    let outcome = Outcome::RolesSet { project: 1 };
    let completed = live.send_bounded(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(completed.as_slice()), Reply::Outcome(outcome.clone()));
    let mut cold = Test::new(LIMITS);
    cold.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    cold.d.start_restore(cold.env.wall);
    assert!(cold.send_bounded(Event::Restore { record: saved_answer(completed.as_slice()) }).is_empty());
    // The roster at the time differs from today's; the original owner is now an observer.
    assert!(
        cold.send_bounded(Event::Restore {
            record: Stored::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) }
        })
        .is_empty()
    );
    for person in [2, 1] {
        assert!(
            cold.send_bounded(Event::Restore {
                record: Stored::Person { number: person, identity: identity(0, person) }
            })
            .is_empty()
        );
    }
    assert!(cold.complete());
    assert!(cold.d.ready());
    cold.signin_bounded(3, 30, identity(0, 1));
    let replayed = cold.request_bounded(30, 7, ask.clone());
    assert_eq!(replayed.len(), 1, "replay emits no route or role write");
    assert_eq!(reply(replayed.as_slice()), Reply::Outcome(outcome.clone()));
    assert_eq!(cold.d.role(1, 1), Some(Role::Observer));
    assert_eq!(cold.d.role(2, 1), None);
    let request = route(cold.request_bounded(30, 8, ask).as_slice());
    assert_eq!(
        reply(
            cold.send_bounded(Event::Decided {
                request,
                outcome: Outcome::refused(Refusal::Role { held: Some(Role::Observer) }),
            })
            .as_slice()
        ),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Observer) }))
    );
}

#[test]
fn restored_role_success_checks_earlier_people_and_project_after_all_rows_arrive() {
    let key = RequestKey { person: 1, key: [7; 16] };
    for (project, person) in [(1, 99), (2, 1)] {
        let mut test = Test::new(LIMITS);
        test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
        test.d.start_restore(test.env.wall);
        assert!(
            test.send_bounded(Event::Restore {
                record: Stored::Answer {
                    models: Box::new([]),
                    key,
                    intent: Box::new(PartyIntent::one(
                        ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::SetRoles {
                            holdings: Box::new([Holding { person, role: Role::Member }])
                        }
                    )),
                    outcome: Outcome::RolesSet { project },
                    at: Wall::EPOCH,
                }
            })
            .is_empty()
        );
        test.send_bounded(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
        test.send_bounded(Event::Restore { record: Stored::Roles { project: 1, holdings: Box::new([]) } });
        assert!(!test.d.start_link());
        assert_eq!(
            test.d.restore_failure(),
            Some(RestoreFailure {
                key: Key::Answer(key),
                cause: RestoreCause::Link { target: if person == 99 { Key::Person(99) } else { Key::Roles(2) } },
            })
        );
        assert!(!test.d.ready());
    }
}

#[test]
fn refused_role_requests_restore_invalid_rosters_and_unknown_targets_for_replay() {
    for (role, project, holdings, refusal) in [
        (
            Role::Observer,
            1,
            Box::from([Holding { person: 0, role: Role::Owner }, Holding { person: 0, role: Role::Member }]),
            Refusal::Role { held: Some(Role::Observer) },
        ),
        (Role::Owner, 2, Box::from([Holding { person: 99, role: Role::Member }]), Refusal::Unknown),
        (
            Role::Owner,
            1,
            Box::from([Holding { person: 0, role: Role::Member }]),
            Refusal::Limit { which: LimitKind::Roles },
        ),
        (
            Role::Owner,
            1,
            Box::from([Holding { person: 1, role: Role::Owner }, Holding { person: 1, role: Role::Member }]),
            Refusal::Limit { which: LimitKind::Roles },
        ),
        (Role::Owner, 1, Box::from([Holding { person: 99, role: Role::Member }]), Refusal::Unknown),
    ] {
        let mut live = Test::new(LIMITS);
        live.signin_bounded(1, 10, identity(0, 1));
        live.send_bounded(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role }]) });
        let ask =
            PartyIntent::one(ApplicationScope::Project(project), jig_domain_contract::ops::Op::SetRoles { holdings });
        let mut rows = live.request_bounded(10, 7, ask.clone());
        if project == 2 {
            assert_eq!(rows.len(), 1);
            assert_eq!(reply(rows.as_slice()), Reply::Refused(Refusal::Unknown));
            rows = List::with_capacity(1);
            rows.push(Request::Save {
                record: Stored::Answer {
                    key: RequestKey { person: 1, key: [7; 16] },
                    intent: Box::new(ask.clone()),
                    models: Box::new([]),
                    outcome: Outcome::refused(refusal.clone()),
                    at: Wall::EPOCH,
                },
            })
            .expect("earlier unknown-project answer");
        } else {
            let request = route(rows.as_slice());
            if role == Role::Owner && project == 1 {
                let reply_token = live.to().into_token();
                assert_eq!(
                    live.send_bounded(Event::ApplyRoles { reply_to: ReplyTo::new(reply_token), request }).as_slice(),
                    [Request::RolesApplied {
                        reply_to: ReplyTo::new(reply_token),
                        request,
                        result: Err(Outcome::refused(refusal.clone()))
                    }]
                );
            }
            rows = live.send_bounded(Event::Decided { request, outcome: Outcome::refused(refusal.clone()) });
            assert_eq!(reply(rows.as_slice()), Reply::Outcome(Outcome::refused(refusal.clone())));
        }
        let mut cold = Test::new(LIMITS);
        cold.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
        cold.d.start_restore(cold.env.wall);
        assert!(cold.send_bounded(Event::Restore { record: saved_answer(rows.as_slice()) }).is_empty());
        cold.send_bounded(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
        // Even a refused unknown project needs no present membership row.
        assert!(cold.complete());
        assert!(cold.d.ready());
        cold.signin_bounded(2, 20, identity(0, 1));
        let replayed = cold.request_bounded(20, 7, ask);
        assert_eq!(replayed.len(), 1);
        assert_eq!(reply(replayed.as_slice()), Reply::Outcome(Outcome::refused(refusal.clone())));
    }
}

#[test]
fn initial_owners_bootstrap_all_projects_atomically_and_never_regrant() {
    let owners = Box::new([
        InitialOwner { project: 1, identity: IdentityKey { provider: 0, subject: 1_u64.to_be_bytes().into() } },
        InitialOwner { project: 2, identity: IdentityKey { provider: 0, subject: 1_u64.to_be_bytes().into() } },
    ]);
    let mut test = Test::new(Limits { holdings: 1, ..LIMITS });
    test.d = Domain::new(&test.env.limits, owners, 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.send(Event::Restore { record: Stored::Roles { project: 1, holdings: Box::new([]) } });
    test.send(Event::Restore {
        record: Stored::Roles { project: 2, holdings: Box::new([Holding { person: 9, role: Role::Member }]) },
    });
    test.send(Event::Restore { record: Stored::Person { number: 9, identity: identity(0, 9) } });
    test.complete();
    let refused = test.signin(1, 10, identity(0, 1));
    assert_eq!(reply(&refused), Reply::Again(Again::Busy));
    assert_eq!(refused.len(), 1, "bootstrap refusal makes no record");
    test.send(Event::Roles { project: 2, holdings: Box::new([]) });
    let made = test.signin(2, 10, identity(0, 1));
    assert_eq!(made.iter().filter(|r| is_roles(r)).count(), 2);
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 2, role: Role::Observer }]) });
    let again = test.signin(3, 11, identity(0, 1));
    assert!(!again.iter().any(is_roles));
    let request = route(&test.request(11, 1, ask(1)));
    assert_eq!(
        reply(
            &test.send(Event::Decided {
                request,
                outcome: Outcome::refused(Refusal::Role { held: Some(Role::Observer) }),
            })
        ),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Observer) }))
    );
}

#[test]
fn first_owners_seed_their_roles_on_the_first_start_only() {
    let owner = IdentityKey { provider: 0, subject: 1_u64.to_be_bytes().into() };
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&test.env.limits, Box::new([InitialOwner { project: 1, identity: owner }]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.d.end_seeding();
    test.send(Event::Roles { project: 1, holdings: Box::new([]) });
    test.complete();
    let made = test.signin(1, 10, identity(0, 1));
    assert_eq!(signed_person(reply(&made)), Some(1));
    assert!(!made.iter().any(is_roles), "a restart's first sign-in seeds nothing");
}

fn signed_person(reply: Reply) -> Option<u64> {
    match reply {
        Reply::SignedIn { person, .. } => Some(person),
        Reply::Signer(_)
        | Reply::Full { .. }
        | Reply::SignedOut
        | Reply::Renewed { .. }
        | Reply::Again(_)
        | Reply::Outcome(_)
        | Reply::Refused(_) => None,
    }
}

fn is_reply(request: &Request) -> bool {
    match request {
        Request::Reply { .. } => true,
        Request::Save { .. }
        | Request::Erase { .. }
        | Request::Route { .. }
        | Request::ReadingLost { .. }
        | Request::RolesApplied { .. }
        | Request::RolesRefused { .. }
        | Request::ServiceMade { .. }
        | Request::Act { .. }
        | Request::Acted { .. }
        | Request::ConnectorActed { .. }
        | Request::NeedArrived { .. }
        | Request::RestoreRefused { .. } => false,
    }
}

fn is_answer(request: &Request) -> bool {
    match request {
        Request::Save { record } => match record {
            Stored::Answer { .. } => true,
            Stored::Person { .. }
            | Stored::ReadResults { .. }
            | Stored::EndedRead { .. }
            | Stored::ReadConversation { .. }
            | Stored::SignIn { .. }
            | Stored::Roles { .. }
            | Stored::Acted { .. }
            | Stored::Deleted { .. }
            | Stored::Deletion { .. }
            | Stored::Public { .. }
            | Stored::Policy { .. } => false,
        },
        Request::Reply { .. }
        | Request::Erase { .. }
        | Request::Route { .. }
        | Request::ReadingLost { .. }
        | Request::RolesApplied { .. }
        | Request::RolesRefused { .. }
        | Request::ServiceMade { .. }
        | Request::Act { .. }
        | Request::Acted { .. }
        | Request::ConnectorActed { .. }
        | Request::NeedArrived { .. }
        | Request::RestoreRefused { .. } => false,
    }
}

fn is_roles(request: &Request) -> bool {
    match request {
        Request::Save { record } => match record {
            Stored::Roles { .. } => true,
            Stored::Person { .. }
            | Stored::ReadResults { .. }
            | Stored::EndedRead { .. }
            | Stored::ReadConversation { .. }
            | Stored::SignIn { .. }
            | Stored::Answer { .. }
            | Stored::Acted { .. }
            | Stored::Deleted { .. }
            | Stored::Deletion { .. }
            | Stored::Public { .. }
            | Stored::Policy { .. } => false,
        },
        Request::Reply { .. }
        | Request::Erase { .. }
        | Request::Route { .. }
        | Request::ReadingLost { .. }
        | Request::RolesApplied { .. }
        | Request::RolesRefused { .. }
        | Request::ServiceMade { .. }
        | Request::Act { .. }
        | Request::Acted { .. }
        | Request::ConnectorActed { .. }
        | Request::NeedArrived { .. }
        | Request::RestoreRefused { .. } => false,
    }
}

#[test]
fn equal_keys_of_different_people_are_independent() {
    let mut test = Test::new(LIMITS);
    test.member();
    test.signin(2, 20, identity(0, 2));
    test.send(Event::Roles {
        project: 1,
        holdings: Box::new([Holding { person: 1, role: Role::Member }, Holding { person: 2, role: Role::Member }]),
    });
    let first = route(&test.request(10, 1, ask(1)));
    let second = route(&test.request(20, 1, ask(1)));
    assert_ne!(first, second);
    test.send(Event::Decided { request: first, outcome: Outcome::Created { first: 90, last: 90, given: None } });
    test.send(Event::Decided { request: second, outcome: Outcome::Created { first: 91, last: 91, given: None } });
    assert_eq!(
        reply(&test.request(10, 1, ask(1))),
        Reply::Outcome(Outcome::Created { first: 90, last: 90, given: None })
    );
    assert_eq!(
        reply(&test.request(20, 1, ask(1))),
        Reply::Outcome(Outcome::Created { first: 91, last: 91, given: None })
    );
}

#[test]
fn pending_capacity_refuses_before_routing_and_the_key_can_retry() {
    const PENDING_ROOM: u32 = 1; // One keyed flight in progress leaves no room.
    let mut test = Test::new(Limits { pending: PENDING_ROOM, ..LIMITS });
    test.member();
    let first = route(&test.request(10, 1, ask(1)));
    assert_eq!(
        reply(&test.request(10, 2, ask(1))),
        Reply::Again(Again::TableFull(TableFull { table: FullTable::PendingKeys, figure: PENDING_ROOM }))
    );
    assert_eq!(
        test.d.capacity_refusals().get(0).expect("pending pressure").cause,
        CapacityCause::Pending { limit: PENDING_ROOM }
    );
    test.send(Event::Decided {
        request: first,
        outcome: Outcome::refused(Refusal::Authority { proposable: None, lacking: Lack::Shape }),
    });
    route(&test.request(10, 2, ask(1)));
}

#[test]
fn root_pressure_answers_every_waiter_and_releases_the_key_for_retry() {
    for again in [
        Again::Busy,
        Again::NotReady,
        Again::TableFull(TableFull { table: FullTable::CreationFlights, figure: LIMITS.pending }),
    ] {
        let mut test = Test::new(Limits { requests: 1, ..LIMITS });
        test.member();
        let first = route(&test.request(10, 1, ask(1)));
        assert_eq!(test.request(10, 1, ask(1)).len(), 0);
        let rows = test.send(Event::Decided { request: first, outcome: Outcome::Again(again) });
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(is_reply), "retryable pressure saves no completed answer");
        assert_eq!(reply(&rows), Reply::Again(again));
        let retry = route(&test.request(10, 1, ask(1)));
        assert_ne!(first, retry, "retired route tokens fence earlier completions");
        test.send(Event::Decided { request: retry, outcome: Outcome::Created { first: 90, last: 90, given: None } });
        assert_eq!(
            reply(&test.request(10, 1, ask(1))),
            Reply::Outcome(Outcome::Created { first: 90, last: 90, given: None })
        );
    }
}

#[test]
fn identity_limits_clock_overflow_and_duplicate_holdings_leave_no_records() {
    let mut test = Test::new(Limits { identity_bytes: 1, ..LIMITS });
    assert_eq!(
        reply(&test.signin(1, 10, identity(0, 1))),
        Reply::Refused(Refusal::Limit { which: LimitKind::Identity })
    );
    test.env.limits = LIMITS;
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.complete();
    test.env.wall = Wall::from_nanos(u64::MAX);
    assert_eq!(
        reply(&test.signin(1, 10, identity(0, 1))),
        Reply::Refused(Refusal::Limit { which: LimitKind::Arithmetic })
    );
    test.env.wall = Wall::EPOCH;
    test.member();
    let rows = test.send(Event::Roles {
        project: 1,
        holdings: Box::new([Holding { person: 1, role: Role::Owner }, Holding { person: 1, role: Role::Member }]),
    });
    assert_eq!(
        rows,
        [Request::RolesRefused { project: 1, outcome: Outcome::refused(Refusal::Limit { which: LimitKind::Roles }) }]
    );
    route(&test.request(10, 1, ask(1)));
}

#[test]
fn calls_before_restore_and_after_failed_restore_are_answered_not_ready() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    assert_eq!(reply(&test.signin(1, 10, identity(0, 1))), Reply::Again(Again::NotReady));
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::Again(Again::NotReady));
    test.send(Event::Restore {
        record: Stored::Answer {
            models: Box::new([]),
            key: RequestKey { person: 99, key: [1; 16] },
            intent: Box::new(create_request(1, Box::new([0; 9]))),
            outcome: Outcome::Created { first: 90, last: 90, given: None },
            at: Wall::EPOCH,
        },
    });
    test.complete();
    assert!(!test.d.ready());
    assert_eq!(reply(&test.signin(1, 10, identity(0, 1))), Reply::Again(Again::NotReady));
}

#[test]
fn expiry_projection_uses_the_environment_when_restore_finishes() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    test.send(Event::Restore {
        record: Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
    });
    test.env.now = Time::from_nanos(Duration::from_secs(30).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(50).as_nanos());
    test.complete();
    test.env.now = Time::from_nanos(Duration::from_secs(45).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(55).as_nanos());
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::SignedOut);
}

#[test]
fn authenticated_escalation_decisions_route_without_membership_and_io_pressure_is_retryable() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([]) });
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::DecideEscalation { task: 9, revision: 2, decision: EscalationDecision::Pass },
    );
    let routed = test.request(10, 2, ask.clone());
    assert!(routed.iter().any(|row| match row {
        Request::Route { person, role, intent: routed, .. } =>
            *person == 1 && role.is_none() && **routed == ask.clone(),
        Request::Reply { .. }
        | Request::Save { .. }
        | Request::Erase { .. }
        | Request::ReadingLost { .. }
        | Request::RolesApplied { .. }
        | Request::RolesRefused { .. }
        | Request::ServiceMade { .. }
        | Request::Act { .. }
        | Request::Acted { .. }
        | Request::ConnectorActed { .. }
        | Request::NeedArrived { .. }
        | Request::RestoreRefused { .. } => false,
    }));
    let request = route(&routed);
    assert_eq!(
        reply(&test.send(Event::Decided { request, outcome: Outcome::Again(Again::Busy) })),
        Reply::Again(Again::Busy)
    );
    let retried = test.request(10, 2, ask.clone());
    let request = route(&retried);
    let outcome = Outcome::EscalationDecided {
        task: 9,
        revision: 2,
        by: 7,
        at: Wall::from_nanos(0),
        choice: EscalationChoice::Passed,
    };
    test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&test.request(10, 2, ask)), Reply::Outcome(outcome.clone()));
    assert_eq!(
        reply(&test.request(
            10,
            2,
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::DecideEscalation {
                    task: 9,
                    revision: 2,
                    decision: EscalationDecision::Release
                }
            )
        )),
        Reply::Refused(Refusal::KeyConflict)
    );
    // A 60-second lifetime gives the sign-in another 30 seconds before expiry.
    test.env.now = Time::from_nanos(Duration::from_secs(90).as_nanos());
    assert_eq!(
        reply(&test.request(
            10,
            3,
            PartyIntent::one(
                ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::DecideEscalation {
                    task: 9,
                    revision: 2,
                    decision: EscalationDecision::Pass
                }
            )
        )),
        Reply::SignedOut
    );
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "the test scripts only three revision-bearing asks")]
fn a_decisions_revision_is_part_of_its_keyed_payload_and_moved_facts_replay() {
    let asks = [
        PartyIntent::one(
            ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: 7, revision: 1, again: None },
        ),
        PartyIntent::one(
            ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task: 7,
                revision: 1,
                result: PersonResult::Report { words: Box::new([1]) },
            },
        ),
        PartyIntent::one(
            ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Amend {
                task: 7,
                revision: 1,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(fixtures::unchanged(b"")),
                    release: None,
                },
            },
        ),
    ];
    let facts = [
        Moved::Hold { revision: 2, reason: HoldReason::Budget },
        Moved::Person { revision: 2 },
        Moved::Spec { revision: 2 },
    ];
    for (ask, now) in asks.into_iter().zip(facts) {
        let mut test = Test::new(LIMITS);
        test.member();
        let request = route(&test.request(10, 14, ask.clone()));
        let outcome = Outcome::refused(Refusal::Moved { now });
        let outputs = test.send(Event::Decided { request, outcome: outcome.clone() });
        assert_eq!(reply(&outputs), Reply::Outcome(outcome.clone()));
        assert_eq!(reply(&test.request(10, 14, ask.clone())), Reply::Outcome(outcome.clone()));
        let mut changed = ask;
        match changed.ops.get_mut(0).expect("revision-bearing operation") {
            jig_domain_contract::ops::Op::Release { revision, .. }
            | jig_domain_contract::ops::Op::AnswerPerson { revision, .. }
            | jig_domain_contract::ops::Op::Amend { revision, .. } => *revision = 2,
            _ => panic!("only revision-bearing acts scripted"),
        }
        assert_eq!(reply(&test.request(10, 14, changed)), Reply::Refused(Refusal::KeyConflict));
    }
}

#[test]
fn every_final_refusal_keeps_its_facts_under_the_key_when_roles_and_time_change() {
    for refusal in [
        Refusal::Role { held: Some(Role::Member) },
        Refusal::Authority { proposable: None, lacking: Lack::Budget { needs: 30, left: 11 } },
        Refusal::Authority { proposable: None, lacking: Lack::Grant { kind: 5 } },
        Refusal::Authority { proposable: None, lacking: Lack::TaskKind { executor: None } },
        Refusal::Authority { proposable: Some(Accepter::Nobody), lacking: Lack::Approver },
        Refusal::Authority { proposable: None, lacking: Lack::Depth { most: 2 } },
        Refusal::Authority { proposable: None, lacking: Lack::Deadline },
        Refusal::Authority { proposable: None, lacking: Lack::Tasks { left: 3 } },
        Refusal::Limit { which: LimitKind::ProjectLiveTasks },
        Refusal::Limit { which: LimitKind::InboxFull },
        Refusal::Limit { which: LimitKind::Words },
        Refusal::Moved { now: Moved::Hold { revision: 8, reason: HoldReason::Placed { hold: 2 } } },
        Refusal::Moved { now: Moved::Spec { revision: 4 } },
        Refusal::Moved { now: Moved::Person { revision: 3 } },
        Refusal::Moved { now: Moved::Note { revision: 2 } },
        Refusal::Ended { how: Ending::Done },
        Refusal::Ended { how: Ending::Failed },
        Refusal::Ended { how: Ending::Cancelled { by: Party::Person(2), at: Wall::from_nanos(10) } },
        Refusal::Ended { how: Ending::Decided { by: 2, at: Wall::from_nanos(10) } },
        Refusal::Ended { how: Ending::Deleted },
        Refusal::NotWaiting,
        Refusal::NoFurther,
        Refusal::Unknown,
        Refusal::NotOffered,
        Refusal::KeyConflict,
        Refusal::NoEscalationHolder,
    ] {
        let mut test = Test::new(LIMITS);
        test.member();
        let request = route(&test.request(10, 1, ask(1)));
        let outcome = Outcome::refused(refusal.clone());
        let decided = test.send(Event::Decided { request, outcome: outcome.clone() });
        assert_eq!(reply(&decided), Reply::Outcome(outcome.clone()));
        assert!(decided.iter().any(is_answer));
        test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) });
        test.env.wall = Wall::from_nanos(20);
        let replay = test.request(10, 1, ask(1));
        assert_eq!(replay.len(), 1);
        assert_eq!(reply(&replay), Reply::Outcome(outcome.clone()));
    }
}

fn application(digest: u8) -> PartyIntent {
    PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Application { connector: 2, digest: [digest; 32] },
    )
}

#[test]
fn application_keys_join_flights_and_replay_opaque_tokens_across_sign_ins_and_restore() {
    let mut test = Test::new(LIMITS);
    test.member();
    test.signin(99, 11, identity(0, 1));
    let request = route(&test.request(10, 7, application(1)));
    assert_eq!(test.request(11, 7, application(1)).len(), 0);
    assert_eq!(reply(&test.request(10, 7, application(2))), Reply::Refused(Refusal::KeyConflict));
    assert_eq!(reply(&test.request(10, 7, ask(1))), Reply::Refused(Refusal::KeyConflict));
    let outcome = Outcome::Applied { connector: 2, token: Token::new(42) };
    let rows = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(
        rows.iter()
            .filter(|row| match row {
                Request::Reply { .. } => true,
                Request::Route { .. }
                | Request::Save { .. }
                | Request::Erase { .. }
                | Request::ServiceMade { .. }
                | Request::ReadingLost { .. }
                | Request::RolesApplied { .. }
                | Request::RolesRefused { .. }
                | Request::Act { .. }
                | Request::Acted { .. }
                | Request::ConnectorActed { .. }
                | Request::NeedArrived { .. }
                | Request::RestoreRefused { .. } => false,
            })
            .count(),
        2
    );
    let saved = saved_answer(&rows);
    assert_eq!(reply(&test.request(11, 7, application(1))), Reply::Outcome(outcome.clone()));
    test.send(Event::Roles { project: 1, holdings: Box::new([]) });
    assert_eq!(reply(&test.request(10, 7, application(1))), Reply::Outcome(outcome.clone()));
    let mut d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    d.start_restore(test.env.wall);
    for record in [
        Stored::Person { number: 1, identity: identity(0, 1) },
        Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
        saved,
    ] {
        let mut out = Queue::uncapped();
        step(&mut d, &test.env, Event::Restore { record }, &mut out);
        assert!(out.is_empty());
    }
    test.d = d;
    assert!(test.complete());
    assert_eq!(reply(&test.request(10, 7, application(1))), Reply::Outcome(outcome.clone()));
    assert_eq!(reply(&test.request(10, 7, application(2))), Reply::Refused(Refusal::KeyConflict));
}

#[test]
fn application_admission_shares_capacity_and_retention_and_requires_a_live_sign_in_and_role() {
    let mut test = Test::new(Limits { requests: 1, ..LIMITS });
    assert_eq!(reply(&test.request(10, 1, application(1))), Reply::SignedOut);
    test.member();
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Observer }]) });
    let request = route(&test.request(10, 1, application(1)));
    assert_eq!(reply(&test.request(10, 2, ask(1))), Reply::Again(Again::Full { held: 1, room_at: Wall::EPOCH }));
    let outcome = Outcome::Applied { connector: 2, token: Token::new(42) };
    test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(
        reply(&test.request(10, 2, application(1))),
        Reply::Again(Again::Full { held: 1, room_at: Wall::from_nanos(120_000_000_000) })
    );
    test.env.now = test.env.now.saturating_add(LIMITS.request_retention);
    test.env.wall = Wall::from_nanos(LIMITS.request_retention.as_nanos());
    test.signin(1, 11, identity(0, 1));
    assert_ne!(route(&test.request(11, 1, application(2))), Token::new(0));
    let mut no_role = Test::new(LIMITS);
    no_role.signin(1, 10, identity(0, 1));
    no_role.send(Event::Roles { project: 1, holdings: Box::new([]) });
    assert_eq!(
        reply(&no_role.request(10, 1, application(1))),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: None }))
    );
}

#[test]
fn a_said_answer_keeps_the_release_fact_and_request_choice() {
    let mut test = Test::new(LIMITS);
    test.member();
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Message {
            task: 7,
            words: Box::new([1]),
            kind: jig_domain_contract::ops::MessageKind::Words,
        },
    );
    let request = route(&test.request(10, 1, ask.clone()));
    let outcome = Outcome::Said { task: 7, message: 8 };
    let out = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&out), Reply::Outcome(outcome.clone()));
    assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(outcome.clone()));
}

#[test]
fn needs_count_every_live_entry_across_projects_past_the_cache() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    for project in [1, 2] {
        test.send(Event::Roles { project, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
    }
    for task in 1..=5 {
        let project = if task % 2 == 0 { 2 } else { 1 };
        let entry = Entry { task, project, whom: Whom::Person(1), kind: EntryKind::PersonTask, at: Wall::EPOCH };
        test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(task), entries: Box::new([entry]) });
    }
    assert_eq!(test.d.needs(1), Some(5));
    assert_eq!(test.d.cached_waiting(&LIMITS, 1).unwrap().len(), 2);
    assert!(test.d.source_needs(1, NeedSource::Task(1)), "oldest need remains counted after cache eviction");
    test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(1), entries: Box::new([]) });
    assert_eq!(test.d.needs(1), Some(4));
    test.send(Event::Roles { project: 2, holdings: Box::new([]) });
    assert_eq!(test.d.needs(1), Some(2), "only current project roles contribute");
}

#[test]
fn a_role_need_leaves_every_holders_count_when_one_acts() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.signin(2, 20, identity(0, 2));
    test.send(Event::Roles {
        project: 1,
        holdings: Box::new([Holding { person: 1, role: Role::Member }, Holding { person: 2, role: Role::Member }]),
    });
    for task in 1..=3 {
        let entry = Entry {
            task,
            project: 1,
            whom: Whom::Role { project: 1, role: Role::Member.number() },
            kind: EntryKind::PersonTask,
            at: Wall::EPOCH,
        };
        test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(task), entries: Box::new([entry]) });
    }
    assert_eq!(test.d.needs(1), Some(3));
    assert_eq!(test.d.needs(2), Some(3));
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Project(1), jig_domain_contract::ops::Op::TakePerson { task: 1 }),
    ));
    test.send(Event::Decided { request, outcome: Outcome::PersonTaken { task: 1 } });
    test.send(Event::Waiting { first_questions: 0, source: NeedSource::Task(1), entries: Box::new([]) });
    assert_eq!(test.d.needs(1), Some(2));
    assert_eq!(test.d.needs(2), Some(2));
}

#[test]
fn an_amendment_answer_keeps_the_release_fact_and_named_hold_in_its_key() {
    let mut test = Test::new(LIMITS);
    test.member();
    let change = fixtures::unchanged(b"");
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Amend {
            task: 7,
            revision: 1,
            change: jig_domain_contract::ops::Amending::People {
                amendment: Box::new(change.clone()),
                release: Some(2),
            },
        },
    );
    let request = route(&test.request(10, 1, ask.clone()));
    let outcome = Outcome::Amended { task: 7, released: true };
    let out = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&out), Reply::Outcome(outcome.clone()));
    assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(outcome.clone()));
    let changed = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Amend {
            task: 7,
            revision: 1,
            change: jig_domain_contract::ops::Amending::People { amendment: Box::new(change), release: Some(3) },
        },
    );
    assert_eq!(reply(&test.request(10, 1, changed)), Reply::Refused(Refusal::KeyConflict));
}

#[test]
fn capacity_facts_keep_actual_times_replay_and_diagnostics_independent() {
    let mut test = Test::new(Limits { requests: 1, room_refusals: 1, facts: 0, ..LIMITS });
    test.member();
    let request = route(&test.request(10, 1, ask(1)));
    assert_eq!(test.request(10, 1, ask(1)).len(), 0);
    test.env.wall = Wall::from_nanos(7);
    assert_eq!(
        reply(&test.request(10, 1, ask(1))),
        Reply::Again(Again::TableFull(TableFull { table: FullTable::Waiters, figure: LIMITS.waiters }))
    );
    let first = test.d.capacity_refusals();
    assert_eq!(first.len(), 1);
    assert_eq!(first.get(0).expect("waiter refusal").cause, CapacityCause::Waiters { limit: 2 });
    assert_eq!(first.get(0).expect("actual time").at, test.env.wall);
    test.env.wall = Wall::from_nanos(8);
    assert_eq!(
        reply(&test.request(10, 2, ask(1))),
        Reply::Again(Again::Full { held: 1, room_at: Wall::from_nanos(8) })
    );
    assert_eq!(test.d.capacity_refusals_lost(), 1);
    let entrance = test.d.capacity_refusals();
    let value = entrance.get(0).expect("request pressure");
    assert_eq!(value.key, RequestKey { person: 1, key: [2; 16] });
    assert_eq!(value.project, Some(1));
    assert_eq!(value.action, CapacityAction::Create);
    assert_eq!(value.cause, CapacityCause::Requests { limit: 1 });
    assert_eq!(value.at, Wall::from_nanos(8));
    assert_eq!(reply(&test.request(10, 1, ask(2))), Reply::Refused(Refusal::KeyConflict));
    assert_eq!(test.d.capacity_refusals(), entrance);
    assert_eq!(test.d.pop_fact(), None);
    assert_eq!(test.d.capacity_refusals(), entrance);
    test.env.wall = Wall::from_nanos(9);
    let refusal = Outcome::refused(Refusal::Limit { which: LimitKind::LiveTasks });
    let completed = test.send(Event::Decided { request, outcome: refusal.clone() });
    assert_eq!(reply(&completed), Reply::Outcome(refusal.clone()));
    let permanent = test.d.capacity_refusals();
    assert_eq!(permanent.len(), 2);
    assert_eq!(permanent.get(0).expect("newest answer").key.key, [1; 16]);
    assert_eq!(permanent.get(0).expect("original time").at, Wall::from_nanos(9));
    test.env.wall = Wall::from_nanos(10);
    assert_eq!(reply(&test.request(10, 1, ask(1))), Reply::Outcome(refusal));
    assert_eq!(test.d.capacity_refusals(), permanent, "replay creates no refusal or new timestamp");
    let mut cold = Test::new(test.env.limits);
    cold.env.wall = test.env.wall;
    cold.d = Domain::new(&cold.env.limits, Box::new([]), 2, Box::new([]));
    cold.d.start_restore(cold.env.wall);
    cold.send(Event::Restore { record: saved_answer(&completed) });
    cold.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    cold.complete();
    assert!(cold.d.ready());
    let restored = cold.d.capacity_refusals();
    assert_eq!(restored.len(), 1, "entrance history is live-only");
    assert_eq!(restored.get(0), permanent.get(0), "permanent facts retain the durable answer time");
    assert_eq!(cold.d.capacity_refusals_lost(), 0);
    cold.env.wall = Wall::from_nanos(Duration::from_secs(120).as_nanos() + 10);
    cold.env.now = Time::from_nanos(cold.env.wall.as_nanos());
    let mut out = Queue::uncapped();
    fire(&mut cold.d, &cold.env, &mut out);
    assert!(cold.d.capacity_refusals().is_empty(), "permanent facts follow keyed-answer retention");
}

#[test]
fn zero_room_history_counts_omissions_without_changing_busy_or_key_admission() {
    const DISABLED: u32 = 0; // No pending-key room and no diagnostic entries.
    let mut test = Test::new(Limits { pending: DISABLED, room_refusals: DISABLED, ..LIMITS });
    test.member();
    let full = Reply::Again(Again::TableFull(TableFull { table: FullTable::PendingKeys, figure: DISABLED }));
    assert_eq!(reply(&test.request(10, 1, ask(1))), full);
    assert!(test.d.capacity_refusals().is_empty());
    assert_eq!(test.d.capacity_refusals_lost(), 1);
    assert_eq!(reply(&test.request(10, 1, ask(1))), full);
    assert_eq!(test.d.capacity_refusals_lost(), 2);
    assert!(!valid(&Limits { requests: u32::MAX, room_refusals: 1, ..LIMITS }));
    assert_eq!(capacity::permanent(&Outcome::refused(Refusal::Limit { which: LimitKind::Words })), None);
    assert_eq!(capacity::permanent(&Outcome::refused(Refusal::Role { held: Some(Role::Observer) })), None);
    assert_eq!(
        capacity::permanent(&Outcome::Again(Again::Busy)),
        None,
        "routed busy is not assumed to be room pressure"
    );
}

#[test]
fn read_position_room_pressure_keeps_scoped_identity_without_a_project() {
    const PENDING_ROOM: u32 = 0; // No slot in which to hold the read position.
    let mut test = Test::new(Limits { pending: PENDING_ROOM, room_refusals: 1, ..LIMITS });
    test.member();
    let seen = Seen::Conversation { task: 91, through: 8 };
    test.env.wall = Wall::from_nanos(17);
    assert_eq!(
        reply(&test.request(
            10,
            3,
            PartyIntent::one(ApplicationScope::Own, jig_domain_contract::ops::Op::Seen { seen })
        )),
        Reply::Again(Again::TableFull(TableFull { table: FullTable::PendingKeys, figure: PENDING_ROOM }))
    );
    let facts = test.d.capacity_refusals();
    assert_eq!(facts.len(), 1);
    assert_eq!(
        *facts.get(0).expect("scoped refusal"),
        CapacityRefusal {
            key: RequestKey { person: 1, key: [3; 16] },
            project: None,
            action: CapacityAction::MarkSeen { seen },
            at: Wall::from_nanos(17),
            cause: CapacityCause::Pending { limit: PENDING_ROOM },
        }
    );
    assert_eq!(capacity::permanent(&Outcome::MarkedSeen { seen }), None);
}

#[test]
fn inbox_counts_follow_current_project_roles_without_losing_archived_census() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    for project in [1, 2] {
        test.send(Event::Roles { project, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
    }
    test.send(Event::ChatState {
        party: 1,
        project: 2,
        task: 9,
        last_reply: 3,
        live: false,
        seen: None,
        replies: Box::new([]),
    });
    test.d.remember_result(
        &LIMITS,
        1,
        ResultRef { task: 7, project: 2, at: Wall::from_nanos(7), position: 7, forgettable: None },
    );
    test.d.remember_result(
        &LIMITS,
        1,
        ResultRef { task: 8, project: 1, at: Wall::from_nanos(8), position: 8, forgettable: None },
    );
    assert_eq!(test.d.counts(&LIMITS, 1), Some(Counts { needs: 0, unread: 2, more_unread: true }));
    test.send(Event::Roles { project: 2, holdings: Box::new([]) });
    assert_eq!(test.d.counts(&LIMITS, 1), Some(Counts { needs: 0, unread: 1, more_unread: false }));
    test.send(Event::Roles { project: 2, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
    assert_eq!(test.d.counts(&LIMITS, 1), Some(Counts { needs: 0, unread: 2, more_unread: true }));
    let updates = test.d.cached_updates(&LIMITS, 1).expect("known party");
    assert_eq!(
        updates[0],
        Update::Result(ResultRef { task: 8, project: 1, at: Wall::from_nanos(8), position: 8, forgettable: None })
    );
    assert_eq!(
        updates[1],
        Update::Result(ResultRef { task: 7, project: 2, at: Wall::from_nanos(7), position: 7, forgettable: None })
    );
}

mod need_counts;

#[test]
fn a_proposal_makers_kind_is_kept_in_its_key_and_restored_answer() {
    for proposer in [Proposer::Task(7), Proposer::Party(7)] {
        let mut test = Test::new(LIMITS);
        test.member();
        let ask = PartyIntent::one(
            ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer,
                proposal: 8,
                decision: ProposalDecision::Accept,
                running: None,
            },
        );
        let request = route(&test.request(10, 1, ask.clone()));
        let outcome = Outcome::ProposalDecided {
            proposer,
            proposal: 8,
            by: 1,
            at: Wall::EPOCH,
            choice: ProposalChoice::Accepted,
            repeated: false,
        };
        let completed = test.send(Event::Decided { request, outcome: outcome.clone() });
        assert_eq!(reply(&completed), Reply::Outcome(outcome.clone()));
        let saved = saved_answer(&completed);
        let other = match proposer {
            Proposer::Task(number) => Proposer::Party(number),
            Proposer::Party(number) => Proposer::Task(number),
        };
        let other_ask = PartyIntent::one(
            ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: other,
                proposal: 8,
                decision: ProposalDecision::Accept,
                running: None,
            },
        );
        assert_eq!(reply(&test.request(10, 1, other_ask.clone())), Reply::Refused(Refusal::KeyConflict));
        test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
        test.d.start_restore(test.env.wall);
        for record in [
            Stored::Person { number: 1, identity: identity(0, 1) },
            Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
            saved,
        ] {
            assert_eq!(test.send(Event::Restore { record }).len(), 0);
        }
        assert!(test.complete());
        assert_eq!(reply(&test.request(10, 1, ask)), Reply::Outcome(outcome.clone()));
        assert_eq!(reply(&test.request(10, 1, other_ask)), Reply::Refused(Refusal::KeyConflict));
    }
}

mod utf8;

mod create;

mod application_scope;

mod compound;
mod ended;

mod moving_chat;

#[test]
fn a_stored_account_sign_in_answer_keeps_its_address() {
    let mut test = Test::new(LIMITS);
    test.member();
    let ask = PartyIntent::one(
        ApplicationScope::Own,
        jig_domain_contract::ops::Op::AccountSignIn { holder: AccountHolder::Own, provider: 3 },
    );
    let request = route(&test.request(10, 7, ask.clone()));
    let outcome = Outcome::AccountSignInStarted {
        source: 8,
        address: skein_lib::bytes::zeroed(skein_lib::length::usize_of(ADDRESS)),
    };
    let rows = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&rows), Reply::Outcome(outcome.clone()));
    assert_eq!(reply(&test.request(10, 7, ask.clone())), Reply::Outcome(outcome.clone()));
    let saved = saved_answer(&rows);
    // Restore the account sign-in answer and its authenticated party into a cold domain.
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    for record in [
        Stored::Person { number: 1, identity: identity(0, 1) },
        Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
        saved,
    ] {
        assert_eq!(test.send(Event::Restore { record }).len(), 0);
    }
    assert!(test.complete());
    assert!(test.d.ready());
    assert_eq!(reply(&test.request(10, 7, ask)), Reply::Outcome(outcome));
}

#[test]
fn original_named_selectors_survive_answer_restore_and_key_conflicts() {
    let mut test = Test::new(LIMITS);
    test.member();
    let mut member = fixtures::member(b"work");
    member.authority.models = Some(Models::Named(1));
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    );
    let names: Box<[Box<[u8]>]> = Box::new([Box::from(b"removed".as_slice())]);
    let reply_to = test.to();
    let routed = test.send(Event::Act {
        act: Box::new({
            let intent = ask.clone();
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in: 10, key: [1; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        models: names.clone(),
    });
    let request = route(&routed);
    let outcome = Outcome::refused(Refusal::Unknown);
    let completed = test.send(Event::Decided { request, outcome: outcome.clone() });
    let record = saved_answer(&completed);
    let mut cold = Test::new(LIMITS);
    cold.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    cold.d.start_restore(cold.env.wall);
    cold.send(Event::Restore { record });
    cold.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    cold.complete();
    cold.signin(1, 10, identity(0, 1));
    let reply_to = cold.to();
    let replay = cold.send(Event::Act {
        act: Box::new({
            let intent = ask.clone();
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in: 10, key: [1; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        models: names,
    });
    assert_eq!(reply(&replay), Reply::Outcome(outcome));
    assert_eq!(replay.len(), 1, "only the old answer, no route or save");
    let reply_to = cold.to();
    let conflict = cold.send(Event::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in: 10, key: [1; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        models: Box::new([Box::from(b"other".as_slice())]),
    });
    assert_eq!(reply(&conflict), Reply::Refused(Refusal::KeyConflict));
}

#[test]
fn original_name_context_checks_count_bytes_order_and_references() {
    let mut member = fixtures::member(b"work");
    member.authority.models = Some(Models::Named(1));
    let ask = PartyIntent::one(
        ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    );
    assert!(valid_model_context(&ask.clone(), &[Box::from([b'x'; 4096].as_slice())]));
    for names in [
        Box::<[Box<[u8]>]>::from([]),
        Box::from([Box::from(b"".as_slice())]),
        Box::from([Box::from([b'x'; 4097].as_slice())]),
        Box::from([Box::from(b"same".as_slice()), Box::from(b"same".as_slice())]),
    ] {
        assert!(!valid_model_context(&ask.clone(), &names));
    }
    let sixty_four: Vec<Box<[u8]>> = (0_u8..64).map(|at| Box::<[u8]>::from([at])).collect();
    assert!(valid_model_names(&sixty_four));
    let mut too_many = sixty_four;
    too_many.push(Box::from([64_u8]));
    assert!(!valid_model_names(&too_many));
}

#[test]
fn a_restored_kept_llm_key_answer_replays_source_zero() {
    let mut test = Test::new(LIMITS);
    test.member();
    let ask = PartyIntent::one(
        ApplicationScope::Own,
        jig_domain_contract::ops::Op::AccountChange {
            holder: AccountHolder::Own,
            change: AccountChange::AddKey { provider: 3, join: None, digest: [7; 32] },
        },
    );
    let request = route(&test.request(10, 7, ask.clone()));
    let outcome = Outcome::AccountKeyKept { source: 0 };
    let rows = test.send(Event::Decided { request, outcome: outcome.clone() });
    assert_eq!(reply(&rows), Reply::Outcome(outcome.clone()));
    let saved = saved_answer(&rows);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    for record in [
        Stored::Person { number: 1, identity: identity(0, 1) },
        Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
        saved,
    ] {
        assert_eq!(test.send(Event::Restore { record }).len(), 0);
    }
    assert!(test.complete());
    assert!(test.d.ready());
    assert_eq!(reply(&test.request(10, 7, ask)), Reply::Outcome(outcome));
}

#[test]
fn a_restored_program_declaration_replays_its_name() {
    let mut test = Test::new(LIMITS);
    test.member();
    let ask = PartyIntent::one(
        ApplicationScope::Own,
        jig_domain_contract::ops::Op::AccountChange {
            holder: AccountHolder::Own,
            change: AccountChange::DeclareProgram { provider: 3, join: None, name: b"personal".as_slice().into() },
        },
    );
    let request = route(&test.request(10, 7, ask.clone()));
    let outcome = Outcome::AccountProgramDeclared { source: 0, name: b"personal".as_slice().into() };
    let rows = test.send(Event::Decided { request, outcome: outcome.clone() });
    let saved = saved_answer(&rows);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    for record in [
        Stored::Person { number: 1, identity: identity(0, 1) },
        Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
        saved,
    ] {
        assert_eq!(test.send(Event::Restore { record }).len(), 0);
    }
    assert!(test.complete());
    assert_eq!(reply(&test.request(10, 7, ask)), Reply::Outcome(outcome));
}
#[test]
fn a_restored_program_sign_out_replays_its_original_host_name() {
    let mut test = Test::new(LIMITS);
    test.member();
    let ask = PartyIntent::one(
        ApplicationScope::Own,
        jig_domain_contract::ops::Op::AccountSignOut { holder: AccountHolder::Own, source: 1 },
    );
    let request = route(&test.request(10, 7, ask.clone()));
    let outcome = Outcome::AccountSignedOut {
        confirmed: false,
        failed_hosts: Box::new([AccountHostFailure {
            name: b"old-worker".as_slice().into(),
            why: AccountHostWhy::Lost,
        }]),
    };
    let rows = test.send(Event::Decided { request, outcome: outcome.clone() });
    let saved = saved_answer(&rows);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    for record in [
        Stored::Person { number: 1, identity: identity(0, 1) },
        Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(LIMITS.sign_in_lifetime.as_nanos()) },
        saved,
    ] {
        assert_eq!(test.send(Event::Restore { record }).len(), 0);
    }
    assert!(test.complete());
    assert_eq!(reply(&test.request(10, 7, ask)), Reply::Outcome(outcome));
}

#[test]
fn services_are_not_persons() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    for (number, provider) in [(1, 0), (2, 2)] {
        test.send(Event::Restore { record: Stored::Person { number, identity: identity(provider, number) } });
    }
    test.complete();
    assert_eq!(test.d.persons(), 1);
}

#[test]
fn restoration_cannot_open_the_one_person_host_exception() {
    let mut domain = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    domain.start_restore(Wall::EPOCH);
    assert_eq!(domain.persons(), u32::MAX);
}

const RENEWING: u64 = 10;
const SIGNER: u64 = 1;
const NEXT_SIGN_IN: u64 = 11;
const FOUR_DAYS: Duration = Duration::from_secs(4 * 86_400); // Three-day lifetime plus one day.
const BIRTH_WALL: Wall = at(30);
const CAP: Wall = at(70); // Between the renewal at 50 s and the uncapped expiry at 90 s.
const RENEW_AT: Time = elapsed(50);
const RENEW_WALL: Wall = at(50);
const RENEWED_UNTIL: Wall = at(140); // 50 s + 90 s.
const RENEWED_DUE: Time = elapsed(140);

const fn at(seconds: u64) -> Wall {
    Wall::from_nanos(Duration::from_secs(seconds).as_nanos())
}

const fn elapsed(seconds: u64) -> Time {
    Time::from_nanos(Duration::from_secs(seconds).as_nanos())
}

fn make_sign_in(test: &mut Test, until: Option<Wall>) -> Vec<Request> {
    test.send(Event::SignedIn {
        reply_to: whose_destination(),
        person: SIGNER,
        sign_in: RENEWING,
        identity: identity(0, SIGNER),
        kind: Kind::Person,
        held: None,
        until,
    })
}

fn renewal_fixture(limits: Limits, wall: Wall, cap: Option<Wall>) -> Test {
    let mut test = Test::new(limits);
    test.env.wall = wall;
    make_sign_in(&mut test, cap);
    let _signed_in = test.d.pop_fact();
    test
}

fn renew(test: &mut Test, sign_in: u64) -> Vec<Request> {
    test.send(Event::Renew { reply_to: whose_destination(), sign_in })
}

fn renewed(expires: Wall) -> [Request; 2] {
    [
        Request::Save { record: Stored::SignIn { number: RENEWING, person: SIGNER, expires } },
        Request::Reply { to: whose_destination(), reply: Reply::Renewed { expires } },
    ]
}

#[test]
fn a_new_sign_in_lasts_the_lifetime_plus_step() {
    const THREE_DAYS: Duration = Duration::from_secs(3 * 86_400);
    for (lifetime, window) in [(LIMITS.sign_in_lifetime, SIGN_IN_WINDOW), (THREE_DAYS, FOUR_DAYS)] {
        let mut test = Test::new(Limits { sign_in_lifetime: lifetime, ..LIMITS });
        test.env.wall = BIRTH_WALL;
        let requests = make_sign_in(&mut test, None);
        let expires = Wall::from_nanos(BIRTH_WALL.as_nanos() + window.as_nanos());
        assert_eq!(reply(&requests), Reply::SignedIn { person: SIGNER, sign_in: RENEWING, expires });
        assert!(
            requests.contains(&Request::Save { record: Stored::SignIn { number: RENEWING, person: SIGNER, expires } })
        );
        let mut out = Queue::uncapped();
        test.env.now = Time::ZERO.saturating_add(lifetime);
        fire(&mut test.d, &test.env, &mut out);
        assert!(out.is_empty(), "the elapsed lifetime alone is not due");
        test.env.now = Time::ZERO.saturating_add(window);
        fire(&mut test.d, &test.env, &mut out);
        assert_signin_erased(&mut out, RENEWING);
    }
}

#[test]
fn renewal_saves_a_fresh_window_even_past_the_cap() {
    for cap in [None, Some(CAP)] {
        let mut test = renewal_fixture(LIMITS, Wall::EPOCH, cap);
        test.env.now = RENEW_AT;
        test.env.wall = RENEW_WALL;
        assert_eq!(renew(&mut test, RENEWING), renewed(RENEWED_UNTIL));
        assert_eq!(test.d.next_wall_expiry(), Some(RENEWED_UNTIL));
        let mut out = Queue::uncapped();
        test.env.now = elapsed(100);
        test.env.wall = at(100);
        fire(&mut test.d, &test.env, &mut out);
        assert!(out.is_empty(), "neither old deadline still ends the sign-in");
        assert_eq!(test.d.person(RENEWING, test.env.now, test.env.wall), Some(SIGNER));
        test.env.now = RENEWED_DUE;
        fire(&mut test.d, &test.env, &mut out);
        assert_signin_erased(&mut out, RENEWING);
    }
}

#[test]
fn renewal_after_backward_wall_correction_keeps_the_later_expiry() {
    let mut test = renewal_fixture(LIMITS, BIRTH_WALL, None);
    test.env.now = RENEW_AT;
    test.env.wall = at(20);
    let kept = at(120); // 30 s at birth + 90 s, later than 20 s + 90 s.
    assert_eq!(renew(&mut test, RENEWING), renewed(kept));
    assert_eq!(test.d.next_wall_expiry(), Some(kept));
    assert_eq!(test.d.next_deadline(), Some(RENEWED_DUE), "90 s from now, not 100 s from the saved wall expiry");
}

#[test]
fn renewal_does_not_write_for_unknown_or_ended_sign_ins() {
    let mut test = renewal_fixture(LIMITS, Wall::EPOCH, None);
    test.send(Event::SignOut { reply_to: whose_destination(), sign_in: RENEWING });
    let _signed_out = test.d.pop_fact();
    for sign_in in [RENEWING, NEXT_SIGN_IN] {
        assert_eq!(renew(&mut test, sign_in), [Request::Reply { to: whose_destination(), reply: Reply::SignedOut }]);
        assert_eq!(test.d.pop_fact(), None);
    }
}

#[test]
fn renewal_ends_a_sign_in_due_by_either_clock() {
    let old_expiry = Wall::from_nanos(SIGN_IN_WINDOW.as_nanos());
    let old_due = Time::ZERO.saturating_add(SIGN_IN_WINDOW);
    for (now, wall) in [(old_due, Wall::EPOCH), (Time::ZERO, old_expiry)] {
        let mut test = renewal_fixture(LIMITS, Wall::EPOCH, None);
        test.env.now = now;
        test.env.wall = wall;
        assert_eq!(
            renew(&mut test, RENEWING),
            [
                Request::Erase { key: Key::SignIn(RENEWING) },
                Request::Reply { to: whose_destination(), reply: Reply::SignedOut },
            ]
        );
        assert_eq!(test.d.pop_fact(), Some(Fact::SignedOut { sign_in: RENEWING }));
        assert_eq!(test.d.next_deadline(), None);
        assert_eq!(test.d.next_wall_expiry(), None);
        assert_eq!(test.d.sign_in_person(RENEWING), None);
    }
}

#[test]
fn renewal_before_restoration_is_not_ready() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    assert_eq!(
        renew(&mut test, RENEWING),
        [Request::Reply { to: whose_destination(), reply: Reply::Again(Again::NotReady) }]
    );
}

#[test]
fn a_renewal_that_overflows_changes_nothing() {
    let last_wall = u64::MAX;
    let birth_wall = Wall::from_nanos(last_wall - SIGN_IN_WINDOW.as_nanos());
    let mut test = renewal_fixture(LIMITS, birth_wall, None);
    test.env.now = RENEW_AT;
    // The lifetime still fits at this wall time, but the additional step doesn't.
    test.env.wall = Wall::from_nanos(birth_wall.as_nanos() + 1);
    assert_eq!(
        renew(&mut test, RENEWING),
        [Request::Reply {
            to: whose_destination(),
            reply: Reply::Refused(Refusal::Limit { which: LimitKind::Arithmetic })
        }]
    );
    assert_eq!(test.d.next_deadline(), Some(Time::ZERO.saturating_add(SIGN_IN_WINDOW)));
    assert_eq!(test.d.next_wall_expiry(), Some(Wall::from_nanos(last_wall)));
    assert_eq!(test.d.person(RENEWING, test.env.now, test.env.wall), Some(SIGNER));
    assert_eq!(test.d.pop_fact(), None);
}

#[test]
fn renewal_at_capacity_moves_the_next_full_answers_expiry() {
    const POOL: u32 = 1; // One sign-in fills it and is also its earliest expiry.
    let mut test = renewal_fixture(Limits { sign_ins: POOL, ..LIMITS }, Wall::EPOCH, None);
    test.env.now = RENEW_AT;
    test.env.wall = RENEW_WALL;
    let renewal = renew(&mut test, RENEWING);
    let full = test.signin(SIGNER, NEXT_SIGN_IN, identity(0, SIGNER));
    assert_eq!(reply(&renewal), Reply::Renewed { expires: RENEWED_UNTIL });
    assert_eq!(reply(&full), Reply::Full { sign_ins: POOL, earliest: RENEWED_UNTIL });
}

#[test]
fn a_capped_sign_in_saves_and_answers_the_cap_and_ends_by_either_clock() {
    for monotonic in [false, true] {
        let mut test = Test::new(Limits { sign_in_lifetime: Duration::from_nanos(500), ..LIMITS });
        test.env.wall = Wall::from_nanos(1000);
        test.env.now = Time::from_nanos(50);
        let cap = Wall::from_nanos(1200);
        let reply_to = test.to();
        let requests = test.send(Event::SignedIn {
            reply_to,
            person: 1,
            sign_in: 10,
            identity: identity(0, 1),
            kind: Kind::Person,
            held: None,
            until: Some(cap),
        });
        assert_eq!(reply(&requests), Reply::SignedIn { person: 1, sign_in: 10, expires: cap });
        assert!(requests.contains(&Request::Save { record: Stored::SignIn { number: 10, person: 1, expires: cap } }));
        assert_eq!(test.d.pop_fact(), Some(Fact::SignedIn { person: 1, sign_in: 10 }));
        assert_eq!(test.d.next_wall_expiry(), Some(cap));
        assert_eq!(test.d.next_deadline(), Some(Time::from_nanos(250)));
        let mut out = Queue::uncapped();
        test.env.now = Time::from_nanos(249);
        fire(&mut test.d, &test.env, &mut out);
        assert!(out.is_empty(), "the sign-in lives until its capped deadline");
        if monotonic {
            test.env.now = Time::from_nanos(250);
            test.env.wall = Wall::EPOCH;
        } else {
            test.env.wall = Wall::from_nanos(1201);
        }
        fire(&mut test.d, &test.env, &mut out);
        assert_signin_erased(&mut out, 10);
        assert!(out.is_empty());
        assert_eq!(test.d.sign_in_person(10), None);
        assert_eq!(test.d.pop_fact(), Some(Fact::SignedOut { sign_in: 10 }));
        assert!(test.d.pop_fact().is_none());
        assert_eq!(test.d.next_deadline(), None);
        assert_eq!(test.d.next_wall_expiry(), None);
    }
}

#[test]
fn a_later_or_absent_cap_keeps_the_lifetime_expiry() {
    for until in [None, Some(Wall::from_nanos(1750)), Some(Wall::from_nanos(1850))] {
        let mut test = Test::new(Limits { sign_in_lifetime: Duration::from_nanos(500), ..LIMITS });
        test.env.wall = Wall::from_nanos(1000);
        let reply_to = test.to();
        let requests = test.send(Event::SignedIn {
            reply_to,
            person: 1,
            sign_in: 10,
            identity: identity(0, 1),
            kind: Kind::Person,
            held: None,
            until,
        });
        let expires = Wall::from_nanos(1750);
        assert_eq!(reply(&requests), Reply::SignedIn { person: 1, sign_in: 10, expires });
        assert!(requests.contains(&Request::Save { record: Stored::SignIn { number: 10, person: 1, expires } }));
        assert_eq!(test.d.next_deadline(), Some(Time::from_nanos(750)));
    }
}

#[test]
fn a_cap_not_after_wall_refuses_before_ending_an_expired_sign_in_for_room() {
    for cap in [999, 1000] {
        let mut test = Test::new(Limits { sign_ins: 1, sign_in_lifetime: Duration::from_nanos(500), ..LIMITS });
        test.signin(1, 10, identity(0, 1));
        while test.d.pop_fact().is_some() {}
        test.env.wall = Wall::from_nanos(1000);
        let token = test.to().into_token();
        let requests = test.send(Event::SignedIn {
            reply_to: ReplyTo::new(token),
            person: 2,
            sign_in: 11,
            identity: identity(0, 2),
            kind: Kind::Person,
            held: None,
            until: Some(Wall::from_nanos(cap)),
        });
        assert_eq!(requests, [Request::Reply { to: ReplyTo::new(token), reply: Reply::Refused(Refusal::Unknown) }]);
        assert_eq!(test.d.persons(), 1, "no person is made or counted");
        assert_eq!(test.d.sign_in_person(10), Some(1), "the expired sign-in is not ended to make room");
        assert_eq!(test.d.sign_in_person(11), None);
        assert!(test.d.pop_fact().is_none());
    }
}

#[test]
fn a_live_held_sign_in_keeps_its_expiry_whatever_the_cap() {
    for cap in [999, 1000, 1200, 1600] {
        let mut test = Test::new(Limits { sign_ins: 1, sign_in_lifetime: Duration::from_nanos(500), ..LIMITS });
        test.env.wall = Wall::from_nanos(1000);
        let original = reply(&test.signin(1, 10, identity(0, 1)));
        while test.d.pop_fact().is_some() {}
        let token = test.to().into_token();
        let requests = test.send(Event::SignedIn {
            reply_to: ReplyTo::new(token),
            person: 2,
            sign_in: 11,
            identity: identity(0, 1),
            kind: Kind::Person,
            held: Some(10),
            until: Some(Wall::from_nanos(cap)),
        });
        assert_eq!(requests, [Request::Reply { to: ReplyTo::new(token), reply: original }]);
        assert_eq!(test.d.next_wall_expiry(), Some(Wall::from_nanos(1750)));
        assert_eq!(test.d.next_deadline(), Some(Time::from_nanos(750)));
        assert_eq!(test.d.sign_in_person(11), None);
        assert!(test.d.pop_fact().is_none());
    }
}

#[test]
fn wall_expiry_and_original_elapsed_expiry_each_end_one_signin_per_fire() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.signin(2, 11, identity(0, 2));
    let expiry = Wall::from_nanos(SIGN_IN_WINDOW.as_nanos());
    assert_eq!(test.d.next_wall_expiry(), Some(expiry));
    assert_eq!(test.d.sign_in_person(10), Some(1));
    let original = test.d.next_deadline().unwrap();
    test.env.now = Time::from_nanos(1);
    test.env.wall = expiry;
    assert_eq!(test.d.person(10, test.env.now, test.env.wall), None);
    assert_eq!(test.d.sign_in_person(10), Some(1), "membership makes no validity claim");
    let mut out = Queue::uncapped();
    fire(&mut test.d, &test.env, &mut out);
    assert_signin_erased(&mut out, 10);
    assert!(out.is_empty());
    assert_eq!(test.d.sign_in_person(10), None);
    assert_eq!(test.d.sign_in_person(11), Some(2));
    assert_eq!(test.d.next_wall_expiry(), Some(expiry), "other due session remains indexed");
    fire(&mut test.d, &test.env, &mut out);
    assert_signin_erased(&mut out, 11);
    assert_eq!(test.d.next_wall_expiry(), None);
    assert_eq!(test.d.next_deadline(), None);
    fire(&mut test.d, &test.env, &mut out);
    assert!(out.is_empty());

    test.env.now = Time::from_nanos(2);
    test.env.wall = Wall::from_nanos(Duration::from_secs(30).as_nanos());
    test.signin(1, 12, identity(0, 1));
    let due = test.d.next_deadline().unwrap();
    assert_eq!(due, original.saturating_add(Duration::from_nanos(2)));
    test.env.now = due;
    test.env.wall = Wall::EPOCH;
    fire(&mut test.d, &test.env, &mut out);
    assert_signin_erased(&mut out, 12);
    assert!(out.is_empty(), "backward wall never extends the original elapsed expiry");
    assert_eq!(test.d.next_wall_expiry(), None);
}

#[test]
fn restored_expiries_and_removing_the_earliest_keep_both_indexes_exact() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    test.send(Event::Restore { record: Stored::Person { number: 1, identity: identity(0, 1) } });
    for (number, expires) in [(11, 90), (10, 60), (12, 120)] {
        test.send(Event::Restore {
            record: Stored::SignIn {
                number,
                person: 1,
                expires: Wall::from_nanos(Duration::from_secs(expires).as_nanos()),
            },
        });
    }
    test.env.now = Time::from_nanos(Duration::from_secs(5).as_nanos());
    test.env.wall = Wall::from_nanos(Duration::from_secs(30).as_nanos());
    test.complete();
    assert_eq!(test.d.next_wall_expiry(), Some(Wall::from_nanos(Duration::from_secs(60).as_nanos())));
    let to = test.to();
    test.send(Event::SignOut { reply_to: to, sign_in: 10 });
    assert_eq!(test.d.next_wall_expiry(), Some(Wall::from_nanos(Duration::from_secs(90).as_nanos())));
    assert_eq!(test.d.next_deadline(), Some(Time::from_nanos(Duration::from_secs(65).as_nanos())));
    test.env.wall = Wall::from_nanos(Duration::from_secs(91).as_nanos());
    let mut out = Queue::uncapped();
    fire(&mut test.d, &test.env, &mut out);
    assert_signin_erased(&mut out, 11);
    assert!(out.is_empty());
    assert_eq!(test.d.next_wall_expiry(), Some(Wall::from_nanos(Duration::from_secs(120).as_nanos())));
    assert_eq!(test.d.sign_in_person(12), Some(1));
}

fn assert_signin_erased(out: &mut Queue<Request>, expected: u64) {
    let Some(Request::Erase { key: Key::SignIn(number) }) = out.pop() else { panic!("one sign-in erased") };
    assert_eq!(number, expected);
}

#[test]
fn a_live_held_sign_in_replies_alone_with_its_saved_expiry_even_at_capacity() {
    let mut test = Test::new(Limits { sign_ins: 1, ..LIMITS });
    let original = reply(&test.signin(1, 10, identity(0, 1)));
    while test.d.pop_fact().is_some() {}
    test.env.now = Time::from_nanos(1);
    test.env.wall = Wall::from_nanos(1);
    for sign_in in 11..20 {
        let reply = test.to().into_token();
        let requests = test.send(Event::SignedIn {
            until: None,
            reply_to: ReplyTo::new(reply),
            person: sign_in,
            sign_in,
            identity: identity(0, 1),
            kind: Kind::Person,
            held: Some(10),
        });
        assert_eq!(requests, [Request::Reply { to: ReplyTo::new(reply), reply: original.clone() }]);
        assert!(test.d.pop_fact().is_none());
        assert_eq!(test.d.sign_in_person(sign_in), None);
    }
    assert_eq!(
        reply(&test.signin(2, 20, identity(0, 2))),
        Reply::Full { sign_ins: 1, earliest: Wall::from_nanos(SIGN_IN_WINDOW.as_nanos()) }
    );
}

#[test]
fn an_absent_ended_or_expired_held_sign_in_signs_in_afresh() {
    for case in ["none", "unknown", "other person", "ended", "wall expiry", "monotonic expiry"] {
        let mut test = Test::new(LIMITS);
        test.signin(1, 10, identity(0, 1));
        let mut held = Some(10);
        let mut user = 1;
        match case {
            "none" => held = None,
            "unknown" => held = Some(99),
            "other person" => user = 2,
            "ended" => {
                let reply_to = test.to();
                test.send(Event::SignOut { reply_to, sign_in: 10 });
            }
            "wall expiry" => test.env.wall = Wall::from_nanos(SIGN_IN_WINDOW.as_nanos()),
            "monotonic expiry" => test.env.now = Time::from_nanos(SIGN_IN_WINDOW.as_nanos()),
            _ => unreachable!(),
        }
        let reply_to = test.to();
        let requests = test.send(Event::SignedIn {
            until: None,
            reply_to,
            person: 2,
            sign_in: 11,
            identity: identity(0, user),
            kind: Kind::Person,
            held,
        });
        let expected_person = if user == 1 { 1 } else { 2 };
        assert_eq!(
            reply(&requests),
            Reply::SignedIn {
                person: expected_person,
                sign_in: 11,
                expires: Wall::from_nanos(test.env.wall.as_nanos() + SIGN_IN_WINDOW.as_nanos()),
            },
            "{case}"
        );
        assert!(
            requests.iter().any(|request| {
                if let Request::Save { record: Stored::SignIn { number: 11, person, .. } } = request {
                    *person == expected_person
                } else {
                    false
                }
            }),
            "{case}"
        );
    }
}

#[test]
fn validity_refuses_zero_sign_ins() {
    assert!(!valid(&Limits { sign_ins: 0, ..LIMITS }));
}

#[test]
fn a_full_pool_answers_only_its_limit_and_first_saved_expiry_without_writes() {
    let mut test = Test::new(Limits { sign_ins: 2, ..LIMITS });
    test.signin(1, 10, identity(0, 1));
    test.env.now = Time::from_nanos(1);
    test.env.wall = Wall::from_nanos(1);
    test.signin(1, 11, identity(0, 1));
    while test.d.pop_fact().is_some() {}
    let token = test.to().into_token();
    let requests = test.send(Event::SignedIn {
        until: None,
        reply_to: ReplyTo::new(token),
        person: 2,
        sign_in: 12,
        identity: identity(0, 1),
        kind: Kind::Person,
        held: None,
    });
    assert_eq!(
        requests,
        [Request::Reply {
            to: ReplyTo::new(token),
            reply: Reply::Full { sign_ins: 2, earliest: Wall::from_nanos(SIGN_IN_WINDOW.as_nanos()) }
        }]
    );
    assert!(test.d.pop_fact().is_none());
}

#[test]
fn a_new_identity_with_a_full_people_table_is_busy() {
    let mut test = Test::new(Limits { people: 1, sign_ins: 2, ..LIMITS });
    test.signin(1, 10, identity(0, 1));
    let requests = test.signin(2, 11, identity(0, 2));
    assert_eq!(requests.len(), 1);
    assert_eq!(reply(&requests), Reply::Again(Again::Busy));
}

#[test]
fn a_full_pool_ends_only_the_next_expired_sign_in_by_either_clock() {
    for monotonic in [false, true] {
        let mut test = Test::new(Limits { sign_ins: 2, ..LIMITS });
        test.signin(1, 10, identity(0, 1));
        test.signin(1, 11, identity(0, 1));
        while test.d.pop_fact().is_some() {}
        if monotonic {
            test.env.now = Time::from_nanos(SIGN_IN_WINDOW.as_nanos());
        } else {
            test.env.wall = Wall::from_nanos(SIGN_IN_WINDOW.as_nanos());
        }
        let requests = test.signin(1, 12, identity(0, 1));
        assert_eq!(requests.len(), 3, "erase, save, reply");
        assert_eq!(requests[0], Request::Erase { key: Key::SignIn(10) });
        assert_eq!(
            reply(&requests),
            Reply::SignedIn {
                person: 1,
                sign_in: 12,
                expires: Wall::from_nanos(
                    test.env.wall.as_nanos().checked_add(SIGN_IN_WINDOW.as_nanos()).expect("test expiry fits")
                ),
            }
        );
        assert_eq!(test.d.sign_in_person(10), None);
        assert_eq!(test.d.sign_in_person(11), Some(1), "only one expiration");
        assert_eq!(test.d.sign_in_person(12), Some(1));
        assert_eq!(test.d.pop_fact(), Some(Fact::SignedOut { sign_in: 10 }));
        assert_eq!(test.d.pop_fact(), Some(Fact::SignedIn { person: 1, sign_in: 12 }));
        assert!(test.d.pop_fact().is_none());
    }
}

#[test]
fn whose_reads_the_live_signers_identity_and_kind_without_writes() {
    let mut test = Test::new(LIMITS);
    let person_identity = identity(0, 1);
    test.signin(1, 10, person_identity.clone());
    let out = test.send(Event::Whose { reply_to: whose_destination(), sign_in: 10 });
    assert_eq!(
        out,
        [Request::Reply {
            to: whose_destination(),
            reply: Reply::Signer(Some(Signer { identity: person_identity, kind: Kind::Person }))
        }]
    );
    assert_eq!(
        test.send(Event::Whose { reply_to: whose_destination(), sign_in: 999 }),
        [Request::Reply { to: whose_destination(), reply: Reply::Signer(None) }]
    );
    test.send(Event::SignOut { reply_to: whose_destination(), sign_in: 10 });
    assert_eq!(
        test.send(Event::Whose { reply_to: whose_destination(), sign_in: 10 }),
        [Request::Reply { to: whose_destination(), reply: Reply::Signer(None) }]
    );
    for wall in [false, true] {
        let mut test = Test::new(LIMITS);
        test.signin(1, 10, identity(0, 1));
        if wall {
            test.env.wall = Wall::from_nanos(SIGN_IN_WINDOW.as_nanos());
        } else {
            test.env.now = Time::ZERO.saturating_add(SIGN_IN_WINDOW);
        }
        assert_eq!(
            test.send(Event::Whose { reply_to: whose_destination(), sign_in: 10 }),
            [Request::Reply { to: whose_destination(), reply: Reply::Signer(None) }]
        );
    }
}

#[test]
fn whose_reads_a_service_and_answers_not_ready_before_restoration() {
    let mut test = Test::new(LIMITS);
    test.d = Domain::new(&LIMITS, Box::new([]), 2, Box::new([]));
    test.d.start_restore(test.env.wall);
    assert_eq!(
        test.send(Event::Whose { reply_to: whose_destination(), sign_in: 21 }),
        [Request::Reply { to: whose_destination(), reply: Reply::Again(Again::NotReady) }]
    );
    let service = identity(2, 2);
    test.send(Event::Restore { record: Stored::Person { number: 2, identity: service.clone() } });
    test.complete();
    test.send(Event::SignedIn {
        until: None,
        held: None,
        reply_to: whose_destination(),
        person: 2,
        sign_in: 21,
        identity: service.clone(),
        kind: Kind::Service,
    });
    assert_eq!(
        test.send(Event::Whose { reply_to: whose_destination(), sign_in: 21 }),
        [Request::Reply {
            to: whose_destination(),
            reply: Reply::Signer(Some(Signer { identity: service, kind: Kind::Service }))
        }]
    );
}

fn whose_destination() -> ReplyTo {
    ReplyTo::new(Token::new(777))
}

mod settings_proposals;

// Admission counts two retained answers and one pending reservation here.
const FULL_PLACES: u32 = 3;
const RESERVED_PLACES: u32 = 2; // LIMITS.pending: both places can still be reservations
fn full_answers() -> Test {
    let mut test = Test::new(Limits { requests: FULL_PLACES, ..LIMITS });
    test.member();
    for (key, at) in [(1, 11), (2, 17)] {
        test.env.wall = Wall::from_nanos(at);
        let request = route(&test.request(10, key, ask(1)));
        test.send(Event::Decided { request, outcome: Outcome::refused(Refusal::Unknown) });
    }
    test
}
#[test]
fn full_answers_name_the_count_and_oldest_expiry() {
    let mut test = full_answers();
    let _pending = route(&test.request(10, 3, ask(1)));
    assert_eq!(
        reply(&test.request(10, 4, ask(1))),
        Reply::Again(Again::Full { held: FULL_PLACES, room_at: Wall::from_nanos(120_000_000_011) })
    );
}
#[test]
fn one_place_short_of_full_admits_the_request() {
    let mut test = full_answers();
    let rows = test.request(10, 3, ask(1));
    let _request = route(&rows);
}
#[test]
fn reservations_alone_report_now_and_the_exact_count() {
    let mut test = Test::new(Limits { requests: RESERVED_PLACES, ..LIMITS });
    test.member();
    let _first = route(&test.request(10, 1, ask(1)));
    let _second = route(&test.request(10, 2, ask(1)));
    assert_eq!(
        reply(&test.request(10, 3, ask(1))),
        Reply::Again(Again::Full { held: RESERVED_PLACES, room_at: Wall::EPOCH })
    );
}

#[test]
fn valid_refuses_each_unrepresentable_limit() {
    for (name, limits, accepted) in [
        ("fixture", LIMITS, true),
        ("act grants", Limits { act_grants: 65_537, ..LIMITS }, false),
        ("hosts zero", Limits { program_hosts: 0, ..LIMITS }, false),
        ("hosts range", Limits { program_hosts: 129, ..LIMITS }, false),
        ("host name zero", Limits { program_host_name_bytes: 0, ..LIMITS }, false),
        ("host name range", Limits { program_host_name_bytes: 4097, ..LIMITS }, false),
        ("waiters zero", Limits { waiters: 0, ..LIMITS }, false),
        ("sign ins zero", Limits { sign_ins: 0, ..LIMITS }, false),
        ("sign in lifetime", Limits { sign_in_lifetime: Duration::ZERO, ..LIMITS }, false),
        ("request retention", Limits { request_retention: Duration::ZERO, ..LIMITS }, false),
        ("entries witness", Limits { inbox_entries: u32::MAX, ..LIMITS }, false),
        ("people without derived tables", Limits { people: u32::MAX, inbox_tasks: 0, projects: 0, ..LIMITS }, true),
        ("conversation positions", Limits { people: 65_536, inbox_tasks: 65_536, projects: 0, ..LIMITS }, false),
        ("inbox product", Limits { inbox_tasks: u32::MAX, inbox_recipients: 2, ..LIMITS }, false),
        (
            "inbox addition",
            Limits { inbox_tasks: u32::MAX - 1, inbox_recipients: 1, inbox_entries: 1, people: 0, ..LIMITS },
            false,
        ),
        ("refusal views", Limits { requests: u32::MAX, room_refusals: 1, ..LIMITS }, false),
        ("initial owners", Limits { initial_owners: u32::MAX, ..LIMITS }, true),
        ("waiters", Limits { waiters: u32::MAX, ..LIMITS }, true),
        ("sign ins", Limits { sign_ins: u32::MAX, ..LIMITS }, true),
        ("holdings without projects", Limits { holdings: u32::MAX, projects: 0, ..LIMITS }, true),
        ("project census", Limits { people: 65_536, projects: 65_536, inbox_tasks: 0, holdings: 0, ..LIMITS }, false),
        ("waiting product", Limits { people: 0, projects: 65_536, holdings: 65_536, ..LIMITS }, false),
        ("waiting addition", Limits { people: 1, projects: u32::MAX, holdings: 1, inbox_tasks: 0, ..LIMITS }, false),
    ] {
        assert_eq!(valid(&limits), accepted, "{name}");
    }
}

#[path = "tests/start.rs"]
mod start;

#[test]
fn a_deleting_projects_seen_chat_can_end_before_it_is_forgotten() {
    let mut test = Test::new(LIMITS);
    test.member();
    test.send(Event::ChatState {
        party: 1,
        project: 1,
        task: 9,
        last_reply: 2,
        live: true,
        seen: None,
        replies: Box::new([]),
    });
    let request = route(&test.request(
        10,
        1,
        PartyIntent::one(
            ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: Seen::Conversation { task: 9, through: 1 } },
        ),
    ));
    test.send(Event::ConversationSeen { request, project: 1, last_reply: 2 });
    test.send(Event::Deleting { project: 1, step: Some(DeletionStep::Tasks), grace: None });
    test.send(Event::CloseProject { project: 1 });
    test.send(Event::ChatState {
        party: 1,
        project: 1,
        task: 9,
        last_reply: 2,
        live: false,
        seen: None,
        replies: Box::new([]),
    });
    test.send(Event::Forget { task: 9, project: 1, party: Some(1), last_reply: 2 });
    assert_eq!(test.d.chat_owner(9), None);
}

#[test]
fn deleting_projects_frees_their_bounded_inbox_census_places() {
    let limits = Limits { people: 1, projects: 1, ..LIMITS };
    let mut test = Test::new(limits);
    test.member();
    for project in [1, 2] {
        test.send(Event::Roles { project, holdings: Box::new([Holding { person: 1, role: Role::Member }]) });
        test.send(Event::ChatState {
            party: 1,
            project,
            task: u64::from(project),
            last_reply: 1,
            live: false,
            seen: None,
            replies: Box::new([]),
        });
        test.d.remember_result(
            &limits,
            1,
            ResultRef {
                task: u64::from(project),
                project,
                at: Wall::EPOCH,
                position: u64::from(project),
                forgettable: None,
            },
        );
        assert_eq!(test.d.counts(&limits, 1), Some(Counts { needs: 0, unread: 2, more_unread: false }));
        test.send(Event::CloseProject { project });
        test.send(Event::ForgetProject { project });
        assert_eq!(test.d.counts(&limits, 1), Some(Counts { needs: 0, unread: 0, more_unread: false }));
    }
}

#[test]
fn an_owners_remove_project_ask_routes_before_the_deletion_is_kept() {
    let mut test = Test::new(LIMITS);
    test.signin(1, 10, identity(0, 1));
    test.send(Event::Roles { project: 1, holdings: Box::new([Holding { person: 1, role: Role::Owner }]) });
    let outputs = test.request(
        10,
        1,
        PartyIntent::one(ApplicationScope::Project(1), jig_domain_contract::ops::Op::RemoveProject { grace: None }),
    );
    let [Request::Route { person: 1, project: 1, role: Some(Role::Owner), intent, .. }] = outputs.as_slice() else {
        unreachable!("the owner routes one project deletion to its parent");
    };
    assert_eq!(intent.scope, ApplicationScope::Project(1));
    assert_eq!(intent.single(), Some(&jig_domain_contract::ops::Op::RemoveProject { grace: None }));
    assert!(test.d.deletions().is_empty());
}

#[test]
fn deployment_act_status_preserves_retry_and_actionable_refusals() {
    for (outcome, status) in [
        (Outcome::Compound { project: 1, operations: 1, first_message: 0 }, ActStatus::Closed),
        (Outcome::Again(Again::Busy), ActStatus::Again),
        (Outcome::refused(Refusal::NotOffered), ActStatus::NotOffered),
        (Outcome::refused(Refusal::Role { held: None }), ActStatus::NoOwner),
        (Outcome::refused(Refusal::Ended { how: Ending::Done }), ActStatus::Ended),
        (Outcome::SignedOut, ActStatus::Refused),
        (Outcome::refused(Refusal::NameTaken), ActStatus::Refused),
    ] {
        assert_eq!(outcome.act_status(), status);
    }
}

pub(crate) fn outcome_classes() -> Vec<(Outcome, OutcomeFamily, ActStatus, Option<Refusal>)> {
    use ActStatus::{Again as Retry, Closed, Ended, NoOwner, NotOffered, Refused};
    use OutcomeFamily as F;
    let limit = Refusal::Limit { which: LimitKind::Projects };
    Vec::from([
        (Outcome::Restored { proposal: 9, to: 4, left_out: Box::new([]) }, F::Settled, Refused, None),
        (Outcome::Compound { project: 7, operations: 2, first_message: 9 }, F::Compound, Closed, None),
        (Outcome::refused_at(Some(2), limit.clone()), F::Refused, Refused, Some(limit.clone())),
        (Outcome::refused_at(Some(2), Refusal::NotOffered), F::Refused, Refused, Some(Refusal::NotOffered)),
        (Outcome::Applied { connector: 2, token: Token::new(9) }, F::Settled, Refused, None),
        (Outcome::Again(Again::Busy), F::Again(Again::Busy), Retry, None),
        (Outcome::Again(Again::NotReady), F::Again(Again::NotReady), Retry, None),
        (
            Outcome::Again(Again::Full { held: 3, room_at: Wall::from_nanos(9) }),
            F::Again(Again::Full { held: 3, room_at: Wall::from_nanos(9) }),
            Retry,
            None,
        ),
        (Outcome::SignedOut, F::SignedOut, Refused, None),
        (Outcome::ServiceMade { person: 9 }, F::ServiceMade(9), Refused, None),
        (Outcome::ServiceReissued { party: 9 }, F::ServiceReissued, Refused, None),
        (Outcome::RolesSet { project: 7 }, F::RolesSet(7), Refused, None),
        (Outcome::ProjectMade { project: 7 }, F::ProjectMade(7), Refused, None),
        (Outcome::refused(limit.clone()), F::Refused, Refused, Some(limit)),
        (Outcome::refused(Refusal::NotOffered), F::Refused, NotOffered, Some(Refusal::NotOffered)),
        (Outcome::refused(Refusal::Role { held: None }), F::Refused, NoOwner, Some(Refusal::Role { held: None })),
        (
            Outcome::refused(Refusal::Role { held: Some(Role::Owner) }),
            F::Refused,
            Refused,
            Some(Refusal::Role { held: Some(Role::Owner) }),
        ),
        (
            Outcome::refused(Refusal::Ended { how: Ending::Done }),
            F::Refused,
            Ended,
            Some(Refusal::Ended { how: Ending::Done }),
        ),
    ])
}

pub(crate) fn ask_classes() -> Vec<(PartyIntent, ApplicationScope, bool)> {
    use ApplicationScope::{Deployment, Own, Project};
    Vec::from([
        (
            PartyIntent::one(Deployment, jig_domain_contract::ops::Op::Restore { revision: 9, reason: Box::new([]) }),
            Deployment,
            true,
        ),
        (PartyIntent::one(Project(7), jig_domain_contract::ops::Op::RemoveProject { grace: None }), Project(7), true),
        (
            PartyIntent::one(
                Deployment,
                jig_domain_contract::ops::Op::ChangeSettings { against: 9, digest: [8; 32], projects: Box::new([]) },
            ),
            Deployment,
            true,
        ),
        (
            PartyIntent::one(
                Deployment,
                jig_domain_contract::ops::Op::SetBudgets { budgets: jig_domain_contract::settings::Budgets::Off },
            ),
            Deployment,
            true,
        ),
        (PartyIntent::one(Deployment, jig_domain_contract::ops::Op::MoveToNewest { revision: 9 }), Deployment, true),
        (PartyIntent::one(Own, jig_domain_contract::ops::Op::Seen { seen: Seen::Results { through: 9 } }), Own, false),
        (
            PartyIntent::one(
                Own,
                jig_domain_contract::ops::Op::Seen { seen: Seen::Conversation { task: 8, through: 9 } },
            ),
            Own,
            false,
        ),
        (PartyIntent::one(Own, jig_domain_contract::ops::Op::Application { connector: 2, digest: [8; 32] }), Own, true),
        (
            PartyIntent::one(Project(7), jig_domain_contract::ops::Op::Application { connector: 2, digest: [8; 32] }),
            Project(7),
            true,
        ),
        (
            PartyIntent::one(Deployment, jig_domain_contract::ops::Op::Application { connector: 2, digest: [8; 32] }),
            Deployment,
            true,
        ),
        (
            PartyIntent::one(Own, jig_domain_contract::ops::Op::Lift { hold: 9, revision: 8, with_tasks: true }),
            Own,
            true,
        ),
        (
            PartyIntent::one(
                Project(7),
                jig_domain_contract::ops::Op::SetRoles {
                    holdings: Box::new([
                        Holding { person: 9, role: Role::Owner },
                        Holding { person: 8, role: Role::Member },
                    ]),
                },
            ),
            Project(7),
            true,
        ),
        (
            PartyIntent::one(
                Deployment,
                jig_domain_contract::ops::Op::MakeProject { name: "project".into(), policy: 9, maker: None },
            ),
            Deployment,
            true,
        ),
        (PartyIntent::one(Deployment, jig_domain_contract::ops::Op::ReissueService { party: 9 }), Deployment, false),
        (
            PartyIntent::one(
                Own,
                jig_domain_contract::ops::Op::AccountSignIn { holder: AccountHolder::Own, provider: 9 },
            ),
            Own,
            true,
        ),
        (
            PartyIntent::one(
                Own,
                jig_domain_contract::ops::Op::AccountSignOut { holder: AccountHolder::Deployment, source: 9 },
            ),
            Own,
            true,
        ),
        (
            PartyIntent::one(
                Own,
                jig_domain_contract::ops::Op::AccountChange {
                    holder: AccountHolder::Own,
                    change: AccountChange::MoveOut { account: 9 },
                },
            ),
            Own,
            true,
        ),
    ])
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks each operation scope and answer reservation")]
fn model_selectors_fold_all_carriers_and_distinguish_omitted_all_and_empty() {
    for selector in [
        None,
        Some(Models::ALL),
        Some(Models::NONE),
        Some(Models::Named(1)),
        Some(Models::Named(3)),
        Some(Models::Named(u64::MAX)),
    ] {
        let mut member = fixtures::member(b"work");
        member.authority.models = selector;
        let mut amendment = fixtures::unchanged(b"work");
        amendment.authority = Some(member.authority.clone());
        let mut operations = List::with_capacity(7);
        for operation in [
            jig_domain_contract::ops::Op::Cancel { task: 9, reason: Box::new([]), grace: None },
            jig_domain_contract::ops::Op::Move { task: 9, reason: Box::new([]) },
            jig_domain_contract::ops::Op::Release { task: 9, revision: 8, again: None },
            jig_domain_contract::ops::Op::Message {
                task: 9,
                words: Box::new([]),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
            jig_domain_contract::ops::Op::Stop { task: 9, reason: Box::from(b"Paused".as_slice()) },
            jig_domain_contract::ops::Op::Amend {
                task: 9,
                revision: 8,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(amendment.clone()),
                    release: None,
                },
            },
            jig_domain_contract::ops::Op::Amend {
                task: 8,
                revision: 7,
                change: jig_domain_contract::ops::Amending::People {
                    amendment: Box::new(fixtures::unchanged(b"work")),
                    release: None,
                },
            },
        ] {
            operations.push(operation).unwrap();
        }
        for ask in [
            PartyIntent::one(
                ApplicationScope::Project(7),
                jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(Box::new([
                        fixtures::member(b"none"),
                        member.clone(),
                    ])),
                },
            ),
            PartyIntent::one(
                ApplicationScope::Project(7),
                jig_domain_contract::ops::Op::Amend {
                    task: 9,
                    revision: 8,
                    change: jig_domain_contract::ops::Amending::People {
                        amendment: Box::new(amendment.clone()),
                        release: None,
                    },
                },
            ),
            PartyIntent::one(
                ApplicationScope::Project(7),
                jig_domain_contract::ops::Op::Propose {
                    reason: Box::new([]),
                    as_holder: false,
                    proposed: jig_domain_contract::ops::Proposed::Batch(jig_domain_contract::ops::Batch::People(
                        Box::new([member.clone()]),
                    )),
                },
            ),
            PartyIntent::one(
                ApplicationScope::Project(7),
                jig_domain_contract::ops::Op::Propose {
                    reason: Box::new([]),
                    as_holder: false,
                    proposed: jig_domain_contract::ops::Proposed::Amend {
                        task: 9,
                        revision: 8,
                        amendment: Box::new(amendment),
                    },
                },
            ),
            PartyIntent { scope: ApplicationScope::Project(7), ops: operations, compound: true },
            PartyIntent::one(
                ApplicationScope::Project(7),
                jig_domain_contract::ops::Op::ChangePolicy {
                    change: PolicyChange::Role(PolicyRole {
                        number: 4,
                        authority: member.authority,
                        period_spend: 9,
                        requests: 0,
                        decides: 0,
                    }),
                },
            ),
        ] {
            assert_eq!(models::has_model_selector(&ask.clone()), selector.is_some(), "{ask:?}");
            for count in [0, 1, 2, 64] {
                let names: Vec<Box<[u8]>> = (0..count).map(|at| Box::from([at])).collect();
                let expected = match selector {
                    Some(Models::Named(1)) => count == 1,
                    Some(Models::Named(3)) => count == 2,
                    Some(Models::Named(u64::MAX)) => count == 64,
                    None | Some(Models::All | Models::Named(_)) => count == 0,
                };
                assert_eq!(valid_model_context(&ask.clone(), &names), expected, "{ask:?} {count}");
            }
        }
    }
    let mut operations = List::with_capacity(2);
    for bit in [1, 2] {
        let mut amendment = fixtures::unchanged(b"work");
        let mut authority = fixtures::member(b"work").authority;
        authority.models = Some(Models::Named(bit));
        amendment.authority = Some(authority);
        operations
            .push(jig_domain_contract::ops::Op::Amend {
                task: 9,
                revision: 8,
                change: jig_domain_contract::ops::Amending::People { amendment: Box::new(amendment), release: None },
            })
            .unwrap();
    }
    assert!(valid_model_context(
        &PartyIntent { scope: ApplicationScope::Project(7), ops: operations, compound: true },
        &[Box::from(*b"a"), Box::from(*b"b")]
    ));
    for (ask, _, _) in ask_classes() {
        assert!(!models::has_model_selector(&ask.clone()), "{ask:?}");
        assert!(valid_model_context(&ask.clone(), &[]), "{ask:?}");
    }
    for change in [
        PolicyChange::RoleSpend { role: 4, period_spend: 9 },
        PolicyChange::ProjectSpend { period_spend: 9 },
        PolicyChange::Requirements { requirements: Box::new([]) },
        PolicyChange::Projections { grants: Box::new([]) },
        PolicyChange::Permissions { mappings: Box::new([]) },
        PolicyChange::Templates { overrides: Box::new([]) },
    ] {
        let ask = PartyIntent::one(ApplicationScope::Project(7), jig_domain_contract::ops::Op::ChangePolicy { change });
        assert!(!models::has_model_selector(&ask.clone()));
        assert!(valid_model_context(&ask.clone(), &[]));
    }
    let ask = PartyIntent::one(
        ApplicationScope::Deployment,
        jig_domain_contract::ops::Op::Propose {
            reason: Box::new([]),
            as_holder: false,
            proposed: jig_domain_contract::ops::Proposed::Settings { against: 9, digest: [8; 32] },
        },
    );
    assert!(!models::has_model_selector(&ask.clone()));
    assert!(valid_model_context(&ask.clone(), &[]));
}
