//! The start's fixed-time and phase controls (domain/engine/restart.md).
use super::{LIMITS, fixtures};
use crate::*;
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};

fn env() -> Env<Limits> {
    Env { limits: LIMITS, now: Time::ZERO, wall: Wall::EPOCH }
}
fn load(domain: &mut Domain, env: &Env<Limits>, row: Stored, out: &mut Queue<Request>) {
    step(domain, env, Event::Restore { record: row }, out);
}

fn fresh() -> (Domain, Queue<Request>) {
    (Domain::new(&LIMITS, Box::new([]), 1, Box::new([])), Queue::uncapped())
}

#[test]
fn a_fresh_timer_emits_nothing() {
    let (mut domain, mut out) = fresh();
    fire(&mut domain, &env(), &mut out);
    assert!(out.is_empty());
}

#[test]
fn an_absent_application_part_is_unknown() {
    let (mut domain, _) = fresh();
    assert_eq!(
        application_part(
            &mut domain,
            &env(),
            Token::new(1),
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                Op::Stop { task: 1, reason: Box::from(b"Paused".as_slice()) }
            )
        ),
        Err(Outcome::refused(Refusal::Unknown))
    );
}

#[test]
fn an_absent_ended_conversation_keeps_no_read_position() {
    let (mut domain, _) = fresh();
    domain.restore_ended_conversation(1);
    assert!(domain.read_conversations().is_empty());
}

fn result_entry() -> ResultRef {
    ResultRef { task: 1, project: 1, at: Wall::EPOCH, position: 1, forgettable: None }
}

#[test]
fn an_absent_partys_result_is_not_cached() {
    let (mut domain, _) = fresh();
    domain.remember_result(&LIMITS, 1, result_entry());
    assert_eq!(domain.cached_results(1), None);
}

fn ended_mark() -> EndedMark {
    EndedMark { request: Token::new(1), project: 1, last_reply: 0, seen: 0 }
}

#[test]
fn an_absent_ended_mark_context_emits_nothing() {
    let (mut domain, mut out) = fresh();
    domain.mark_ended(&env(), ended_mark(), &mut out);
    assert!(out.is_empty());
}

#[test]
fn observations_and_maintenance_allow_selection() {
    let (mut domain, mut out) = fresh();
    assert!(domain.ready());
    assert_eq!(domain.identity(1), None);
    assert_eq!(domain.person(1, Time::ZERO, Wall::EPOCH), None);
    assert!(!domain.has_project(1));
    assert_eq!(domain.pending_intent(Token::new(1)), None);
    assert_eq!(domain.seen_context(Token::new(1)), None);
    assert!(!domain.conversation_mark_loading(1, Token::new(1)));
    assert_eq!(domain.next_deadline(), None);
    assert_eq!(domain.next_wall_expiry(), None);
    assert!(domain.capacity_refusals().is_empty());
    domain.reclaim();
    assert_eq!(domain.pop_fact(), None);
    assert_eq!(out.pop(), None);
    domain.start_restore(Wall::EPOCH);
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env()));
}

#[test]
fn the_start_preserves_direct_noop_and_refusal_behavior() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    fire(&mut domain, &env, &mut out);
    domain.end_seeding();
    domain.cancel_moves(None);
    assert_eq!(
        application_part(
            &mut domain,
            &env,
            Token::new(1),
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                Op::Stop { task: 1, reason: Box::from(b"Paused".as_slice()) }
            )
        ),
        Err(Outcome::refused(Refusal::Unknown))
    );
    application_part_done(&mut domain, Token::new(1));
    domain.remember_result(&LIMITS, 1, result_entry());
    domain.mark_ended(&env, ended_mark(), &mut out);
    assert!(out.is_empty());
    assert_eq!(domain.restore_failure(), None);
    assert!(!domain.ready());
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env));
    domain.restore_ended_conversation(1);
    assert!(domain.read_conversations().is_empty());
    assert!(out.is_empty());
}

#[test]
fn restart_projects_the_saved_expiry_after_renewal() {
    use super::{RENEW_AT, RENEW_WALL, RENEWED_UNTIL, RENEWING, SIGNER, at, elapsed, renew, renewal_fixture};

    let mut test = renewal_fixture(LIMITS, Wall::EPOCH, None);
    test.env.now = RENEW_AT;
    test.env.wall = RENEW_WALL;
    let records = renew(&mut test, RENEWING);
    let record = records
        .into_iter()
        .find_map(|request| if let Request::Save { record } = request { Some(record) } else { None })
        .expect("the committed renewal replaced the sign-in record");
    let (mut domain, mut out) = fresh();
    // Restart at 100 s wall (past the original 90 s expiry), with a new monotonic origin.
    let mut env = env();
    env.wall = at(100);
    domain.start_restore(env.wall);
    load(&mut domain, &env, Stored::Person { number: SIGNER, identity: super::identity(0, SIGNER) }, &mut out);
    load(&mut domain, &env, record, &mut out);
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env));
    assert_eq!(domain.next_wall_expiry(), Some(RENEWED_UNTIL));
    assert_eq!(domain.next_deadline(), Some(elapsed(40))); // 140 s - 100 s remaining.
    assert_eq!(domain.person(RENEWING, env.now, env.wall), Some(SIGNER));
}

