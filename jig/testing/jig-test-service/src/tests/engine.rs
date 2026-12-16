use super::fixtures;
use crate::{End, Stop};
use jig_domain_core as core;
use jig_domain_core::engine::application;
use jig_domain_link::{Bounds, EndpointBound, Hello};
use jig_protocol_accounts::table::{Scheme, Value};
use jig_protocol_engine_workers::{self as engine, GrantValue};
use jig_protocol_store::Event as StoreEvent;
use jig_test_domain::test_support as domain_test;
use skein_lib::Secret;

#[test]
fn the_restart_asks_one_load_at_a_time() {
    use core::start::Phase;
    let mut service = fixtures::started(&fixtures::engine_document());
    fixtures::turn(&mut service);
    let engine = fixtures::engine(&mut service);
    assert_eq!(engine.store.host.above.len(), 1);
    let Some(StoreEvent::Page { owner, items, next }) = engine.store.host.above.pop() else {
        panic!("restart load completed by the real store");
    };
    assert_eq!(items.len(), 0);
    assert_eq!(next, None);
    engine.store.host.above.push(StoreEvent::Page { owner, items, next });
    fixtures::turn(&mut service);
    let engine = fixtures::engine(&mut service);
    let Some(committed @ StoreEvent::Committed { .. }) = engine.store.host.above.pop() else {
        panic!("start writes commit first");
    };
    assert_eq!(engine.store.host.above.len(), 0);
    engine.store.host.above.push(committed);
    let mut phases = skein_lib::List::with_capacity(5);
    phases.push(Phase::LoadCore).expect("phase count");
    for _ in 0..64_u32 {
        fixtures::turn(&mut service);
        let engine = fixtures::engine(&mut service);
        let mut pages = 0_u32;
        for event in &engine.store.host.above {
            if let StoreEvent::Page { .. } = event {
                pages = pages.checked_add(1).expect("bounded pages");
            }
        }
        assert!(pages <= 1, "one page outstanding in the selected phase");
        if pages == 1 {
            let phase = engine.domain.start_phase().expect("page has a phase");
            if phases.last() != Some(&phase) {
                phases.push(phase).expect("phase count");
            }
        }
        if engine.domain.ready() {
            break;
        }
    }
    assert_eq!(
        phases.as_slice(),
        [
            Phase::LoadCore,
            Phase::LoadInbox,
            Phase::RestoreConnector { connector: 1 },
            Phase::RestoreConnector { connector: 2 },
            Phase::Sweep,
        ]
    );
    assert!(fixtures::engine(&mut service).domain.ready());
    assert!(fixtures::engine(&mut service).store.host.mark_durable());
}

#[test]
fn sweep_rows_wait_for_each_erase_continuation() {
    use core::start::Phase;
    use jig_domain_people as people;
    use jig_protocol_store::{Row, restore::Item};
    let mut service = fixtures::started(&fixtures::engine_document());
    for _ in 0..64_u32 {
        fixtures::turn(&mut service);
        if fixtures::engine(&mut service).domain.start_phase() == Some(Phase::Sweep) {
            break;
        }
    }
    let engine = fixtures::engine(&mut service);
    assert_eq!(engine.domain.start_phase(), Some(Phase::Sweep));
    let Some(StoreEvent::Page { owner, .. }) = engine.store.host.above.pop() else {
        panic!("sweep page");
    };
    // Two expired rows in one terminal page each demand their own erase decision.
    let items = [7, 8].map(|number| {
        Item::Row(Row::Jig(core::Record::People(people::Stored::SignIn {
            number,
            person: 1,
            expires: skein_lib::Wall::EPOCH,
        })))
    });
    engine.store.host.above.push(StoreEvent::Page { owner, items: Box::new(items), next: None });
    for _ in [7_u64, 8] {
        let mut committed = None;
        for _ in 0..64_u32 {
            fixtures::turn(&mut service);
            if let Some(event) = fixtures::engine(&mut service).store.host.above.pop() {
                let event @ StoreEvent::Committed { .. } = event else {
                    panic!("one erase commit before another row or EOF: {event:?}");
                };
                committed = Some(event);
                break;
            }
        }
        let committed = committed.expect("sweep erase commits");
        for _ in 0..2_u32 {
            fixtures::turn(&mut service);
            let engine = fixtures::engine(&mut service);
            assert!(engine.store.host.above.is_empty(), "no younger erase or page while durability is withheld");
            assert_eq!(engine.domain.start_phase(), Some(Phase::Sweep));
            assert!(!engine.domain.ready());
        }
        fixtures::engine(&mut service).store.host.above.push(committed);
    }
    for _ in 0..64_u32 {
        fixtures::turn(&mut service);
        if fixtures::engine(&mut service).domain.ready() {
            break;
        }
    }
    assert!(fixtures::engine(&mut service).domain.ready());
    assert_eq!(service.end(), None);
}

