use jig_domain_fleet::{self as fleet, Event, Request};
use jig_domain_link::{
    Hello, Login, LoginMethod, LoginState, Membership, SignOutResult, SourceFailure, SourceName, Worker,
};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
// jig/docs/design/protocol/channel/records.md, 1 bounds a login email in bytes.
const EMAIL_BYTES: usize = 255;

const CHANNEL: Token = Token::new(101);
struct World {
    domain: fleet::Domain,
    env: Env<fleet::Limits>,
    out: Queue<Request>,
}
impl World {
    fn new(names: &[&[u8]]) -> Self {
        Self::under(names, fleet::Limits { program_sources: 2, ..jig_fleet_world::LIMITS })
    }
    fn under(names: &[&[u8]], limits: fleet::Limits) -> Self {
        let mut world = Self {
            domain: jig_fleet_world::fixtures::restored_fleet(&limits, jig_fleet_world::fixtures::needs()),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
        };
        let membership = Membership::new(
            Box::new([
                jig_domain_link::Member {
                    number: 1,
                    name: Box::from(b"alpha".as_slice()),
                    places: 4,
                    withdrawn: false,
                },
                jig_domain_link::Member { number: 2, name: Box::from(b"beta".as_slice()), places: 4, withdrawn: false },
            ]),
            limits.configured_workers,
            limits.worker_name_bytes,
        )
        .expect("fixture membership");
        world.domain.configure_workers(membership);
        assert_eq!(world.step(Event::Sources { sources: names.iter().map(|name| source(name)).collect() }).len(), 0);
        world
    }
    fn step(&mut self, event: Event) -> Vec<Request> {
        fleet::step(&mut self.domain, &self.env, event, &mut self.out);
        let mut requests = Vec::new();
        while let Some(request) = self.out.pop() {
            requests.push(request);
        }
        self.domain.reclaim();
        requests
    }
    fn hello(&mut self, channel: Token) -> Vec<Request> {
        self.hello_at(channel, 0)
    }
    fn hello_at(&mut self, channel: Token, worker: u32) -> Vec<Request> {
        self.step(Event::Hello {
            worker,
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                slots: 2,
                stop_bound: Duration::from_secs(1),
                workstreams: Box::new([]),
                hosting: Box::new([]),
                bounds: jig_fleet_world::fixtures::bounds(),
            },
        })
    }
    fn inventory(&mut self, names: &[&[u8]]) -> Vec<Request> {
        self.step(Event::Logins {
            channel: CHANNEL,
            logins: names
                .iter()
                .map(|name| Login { name: source(name), state: LoginState::NotSignedIn, email: None })
                .collect(),
        })
    }
    fn available(&self) -> bool {
        self.domain.free_kind(fleet::Kinds::Workers, 1, jig_domain_fleet::Version { charter: 0, revision: 1 }).is_some()
    }
}
fn source(name: &[u8]) -> SourceName {
    SourceName::new(name).expect("fixture source")
}
#[test]
fn a_program_check_lifts_only_its_sources_fault_on_the_checked_channel() {
    let mut world = World::new(&[b"a", b"b"]);
    let other = Token::new(102);
    let run = Token::new(1);
    world.hello(CHANNEL);
    world.hello_at(other, 1);
    for channel in [CHANNEL, other] {
        world.step(Event::Logins {
            channel,
            logins: [b"a", b"b"]
                .iter()
                .map(|name| Login { name: source(*name), state: LoginState::Usable, email: None })
                .collect(),
        });
        for name in [b"a", b"b"] {
            world.step(Event::Untooled { run, channel, source: source(name) });
        }
    }
    assert_eq!(
        world.step(Event::Check { channel: CHANNEL, name: source(b"a") }),
        vec![Request::Check { channel: CHANNEL, name: source(b"a") }]
    );
    assert!(!world.domain.untooled_on(run, CHANNEL, &source(b"a")));
    assert!(world.domain.untooled_on(run, other, &source(b"a")));
    assert!(world.domain.untooled_on(run, CHANNEL, &source(b"b")));
    assert_eq!(world.step(Event::CheckProgram { name: source(b"b") }).len(), 2);
    assert!(!world.domain.untooled_on(run, CHANNEL, &source(b"b")));
    assert!(!world.domain.untooled_on(run, other, &source(b"b")));
    assert!(world.domain.untooled_on(run, other, &source(b"a")));
}