#[test]
fn explicit_start_keeps_fixed_expiry_through_forward_and_backward_clock_changes() {
    for later in [0, 500] {
        let mut env = env();
        let start = Wall::from_nanos(Duration::from_secs(120).as_nanos());
        let mut domain = Domain::new(&LIMITS, Box::new([]), 1, Box::new([]));
        domain.start_restore(start);
        let mut out = Queue::uncapped();
        let rows = [
            Stored::Person {
                number: 1,
                identity: Identity {
                    key: IdentityKey { provider: 0, subject: Box::new([]) },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            Stored::SignIn { number: 1, person: 1, expires: Wall::from_nanos(Duration::from_secs(121).as_nanos()) },
            Stored::Answer {
                key: RequestKey { person: 1, key: [1; 16] },
                intent: Box::new(PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(0),
                    Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                )),
                models: Box::new([]),
                outcome: Outcome::Stopped { task: 0 },
                at: Wall::from_nanos(Duration::from_secs(1).as_nanos()),
            },
        ];
        env.wall = Wall::from_nanos(Duration::from_secs(later).as_nanos());
        for row in &rows {
            load(&mut domain, &env, row.clone(), &mut out);
        }
        assert!(out.is_empty());
        assert!(domain.identity(1).is_some());
        assert!(!domain.ready());
        env.wall = Wall::from_nanos(Duration::from_secs(if later == 0 { 500 } else { 0 }).as_nanos());
        assert!(domain.start_link());
        domain.start_sweep();
        env.wall = Wall::from_nanos(Duration::from_secs(later).as_nanos());
        for row in &rows {
            domain.start_sweep_row(&env, row, &mut out);
        }
        assert!(out.is_empty());
        fire(&mut domain, &env, &mut out);
        assert!(out.is_empty());
        assert!(domain.start_complete(&env));
        assert!(domain.ready());
        assert!(out.is_empty(), "completion never erases");
        if later == 500 {
            fire(&mut domain, &env, &mut out);
            assert_eq!(out.pop(), Some(Request::Erase { key: Key::Answer(RequestKey { person: 1, key: [1; 16] }) }));
        }
    }
}

#[test]
fn explicit_start_skips_all_expired_families_before_live_fit() {
    let mut env = env();
    env.limits.sign_ins = 1;
    env.limits.requests = 1;
    let start = Wall::from_nanos(LIMITS.request_retention.as_nanos());
    let mut domain = Domain::new(&env.limits, Box::new([]), 1, Box::new([]));
    domain.start_restore(start);
    let mut out = Queue::uncapped();
    for number in 1..=10 {
        let rows = [
            Stored::SignIn { number, person: 999, expires: start },
            Stored::Answer {
                key: RequestKey { person: 999, key: [u8::try_from(number).unwrap(); 16] },
                intent: Box::new(PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(0),
                    Op::Message {
                        task: 0,
                        words: Box::new([0; 100]),
                        kind: jig_domain_contract::ops::MessageKind::Words,
                    },
                )),
                models: Box::new([]),
                outcome: Outcome::SignedOut,
                at: Wall::EPOCH,
            },
            Stored::Acted {
                key: ActKey { connector: 0, key: [u8::try_from(number).unwrap(); 16] },
                act: Box::new(DeploymentIntent {
                    scope: ApplicationScope::Project(0),
                    op: Op::Close { task: 0, reason: Box::new([0; 100]), grace: None },
                }),
                outcome: Outcome::SignedOut,
                at: Wall::EPOCH,
            },
        ];
        for row in &rows {
            load(&mut domain, &env, row.clone(), &mut out);
        }
        assert!(out.is_empty());
    }
    assert!(domain.start_link());
    domain.start_sweep();
    let row = Stored::SignIn { number: 1, person: 999, expires: start };
    env.wall = Wall::EPOCH;
    domain.start_sweep_row(&env, &row, &mut out);
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::SignIn(1) }));
    assert!(domain.start_complete(&env));
    assert_eq!(domain.sign_in_person(1), None);
}

#[test]
fn explicit_start_refuses_required_links_with_keys() {
    let env = env();
    let mut domain = Domain::new(&LIMITS, Box::new([]), 1, Box::new([]));
    domain.start_restore(Wall::EPOCH);
    load(
        &mut domain,
        &env,
        Stored::SignIn { number: 7, person: 99, expires: Wall::from_nanos(1) },
        &mut Queue::uncapped(),
    );
    assert!(!domain.start_link());
    assert_eq!(
        domain.restore_failure(),
        Some(RestoreFailure { key: Key::SignIn(7), cause: RestoreCause::Link { target: Key::Person(99) } })
    );
    assert!(!domain.ready());
}

fn person(number: u64) -> Stored {
    Stored::Person {
        number,
        identity: Identity {
            key: IdentityKey { provider: 0, subject: number.to_be_bytes().into() },
            login: Box::new([]),
            name: Box::new([]),
        },
    }
}
fn answer(key: u8, ask: PartyIntent, outcome: Outcome) -> Stored {
    Stored::Answer {
        key: RequestKey { person: 1, key: [key; 16] },
        intent: Box::new(ask),
        models: Box::new([]),
        outcome,
        at: Wall::EPOCH,
    }
}
fn new_start(env: &Env<Limits>) -> (Domain, Queue<Request>) {
    let mut domain = Domain::new(&env.limits, Box::new([]), 1, Box::new([]));
    domain.start_restore(env.wall);
    (domain, Queue::uncapped())
}

#[test]
fn explicit_start_links_a_roles_answer_to_its_kept_deletion() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    let ask = PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(4),
        Op::SetRoles { holdings: Box::new([Holding { person: 2, role: Role::Member }]) },
    );
    let rows = [
        person(1),
        person(2),
        Stored::SignIn { number: 1, person: 1, expires: Wall::from_nanos(1) },
        answer(1, ask.clone(), Outcome::RolesSet { project: 4 }),
        Stored::Deletion { project: 4, step: DeletionStep::Tasks, grace: None },
    ];
    for row in &rows {
        load(&mut domain, &env, row.clone(), &mut out);
    }
    assert!(out.is_empty());
    assert!(domain.start_link(), "{:?}", domain.restore_failure());
    domain.start_sweep();
    for row in &rows {
        domain.start_sweep_row(&env, row, &mut out);
    }
    assert!(domain.start_complete(&env));
    assert!(out.is_empty(), "the retained answer is not erased");
    step(
        &mut domain,
        &env,
        Event::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: skein_lib::ReplyTo::new(Token::new(1)),
                        sign_in: 1,
                        key: [1; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            models: Box::new([]),
        },
        &mut out,
    );
    assert_eq!(
        out.pop(),
        Some(Request::Reply {
            to: skein_lib::ReplyTo::new(Token::new(1)),
            reply: Reply::Outcome(Outcome::RolesSet { project: 4 }),
        })
    );
    assert!(out.is_empty());
}

#[test]
fn explicit_start_requires_a_roster_or_kept_deletion_for_a_roles_answer() {
    for marked in [false, true] {
        let env = env();
        let (mut domain, mut out) = new_start(&env);
        for row in [
            person(1),
            person(2),
            answer(
                1,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(4),
                    Op::SetRoles { holdings: Box::new([Holding { person: 2, role: Role::Member }]) },
                ),
                Outcome::RolesSet { project: 4 },
            ),
        ] {
            load(&mut domain, &env, row, &mut out);
        }
        if marked {
            load(&mut domain, &env, Stored::Deleted { project: 4 }, &mut out);
        }
        assert!(!domain.start_link());
        assert_eq!(
            domain.restore_failure(),
            Some(RestoreFailure {
                key: Key::Answer(RequestKey { person: 1, key: [1; 16] }),
                cause: RestoreCause::Link { target: Key::Roles(4) },
            })
        );
        assert!(out.is_empty(), "link refusal erases no row");
    }
}