#[test]
fn each_connectors_fresh_reads_finish_after_the_start_opens() {
    use core::start::Phase;
    let document = fixtures::with(&fixtures::accounts_document(),
        br#"{"prefix":["one"],"resources":[]},{"prefix":["two"],"resources":[]}"#,
        br#"{"prefix":["one"],"resources":[{"path":["one","a"],"state":1},{"path":["one","b"],"state":2}]},{"prefix":["two"],"resources":[{"path":["two","a"],"state":3}]}"#);
    let mut service = fixtures::started(&document);
    let mut phases = skein_lib::List::with_capacity(2);
    for _ in 0..64_u32 {
        fixtures::turn(&mut service);
        let engine = fixtures::engine(&mut service);
        if engine.domain.start_phase() == Some(Phase::Sweep) {
            // This fixture supplies no expired people rows in its sweep.
            if let Some(StoreEvent::Page { owner, .. }) = engine.store.host.above.pop() {
                engine.store.host.above.push(StoreEvent::Page { owner, items: Box::new([]), next: None });
            }
        }
        for event in &engine.events {
            if let jig_test_domain::Event::Connector {
                number,
                event: jig_test_connector::Event::System(jig_test_connector::SystemEvent::Fact { .. }),
            } = event
            {
                assert!(engine.domain.ready(), "the engine opens before fresh reads answer");
                if !phases.as_slice().contains(number) {
                    phases.push(*number).expect("two connectors");
                }
            }
        }
        if domain_test::core_mut(&mut engine.domain).caught_up(1)
            && domain_test::core_mut(&mut engine.domain).caught_up(2)
        {
            break;
        }
    }
    assert_eq!(phases.as_slice(), [1, 2]);
    assert!(fixtures::engine(&mut service).domain.ready());
    assert!(domain_test::core_mut(&mut fixtures::engine(&mut service).domain).caught_up(1));
    assert!(domain_test::core_mut(&mut fixtures::engine(&mut service).domain).caught_up(2));
    assert_eq!(service.end(), None);
}

fn period(driven: &mut fixtures::Driven, number: u64) {
    driven.application(application::In::Period { project: 1, period: number, budget: 100, next: None });
}

// Offer real work with commit answers withheld until admission returns the
// probe. One writing period contributes at least one backlog entry.
fn fill_to_watermark(driven: &mut fixtures::Driven) -> u64 {
    let watermark = fixtures::engine(&mut driven.service).env.limits.watermark;
    let first_period = 2; // Driven::started has already committed period 1.
    let last_probe = u64::from(watermark).checked_add(first_period).expect("fixture periods fit");
    for number in first_period..=last_probe {
        period(driven, number);
        if let Some(event) = driven.busy.pop() {
            let jig_test_domain::Event::Engine(core::Event::Application(application::In::Period { period, .. })) =
                *event
            else {
                panic!("the period probe is returned at the watermark");
            };
            return period;
        }
    }
    panic!("admission returns a probe at the watermark");
}

#[test]
fn a_store_answer_is_taken_at_the_watermark() {
    // Small profile: 3 commits + 256 door outputs; answering one and
    // admitting its retry leaves the same 259 commits pending.
    const PENDING_COMMITS: u32 = 259;
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    let next_period = fill_to_watermark(&mut driven);
    let first = driven.commit_asked();
    driven.commit(first);
    assert_eq!(fixtures::engine(&mut driven.service).store.host.above.len(), 0);
    period(&mut driven, next_period);
    assert_eq!(driven.commits.len(), PENDING_COMMITS);
}

#[test]
fn a_party_request_is_returned_busy_at_the_watermark() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    let _next_period = fill_to_watermark(&mut driven);
    driven.chat(101, b"retained");
    let event = driven.busy.pop().expect("unadmitted party input");
    let jig_test_domain::Event::Engine(core::Event::Party(core::engine::party::In::Act {
        act, carrying: None, ..
    })) = *event
    else {
        panic!("busy returns the same party request");
    };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.into_boxed().into_iter().next()
    else {
        panic!("same chat request");
    };
    assert_eq!(batch[0].words.as_ref(), b"retained");
}

#[test]
fn a_commit_leaves_in_the_iteration_that_made_it() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    period(&mut driven, 2);
    assert_eq!(driven.commits.len(), 1);
}

#[test]
fn a_failed_commit_releases_nothing_after_it() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    driven.chat(101, b"one");
    let first = driven.commit_asked();
    driven.chat(102, b"two");
    let second = driven.commit_asked();
    driven.fail(first);
    driven.commit(second);
    assert_eq!(driven.released_to_parties(), 0);
    assert_eq!(fixtures::engine(&mut driven.service).store.host.above.len(), 0);
    assert_eq!(driven.end(), Some(&End::Stopped(Stop::CommitFailed { number: first })));
}

#[test]
fn a_frame_refusal_keeps_the_reference_uncommitted_stop_barrier() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    driven.chat(101, b"one");
    let first = driven.commit_asked();
    driven.chat(102, b"two");
    let second = driven.commit_asked();
    fixtures::engine(&mut driven.service).store.host.above.push(jig_protocol_store::Event::FrameTooLarge {
        number: first,
        task: 11,
        bytes: 79,
        limit: 78,
    });
    driven.commit(second);
    assert_eq!(driven.released_to_parties(), 0);
    assert_eq!(fixtures::engine(&mut driven.service).store.host.above.len(), 0);
    assert_eq!(driven.end(), Some(&End::Stopped(Stop::CommitFailed { number: first })));
}

#[test]
fn the_service_waits_while_its_load_is_outstanding() {
    let mut service = fixtures::started(&fixtures::engine_document());
    fixtures::turn(&mut service);
    let _held = fixtures::engine(&mut service).store.host.above.pop().expect("hold the actual load terminal");
    assert!(!service.work_pending(skein_lib::Time::from_nanos(1)), "waiting for the store is not work");
}

#[test]
fn startup_io_does_not_advertise_an_engine_deadline() {
    let mut service = fixtures::started(&fixtures::engine_document());
    let engine = fixtures::engine(&mut service);
    let now = engine.env.now;
    assert_ne!(engine.next_deadline(), Some(now), "the engine cannot run before the store opens");
}

#[test]
fn a_held_commit_parks_until_the_store_answers() {
    use jig_domain_people::{Outcome, Reply};
    use skein_lib::Time;
    const CHAT: u64 = 101;
    const ELAPSED: Time = Time::from_nanos(2); // One tick after the fixture signs in.
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    let Some(Reply::SignedIn { expires, .. }) = driven.reply.take() else { panic!("fixture sign-in") };
    driven.chat(CHAT, b"wait for the store");
    let number = driven.commit_asked();

    let engine = fixtures::engine(&mut driven.service);
    // The wall clock jumps to the sign-in expiry while the commit is held.
    engine.env.now = ELAPSED;
    engine.env.wall = expires;
    assert_eq!(
        core::engine::due(engine.domain.engine(), ELAPSED, expires, core::engine::Admit::All),
        Some(core::Timer::People),
        "the sign-in timer is due"
    );
    if let Some(deadline) = engine.next_deadline() {
        assert!(deadline > ELAPSED, "the engine waits for durability");
    }
    assert!(!engine.work_pending(ELAPSED));
    assert_eq!(driven.reply, None);

    let committed = driven.terminal(number);
    fixtures::engine(&mut driven.service).store.host.above.push(committed);
    crate::iterate(&mut driven.service, ELAPSED, expires);
    let engine = fixtures::engine(&mut driven.service);
    let Some(crate::PartyOutput::Held(jig_test_domain::Delivery::Party(core::engine::party::Out::Reply {
        reply: Reply::Outcome(Outcome::Created { .. }),
        ..
    }))) = engine.parties_out().pop()
    else {
        panic!("the durable chat is acknowledged");
    };
    crate::iterate(&mut driven.service, ELAPSED, expires);
    let engine = fixtures::engine(&mut driven.service);
    assert_ne!(
        core::engine::due(engine.domain.engine(), ELAPSED, expires, core::engine::Admit::All),
        Some(core::Timer::People),
        "the sign-in timer fires after the store answers"
    );
}