#[test]
fn a_program_fault_lifts_when_its_login_becomes_unusable_or_is_omitted() {
    for state in [
        LoginState::NotSignedIn,
        LoginState::SignedInOtherwise(LoginMethod::new(b"api-key").unwrap()),
        LoginState::Failed { reason: SourceFailure::Exited, detail: Box::new([]) },
    ] {
        let mut world = World::new(&[b"a", b"b"]);
        world.hello(CHANNEL);
        let run = Token::new(1);
        let usable = || Event::Logins {
            channel: CHANNEL,
            logins: [b"a", b"b"]
                .iter()
                .map(|name| Login { name: source(*name), state: LoginState::Usable, email: None })
                .collect(),
        };
        world.step(usable());
        for name in [b"a", b"b"] {
            world.step(Event::Untooled { run, channel: CHANNEL, source: source(name) });
        }
        world.step(usable());
        assert!(world.domain.untooled_on(run, CHANNEL, &source(b"a")), "an unchanged usable login keeps the fault");
        world.step(Event::Logins {
            channel: CHANNEL,
            logins: Box::new([
                Login { name: source(b"a"), state, email: None },
                Login { name: source(b"b"), state: LoginState::Usable, email: None },
            ]),
        });
        assert!(!world.domain.untooled_on(run, CHANNEL, &source(b"a")));
        assert!(world.domain.untooled_on(run, CHANNEL, &source(b"b")));
        world.step(usable());
        assert!(!world.domain.untooled_on(run, CHANNEL, &source(b"a")));
        world.step(Event::Sources { sources: Box::new([source(b"a")]) });
        world.step(Event::Logins {
            channel: CHANNEL,
            logins: Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None }]),
        });
        assert_eq!(world.domain.untooled(run), None, "the omitted source's place lifts too");
    }
}

