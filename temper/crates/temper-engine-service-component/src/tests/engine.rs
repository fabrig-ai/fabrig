use super::fixtures;
use skein_lib::{Duration, Time};
use temper_engine_domain as root;

#[test]
fn queued_root_input_needs_no_deadline_scan_for_readiness() {
    const FIRST_PERIOD: u64 = 1;
    const NO_DEADLINE_READS: u32 = 0; // The queued input alone keeps the engine ready.
    let mut engine = fixtures::ready().engine.expect("running engine");
    engine.events.push(fixtures::period(FIRST_PERIOD));
    engine.deadline_reads.set(0);

    assert!(engine.work_pending(engine.env.now));
    assert_eq!(engine.deadline_reads.get(), NO_DEADLINE_READS);
}

#[test]
fn idle_wait_readers_and_the_input_and_release_pass_share_the_root_deadline() {
    use skein_lib::Wall;
    const ONE_DERIVATION: u32 = 1;
    // A root credential expires before this fixture's child timers.
    const VALID: Duration = Duration::from_secs(5);
    let mut service = with_two_watched_tasks();
    let engine = service.engine.as_mut().expect("running engine");
    let expiry = engine.env.now.saturating_add(VALID);
    engine.step(root::Event::Credential { number: 2, generation: 1, valid: VALID });
    fixtures::restart(&mut service);
    for tick in [2, 3] {
        let now = Time::from_nanos(tick);
        let wall = Wall::from_nanos(tick);
        let (revision, expected) = {
            let engine = service.engine.as_mut().expect("running engine");
            engine.clock(now, wall);
            engine.deadline_reads.set(0);
            assert!(engine.events.is_empty());
            engine.events.push(fixtures::period(2));
            assert!(engine.work_pending(now));
            assert_eq!(engine.deadline_reads.get(), 0, "queued input needs no derivation even on a cold clock");
            assert!(engine.events.pop().is_some());
            let at = engine.domain.next_deadline(&engine.env).expect("live root timer");
            assert_eq!(at, expiry);
            assert!(at > now, "no due root timer");
            (engine.domain.revision(), at)
        };
        assert!(!service.work_pending(now), "the root and its children are settled");
        assert_eq!(service.next_policy_deadline(), Some(expected));
        service.check_wait_boundary(now);
        service.engine.as_mut().expect("running engine").iterate(now, wall);
        service.check_wait_boundary(now);
        assert!(!service.work_pending(now));
        assert_eq!(service.next_policy_deadline(), Some(expected));
        assert_eq!(service.next_deadline(), Some(expected));
        let engine = service.engine.as_ref().expect("running engine");
        assert_eq!(engine.domain.revision(), revision, "the idle pass did not change the root");
        assert_eq!(engine.deadline_reads.get(), ONE_DERIVATION, "one derivation at {now:?}");
    }
}

fn with_two_watched_tasks() -> crate::Service {
    use jig_domain_core::documents::{Document, Watched, Window};
    use jig_domain_people::{Outcome, Reply};
    use skein_lib::{Queue, ReplyTo, Token};
    let (mut service, first) = fixtures::claimed_chat();
    let request = Token::new(102);
    let intent = fixtures::chat(1, b"another question");
    let mut party = Queue::uncapped();
    service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(request), sign_in: 1, key: [32; 16] },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    fixtures::settle_root_with_party(&mut service, &mut Queue::uncapped(), &mut party);
    let mut second = None;
    for delivery in &party {
        if let root::Delivery::WebReply { to, reply: Reply::Outcome(Outcome::Created { first, last, .. }) } = delivery
            && *to == ReplyTo::new(request)
            && first == last
        {
            second = Some(*first);
            break;
        }
    }
    let second = second.expect("the second chat was created");
    assert_ne!(first.task, second);
    for (watcher, task) in [(Token::new(701), first.task), (Token::new(702), second)] {
        service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::Watch {
            watcher,
            sign_in: 1,
            subject: Watched::Run { task },
            window: Window { rows: 1, after: None },
        }));
        fixtures::settle_root_with_party(&mut service, &mut Queue::uncapped(), &mut party);
        let mut watched = false;
        for delivery in &party {
            if let root::Delivery::Document { watcher: owner, document } = delivery
                && *owner == watcher
                && let Document::Run(run) = document.as_ref()
                && run.task == task
            {
                watched = true;
                break;
            }
        }
        assert!(watched, "each task has an admitted watch with its own document");
        service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::Delivered { watcher }));
    }
    fixtures::restart(&mut service);
    service
}

#[test]
fn an_earlier_root_deadline_and_its_replacement_are_visible_to_the_wait_boundary() {
    let mut service = fixtures::ready();
    let now = Time::from_nanos(2);
    let engine = service.engine.as_mut().unwrap();
    engine.clock(now, engine.env.wall);
    let original = service.next_policy_deadline().expect("the period's renewal");
    let first = now.saturating_add(Duration::from_nanos(2));
    let second = now.saturating_add(Duration::from_nanos(5));
    assert!(second < original);
    for (number, generation, valid, expected) in [(1, 1, 2, first), (2, 1, 5, first), (1, 2, 8, second)] {
        let engine = service.engine.as_mut().unwrap();
        engine.deadline_reads.set(0);
        root::try_step(
            &mut engine.domain,
            &engine.env,
            root::Event::Credential { number, generation, valid: Duration::from_nanos(valid) },
        )
        .expect("application credential admitted");
        assert_eq!(engine.domain.next_deadline(&engine.env), Some(expected));
        assert_eq!(service.next_policy_deadline(), Some(expected));
        assert_eq!(service.next_deadline(), Some(expected));
        assert_eq!(service.engine.as_ref().unwrap().deadline_reads.get(), 1);
    }
}

#[test]
fn the_root_deadline_uses_both_clocks_and_child_deadlines_stay_live() {
    use skein_lib::Wall;
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    let renewal = engine.env.wall.as_nanos().checked_add(crate::stock::PERIOD_SPAN.as_nanos()).unwrap();
    let before = Wall::from_nanos(renewal.checked_sub(10).unwrap());
    let later = Wall::from_nanos(renewal.checked_sub(4).unwrap());
    let revision = engine.domain.revision();
    for (now, wall, expected) in [(20, before, 30), (20, later, 24), (21, later, 25)] {
        let engine = service.engine.as_mut().unwrap();
        engine.clock(Time::from_nanos(now), wall);
        engine.deadline_reads.set(0);
        let expected = Some(Time::from_nanos(expected));
        assert_eq!(engine.domain.revision(), revision);
        assert_eq!(engine.domain.next_deadline(&engine.env), expected);
        assert_eq!(service.next_policy_deadline(), expected);
        assert_eq!(service.next_deadline(), expected);
        assert_eq!(service.engine.as_ref().unwrap().deadline_reads.get(), 1);
    }
    let engine = service.engine.as_mut().unwrap();
    let child = Time::from_nanos(23);
    engine
        .values
        .accounts
        .granted(
            2,
            1,
            jig_protocol_accounts::table::Value {
                token: skein_lib::Secret::new(b"fixture".as_slice().into()),
                scheme: jig_protocol_accounts::table::Scheme::Key,
            },
            child,
        )
        .expect("room for a protocol account value");
    assert_eq!(service.next_policy_deadline(), Some(child), "the child's new minimum is not cached");
    let engine = service.engine.as_mut().unwrap();
    assert_eq!(engine.domain.revision(), revision);
    assert_eq!(engine.deadline_reads.get(), 1, "only the root answer is reused");
    engine.values.accounts.expire(child);
    assert_eq!(service.next_policy_deadline(), Some(Time::from_nanos(25)));
    assert_eq!(service.engine.as_ref().unwrap().deadline_reads.get(), 1);
}