#[test]
fn explicit_start_kept_deletion_does_not_excuse_a_missing_roster_person() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    for row in [
        person(1),
        Stored::Deletion { project: 4, step: DeletionStep::Tasks, grace: None },
        answer(
            1,
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(4),
                Op::SetRoles { holdings: Box::new([Holding { person: 2, role: Role::Member }]) },
            ),
            Outcome::RolesSet { project: 4 },
        ),
    ] {
        load(&mut domain, &env, row, &mut out);
    }
    assert!(!domain.start_link());
    assert_eq!(
        domain.restore_failure(),
        Some(RestoreFailure {
            key: Key::Answer(RequestKey { person: 1, key: [1; 16] }),
            cause: RestoreCause::Link { target: Key::Person(2) },
        })
    );
    assert!(out.is_empty());
}

#[test]
fn explicit_start_live_fit_failure_is_sticky_and_does_not_erase() {
    let mut env = env();
    env.limits.people = 1;
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    load(&mut domain, &env, person(2), &mut out);
    load(&mut domain, &env, person(3), &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::RestoreRefused { key: Key::Person(2), refusal: Refusal::Limit { which: LimitKind::Restore } })
    );
    assert!(out.is_empty());
    let failure = Some(RestoreFailure {
        key: Key::Person(2),
        cause: RestoreCause::Bound { which: RestoreBound::People, held: 2, limit: 1 },
    });
    assert_eq!(domain.restore_failure(), failure);
    assert!(domain.parties().is_empty());
    assert_eq!(domain.results_seen(1), None);
    assert_eq!(domain.persons(), u32::MAX);
    assert!(!domain.start_project(
        &env.limits,
        RestoreProjection::Waiting { first_questions: 0, source: NeedSource::Task(1), entries: Box::new([]) }
    ));
    assert_eq!(domain.restore_failure(), failure);
    assert!(!domain.start_link());
    assert_eq!(domain.restore_failure(), failure);
    assert!(!domain.ready());
    fire(&mut domain, &env, &mut out);
    assert!(out.is_empty());
}

#[test]
fn explicit_empty_start_blocks_admission_and_roles_until_completion() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    for phase in 0_u8..3 {
        if phase == 1 {
            assert!(domain.start_link());
        }
        if phase == 2 {
            domain.start_sweep();
        }
        step(&mut domain, &env, Event::Roles { project: 1, holdings: Box::new([]) }, &mut out);
        assert!(!domain.has_project(1));
        step(
            &mut domain,
            &env,
            Event::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: skein_lib::ReplyTo::new(Token::new(1)),
                        sign_in: 1,
                        key: [1; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::Stop { task: 1, reason: Box::from(b"Paused".as_slice()) },
                )),
                models: Box::new([]),
            },
            &mut out,
        );
        assert_eq!(
            out.pop(),
            Some(Request::Reply { to: skein_lib::ReplyTo::new(Token::new(1)), reply: Reply::Again(Again::NotReady) })
        );
        assert!(out.is_empty());
        assert!(!domain.ready());
    }
    assert!(domain.start_complete(&env));
    assert!(domain.ready());
}

#[test]
fn explicit_start_fits_names_without_canonical_or_selector_judgments() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    let row = Stored::Answer {
        key: RequestKey { person: 1, key: [1; 16] },
        intent: Box::new(PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(0),
            Op::Message { task: 0, words: Box::new([]), kind: jig_domain_contract::ops::MessageKind::Words },
        )),
        models: Box::new([Box::from(b"z".as_slice()), Box::from(b"z".as_slice()), Box::new([])]),
        outcome: Outcome::Stopped { task: 99 },
        at: Wall::EPOCH,
    };
    load(&mut domain, &env, row, &mut out);
    assert!(out.is_empty());
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env));
}

#[test]
fn a_saved_make_act_keeps_the_layouts_project_name_bound() {
    for (bytes, fits) in [(33, true), (64, true), (65, false)] {
        let env = env();
        let (mut domain, mut out) = new_start(&env);
        let row = Stored::Acted {
            key: ActKey { connector: 1, key: [1; 16] },
            act: Box::new(DeploymentIntent {
                scope: ApplicationScope::Deployment,
                op: Op::MakeProject { maker: Some(1), name: "a".repeat(bytes).into_boxed_str(), policy: 1 },
            }),
            outcome: Outcome::refused(Refusal::NameTaken),
            at: Wall::EPOCH,
        };
        let key = row.key();
        load(&mut domain, &env, row, &mut out);
        if fits {
            assert_eq!(domain.restore_failure(), None, "name of {bytes} bytes fits the stored act");
            assert!(domain.start_link());
            domain.start_sweep();
            assert!(domain.start_complete(&env));
        } else {
            assert_eq!(
                domain.restore_failure(),
                Some(RestoreFailure {
                    key,
                    cause: RestoreCause::Bound { which: RestoreBound::NameBytes, held: 65, limit: 64 },
                })
            );
            assert_eq!(
                out.pop(),
                Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } })
            );
        }
        assert!(out.is_empty());
    }
}

#[test]
fn explicit_start_checks_nested_bytes_and_shared_request_capacity() {
    for oversized in [false, true] {
        let mut env = env();
        env.limits.requests = if oversized { 2 } else { 1 };
        let (mut domain, mut out) = new_start(&env);
        load(&mut domain, &env, person(1), &mut out);
        let words = skein_lib::bytes::zeroed(usize::try_from(env.limits.words).unwrap());
        load(
            &mut domain,
            &env,
            answer(
                1,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::Message { task: 1, words, kind: jig_domain_contract::ops::MessageKind::Words },
                ),
                Outcome::Said { task: 1, message: 1 },
            ),
            &mut out,
        );
        assert!(out.is_empty(), "exact bytes and count fit");
        let row = if oversized {
            let words = skein_lib::bytes::zeroed(usize::try_from(env.limits.words + 1).unwrap());
            answer(
                2,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::Message { task: 1, words, kind: jig_domain_contract::ops::MessageKind::Words },
                ),
                Outcome::Said { task: 1, message: 1 },
            )
        } else {
            Stored::Acted {
                key: ActKey { connector: 1, key: [1; 16] },
                act: Box::new(DeploymentIntent {
                    scope: ApplicationScope::Deployment,
                    op: Op::RemoveAccount { account: 1 },
                }),
                outcome: Outcome::AccountChanged,
                at: Wall::EPOCH,
            }
        };
        let key = row.key();
        load(&mut domain, &env, row, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } })
        );
        assert!(!domain.start_link());
    }
}

