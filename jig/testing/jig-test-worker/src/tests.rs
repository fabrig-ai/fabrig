mod fixtures;
use crate::{Encodable, Encoded, Event, Request};
use alloc::boxed::Box;
use fixtures::Worker;
use jig_domain_host as host;
use jig_domain_link::{CountKind, Form, Grant, PROGRAM_ENDPOINTS, Scheme, SourceName};
use smith_host_domain as smith;

#[test]
fn a_grants_form_maps_one_to_one_into_smiths() {
    for (form, expected) in [
        (Form::Credential(Scheme::Bearer), Some(smith::Form::Credential(smith::Scheme::Bearer))),
        (Form::Credential(Scheme::Key), Some(smith::Form::Credential(smith::Scheme::Key))),
        (Form::Application, None),
        (
            Form::Program(SourceName::new(b"claude").expect("source name")),
            Some(smith::Form::Program(smith::SourceName::new(b"claude").expect("smith source name"))),
        ),
    ] {
        let grant = Grant { form, account: 7, generation: 4, valid: skein_lib::Duration::from_secs(30) };
        let actual = crate::translate::grant(grant);
        match expected {
            Some(form) => {
                assert_eq!(actual, Some(smith::Grant { account: 7, generation: 4, valid: grant.valid, form }));
            }
            None => assert_eq!(actual, None),
        }
    }
}

#[test]
fn a_start_waits_for_its_charter_to_come_back_decoded() {
    let mut worker = Worker::new(fixtures::limits());
    worker.assign();
    let (owner, source) = worker.take_decode();
    assert_eq!(owner, fixtures::AGENT);
    assert_eq!(source.charter, fixtures::charter_bytes());
    assert_eq!(worker.spawns(), 0);
    worker.step(Event::Decoded { agent: owner, start: Ok(Box::new(fixtures::start(source))) });
    assert_eq!(worker.spawns(), 1);
}

#[test]
fn an_undecodable_charter_fails_the_start_as_invalid() {
    let mut worker = Worker::new(fixtures::limits());
    worker.assign();
    let (owner, _) = worker.take_decode();
    worker.step(Event::Decoded { agent: owner, start: Err(host::Undecoded::Charter) });
    assert_eq!(worker.spawns(), 0);
    assert_eq!(
        worker.take_answer().ending,
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: jig_domain_host::StartCause::Other,
            why: Box::from(&b"charter"[..])
        }))
    );
}

#[test]
fn a_part_is_encoded_relayed_and_acknowledged_to_its_agent() {
    let mut worker = Worker::telling_parts();
    let body = fixtures::turn().body;
    worker.receive(smith::Up::Part {
        part: smith::channel::ToldPart {
            number: 1,
            turn: 1,
            thread: 0,
            call: 0,
            kind: smith_domain_session::record::PartKind::Answer,
            body,
        },
    });
    let (owner, value) = worker.take_encode();
    let Encodable::Part(_) = value else { panic!("part hand-out") };
    let part = jig_domain_link::Part {
        number: 1,
        turn: 1,
        thread: 0,
        call: 0,
        kind: jig_domain_link::PartKind::Answer,
        body: b"part".as_slice().into(),
    };
    worker.step(Event::Encoded { owner, encoded: Encoded::Part(part.clone()) });
    let mut relayed = false;
    let mut acknowledged = false;
    for request in &worker.out {
        match request {
            Request::Link(host::LinkUp::Part { run, attempt, part: got }) => {
                assert_eq!((*run, *attempt, got), (fixtures::RUN, fixtures::ATTEMPT, &part));
                relayed = true;
            }
            Request::Process(request) => {
                if let smith::process::Request::Send { message: smith::Down::PartKept { number }, .. } =
                    request.as_ref()
                {
                    assert_eq!(*number, 1);
                    acknowledged = true;
                }
            }
            Request::Asked { .. }
            | Request::ReadUsage { .. }
            | Request::ReadList { .. }
            | Request::CancelRead { .. }
            | Request::Source { .. }
            | Request::SourceFault
            | Request::Hello(_)
            | Request::Link(_)
            | Request::CancelRelay { .. }
            | Request::Stop
            | Request::Decode { .. }
            | Request::Encode { .. }
            | Request::Fact { .. } => {}
        }
    }
    assert!(relayed && acknowledged);
    worker.clear();
    worker.step(Event::ResendPart { run: fixtures::RUN, attempt: fixtures::ATTEMPT, part: 1 });
    assert_eq!(
        worker.out.pop(),
        Some(Request::Link(host::LinkUp::Part { run: fixtures::RUN, attempt: fixtures::ATTEMPT, part }))
    );
}