#[test]
fn the_root_reports_the_earliest_credentials_expiry() {
    let engine = fixtures::ready().engine.expect("running engine");
    let mut domain = engine.domain;
    let mut env = engine.env;
    env.now = Time::from_nanos(5_000_000_000);
    let first_expiry = env.now.saturating_add(Duration::from_secs(7));
    if let Some(deadline) = domain.next_deadline(&env) {
        assert!(deadline > first_expiry);
    }
    for (number, valid, expected) in [(1, 7, 12_u64), (2, 2, 7)] {
        root::try_step(
            &mut domain,
            &env,
            root::Event::Credential { number, generation: 1, valid: Duration::from_secs(valid) },
        )
        .expect("credential admitted");
        assert_eq!(domain.next_deadline(&env), Some(Time::from_nanos(expected.checked_mul(1_000_000_000).unwrap())));
    }
}

#[test]
fn the_forge_reports_the_earliest_procedure_or_projection_wait() {
    let own = temper_limits_fixtures::small();
    let mut domain = temper_engine_domain_forge::Domain::new(
        &own.forge,
        7,
        temper_engine_domain_forge::Config {
            push: None,
            namespace: Box::new([7; 16]),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 42 }]),
        },
        &[temper_engine_domain_forge::GitIdentity { forge: 1, credential: 1 }],
        &[],
        false,
    )
    .unwrap();
    let env = skein_lib::Env { now: Time::ZERO, wall: skein_lib::Wall::EPOCH, limits: own.forge };
    assert_eq!(domain.next_wall_deadline(), None);
    domain.wait_change(&env, 1, Some(skein_lib::Wall::from_nanos(7)));
    assert_eq!(domain.next_wall_deadline(), Some(skein_lib::Wall::from_nanos(7)));
    domain.projection_after(2, skein_lib::Wall::from_nanos(3));
    assert_eq!(domain.next_wall_deadline(), Some(skein_lib::Wall::from_nanos(3)));
    domain.projection_settled(2);
    assert_eq!(domain.next_wall_deadline(), Some(skein_lib::Wall::from_nanos(7)));
    domain.offered_change(1);
    assert_eq!(domain.next_wall_deadline(), None);
}

#[test]
fn the_restart_asks_one_load_at_a_time() {
    let mut service = fixtures::started();
    for _ in 0_u32..16 {
        fixtures::turn(&mut service);
        if store_answered(&service) {
            break;
        }
    }
    let event = service.engine.as_mut().expect("engine").store.host.above.pop();
    let Some(jig_protocol_store::Event::Page { owner, items, next }) = event else {
        panic!("first restart load: {event:?}")
    };
    assert!(items.is_empty());
    assert_eq!(next, None);
    assert!(service.engine.as_ref().expect("engine").store.host.above.is_empty());
    fixtures::turn(&mut service);
    assert!(
        service.engine.as_ref().expect("engine").store.host.above.is_empty(),
        "no next load before the first answer"
    );
    service.engine.as_mut().expect("engine").store.host.above.push(jig_protocol_store::Event::Page {
        owner,
        items,
        next,
    });
    for _ in 0_u32..16 {
        fixtures::turn(&mut service);
        if !service.engine.as_mut().expect("engine").store.host.above.is_empty() {
            break;
        }
    }
    assert_eq!(service.end(), None);
    assert_eq!(service.engine.as_ref().expect("engine").store.host.above.len(), 1, "one next store operation");
    fixtures::restart(&mut service);
}
#[test]
fn a_silent_release_retries_a_held_completion_before_the_root_is_quiescent() {
    let mut service = fixtures::started();
    for _ in 0..STARTUP_PASSES {
        fixtures::turn(&mut service);
        if store_answered(&service) {
            break;
        }
    }
    let engine = service.engine.as_mut().expect("engine");
    let page = engine.store.host.above.pop().expect("startup load answered");
    let jig_protocol_store::Event::Page { .. } = &page else { panic!("startup load: {page:?}") };
    assert!(!engine.domain.ready());
    assert!(!engine.domain.quiescent(), "startup still awaits its page");
    assert!(engine.requests.is_empty());
    // The ordering continuation has drained, but its earlier refusal still
    // holds the account completion. No request or quiescent root clears it.
    engine.pending = Some(Box::new(root::Event::Account(jig_domain_accounts::Event::Component(
        jig_domain_accounts::FromComponent::Granted {
            account: 0,
            generation: 1,
            valid: Duration::from_nanos(u64::MAX),
            form: jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key),
        },
    ))));
    engine.blocked = true;
    engine.ready = true;
    crate::engine::release(engine);
    assert!(engine.pending.is_none(), "the held completion is retried without waiting for store IO");
    assert!(!engine.blocked);
    assert!(!engine.domain.quiescent(), "admission did not need the startup load to finish");
    engine.store.host.above.push(page);
    fixtures::restart(&mut service);
}

#[test]
fn a_silent_release_parks_an_input_that_is_still_refused() {
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().expect("engine");
    for number in 2..=u64::from(engine.env.limits.watermark) + 2 {
        if root::try_step(&mut engine.domain, &engine.env, fixtures::period(number)).is_err() {
            break;
        }
    }
    engine.step(fixtures::period(999));
    assert!(engine.blocked && engine.pending.is_some());
    let mut issued = skein_lib::Queue::uncapped();
    for _ in 0..STARTUP_PASSES {
        let before = issued.len();
        root::release(&mut engine.domain, &engine.env, &mut issued);
        if issued.len() == before {
            break;
        }
    }
    assert!(!issued.is_empty(), "commits are issued but not yet answered");
    assert!(engine.domain.backlog() >= u64::from(engine.env.limits.watermark));
    engine.ready = true;
    crate::engine::release(engine);
    assert!(engine.blocked && engine.pending.is_some(), "a refusal retains its input");
    assert!(!engine.ready, "a refused retry does not schedule another release");
    let revision = engine.domain.revision();
    crate::engine::release(engine);
    assert_eq!(engine.domain.revision(), revision, "nothing retries again without progress");
}

/// Whether the store has answered the engine. The accounts' answers, as
/// their handed-in record kept, are taken on
/// the next turn.
fn store_answered(service: &crate::Service) -> bool {
    for event in &service.engine.as_ref().expect("engine").store.host.above {
        let jig_protocol_store::Event::Kept { owner } = event else { return true };
        if !crate::accounts::owns(*owner) {
            return true;
        }
    }
    false
}

#[test]
fn a_corrupt_pending_restart_load_keeps_its_restore_kind() {
    let mut service = fixtures::started();
    for _ in 0_u32..16 {
        fixtures::turn(&mut service);
        if store_answered(&service) {
            break;
        }
    }
    let event = service.engine.as_mut().expect("engine").store.host.above.pop();
    let Some(jig_protocol_store::Event::Page { owner, .. }) = event else { panic!("first restart load: {event:?}") };
    let failure = jig_protocol_store::restore::Failure {
        cause: jig_protocol_store::restore::Cause::Decode(jig_protocol_store::restore::DecodeFailure::Value),
        row: None,
    };
    service
        .engine
        .as_mut()
        .expect("engine")
        .store
        .host
        .above
        .push(jig_protocol_store::Event::PageRefused { owner, failure: failure.clone() });
    for _ in 0_u32..256 {
        fixtures::turn(&mut service);
        if service.end().is_some() {
            break;
        }
    }
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::RestorePage {
            range: crate::RestoreRangeKind::Deployment,
            failure: Some(failure),
        }))
    );
}

