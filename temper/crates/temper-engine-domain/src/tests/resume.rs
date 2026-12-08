use super::resume_fixture::root;
use crate::{Domain, Event, Limits, Request, StoreInput};
use jig_domain_core::engine::application;
use jig_domain_core::test_access;
use skein_lib::{Env, List, Queue, Time, Wall};

// More than the service's two empty release passes, at one injected instant.
const RESUMES: u32 = 4;
// Initial instant, then an independent change of each injected clock.
const CLOCK_PAIRS: u32 = 3;
const WATCHER: skein_lib::Token = skein_lib::Token::new(30);
const SIGN_IN: u64 = 10;

#[test]
fn released_continuations_are_taken_in_arrival_order_at_the_watermark() {
    let (mut domain, env) = super::budget::turn_root(&super::resume_fixture::limits());
    for turn in 1..=env.limits.watermark {
        let mut decision = crate::decision::Decision::decide(&mut domain.journal, &env.limits.journal);
        decision.write(&env.limits.journal, super::turn(turn, 1)).unwrap();
        crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, true);
    }
    let mut last = 0;
    while let Some(crate::decision::JournalOutput::Commit { number, .. }) =
        crate::commit(&mut domain.journal, &env.limits.journal)
    {
        last = number;
    }
    assert!(crate::limits::backlog(&domain) >= u64::from(env.limits.watermark));

    let mut callbacks = super::released_fleet_callbacks(&mut domain, &env, super::HostCallbacks::TurnAndTerminal);
    let older = callbacks.pop().expect("durable turn acknowledgement");
    crate::try_step(&mut domain, &env, older).expect("admitted continuation is always taken");
    let younger = callbacks.pop().expect("durable terminal acknowledgement");
    crate::try_step(&mut domain, &env, younger).unwrap();
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number: last, fill: 0 })).unwrap();
    assert!(!domain.journal.stopped());
}

#[test]
fn a_resumed_core_load_leaves_once_in_held_order() {
    use crate::{Delivery, StoreRequest, decision};
    use core::engine::{self as api, Peer, party, store};
    use jig_domain_contract::{ops, requests::ApplicationScope};
    use jig_domain_core as core;
    use jig_domain_notes as notes;
    use skein_lib::{ReplyTo, Token};

    const PROJECT: u32 = 1;
    // Temper releases one held delivery per pass; the last pass checks for duplicates.
    const RELEASE_PASSES: u32 = 4;
    let (mut domain, env) = owner_root(root());
    let core_env = crate::limits::environment_core(&env);
    let mut removal = Queue::uncapped();
    api::step(
        &mut domain.engine,
        &core_env,
        jig_domain_core::Event::Party(party::In::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { sign_in: SIGN_IN, key: [1; 16], reply: ReplyTo::new(Token::new(1)) },
                ApplicationScope::Project(PROJECT),
                ops::Op::RemoveProject { grace: None },
            )),
            carrying: None,
            models: Box::new([]),
        }),
        &mut removal,
    );
    assert!(!test_access::core(&domain.engine).open_project(PROJECT), "the removal closed the project: {removal:?}");
    api::fire(&mut domain.engine, &core_env, core::Timer::Advance, &mut removal);
    let mut load = None;
    for output in removal.into_boxed() {
        if let jig_domain_core::Request::Held(Peer::Store(store::Out::Load {
            load: page,
            range: store::Range::Read(range),
        })) = output
        {
            assert_eq!(range.scope, core::reads::Scope::TaskSummaries);
            assert!(load.replace(page).is_none(), "the removal walks its task records once");
        }
    }
    let load = load.expect("the removal walks its task records");
    let mut full = core_env.with(core_env.limits);
    full.limits.load_slots = 0;
    let mut blocked = Queue::uncapped();
    api::step(
        &mut domain.engine,
        &full,
        jig_domain_core::Event::Store(store::In::Loaded {
            load,
            result: store::Answer::Rows(store::Rows::Read { rows: Box::new([]), next: None }),
        }),
        &mut blocked,
    );
    for output in &blocked {
        if let jig_domain_core::Request::Held(Peer::Store(_)) = output {
            panic!("the notes page waits for load room: {output:?}");
        }
    }

    let mut decision = decision::Decision::decide(&mut domain.journal, &env.limits.journal);
    // The removal's other outputs are setup. Only its resumed notes load is bracketed.
    let mut requests = Queue::uncapped();
    requests
        .push(jig_domain_core::Request::Write(store::Write::Erase(core::Key::Notes(notes::Key::Entry { name: 1 }))));
    requests.push(jig_domain_core::Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 2,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    api::fire(&mut domain.engine, &core_env, core::Timer::Advance, &mut requests);
    requests.push(jig_domain_core::Request::Held(Peer::Application(application::Out::ProjectMade {
        project: 3,
        period: application::FundingPeriod { number: 1, began: Wall::EPOCH, next: None, period_spend: 0 },
    })));
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, true);

    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(StoreRequest::Commit { number, .. })) = out.pop() else {
        panic!("the write commits first")
    };
    assert!(out.is_empty(), "nothing held leaves before the commit is durable");
    crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 }));
    for _ in 0..RELEASE_PASSES {
        crate::release(&mut domain, &env, &mut out);
    }
    let released = out.into_boxed();
    let [
        Request::ToChild(first),
        Request::Store(StoreRequest::Engine(store::Out::Load {
            range: store::Range::Notes(notes::Range::Project { project: PROJECT, after: None }),
            ..
        })),
        Request::ToChild(last),
    ] = released.as_ref()
    else {
        panic!("one held load at its place: {released:?}");
    };
    assert_eq!(temper_engine_domain_boundary::released_delivery(first), &Delivery::ProjectMade { project: 2 });
    assert_eq!(temper_engine_domain_boundary::released_delivery(last), &Delivery::ProjectMade { project: 3 });
}