#[test]
fn a_drain_forwards_the_grace_then_cancels_at_the_bound() {
    let mut worker = Worker::telling_parts();
    worker.env.limits.hub.drain_grace = skein_lib::Duration::from_millis(37);
    worker.step(Event::Drain);
    let mut grace = None;
    for request in &worker.out {
        if let Request::Process(request) = request
            && let smith::process::Request::Send { message: smith::Down::Drain { grace: got }, .. } = request.as_ref()
        {
            grace = *got;
        }
    }
    assert_eq!(grace, Some(skein_lib::Duration::from_millis(37)));
    assert_eq!(worker.domain.next_deadline(), Some(worker.env.now.saturating_add(worker.env.limits.drain)));
    worker.sent();
    worker.env.now = worker.env.now.saturating_add(worker.env.limits.drain);
    worker.step(Event::Timer);
    let mut cancelled = false;
    for request in &worker.out {
        if let Request::Process(request) = request
            && let smith::process::Request::Send { message: smith::Down::Cancel, .. } = request.as_ref()
        {
            cancelled = true;
        }
    }
    assert!(cancelled, "the drain bound cancels a run still going");
}

#[test]
fn a_turn_reaches_the_hub_only_after_it_is_encoded() {
    let mut worker = Worker::started();
    worker.receive(smith::Up::Turn { turn: fixtures::turn() });
    let (owner, value) = worker.take_encode();
    assert_eq!(value, Encodable::Turn(fixtures::turn()));
    let turn = fixtures::encoded_turn();
    worker.step(Event::Encoded { owner, encoded: Encoded::Turn(fixtures::encoded_turn()) });
    let mut actual = None;
    for _ in 0..worker.out.len() {
        if let Some(Request::Link(host::LinkUp::Turn { turn, .. })) = worker.out.pop() {
            actual = Some(turn);
        }
    }
    assert_eq!(actual, Some(turn));
}

#[test]
fn a_result_is_handed_out_once_and_reaches_the_hub_as_bytes() {
    let mut worker = Worker::started();
    worker.receive(smith::Up::Answer {
        answer: smith::Answer {
            cut_short: Box::default(),
            parked_budget: None,
            read: None,
            turns: 0,
            spent: 0,
            result: fixtures::result(),
        },
    });
    let (owner, value) = worker.take_encode();
    assert_eq!(value, Encodable::Result(fixtures::result()));
    assert_eq!(worker.hand_outs(), 0, "one hand-out");
    worker.step(Event::Encoded { owner, encoded: Encoded::Result(Box::from(&b"encoded result"[..])) });
    worker.gone();
    assert_eq!(
        worker.take_answer().ending,
        host::Ending::Ended {
            outcome: Box::from(&b"encoded result"[..]),
            work: host::Work { left: None, saved: None }
        }
    );
}

#[test]
fn an_untooled_program_has_its_own_failure_class() {
    let mut worker = Worker::started();
    let result = smith::RunResult::Failed {
        failure: smith::RunFailure::Model(smith::ModelFault::Untooled {
            name: b"claude_code".as_slice().into(),
            detail: b"smith: the program started without smith's tools".as_slice().into(),
        }),
    };
    worker.receive(smith::Up::Answer {
        answer: smith::Answer {
            cut_short: Box::default(),
            parked_budget: None,
            read: None,
            turns: 0,
            spent: 0,
            result,
        },
    });
    let (owner, _) = worker.take_encode();
    worker.step(Event::Encoded { owner, encoded: Encoded::Result(Box::new([])) });
    worker.gone();
    assert_eq!(
        worker.take_answer().ending,
        host::Ending::Failed {
            failure: host::Failure::Run(host::RunFailure::Untooled),
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
            model: None,
        },
    );
}