#[test]
fn explicit_start_refuses_duplicate_identity_naming_both_people() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    let Stored::Person { identity, .. } = person(1) else { unreachable!() };
    load(&mut domain, &env, Stored::Person { number: 2, identity }, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::RestoreRefused { key: Key::Person(2), refusal: Refusal::Limit { which: LimitKind::Restore } })
    );
    let expected = RestoreFailure { key: Key::Person(2), cause: RestoreCause::Link { target: Key::Person(1) } };
    assert_eq!(domain.restore_failure(), Some(expected));
    assert!(!domain.start_link());
    assert!(!domain.ready());
    assert!(out.is_empty());
}

#[test]
fn explicit_start_all_families_use_equality_and_keep_identity_after_signin_expiry() {
    let mut env = env();
    env.wall = Wall::from_nanos(LIMITS.request_retention.as_nanos());
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    let rows = [
        Stored::SignIn { number: 1, person: 1, expires: env.wall },
        answer(
            1,
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(0),
                Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
            ),
            Outcome::Stopped { task: 0 },
        ),
        Stored::Acted {
            key: ActKey { connector: 1, key: [1; 16] },
            act: Box::new(DeploymentIntent {
                scope: ApplicationScope::Deployment,
                op: Op::RemoveAccount { account: 1 },
            }),
            outcome: Outcome::AccountChanged,
            at: Wall::EPOCH,
        },
    ];
    for row in &rows {
        load(&mut domain, &env, row.clone(), &mut out);
    }
    assert!(out.is_empty());
    env.wall = Wall::EPOCH;
    assert!(domain.start_link());
    assert!(domain.identity(1).is_some());
    domain.start_sweep();
    for row in &rows {
        domain.start_sweep_row(&env, row, &mut out);
        assert_eq!(out.pop(), Some(Request::Erase { key: row.key() }));
    }
    assert!(domain.start_complete(&env));
    assert!(domain.identity(1).is_some());
    assert_eq!(domain.sign_in_person(1), None);
    assert_eq!(domain.next_deadline(), None);
}

#[test]
fn explicit_start_live_answer_and_act_expire_only_through_timers_after_open() {
    for later in [0, 500] {
        let mut env = env();
        let (mut domain, mut out) = new_start(&env);
        let rows = [
            person(1),
            Stored::SignIn { number: 1, person: 1, expires: Wall::from_nanos(1) },
            answer(
                1,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(0),
                    Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                ),
                Outcome::Stopped { task: 0 },
            ),
            Stored::Acted {
                key: ActKey { connector: 1, key: [1; 16] },
                act: Box::new(DeploymentIntent {
                    scope: ApplicationScope::Deployment,
                    op: Op::RemoveAccount { account: 1 },
                }),
                outcome: Outcome::AccountChanged,
                at: Wall::EPOCH,
            },
        ];
        env.wall = Wall::from_nanos(Duration::from_secs(later).as_nanos());
        for row in &rows {
            load(&mut domain, &env, row.clone(), &mut out);
        }
        assert_eq!(domain.next_deadline(), None);
        assert!(domain.start_link());
        domain.start_sweep();
        for row in &rows {
            domain.start_sweep_row(&env, row, &mut out);
        }
        assert!(out.is_empty());
        assert!(domain.start_complete(&env));
        assert!(out.is_empty());
        env.now = Time::from_nanos(Duration::from_secs(501).as_nanos());
        for key in [
            Key::Acted(ActKey { connector: 1, key: [1; 16] }),
            Key::Answer(RequestKey { person: 1, key: [1; 16] }),
            Key::SignIn(1),
        ] {
            fire(&mut domain, &env, &mut out);
            assert_eq!(out.pop(), Some(Request::Erase { key }));
        }
        assert!(domain.identity(1).is_some());
    }
}

#[test]
fn explicit_start_refuses_each_required_local_link_before_sweep() {
    let roster_ask = PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(9),
        Op::SetRoles { holdings: Box::new([Holding { person: 99, role: Role::Member }]) },
    );
    for (row, target) in [
        (
            Stored::Roles { project: 1, holdings: Box::new([Holding { person: 99, role: Role::Member }]) },
            Key::Person(99),
        ),
        (Stored::ReadResults { party: 99, through: 0 }, Key::Person(99)),
        (Stored::ReadConversation { party: 99, task: 0, through: 0 }, Key::Person(99)),
        (
            Stored::Answer {
                key: RequestKey { person: 99, key: [1; 16] },
                intent: Box::new(PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::Stop { task: 1, reason: Box::from(b"Paused".as_slice()) },
                )),
                models: Box::new([]),
                outcome: Outcome::Stopped { task: 1 },
                at: Wall::EPOCH,
            },
            Key::Person(99),
        ),
        (
            answer(
                1,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(0),
                    Op::MakeService { name: Box::new([]), role: Role::Member },
                ),
                Outcome::ServiceMade { person: 99 },
            ),
            Key::Person(99),
        ),
        (answer(1, roster_ask.clone(), Outcome::RolesSet { project: 9 }), Key::Roles(9)),
    ] {
        let env = env();
        let (mut domain, mut out) = new_start(&env);
        load(&mut domain, &env, person(1), &mut out);
        let key = row.key();
        load(&mut domain, &env, row, &mut out);
        assert!(out.is_empty());
        assert!(!domain.start_link());
        assert_eq!(domain.restore_failure(), Some(RestoreFailure { key, cause: RestoreCause::Link { target } }));
        assert!(out.is_empty(), "link refusal erases no row");
    }
    // The roster of a successful decision retains its members without equating it with today's roster.
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    load(&mut domain, &env, Stored::Roles { project: 9, holdings: Box::new([]) }, &mut out);
    load(&mut domain, &env, answer(1, roster_ask.clone(), Outcome::RolesSet { project: 9 }), &mut out);
    assert_eq!(domain.project_members(9), Some([].as_slice()));
    assert!(!domain.ready());
    assert!(!domain.start_link());
    assert_eq!(
        domain.restore_failure(),
        Some(RestoreFailure {
            key: Key::Answer(RequestKey { person: 1, key: [1; 16] }),
            cause: RestoreCause::Link { target: Key::Person(99) },
        })
    );
    assert!(out.is_empty());
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    load(&mut domain, &env, answer(1, roster_ask, Outcome::refused(Refusal::Unknown)), &mut out);
    assert!(domain.start_link(), "refused targets create no restart obligations");
}