#[test]
fn a_store_answer_is_work_with_party_outputs_at_the_watermark() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    period(&mut driven, 2);
    let number = driven.commit_asked();
    let terminal = driven.terminal(number);
    let engine = fixtures::engine(&mut driven.service);
    for _ in 0..engine.env.limits.watermark {
        engine.parties_out().push(crate::PartyOutput::Busy(Box::new(jig_test_domain::Event::Engine(
            core::Event::Application(application::In::Period { project: 1, period: 3, budget: 100, next: None }),
        ))));
    }
    engine.store.host.above.push(terminal);
    assert!(driven.service.work_pending(skein_lib::Time::from_nanos(1)));
    fixtures::turn(&mut driven.service);
    assert_eq!(fixtures::engine(&mut driven.service).store.host.above.len(), 0);
}

fn path() -> jig_test_connector::Path {
    let mut segments = skein_lib::List::with_capacity(1);
    segments.push(b"one".as_slice().into()).expect("one segment");
    jig_test_connector::Path::new(segments, 8).expect("fixture path")
}
fn effect(target: u64) -> jig_test_connector::Effect {
    jig_test_connector::Effect {
        kind: 1,
        resources: Box::new([path()]),
        purpose: 1,
        condition: None,
        target,
        state: target,
    }
}
fn key() -> jig_test_connector::Key {
    jig_test_connector::Key {
        deployment: [1; 16],
        task: 1,
        purpose: 1,
        origin: jig_test_connector::Purpose::Call { attempt: 1, completion: 1, position: 1 },
    }
}
#[test]
fn the_system_applies_an_effect_and_reads_it_back() {
    use jig_test_connector::{ApplyResult, Fact, Form, Origin, Recovery, SystemEvent, SystemRequest};
    let mut system = crate::system::System::new(2, 2);
    assert_eq!(
        system.answer(SystemRequest::Apply {
            entry: 1,
            attempt: 1,
            key: key(),
            effect: effect(7),
            form: Form::Set,
            recovery: Recovery::Keyed
        }),
        SystemEvent::Applied { entry: 1, attempt: 1, result: ApplyResult::Made { state: 7 } }
    );
    assert_eq!(
        system.answer(SystemRequest::ReadFact { resource: path(), observed: skein_lib::Wall::EPOCH }),
        SystemEvent::Fact {
            resource: path(),
            fact: Fact { state: Some(7), observed: skein_lib::Wall::EPOCH, pending: false },
            origin: Origin::Own
        }
    );
}

#[test]
fn a_keyed_retry_keeps_the_first_result() {
    use jig_test_connector::{ApplyResult, Form, Recovery, SystemEvent, SystemRequest};
    let mut system = crate::system::System::new(2, 2);
    let _first = system.answer(SystemRequest::Apply {
        entry: 1,
        attempt: 1,
        key: key(),
        effect: effect(7),
        form: Form::Set,
        recovery: Recovery::Keyed,
    });
    assert_eq!(
        system.answer(SystemRequest::Apply {
            entry: 1,
            attempt: 2,
            key: key(),
            effect: effect(9),
            form: Form::Set,
            recovery: Recovery::Keyed
        }),
        SystemEvent::Applied { entry: 1, attempt: 2, result: ApplyResult::Made { state: 7 } }
    );
}