#[test]
fn a_store_answer_is_taken_at_the_backlog_watermark() {
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().expect("engine");
    let mut number = 2;
    for _ in 0_u32..engine.env.limits.watermark.checked_add(1).unwrap() {
        if root::try_step(&mut engine.domain, &engine.env, fixtures::period(number)).is_err() {
            break;
        }
        number = number.checked_add(1).unwrap();
    }
    let refused = root::try_step(&mut engine.domain, &engine.env, fixtures::period(number))
        .expect_err("backlog is at the watermark");
    let root::Event::Party(root::PartyInput::Period { period, .. }) = &refused else {
        panic!("the original period is handed back")
    };
    assert_eq!(*period, number, "the original period is handed back");
    root::release(&mut engine.domain, &engine.env, &mut engine.requests);
    let Some(root::Request::Store(root::StoreRequest::Commit { number, writes })) = engine.requests.pop() else {
        panic!("commit")
    };
    engine.store.down(root::StoreRequest::Commit { number, writes }).expect("fixture store request admitted");
    crate::engine::iterate(engine, Time::from_nanos(1), skein_lib::Wall::from_nanos(1));
    for event in &engine.store.host.above {
        if let jig_protocol_store::Event::Committed { number: found, .. } = event {
            assert_ne!(*found, number, "original terminal taken while admission was blocked");
        }
    }
    assert!(root::try_step(&mut engine.domain, &engine.env, refused).is_ok(), "answer lowered the backlog");
}
#[test]
fn oversized_answer_parts_skip_the_result_codec_at_arrival() {
    use jig_domain_host as host;
    use skein_lib::{List, Token};
    let (mut service, run) = fixtures::claimed_chat();
    let engine = service.engine.as_mut().expect("engine");
    let count = engine.env.limits.tasks.saved_resources.checked_add(1).unwrap();
    let mut tags = List::with_capacity(count);
    for _ in 0..count {
        tags.push(1).unwrap();
    }
    let event = engine.worker_arrival(root::Event::Worker(root::WorkerInput::Link {
        channel: Token::new(7),
        link: root::Link::Up {
            up: host::LinkUp::Answer {
                run: Token::new(run.task),
                attempt: Token::new(run.attempt),
                answer: host::RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent: 0,
                    ending: host::Ending::Ended { outcome: Box::new([]), work: host::Work { left: None, saved: None } },
                },
            },
            parts: root::Parts { saved: Some(tags.into_boxed()), ..root::Parts::none() },
        },
    }));
    let root::Event::Worker(root::WorkerInput::Link { link: root::Link::Ended { ended, .. }, .. }) = event else {
        panic!("decoded answer")
    };
    assert!(ended.invalid);
    assert_eq!(ended.end, None, "a malformed outcome does not reach the codec when its parts are oversized");
}

#[test]
fn a_completion_passes_new_work_held_at_the_watermark() {
    use jig_domain_host as host;
    use skein_lib::{Token, Wall};
    let (mut service, run) = fixtures::claimed_chat();
    let engine = service.engine.as_mut().expect("engine");
    assert_eq!(engine.env.limits.journal.commits, 3);
    for number in 2..=u64::from(engine.env.limits.watermark) + 2 {
        if root::try_step(&mut engine.domain, &engine.env, fixtures::period(number)).is_err() {
            break;
        }
    }
    let event = engine.worker_arrival(root::Event::Worker(root::WorkerInput::Link {
        channel: Token::new(7),
        link: root::Link::Up {
            up: host::LinkUp::Call {
                contract: 1,
                run: Token::new(run.task),
                attempt: Token::new(run.attempt),
                call: b"held-call".as_slice().into(),
                tool: b"unknown".as_slice().into(),
                writes: false,
                input: Box::new([]),
                deadline: Duration::from_secs(10),
            },
            parts: root::Parts::none(),
        },
    }));
    engine.step(event);
    assert!(engine.blocked && engine.pending.is_some(), "the worker call waits");
    let answer = engine.worker_arrival(root::Event::Worker(root::WorkerInput::Link {
        channel: Token::new(7),
        link: root::Link::Up {
            up: host::LinkUp::Answer {
                run: Token::new(run.task),
                attempt: Token::new(9999),
                answer: host::RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent: 0,
                    ending: host::Ending::Ended { outcome: Box::new([]), work: host::Work { left: None, saved: None } },
                },
            },
            parts: root::Parts::none(),
        },
    }));
    engine.events.push(answer);
    crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    // No store answer has yet relieved the initial pressure. The completion
    // must already have passed the held call, rather than waiting for it.
    assert!(engine.events.is_empty(), "the later completion passes the held call");
    let Some(root::Event::Worker(root::WorkerInput::Call { .. })) = engine.pending.as_deref() else {
        panic!("the new call still waits")
    };
    // Drive the store while holding the returned input. Capture its reply at
    // the root's door; this fixture has no transport channel for that reply.
    let mut call = engine.pending.take();
    for _ in 0..STARTUP_PASSES {
        let input = call.take().expect("the call is still waiting");
        match root::try_step(&mut engine.domain, &engine.env, *input) {
            Ok(()) => break,
            Err(returned) => call = Some(Box::new(returned)),
        }
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    }
    assert!(call.is_none(), "the call is taken after the backlog drains");
    let mut delivered = skein_lib::Queue::with_capacity(32);
    fixtures::settle_root(&mut service, &mut delivered);
    fixtures::settle_root(&mut service, &mut delivered);
    let mut replies = 0_u32;
    for delivery in &delivered {
        if let root::Delivery::Link { down: host::LinkDown::Relayed { call, .. }, .. } = delivery
            && call.as_ref() == b"held-call"
        {
            replies += 1;
        }
    }
    assert_eq!(replies, 1, "the held call is consumed and answered once");
    assert!(service.engine.as_ref().expect("engine").domain.quiescent());
    assert_eq!(service.end(), None);
}

#[test]
fn a_failed_commit_releases_nothing_after_it() {
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().expect("engine");
    let first = engine.domain.deployment().commits.checked_add(1).unwrap();
    root::try_step(&mut engine.domain, &engine.env, fixtures::period(2)).unwrap();
    root::try_step(&mut engine.domain, &engine.env, fixtures::period(3)).unwrap();
    engine
        .store
        .host
        .above
        .push(jig_protocol_store::Event::Failed { number: first, why: jig_protocol_store::CommitFailure::Failed });
    engine
        .store
        .host
        .above
        .push(jig_protocol_store::Event::Committed { number: first.checked_add(1).unwrap(), fill: 0 });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::CommitFailed {
            number: first,
            why: crate::CommitStop::Store(jig_protocol_store::CommitFailure::Failed),
        }))
    );
    assert!(service.engine.as_ref().expect("engine").requests.is_empty(), "later outputs stayed behind the barrier");
    assert!(service.engine.as_ref().expect("engine").store.host.above.is_empty());
}

#[test]
fn a_frame_refusal_stops_with_its_details_and_releases_no_later_output() {
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().expect("engine");
    let number = engine.domain.deployment().commits.checked_add(1).unwrap();
    root::try_step(&mut engine.domain, &engine.env, fixtures::period(2)).unwrap();
    root::try_step(&mut engine.domain, &engine.env, fixtures::period(3)).unwrap();
    engine.store.host.above.push(jig_protocol_store::Event::FrameTooLarge { number, task: 11, bytes: 79, limit: 78 });
    engine
        .store
        .host
        .above
        .push(jig_protocol_store::Event::Committed { number: number.checked_add(1).unwrap(), fill: 0 });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::FrameTooLarge { number, task: 11, bytes: 79, limit: 78 }))
    );
    let engine = service.engine.as_ref().expect("engine");
    assert!(engine.requests.is_empty(), "later outputs stayed behind the existing Uncommitted barrier");
    assert!(engine.store.host.above.is_empty());
}