fn copies<T: Clone + core::fmt::Debug>(value: T, count: u32) -> Box<[T]> {
    let mut rows = skein_lib::List::with_capacity(count);
    for _ in 0..count {
        rows.push(value.clone()).unwrap();
    }
    rows.into_boxed()
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one restore sequence checks complete scoped intents and their retained facts"
)]
fn explicit_start_nested_representation_bounds_are_exact() {
    for field in 0_u8..7 {
        for extra in [0_u32, 1] {
            let env = env();
            let (mut domain, mut out) = new_start(&env);
            load(&mut domain, &env, person(1), &mut out);
            let mut row = answer(
                1,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(0),
                    Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                ),
                Outcome::Stopped { task: 0 },
            );
            match field {
                0 => {
                    let Stored::Answer { models, .. } = &mut row else { unreachable!() };
                    *models = copies::<Box<[u8]>>(Box::new([]), MODELS + extra);
                }
                1 => {
                    let Stored::Answer { models, .. } = &mut row else { unreachable!() };
                    *models = Box::new([skein_lib::bytes::zeroed(usize::try_from(MODEL_NAME_BYTES + extra).unwrap())]);
                }
                2 => {
                    let mut amendment = fixtures::unchanged(b"");
                    amendment.instructions =
                        Some(skein_lib::bytes::zeroed(usize::try_from(LIMITS.amendment_bytes + extra).unwrap()));
                    row = answer(
                        1,
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(0),
                            Op::Amend {
                                task: 0,
                                revision: 0,
                                change: jig_domain_contract::ops::Amending::People {
                                    amendment: Box::new(amendment),
                                    release: None,
                                },
                            },
                        ),
                        Outcome::Amended { task: 0, released: false },
                    );
                }
                3 => {
                    row = answer(
                        1,
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(0),
                            Op::Create {
                                batch: jig_domain_contract::ops::Batch::People(copies(
                                    fixtures::member(b""),
                                    LIMITS.batch + extra,
                                )),
                            },
                        ),
                        Outcome::refused(Refusal::Unknown),
                    );
                }
                4 => {
                    row = answer(
                        1,
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(0),
                            Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                        ),
                        Outcome::AccountSignInStarted {
                            source: 0,
                            address: skein_lib::bytes::zeroed(usize::try_from(ADDRESS + extra).unwrap()),
                        },
                    );
                }
                5 => {
                    row = Stored::Person {
                        number: 2,
                        identity: Identity {
                            key: IdentityKey { provider: 0, subject: Box::new([2]) },
                            login: Box::new([]),
                            name: skein_lib::bytes::zeroed(usize::try_from(LIMITS.identity_bytes - 1 + extra).unwrap()),
                        },
                    };
                }
                6 => {
                    row = Stored::Roles {
                        project: 1,
                        holdings: copies(
                            Holding { person: 1, role: Role::Policy { role: 0 } },
                            LIMITS.holdings + extra,
                        ),
                    };
                }
                _ => unreachable!(),
            }
            let key = row.key();
            load(&mut domain, &env, row, &mut out);
            if extra == 0 {
                assert!(out.is_empty(), "field {field} exactly fits");
                assert_eq!(domain.restore_failure(), None);
                assert!(domain.start_link());
            } else {
                assert_eq!(
                    out.pop(),
                    Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } }),
                    "field {field}"
                );
                let (which, limit) = match field {
                    0 => (RestoreBound::ModelNames, MODELS),
                    1 => (RestoreBound::ModelNameBytes, MODEL_NAME_BYTES),
                    2 => (RestoreBound::AmendmentBytes, LIMITS.amendment_bytes),
                    3 => (RestoreBound::Batch, LIMITS.batch),
                    4 => (RestoreBound::AddressBytes, ADDRESS),
                    5 => (RestoreBound::IdentityBytes, LIMITS.identity_bytes),
                    6 => (RestoreBound::Holdings, LIMITS.holdings),
                    _ => unreachable!(),
                };
                assert_eq!(
                    domain.restore_failure(),
                    Some(RestoreFailure {
                        key,
                        cause: RestoreCause::Bound { which, held: u64::from(limit) + 1, limit: u64::from(limit) },
                    })
                );
                assert!(!domain.start_link());
            }
        }
    }
}

#[test]
fn loading_ended_witness_preserves_missing_person_until_link() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, Stored::ReadConversation { party: 99, task: 7, through: 2 }, &mut out);
    assert!(domain.start_project(&env.limits, RestoreProjection::EndedConversation { task: 7 }));
    assert_eq!(domain.read_conversations().get(&(99, 7)), Some(&2));
    assert!(!domain.start_link());
    assert!(out.is_empty());
    assert_eq!(
        domain.restore_failure(),
        Some(RestoreFailure {
            key: Key::ReadConversation { party: 99, task: 7 },
            cause: RestoreCause::Link { target: Key::Person(99) },
        })
    );
}

#[test]
fn successful_start_retains_no_fit_detail() {
    let env = env();
    let mut domain = Domain::new(&env.limits, Box::new([]), 1, Box::new([]));
    let mut out = Queue::uncapped();
    domain.start_restore(env.wall);
    load(&mut domain, &env, person(1), &mut out);
    assert_eq!(domain.restore_failure(), None);
    assert!(domain.start_link());
    domain.start_sweep();
    assert!(domain.start_complete(&env));
    assert_eq!(domain.restore_failure(), None);
}