#[test]
fn a_call_is_decoded_and_one_that_does_not_is_answered_an_error() {
    let config = fixtures::config();
    let mut tools = tools(&config);
    let rows: [(&[u8], Option<&[u8]>); 3] = [
        (br#"{"target":3,"reason":"no longer needed"}"#, None),
        (br#"{"target":3}"#, Some(b"cancel: the field reason is missing")),
        (b"broken", Some(b"cancel: the input is malformed")),
    ];
    for (input, error) in rows {
        let call = decode_call(&mut tools, input);
        match error {
            None => {
                let core::engine::host::Decoded::Act { completion, position, op, carrying: None } = call.decoded else {
                    panic!("named action")
                };
                assert_eq!((call.run.raw(), call.attempt.raw(), completion, position), (2, 3, 7, 2));
                let jig_domain_contract::ops::Op::Cancel { task: target, .. } = *op else { panic!("cancel action") };
                assert_eq!(target, 3);
            }
            Some(expected) => {
                let core::engine::host::Decoded::Answered(answer) = call.decoded else { panic!("call error") };
                assert_eq!(answer, core::SettledAnswer::Host { error: true, body: expected.into() });
            }
        }
    }
}

fn encoded_assignment(
    attempt: u64,
    answered: Box<[core::Settled]>,
) -> (jig_domain_host::Assignment, Box<[Option<GrantValue>]>) {
    let config = fixtures::config();
    let workers = fixtures::workers(&config);
    let values = fixtures::values();
    let mut assignment = fixtures::assignment(&config);
    assignment.attempt = attempt;
    assignment.answered = answered;
    let event = workers
        .encoded_assignment(skein_lib::Time::ZERO, skein_lib::Token::new(17), assignment, &values)
        .expect("assignment encoded");
    let jig_protocol_engine_workers::Event::Down {
        channel,
        down: jig_domain_host::LinkDown::Assign { assignment },
        values,
        ..
    } = event
    else {
        panic!("worker assignment");
    };
    assert_eq!(channel, skein_lib::Token::new(17));
    (assignment, values)
}
#[test]
fn a_missing_charter_endpoint_still_refuses_an_assignment() {
    let config = fixtures::config();
    let mut workers = fixtures::workers(&config);
    let mut assignment = fixtures::assignment(&config);
    assignment.run.policy.model.endpoint = u32::MAX;
    let (task, attempt) = (assignment.task, assignment.attempt);
    let channel = skein_lib::Token::new(17);
    let mut events = skein_lib::Queue::uncapped();
    workers.assignment(
        skein_lib::Time::ZERO,
        channel,
        assignment,
        &fixtures::values(),
        &mut tools(&config),
        &mut events,
    );
    let Some(jig_test_domain::Event::Answer { channel: found, task: run, attempt: tried, end, .. }) = events.pop()
    else {
        panic!("the unencodable charter ends its own attempt");
    };
    assert_eq!((found, run, tried), (channel, task, attempt));
    assert_eq!(end, jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Invalid));
    assert!(events.is_empty());
}

#[test]
fn an_assignment_leaves_with_its_charter_encoded_and_grants_filled() {
    let (assignment, grants) = encoded_assignment(3, Box::default());
    let decoded = smith_protocol_channel::decode_charter(
        &assignment.assignment.charter,
        &jig_protocol_charter::limits(),
        &fixtures::endpoints(),
    )
    .expect("charter decodes");
    assert_eq!(decoded.instructions.as_ref(), b"fixture contents");
    assert_eq!(decoded.brief.sections.len(), 2);
    assert_eq!(decoded.brief.sections[0].title.as_ref(), b"Task");
    assert_eq!(decoded.brief.sections[0].text.as_ref(), b"Make a report");
    assert_eq!(decoded.brief.sections[1].title.as_ref(), b"Results");
    assert_eq!(decoded.brief.sections[1].text.as_ref(), b"Prior result");
    assert_eq!(grants.len(), 2);
    let Some(GrantValue::Credential { scheme: engine::Scheme::Bearer, token }) = &grants[0] else {
        panic!("a bearer account grant");
    };
    assert_eq!(token.expose(), fixtures::TOKEN);
    let Some(GrantValue::Application { secret }) = &grants[1] else { panic!("an application grant") };
    assert_eq!(secret.expose(), b"application-token");
}
#[test]
fn each_scheme_reaches_the_engine_s_grant_value() {
    use jig_domain_link::{Form, Grant};
    use skein_lib::{Duration, Time};
    for (scheme, expected) in [(Scheme::Bearer, ("bearer", b"".as_slice())), (Scheme::Key, ("key", b"".as_slice()))] {
        let mut values = fixtures::values();
        let value = Value { token: Secret::new(fixtures::TOKEN.into()), scheme };
        values.accounts.granted(1, 2, value, Time::from_nanos(1)).expect("room");
        let grant = Grant {
            form: Form::Credential(jig_domain_link::Scheme::Bearer),
            account: 1,
            generation: 2,
            valid: Duration::from_secs(1),
        };
        let grants = values.grants(&[grant], Time::ZERO);
        let found = match &grants[0] {
            Some(GrantValue::Credential { scheme: engine::Scheme::Bearer, token }) => ("bearer", token, b"".as_slice()),
            Some(GrantValue::Credential { scheme: engine::Scheme::Key, token }) => ("key", token, b"".as_slice()),
            Some(GrantValue::Application { .. } | GrantValue::Program { .. }) | None => panic!("an account grant"),
        };
        assert_eq!((found.0, found.1.expose(), found.2), (expected.0, fixtures::TOKEN, expected.1));
    }
}
#[test]
fn a_grant_whose_generation_the_table_lacks_is_left_out() {
    use jig_domain_link::{Form, Grant};
    use skein_lib::{Duration, Time};
    let values = fixtures::values();
    for (form, generation, time) in [
        (Form::Credential(jig_domain_link::Scheme::Bearer), 2, Time::ZERO),
        (Form::Credential(jig_domain_link::Scheme::Bearer), 1, Time::from_nanos(120_000_000_000)),
        (Form::Application, 2, Time::ZERO),
    ] {
        let grants = values.grants(&[Grant { form, account: 1, generation, valid: Duration::from_secs(1) }], time);
        assert_eq!(grants.len(), 1);
        assert!(grants[0].is_none());
    }
}
#[test]
fn application_grants_keep_the_two_newest_generations_per_number() {
    use jig_domain_link::{Form, Grant};
    use skein_lib::{Duration, Secret, Time};
    let mut values = fixtures::values();
    for (number, generation, value) in [
        (2, 1, b"other".as_slice()),
        (1, 3, b"third".as_slice()),
        (1, 2, b"second".as_slice()),
        (1, 1, b"stale".as_slice()),
        (1, 3, b"replacement".as_slice()),
    ] {
        values.put_application(number, generation, Secret::new(value.into()));
    }
    for (number, generation, expected) in [
        (1, 1, None),
        (1, 2, Some(b"second".as_slice())),
        (1, 3, Some(b"replacement".as_slice())),
        (1, 4, None),
        (2, 1, Some(b"other".as_slice())),
    ] {
        let grants = values.grants(
            &[Grant { form: Form::Application, account: number, generation, valid: Duration::from_secs(1) }],
            Time::ZERO,
        );
        match &grants[0] {
            Some(GrantValue::Application { secret }) => assert_eq!(Some(secret.expose()), expected),
            Some(GrantValue::Credential { .. } | GrantValue::Program { .. }) => {
                panic!("an application grant")
            }
            None => assert_eq!(expected, None),
        }
    }
}

#[test]
fn the_run_s_identity_is_shared_by_a_conversation_s_attempts() {
    for attempt in [3, 4, 9] {
        let (assignment, _) = encoded_assignment(attempt, Box::default());
        assert_eq!(assignment.assignment.attempt, skein_lib::Token::new(attempt));
        assert_eq!(assignment.assignment.identity, IDENTITY);
    }
}
#[test]
fn the_workers_listener_opens_before_the_restart() {
    let mut service = fixtures::started(&fixtures::workers_document());
    fixtures::turn(&mut service);
    assert!(fixtures::engine(&mut service).store.host.above.is_empty());
    assert!(!fixtures::engine(&mut service).workers.as_ref().expect("workers").host.opened());
    fixtures::turn(&mut service);
    assert!(fixtures::engine(&mut service).workers.as_ref().expect("workers").host.opened());
    // The handed-in record's `Kept` may come in the same pass.
    let mut restored = false;
    for event in &fixtures::engine(&mut service).store.host.above {
        if let StoreEvent::Page { .. } = event {
            restored = true;
        }
    }
    assert!(restored, "restart follows listener");
}
#[test]
fn a_result_that_does_not_decode_fails_its_attempt_as_invalid() {
    use smith_charter::{Form, Record as _, RunResult};

    for bytes in [b"".as_slice(), b"broken", &[0, 2]] {
        assert_eq!(wire_answer(bytes, None).end, Some(invalid_result(b"its result does not decode")));
    }
    for (form, label, words) in [
        (Form::Change, None, b"its result's form does not translate".as_slice()),
        (Form::Verdict, Some(Box::from(b"ok".as_slice())), b"its verdict label is not a 32-bit unsigned integer"),
    ] {
        let bytes = RunResult {
            form,
            label,
            text: Box::new([]),
            fields: skein_lib::List::with_capacity(0),
            items: skein_lib::List::with_capacity(0),
        }
        .encode(&smith_charter::CEILINGS)
        .expect("result encodes");
        assert_eq!(wire_answer(&bytes, None).end, Some(invalid_result(words)));
    }
}

fn invalid_result(words: &[u8]) -> jig_domain_tasks::End {
    jig_domain_tasks::End::FailedWithReason { class: jig_domain_tasks::Class::Invalid, reason: Box::from(words) }
}

#[test]
fn a_worker_cannot_claim_the_scripted_result_marker() {
    let ended = wire_answer(b"not a declared result", Some(skein_lib::Token::new(u64::MAX)));
    assert_eq!(ended.end, Some(invalid_result(b"its result does not decode")));
}

fn wire_answer(bytes: &[u8], left: Option<skein_lib::Token>) -> Box<jig_domain_core::engine::host::Ended> {
    use jig_domain_core::engine::host::In;
    use jig_domain_host as host;
    use skein_lib::Token;
    let config = fixtures::config();
    let mut tools = tools(&config);
    let In::Ended(ended) = tools.arrival(
        Token::new(8),
        host::LinkUp::Answer {
            run: Token::new(7),
            attempt: Token::new(9),
            answer: host::RunAnswer {
                bound: None,
                cut: Box::new([]),
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent: 0,
                ending: host::Ending::Ended { outcome: bytes.into(), work: host::Work { left, saved: None } },
            },
        },
    ) else {
        panic!("answer decoded at arrival")
    };
    assert_eq!((ended.run, ended.attempt), (Token::new(7), Token::new(9)));
    ended
}
#[test]
fn a_provider_registration_without_runtime_is_refused() {
    let configured = fixtures::with(
        &fixtures::accounts_document(),
        br#""name":"fake-provider""#,
        br#""name":"fake-provider","signed_in_plan":false"#,
    );
    let document = fixtures::with(&configured, br#""keys":true"#, br#""keys":true,"sign_in":{"issuer":"https://issuer.example","client":"client","scopes":["openid"],"authorization":"https://issuer.example/authorize","token":"https://issuer.example/token","keys":"https://issuer.example/keys","transport":"tls","server_name":"issuer.example","must_grant":["openid"],"redirect_path":"callback"}"#);
    let found = crate::startup(&document, &fixtures::files(&document), None, &fixtures::seeds(), None, None)
        .err()
        .expect("runtime absent");
    assert_eq!(
        found.problems.get(0).unwrap().path,
        jig_protocol_config::Path::root().member(b"engine").member(b"llm").member(b"providers")
    );
    assert_eq!(found.problems.get(0).unwrap().what, jig_protocol_config::What::Refers);
}

const IDENTITY: [u8; 16] = [227, 220, 92, 103, 122, 9, 131, 161, 162, 47, 205, 195, 6, 132, 110, 28];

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

fn tools(config: &jig_protocol_config::Engine) -> crate::tools::Tools {
    crate::tools::Tools::new(&config.limits.core)
}
fn decode_call(tools: &mut crate::tools::Tools, input: &[u8]) -> core::engine::host::Call {
    let core::engine::host::In::Call(call) = tools.arrival(skein_lib::Token::new(7), fixtures::call(input)) else {
        panic!("decoded input")
    };
    *call
}
#[test]
fn a_calls_terminal_keeps_its_live_address_only_for_settlement() {
    let config = fixtures::config();
    let mut tools = tools(&config);
    let key = core::CallKey { task: 2, attempt: 3, completion: 7, position: 2 };
    for durable in [false, true] {
        decode_call(&mut tools, br#"{"target":3,"reason":"no longer needed"}"#);
        let event = tools
            .render(skein_lib::ReplyTo::new(skein_lib::Token::new(11)), key, &core::CallPart::Controlled, durable)
            .expect("rendered terminal");
        let (call, seen) = if let jig_test_domain::Event::CallAnswered { to, call } = event {
            assert_eq!(to.into_token(), skein_lib::Token::new(11));
            (call, false)
        } else {
            let jig_test_domain::Event::Engine(core::Event::Hosting(core::engine::host::Hosting::Rendered {
                to,
                key: named,
                call,
            })) = event
            else {
                panic!("rendered call route");
            };
            assert_eq!(to.into_token(), skein_lib::Token::new(11));
            assert_eq!(named, key);
            (call, true)
        };
        assert_eq!(seen, durable);
        assert_eq!(call.tool.as_ref(), b"cancel");
        assert_eq!(call.answer, core::SettledAnswer::Host { error: false, body: b"Done".as_slice().into() });
    }
}
#[test]
fn a_store_refusal_at_open_ends_the_start() {
    let mut service = fixtures::started(&fixtures::engine_document());
    let engine = fixtures::engine(&mut service);
    let _opened = engine.store.host.above.pop();
    engine
        .store
        .host
        .above
        .push(StoreEvent::OpenRefused { owner: fixtures::OWNER, why: jig_protocol_store::OpenRefusal::Failed });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&End::Stopped(Stop::StoreOpen {
            phase: None,
            failure: jig_protocol_store::restore::OpenFailure::Refused(jig_protocol_store::OpenRefusal::Failed),
        }))
    );
    assert!(fixtures::engine(&mut service).begin);
}
#[test]
fn a_refused_start_page_keeps_its_phase_and_cause() {
    let mut service = fixtures::started(&fixtures::engine_document());
    fixtures::turn(&mut service);
    let engine = fixtures::engine(&mut service);
    let Some(StoreEvent::Page { owner, .. }) = engine.store.host.above.pop() else {
        panic!("LoadCore has one page outstanding");
    };
    let failure = jig_protocol_store::restore::Failure {
        cause: jig_protocol_store::restore::Cause::Range(jig_protocol_store::restore::RangeFailure::Encoding),
        row: None,
    };
    engine.store.host.above.push(StoreEvent::PageRefused { owner, failure: failure.clone() });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&End::Stopped(Stop::StorePage { phase: Some(core::start::Phase::LoadCore), failure }))
    );
    let engine = fixtures::engine(&mut service);
    assert!(!engine.domain.ready());
    assert!(!engine.store.host.mark_durable());
}
#[test]
fn a_core_fit_refusal_keeps_its_phase_and_cause() {
    use jig_domain_people as people;
    let mut service = fixtures::started(&fixtures::engine_document());
    fixtures::turn(&mut service);
    let engine = fixtures::engine(&mut service);
    let Some(StoreEvent::Page { owner, .. }) = engine.store.host.above.pop() else { panic!("LoadCore page") };
    let row = core::Record::People(people::Stored::Policy {
        project: 1,
        name: Box::from("Project"),
        value: people::PolicyValue {
            ceiling: people::Authority {
                tools: 0,
                models: None,
                grants: Box::new([]),
                delegation: people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                spend: 0,
                deadline: None,
                notes: 0,
                note_resources: Box::new([]),
            },
            escalation_role: None,
            period_spend: 0,
            projections: Box::new([]),
            roles: Box::new([]),
            requirements: Box::new([]),
            permissions: Box::new([]),
            templates: Box::new([]),
        },
    });
    let failure = core::start::Failure::ProjectPolicy { project: 1 };
    engine.env.limits.engine.policy_bytes = 1;
    engine.store.host.above.push(StoreEvent::Page {
        owner,
        items: Box::new([jig_protocol_store::restore::Item::Row(jig_protocol_store::Row::Jig(row))]),
        next: None,
    });
    fixtures::turn(&mut service);
    assert_eq!(
        service.end(),
        Some(&End::Stopped(Stop::StartCore { phase: Some(core::start::Phase::LoadCore), failure }))
    );
    assert!(!fixtures::engine(&mut service).domain.ready());
}
#[test]
fn a_commit_reaches_the_store_and_its_answer_the_journal() {
    let mut driven = fixtures::Driven::started(&fixtures::engine_document());
    driven.chat(101, b"one");
    let number = driven.commit_asked();
    assert_eq!(driven.released_to_parties(), 0);
    driven.commit(number);
    assert_eq!(
        driven.reply,
        Some(jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::Created {
            first: 1,
            last: 1,
            given: Some(jig_domain_people::Given { task: 1, amount: 100 })
        }))
    );
}