#[test]
fn even_empty_inventory_is_a_placement_barrier() {
    let mut world = World::new(&[]);
    assert!(matches!(&world.hello(CHANNEL)[..], [Request::Sources { sources, .. }] if sources.is_empty()));
    assert!(!world.available());
    assert!(world.domain.awaiting_logins(CHANNEL));
    assert_eq!(world.inventory(&[]).len(), 0);
    assert!(world.available());
    assert!(!world.domain.awaiting_logins(CHANNEL));
}
#[test]
fn old_whole_snapshot_crossing_a_replacement_updates_nothing() {
    let mut world = World::new(&[b"a", b"b"]);
    world.hello(CHANNEL);
    world.inventory(&[b"a", b"b"]);
    assert!(world.available());
    // Reordering the same set cannot start an indistinguishable barrier.
    assert_eq!(world.step(Event::Sources { sources: Box::new([source(b"b"), source(b"a")]) }).len(), 0);
    assert!(world.available());
    let sent = world.step(Event::Sources { sources: Box::new([source(b"a")]) });
    assert!(matches!(&sent[..], [Request::Sources { sources, .. }] if sources.as_ref() == [source(b"a")]));
    assert!(!world.available());
    assert_eq!(
        world
            .step(Event::Logins {
                channel: CHANNEL,
                logins: Box::new([
                    Login {
                        name: source(b"a"),
                        state: LoginState::Usable,
                        email: Some(b"first@example.com".as_slice().into())
                    },
                    Login {
                        name: source(b"b"),
                        state: LoginState::Usable,
                        email: Some(b"second@example.com".as_slice().into())
                    },
                ])
            })
            .len(),
        0
    );
    assert!(
        world
            .domain
            .program_logins(CHANNEL)
            .expect("old inventory")
            .iter()
            .all(|row| row.state == LoginState::NotSignedIn)
    );
    assert!(!world.available());
    world.inventory(&[b"a"]);
    assert!(world.available());
}
#[test]
fn partial_foreign_or_duplicate_snapshots_fault_the_link() {
    for names in [&[b"a".as_slice()][..], &[b"a".as_slice(), b"foreign"], &[b"a".as_slice(), b"a"]] {
        let mut world = World::new(&[b"a", b"b"]);
        world.hello(CHANNEL);
        let requests = world.step(Event::Logins {
            channel: CHANNEL,
            logins: names
                .iter()
                .map(|name| Login {
                    name: source(name),
                    state: LoginState::Usable,
                    email: Some(b"you@example.com".as_slice().into()),
                })
                .collect(),
        });
        assert!(matches!(&requests[..], [Request::Refuse { channel: CHANNEL, .. }]));
        assert!(!world.available());
        assert_eq!(world.domain.program_logins(CHANNEL), None);
    }
}
#[test]
fn a_kept_login_no_longer_withholds_a_probe() {
    for state in [
        LoginState::Usable,
        LoginState::SignedInOtherwise(LoginMethod::new(b"api-key").expect("method")),
        LoginState::Failed { reason: SourceFailure::Exited, detail: Box::new([]) },
        LoginState::Failed { reason: SourceFailure::Deadline, detail: Box::new([]) },
    ] {
        let mut world = World::new(&[b"a"]);
        world.hello(CHANNEL);
        world.step(Event::Logins {
            channel: CHANNEL,
            logins: Box::new([Login { name: source(b"a"), state, email: None }]),
        });
        assert!(
            world
                .domain
                .probe(fleet::Kinds::Workers, 1, jig_domain_fleet::Version { charter: 0, revision: 1 }, &[], &[], None)
                .is_some()
        );
        assert!(
            world
                .domain
                .placement_available(fleet::PlacementConstraint { channel: CHANNEL, kind: fleet::HostKind::Worker })
        );
    }
}
#[test]
fn an_unconfigured_program_counts_as_absent() {
    let mut world = World::new(&[b"a"]);
    world.hello(CHANNEL);
    world.step(Event::Logins {
        channel: CHANNEL,
        logins: Box::new([Login {
            name: source(b"a"),
            state: LoginState::Failed { reason: SourceFailure::Unconfigured, detail: Box::new([]) },
            email: None,
        }]),
    });
    assert!(world.available());
}
#[test]
fn an_unawaited_sign_out_faults_the_link() {
    let mut world = World::new(&[b"a"]);
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    assert_eq!(
        world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut }),
        vec![Request::Refuse { channel: CHANNEL, hello: None }]
    );
    assert!(!world.available());
}
#[test]
fn a_lost_sign_out_cannot_complete_a_new_channel_call() {
    let mut world = World::new(&[b"a"]);
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    assert!(matches!(
        &world.step(Event::SignOut { to: ReplyTo::new(Token::new(1)), channel: CHANNEL, name: source(b"a") })[..],
        [Request::SignOut { .. }]
    ));
    assert!(matches!(&world.step(Event::Lost { channel: CHANNEL })[..], [Request::SignedOut { result: None, .. }]));
    assert_eq!(world.step(Event::Lost { channel: CHANNEL }).len(), 0);
    let replacement = Token::new(202);
    assert!(matches!(&world.hello(replacement)[..], [Request::Sources { .. }]));
    assert!(!world.available());
    world.step(Event::SignOut { to: ReplyTo::new(Token::new(2)), channel: replacement, name: source(b"a") });
    assert_eq!(
        world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut }).len(),
        0
    );
    let ended =
        world.step(Event::SignedOut { channel: replacement, name: source(b"a"), result: SignOutResult::SignedOut });
    let Some(Request::SignedOut { to, result: Some(SignOutResult::SignedOut), .. }) = ended.into_iter().next() else {
        panic!("sign-out completion")
    };
    assert_eq!(to.into_token(), Token::new(2));
}

fn worker(number: u32) -> Worker {
    configured().domain.configured_worker(number).expect("configured fixture worker")
}
fn configured() -> World {
    World::new(&[b"a"])
}