#[test]
fn selected_capacity_details_include_the_incoming_row() {
    for which in [
        RestoreBound::SignIns,
        RestoreBound::Roles,
        RestoreBound::ReadResults,
        RestoreBound::ReadConversations,
        RestoreBound::Requests,
    ] {
        let mut env = env();
        env.limits.sign_ins = 1;
        env.limits.projects = 1;
        env.limits.people = 1;
        env.limits.inbox_tasks = 1;
        env.limits.requests = 1;
        let (mut domain, mut out) = new_start(&env);
        load(&mut domain, &env, person(1), &mut out);
        let mut last = Key::Person(1);
        for number in 1..=2 {
            let row = match which {
                RestoreBound::SignIns => Stored::SignIn { number, person: 1, expires: Wall::from_nanos(1) },
                RestoreBound::Roles => {
                    Stored::Roles { project: u32::try_from(number).unwrap(), holdings: Box::new([]) }
                }
                RestoreBound::ReadResults => Stored::ReadResults { party: number, through: 0 },
                RestoreBound::ReadConversations => Stored::ReadConversation { party: 1, task: number, through: 0 },
                RestoreBound::Requests if number == 1 => answer(
                    1,
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(0),
                        Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                    ),
                    Outcome::SignedOut,
                ),
                RestoreBound::Requests => Stored::Acted {
                    key: ActKey { connector: 2, key: [2; 16] },
                    act: Box::new(DeploymentIntent {
                        scope: ApplicationScope::Deployment,
                        op: Op::RemoveAccount { account: 0 },
                    }),
                    outcome: Outcome::AccountChanged,
                    at: Wall::EPOCH,
                },
                RestoreBound::IdentityBytes
                | RestoreBound::People
                | RestoreBound::Holdings
                | RestoreBound::ModelNames
                | RestoreBound::ModelNameBytes
                | RestoreBound::Subagents
                | RestoreBound::Operations
                | RestoreBound::Batch
                | RestoreBound::Words
                | RestoreBound::AmendmentBytes
                | RestoreBound::NameBytes
                | RestoreBound::ProgramNameBytes
                | RestoreBound::Uses
                | RestoreBound::ProgramHosts
                | RestoreBound::ProgramHostNameBytes
                | RestoreBound::AddressBytes
                | RestoreBound::NamedTasks
                | RestoreBound::KeptPending => unreachable!("capacity cases only"),
            };
            last = row.key();
            load(&mut domain, &env, row, &mut out);
            if number == 1 {
                assert!(out.is_empty());
                assert_eq!(domain.restore_failure(), None);
            }
        }
        assert_eq!(
            domain.restore_failure(),
            Some(RestoreFailure { key: last, cause: RestoreCause::Bound { which, held: 2, limit: 1 } })
        );
        assert_eq!(out.len(), 1);
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "stored exact/one-over cases name each nested representation bound")]
fn selected_nested_causes_keep_the_outer_stored_key_and_first_fit_order() {
    for field in 0_u8..15 {
        for extra in [0, 1] {
            let mut env = env();
            let (ask, outcome, which, held, limit) = match field {
                0 => {
                    let mut amendment = fixtures::unchanged(b"");
                    amendment.llm = Some(LlmChoice {
                        later: None,
                        account: None,
                        main: Some(ModelEffort { model: 255, effort: Some(255), speed: None }),
                        subagents: Some(copies(ModelEffort { model: 255, effort: None, speed: None }, MODELS + extra)),
                    });
                    env.limits.amendment_bytes = 4096;
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            Op::Propose {
                                reason: Box::new([]),
                                as_holder: false,
                                proposed: jig_domain_contract::ops::Proposed::Amend {
                                    task: 1,
                                    revision: 0,
                                    amendment: Box::new(amendment),
                                },
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::Subagents,
                        MODELS + extra,
                        MODELS,
                    )
                }
                14 => {
                    // One sub-agent in each choice owns two model/effort rows.
                    let held = u32::try_from(2 * size_of::<ModelEffort>()).unwrap();
                    let chosen = ModelEffort { model: 255, effort: None, speed: None };
                    let mut amendment = fixtures::unchanged(b"");
                    amendment.llm = Some(LlmChoice {
                        account: None,
                        main: Some(chosen),
                        subagents: Some(Box::new([chosen])),
                        later: Some(LlmLater { main: Some(chosen), subagents: Some(Box::new([chosen])) }),
                    });
                    env.limits.amendment_bytes = held - extra;
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            Op::Amend {
                                task: 1,
                                revision: 0,
                                change: jig_domain_contract::ops::Amending::People {
                                    amendment: Box::new(amendment),
                                    release: None,
                                },
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::AmendmentBytes,
                        held,
                        held - extra,
                    )
                }
                13 => {
                    let mut amendment = fixtures::unchanged(b"");
                    amendment.llm = Some(LlmChoice {
                        later: Some(LlmLater {
                            main: Some(ModelEffort { model: 255, effort: None, speed: None }),
                            subagents: Some(copies(
                                ModelEffort { model: 255, effort: None, speed: None },
                                MODELS + extra,
                            )),
                        }),
                        account: None,
                        main: Some(ModelEffort { model: 255, effort: None, speed: None }),
                        subagents: Some(Box::new([])),
                    });
                    env.limits.amendment_bytes = 4096;
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            Op::Amend {
                                task: 1,
                                revision: 0,
                                change: jig_domain_contract::ops::Amending::People {
                                    amendment: Box::new(amendment),
                                    release: None,
                                },
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::Subagents,
                        MODELS + extra,
                        MODELS,
                    )
                }
                1 => (
                    PartyIntent {
                        scope: jig_domain_contract::requests::ApplicationScope::Project(0),
                        ops: {
                            let mut ops = skein_lib::List::with_capacity(LIMITS.operations + extra);
                            for _ in 0..LIMITS.operations + extra {
                                ops.push(Op::Stop { task: 1, reason: Box::from(b"Paused".as_slice()) }).unwrap();
                            }
                            ops
                        },
                        compound: true,
                    },
                    Outcome::SignedOut,
                    RestoreBound::Operations,
                    LIMITS.operations + extra,
                    LIMITS.operations,
                ),
                2 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        Op::Propose {
                            reason: Box::new([]),
                            as_holder: false,
                            proposed: jig_domain_contract::ops::Proposed::Batch(
                                jig_domain_contract::ops::Batch::People(Box::new([fixtures::member(
                                    &skein_lib::bytes::zeroed(usize::try_from(LIMITS.words + extra).unwrap()),
                                )])),
                            ),
                        },
                    ),
                    Outcome::SignedOut,
                    RestoreBound::Words,
                    LIMITS.words + extra,
                    LIMITS.words,
                ),
                3 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        Op::Rename { name: "a".repeat(64 + usize::try_from(extra).unwrap()).into_boxed_str() },
                    ),
                    Outcome::SignedOut,
                    RestoreBound::NameBytes,
                    64 + extra,
                    64,
                ),
                4 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        Op::AccountChange {
                            holder: AccountHolder::Own,
                            change: AccountChange::DeclareProgram {
                                provider: 0,
                                join: None,
                                name: skein_lib::bytes::zeroed(32 + usize::try_from(extra).unwrap()),
                            },
                        },
                    ),
                    Outcome::SignedOut,
                    RestoreBound::ProgramNameBytes,
                    32 + extra,
                    32,
                ),
                5 => {
                    env.limits.words = 4096;
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Own,
                            Op::AccountChange {
                                holder: AccountHolder::Own,
                                change: AccountChange::SetUses {
                                    account: 0,
                                    uses: Some(copies(Use::Party(1), USES + extra)),
                                },
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::Uses,
                        USES + extra,
                        USES,
                    )
                }
                6 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(0),
                        Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                    ),
                    Outcome::AccountRemoved {
                        confirmed: false,
                        failed_hosts: copies(
                            AccountHostFailure { name: Box::new([]), why: AccountHostWhy::Lost },
                            LIMITS.program_hosts + extra,
                        ),
                    },
                    RestoreBound::ProgramHosts,
                    LIMITS.program_hosts + extra,
                    LIMITS.program_hosts,
                ),
                7 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(0),
                        Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                    ),
                    Outcome::AccountSignedOut {
                        confirmed: false,
                        failed_hosts: Box::new([AccountHostFailure {
                            name: skein_lib::bytes::zeroed(
                                usize::try_from(LIMITS.program_host_name_bytes + extra).unwrap(),
                            ),
                            why: AccountHostWhy::Lost,
                        }]),
                    },
                    RestoreBound::ProgramHostNameBytes,
                    LIMITS.program_host_name_bytes + extra,
                    LIMITS.program_host_name_bytes,
                ),
                8 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(0),
                        Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                    ),
                    Outcome::refused_at(
                        Some(0),
                        Refusal::Circle { tasks: copies(7_u64, NAMED_TASKS + extra), cut: false },
                    ),
                    RestoreBound::NamedTasks,
                    NAMED_TASKS + extra,
                    NAMED_TASKS,
                ),
                9 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(0),
                        Op::Stop { task: 0, reason: Box::from(b"Paused".as_slice()) },
                    ),
                    Outcome::refused(Refusal::Kept { pending: copies(7_u64, 64 + extra) }),
                    RestoreBound::KeptPending,
                    64 + extra,
                    64,
                ),
                10 => {
                    let mut amendment = fixtures::unchanged(b"");
                    amendment.instructions =
                        Some(skein_lib::bytes::zeroed(usize::try_from(LIMITS.amendment_bytes + extra).unwrap()));
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            Op::Propose {
                                reason: Box::new([]),
                                as_holder: false,
                                proposed: jig_domain_contract::ops::Proposed::Amend {
                                    task: 1,
                                    revision: 0,
                                    amendment: Box::new(amendment),
                                },
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::AmendmentBytes,
                        LIMITS.amendment_bytes + extra,
                        LIMITS.amendment_bytes,
                    )
                }
                11 => (
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        Op::AnswerPerson {
                            task: 1,
                            revision: 0,
                            result: PersonResult::Approved {
                                state: Box::new([0]),
                                words: Some(skein_lib::bytes::zeroed(
                                    usize::try_from(LIMITS.words - 1 + extra).unwrap(),
                                )),
                            },
                        },
                    ),
                    Outcome::SignedOut,
                    RestoreBound::Words,
                    LIMITS.words + extra,
                    LIMITS.words,
                ),
                12 => {
                    env.limits.words = 32;
                    (
                        PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            Op::MakeService {
                                name: skein_lib::bytes::zeroed(
                                    usize::try_from(LIMITS.identity_bytes - 8 + extra).unwrap(),
                                ),
                                role: Role::Member,
                            },
                        ),
                        Outcome::SignedOut,
                        RestoreBound::IdentityBytes,
                        LIMITS.identity_bytes + extra,
                        LIMITS.identity_bytes,
                    )
                }
                _ => unreachable!(),
            };
            let (mut domain, mut out) = new_start(&env);
            load(&mut domain, &env, person(1), &mut out);
            let row = answer(19, ask, outcome);
            let key = row.key();
            load(&mut domain, &env, row, &mut out);
            if extra == 0 {
                assert_eq!(domain.restore_failure(), None, "field {field} exactly fits");
                assert!(out.is_empty());
            } else {
                assert_eq!(
                    domain.restore_failure(),
                    Some(RestoreFailure {
                        key,
                        cause: RestoreCause::Bound { which, held: u64::from(held), limit: u64::from(limit) },
                    }),
                    "field {field}"
                );
                let first = domain.restore_failure();
                load(&mut domain, &env, person(2), &mut out);
                assert!(!domain.start_link());
                assert_eq!(domain.restore_failure(), first);
                assert_eq!(out.len(), 1);
            }
        }
    }
}