#[test]
fn the_store_waits_for_other_drivers_before_closing_its_root() {
    let mut service = fixtures::started(&fixtures::engine_document());
    let engine = fixtures::engine(&mut service);
    engine.store.adopt(skein_io::kernel::Fd::new(9), 0).expect("fixture deployment root");
    engine.store.iterate();
    assert_eq!(engine.store.submitted.len(), 2, "other drivers are opening their directory handles");
    while engine.store.submitted.pop().is_some() {}
    engine.store.close();
    assert!(!engine.store.work_pending(skein_lib::Time::ZERO), "root close waits for outstanding drivers");
    assert!(!engine.store.closed(), "the owned root is still held");
}

/// `other_store_drivers_closed`: a one-slot kernel carrier holds the other
/// directory opens and closes across successive drains. The root follows both
/// drivers' delayed completions and closes exactly once.
#[test]
fn the_store_root_closes_after_delayed_driver_completions() {
    use skein_io::kernel::{Done, Fd, Op};
    use skein_lib::Queue;
    const ROOT: Fd = Fd::new(9); // The deployment descriptor supplied by the shell.
    const SECRETS: Fd = Fd::new(10); // The secrets driver's cloned directory.
    const TRANSCRIPTS: Fd = Fd::new(11); // The transcripts driver's cloned directory.
    const KERNEL_SLOT: u32 = 1; // Two drivers must share one submission slot.
    const DELAY: u32 = 8; // The service fixtures' finite settlement budget.
    let mut service = fixtures::started(&fixtures::engine_document());
    service.submissions = Queue::with_capacity(KERNEL_SLOT);
    fixtures::engine(&mut service).store.adopt(ROOT, 0).expect("fixture deployment root");
    store_kernel_turn(&mut service);
    fixtures::engine(&mut service).store.close_settled();
    for _ in 0..DELAY {
        store_kernel_turn(&mut service);
        assert_eq!(service.submissions.len(), KERNEL_SLOT, "the kernel carrier stays full");
        assert_eq!(fixtures::engine(&mut service).store.submitted.len(), KERNEL_SLOT, "the other open waits");
        assert!(!fixtures::engine(&mut service).store.closed(), "the root waits for the opening drivers");
    }
    let first_open = service.submissions.pop().expect("secrets directory open");
    let Op::Open { .. } = &first_open.kind else { panic!("secrets directory open") };
    store_kernel_turn(&mut service); // The second open fills the carrier.
    store_kernel_complete(&mut service, first_open, Done::Fd(SECRETS));
    store_kernel_turn(&mut service);
    assert_eq!(fixtures::engine(&mut service).store.submitted.len(), KERNEL_SLOT, "the first close waits for room");
    let second_open = service.submissions.pop().expect("transcripts directory open");
    let Op::Open { .. } = &second_open.kind else { panic!("transcripts directory open") };
    store_kernel_turn(&mut service);
    let first_close = service.submissions.pop().expect("secrets directory close");
    assert_eq!(first_close.kind, Op::Close { fd: SECRETS });
    store_kernel_complete(&mut service, first_close, Done::Nothing);
    for _ in 0..DELAY {
        store_kernel_turn(&mut service);
        assert!(service.submissions.is_empty(), "the root cannot overtake the second open's completion");
        assert!(!fixtures::engine(&mut service).store.closed());
    }
    store_kernel_complete(&mut service, second_open, Done::Fd(TRANSCRIPTS));
    store_kernel_turn(&mut service);
    let second_close = service.submissions.pop().expect("transcripts directory close");
    assert_eq!(second_close.kind, Op::Close { fd: TRANSCRIPTS });
    for _ in 0..DELAY {
        store_kernel_turn(&mut service);
        assert!(service.submissions.is_empty(), "the root cannot overtake the second close's completion");
        assert!(!fixtures::engine(&mut service).store.closed());
    }
    store_kernel_complete(&mut service, second_close, Done::Nothing);
    for _ in 0..DELAY {
        store_kernel_turn(&mut service);
        if !service.submissions.is_empty() {
            break;
        }
    }
    let root_close = service.submissions.pop().expect("root closes after both other drivers");
    assert_eq!(root_close.kind, Op::Close { fd: ROOT });
    store_kernel_complete(&mut service, root_close, Done::Nothing);
    for _ in 0..DELAY {
        store_kernel_turn(&mut service);
        assert!(service.submissions.is_empty(), "no directory closes twice");
    }
    assert!(fixtures::engine(&mut service).store.closed(), "every directory and completion settled");
    assert!(service.kernel.is_empty(), "every kernel operation received its completion");
}

