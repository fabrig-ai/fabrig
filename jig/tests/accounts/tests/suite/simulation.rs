use jig_accounts_world::{ANALYST, World};
use jig_domain_accounts::{
    Event, Failure, FromComponent, Held, Kind, Place, Request, State, Stored, ToComponent, Turned, Unread,
};
use jig_domain_link::{Form, Grant, Scheme};
use skein_lib::{Duration, Time, Wall};
fn granted() -> World {
    let mut world = World::wanting(&[ANALYST]);
    assert_eq!(
        world.step(Event::Component(FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: ANALYST,
            generation: 4,
            valid: Duration::from_secs(100)
        })),
        vec![Request::Granted {
            grant: Grant {
                form: Form::Credential(Scheme::Bearer),
                account: ANALYST,
                generation: 4,
                valid: Duration::from_secs(100)
            }
        }]
    );
    world
}
fn failed(world: &mut World, failure: Failure) -> Vec<Request> {
    world.step(Event::Component(FromComponent::Failed { account: ANALYST, failure }))
}
fn want() -> Request {
    Request::Component(ToComponent::Want { account: ANALYST })
}
fn at(seconds: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(seconds))
}
/// The analyst's source's record, saved in the step that changes its hold.
fn kept(held: Option<Held>) -> Request {
    let record = Stored::Source {
        account: 1_000 + ANALYST,
        number: ANALYST,
        place: 0,
        kind: Kind::SignIn,
        name: Box::new([]),
        held,
    };
    Request::Save { record }
}
/// Limited until a reset, on the world's wall clock, which starts at its epoch.
fn until(seconds: u64) -> Held {
    Held::Limited { reset: Some(Wall::from_nanos(seconds * 1_000_000_000)) }
}
#[test]
fn every_restored_source_is_named_before_it_is_wanted() {
    let mut world = World::with_start(
        jig_accounts_world::LIMITS,
        jig_accounts_world::providers(vec![jig_accounts_world::provider(1, true, false)]),
        &jig_accounts_world::source_rows(&[ANALYST, 8]),
    );
    let outputs = world.step(Event::Want);
    assert_eq!(
        outputs,
        vec![
            Request::Save { record: Stored::Next { number: 1_009 } },
            Request::Signing(jig_domain_accounts::Signing::Restore {
                source: ANALYST,
                provider: 1,
                kind: Kind::SignIn
            }),
            Request::Signing(jig_domain_accounts::Signing::Restore { source: 8, provider: 1, kind: Kind::SignIn }),
            Request::Signing(jig_domain_accounts::Signing::Restored),
            want(),
            Request::Component(ToComponent::Want { account: 8 }),
        ]
    );
    assert_eq!(world.step(Event::Want), vec![]);
}
#[test]
fn a_grant_is_usable_until_its_token_lapses() {
    let mut world = granted();
    assert!(world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.fire_at(99), vec![]);
    assert!(world.domain.grant(1_000 + ANALYST, world.now).is_some());
    assert_eq!(world.fire_at(100), vec![]);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert!(world.domain.grant(1_000 + ANALYST, world.now).is_none());
}
#[test]
fn later_asks_again_after_the_drivers_delay() {
    let mut world = granted();
    assert_eq!(failed(&mut world, Failure::Later { after: Some(Duration::from_secs(12)) }), vec![]);
    assert_eq!(world.views()[0].state, State::Later { until: deadline(12) });
    assert_eq!(world.fire_at(11), vec![]);
    assert_eq!(world.fire_at(12), vec![want()]);
}
#[test]
fn later_without_a_delay_waits_the_childs_backoff() {
    let mut world = granted();
    failed(&mut world, Failure::Later { after: None });
    assert_eq!(world.fire_at(1), vec![]);
    assert_eq!(world.fire_at(2), vec![want()]);
    failed(&mut world, Failure::Later { after: None });
    assert_eq!(world.fire_at(5), vec![]);
    assert_eq!(world.fire_at(6), vec![want()]);
}
#[test]
fn sign_in_again_is_unusable_and_asked_again_at_the_retry_interval() {
    let mut world = granted();
    assert_eq!(failed(&mut world, Failure::SignInAgain), vec![]);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.views()[0].state, State::NeedsSignIn);
    assert_eq!(world.fire_at(29), vec![]);
    assert_eq!(world.fire_at(30), vec![want()]);
}
#[test]
fn misconfigured_is_never_asked_again() {
    let mut world = granted();
    failed(&mut world, Failure::Misconfigured);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.views()[0].state, State::Misconfigured);
    assert_eq!(world.fire_at(1000), vec![]);
    assert_eq!(world.domain.next_deadline(), None);
}
#[test]
fn unloaded_says_where_and_why_and_is_asked_again() {
    let mut world = granted();
    failed(&mut world, Failure::Unloaded { at: Place::File, why: Unread::Refused });
    assert_eq!(world.views()[0].state, State::Unloaded { at: Place::File, why: Unread::Refused });
    assert!(world.views()[0].attention);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.fire_at(29), vec![]);
    assert_eq!(world.fire_at(30), vec![want()]);
}
#[test]
fn expiring_stays_usable_and_says_a_newer_record_is_needed() {
    let mut world = granted();
    assert_eq!(world.step(Event::Component(FromComponent::Expiring { account: ANALYST, generation: 4 })), vec![]);
    assert!(world.domain.usable(1_000 + ANALYST));
    assert!(world.views()[0].expiring && world.views()[0].attention);
    world.fire_at(100);
    assert!(!world.domain.usable(1_000 + ANALYST));
}
#[test]
fn the_first_unauthorized_of_a_generation_renews_and_the_second_needs_sign_in() {
    let mut world = granted();
    let before = world.views();
    assert_eq!(
        world.step(Event::Unauthorized { account: ANALYST, generation: 4 }),
        vec![Request::Component(ToComponent::Rejected { account: ANALYST, generation: 4 })]
    );
    assert_eq!(world.views(), before);
    assert_eq!(world.step(Event::Unauthorized { account: ANALYST, generation: 4 }), vec![]);
    assert_eq!(world.views()[0].state, State::NeedsSignIn);
    assert!(world.views()[0].attention);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.domain.next_deadline(), None);
}
#[test]
fn an_unauthorized_key_is_refused_at_once_and_a_program_logins_notice_is_ignored() {
    use jig_accounts_world::{ALICE, LIMITS, PROVIDER, account, program, provider, providers, source};
    for (row, kind, held) in
        [(source(5, 7, 0, Kind::Key), Kind::Key, Some(Held::Refused)), (program(5, 7, 0, b"prog"), Kind::Program, None)]
    {
        let mut world = World::with_start(
            LIMITS,
            providers(vec![provider(PROVIDER, true, true)]),
            &[account(5, PROVIDER, ALICE, b"alice"), row],
        );
        world.step(Event::Want);
        let out = world.step(Event::Unauthorized { account: 7, generation: 3 });
        let name: Box<[u8]> = if kind == Kind::Program { b"prog".as_slice().into() } else { Box::new([]) };
        let record = Stored::Source { account: 5, number: 7, place: 0, kind, name, held };
        assert_eq!(out.contains(&Request::Save { record }), held.is_some(), "{kind:?}: {out:?}");
    }
}
#[test]
fn an_unauthorized_generation_already_renewed_asks_nothing() {
    let mut world = granted();
    world.step(Event::Unauthorized { account: ANALYST, generation: 4 });
    world.step(Event::Component(FromComponent::Granted {
        form: Form::Credential(Scheme::Bearer),
        account: ANALYST,
        generation: 5,
        valid: Duration::from_secs(100),
    }));
    assert_eq!(world.step(Event::Unauthorized { account: ANALYST, generation: 4 }), vec![]);
    assert!(world.domain.usable(1_000 + ANALYST));
}
#[test]
fn a_limit_with_a_reset_ends_at_it_and_asks_nothing() {
    let mut world = granted();
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(at(30)) }), vec![kept(Some(until(30)))]);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.views()[0].state, State::Limited { until: Some(deadline(30)) });
    assert!(world.views()[0].attention);
    assert_eq!(world.fire_at(29), vec![]);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.fire_at(30), vec![kept(None)], "the lifted limit is saved");
    assert!(world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.views()[0].state, State::Granted);
    assert!(!world.views()[0].attention);
}
#[test]
fn a_limit_without_a_reset_holds_until_resumed() {
    let mut world = granted();
    let held = Some(Held::Limited { reset: None });
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: None }), vec![kept(held)]);
    assert_eq!(world.views()[0].state, State::Limited { until: None });
    assert!(world.views()[0].attention);
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(at(10)) }), vec![], "a hold unchanged");
    assert_eq!(world.fire_at(10), vec![]);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(
        world.step(Event::Change {
            request: skein_lib::Token::new(0),
            holder: jig_domain_accounts::Holder::Deployment,
            change: jig_domain_accounts::Change::Resume { source: ANALYST }
        }),
        vec![
            kept(None),
            Request::Answer { request: skein_lib::Token::new(0), answer: jig_domain_accounts::Answer::Done }
        ]
    );
    assert!(world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.views()[0].state, State::Granted);
}
#[test]
fn a_refused_account_holds_and_asks_nothing() {
    let mut world = granted();
    let refused = Event::Refused {
        account: ANALYST,
        code: b"permission_error".as_slice().into(),
        reason: b"no plan".as_slice().into(),
    };
    assert_eq!(world.step(refused), vec![kept(Some(Held::Refused))]);
    assert_eq!(world.views()[0].state, State::Refused);
    assert!(world.views()[0].attention);
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(
        world.step(Event::Change {
            request: skein_lib::Token::new(0),
            holder: jig_domain_accounts::Holder::Deployment,
            change: jig_domain_accounts::Change::Resume { source: ANALYST }
        }),
        vec![Request::Answer {
            request: skein_lib::Token::new(0),
            answer: jig_domain_accounts::Answer::Refused { refusal: jig_domain_accounts::Refusal::NotLimited }
        }]
    );
    assert_eq!(world.fire_at(1000), vec![]);
    assert_eq!(world.views()[0].state, State::Refused);
}
#[test]
fn a_failed_runs_limited_account_marks_it_limited() {
    let mut world = granted();
    let failed = Event::RunFailed { account: ANALYST, turned: Turned::Limited { reset: Some(at(12)) } };
    assert_eq!(world.step(failed), vec![kept(Some(until(12)))]);
    assert_eq!(world.views()[0].state, State::Limited { until: Some(deadline(12)) });
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.fire_at(12), vec![kept(None)]);
    assert!(world.domain.usable(1_000 + ANALYST));
}
#[test]
fn close_releases_every_account_and_ends_on_closed() {
    let mut world = World::wanting(&[ANALYST, 8]);
    assert_eq!(
        world.step(Event::Close),
        vec![
            Request::Component(ToComponent::Release { account: ANALYST }),
            Request::Component(ToComponent::Release { account: 8 }),
            Request::Component(ToComponent::Close)
        ]
    );
    assert!(world.domain.waiting());
    assert_eq!(world.domain.next_deadline(), None);
    assert_eq!(world.step(Event::Component(FromComponent::Closed)), vec![Request::Closed]);
    assert!(!world.domain.waiting());
    assert_eq!(world.domain.accounts(), 0);
    assert_eq!(world.fire_at(100), vec![]);
}