#[test]
fn selected_adoption_owned_bytes_keep_answer_and_act_keys_at_the_bound() {
    for acted in [false, true] {
        for extra in [0_usize, 1] {
            let env = env();
            let limit = usize::try_from(env.limits.amendment_bytes).unwrap();
            let adoption = Adoption {
                resource: ResourceName { connector: 1, path: Box::new([Box::from(b"p".as_slice())]) },
                role: ResourceRole::Owned,
                options: Box::new([skein_lib::bytes::zeroed(limit - 2 * size_of::<Box<[u8]>>() - 1 + extra)]),
            };
            let row = if acted {
                Stored::Acted {
                    key: ActKey { connector: 3, key: [29; 16] },
                    act: Box::new(DeploymentIntent { scope: ApplicationScope::Project(1), op: Op::Adopt { adoption } }),
                    outcome: Outcome::Adopted { project: 1 },
                    at: Wall::EPOCH,
                }
            } else {
                answer(
                    28,
                    PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        Op::Adopt { adoption },
                    ),
                    Outcome::Adopted { project: 1 },
                )
            };
            let key = row.key();
            let (mut domain, mut out) = new_start(&env);
            load(&mut domain, &env, person(1), &mut out);
            load(&mut domain, &env, row, &mut out);
            if extra == 0 {
                assert_eq!(domain.restore_failure(), None);
                assert!(domain.start_link());
            } else {
                assert_eq!(
                    domain.restore_failure(),
                    Some(RestoreFailure {
                        key,
                        cause: RestoreCause::Bound {
                            which: RestoreBound::AmendmentBytes,
                            held: u64::try_from(limit + extra).unwrap(),
                            limit: u64::try_from(limit).unwrap(),
                        }
                    })
                );
                assert_eq!(
                    out.pop(),
                    Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } })
                );
                assert!(!domain.start_link());
            }
            assert!(out.is_empty());
        }
    }
}