#[test]
fn kernel_operations_are_routed_back_to_their_owner() {
    use skein_io::kernel::{Complete, Done, Error, Fd, Op, Submit};
    use skein_lib::{Queue, Token};
    let mut kernel = skein_io::kernel::Routes::new(4);
    let mut sockets = Queue::with_capacity(2);
    sockets.push(Submit { op: Token::new(1), kind: Op::Close { fd: Fd::new(6) } });
    let mut output = Queue::with_capacity(4);
    kernel.publish(&mut sockets, &mut output);
    let request = output.pop().expect("socket operation");
    sockets.push(Submit { op: Token::new(2), kind: Op::Cancel { target: Token::new(1) } });
    let complete =
        kernel.complete(Complete { op: request.op, kind: request.kind, result: Ok(Done::Nothing) }, &sockets);
    assert_eq!(complete.op, Token::new(1));
    kernel.publish(&mut sockets, &mut output);
    let cancel = output.pop().expect("cancel after target completion");
    assert_eq!(cancel.kind, Op::Cancel { target: request.op });
    let complete =
        kernel.complete(Complete { op: cancel.op, kind: cancel.kind, result: Err(Error::TooLate) }, &sockets);
    assert_eq!(complete.op, Token::new(2));
    assert_eq!(complete.kind, Op::Cancel { target: Token::new(1) });
}
#[test]
fn an_io_listener_failure_stops_the_engine() {
    let mut service = fixtures::started();
    service
        .process
        .told()
        .push(skein_io::Event::Closed { owner: skein_lib::Token::new(crate::tokens::WORKER_LISTENERS) });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::Listener {
            listener: crate::Listening::Workers,
            address: Some(skein_io::Addr::InProcess(
                skein_io::Name::new(b"workers").expect("configured worker listener")
            )),
            error: None
        }))
    );
}