fn credential(generation: u64) -> Event {
    Event::Credential { number: 7, generation, valid: Duration::from_secs(100) }
}
fn credential_world() -> World {
    let mut world = World::default();
    world.step(credential(1));
    world
}
#[test]
fn a_credential_is_usable_while_its_generation_is_valid() {
    let mut world = credential_world();
    world.fire_at(99);
    assert!(world.domain.credential_usable(7, world.now));
    world.fire_at(100);
    assert!(!world.domain.credential_usable(7, world.now));
}
#[test]
fn a_credentials_new_generation_is_granted_on() {
    let mut world = credential_world();
    assert_eq!(
        world.step(credential(2)),
        vec![Request::Granted {
            grant: Grant { form: Form::Application, account: 7, generation: 2, valid: Duration::from_secs(100) }
        }]
    );
}

#[test]
fn a_sign_in_sources_grant_carries_the_form_its_component_announced() {
    for form in [Form::Credential(Scheme::Bearer), Form::Credential(Scheme::Key)] {
        let mut world = World::wanting(&[ANALYST]);
        for generation in [4, 5] {
            let grant = Grant { form, account: ANALYST, generation, valid: Duration::from_secs(100) };
            assert_eq!(
                world.step(Event::Component(FromComponent::Granted {
                    account: ANALYST,
                    generation,
                    valid: grant.valid,
                    form,
                })),
                vec![Request::Granted { grant }]
            );
            assert_eq!(world.domain.grant(1_000 + ANALYST, world.now), Some(grant));
        }
    }
}