#[test]
fn a_channel_fact_reaches_the_hub_as_activity() {
    let mut worker = Worker::started();
    worker.receive(smith::Up::Fact { body: Box::from(&b"a fact"[..]) });
    assert_eq!(worker.out.pop(), Some(Request::Fact { owner: fixtures::AGENT, body: Box::from(&b"a fact"[..]) }));
    worker.clear();
    let activity =
        host::AgentActivity::Count { kind: CountKind::TextArrived, elapsed: skein_lib::Duration::ZERO, count: 1 };
    worker.step(Event::Activity { owner: fixtures::AGENT, activity: Some(activity) });
    assert_eq!(
        worker.out.pop(),
        Some(Request::Link(host::LinkUp::Activity { run: fixtures::RUN, attempt: fixtures::ATTEMPT, activity }))
    );
}

fn live_piece() -> host::Piece {
    host::Piece { turn: 1, retry: 2, kind: host::LiveKind::Text, offset: 7, bytes: Box::from(&b"reply"[..]) }
}

#[test]
fn a_live_piece_reaches_the_hub_and_refreshes_progress() {
    let mut worker = Worker::asking(Box::new([]), host::LiveAsk { text: true, reasoning: false, input: false });
    let before = worker.domain.next_deadline().expect("watchdog armed");
    worker.env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
    worker.step(Event::Live { agent: worker.process, piece: live_piece() });
    assert_eq!(
        link_notice(&mut worker),
        Some(host::LinkUp::Piece { run: fixtures::RUN, attempt: fixtures::ATTEMPT, piece: live_piece() })
    );
    assert_eq!(worker.domain.next_deadline(), Some(before.saturating_add(skein_lib::Duration::from_secs(1))));
}

#[test]
fn a_live_piece_for_an_unknown_agent_goes_nowhere() {
    let mut worker = Worker::started();
    let before = worker.domain.next_deadline();
    worker.env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
    worker.step(Event::Live { agent: skein_lib::Token::new(u64::MAX), piece: live_piece() });
    assert!(worker.out.is_empty());
    assert_eq!(worker.domain.next_deadline(), before);
}

#[test]
fn an_unasked_run_gives_no_live_piece() {
    let mut worker = Worker::started();
    worker.step(Event::Live { agent: worker.process, piece: live_piece() });
    assert_eq!(link_notice(&mut worker), None);
}

#[test]
fn a_deliver_is_answered_with_its_title_and_body() {
    let mut worker = Worker::started();
    worker.receive(smith::Up::Call {
        call: fixtures::CALL,
        name: smith::CallName { activation: 7, completion: 1, position: 0 },
        deadline: skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(30)),
        ask: fixtures::delivery(),
    });
    let (owner, value) = worker.take_encode();
    assert_eq!(value, Encodable::CallName(smith::CallName { activation: 7, completion: 1, position: 0 }));
    worker.step(Event::Encoded { owner, encoded: Encoded::CallName(Box::from(&b"delivery call"[..])) });
    let content = worker.domain.delivery(fixtures::AGENT).expect("delivered workspace");
    assert_eq!(content.title.as_ref(), b"a title");
    assert_eq!(content.body.as_ref(), b"a body");
    let mut actual = None;
    for _ in 0..worker.out.len() {
        if let Some(Request::Process(request)) = worker.out.pop()
            && let smith::process::Request::Send { message: smith::Down::Answer { call, reply }, .. } = *request
        {
            actual = Some((call, reply));
        }
    }
    let receipt = smith::Receipt::new(0, Box::new(0_u64.to_be_bytes())).expect("fixture receipt");
    assert_eq!(
        actual,
        Some((
            fixtures::CALL,
            smith::Reply::Delivery(smith::Delivery::Delivered(
                smith::Delivered::new(Box::new([receipt])).expect("fixture delivered")
            ))
        ))
    );
}