#[test]
fn already_offline_members_are_not_confirmed_signed_out() {
    let mut world = configured();
    assert_eq!(
        world.step(Event::SignOutProgram { source: 7, name: source(b"a") }),
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::NotInContact },
            Request::ProgramSignedOut { source: 7, worker: worker(1), result: fleet::ProgramResult::NotInContact },
        ]
    );
}
#[test]
fn loss_ends_the_configured_members_operation_once() {
    let mut world = configured();
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    world.step(Event::SignOutProgram { source: 7, name: source(b"a") });
    assert_eq!(
        world.step(Event::Lost { channel: CHANNEL }),
        vec![Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::Lost },]
    );
    assert_eq!(world.step(Event::Lost { channel: CHANNEL }).len(), 0);
}
#[test]
fn reconnect_cleanup_is_separate_from_the_original_answer() {
    let mut world = configured();
    world.step(Event::CleanupPrograms { names: Box::new([source(b"a")]) });
    world.hello(CHANNEL);
    assert_eq!(
        world.step(Event::Logins {
            channel: CHANNEL,
            logins: Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None },])
        }),
        vec![Request::SignOut { channel: CHANNEL, name: source(b"a") }]
    );
    let answer =
        world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut });
    assert_eq!(answer.len(), 0);
    assert!(!world.available());
    world.inventory(&[b"a"]);
    assert!(world.available());
}
#[test]
fn a_failed_cleanup_is_not_retried_by_periodic_inventory() {
    let mut world = configured();
    world.step(Event::CleanupPrograms { names: Box::new([source(b"a")]) });
    world.hello(CHANNEL);
    let rows = Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None }]);
    world.step(Event::Logins { channel: CHANNEL, logins: rows.clone() });
    world.step(Event::SignedOut {
        channel: CHANNEL,
        name: source(b"a"),
        result: SignOutResult::Failed { reason: SourceFailure::Exited, detail: b"failed".as_slice().into() },
    });
    assert_eq!(world.step(Event::Logins { channel: CHANNEL, logins: rows }).len(), 0);
}
#[test]
fn a_check_waits_until_its_source_list_has_been_sent() {
    let mut world = configured();
    world.hello(CHANNEL);
    world.step(Event::Sources { sources: Box::new([source(b"a"), source(b"b")]) });
    assert_eq!(world.step(Event::CheckProgram { name: source(b"b") }).len(), 0);
    world.inventory(&[b"a"]);
    fleet::resume(&mut world.domain, &world.env, true, &mut world.out);
    let mut requests = Vec::new();
    while let Some(request) = world.out.pop() {
        requests.push(request);
    }
    assert!(requests.iter().any(|request| matches!(request,
        Request::Check { channel: CHANNEL, name } if *name == source(b"b"))));
}

#[test]
fn a_hello_refuses_an_unconfigured_position() {
    let mut world = configured();
    let rows = world.hello_at(CHANNEL, 2);
    assert!(matches!(rows.as_slice(), [Request::Refuse { channel: CHANNEL, .. }]));
    assert_eq!(world.domain.workers(), 0);
    assert_eq!(
        world.domain.hello_refusals().get(0).expect("position refusal").why,
        fleet::HelloRefusal::Position { worker: 2 }
    );
}
#[test]
fn a_hello_refuses_an_occupied_position() {
    let mut world = configured();
    world.hello(CHANNEL);
    let other = Token::new(102);
    assert!(matches!(world.hello(other).as_slice(), [Request::Refuse { channel, .. }] if *channel == other));
    assert_eq!(world.domain.workers(), 1);
    assert_eq!(
        world.domain.hello_refusals().get(0).expect("position refusal").why,
        fleet::HelloRefusal::Position { worker: 0 }
    );
}
#[test]
fn fan_out_reaches_distinct_configured_positions() {
    let mut world = configured();
    world.hello(CHANNEL);
    let other = Token::new(102);
    world.hello_at(other, 1);
    world.inventory(&[b"a"]);
    world.step(Event::Logins {
        channel: other,
        logins: Box::new([Login { name: source(b"a"), state: LoginState::NotSignedIn, email: None }]),
    });
    let rows = world.step(Event::SignOutProgram { source: 7, name: source(b"a") });
    assert_eq!(
        rows,
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::SignOut { channel: CHANNEL, name: source(b"a") },
            Request::SignOut { channel: other, name: source(b"a") }
        ]
    );
}