#[test]
fn every_public_mutating_entry_advances_the_root_revision() {
    let (mut domain, env) = root();
    let mut out = Queue::uncapped();
    let mut revisions = List::with_capacity(9);
    revisions.push(domain.revision()).unwrap();
    crate::step(&mut domain, &env, Event::Resume);
    revisions.push(domain.revision()).unwrap();
    crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    revisions.push(domain.revision()).unwrap();
    crate::fire(&mut domain, &env);
    revisions.push(domain.revision()).unwrap();
    crate::release(&mut domain, &env, &mut out);
    revisions.push(domain.revision()).unwrap();
    domain.connection_limits(1, 1);
    revisions.push(domain.revision()).unwrap();
    domain.drain_facts();
    revisions.push(domain.revision()).unwrap();
    assert!(domain.pop_fact().is_none());
    revisions.push(domain.revision()).unwrap();
    domain.reclaim();
    revisions.push(domain.revision()).unwrap();
    for pair in revisions.as_slice().windows(2) {
        assert!(pair[1] > pair[0], "even empty mutations invalidate a settled owner");
    }
    assert!(out.is_empty());
}

#[test]
fn empty_release_and_resume_probes_allocate_nothing() {
    use skein_world::domain::heap::Meter;

    let (mut domain, env) = root();
    let mut out = Queue::uncapped();
    let meter = Meter::new();
    meter.start();
    for _ in 0..RESUMES {
        crate::release(&mut domain, &env, &mut out);
        crate::try_step(&mut domain, &env, Event::Resume).unwrap();
        crate::release(&mut domain, &env, &mut out);
    }
    let measured = meter.end();
    assert!(out.is_empty());
    assert_eq!((measured.held(), measured.peak()), (0, 0));
}

fn resume(domain: &mut Domain, env: &Env<Limits>) {
    for _ in 0..RESUMES {
        crate::try_step(domain, env, Event::Resume).unwrap();
    }
}

#[test]
fn settled_resumes_skip_all_empty_decisions_across_clock_pairs() {
    let (mut domain, mut env) = root();
    let mut out = Queue::uncapped();
    let mut counts = List::with_capacity(CLOCK_PAIRS);
    for (now, wall) in [(0, 0), (1, 0), (1, 1)] {
        env.now = Time::from_nanos(now);
        env.wall = Wall::from_nanos(wall);
        resume(&mut domain, &env);
        crate::release(&mut domain, &env, &mut out);
        counts.push(domain.empty_resumes).unwrap();
    }
    assert_eq!(counts.as_slice(), [0, 0, 0]);
    assert!(out.is_empty());
    assert_eq!(domain.deployment().commits, 0);
}

#[test]
fn inputs_fire_and_reclaim_preserve_derived_quiet_readiness() {
    let (mut domain, env) = root();
    resume(&mut domain, &env);
    // An inert input, fire and reclaim must not invent actionable finishing.
    let mut counts = List::with_capacity(3);
    crate::try_step(&mut domain, &env, Event::Party(crate::PartyInput::Unwatch { watcher: skein_lib::Token::new(1) }))
        .unwrap();
    resume(&mut domain, &env);
    counts.push(domain.empty_resumes).unwrap();
    crate::fire(&mut domain, &env);
    resume(&mut domain, &env);
    counts.push(domain.empty_resumes).unwrap();
    domain.reclaim();
    resume(&mut domain, &env);
    counts.push(domain.empty_resumes).unwrap();
    assert_eq!(counts.as_slice(), [0, 0, 0]);
    assert_eq!(domain.deployment().commits, 0);
}

#[test]
fn an_automatic_header_commit_cannot_mark_the_pass_quiet() {
    let (mut domain, env) = root();
    crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Message).unwrap();
    crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    assert_eq!(domain.empty_resumes, 0);
    assert_eq!(domain.settled, None);
    assert_eq!(domain.deployment().commits, 1);
}

#[test]
fn a_commit_completion_preserves_quiet_without_an_empty_pass() {
    let (mut domain, env) = root();
    crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Message).unwrap();
    let number = release_header_commit(&mut domain, &env);
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    resume(&mut domain, &env);
    assert_eq!(domain.empty_resumes, 0);
    assert_eq!(domain.deployment().commits, 1);
}

#[test]
fn a_runtime_commit_updates_the_cores_store_fill() {
    // A nonempty runtime store, in bytes.
    const REPORTED_FILL: u64 = 23;
    let (mut domain, env) = root();
    crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Message).unwrap();
    let number = release_header_commit(&mut domain, &env);
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: REPORTED_FILL })).unwrap();
    assert_eq!(test_access::core(&domain.engine).store.fill(), REPORTED_FILL);
}