#[test]
fn a_stopping_worker_waits_on_its_agent_and_emits_stop_when_it_is_gone() {
    let mut worker = Worker::started();
    worker.step(Event::Shutdown);
    worker.step(Event::Timer);
    worker.sent();
    worker.clear();
    assert!(!worker.domain.work_pending(), "the live agent owes IO or its stop deadline");
    assert!(worker.domain.next_deadline().is_some(), "the agent's stop has a deadline");
    worker.gone();
    worker.step(Event::Link(host::LinkDown::Acknowledge { run: fixtures::RUN, attempt: fixtures::ATTEMPT }));
    worker.domain.reclaim();
    assert!(worker.domain.work_pending(), "the last agent makes the final stop ready");
    worker.step(Event::Timer);
    let mut stopped = false;
    for request in &worker.out {
        if let Request::Stop = request {
            stopped = true;
        }
    }
    assert!(stopped, "the last agent releases the final stop");
    assert!(!worker.domain.work_pending(), "the one stop was emitted");
}

/// The one link notice an agent's account notice became.
fn link_notice(worker: &mut Worker) -> Option<host::LinkUp> {
    let mut found = None;
    for _ in 0..worker.out.len() {
        if let Some(Request::Link(up)) = worker.out.pop() {
            assert!(found.is_none(), "one link notice");
            found = Some(up);
        }
    }
    found
}

#[test]
fn each_account_notice_reaches_the_link_as_its_own_notice() {
    let grant = smith::Grant {
        account: 0,
        generation: 1,
        valid: skein_lib::Duration::from_secs(60),
        form: smith::Form::Credential(smith::Scheme::Bearer),
    };
    let (run, attempt) = (fixtures::RUN, fixtures::ATTEMPT);
    let reset = Some(skein_lib::Duration::from_secs(30));
    let (code, reason) = (Box::<[u8]>::from(&b"forbidden"[..]), Box::<[u8]>::from(&b"suspended"[..]));
    let notices = [
        (
            smith::Up::Unauthorized { account: 0, generation: 1 },
            host::LinkUp::Unauthorized { run, attempt, account: 0, generation: 1 },
        ),
        (smith::Up::Limited { account: 0, reset }, host::LinkUp::Limited { run, attempt, account: 0, reset }),
        (
            smith::Up::Limited { account: 0, reset: None },
            host::LinkUp::Limited { run, attempt, account: 0, reset: None },
        ),
        (
            smith::Up::Refused { account: 0, code: code.clone(), reason: reason.clone() },
            host::LinkUp::AccountRefused { run, attempt, account: 0, code, reason },
        ),
    ];
    for (notice, expected) in notices {
        let mut worker = Worker::lending(Box::new([grant]));
        worker.receive(notice);
        assert_eq!(link_notice(&mut worker), Some(expected));
    }
}

#[test]
fn a_run_failed_on_its_limited_or_refused_account_keeps_the_account() {
    let reset = Some(skein_lib::Duration::from_secs(30));
    let model = |fault| crate::translate::failure(&smith::RunFailure::Model(fault));
    assert_eq!(
        model(smith::ModelFault::Limited { account: 0, reset }),
        host::RunFailure::Limited { account: 0, reset }
    );
    assert_eq!(
        model(smith::ModelFault::Limited { account: 0, reset: None }),
        host::RunFailure::Limited { account: 0, reset: None }
    );
    assert_eq!(
        model(smith::ModelFault::Refused { account: 0, code: Box::from(&b"forbidden"[..]) }),
        host::RunFailure::Refused { account: 0 }
    );
    assert_eq!(model(smith::ModelFault::Unauthorized { account: 0 }), host::RunFailure::Model);
}

#[test]
fn only_an_agents_grants_refusal_carries_the_grants_start_cause() {
    for (why, expected) in [
        (smith::RunInvalid::Grants, host::StartCause::Grants),
        (smith::RunInvalid::Messages, host::StartCause::Other),
        (smith::RunInvalid::Outcome, host::StartCause::Other),
        (smith::RunInvalid::Workspace, host::StartCause::Other),
    ] {
        let result = smith::RunResult::Refused { refusal: smith::Refusal::Invalid(why) };
        let crate::hand_out::Finish::Refused(cause) = crate::hand_out::Finish::of(&result) else {
            panic!("start refusal")
        };
        assert_eq!(cause, expected);
    }
}