#[test]
fn a_holder_sign_out_joins_pending_cleanup() {
    let mut world = configured();
    world.step(Event::CleanupPrograms { names: Box::new([source(b"a")]) });
    world.hello(CHANNEL);
    world.step(Event::Logins {
        channel: CHANNEL,
        logins: Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None }]),
    });
    let started = world.step(Event::SignOutProgram { source: 7, name: source(b"a") });
    assert_eq!(
        started,
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::ProgramSignedOut { source: 7, worker: worker(1), result: fleet::ProgramResult::NotInContact }
        ]
    );
    assert_eq!(
        world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut }),
        vec![Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::SignedOut }]
    );
}
#[test]
fn a_holder_sign_out_shares_a_direct_terminal() {
    let mut world = configured();
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    let reply = Token::new(41);
    world.step(Event::SignOut { to: ReplyTo::new(reply), channel: CHANNEL, name: source(b"a") });
    let started = world.step(Event::SignOutProgram { source: 7, name: source(b"a") });
    assert_eq!(
        started,
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::ProgramSignedOut { source: 7, worker: worker(1), result: fleet::ProgramResult::NotInContact }
        ]
    );
    let ended = world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut });
    let mut ended = ended.into_iter();
    let Some(Request::SignedOut { to, result, .. }) = ended.next() else { panic!("direct terminal") };
    assert_eq!(to.into_token(), reply);
    assert_eq!(result, Some(SignOutResult::SignedOut));
    assert_eq!(
        ended.collect::<Vec<_>>(),
        vec![Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::SignedOut }]
    );
}
#[test]
fn channel_loss_answers_both_attached_replies() {
    let mut world = configured();
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    let reply = Token::new(41);
    world.step(Event::SignOut { to: ReplyTo::new(reply), channel: CHANNEL, name: source(b"a") });
    world.step(Event::SignOutProgram { source: 7, name: source(b"a") });
    let mut ended = world.step(Event::Lost { channel: CHANNEL }).into_iter();
    let Some(Request::SignedOut { to, result, .. }) = ended.next() else { panic!("direct terminal") };
    assert_eq!(to.into_token(), reply);
    assert_eq!(result, None);
    assert_eq!(
        ended.collect::<Vec<_>>(),
        vec![Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::Lost }]
    );
}

#[test]
fn joined_calls_fit_the_loss_output_bound() {
    const NAMES: [&[u8]; 2] = [b"a", b"b"];
    let limits = fleet::Limits {
        configured_workers: 2,
        workers: 1,
        slots: 1,
        attempts: 1,
        grants: 0,
        program_sources: u32::try_from(NAMES.len()).expect("source count"),
        ..jig_fleet_world::LIMITS
    };
    let mut world = World::under(&NAMES, limits);
    world.hello(CHANNEL);
    world.inventory(&NAMES);
    for (index, name) in NAMES.iter().enumerate() {
        world.step(Event::SignOut {
            to: ReplyTo::new(Token::new(u64::try_from(index).expect("reply token"))),
            channel: CHANNEL,
            name: source(name),
        });
    }
    for (index, name) in NAMES.iter().enumerate() {
        world.step(Event::SignOutProgram { source: u32::try_from(index).expect("source number"), name: source(name) });
    }
    let rows = world.step(Event::Lost { channel: CHANNEL });
    assert_eq!(rows.len(), NAMES.len() * 2);
    assert!(rows.iter().all(|row| matches!(
        row,
        Request::SignedOut { result: None, .. } | Request::ProgramSignedOut { result: fleet::ProgramResult::Lost, .. }
    )));
}

#[test]
fn a_second_holder_attachment_receives_a_failure() {
    let mut world = configured();
    world.hello(CHANNEL);
    world.inventory(&[b"a"]);
    world.step(Event::SignOutProgram { source: 3, name: source(b"a") });
    assert_eq!(
        world.step(Event::SignOutProgram { source: 7, name: source(b"a") }),
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::Failed },
            Request::ProgramSignedOut { source: 7, worker: worker(1), result: fleet::ProgramResult::NotInContact }
        ]
    );
    assert_eq!(
        world.step(Event::SignedOut { channel: CHANNEL, name: source(b"a"), result: SignOutResult::SignedOut }),
        vec![Request::ProgramSignedOut { source: 3, worker: worker(0), result: fleet::ProgramResult::SignedOut }]
    );
}