#[test]
fn a_component_grant_in_the_application_form_is_ignored() {
    let mut world = World::wanting(&[ANALYST]);
    assert_eq!(
        world
            .step(Event::Component(FromComponent::Granted {
                account: ANALYST,
                generation: 4,
                valid: Duration::from_secs(100),
                form: Form::Application,
            }))
            .len(),
        0
    );
    assert!(!world.domain.usable(1_000 + ANALYST));
    assert_eq!(world.domain.grant(1_000 + ANALYST, world.now), None);
    assert_eq!(world.views()[0].state, State::Asking);
}

/// The literal pair expected while these fixtures' two clocks start together.
fn deadline(seconds: u64) -> jig_domain_accounts::Deadline {
    jig_domain_accounts::Deadline { at: at(seconds), wall: Wall::from_nanos(seconds * 1_000_000_000) }
}
fn source_deadline(world: &World) -> Option<jig_domain_accounts::Deadline> {
    let fact = world.domain.source(ANALYST).expect("analyst source");
    let State::Limited { until } = fact.state else { panic!("limited source: {fact:?}") };
    assert_eq!(fact.spent_until, until);
    until
}

#[test]
fn limit_merge_keeps_the_old_pair_on_ties() {
    let mut world = granted();
    world.now = at(10);
    world.wall = Wall::from_nanos(100_000_000_000);
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(at(30)) }), vec![kept(Some(until(120)))]);
    let old = jig_domain_accounts::Deadline { at: at(30), wall: Wall::from_nanos(120_000_000_000) };
    world.now = at(12);
    world.wall = Wall::from_nanos(1_000_000_000_000);
    for reset in [at(20), at(30)] {
        assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(reset) }).len(), 0);
        assert_eq!(source_deadline(&world), Some(old));
        assert_eq!(world.domain.next_deadline(), Some(old.at));
    }
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(at(40)) }), vec![kept(Some(until(1_028)))]);
    let later = jig_domain_accounts::Deadline { at: at(40), wall: Wall::from_nanos(1_028_000_000_000) };
    assert_eq!(source_deadline(&world), Some(later));
    assert_eq!(world.domain.next_deadline(), Some(later.at));
    assert_eq!(world.fire_at(39).len(), 0);
    assert_eq!(source_deadline(&world), Some(later));
    assert_eq!(world.fire_at(40), vec![kept(None)]);
    assert_eq!(world.domain.source(ANALYST).expect("unlimited source").state, State::Granted);
}