#[test]
fn hello_endpoints_keep_uniqueness_and_count_checks() {
    let mut limits = fixtures::limits();
    assert!(crate::valid(&limits));
    let mut endpoints = skein_lib::List::with_capacity(PROGRAM_ENDPOINTS);
    for endpoint in 0..PROGRAM_ENDPOINTS {
        endpoints.push(endpoint).expect("bounded endpoint list");
    }
    limits.bounds.program_endpoints = endpoints.into_boxed();
    assert!(crate::valid(&limits));
    limits.bounds.program_endpoints = Box::new([0, 0]);
    assert!(!crate::valid(&limits));
    let past_cap = PROGRAM_ENDPOINTS + 1;
    let mut endpoints = skein_lib::List::with_capacity(past_cap);
    for endpoint in 0..past_cap {
        endpoints.push(endpoint).expect("one slot per endpoint");
    }
    limits.bounds.program_endpoints = endpoints.into_boxed();
    assert!(!crate::valid(&limits));
}

/// The failed decode keeps hub owner zero without allocating a Smith agent.
/// The next hub owner therefore maps to Smith agent zero, in a different token space.
#[test]
fn admission_dependencies_translate_hand_out_owners_to_agents() {
    use skein_lib::Token;
    let mut worker = Worker::new(fixtures::limits());
    worker.assign();
    let (owner, _) = worker.take_decode();
    worker.step(Event::Decoded { agent: owner, start: Err(host::Undecoded::Charter) });
    worker.clear();
    let mut assignment = fixtures::assignment(fixtures::charter_bytes());
    assignment.assignment.run = Token::new(42);
    worker.step(Event::Link(host::LinkDown::Assign { assignment }));
    let (owner, source) = worker.take_decode();
    worker.step(Event::Decoded { agent: owner, start: Ok(Box::new(fixtures::start(source))) });
    worker.step(Event::Process(Box::new(smith::process::Event::Spawned {
        owner: fixtures::AGENT,
        process: fixtures::AGENT,
    })));
    let held = Event::Process(Box::new(smith::process::Event::Received {
        owner: fixtures::AGENT,
        message: smith::Up::Call {
            call: fixtures::CALL,
            name: smith::CallName { activation: 1, completion: 1, position: 0 },
            deadline: worker.env.now,
            ask: fixtures::delivery(),
        },
    }));
    for (event, expected) in [
        (Event::Activity { owner, activity: None }, true),
        (Event::Encoded { owner, encoded: Encoded::Undecodable }, true),
        (Event::Decoded { agent: owner, start: Err(host::Undecoded::Charter) }, true),
        (Event::Activity { owner: fixtures::AGENT, activity: None }, false),
        (Event::Encoded { owner: fixtures::AGENT, encoded: Encoded::Undecodable }, false),
        (Event::Process(Box::new(smith::process::Event::Exited { owner: fixtures::AGENT, exit: None })), true),
        (Event::Live { agent: fixtures::AGENT, piece: live_piece() }, true),
        (Event::Live { agent: owner, piece: live_piece() }, false),
    ] {
        assert_eq!(worker.domain.must_follow(&held, &event), expected, "{event:?}");
    }
}

#[test]
fn admission_classes_calls_checks_and_lifecycle_by_payload() {
    use crate::Class;
    for (event, expected) in [
        (Event::Ready, Class::Admitted),
        (Event::Lost, Class::Admitted),
        (Event::Timer, Class::Admitted),
        (Event::Checks, Class::New),
        (Event::Shutdown, Class::Admitted),
        (Event::Link(host::LinkDown::Sources { sources: Box::default() }), Class::New),
        (Event::Link(host::LinkDown::Cancel { run: fixtures::RUN, attempt: fixtures::ATTEMPT }), Class::Admitted),
        (
            Event::Process(Box::new(smith::process::Event::Received {
                owner: fixtures::AGENT,
                message: smith::Up::Call {
                    call: fixtures::CALL,
                    name: smith::CallName { activation: 1, completion: 1, position: 0 },
                    deadline: skein_lib::Time::ZERO,
                    ask: fixtures::delivery(),
                },
            })),
            Class::New,
        ),
        (
            Event::Process(Box::new(smith::process::Event::Received {
                owner: fixtures::AGENT,
                message: smith::Up::Turn { turn: fixtures::turn() },
            })),
            Class::Admitted,
        ),
    ] {
        assert_eq!(crate::class(&event), expected, "{event:?}");
    }
}