fn release_header_commit(domain: &mut Domain, env: &Env<Limits>) -> u64 {
    resume(domain, env);
    let mut out = Queue::uncapped();
    crate::release(domain, env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else { panic!("header commit") };
    number
}

#[test]
fn released_callbacks_and_restart_preserve_derived_quiet_readiness() {
    let (mut domain, env) = super::budget::turn_root(&super::resume_fixture::limits());
    super::resume_fixture::settle_runtime(&mut domain, &env);
    resume(&mut domain, &env);
    let mut callbacks = super::released_fleet_callbacks(&mut domain, &env, super::HostCallbacks::Terminal);
    let released = callbacks.pop().expect("durable terminal acknowledgement");
    // The terminal's attempt has gone by release. A stale acknowledgement
    // has no slot to free and must not make an idle engine resume work.
    let mut out = Queue::uncapped();
    jig_domain_fleet::step(
        &mut test_access::core_mut(&mut domain.engine).fleet,
        &env.with(env.limits.fleet),
        jig_domain_fleet::Event::Interrupt { run: skein_lib::Token::new(1), attempt: skein_lib::Token::new(1) },
        &mut out,
    );
    assert!(out.is_empty(), "retiring the handed attempt sends nothing to the host");
    let mut pending = Queue::uncapped();
    jig_domain_core::engine::fire(
        &mut domain.engine,
        &crate::limits::environment_core(&env),
        jig_domain_core::Timer::Advance,
        &mut pending,
    );
    assert!(pending.is_empty(), "the fixture has no next placement");
    crate::try_step(&mut domain, &env, released).unwrap();
    resume(&mut domain, &env);
    let after_callback = domain.empty_resumes;
    crate::try_step(&mut domain, &env, Event::Restart { pending: false }).unwrap();
    resume(&mut domain, &env);
    assert_eq!((after_callback, domain.empty_resumes), (0, 0));
}

#[test]
fn finishing_frees_retained_text_without_any_watcher() {
    let (mut domain, env) = root();
    let run = skein_lib::Token::new(1);
    let mut out = Queue::with_capacity(1);
    jig_domain_views::step(
        &mut test_access::core_mut(&mut domain.engine).views,
        &env.with(crate::VIEWS),
        jig_domain_views::Event::Text {
            run,
            turn: jig_domain_views::TurnName { attempt: 1, turn: 1, retry: 0 },
            offset: 0,
            text: b"provisional".as_slice().into(),
            call: None,
        },
        &mut out,
    );
    let retained = test_access::core(&domain.engine).views.retained_runs().len();
    resume(&mut domain, &env);
    assert_eq!(
        (retained, test_access::core(&domain.engine).views.retained_runs().len(), domain.empty_resumes),
        (1, 0, 1)
    );
    assert!(out.is_empty());
}

fn watched_root() -> (Domain, Env<Limits>) {
    watch_root(root())
}

fn owner_root((mut domain, env): (Domain, Env<Limits>)) -> (Domain, Env<Limits>) {
    use jig_domain_people as people;
    let mut out = Queue::uncapped();
    crate::tests::restore_people(
        &mut domain,
        &env,
        [
            people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: b"owner".as_slice().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn { number: SIGN_IN, person: 1, expires: Wall::from_nanos(100) },
            people::Stored::Roles {
                project: 1,
                holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
            },
        ],
        Some(&mut out),
    );
    (domain, env)
}

fn watch_root(fixture: (Domain, Env<Limits>)) -> (Domain, Env<Limits>) {
    let (mut domain, env) = owner_root(fixture);
    crate::try_step(
        &mut domain,
        &env,
        Event::Party(crate::PartyInput::Watch {
            watcher: WATCHER,
            sign_in: SIGN_IN,
            subject: jig_domain_core::documents::Watched::Frame,
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        }),
    )
    .unwrap();
    let mut released = Queue::uncapped();
    crate::release(&mut domain, &env, &mut released);
    crate::release(&mut domain, &env, &mut released);
    crate::try_step(&mut domain, &env, Event::Party(crate::PartyInput::Delivered { watcher: WATCHER })).unwrap();
    resume(&mut domain, &env);
    (domain, env)
}

fn open_projection_period(domain: &mut Domain, env: &Env<Limits>, decision: &mut crate::Decision) {
    let outputs = crate::engine::step(
        &mut domain.engine,
        env,
        jig_domain_core::Event::Application(application::In::Period { project: 1, period: 1, budget: 100, next: None }),
    );
    crate::tests::route_requests_for_test(domain, env, decision, outputs);
}

fn watched_goal(words: &[u8]) -> (Domain, Env<Limits>, crate::Decision, u64) {
    use jig_domain_tasks as tasks;
    let (mut domain, env) = watched_root();
    let goal = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Task).unwrap();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut authority =
        jig_domain_core::task_authority(&test_access::core(&domain.engine).authority.policy(1).unwrap().ceiling);
    authority.budget.spend = 100;
    open_projection_period(&mut domain, &env, &mut decision);
    let mut new = super::funded_task(goal, 1, tasks::Executor::Agent { charter: 1 }, authority);
    new.spec.words = words.into();
    new.contract = tasks::Contract::Report { words: 128 };
    new.numbers.budget = 100;
    new.tracked = Some(0);
    let requests = super::drive_task(
        &mut domain,
        &env,
        super::plain_task_batch(
            skein_lib::ReplyTo::new(skein_lib::Token::new(u64::MAX - 3)),
            tasks::Party::Deployment { project: 1 },
            Box::new([new]),
        ),
    );
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
    (domain, env, decision, goal)
}

#[test]
fn a_projection_feed_then_committed_resume_delivers_the_watch() {
    let (mut domain, env, mut decision, _) = watched_goal(b"goal");
    crate::route::route_into(&mut domain, &env, &mut decision);
    let mut immediate = Queue::uncapped();
    crate::domain::close(&mut domain, &env, decision, &mut immediate);
    assert!(immediate.is_empty());
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, writes })) = out.pop() else {
        panic!("projection and period commit")
    };
    let mut projection_written = false;
    for write in &writes {
        projection_written |= write.key()
            == crate::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Projection(
                jig_domain_core::ProjectionKey::Goal(1),
            )));
    }
    let before_committed = out.len();
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Party(crate::PartyRequest::Deliver(crate::Delivery::Document { watcher, .. }))) = out.pop()
    else {
        panic!("deferred watch document: {out:?}")
    };
    assert!(projection_written);
    assert_eq!((before_committed, watcher, domain.empty_resumes), (0, WATCHER, 0));
    assert_eq!(domain.deployment().commits, 1);
    assert!(out.is_empty());
}

#[test]
fn advancing_wall_time_ends_a_settled_watch() {
    let (mut domain, mut env) = watched_root();
    env.wall = Wall::from_nanos(100);
    crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Party(crate::PartyRequest::Deliver(crate::Delivery::WatchEnded {
            watcher: WATCHER,
            why: jig_domain_views::End::SignedOut,
        })))
    );
    assert!(out.is_empty());
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(SIGN_IN), Some(1));
    assert_eq!(domain.deployment().commits, 0);
    assert_eq!(domain.next_deadline(&env), Some(env.now));
}

#[test]
fn stop_from_settled_still_releases_the_drain_terminal() {
    let (mut domain, env) = root();
    resume(&mut domain, &env);
    crate::try_step(&mut domain, &env, Event::Stop).unwrap();
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, writes })) = out.pop() else {
        panic!("the stop commits its restart word")
    };
    assert_eq!(writes.len(), 1);
    assert_eq!(domain.deployment().restart_wait_ms, Some(1_200_000));
    assert!(out.is_empty(), "drain remains behind the stop's commit");
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(Request::Restarting { wait: skein_lib::Duration::from_secs(1200) }));
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(Request::Drained));
    assert!(out.is_empty());
    assert_eq!(domain.settled, None);
}