// Both note scopes and their store replies must fit before the held input is retried.
const OWNER_PASSES: u32 = 16;
const WATCHER: skein_lib::Token = skein_lib::Token::new(17);
// A notes terminal waits behind an earlier deployment mark until Resume.
fn a_notes_page_waiting_for_its_owner() -> crate::Service {
    use skein_lib::{Queue, ReplyTo, Token, Wall};
    let mut service = fixtures::signed_worker();
    service.engine.as_mut().expect("engine").step(root::Event::Party(root::PartyInput::Watch {
        watcher: WATCHER,
        sign_in: 1,
        subject: jig_domain_core::documents::Watched::Frame,
        window: jig_domain_core::documents::Window { rows: 1, after: None },
    }));
    fixtures::settle_root(&mut service, &mut Queue::with_capacity(32));
    service.engine.as_mut().expect("engine").step(root::Event::Party(root::PartyInput::Delivered { watcher: WATCHER }));
    fixtures::settle_root(&mut service, &mut Queue::with_capacity(32));
    service.engine.as_mut().expect("engine").step(root::Event::Party(root::PartyInput::Act {
        act: Box::new({
            let intent = fixtures::chat(1, b"question");
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(101)),
                    sign_in: 1,
                    key: [31; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    // Startup is settled; the created task's preparation now reads its notes.
    for _ in 0..OWNER_PASSES {
        crate::engine::iterate(service.engine.as_mut().expect("engine"), Time::from_nanos(1), Wall::from_nanos(1));
        if let Some(jig_protocol_store::Event::Loaded { .. }) =
            service.engine.as_mut().expect("engine").store.host.above.iter().next()
        {
            let event = service.engine.as_mut().expect("engine").store.host.above.pop().expect("notes page");
            let engine = service.engine.as_mut().expect("engine");
            crate::store::route::up(&mut engine.store.routes, event, &mut engine.store.routed);
            let Some(crate::store::route::Up::Root(event)) = engine.store.routed.pop() else {
                panic!("notes page routed to the root")
            };
            engine.domain.mark_forges();
            engine.step(*event);
            return service;
        }
    }
    panic!("task preparation asks for notes");
}

#[test]
fn an_unwatch_refused_behind_owner_work_is_admitted() {
    use skein_lib::Wall;
    let mut service = a_notes_page_waiting_for_its_owner();
    let engine = service.engine.as_mut().expect("engine");
    engine.step(root::Event::Party(root::PartyInput::Unwatch { watcher: WATCHER }));
    let refused = engine.blocked && engine.pending.is_some();
    for _ in 0..OWNER_PASSES {
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    }
    assert_eq!((refused, engine.pending.is_none(), engine.blocked), (true, true, false));
}

#[test]
fn a_refused_completion_precedes_later_inputs_and_new_work_keeps_its_order() {
    use skein_lib::Wall;
    let mut service = a_notes_page_waiting_for_its_owner();
    let engine = service.engine.as_mut().expect("engine");
    engine.step(fixtures::period(90));
    assert!(engine.pending.is_some(), "new work waits for the earlier owner hand-offs");
    engine.events.push(root::Event::Party(root::PartyInput::Unwatch { watcher: WATCHER }));
    engine.events.push(fixtures::period(91));
    engine.events.push(root::Event::Party(root::PartyInput::Delivered { watcher: WATCHER }));
    crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    assert_held_period(engine.events.iter().next(), 91);
    crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    assert_held_period(engine.events.iter().next(), 91);
    for _ in 0..OWNER_PASSES {
        if engine.pending.is_none() {
            break;
        }
        assert_held_period(engine.pending.as_deref(), 90);
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    }
    assert!(engine.pending.is_none(), "the earlier new input is eventually taken");
    assert_held_period(engine.events.iter().next(), 91);
    for _ in 0..OWNER_PASSES {
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    }
    assert!(engine.pending.is_none() && engine.events.is_empty());
    assert!(engine.end.is_none());
}

fn assert_held_period(event: Option<&root::Event>, expected: u64) {
    let Some(root::Event::Party(root::PartyInput::Period { period, .. })) = event else {
        panic!("the next new input retains its period");
    };
    assert_eq!(*period, expected, "new inputs keep their arrival order");
}

// The service's existing restart fixture drains within 256 iterations.
const STARTUP_PASSES: u32 = 256;

#[test]
fn startup_admission_keeps_no_forge() {
    use skein_lib::{Queue, ReplyTo, Token};
    use temper_engine_domain_forge as forge;
    let mut config = fixtures::engine();
    // An ordinary temper/ branch prefix needs eight authority segments.
    config.jig.limits.core.authority.segments = 8;
    fixtures::fill_files(&mut config);
    let limits = crate::limits::engine(&config.jig.limits, &config.limits).expect("root limits");
    let models = jig_protocol_config::core(&config.jig, [7; 16], 7).settings.models;
    let store = fixtures::memory_store_for(&limits, &config.jig.limits.store, &models);
    let mut service = crate::Service::engine(config, &fixtures::seeds(), None, fixtures::forge_runtime()).unwrap();
    service.engine.as_mut().expect("engine").store = store;
    service.engine.as_mut().expect("engine").store.hold_mark = true;
    for _ in 0..STARTUP_PASSES {
        fixtures::turn(&mut service);
    }
    let engine = service.engine.as_mut().expect("engine");
    assert!(!engine.store.host.mark_durable());
    assert!(engine.clients.starting.is_some());
    let mark = engine.store.held_mark.take().expect("held startup mark");
    engine.store.hold_mark = false;
    engine.store.down(mark).expect("fixture store request admitted");
    // The fixture kernel holds Connect completions, independently of the mark.
    for _ in 0..STARTUP_PASSES {
        fixtures::turn(&mut service);
    }
    let engine = service.engine.as_mut().expect("engine");
    assert!(engine.store.host.mark_durable());
    assert!(engine.domain.ready());
    assert!(engine.clients.starting.is_none());
    assert_eq!(engine.domain.forge_connection(1), forge::Connection::NotConnected);
    engine.step(root::Event::Party(root::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(100)),
        identity: jig_domain_people::Identity {
            key: jig_domain_people::IdentityKey { provider: 1, subject: b"owner-a".as_slice().into() },
            login: b"owner".as_slice().into(),
            name: b"Owner".as_slice().into(),
        },
    }));
    fixtures::settle_root(&mut service, &mut Queue::with_capacity(32));
    service.engine.as_mut().expect("engine").step(startup_adopt(88));
    fixtures::settle_root(&mut service, &mut Queue::with_capacity(32));
    let rows = fixtures::load(&mut service.engine.as_mut().expect("engine").store, root::Range::Forge);
    let mut applications = 0_u32;
    for record in &rows {
        let root::Record::Forge { row } = record else { panic!("forge row: {record:?}") };
        if let forge::Stored::Setting(_) = row.as_ref() {
            continue;
        }
        let forge::Stored::Application { token, outcome, .. } = row.as_ref() else {
            panic!("application row: {row:?}")
        };
        assert_eq!(*token, 1);
        assert_eq!(outcome, &forge::ApplicationOutcome::ForgeRefused(forge::AdoptionRefusal::NoSuchForge));
        applications += 1;
    }
    assert_eq!(applications, 1, "one durable application beside the startup defaults");
    let engine = service.engine.as_mut().expect("engine");
    fixtures::restore_forge(engine, fixtures::forge_record(1));
    engine.step(root::Event::Forge(Box::new(forge::Event::Connection {
        forge: 1,
        state: forge::Connection::Connected { id: 42, login: b"temper".as_slice().into() },
    })));
    fixtures::settle_root(&mut service, &mut Queue::with_capacity(32));
    let engine = service.engine.as_mut().expect("engine");
    engine.step(startup_adopt(89));
    let (repository, op) = startup_locate(engine);
    assert_eq!(repository.forge, 1);
    assert_eq!(
        op,
        skein_forge::api::Op::Read(skein_forge::api::Read::Locate {
            owner: b"acme".as_slice().into(),
            name: b"widget".as_slice().into(),
        })
    );
}

fn startup_locate(engine: &mut crate::engine::Engine) -> (skein_forge::api::Repository, skein_forge::api::Op) {
    for _ in 0..STARTUP_PASSES {
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        if engine.requests.is_empty() {
            engine.step(root::Event::Resume);
            root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        }
        while let Some(request) = engine.requests.pop() {
            match request {
                root::Request::Forge { repository, op, .. } => {
                    return (repository, op);
                }
                root::Request::Party(root::PartyRequest::Deliver(root::Delivery::Application { outcome, .. })) => {
                    panic!("no terminal answer before Locate: {outcome:?}");
                }
                root::Request::Party(_) => {}
                other @ (root::Request::Unsettled(_)
                | root::Request::Bound { .. }
                | root::Request::ForgeKept(_)
                | root::Request::ForgeGone { .. }
                | root::Request::ChoosePlace { .. }
                | root::Request::BoxGroup { .. }
                | root::Request::PlaygroundActs { .. }
                | root::Request::ResetAct { .. }
                | root::Request::BoxRemove { .. }
                | root::Request::MakingCopied { .. }
                | root::Request::SetUp { .. }
                | root::Request::Connect { .. }
                | root::Request::Replace { .. }
                | root::Request::Manifest { .. }
                | root::Request::AdoptAccess { .. }
                | root::Request::WelcomeRepository { .. }
                | root::Request::Reachable { .. }
                | root::Request::Accept { .. }
                | root::Request::LinkStart { .. }
                | root::Request::LinkFinish { .. }
                | root::Request::Install { .. }
                | root::Request::EraseCarried { .. }
                | root::Request::Setup { .. }
                | root::Request::Store(_)
                | root::Request::Worker(_)
                | root::Request::Account(_)
                | root::Request::ToChild(_)
                | root::Request::Busy(_)
                | root::Request::Restarting { .. }
                | root::Request::LimitSettingsCommitted { .. }
                | root::Request::Start { .. }
                | root::Request::StartRefused { .. }
                | root::Request::LayPlayground(_)
                | root::Request::Drained
                | root::Request::Stop) => crate::route::request(engine, other),
            }
        }
        crate::engine::answer(engine);
        engine.domain.reclaim();
    }
    panic!("Connected releases adoption's Locate");
}

fn startup_adopt(key: u8) -> root::Event {
    use skein_lib::{ReplyTo, Token};
    use temper_engine_domain_forge as forge;
    root::Event::Party(root::PartyInput::Application {
        scope: jig_domain_people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(101)),
        sign_in: 1,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: root::Application::Forge(forge::Ask::Adopt(forge::Adoption {
            project: 1,
            home: true,
            forge: 1,
            host: b"forge.example".as_slice().into(),
            owner: b"acme".as_slice().into(),
            name: b"widget".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    })
}

#[test]
fn nothing_leaves_before_the_mark() {
    let previous = fixtures::ready().engine.expect("previous engine");
    let mut service = fixtures::restarting_from(previous);
    service.engine.as_mut().expect("engine").store.hold_mark = true;
    for _ in 0..STARTUP_PASSES {
        fixtures::turn(&mut service);
    }
    assert!(service.links().is_empty(), "no sign-in link is published before startup opens");
    let engine = service.engine.as_mut().expect("engine");
    assert!(engine.store.held_mark.is_some(), "public restore reaches its mark without secret bootstrap");
    assert!(!engine.store.host.mark_durable());
    assert_eq!(engine.accounts.as_ref().expect("accounts").component().startup(0), (false, 0, 0));
    assert_eq!(engine.domain.start_phase(), Some(jig_domain_core::start::Phase::Wires));
    assert!(engine.values.identities.numbers().is_empty(), "restored identities wait for the durable wires");
    assert!(engine.workers.forges.is_empty(), "runtime forges wait for the durable wires");
    assert!(!engine.forge_records.pending.is_empty(), "restored forge records await the mark");
    assert_eq!(engine.store.secret_requests, 0);
    assert!(engine.store.forge_loads.is_empty());
    assert!(!engine.forge_records.done());
    assert!(engine.forge.starts.is_empty());
    assert!(!engine.forge.startup_begun());
    assert!(!engine.setup.startup_restored());
    assert_eq!(engine.clients.secrets.len(), 1, "the public names key waits for the mark");
    assert!(
        !engine.work_pending(Time::from_nanos(1)),
        "a held mark waits for its storage answer: {:?}",
        engine.pending(Time::from_nanos(1))
    );
    let mark = engine.store.held_mark.take().expect("held mark");
    engine.store.hold_mark = false;
    engine.store.down(mark).expect("fixture store request admitted");
    fixtures::restart(&mut service);
    let engine = service.engine.as_ref().expect("engine");
    assert!(engine.store.host.mark_durable());
    assert_eq!(engine.accounts.as_ref().expect("accounts").component().startup(0), (true, 0, 0));
    assert_eq!(engine.store.forge_loads.as_slice(), [None], "one application-secrets pass");
    assert!(engine.forge_records.done());
    assert!(engine.forge.startup_begun());
    assert!(engine.setup.startup_restored());
    let secrets = engine.store.secret_requests;
    for _ in 0..STARTUP_PASSES {
        fixtures::turn(&mut service);
    }
    let engine = service.engine.as_ref().expect("engine");
    assert_eq!(engine.accounts.as_ref().expect("accounts").component().startup(0), (true, 0, 0));
    assert_eq!(engine.store.secret_requests, secrets, "bootstrap is not repeated");
    assert_eq!(engine.store.forge_loads.as_slice(), [None]);
}

#[test]
fn an_absent_jig_byte_budget_does_not_control_direct_engine_startup() {
    let mut settings = fixtures::engine();
    settings.jig.memory = None;
    fixtures::fill_files(&mut settings);
    let memory = settings.limits.root.transcript_memory;
    let service = crate::Service::engine(settings, &fixtures::seeds(), None, fixtures::forge_runtime()).unwrap();
    assert_eq!(service.engine.as_ref().unwrap().env.limits.transcript_memory, memory);
}

#[test]
fn a_zero_byte_budget_refuses_direct_engine_startup() {
    let mut settings = fixtures::engine();
    settings.limits.root.transcript_memory = 0;
    fixtures::fill_files(&mut settings);
    let problems = crate::Service::engine(settings, &fixtures::seeds(), None, fixtures::forge_runtime())
        .err()
        .expect("a zero byte budget refuses direct startup");
    assert_eq!(problems.problems.len(), 1);
    let problem = problems.problems.get(0).unwrap();
    assert_eq!(problem.path, jig_protocol_config::Path::root().member(b"engine").member(b"limits"));
    assert_eq!(problem.what, jig_protocol_config::What::Bound);
}

#[test]
fn a_started_engines_root_uses_the_typed_transcript_memory_limit() {
    let mut settings = fixtures::engine();
    let memory = settings.limits.root.transcript_memory + 1;
    settings.limits.root.transcript_memory = memory;
    fixtures::fill_files(&mut settings);
    let service = crate::Service::engine(settings, &fixtures::seeds(), None, fixtures::forge_runtime()).unwrap();
    assert_eq!(service.engine.as_ref().expect("started engine").env.limits.transcript_memory, memory);
}

#[test]
fn a_cancellation_waiting_unpublished_keeps_its_completed_targets_route() {
    use skein_io::kernel::{Complete, Done, Error, Fd, Op, Submit};
    use skein_lib::{Token, Wall};
    let mut service = fixtures::ready();
    let fd = Fd::new(93);
    service.adopt_signals(fd).unwrap();
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    let mut target = None;
    for _ in 0..service.submissions().len() {
        let submit = service.submissions().pop().unwrap();
        if let Op::ReadSignal { fd: found } = submit.kind
            && found == fd
        {
            target = Some(submit);
        } else {
            service.submissions().push(submit);
        }
    }
    let target = target.expect("the signal source's read reached the kernel");
    while service.submissions().room() > 0 {
        service.submissions().push(Submit { op: Token::new(9000), kind: Op::Close { fd: Fd::new(94) } });
    }
    service.engine.as_mut().unwrap().end = Some(crate::End::Aborted);
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert_eq!(service.submissions().room(), 0);
    assert!(service.pending(Time::ZERO).signals_closing);
    assert!(service.pending(Time::ZERO).raw_submissions > 0, "the cancellation waits unpublished");
    let external = target.op;
    service.completions().push(Complete { op: external, kind: target.kind, result: Err(Error::Cancelled) });
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert!(service.completions().is_empty(), "the target completion reached its owner while its cancellation waited");
    assert!(service.pending(Time::ZERO).signals, "the source still waits for its cancellation terminal");
    while service.submissions().pop().is_some() {}
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    let mut cancel = None;
    for _ in 0..service.submissions().len() {
        let submit = service.submissions().pop().unwrap();
        if let Op::Cancel { target } = submit.kind
            && target == external
        {
            cancel = Some(submit);
        } else {
            if let Op::Close { fd: found } = submit.kind {
                assert_ne!(found, fd, "close waits for the cancel owner");
            }
            service.submissions().push(submit);
        }
    }
    let cancel = cancel.expect("the delayed cancellation retains its target's external route");
    service.completions().push(Complete { op: cancel.op, kind: cancel.kind, result: Err(Error::TooLate) });
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    let mut close = None;
    for _ in 0..service.submissions().len() {
        let submit = service.submissions().pop().unwrap();
        if let Op::Close { fd: found } = submit.kind
            && found == fd
        {
            close = Some(submit);
        } else {
            service.submissions().push(submit);
        }
    }
    let close = close.expect("the cancellation maps back to its source, which can now close");
    service.completions().push(Complete { op: close.op, kind: close.kind, result: Ok(Done::Nothing) });
    crate::iterate(&mut service, Time::ZERO, Wall::EPOCH);
    assert!(!service.pending(Time::ZERO).signals, "the source's owner observes its final close");
}

#[test]
fn a_released_batch_is_routed_before_the_next_release() {
    use crate::engine::{ReleaseObservation, ReleaseTrace};
    use skein_lib::{Queue, Wall};
    let mut service = fixtures::ready();
    let now = Time::from_nanos(1);
    let wall = Wall::from_nanos(1);
    let engine = service.engine.as_mut().expect("engine");
    engine.release_trace = Some(ReleaseTrace::new());
    // An unsigned watch stages an immediate refusal. Period decisions queue
    // commits beside it, so a journal release can return an output and a commit.
    engine.step(root::Event::Party(root::PartyInput::Watch {
        watcher: skein_lib::Token::new(701),
        sign_in: u64::MAX,
        subject: jig_domain_core::documents::Watched::Frame,
        window: jig_domain_core::documents::Window { rows: 1, after: None },
    }));
    engine.step(fixtures::period(2));
    assert!(engine.pending.is_none(), "the watch and first period are admitted");
    engine.events.push(fixtures::period(3));
    engine.events.push(fixtures::period(4));
    crate::iterate(&mut service, now, wall);
    let engine = service.engine.as_ref().expect("engine");
    assert_held_period(engine.events.iter().next(), 4);
    let mut batch_while_waiting = false;
    for observation in &engine.release_trace.as_ref().expect("enabled release recording").observations {
        if let ReleaseObservation::Released { requests, .. } = observation
            && requests.len() > 1
        {
            batch_while_waiting = true;
        }
    }
    assert!(batch_while_waiting, "a multi-request release runs while the later input waits");
    crate::iterate(&mut service, now, wall);
    let engine = service.engine.as_mut().expect("engine");
    assert!(engine.events.is_empty(), "the later admitted input is eventually taken");
    let trace = engine.release_trace.as_mut().expect("enabled release recording");
    let mut expected = Queue::uncapped();
    let mut multi_request_release = None;
    let mut later_release = false;
    while let Some(observation) = trace.observations.pop() {
        match observation {
            ReleaseObservation::Released { ordinal, requests, .. } => {
                assert!(
                    expected.is_empty(),
                    "every request is dispatched before the next release, including empty releases"
                );
                if !requests.is_empty() && multi_request_release.is_some() {
                    later_release = true;
                }
                if requests.len() > 1 {
                    multi_request_release = Some(ordinal);
                }
                for request in requests.into_boxed() {
                    expected.push((ordinal, request));
                }
            }
            ReleaseObservation::Dispatched { ordinal, request } => {
                let (released, original) = expected.pop().expect("dispatch names a recorded release");
                assert_eq!(ordinal, Some(released), "dispatch keeps its release ordinal");
                assert_eq!(request, original, "requests reach routing in release order");
            }
        }
    }
    assert!(expected.is_empty(), "the last released batch is dispatched completely");
    assert!(multi_request_release.is_some(), "the scenario releases more than one request in a batch");
    assert!(later_release, "a later nonempty release exercises the ordering boundary");
    assert_eq!(service.end(), None);
}

#[test]
fn a_root_productive_past_one_quantum_lets_a_waiting_answer_in() {
    use crate::engine::{ReleaseObservation, ReleaseTrace};
    use skein_lib::{Token, Wall};
    // The shipped small profile's scheduling quantum, pinned independently of output limits.
    const QUANTUM: u32 = 22;
    const INPUTS: u32 = 13;
    let mut service = fixtures::ready();
    let engine = service.engine.as_mut().expect("engine");
    // The client staging queues leave the scheduling quantum as the yield point.
    let settings = fixtures::engine();
    *engine.clients = crate::clients::Clients::new(
        &jig_protocol_config::Directories::working(),
        &settings.jig,
        &settings.clients,
        &fixtures::seeds(),
        &settings.limits,
        None,
        None,
        &[],
    )
    .unwrap();
    let mut trace = ReleaseTrace::new();
    // Each routed refusal lets the scripted neighbour ask again. Every cycle
    // uses the real root's admission, journal, release and request routing.
    for watcher in 0..INPUTS {
        trace.inputs.push(root::Event::Party(root::PartyInput::Watch {
            watcher: Token::new(1000 + u64::from(watcher)),
            sign_in: u64::MAX,
            subject: jig_domain_core::documents::Watched::Frame,
            window: jig_domain_core::documents::Window { rows: 1, after: None },
        }));
    }
    engine.step(trace.inputs.pop().expect("first productive input"));
    engine.release_trace = Some(trace);
    engine.store.host.above.push(jig_protocol_store::Event::Ran {
        owner: Token::new(999),
        of: jig_protocol_store::Owner::Application,
        job: "fixture-progress".into(),
        rows: 1,
        commits: 1,
        counts: Box::new([]),
    });
    // Enter the release stage with an answer already waiting; the next service
    // pass must take that answer before another quantum of productive work.
    crate::engine::release(engine);
    let trace = engine.release_trace.as_ref().expect("release trace");
    let mut dispatched = 0;
    for observation in &trace.observations {
        if let ReleaseObservation::Dispatched { .. } = observation {
            dispatched += 1;
        }
    }
    assert_eq!(trace.cycles, QUANTUM, "a productive root yields at its scheduling quantum");
    assert!(dispatched > 0 && dispatched < INPUTS, "root output spans the quantum boundary");
    assert!(!trace.inputs.is_empty(), "more root work remains");
    assert!(engine.ready, "quantum exhaustion leaves the root ready");
    assert_eq!(engine.store.host.above.len(), 1, "the answer waits throughout the first quantum");
    assert!(engine.work_pending(Time::from_nanos(1)), "the yielded root keeps the loop awake");
    crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
    assert!(engine.store.host.above.is_empty(), "the waiting answer is taken between quanta");
    let mut answered = false;
    for note in &engine.notes {
        if let crate::Note::Ran { .. } = note {
            answered = true;
        }
    }
    assert!(answered, "the waiting answer reaches its owner");
    let trace = engine.release_trace.as_ref().expect("release trace");
    assert!(trace.inputs.is_empty(), "the root resumes on the next pass");
    let mut released = 0;
    for observation in &trace.observations {
        if let ReleaseObservation::Released { requests, waiting_answers, .. } = observation
            && !requests.is_empty()
        {
            assert_eq!(*waiting_answers, u32::from(released < dispatched), "answer precedes the next quantum");
            released += 1;
        }
    }
    assert_eq!(released, INPUTS, "all productive inputs are eventually routed");
    assert_eq!(engine.end, None);
}

#[test]
fn an_oversized_startup_page_keeps_its_load_range_and_failed_step_before_switch() {
    let mut service = fixtures::started();
    for _ in 0_u32..16 {
        fixtures::turn(&mut service);
        if store_answered(&service) {
            break;
        }
    }
    let engine = service.engine.as_mut().unwrap();
    let Some(jig_protocol_store::Event::Page { owner, .. }) = engine.store.host.above.pop() else {
        panic!("startup page")
    };
    let header = jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
        temper_engine_domain_world::store::HEADER,
    ));
    let mut rows = skein_lib::List::with_capacity(engine.env.limits.loads.rows + 1);
    for _ in 0..=engine.env.limits.loads.rows {
        rows.push(jig_protocol_store::restore::Item::Row(jig_protocol_store::Row::Jig(header.clone())))
            .expect("one row over demand");
    }
    let rows = rows.into_boxed();
    engine.store.host.above.push(jig_protocol_store::Event::Page { owner, items: rows, next: None });
    for _ in 0_u32..256 {
        fixtures::turn(&mut service);
        if service.end().is_some() {
            break;
        }
    }
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::RestorePage {
            range: crate::RestoreRangeKind::Deployment,
            failure: None,
        }))
    );
    let engine = service.engine.as_ref().unwrap();
    assert_eq!(engine.domain.start_phase(), Some(jig_domain_core::start::Phase::LoadCore));
    assert!(!engine.domain.ready());
    assert!(engine.store.routes.idle());
}

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "the injected durable fixture set exceeds the unchanged configured table limit"
)]
fn a_forge_fit_failure_reaches_the_typed_start_ending_before_switch() {
    use temper_engine_domain_forge as forge;
    for pending in [false, true] {
        let mut previous = fixtures::ready().engine.unwrap();
        let limit = previous.env.limits.forge.bindings;
        let mut writes = Vec::new();
        for number in 0..=limit {
            writes.push(root::Write::Save(root::Record::Forge {
                row: Box::new(forge::Stored::Binding {
                    address: number.to_be_bytes().as_slice().into(),
                    subject: Box::new([]),
                }),
            }));
        }
        fixtures::commit(&mut previous.store, 1, writes.into_boxed_slice());
        previous.store.host.above.pop().expect("fixture commit answered");
        let mut service = fixtures::restarting_from(previous);
        // Model the generation flag supplied by the store's open terminal; refusal precedes switching it.
        service.engine.as_mut().unwrap().store.pending_generation = pending;
        for _ in 0_u32..512 {
            fixtures::turn(&mut service);
            if service.end().is_some() {
                break;
            }
        }
        let failure = forge::RestoreFit {
            family: Some(forge::RecordKind::Binding),
            set: forge::RestoreSet::Rows(forge::RecordKind::Binding),
            held: u64::from(limit),
            additional: 1,
            limit: u64::from(limit),
        };
        let expected = crate::End::Stopped(crate::Stop::ForgeFit {
            phase: Some(jig_domain_core::start::Phase::RestoreConnector { connector: 1 }),
            failure,
        });
        assert_eq!(service.end(), Some(&expected));
        let engine = service.engine.as_ref().unwrap();
        assert!(!engine.store.host.mark_durable());
        assert_eq!(engine.domain.start_phase(), Some(jig_domain_core::start::Phase::RestoreConnector { connector: 1 }));
        assert!(!engine.domain.ready());
        assert_eq!(engine.domain.forge_fit_failure(), Some(&failure));
        assert_eq!(engine.store.pending_generation, pending, "no switch");
    }
}