#[test]
fn selected_note_and_policy_owned_bytes_keep_the_outer_key_at_the_bound() {
    for policy in [false, true] {
        for extra in [0_usize, 1] {
            let env = env();
            let limit = usize::try_from(env.limits.amendment_bytes).unwrap();
            let slot = size_of::<Box<[u8]>>();
            let ask = if policy {
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::ChangePolicy {
                        change: PolicyChange::Projections {
                            grants: Box::new([Grant {
                                connector: 1,
                                kind: 1,
                                pattern: Pattern {
                                    segments: Box::new([Box::from(b"p".as_slice())]),
                                    last: Last::Exact(skein_lib::bytes::zeroed(
                                        limit - size_of::<Grant>() - slot - 1 + extra,
                                    )),
                                },
                            }]),
                        },
                    },
                )
            } else {
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::EditNote {
                        name: 9,
                        change: Box::new(NoteChange::Correct {
                            description: Box::new([8]),
                            references: Box::new([7]),
                            recalled: 1,
                            body: skein_lib::bytes::zeroed(limit - slot - 3 - size_of::<u64>() + extra),
                        }),
                        place: Box::new(jig_domain_contract::ops::NotePlace::People(NoteScope::Resources {
                            connector: 1,
                            pattern: Pattern {
                                segments: Box::new([Box::from(b"p".as_slice())]),
                                last: Last::Open(Box::new([7])),
                            },
                        })),
                    },
                )
            };
            let outcome = if policy { Outcome::PolicyChanged { project: 1 } } else { Outcome::NoteEdited { name: 9 } };
            let row = answer(31, ask, outcome);
            let key = row.key();
            let (mut domain, mut out) = new_start(&env);
            load(&mut domain, &env, person(1), &mut out);
            load(&mut domain, &env, row, &mut out);
            if extra == 0 {
                assert_eq!(domain.restore_failure(), None);
                assert!(domain.start_link());
            } else {
                assert_eq!(
                    domain.restore_failure(),
                    Some(RestoreFailure {
                        key,
                        cause: RestoreCause::Bound {
                            which: RestoreBound::AmendmentBytes,
                            held: u64::try_from(limit + extra).unwrap(),
                            limit: u64::try_from(limit).unwrap(),
                        }
                    })
                );
                assert_eq!(
                    out.pop(),
                    Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } })
                );
                assert!(!domain.start_link());
            }
            assert!(out.is_empty());
        }
    }
}

#[test]
fn selected_account_use_owned_bytes_fit_exactly_or_name_the_outer_answer() {
    let held = u32::try_from(2 * size_of::<Use>()).unwrap();
    for extra in [0_u32, 1] {
        let mut env = env();
        env.limits.words = held - extra;
        let row = answer(
            32,
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Own,
                Op::AccountChange {
                    holder: AccountHolder::Own,
                    change: AccountChange::SetUses {
                        account: 1,
                        uses: Some(Box::new([Use::Party(1), Use::Project(1)])),
                    },
                },
            ),
            Outcome::AccountChanged,
        );
        let key = row.key();
        let (mut domain, mut out) = new_start(&env);
        load(&mut domain, &env, person(1), &mut out);
        load(&mut domain, &env, row, &mut out);
        if extra == 0 {
            assert_eq!(domain.restore_failure(), None);
            assert!(domain.start_link());
        } else {
            assert_eq!(
                domain.restore_failure(),
                Some(RestoreFailure {
                    key,
                    cause: RestoreCause::Bound {
                        which: RestoreBound::Words,
                        held: u64::from(held),
                        limit: u64::from(held - extra),
                    }
                })
            );
            assert_eq!(
                out.pop(),
                Some(Request::RestoreRefused { key, refusal: Refusal::Limit { which: LimitKind::Restore } })
            );
            assert!(!domain.start_link());
        }
        assert!(out.is_empty());
    }
}

#[test]
fn retained_answer_view_borrows_outcomes_in_key_order() {
    let env = env();
    let (mut domain, mut out) = new_start(&env);
    assert_eq!(domain.next_answer(None), None);
    for person in [2, 1] {
        load(
            &mut domain,
            &env,
            answer(
                person,
                PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    Op::Stop { task: 7, reason: Box::from(b"Paused".as_slice()) },
                ),
                Outcome::Stopped { task: 7 },
            ),
            &mut out,
        );
    }
    let (first, outcome) = domain.next_answer(None).expect("first answer");
    assert_eq!(first.key, [1; 16]);
    assert_eq!(*outcome, Outcome::Stopped { task: 7 });
    let (second, outcome) = domain.next_answer(Some(first)).expect("next answer");
    assert_eq!(second.key, [2; 16]);
    assert_eq!(*outcome, Outcome::Stopped { task: 7 });
    assert_eq!(domain.next_answer(Some(second)), None);
    assert!(out.is_empty());
}

#[test]
fn never_started_domain_accepts_roles() {
    let (mut domain, mut out) = fresh();
    step(&mut domain, &env(), Event::Roles { project: 1, holdings: Box::new([]) }, &mut out);
    assert!(domain.ready());
    assert!(domain.has_project(1));
}

#[test]
fn restored_task_words_use_the_spec_bound() {
    let mut env = env();
    // One byte past ordinary words, exactly the task-spec bound.
    env.limits.spec_bytes = env.limits.words + 1;
    let words = skein_lib::bytes::zeroed(usize::try_from(env.limits.spec_bytes).unwrap());
    let member = fixtures::member(&words);
    let (mut domain, mut out) = new_start(&env);
    load(&mut domain, &env, person(1), &mut out);
    load(
        &mut domain,
        &env,
        answer(
            1,
            PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
            ),
            Outcome::Created { first: 1, last: 1, given: None },
        ),
        &mut out,
    );
    assert!(out.is_empty(), "a retained task spec past message words fits");
    assert!(domain.start_link());
}