#[test]
fn stopping_continues_projection_deferred_finishing_without_new_commits() {
    use jig_domain_core as core;
    let (mut domain, env, mut decision, goal) = watched_goal(b"queued goal before Stop");
    assert!(test_access::core(&domain.engine).tasks.task(goal).is_some(), "real goal before Stop");
    let requests = crate::engine::step(&mut domain.engine, &env, core::Event::Application(application::In::Stopping));
    // The inline engine stop bypasses the root's application route.
    domain.stopping = true;
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, requests);
    crate::route::route_into(&mut domain, &env, &mut decision);
    let mut out = Queue::uncapped();
    crate::domain::close(&mut domain, &env, decision, &mut out);
    assert!(test_access::core(&domain.engine).finish_owed(), "projection defers watch finishing");
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else {
        panic!("goal and projection commit")
    };
    assert!(out.is_empty(), "no watch or drain before the previous commit");
    let commits = domain.deployment().commits;
    // Even finishing before Committed must keep both terminals behind it.
    resume(&mut domain, &env);
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "finishing remains behind the last commit");
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    let mut endings = 0_u32;
    let mut drains = 0_u32;
    for _ in 0_u32..12 {
        crate::try_step(&mut domain, &env, Event::Resume).unwrap();
        crate::release(&mut domain, &env, &mut out);
        crate::release(&mut domain, &env, &mut out);
        while let Some(request) = out.pop() {
            match request {
                Request::Party(crate::PartyRequest::Deliver(crate::Delivery::WatchEnded { watcher, why })) => {
                    assert_eq!((watcher, why), (WATCHER, jig_domain_views::End::Stopping));
                    endings += 1;
                }
                Request::Drained => drains += 1,
                Request::Restarting { .. } => panic!("an unsettled stop says no restart"),
                Request::Party(crate::PartyRequest::Deliver(crate::Delivery::WebReply { .. }))
                | Request::Start { .. }
                | Request::StartRefused { .. } => {}
                other @ (Request::Setup { .. }
                | Request::LimitSettingsCommitted { .. }
                | Request::ForgeKept(_)
                | Request::ForgeGone { .. }
                | Request::ChoosePlace { .. }
                | Request::BoxGroup { .. }
                | Request::LayPlayground(_)
                | Request::PlaygroundActs { .. }
                | Request::ResetAct { .. }
                | Request::BoxRemove { .. }
                | Request::Connect { .. }
                | Request::Replace { .. }
                | Request::Manifest { .. }
                | Request::AdoptAccess { .. }
                | Request::WelcomeRepository { .. }
                | Request::Reachable { .. }
                | Request::LinkStart { .. }
                | Request::LinkFinish { .. }
                | Request::Install { .. }
                | Request::Accept { .. }
                | Request::EraseCarried { .. }
                | Request::MakingCopied { .. }
                | Request::SetUp { .. }
                | Request::Bound { .. }
                | Request::Store(_)
                | Request::Worker(_)
                | Request::Party(_)
                | Request::Forge { .. }
                | Request::Account(_)
                | Request::ToChild(_)
                | Request::Busy(_)
                | Request::Unsettled(_)
                | Request::Stop) => panic!("unexpected stopped continuation: {other:?}"),
            }
        }
    }
    assert_eq!((endings, drains), (1, 1));
    assert_eq!(domain.deployment().commits, commits, "zero new commits");
    assert!(!test_access::core(&domain.engine).finish_owed());
    resume(&mut domain, &env);
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "repeated stopped Resume stays quiet");
}

#[test]
fn people_deadlines_use_both_injected_clocks_and_keep_the_original_alarm() {
    let (domain, mut env) = watched_root();
    for (now, wall, expected) in [(1, 50, 51), (2, 0, 100), (3, 100, 3), (100, 0, 100)] {
        env.now = Time::from_nanos(now);
        env.wall = Wall::from_nanos(wall);
        assert_eq!(domain.next_deadline(&env), Some(Time::from_nanos(expected)));
    }
}

#[test]
fn ordinary_root_fire_expires_sign_ins_once_by_either_clock() {
    for (now, wall) in [(1, 100), (100, 0)] {
        let (mut domain, mut env) = watched_root();
        env.now = Time::from_nanos(now);
        env.wall = Wall::from_nanos(wall);
        assert_eq!(test_access::core(&domain.engine).people.sign_in_person(SIGN_IN), Some(1));
        assert_eq!(domain.next_deadline(&env), Some(env.now));
        crate::fire(&mut domain, &env);
        assert_eq!(test_access::core(&domain.engine).people.sign_in_person(SIGN_IN), None);
        assert_eq!(test_access::core(&domain.engine).people.next_wall_expiry(), None);
        assert_eq!(domain.deployment().commits, 1);
        crate::fire(&mut domain, &env);
        resume(&mut domain, &env);
        assert_eq!(domain.deployment().commits, 1);
    }
}

#[test]
fn refused_people_timer_stays_due_without_child_mutation_until_room_returns() {
    let (mut domain, mut env) = watched_root();
    // Header decisions bring the backlog exactly to the watermark.
    for _ in 0..env.limits.watermark {
        crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Message).unwrap();
        crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    }
    assert!(!crate::domain::admits(&domain, &env.limits));
    env.now = Time::from_nanos(1);
    env.wall = Wall::from_nanos(100);
    let before = domain.deployment();
    let empty = domain.empty_resumes;
    crate::fire(&mut domain, &env);
    resume(&mut domain, &env);
    assert_eq!(domain.deployment(), before);
    assert_eq!(domain.empty_resumes, empty);
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(SIGN_IN), Some(1));
    assert_eq!(domain.next_deadline(&env), Some(env.now));
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else {
        panic!("first admitted commit")
    };
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 })).unwrap();
    assert!(crate::domain::admits(&domain, &env.limits));
    crate::fire(&mut domain, &env);
    assert_eq!(test_access::core(&domain.engine).people.sign_in_person(SIGN_IN), None);
    assert_eq!(test_access::core(&domain.engine).people.next_wall_expiry(), None);
    assert_eq!(domain.deployment().commits, before.commits + 1);
}

#[test]
fn authenticated_read_bytes_are_configured_and_validated() {
    let (_, env) = root();
    let mut limits = env.limits;
    limits.loads.read_bytes = 65_536;
    assert!(crate::valid(&limits));
    limits.loads.read_bytes += 65_536;
    assert_eq!(crate::limits::core_limits(&limits).load_bytes, 131_072);
    assert!(crate::valid(&limits));
    limits.loads.read_bytes = 0;
    assert!(!crate::valid(&limits));
}