#[test]
fn unreadable_temper_rows_refuse_restart_by_their_row_key_before_switch() {
    use jig_protocol_store as store;
    use temper_engine_domain_forge as forge;
    let key = temper_protocol_store::keys::encode(&forge::Key::Flight { task: 3, entry: 8 }, u32::MAX).unwrap();
    let valid = temper_protocol_store::records::encode(&forge::Stored::Flight { task: 3, entry: 8 });
    let mut trailing = skein_lib::Writer::new(valid.len() + 1);
    trailing.put(&valid).unwrap();
    trailing.put(&[0]).unwrap();
    let mismatched = temper_protocol_store::records::encode(&forge::Stored::Flight { task: 3, entry: 9 });
    for value in [Box::from([255]), trailing.finish(), mismatched] {
        let mut previous = fixtures::ready().engine.unwrap();
        let mut header = previous.domain.deployment();
        header.commits += 1;
        previous.store.host.ask(store::Request::Commit {
            number: header.commits,
            writes: Box::new([
                store::Write::Save(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
                store::Write::Put { key: key.clone(), value },
            ]),
        });
        let Some(store::Event::Committed { .. }) = previous.store.host.above.pop() else {
            panic!("unreadable fixture committed")
        };
        let mut service = fixtures::restarting_from(previous);
        service.engine.as_mut().unwrap().store.pending_generation = true;
        for _ in 0_u32..512 {
            fixtures::turn(&mut service);
            if service.end().is_some() {
                break;
            }
        }
        let expected = crate::End::Stopped(crate::Stop::StoreRow {
            row: crate::UnreadableRow { key: key.clone(), lowered: None },
        });
        assert_eq!(service.end(), Some(&expected));
        let engine = service.engine.as_ref().unwrap();
        assert!(!engine.domain.ready());
        assert!(!engine.store.host.mark_durable());
        assert!(engine.store.pending_generation, "refused before switch");
        assert!(engine.store.routes.idle(), "no further load");
    }
}

#[test]
fn an_undecodable_startup_row_keeps_the_store_family_and_key() {
    use jig_protocol_store as store;
    use skein_lib::{Env, Queue, Token, Wall};
    let mut previous = fixtures::started().engine.unwrap();
    let mut header = previous.domain.deployment();
    header.commits = 1;
    previous.store.host.ask(store::Request::Commit {
        number: 1,
        writes: Box::new([store::Write::Save(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
            header,
        )))]),
    });
    let Some(store::Event::Committed { .. }) = previous.store.host.above.pop() else {
        panic!("format and header commit")
    };
    let application = previous.env.limits;
    let models = previous.domain.models();
    let names = store::codec::names(models);
    let (_, _, profile) = fixtures::store_limits();
    let checked = crate::store::limits(&application, &application.forge, &profile).unwrap();
    let limits = checked.limits();
    let codec = checked.codec();
    let families = temper_protocol_store::application(&application.forge, application.tasks.spec_bytes).unwrap();
    let mut maps = previous.store.host.component.into_stores();
    header.commits = maps.store.last().checked_add(1).unwrap();
    let key =
        store::keys::encode(&jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Live(9)), limits.store.key).unwrap();
    let header = jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header));
    let mut above = Queue::uncapped();
    let mut below = Queue::uncapped();
    skein_kv::down(
        &mut maps.store,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.store },
        skein_kv::Request::Commit {
            owner: Token::new(1),
            ops: Box::new([
                skein_kv::Op::Put {
                    key: store::keys::encode(&header.key(), limits.store.key).unwrap(),
                    value: store::codec::encode(&header, codec, &names).unwrap(),
                },
                skein_kv::Op::Put { key: key.clone(), value: Box::new([255]) },
            ]),
        },
        &mut above,
        &mut below,
    );
    let Some(skein_kv::Event::Committed { .. }) = above.pop() else { panic!("fixture commit") };
    assert!(below.is_empty());
    let mut reopened = fixtures::memory_store();
    reopened.host.component = store::Store::over(&checked, families, models, maps);
    reopened.fixture_admission = Some(Box::new(fixtures::StoreAdmission { root: application, profile, checked }));
    let reopened = fixtures::reopened_store(reopened, &application);
    let mut service = fixtures::start_with_store(&[(1, 100)], Some(reopened));
    for _ in 0_u32..256 {
        fixtures::turn(&mut service);
        if service.end().is_some() {
            break;
        }
    }
    assert_eq!(
        service.end(),
        Some(&crate::End::Stopped(crate::Stop::RestorePage {
            range: crate::RestoreRangeKind::Tasks,
            failure: Some(store::restore::Failure {
                cause: store::restore::Cause::Decode(store::restore::DecodeFailure::Value),
                row: Some(store::restore::RowSite {
                    family: Some(store::Family::Tasks),
                    key_bytes: skein_lib::len_u64(key.len()),
                    key,
                    truncated: false,
                }),
            }),
        }))
    );
}