#[test]
fn a_full_pending_map_answers_the_holder_failed() {
    let mut world = World::new(&[b"a", b"b"]);
    world.hello(CHANNEL);
    world.inventory(&[b"a", b"b"]);
    for (index, name) in [b"a", b"b"].iter().enumerate() {
        world.step(Event::SignOut {
            to: ReplyTo::new(Token::new(u64::try_from(index).expect("reply number"))),
            channel: CHANNEL,
            name: source(*name),
        });
    }
    world.step(Event::Sources { sources: Box::new([source(b"c")]) });
    assert_eq!(
        world.step(Event::SignOutProgram { source: 7, name: source(b"c") }),
        vec![
            Request::ProgramTargets { source: 7, workers: Box::new([worker(0), worker(1)]) },
            Request::ProgramSignedOut { source: 7, worker: worker(0), result: fleet::ProgramResult::Failed },
            Request::ProgramSignedOut { source: 7, worker: worker(1), result: fleet::ProgramResult::NotInContact }
        ]
    );
}

#[test]
fn an_unconstrained_choice_avoids_kept_logins() {
    let mut world = World::new(&[b"a"]);
    world.hello(CHANNEL);
    world.step(Event::Logins {
        channel: CHANNEL,
        logins: Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None }]),
    });
    assert_eq!(
        world.domain.free_kind(fleet::Kinds::Workers, 1, jig_domain_fleet::Version { charter: 0, revision: 1 }),
        None
    );
}

#[test]
fn a_held_retired_name_still_withholds_its_host() {
    let mut world = World::new(&[b"a"]);
    world.hello(CHANNEL);
    world.step(Event::Logins {
        channel: CHANNEL,
        logins: Box::new([Login { name: source(b"a"), state: LoginState::Usable, email: None }]),
    });
    world.step(Event::Sources { sources: Box::new([]) });
    world.inventory(&[]);
    assert!(
        world
            .domain
            .probe(fleet::Kinds::Workers, 1, jig_domain_fleet::Version { charter: 0, revision: 1 }, &[], &[], None)
            .is_none()
    );
}

#[test]
fn login_text_bounds_are_checked_before_keeping_the_inventory() {
    const DETAIL_BYTES: usize = 16; // A tiny host detail bound, checked on both sides.
    for (state, email, valid) in [
        (LoginState::Usable, None, true),
        (LoginState::NotSignedIn, Some(b"you@example.com".as_slice().into()), true),
        (
            LoginState::SignedInOtherwise(LoginMethod::new(b"api-key").expect("method")),
            Some(b"you@example.com".as_slice().into()),
            true,
        ),
        (
            LoginState::Failed { reason: SourceFailure::Exited, detail: Box::new([]) },
            Some(b"you@example.com".as_slice().into()),
            true,
        ),
        (LoginState::Usable, Some(b"you@example.com".as_slice().into()), true),
        (LoginState::Usable, Some(Box::from([b'e'; EMAIL_BYTES])), true),
        (LoginState::Usable, Some(Box::from([b'e'; EMAIL_BYTES + 1])), false),
        (LoginState::Failed { reason: SourceFailure::Exited, detail: Box::from([b'e'; DETAIL_BYTES]) }, None, true),
        (
            LoginState::Failed { reason: SourceFailure::Exited, detail: Box::from([b'e'; DETAIL_BYTES + 1]) },
            None,
            false,
        ),
    ] {
        let mut world = World::under(
            &[b"a", b"b"],
            fleet::Limits {
                source_detail_bytes: u32::try_from(DETAIL_BYTES).expect("tiny detail bound"),
                program_sources: 2,
                ..jig_fleet_world::LIMITS
            },
        );
        world.hello(CHANNEL);
        let row = Login { name: source(b"a"), state, email };
        let other = Login { name: source(b"b"), ..row.clone() };
        let requests = world.step(Event::Logins { channel: CHANNEL, logins: Box::new([row.clone(), other.clone()]) });
        if valid {
            let expected = match &row.email {
                Some(email) if row.state == LoginState::Usable => [b"a", b"b"]
                    .iter()
                    .map(|name| Request::ProgramEmail { name: name.as_slice().into(), email: email.clone() })
                    .collect(),
                Some(_) | None => vec![],
            };
            assert_eq!(requests, expected);
            assert_eq!(world.domain.program_logins(CHANNEL), Some([row.clone(), other.clone()].as_slice()));
            assert_eq!(world.step(Event::Logins { channel: CHANNEL, logins: Box::new([row, other]) }), expected);
        } else {
            assert_eq!(requests, vec![Request::Refuse { channel: CHANNEL, hello: None }]);
            assert_eq!(world.domain.program_logins(CHANNEL), None);
        }
    }
}