fn store_kernel_turn(service: &mut crate::Service) {
    let engine = service.engine.as_mut().expect("store world engine");
    engine.store.iterate();
    service.kernel.publish(&mut engine.store.submitted, &mut service.submissions);
}

fn store_kernel_complete(service: &mut crate::Service, submit: skein_io::kernel::Submit, done: skein_io::kernel::Done) {
    let complete = service.kernel.complete(
        skein_io::kernel::Complete { op: submit.op, kind: submit.kind, result: Ok(done) },
        &service.raw_submissions,
    );
    fixtures::engine(service).store.complete(complete);
}

#[test]
fn a_program_grant_needs_no_table_entry() {
    use jig_domain_link::{Form, Grant, SourceName};
    let values = fixtures::values();
    let name = SourceName::new(b"claude").expect("source name");
    let grants = values.grants(
        &[Grant { form: Form::Program(name), account: 99, generation: 7, valid: skein_lib::Duration::from_secs(1) }],
        skein_lib::Time::ZERO,
    );
    let Some(GrantValue::Program { name }) = &grants[0] else { panic!("program name") };
    assert_eq!(name.as_bytes(), b"claude");
}

#[test]
fn program_names_share_the_wire_and_domain_bounds() {
    use jig_protocol_worker_wire::v22;
    // Schema source names and grant names both admit exactly 32 bytes.
    let bound = skein_lib::length::usize_of(v22::CEILINGS.program_value_name);
    assert_eq!(v22::CEILINGS.program_value_name, v22::CEILINGS.program_source_name);
    let past = bound.checked_add(1).expect("small name bound");
    let name = [b'a'; 33]; // The schema's 32-byte name plus one byte.
    for (length, admitted) in [(bound, true), (past, false)] {
        let value = name.get(..length).expect("fixture spans both sides of the bound");
        assert_eq!(jig_domain_link::SourceName::new(value).is_some(), admitted);
    }
}