#[test]
fn startup_requires_room_for_the_cancellation_reason() {
    let mut limits = super::resume_fixture::limits();
    limits.forge.client.op_bytes = limits.tasks.result_bytes;
    assert!(crate::valid(&limits), "the exact reason bound fits");
    limits.forge.client.op_bytes -= 1;
    assert!(!crate::valid(&limits), "a reason past the forge byte bound is refused");
}

fn cold() -> (Domain, Env<Limits>) {
    let limits = super::resume_fixture::limits();
    let domain = Domain::new(super::resume_fixture::config(7), &limits).unwrap();
    (domain, Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

const START_PHASES: [jig_domain_core::start::Phase; 9] = {
    use jig_domain_core::start::Phase;
    [
        Phase::LoadCore,
        Phase::LoadInbox,
        Phase::RestoreConnector { connector: 0 },
        Phase::Link,
        Phase::Sweep,
        Phase::Switch,
        Phase::Wires,
        Phase::AdoptRuns,
        Phase::Open,
    ]
};

#[test]
fn an_empty_store_opens_through_every_start_phase_in_order() {
    let (mut domain, env) = cold();
    let mut store = super::resume_fixture::StartStore::new();
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    let phases = start_phases(&domain);
    assert_eq!(phases.as_slice(), START_PHASES);
    assert!(domain.ready());
    assert_eq!((store.switches, store.wires), (0, 1));
}

pub(super) use temper_limits_fixtures::start_forge::repository;

pub(super) fn restored_start_store() -> (super::resume_fixture::StartStore, Env<Limits>) {
    let (mut first, env) = cold();
    let mut store = super::resume_fixture::StartStore::new();
    crate::step(&mut first, &env, Event::Restart { pending: false });
    store.run(&mut first, &env, false);
    (store, env)
}

pub(super) fn stored_deployment(store: &mut super::resume_fixture::StartStore) -> &mut jig_domain_core::Deployment {
    let header = crate::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment));
    let crate::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(deployment))) =
        store.rows.get_mut(&header).unwrap()
    else {
        panic!("deployment row");
    };
    deployment
}

#[test]
fn a_project_live_task_and_forge_repository_open_together() {
    let (mut store, env) = restored_start_store();
    let (source, _, goal) = super::projection_settled::live_goal(None);
    let task = test_access::core(&source.engine).tasks.task(goal).unwrap().clone();
    let funding = *test_access::core(&source.engine).tasks.funding(task.funder).unwrap();
    let repo = repository();
    for row in [
        crate::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(task)))),
        crate::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Ledger(funding))),
        crate::Record::Forge { row: Box::new(temper_engine_domain_forge::Stored::Repository(repo.clone())) },
    ] {
        store.rows.insert(row.key(), row);
    }
    stored_deployment(&mut store).tasks = goal;
    let (mut domain, _) = cold();
    crate::step(&mut domain, &env, Event::Restart { pending: true });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    assert!(test_access::core(&domain.engine).tasks.task(goal).is_some());
    assert_eq!(domain.forge.repository(repo.provider), Some(&repo));
    assert_eq!(test_access::core(&domain.engine).projects.numbers().as_slice(), [1]);
    assert_eq!((store.switches, store.wires), (1, 2));
}

fn restore_names(live: bool, linked: bool, with_references: bool) -> (Domain, u64, u32) {
    use jig_domain_tasks as tasks;
    use temper_engine_domain_forge as forge;
    let (mut store, mut env) = restored_start_store();
    if !with_references {
        env.limits.tasks.references = 0;
    }
    let (source, _, task) = super::projection_settled::live_task(None, tasks::Executor::Agent { charter: 1 });
    let row = test_access::core(&source.engine).tasks.task(task).unwrap().clone();
    let funding = *test_access::core(&source.engine).tasks.funding(row.funder).unwrap();
    stored_deployment(&mut store).tasks = task;
    if live {
        store.keep(crate::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(row)))));
        store.keep(crate::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(funding))));
    }
    let repo = repository();
    let name =
        forge::Name { forge: repo.provider.forge, repository: repo.provider.repository, what: forge::What::Repository };
    if linked {
        store.keep(crate::Record::Forge { row: Box::new(forge::Stored::Repository(repo)) });
    }
    store.keep(crate::Record::Forge { row: Box::new(forge::Stored::Names { task, resources: Box::new([name]) }) });
    let mut domain = Domain::new(super::resume_fixture::config(7), &env.limits).unwrap();
    crate::step(&mut domain, &env, Event::Restart { pending: true });
    store.advance(&mut domain, &env, super::resume_fixture::Until::Open);
    (domain, task, store.switches)
}

#[test]
fn a_restart_keeps_live_agents_names_without_a_hold() {
    for with_references in [true, false] {
        let (domain, task, _) = restore_names(true, true, with_references);
        assert!(domain.forge.names(task).is_some());
    }
}

#[test]
fn a_restart_retires_names_of_a_gone_task() {
    let (domain, task, _) = restore_names(false, true, true);
    assert!(domain.forge.names(task).is_none());
    assert!(domain.forge.kept_names(task).is_some());
}

#[test]
fn a_bad_forge_link_stops_before_switching() {
    let (domain, task, switches) = restore_names(true, false, true);
    let Some(crate::StartStop::ForgeLink { link, .. }) = domain.start_stop() else {
        panic!("the missing repository is a forge link refusal");
    };
    assert_eq!(link.key, temper_engine_domain_forge::Key::Names(task));
    assert_eq!(switches, 0);
}