fn retired_setting(key: temper_engine_domain_forge::settings::SettingKey) -> (Box<[u8]>, Box<[u8]>) {
    use temper_engine_domain_forge::{Key, settings::SettingSlot};
    use temper_protocol_store::v25::{self as w, Record};
    let slot = match key.slot {
        SettingSlot::Default => w::SettingSlot::Default,
        SettingSlot::Change => w::SettingSlot::Change,
        SettingSlot::Replaced(number) => w::SettingSlot::Replaced(w::Number { number }),
        SettingSlot::Proposal(number) => w::SettingSlot::Proposal(w::Number { number }),
    };
    let value = Box::new(w::SizedValue { value: w::SettingValue::Charter(w::CharterValue { number: 6 }), size: 4 });
    let row =
        w::SettingRow { kind: key.kind, scope: key.scope, number: key.number, slot, edit: w::SettingEdit::Set(value) };
    let row = w::Row { value: w::Value::Setting(row) };
    let bytes = row.encode(&w::CEILINGS).unwrap();
    (temper_protocol_store::keys::encode(&Key::Setting(key), u32::MAX).unwrap(), bytes)
}

#[test]
fn a_retired_stored_charter_refuses_start_before_switch() {
    use jig_protocol_store as store;
    use temper_engine_domain_forge::settings::{SettingKey, SettingSlot};
    for key in [
        SettingKey { kind: 3, scope: 0, number: 3, slot: SettingSlot::Change },
        SettingKey { kind: 3, scope: 0, number: 3, slot: SettingSlot::Replaced(2) },
    ] {
        let mut previous = fixtures::ready().engine.unwrap();
        let mut header = previous.domain.deployment();
        header.commits += 1;
        let (stored_key, value) = retired_setting(key);
        previous.store.host.ask(store::Request::Commit {
            number: header.commits,
            writes: Box::new([
                store::Write::Save(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
                store::Write::Put { key: stored_key, value },
            ]),
        });
        let Some(store::Event::Committed { .. }) = previous.store.host.above.pop() else { panic!("fixture committed") };
        let mut service = fixtures::restarting_from(previous);
        service.engine.as_mut().unwrap().store.pending_generation = true;
        for _ in 0_u32..512 {
            fixtures::turn(&mut service);
            if service.end().is_some() {
                break;
            }
        }
        assert_eq!(service.end(), Some(&crate::End::Stopped(crate::Stop::Setting(key))));
        let engine = service.engine.as_ref().unwrap();
        assert!(!engine.domain.ready());
        assert!(engine.store.pending_generation, "refused before switching generations");
    }
}

#[test]
fn local_defaults_to_twelve_places_with_room_in_the_fleet() {
    let mut engine = fixtures::engine().jig;
    engine.limits.core.fleet.slots = 32;
    let core = crate::system::core_config(&engine, &fixtures::seeds());
    let [local] = core.defaults.workers.as_ref() else { panic!("one in-process worker") };
    assert_eq!(local.name.as_ref(), b"local");
    assert_eq!(local.places, 12);
}

#[test]
fn the_box_restores_local_and_an_engine_alone_has_no_default_worker() {
    let mut service = fixtures::ready();
    let workers = service.engine.as_ref().expect("engine").workers.host.component.workers();
    assert_eq!(
        workers,
        &[jig_domain_core::settings::WorkerSetting {
            number: 1,
            name: b"local".as_slice().into(),
            places: 4,
            digest: None,
            withdrawn: false,
        }]
    );
    let record = fixtures::get(
        &mut service,
        jig_domain_core::Key::Core(jig_domain_core::CoreKey::Settings(jig_domain_core::settings::Key::Default(
            jig_domain_core::settings::Setting::Worker(1),
        ))),
    );
    let Some(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
        jig_domain_core::settings::Record::Default { default, .. },
    ))) = record
    else {
        panic!("first start stored the default worker")
    };
    let jig_domain_core::settings::Value::Worker(worker) = default.value else { panic!("worker value") };
    assert_eq!(worker.name.as_ref(), b"local");
    assert_eq!(worker.places, 4);
    let mut alone = fixtures::engine().jig;
    alone.hosts.listener =
        Box::new([jig_protocol_config::Address::Addr(skein_io::Addr::Ip(([127, 0, 0, 1], 0).into()))]);
    assert!(crate::system::core_config(&alone, &fixtures::seeds()).defaults.workers.is_empty());
}