#[test]
fn a_replayed_call_uses_its_original_key_for_the_name() {
    let key = core::CallKey { task: 2, attempt: 1, completion: 7, position: 2 };
    let answered = Box::new([core::Settled {
        key,
        call: core::SettledCall {
            serial: 1,
            tool: b"cancel".as_slice().into(),
            answer: core::SettledAnswer::Host { error: false, body: b"Done".as_slice().into() },
        },
    }]);
    let (assignment, _) = encoded_assignment(3, answered);
    assert_eq!(
        assignment.answered.as_ref(),
        [jig_domain_host::AnsweredCall {
            name: jig_protocol_charter::call_name(&jig_protocol_charter::CallKey {
                activation: key.attempt,
                completion: key.completion,
                position: key.position,
            }),
            tool: b"cancel".as_slice().into(),
            answer: jig_domain_host::SettledAnswer::Host { error: false, body: b"Done".as_slice().into() },
        }]
    );
}

// The story has one live worker and one turn followed by one terminal.
const PASS_CHANNEL: skein_lib::Token = skein_lib::Token::new(17);
const PASS_CHAT: u64 = 9801;
const PASS_TURN: u32 = 1;
const PASS_SPENT: u64 = 3;
const PASS_BODY: &[u8] = b"pass-by turn";
const PASS_RESULT: &[u8] = b"done";
const PASS_COMMITS: u32 = 2;
const PASS_REMAINING: u32 = 2; // The second call, followed by its text.
const PASS_STEPS: u32 = 64; // The startup fixtures' finite settlement budget.

#[test]
fn completions_pass_a_held_call_in_order() {
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;
    let (mut driven, task, attempt) = pass_by_run();
    let _next_period = fill_to_watermark(&mut driven);
    let pressure = driven.commits.len();
    let engine = fixtures::engine(&mut driven.service);
    for event in [
        pass_call(task, attempt, b"first"),
        root::Event::Turn {
            channel: PASS_CHANNEL,
            task,
            attempt,
            turn: PASS_TURN,
            cumulative: PASS_SPENT,
            read: None,
            refused: Box::new([]),
            opens_window: true,
            transcript: PASS_BODY.into(),
        },
        root::Event::Answer {
            channel: PASS_CHANNEL,
            task,
            attempt,
            cumulative: PASS_SPENT,
            read: None,
            refused: Box::new([]),
            end: tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: PASS_RESULT.into() },
                cancel_delegates: false,
            },
        },
        pass_call(task, attempt, b"second"),
        root::Event::Link {
            channel: skein_lib::Token::new(7),
            link: root::link::Event::Up(jig_domain_link::LinkUp::Piece {
                run: skein_lib::Token::new(task),
                attempt: skein_lib::Token::new(attempt),
                piece: jig_domain_link::Piece {
                    turn: PASS_TURN,
                    retry: 0,
                    offset: 0,
                    kind: jig_domain_link::LiveKind::Text,
                    bytes: b"later".as_slice().into(),
                },
            }),
        },
    ] {
        engine.events.push(event);
    }
    // File completions persist the transcript, but commit answers stay withheld.
    let mut next_file = PASS_FIRST_FILE;
    for _ in 0..PASS_STEPS {
        driven.turn(false);
        pass_files(&mut driven, &mut next_file);
    }
    assert_eq!(
        driven.commits.len(),
        pressure.checked_add(PASS_COMMITS).expect("pressure plus the two completions"),
        "turn and terminal commit behind the held call"
    );
    assert_eq!(
        fixtures::engine(&mut driven.service).events.len(),
        PASS_REMAINING,
        "the second call and the text behind it stay in arrival order"
    );
    let Some(core::Record::Tasks(tasks::Stored::Ended(row))) =
        pass_get(&mut driven, core::Key::Tasks(tasks::Key::Ended(task)))
    else {
        panic!("the terminal followed the turn")
    };
    assert_eq!((row.turn(), row.last_answer()), (PASS_TURN, Some(attempt)), "the terminal includes the preceding turn");
    driven.commit_all();
    for _ in 0..PASS_STEPS {
        driven.turn(true);
        pass_files(&mut driven, &mut next_file);
    }
    assert!(fixtures::engine(&mut driven.service).events.is_empty(), "both held calls and the later text drain");
    let key = core::CallKey { task, attempt, completion: PASS_TURN, position: 0 };
    assert_eq!(
        pass_get(&mut driven, core::Key::Core(core::CoreKey::Call(key))),
        None,
        "a call passed by its attempt's terminal acts for no ended attempt"
    );
    assert_eq!(driven.end(), None);
}

fn pass_by_run() -> (fixtures::Driven, u64, u64) {
    use jig_domain_host as host;
    use jig_domain_people as people;
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;
    use skein_lib::Duration;
    let document = fixtures::with(&fixtures::engine_document(), br#""sources":{"keys":true}"#, br#""sources":{}"#);
    let mut driven = fixtures::Driven::started(&document);
    super::workers_settings::change(
        &mut driven,
        19,
        core::settings::Edit::Set(core::settings::Value::Worker(Box::new(super::workers_settings::setting(1)))),
    );
    // This story withholds pressure commits plus two admitted completions.
    driven.commits = skein_lib::Queue::uncapped();
    let engine = fixtures::engine(&mut driven.service);
    // This peer supplies its records directly at the root's worker boundary.
    engine.events.push(root::Event::Engine(core::Event::Account(jig_domain_accounts::Event::Want)));
    engine.events.push(root::Event::Link {
        channel: PASS_CHANNEL,
        link: root::link::Event::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
                bounds: Bounds {
                    program_endpoints: Box::new([]),
                    endpoints: Box::new([EndpointBound { endpoint: 1, window: 8192, output: 1024 }]),
                    turns: u32::MAX,
                    spend: u64::MAX,
                    time: Duration::from_secs(60),
                    waiting: Duration::from_secs(60),
                    checks: Duration::from_nanos(1),
                    message_bytes: u32::MAX,
                    inbox: u32::MAX,
                    unacknowledged: u32::MAX,
                    reply_bytes: None,
                },
            },
        },
    });
    engine.events.push(root::Event::Link {
        channel: PASS_CHANNEL,
        link: root::link::Event::Up(host::LinkUp::Logins { logins: Box::new([]) }),
    });
    for _ in 0..PASS_STEPS {
        driven.turn(true);
    }
    let mut intent = fixtures::chat(1, b"pass-by report");
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.get_mut(0)
    else {
        unreachable!("fixture creates one task")
    };
    batch[0].flags.conversation = false;
    driven.party(core::engine::party::In::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party {
                reply: skein_lib::ReplyTo::new(skein_lib::Token::new(PASS_CHAT)),
                sign_in: driven.sign_in.raw(),
                key: u128::from(PASS_CHAT).to_be_bytes(),
            },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
    });
    for _ in 0..PASS_STEPS {
        driven.turn(true);
    }
    let Some(people::Reply::Outcome(people::Outcome::Created { first: task, .. })) = driven.reply else {
        let engine = fixtures::engine(&mut driven.service);
        panic!(
            "the report task was admitted: {:?}, blocked {}, events {}, parties {}, end {:?}",
            driven.reply,
            engine.blocked,
            engine.events.len(),
            engine.scripted_inputs.len(),
            engine.end
        );
    };
    let Some(core::Record::Tasks(tasks::Stored::Live(row))) =
        pass_get(&mut driven, core::Key::Tasks(tasks::Key::Live(task)))
    else {
        panic!("the live report task is stored")
    };
    assert!(row.attempt > 0, "the live report task has its assigned worker: {:?}", row.phase);
    (driven, task, row.attempt)
}