#[test]
fn a_restored_forge_link_follows_the_deployments_sole_owner() {
    use jig_domain_people as people;
    use temper_engine_domain_forge as forge;
    const P: u64 = 1;
    const Q: u64 = 2;
    const FORGE: u16 = 1;
    const LINK: Option<forge::Link> = Some(forge::Link { user: 7, person: P });
    const P_OWNER: people::Holding = people::Holding { person: P, role: people::Role::Owner };
    const Q_OWNER: people::Holding = people::Holding { person: Q, role: people::Role::Owner };
    const Q_MEMBER: people::Holding = people::Holding { person: Q, role: people::Role::Member };
    let (mut restored, env) = restored_start_store();
    stored_deployment(&mut restored).people = Q;
    for row in [
        crate::Record::Core(jig_domain_core::Record::People(people::Stored::Person {
            number: Q,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: Q.to_be_bytes().into() },
                login: Box::new([]),
                name: Box::new([]),
            },
        })),
        crate::Record::Forge {
            row: Box::new(forge::Stored::Forge(forge::ForgeRecord {
                link_client: None,
                number: FORGE,
                kind: forge::Kind::Forgejo,
                mode: forge::Mode::Owned,
                state: forge::ForgeState::Kept,
                place: forge::Place {
                    api: forge::Address { host: b"forge.invalid".as_slice().into(), port: 80, tls: None },
                    git: Box::new([]),
                    web: None,
                },
                git_program: None,
                read_only: false,
                bot: forge::Bot { login: Box::new([]), name: Box::new([]), email: Box::new([]) },
                asked: false,
                first: None,
                person: LINK,
            })),
        },
    ] {
        restored.rows.insert(row.key(), row);
    }
    let mut failures = List::uncapped();
    for (name, holdings, under_box, expected) in [
        ("P owner", Box::from([P_OWNER].as_slice()), true, LINK),
        ("P and Q owners", Box::from([P_OWNER, Q_OWNER].as_slice()), true, None),
        ("Q owner", Box::from([Q_OWNER].as_slice()), true, None),
        ("P owner and Q member", Box::from([P_OWNER, Q_MEMBER].as_slice()), true, LINK),
        ("P owner without box", Box::from([P_OWNER].as_slice()), false, None),
    ] {
        let mut store = super::resume_fixture::StartStore::new();
        store.rows = restored.rows.clone();
        let row = crate::Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
            project: people::DEPLOYMENT,
            holdings,
        }));
        store.rows.insert(row.key(), row);
        let mut config = super::resume_fixture::config(7);
        config.under_box = under_box;
        config.forges.first_mut().unwrap().mode = forge::Mode::Owned;
        let mut domain = Domain::new(config, &env.limits).unwrap();
        crate::step(&mut domain, &env, Event::Restart { pending: false });
        store.run(&mut domain, &env, false);
        let link = domain.forge.link(FORGE);
        if link != expected {
            failures.push((name, link, expected)).unwrap();
        }
    }
    assert!(failures.is_empty(), "restored links: {:?}", failures.as_slice());
}

#[test]
fn a_crash_after_wires_commit_drops_its_delivery_and_cold_loads_the_same_state() {
    let (mut domain, env) = cold();
    let mut store = super::resume_fixture::StartStore::new();
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, true);
    assert_eq!(domain.start_phase(), Some(jig_domain_core::start::Phase::Wires));
    assert!(!domain.ready());
    let projects = test_access::core(&domain.engine).projects.numbers().clone();
    let deployment = domain.deployment();
    drop(domain);
    let (mut domain, _) = cold();
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    assert_eq!(test_access::core(&domain.engine).projects.numbers(), &projects);
    assert_eq!(domain.deployment().projects, deployment.projects);
    assert_eq!(domain.deployment().people, deployment.people);
    assert_eq!(domain.deployment().tasks, deployment.tasks);
    assert_eq!(store.wires, 2);
}

#[test]
fn restored_numbering_keeps_the_next_page_held_and_numbers_the_first_commit() {
    use super::resume_fixture::Until;
    use jig_domain_core::start::Phase;
    const COMMITS: u64 = 37;
    let (mut store, env) = restored_start_store();
    stored_deployment(&mut store).commits = COMMITS;
    let (mut domain, _) = cold();
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    let owner =
        store.advance(&mut domain, &env, Until::Load(crate::Range::Core(crate::CoreRange::Deployment))).unwrap();
    let header = store
        .rows
        .get(&crate::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)))
        .unwrap()
        .clone();
    crate::step(&mut domain, &env, Event::Store(StoreInput::Loaded { owner, rows: Box::new([header]), next: None }));
    assert_eq!(domain.sent_commit, COMMITS);
    assert_eq!(domain.durable_commit, COMMITS);
    let settings = take_start(&mut domain, &env);
    crate::step(&mut domain, &env, Event::Released(settings));
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Load {
        owner,
        range: crate::Range::Core(crate::CoreRange::Settings),
        after: None,
        most,
        ..
    })) = out.pop()
    else {
        panic!("restoring the numbering must not discard the settings load");
    };
    let (rows, next) = store.load(&crate::Range::Core(crate::CoreRange::Settings), None, most);
    crate::step(&mut domain, &env, Event::Store(StoreInput::Loaded { owner, rows, next }));
    domain.reclaim();
    store.advance(&mut domain, &env, Until::Phase(Phase::Switch));
    serve_switch(&mut domain, &env);
    assert_eq!(wires_commit(&mut domain, &env), COMMITS + 1);
}

/// Pause the real start at the Switch request, before releasing it to its adapter.
fn at_switch(pending: bool) -> (Domain, Env<Limits>) {
    at_phase(pending, jig_domain_core::start::Phase::Switch)
}

pub(super) fn at_phase(pending: bool, target: jig_domain_core::start::Phase) -> (Domain, Env<Limits>) {
    at_phase_with_limits(pending, target, &super::resume_fixture::limits())
}

pub(super) fn at_phase_with_limits(
    pending: bool,
    target: jig_domain_core::start::Phase,
    limits: &Limits,
) -> (Domain, Env<Limits>) {
    use super::resume_fixture::{StartStore, Until};
    let mut domain = Domain::new(super::resume_fixture::config(7), limits).unwrap();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
    crate::step(&mut domain, &env, Event::Restart { pending });
    StartStore::new().advance(&mut domain, &env, Until::Phase(target));
    assert_eq!(domain.start_stop(), None);
    assert_eq!(domain.start_phase(), Some(target));
    (domain, env)
}

fn serve_switch(domain: &mut Domain, env: &Env<Limits>) {
    let delivery = take_start(domain, env);
    assert_eq!(
        temper_engine_domain_boundary::released_delivery(&delivery),
        &crate::Delivery::EngineStore(jig_domain_core::engine::store::Out::Switch)
    );
    crate::step(domain, env, Event::Released(delivery));
}

fn wires_commit(domain: &mut Domain, env: &Env<Limits>) -> u64 {
    let mut out = Queue::uncapped();
    crate::release(domain, env, &mut out);
    let Some(Request::Store(crate::StoreRequest::Commit { number, writes })) = out.pop() else {
        panic!("wires commit");
    };
    assert!(writes.contains(&crate::Write::Wires));
    assert_eq!(out.pop(), Some(Request::Start { phase: Some(jig_domain_core::start::Phase::Wires) }));
    assert!(out.is_empty());
    crate::release(domain, env, &mut out);
    assert!(out.is_empty(), "continuation waits for its own commit");
    assert!(!domain.ready());
    number
}