#[test]
fn no_reset_overrides_a_timed_limit_until_resume() {
    let mut world = granted();
    world.step(Event::Limited { account: ANALYST, reset: Some(at(30)) });
    world.wall = Wall::from_nanos(1_000_000_000_000);
    assert_eq!(
        world.step(Event::Limited { account: ANALYST, reset: None }),
        vec![kept(Some(Held::Limited { reset: None }))]
    );
    assert_eq!(source_deadline(&world), None);
    assert_eq!(world.step(Event::Limited { account: ANALYST, reset: Some(at(40)) }).len(), 0);
    assert_eq!(world.fire_at(40).len(), 0);
    assert_eq!(source_deadline(&world), None);
    world.step(Event::Change {
        request: skein_lib::Token::new(0),
        holder: jig_domain_accounts::Holder::Deployment,
        change: jig_domain_accounts::Change::Resume { source: ANALYST },
    });
    assert_eq!(world.domain.source(ANALYST).expect("resumed source").state, State::Granted);
}

#[test]
fn retry_keeps_its_wall_while_its_monotonic_timer_fires() {
    let mut world = granted();
    world.now = at(10);
    world.wall = Wall::from_nanos(100_000_000_000);
    failed(&mut world, Failure::Later { after: Some(Duration::from_secs(20)) });
    let state =
        State::Later { until: jig_domain_accounts::Deadline { at: at(30), wall: Wall::from_nanos(120_000_000_000) } };
    world.now = at(12);
    world.wall = Wall::from_nanos(1_000_000_000_000);
    assert_eq!(world.domain.source(ANALYST).expect("retrying source").state, state);
    assert_eq!(world.domain.next_deadline(), Some(at(30)));
    assert_eq!(world.fire_at(29).len(), 0);
    assert_eq!(world.domain.source(ANALYST).expect("retrying source").state, state);
    assert_eq!(world.fire_at(30), vec![want()]);
    assert_eq!(world.domain.source(ANALYST).expect("asking source").state, State::Asking);
}

#[test]
fn retry_wall_uses_the_actual_armed_monotonic_deadline() {
    for (now, wall, delay, due, reset) in
        [(10, 100, 0, 10, 100), (10, u64::MAX - 5, 20, 30, u64::MAX), (u64::MAX - 10, 100, 20, u64::MAX, 110)]
    {
        let mut world = granted();
        world.now = Time::from_nanos(now);
        world.wall = Wall::from_nanos(wall);
        failed(&mut world, Failure::Later { after: Some(Duration::from_nanos(delay)) });
        let deadline = jig_domain_accounts::Deadline { at: Time::from_nanos(due), wall: Wall::from_nanos(reset) };
        assert_eq!(world.domain.source(ANALYST).expect("retrying source").state, State::Later { until: deadline });
        assert_eq!(world.domain.next_deadline(), Some(deadline.at));
    }
}

#[test]
fn credential_usability_uses_the_supplied_time_without_a_step() {
    let mut world = credential_world();
    world.fire_at(99);
    assert!(world.domain.credential_usable(7, at(99)));
    assert!(!world.domain.credential_usable(7, at(100)));
    assert!(!world.domain.credential_usable(7, at(101)));
    assert_eq!(world.now, at(99));
}