fn pass_call(task: u64, attempt: u64, name: &[u8]) -> jig_test_domain::Event {
    jig_test_domain::Event::Link {
        channel: PASS_CHANNEL,
        link: jig_test_domain::link::Event::Call(Box::new(core::engine::host::Call {
            run: skein_lib::Token::new(task),
            attempt: skein_lib::Token::new(attempt),
            name: name.into(),
            tool: b"read".as_slice().into(),
            input: Box::new([]),
            writes: false,
            deadline: skein_lib::Duration::from_secs(1),
            decoded: core::engine::host::Decoded::Answered(core::SettledAnswer::Host {
                error: true,
                body: b"invalid name".as_slice().into(),
            }),
        })),
    }
}

fn pass_get(driven: &mut fixtures::Driven, key: core::Key) -> Option<core::Record> {
    let engine = fixtures::engine(&mut driven.service);
    engine.store.host.ask(jig_protocol_store::Request::Get {
        owner: skein_lib::Token::new(PASS_CHAT),
        key: jig_protocol_store::Get::Jig(key),
    });
    let Some(StoreEvent::Got { row, .. }) = engine.store.host.above.pop() else { panic!("store get") };
    match row {
        Some(jig_protocol_store::Row::Jig(record)) => Some(record),
        Some(jig_protocol_store::Row::Application { .. }) => panic!("jig row"),
        None => None,
    }
}

// The scripted transcript has a pre-existing empty file. These descriptors are
// distinct from the fixture's root descriptor (1); only writes are exercised.
const PASS_FIRST_FILE: i32 = 100;

fn pass_files(driven: &mut fixtures::Driven, next_file: &mut i32) {
    use skein_io::kernel::{Complete, Done, Fd, Op};
    let service = &mut driven.service;
    for _ in 0..service.submissions.len() {
        let submit = service.submissions.pop().expect("transcript operation");
        let done = if let Op::Open { .. } = &submit.kind {
            let fd = Fd::new(*next_file);
            *next_file = next_file.checked_add(1).expect("fixture descriptor");
            Done::Fd(fd)
        } else if let Op::Stat { .. } = &submit.kind {
            Done::Stat(skein_io::kernel::Stat {
                kind: skein_io::kernel::Kind::File,
                size: 0,
                mode: 0o600,
                owner: 0,
                links: 1,
            })
        } else if let Op::Write { bytes, from, .. } = &submit.kind {
            Done::Count(
                u32::try_from(bytes.len()).expect("fixture frame").checked_sub(*from).expect("unwritten suffix"),
            )
        } else if let Op::Sync { .. } | Op::Close { .. } | Op::Remove { .. } = &submit.kind {
            Done::Nothing
        } else {
            panic!("unexpected transcript operation {:?}", submit.kind);
        };
        let complete = service
            .kernel
            .complete(Complete { op: submit.op, kind: submit.kind, result: Ok(done) }, &service.raw_submissions);
        service.complete_record(complete);
    }
    let engine = fixtures::engine(service);
    engine.store.iterate();
    // Capture these before iterate can route them back to the root.
    for _ in 0..engine.store.host.above.len() {
        let event = engine.store.host.above.pop().expect("store answer after file progress");
        if let StoreEvent::Committed { number, .. } = &event {
            driven.commits.push(*number);
            driven.held.insert(*number, event);
        } else {
            engine.store.host.above.push(event);
        }
    }
}
#[test]
#[expect(clippy::disallowed_macros, reason = "the canary checks formatted values and bytes")]
fn the_workers_host_counts_what_it_holds() {
    let canary = "canary-workers-host";
    let mut service = fixtures::started(&fixtures::workers_document());
    let workers = &mut fixtures::engine(&mut service).workers.as_mut().expect("workers").host;
    workers.io.push(skein_io::Request::Output {
        stream: skein_lib::Token::new(1),
        down: skein_lib::stream::OutputDown::Send {
            right: skein_lib::Token::new(1),
            bytes: Box::from(canary.as_bytes()),
        },
    });
    let debug = format!("{workers:?}");
    assert!(!debug.contains(canary) && !debug.contains(&format!("{:?}", canary.as_bytes())), "{debug}");
}

#[test]
fn an_answer_from_the_fence_discards_the_protocol_rendering_address() {
    use jig_test_domain as root;
    use skein_lib::Token;
    let mut service = fixtures::started(&fixtures::engine_document());
    let engine = fixtures::engine(&mut service);
    let key = core::CallKey { task: 2, attempt: 3, completion: 7, position: 2 };
    for busy in [false, true] {
        let call = decode_call(&mut engine.tools, br#"{"target":3,"reason":"no longer needed"}"#);
        assert!(engine.tools.tracks(key), "the protocol kept the possible render address");
        let channel = Token::new(7);
        let delivery = if busy {
            root::Delivery::CallBusy { channel, task: key.task, attempt: key.attempt, name: call.name }
        } else {
            root::Delivery::CallAnswer {
                channel,
                task: key.task,
                attempt: key.attempt,
                name: call.name,
                writes: false,
                call: core::SettledCall {
                    serial: 0,
                    tool: call.tool,
                    answer: core::SettledAnswer::Host { error: true, body: b"unavailable".as_slice().into() },
                },
            }
        };
        crate::route::request(engine, root::Request::Deliver(delivery));
        assert!(!engine.tools.tracks(key), "an answer from the fleet leaves no rendering address (busy = {busy})");
    }
}