#[test]
fn a_start_without_pending_still_takes_switch_and_commits_wires_with_its_continuation() {
    use jig_domain_core::start::Phase;
    let (mut domain, env) = at_switch(false);
    serve_switch(&mut domain, &env);
    let phases = start_phases(&domain);
    assert!(phases.as_slice().ends_with(&[Phase::Switch, Phase::Wires]));
    let number = wires_commit(&mut domain, &env);
    assert_eq!(domain.start_phase(), Some(Phase::Wires));
    crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 23 }));
    assert_eq!(test_access::core(&domain.engine).store.fill(), 0, "the engine keeps fill before adoption");
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    let Some(Request::ToChild(released)) = out.pop() else {
        panic!("held start continuation");
    };
    let crate::Delivery::Resume(_) = temper_engine_domain_boundary::released_delivery(&released) else {
        panic!("held start continuation");
    };
    assert!(out.is_empty());
    crate::step(&mut domain, &env, Event::Released(released));
    assert_eq!(test_access::core(&domain.engine).store.fill(), 23, "the engine applies fill as it adopts");
}

#[test]
fn a_pending_start_waits_for_switched_before_committing_wires() {
    use jig_domain_core::start::Phase;
    let (mut domain, env) = at_switch(true);
    serve_switch(&mut domain, &env);
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(out.pop(), Some(Request::Store(crate::StoreRequest::Switch)));
    assert!(out.is_empty());
    assert_eq!(domain.start_phase(), Some(Phase::Switch));
    crate::step(&mut domain, &env, Event::Store(StoreInput::Switched));
    let _number = wires_commit(&mut domain, &env);
    assert_eq!(domain.start_phase(), Some(Phase::Wires));
}

#[test]
fn firing_before_start_and_before_wires_does_not_consume_or_open_the_start() {
    let (mut domain, env) = cold();
    crate::fire(&mut domain, &env);
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    crate::fire(&mut domain, &env);
    assert_eq!(domain.start_phase(), Some(jig_domain_core::start::Phase::LoadCore));
    assert!(!domain.ready());
    assert_eq!(domain.next_deadline(&env), Some(env.now.saturating_add(temper_engine_domain_forge::WAIT_REPORT)));
}

fn take_start(domain: &mut Domain, env: &Env<Limits>) -> crate::Released {
    let mut out = Queue::uncapped();
    for _ in 0_u32..3 {
        crate::release(domain, env, &mut out);
        if let Some(request) = out.pop() {
            if let Request::Start { .. } = request {
                continue;
            }
            let Request::ToChild(released) = request else {
                panic!("start delivery: {request:?}");
            };
            assert!(out.is_empty());
            return released;
        }
    }
    panic!("durable start delivery");
}

#[test]
fn the_sweep_keeps_the_rest_of_its_page_until_each_erase_continuation_is_released() {
    use jig_domain_core::start::Phase;
    use jig_domain_people as people;
    let (mut domain, env) = at_phase(false, Phase::Sweep);
    let owner = super::resume_fixture::StartStore::new()
        .advance(&mut domain, &env, super::resume_fixture::Until::Load(crate::Range::Core(crate::CoreRange::Sweep)))
        .expect("issued sweep load");
    let rows = Box::new([
        crate::Record::Core(jig_domain_core::Record::People(people::Stored::SignIn {
            number: 1,
            person: 999,
            expires: Wall::EPOCH,
        })),
        crate::Record::Core(jig_domain_core::Record::People(people::Stored::SignIn {
            number: 2,
            person: 999,
            expires: Wall::EPOCH,
        })),
    ]);
    crate::step(&mut domain, &env, Event::Store(StoreInput::Loaded { owner, rows, next: None }));
    domain.reclaim();
    for sign_in in [1, 2] {
        let mut out = Queue::uncapped();
        crate::release(&mut domain, &env, &mut out);
        let Some(Request::Store(crate::StoreRequest::Commit { number, writes })) = out.pop() else {
            panic!("sweep erase commit");
        };
        let erased = crate::Write::Erase(crate::Key::Core(jig_domain_core::Key::People(people::Key::SignIn(sign_in))));
        assert!(writes.contains(&erased));
        assert!(!writes.contains(&crate::Write::Wires));
        assert!(out.is_empty());
        crate::release(&mut domain, &env, &mut out);
        assert!(out.is_empty());
        crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 }));
        let delivery = take_start(&mut domain, &env);
        crate::step(&mut domain, &env, Event::Released(delivery));
        assert_eq!(domain.start_phase(), Some(if sign_in == 1 { Phase::Sweep } else { Phase::Switch }));
    }
    serve_switch(&mut domain, &env);
    assert_eq!(domain.start_phase(), Some(Phase::Wires));
    assert!(!domain.ready());
    let _number = wires_commit(&mut domain, &env);
}

fn start_phases(domain: &Domain) -> List<jig_domain_core::start::Phase> {
    let mut phases = List::with_capacity(domain.start_phases.len());
    for phase in &domain.start_phases {
        phases.push(*phase).unwrap();
    }
    phases
}

fn accepted_statement() -> crate::WorkerStatement {
    crate::WorkerStatement {
        wires: Box::new([crate::OpenedWire {
            name: "example-wire".into(),
            layout: [4; 32],
            text: b"worker-stated wire text".as_slice().into(),
        }]),
        output: 4096,
        terms: Box::new([crate::OpenedTerm { kind: 12, largest: 34 }]),
        jobs: Box::new([jig_domain_link::JobBound {
            kind: jig_domain_link::JobKind(4),
            spec: 16_384,
            result: 512,
            deadline: skein_lib::Duration::from_secs(600),
        }]),
    }
}

#[test]
fn accepted_openings_commit_separately_after_the_starts_wires_are_durable() {
    for early in [true, false] {
        let (mut domain, mut env) = at_switch(false);
        // The engine has asked to switch; leave that callback unreleased to
        // the engine until after the early statement has had a chance to wait.
        let switch = take_start(&mut domain, &env);
        let heard = Wall::from_nanos(123_456_789);
        env.wall = heard;
        if early {
            crate::try_step(
                &mut domain,
                &env,
                Event::Worker(crate::WorkerInput::Opened { worker: "w1".into(), statement: accepted_statement() }),
            )
            .unwrap();
            crate::step(&mut domain, &env, Event::Resume);
            let mut out = Queue::uncapped();
            crate::release(&mut domain, &env, &mut out);
            assert!(out.is_empty(), "opening before wires waits");
        }
        crate::step(&mut domain, &env, Event::Released(switch));
        let wires = wires_commit(&mut domain, &env);
        crate::step(&mut domain, &env, Event::Resume);
        let mut out = Queue::uncapped();
        crate::release(&mut domain, &env, &mut out);
        assert!(out.is_empty(), "opening waits for the wires' durability, not just their issue");
        crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number: wires, fill: 0 }));
        crate::release(&mut domain, &env, &mut out);
        crate::release(&mut domain, &env, &mut out);
        let Some(Request::ToChild(released)) = out.pop() else { panic!("wires' durable continuation") };
        assert!(out.is_empty());
        crate::step(&mut domain, &env, Event::Released(released));
        if !early {
            crate::try_step(
                &mut domain,
                &env,
                Event::Worker(crate::WorkerInput::Opened { worker: "w1".into(), statement: accepted_statement() }),
            )
            .unwrap();
        }
        // A second accepted opening, even for the same worker, must not coalesce with the first.
        crate::try_step(
            &mut domain,
            &env,
            Event::Worker(crate::WorkerInput::Opened { worker: "w1".into(), statement: accepted_statement() }),
        )
        .unwrap();
        env.wall = Wall::from_nanos(987_654_321);
        let expected = crate::Write::Opening(crate::WorkerOpening {
            worker: "w1".into(),
            statement: accepted_statement(),
            at: heard,
        });
        let mut commits = List::with_capacity(2);
        for _ in 0_u32..16 {
            crate::step(&mut domain, &env, Event::Resume);
            crate::release(&mut domain, &env, &mut out);
            while let Some(request) = out.pop() {
                if let Request::Store(crate::StoreRequest::Commit { number, writes }) = request {
                    if writes.contains(&expected) {
                        assert!(number > wires);
                        assert!(!writes.contains(&crate::Write::Wires));
                        assert_eq!(writes.len(), 2, "only the opening and deployment header");
                        commits.push(number).unwrap();
                    }
                    crate::step(&mut domain, &env, Event::Store(StoreInput::Committed { number, fill: 0 }));
                } else if let Request::ToChild(released) = request {
                    crate::step(&mut domain, &env, Event::Released(released));
                } else if let Request::Start { .. }
                | Request::Account(jig_domain_accounts::Request::Signing(
                    jig_domain_accounts::Signing::Restored,
                )) = request
                {
                } else {
                    panic!("unexpected opening output {request:?}");
                }
            }
            if commits.len() == 2 {
                break;
            }
        }
        assert_eq!(
            commits.len(),
            2,
            "each accepted opening commits its own statement and heard wall time; early={early}"
        );
        assert!(commits.get(0).unwrap() < commits.get(1).unwrap());
    }
}

#[expect(clippy::unnecessary_box_returns, reason = "reports cross the store and core boundaries boxed")]
fn census(commit: u64) -> Box<jig_domain_core::documents::StoreCensus> {
    Box::new(jig_domain_core::documents::StoreCensus { commit, since: 7, keyspaces: List::with_capacity(0) })
}

fn census_reader_rows() -> [crate::Record; 2] {
    use jig_domain_people::{Holding, Identity, IdentityKey, Role, Stored};
    [
        crate::Record::Core(jig_domain_core::Record::People(Stored::Person {
            number: 1,
            identity: Identity {
                key: IdentityKey { provider: 0, subject: Box::new([1]) },
                login: Box::from(b"owner".as_slice()),
                name: Box::from(b"Owner".as_slice()),
            },
        })),
        crate::Record::Core(jig_domain_core::Record::People(Stored::Roles {
            project: jig_domain_people::DEPLOYMENT,
            holdings: Box::new([Holding { person: 1, role: Role::Owner }]),
        })),
    ]
}

fn deployment_census(domain: &Domain, env: &Env<Limits>) -> Option<Box<jig_domain_core::documents::StoreCensus>> {
    use jig_domain_core::documents::{Document, Subject, Window};
    let document = jig_domain_core::documents::make(
        test_access::core(&domain.engine),
        &crate::limits::core_limits(&env.limits),
        1,
        &Subject::Deployment,
        &Window { rows: 1, after: None },
        env.wall,
    )
    .expect("deployment owner reads its document");
    let Document::Deployment(deployment) = document else { panic!("deployment document") };
    deployment.census
}

#[test]
fn a_store_census_reaches_the_cores_deployment_document() {
    let (mut domain, env) = super::resume_fixture::root_with_records(
        super::resume_fixture::config(7),
        &super::resume_fixture::limits(),
        &census_reader_rows(),
    );
    assert_eq!(deployment_census(&domain, &env), None);
    for commit in [10, 11] {
        let report = census(commit);
        crate::try_step(&mut domain, &env, Event::Store(StoreInput::Census(report.clone()))).unwrap();
        assert_eq!(deployment_census(&domain, &env), Some(report));
    }
}

#[test]
fn only_the_last_startup_census_is_handed_to_the_core_with_the_kept_fill() {
    let (mut store, env) = restored_start_store();
    let (mut domain, _) = cold();
    for row in census_reader_rows() {
        store.rows.insert(row.key(), row);
    }
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Census(census(10)))).unwrap();
    crate::step(&mut domain, &env, Event::Restart { pending: false });
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Census(census(11)))).unwrap();

    store.fill = 24;
    store.run(&mut domain, &env, true);
    assert_eq!(domain.start_phase(), Some(jig_domain_core::start::Phase::Wires));
    assert_eq!(test_access::core(&domain.engine).store.fill(), 0);
    crate::try_step(&mut domain, &env, Event::Store(StoreInput::Census(census(12)))).unwrap();
    assert_eq!(deployment_census(&domain, &env), None);
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    assert_eq!(test_access::core(&domain.engine).store.fill(), 24);
    assert_eq!(deployment_census(&domain, &env), Some(census(12)));
}
