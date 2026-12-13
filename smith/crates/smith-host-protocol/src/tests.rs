//! Opening entry points (protocol/channel.md, section 2).
use skein_channel::{Lower, StreamMode};
use skein_lib::{Queue, stream};
use smith_channel::Record;

use crate::{Component, Limits, Received};

#[test]
fn a_start_keeps_host_bytes_and_service_values_in_order() {
    use alloc::boxed::Box;
    use skein_lib::{Duration, Reader, Token};
    use smith_host_domain::channel;

    let limits = process_limits();
    let hooks = channel::HookTimes {
        deliver: None,
        finish: Some(channel::HookTime { time: Duration::from_secs(3600), asked: Duration::from_secs(7200) }),
        ceiling: Duration::from_secs(3600),
        fault: Box::default(),
    };
    let start = channel::Start {
        parts: Box::default(),
        tell_parts: false,
        live: None,
        messages: Box::default(),
        logical_run: Token::new(2),
        identity: Some(smith_domain::run::Identity::new(*b"stable-chat-name")),
        activation: 3,
        workspace: Some(Token::new(4)),
        charter: smith_host_world::charter_value(7),
        transcript: Some(smith_host_world::transcript_value(512)),
        answered: Box::from([channel::AnsweredCall {
            name: channel::CallName { activation: 1, completion: 2, position: 3 },
            tool: Box::from(*b"check"),
            reply: channel::SavedReply::Host { error: false, body: Box::from(*b"ok") },
        }]),
        directories: Box::from([channel::Directory {
            results: None,
            hooks: Some(hooks.clone()),
            host: Box::from(b"/host".as_slice()),
            root: Token::new(1),
            name: Box::from(*b"src"),
            writable: true,
            git: true,
            conflicts: Box::from([Box::from(*b"file")]),
        }]),
        grants: Box::from([channel::Grant {
            account: 5,
            generation: 6,
            valid: Duration::from_nanos(7),
            form: smith_host_domain::Form::Credential(smith_host_domain::Scheme::Bearer),
        }]),
    };
    let values = crate::Values {
        paths: Box::from([Box::from(*b"/tmp/src")]),
        credentials: Box::from([smith_protocol_translate::GrantValue::Bearer(Box::from(&b"secret"[..]))]),
    };
    let frame = crate::encode_start(
        start,
        channel::Window { turns: 1, bytes: 4096 },
        values,
        &limits.bodies,
        &limits.charter,
        &limits.transcript,
        &endpoints(),
    )
    .expect("bounded Start");
    assert_eq!(frame.kind(), 0x0100);
    let mut reader = Reader::new(&frame.bytes()[8..]);
    let start = smith_channel::Start::decode(&limits.bodies, &mut reader).expect("Start decodes");
    assert_eq!(start.activation, 3);
    assert_eq!((&start.identity), &Some(*b"stable-chat-name"));
    assert_eq!(
        smith_protocol_translate::decode_charter(start.charter.as_ref(), &limits.charter, &endpoints())
            .expect("typed charter"),
        smith_host_world::charter_value(7).into_value()
    );
    assert_eq!(
        smith_protocol_translate::decode_transcript(
            start.transcript.as_ref(),
            64,
            u32::MAX,
            &limits.transcript,
            &endpoints()
        )
        .expect("typed transcript")
        .expect("history"),
        smith_host_world::transcript_value(512).into_value()
    );
    assert_eq!(start.answered.get(0).expect("answered call").tool.as_ref(), b"check");
    let directory = start.workspace.as_ref().expect("workspace").directories.get(0).expect("directory");
    assert_eq!(directory.path.as_ref(), b"/tmp/src");
    let grant = start.grants.get(0).expect("grant");
    let smith_channel::GrantValue::Credential(value) = &grant.value else {
        panic!("bearer grant");
    };
    assert_eq!((&value.scheme), &smith_channel::Scheme::Bearer);
    assert!(value.bytes.expose() == b"secret");
    let charter = smith_host_world::charter_value(7).into_value();
    let decoded = smith_protocol_translate::start_context(start, charter, None).expect("decode the start context");
    let mounts = decoded.mounts.expect("the prepared mount");
    assert_eq!(mounts[0].hooks, Some(hooks));
}

#[test]
fn a_resumed_start_forwards_saved_turns_from_an_unconfigured_endpoint() {
    use alloc::boxed::Box;
    use skein_lib::{List, Reader, Token};
    use smith_host_domain::{Transcript, channel};

    let limits = process_limits();
    let mut names = List::with_capacity(1);
    names
        .push(smith_protocol_translate::Endpoint { name: Box::from(&b"old"[..]), number: 0, dialect: 0 })
        .expect("saved endpoint");
    let old_endpoints = smith_protocol_translate::Endpoints::new(names);
    let mut history = smith_host_world::transcript_value(512).into_value();
    let first = history.turns[0].clone();
    let second =
        smith_domain::Turn { kind: smith_domain::session::record::Kind::Ordinary, sequence: 2, ..first.clone() };
    history.turns = Box::from([first, second]);
    let mut bodies = List::with_capacity(2);
    for turn in &history.turns {
        let body = smith_protocol_translate::encode_turn(turn, &limits.transcript, &old_endpoints).expect("saved turn");
        bodies.push(body).expect("two saved turns");
    }
    let piece = smith_protocol_translate::transcript_piece(bodies.as_slice()).expect("saved piece");
    let decoded = smith_protocol_translate::decode_transcript(&piece, 2, u32::MAX, &limits.transcript, &endpoints())
        .expect("unconfigured endpoint is carried over")
        .expect("saved history");
    assert_eq!(decoded.endpoint, None);
    assert_eq!(decoded.turns[0].endpoint, None);
    let owned = decoded.owned_bytes().expect("decoded ownership") + skein_lib::len_u64(piece.len());
    assert!(Transcript::from_saved(decoded.clone(), piece.clone(), owned - 1).is_none());
    let transcript = Transcript::from_saved(decoded, piece.clone(), owned).expect("exact ownership bound");
    assert_eq!(transcript.owned_bytes(), owned);
    let start = channel::Start {
        parts: Box::default(),
        tell_parts: false,
        live: None,
        messages: Box::default(),
        logical_run: Token::new(2),
        identity: Some(smith_domain::run::Identity::new(*b"stable-chat-name")),
        activation: 3,
        workspace: None,
        charter: smith_host_world::charter_value(7),
        transcript: Some(transcript),
        answered: Box::default(),
        directories: Box::default(),
        grants: Box::default(),
    };
    let frame = crate::encode_start(
        start,
        channel::Window { turns: 1, bytes: 4096 },
        crate::Values { paths: Box::default(), credentials: Box::default() },
        &limits.bodies,
        &limits.charter,
        &limits.transcript,
        &endpoints(),
    )
    .expect("saved history does not require a configured endpoint");
    let start =
        smith_channel::Start::decode(&limits.bodies, &mut Reader::new(&frame.bytes()[8..])).expect("Start decodes");
    assert_eq!(start.transcript.as_ref(), piece.as_ref());
    let mut reader = Reader::new(start.transcript.as_ref());
    for body in &bodies {
        let length = reader.u32().expect("body length");
        assert_eq!(reader.bytes(length).expect("saved body"), body.as_ref());
    }
    assert!(reader.is_empty());
}

#[test]
fn the_host_sends_open_before_the_domain_hears_anything() {
    let limits = process_limits();
    let mut component = Component::new(&limits, StreamMode::Two, endpoints()).expect("checked schema");
    let mut to_service = Queue::<Received>::with_capacity(2);
    let mut below = Queue::<Lower>::with_capacity(8);
    component.open(&mut to_service, &mut below);
    assert!(to_service.is_empty());
    match below.pop() {
        Some(Lower::Read(stream::Down::Demand { .. })) => {}
        other => panic!("expected opening read: {other:?}"),
    }
    match below.pop() {
        Some(Lower::Write(stream::OutputDown::Room { .. })) => {}
        other => panic!("expected Open write room: {other:?}"),
    }
}

pub(super) fn process_limits() -> Limits {
    crate::fixture::small()
}

pub(super) fn launch() -> crate::Launch {
    use alloc::boxed::Box;
    crate::Launch {
        reach: None,
        program: Box::from(&b"smith"[..]),
        arguments: Box::from([Box::from(&b"agent"[..])]),
        environment: Box::from([Box::from(&b"LANG=C"[..])]),
        root: skein_io::kernel::Fd::new(4),
        directory: Box::from(&b"."[..]),
    }
}

#[test]
fn spawn_has_three_credential_free_standard_pipes() {
    use skein_io::{Request as IoRequest, kernel};
    use skein_lib::{Time, Token};

    let agent = Token::new(7);
    let mut process = crate::Process::new(agent, &process_limits(), 8, endpoints()).expect("channel");
    let mut below = Queue::with_capacity(8);
    process.spawn(launch(), Time::from_nanos(100), &mut below);
    assert_eq!(process.next_deadline(), Some(Time::from_nanos(100)));
    let Some(IoRequest::Spawn { owner, spawn }) = below.pop() else {
        panic!("one lower spawn");
    };
    assert_eq!(owner, process.io_owner());
    assert_eq!(&*spawn.program, b"smith");
    assert_eq!(&*spawn.args[0], b"agent");
    assert_eq!(&*spawn.env[0], b"LANG=C");
    assert_eq!(spawn.reach, None);
    assert_eq!(spawn.pipes.len(), 3);
    assert_eq!(spawn.pipes[0], kernel::Pipe { child: 0, way: kernel::Way::In, parent: None });
    assert_eq!(spawn.pipes[1], kernel::Pipe { child: 1, way: kernel::Way::Out, parent: None });
    assert_eq!(spawn.pipes[2], kernel::Pipe { child: 2, way: kernel::Way::Out, parent: None });
}

fn two_rule_reach() -> skein_io::kernel::Reach {
    use skein_io::kernel::{Fd, Reach, Rights, Rule};

    Reach {
        abi: Reach::ABI,
        rules: Box::new([
            Rule { root: Fd::new(4), path: b"workspace".as_slice().into(), rights: Rights::FULL },
            Rule { root: Fd::new(5), path: b"usr".as_slice().into(), rights: Rights::READ_EXECUTE },
        ]),
    }
}

#[test]
fn a_two_rule_reach_reaches_io_unchanged() {
    let mut launch = launch();
    let reach = Box::new(two_rule_reach());
    launch.reach = Some(reach.clone());
    let mut process =
        crate::Process::new(skein_lib::Token::new(7), &process_limits(), 8, endpoints()).expect("channel");
    let mut below = Queue::with_capacity(1);
    process.spawn(launch, skein_lib::Time::from_nanos(100), &mut below);
    let Some(skein_io::Request::Spawn { spawn, .. }) = below.pop() else { panic!("one lower spawn") };
    assert_eq!(spawn.reach, Some(reach));
}

#[test]
fn refused_reach_reports_the_kernel_words_in_unspawned() {
    use skein_io::{Error as IoError, Event as IoEvent, kernel};
    use skein_lib::{Time, Token};

    let agent = Token::new(7);
    let mut process = crate::Process::new(agent, &process_limits(), 8, endpoints()).expect("channel");
    let owner = process.io_owner();
    let mut below = Queue::with_capacity(1);
    let mut above = Queue::with_capacity(1);
    let mut launch = launch();
    launch.reach = Some(Box::new(two_rule_reach()));
    process.spawn(launch, Time::from_nanos(100), &mut below);
    below.pop().expect("one lower spawn");
    process.from_io(
        Time::from_nanos(2),
        IoEvent::Failed { owner, error: IoError::Reach(kernel::Unenforced::Rule { index: 1, errno: 2_i32 }) },
        &mut above,
        &mut below,
    );
    assert!(above.is_empty());
    process.from_io(Time::from_nanos(2), IoEvent::Closed { owner }, &mut above, &mut below);
    assert_eq!(above.pop(), Some(crate::ProcessEvent::Unspawned {
        agent,
        exit: None,
        detail: b"reach rule 1 failed: ENOENT (2); check its root, path and rights, and let the container's seccomp profile admit Landlock calls".as_slice().into(),
    }));
    assert!(above.is_empty());
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "test rejects every other terminal")]
fn refused_spawn_reports_one_unspawned_terminal() {
    use skein_io::{Error as IoError, Event as IoEvent};
    use skein_lib::{Time, Token};

    let agent = Token::new(7);
    let mut process = crate::Process::new(agent, &process_limits(), 8, endpoints()).expect("channel");
    let io_owner = process.io_owner();
    let mut below = Queue::with_capacity(8);
    let mut above = Queue::with_capacity(8);
    process.spawn(launch(), Time::from_nanos(100), &mut below);
    below.pop();
    process.from_io(
        Time::from_nanos(2),
        IoEvent::Failed { owner: io_owner, error: IoError::Busy },
        &mut above,
        &mut below,
    );
    process.from_io(Time::from_nanos(2), IoEvent::Closed { owner: io_owner }, &mut above, &mut below);
    match above.pop().expect("one terminal") {
        crate::ProcessEvent::Unspawned { agent: observed, exit, detail } => {
            assert_eq!(observed, agent);
            assert_eq!(exit, None);
            assert!(detail.is_empty());
        }
        other => panic!("unexpected event: {other:?}"),
    }
    assert!(above.is_empty());
}

#[test]
fn a_spawn_terminal_after_its_timeout_aborts_the_new_child_and_pipes() {
    use skein_io::{Event as IoEvent, Request as IoRequest};
    use skein_lib::{Time, Token, stream};

    let mut process = crate::Process::new(Token::new(7), &process_limits(), 4, endpoints()).expect("channel");
    let io_owner = process.io_owner();
    let mut below = Queue::uncapped();
    let mut above = Queue::uncapped();
    process.spawn(launch(), Time::from_nanos(100), &mut below);
    below.pop().expect("spawn request");
    process.fire(Time::from_nanos(101), &mut above, &mut below);
    assert!(above.is_empty());
    assert!(below.is_empty(), "the spawn terminal still owns the new resources");
    let child = Token::new(8);
    let input = Token::new(9);
    let output = Token::new(10);
    let error = Token::new(11);
    process.from_io(
        Time::from_nanos(102),
        IoEvent::Spawned { owner: io_owner, child, pipes: Box::from([input, output, error]) },
        &mut above,
        &mut below,
    );
    for entity in [child, input, output] {
        assert_eq!(below.pop(), Some(IoRequest::Abort { entity }));
    }
    assert_eq!(
        below.pop(),
        Some(IoRequest::Stream {
            stream: error,
            down: stream::Down::Demand { read: stream::Read::Arrived { max: 4096 }, room: 0 },
        })
    );
    assert!(below.is_empty());
    assert!(above.is_empty(), "failed opening waits for containment before Unspawned");
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "test rejects every other terminal")]
fn expired_opening_kills_child_and_keeps_errors_tail() {
    use alloc::boxed::Box;
    use skein_io::{Event as IoEvent, Request as IoRequest};
    use skein_lib::{Time, Token, stream};

    let agent = Token::new(7);
    let child = Token::new(8);
    let input = Token::new(9);
    let output = Token::new(10);
    let error = Token::new(11);
    let mut process = crate::Process::new(agent, &process_limits(), 4, endpoints()).expect("channel");
    let io_owner = process.io_owner();
    let mut below = Queue::with_capacity(16);
    let mut above = Queue::with_capacity(8);
    process.spawn(launch(), Time::from_nanos(100), &mut below);
    below.pop();
    process.from_io(
        Time::from_nanos(101),
        IoEvent::Spawned { owner: io_owner, child, pipes: Box::from([input, output, error]) },
        &mut above,
        &mut below,
    );
    assert_eq!(process.next_deadline(), None);
    assert_eq!(below.pop(), Some(IoRequest::Abort { entity: child }));
    assert_eq!(below.pop(), Some(IoRequest::Abort { entity: input }));
    assert_eq!(below.pop(), Some(IoRequest::Abort { entity: output }));
    assert_eq!(
        below.pop(),
        Some(IoRequest::Stream {
            stream: error,
            down: stream::Down::Demand { read: stream::Read::Arrived { max: 4096 }, room: 0 }
        })
    );
    process.from_io(
        Time::from_nanos(102),
        IoEvent::Stream { owner: error, up: stream::Up::Bytes(Box::from(&b"abcdef"[..])) },
        &mut above,
        &mut below,
    );
    below.pop();
    process.from_io(
        Time::from_nanos(102),
        IoEvent::Stream { owner: error, up: stream::Up::End },
        &mut above,
        &mut below,
    );
    assert_eq!(below.pop(), Some(IoRequest::Close { entity: error }));
    process.from_io(
        Time::from_nanos(103),
        IoEvent::Exited { owner: io_owner, exit: skein_io::kernel::Exit::Code(1) },
        &mut above,
        &mut below,
    );
    below.pop();
    below.pop();
    for owner in [input, output, error, io_owner] {
        process.from_io(Time::from_nanos(104), IoEvent::Closed { owner }, &mut above, &mut below);
    }
    match above.pop().expect("unspawned") {
        crate::ProcessEvent::Unspawned { agent: observed, exit, detail } => {
            assert_eq!(observed, agent);
            assert_eq!(exit, Some(skein_io::kernel::Exit::Code(1)));
            assert_eq!(&*detail, b"cdef");
        }
        other => panic!("unexpected event: {other:?}"),
    }
    assert!(above.is_empty());
}

#[test]
fn host_stop_signals_keep_the_child_identity() {
    use alloc::boxed::Box;
    use skein_io::{Event as IoEvent, Request as IoRequest, kernel};
    use skein_lib::{Time, Token};

    let agent = Token::new(7);
    let child = Token::new(8);
    let mut process = crate::Process::new(agent, &process_limits(), 4, endpoints()).expect("channel");
    let io_owner = process.io_owner();
    let mut below = Queue::with_capacity(16);
    let mut above = Queue::with_capacity(8);
    process.spawn(launch(), Time::from_nanos(100), &mut below);
    below.pop();
    process.from_io(
        Time::from_nanos(1),
        IoEvent::Spawned { owner: io_owner, child, pipes: Box::from([Token::new(9), Token::new(10), Token::new(11)]) },
        &mut above,
        &mut below,
    );
    below.pop();
    process.signal(kernel::Signal::Terminate, kernel::Reason::Unknown, &mut below);
    process.signal(kernel::Signal::Kill, kernel::Reason::Grace, &mut below);
    assert_eq!(
        below.pop(),
        Some(IoRequest::Signal {
            child,
            to: kernel::Target::Child,
            signal: kernel::Signal::Terminate,
            reason: kernel::Reason::Unknown
        })
    );
    assert_eq!(
        below.pop(),
        Some(IoRequest::Signal {
            child,
            to: kernel::Target::Child,
            signal: kernel::Signal::Kill,
            reason: kernel::Reason::Grace
        })
    );
}

pub(super) fn endpoints() -> smith_protocol_translate::Endpoints {
    let mut names = skein_lib::List::with_capacity(1);
    names.push(smith_protocol_translate::Endpoint { name: Box::new([]), number: 0, dialect: 0 }).expect("one endpoint");
    smith_protocol_translate::Endpoints::new(names)
}

#[test]
fn a_delivery_ask_decodes_into_its_named_values_before_domain_ingress() {
    use alloc::boxed::Box;
    use skein_lib::{Duration, List};
    use smith_channel as wire;
    use smith_domain::run::outcome::{Change, Field};

    let source = Change { fields: Box::new([Field { name: Box::from(*b"ticket"), value: Box::from(*b"host value") }]) };
    let mut fields = List::with_capacity(1);
    fields
        .push(wire::Field { name: source.fields[0].name.clone(), text: source.fields[0].value.clone() })
        .expect("one field");
    let ask = wire::Ask::Deliver(wire::DeliverAsk { fields });
    let name = wire::CallName { activation: 1, completion: 2, position: 3 };
    let record = wire::Call { name, effect: wire::Effect::Write, deadline: Duration::from_secs(30), ask };
    let Some(smith_host_domain::Ask::Deliver { fields }) = crate::translate::decode_ask(&record).expect("typed ask")
    else {
        panic!("delivery enters the typed parent face")
    };
    assert_eq!(fields.into_value(), source);
}

#[test]
fn invalid_start_round_trip_keeps_ripgrep_budget_reasons_and_price_rates() {
    use skein_lib::{Duration, Reader};
    use smith_domain::run;
    use smith_host_domain::channel as host;
    let reasons = [
        (run::Invalid::Ripgrep, host::RunInvalid::Ripgrep),
        (
            run::Invalid::Budget(run::BudgetRefusal::Ceiling(run::Ceiling::Turns(4096))),
            host::RunInvalid::Budget(host::BudgetRefusal::Ceiling(host::Ceiling::Turns(4096))),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Ceiling(run::Ceiling::Spend(1_000_000_000))),
            host::RunInvalid::Budget(host::BudgetRefusal::Ceiling(host::Ceiling::Spend(1_000_000_000))),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Ceiling(run::Ceiling::Time(Duration::from_secs(86_400)))),
            host::RunInvalid::Budget(host::BudgetRefusal::Ceiling(host::Ceiling::Time(Duration::from_secs(86_400)))),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Empty(run::Part::Turns)),
            host::RunInvalid::Budget(host::BudgetRefusal::Empty(host::Part::Turns)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Empty(run::Part::Spend)),
            host::RunInvalid::Budget(host::BudgetRefusal::Empty(host::Part::Spend)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Empty(run::Part::Time)),
            host::RunInvalid::Budget(host::BudgetRefusal::Empty(host::Part::Time)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Reserve(run::Part::Turns)),
            host::RunInvalid::Budget(host::BudgetRefusal::Reserve(host::Part::Turns)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Reserve(run::Part::Spend)),
            host::RunInvalid::Budget(host::BudgetRefusal::Reserve(host::Part::Spend)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Reserve(run::Part::Time)),
            host::RunInvalid::Budget(host::BudgetRefusal::Reserve(host::Part::Time)),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Checks {
                reserve: Duration::from_secs(59),
                checks: Duration::from_secs(60),
            }),
            host::RunInvalid::Budget(host::BudgetRefusal::Checks {
                reserve: Duration::from_secs(59),
                checks: Duration::from_secs(60),
            }),
        ),
        (
            run::Invalid::Budget(run::BudgetRefusal::Completion { most: 123 }),
            host::RunInvalid::Budget(host::BudgetRefusal::Completion { most: 123 }),
        ),
        (run::Invalid::Price(run::Rate::Input), host::RunInvalid::Price(host::Rate::Input)),
        (run::Invalid::Price(run::Rate::Cached), host::RunInvalid::Price(host::Rate::Cached)),
        (run::Invalid::Price(run::Rate::CacheWrite), host::RunInvalid::Price(host::Rate::CacheWrite)),
        (run::Invalid::Price(run::Rate::Output), host::RunInvalid::Price(host::Rate::Output)),
    ];
    for (reason, expected) in reasons {
        let record = smith_protocol_translate::answer_record(
            skein_lib::Time::ZERO,
            run::Answer::Refused(run::Refusal::Invalid(reason)),
            None,
            Box::default(),
            &smith_channel::CEILINGS,
            &smith_charter::CEILINGS,
        )
        .expect("bounded refusal");
        let encoded = record.encode(&smith_channel::CEILINGS).expect("bounded refusal");
        let record =
            smith_channel::Answer::decode(&smith_channel::CEILINGS, &mut Reader::new(&encoded)).expect("wire refusal");
        let decoded = crate::answer::decode_answer(&record, &smith_charter::CEILINGS).expect("host refusal");
        assert_eq!(decoded.result, host::RunResult::Refused { refusal: host::Refusal::Invalid(expected) });
        assert_eq!((decoded.spent, decoded.turns), (0, 0));
    }
}

#[test]
fn the_host_reserves_its_joint_start_frame_in_its_sending_direction() {
    let mut limits = process_limits();
    limits.start_bytes = 32_065_030;
    let required = crate::output_bytes(&limits).expect("directional output");
    assert_eq!(required, limits.start_bytes + 8);
    limits.channel.output_bytes = required;
    let schema = smith_protocol_channel::schema_for_start(&limits.bodies, limits.start_bytes).expect("joint schema");
    schema.check(skein_channel::Role::Initiator, &limits.channel).expect("exact host frame allowance");
    Component::new(&limits, StreamMode::Two, endpoints()).expect("constructor uses the same joint schema");
    limits.channel.output_bytes = required - 1;
    assert_eq!(schema.check(skein_channel::Role::Initiator, &limits.channel), Err(skein_channel::SchemaError::Kind));
    match Component::new(&limits, StreamMode::Two, endpoints()) {
        Err(error) => assert_eq!(error, crate::Error::Channel(skein_channel::SchemaError::Kind)),
        Ok(_) => panic!("short host output was admitted"),
    }
    // A responder's smaller sending allowance cannot stand in for the host's Start.
    limits.channel.output_bytes = 8_388_642;
    match Component::new(&limits, StreamMode::Two, endpoints()) {
        Err(error) => assert_eq!(error, crate::Error::Channel(skein_channel::SchemaError::Kind)),
        Ok(_) => panic!("short host output was admitted"),
    }
}

#[test]
fn the_answer_carries_the_exhausted_account_and_its_remaining_wait() {
    use skein_lib::{Duration, Time};
    use smith_domain::run;
    use smith_host_domain as host;
    for (reset_at, expected) in [
        (Some(Time::from_nanos(100_000_000)), Some(Duration::from_nanos(80_000_000))),
        (Some(Time::ZERO), Some(Duration::ZERO)),
        (None, None),
    ] {
        let answer = run::Answer::Failed {
            failure: run::RunFailure::Model(run::Fault::Limited { account: 23, reset_at }),
            spent: run::Spend::ZERO,
            turns: 0,
        };
        let record = smith_protocol_translate::answer_record(
            Time::from_nanos(20_000_000),
            answer,
            None,
            Box::default(),
            &smith_channel::CEILINGS,
            &smith_charter::CEILINGS,
        )
        .expect("bounded answer");
        let decoded = crate::answer::decode_answer(&record, &smith_charter::CEILINGS).expect("host answer");
        assert_eq!(
            decoded.result,
            host::RunResult::Failed {
                failure: host::RunFailure::Model(host::ModelFault::Limited { account: 23, reset: expected }),
            }
        );
    }
}

#[test]
fn the_answer_carries_budget_usage_and_bound_in_the_runs_unit() {
    use skein_lib::Time;
    use smith_domain::run;
    use smith_host_domain as host;
    for (exhausted, expected) in [
        (run::Exhausted::Turns, host::Exhausted::Turns),
        (run::Exhausted::Spend, host::Exhausted::Spend),
        (run::Exhausted::Time, host::Exhausted::Time),
    ] {
        let answer = run::Answer::Failed {
            failure: run::RunFailure::Budget { exhausted, used: Some(1073), bound: Some(1000) },
            spent: run::Spend::ZERO,
            turns: 0,
        };
        let record = smith_protocol_translate::answer_record(
            Time::ZERO,
            answer,
            None,
            Box::default(),
            &smith_channel::CEILINGS,
            &smith_charter::CEILINGS,
        )
        .expect("bounded answer");
        let decoded = crate::answer::decode_answer(&record, &smith_charter::CEILINGS).expect("host answer");
        assert_eq!(
            decoded.result,
            host::RunResult::Failed {
                failure: host::RunFailure::Budget { exhausted: expected, used: Some(1073), bound: Some(1000) },
            }
        );
    }
}

#[test]
fn a_hosts_standard_error_keeps_its_last_bytes_whatever_its_deliveries() {
    use skein_io::{Event as IoEvent, Request as IoRequest};
    use skein_lib::{Time, Token, stream};
    // The host's kept detail bound (smith/docs/design/domain/host.md, section 4).
    const PANIC_DETAIL_BYTES: usize = 1024;
    let report = panic_report("main", "agent.rs:42:7", "the burst panicked");
    let panic_detail = &report.as_bytes()[report.len() - PANIC_DETAIL_BYTES..];
    assert!(panic_detail.ends_with(b"thread 'main' panicked at agent.rs:42:7:\nthe burst panicked\n"));
    for (stderr, detail_bytes, expected) in [
        (report.as_bytes(), u32::try_from(PANIC_DETAIL_BYTES).expect("detail bound fits"), panic_detail),
        (b"abcdefghijklmnopqrst".as_slice(), 8, b"mnopqrst".as_slice()),
    ] {
        for cut in [20, 1, 4096] {
            let mut process =
                crate::Process::new(Token::new(7), &process_limits(), detail_bytes, endpoints()).expect("channel");
            let owner = process.io_owner();
            let mut below = Queue::with_capacity(16);
            let mut above = Queue::with_capacity(8);
            process.spawn(launch(), Time::ZERO, &mut below);
            below.pop();
            let event = IoEvent::Spawned {
                owner,
                child: Token::new(8),
                pipes: Box::new([Token::new(9), Token::new(10), Token::new(11)]),
            };
            process.from_io(Time::ZERO, event, &mut above, &mut below);
            while below.pop().is_some() {}
            for bytes in stderr.chunks(cut) {
                let up = stream::Up::Bytes(Box::from(bytes));
                process.from_io(Time::ZERO, IoEvent::Stream { owner: Token::new(11), up }, &mut above, &mut below);
                assert_eq!(
                    below.pop(),
                    Some(IoRequest::Stream {
                        stream: Token::new(11),
                        down: stream::Down::Demand { read: stream::Read::Arrived { max: 4096 }, room: 0 }
                    })
                );
            }
            for closed in [Token::new(9), Token::new(10), Token::new(11), owner] {
                process.from_io(Time::ZERO, IoEvent::Closed { owner: closed }, &mut above, &mut below);
            }
            assert_eq!(
                above.pop(),
                Some(crate::ProcessEvent::Unspawned { agent: Token::new(7), exit: None, detail: Box::from(expected) })
            );
            assert!(above.is_empty());
        }
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "programming-model.md, section 10.2: formatting a deterministic panic report fixture"
)]
fn panic_report(name: &str, location: &str, message: &str) -> String {
    use core::fmt::Write;

    // Each numbered frame is over 16 bytes: 256 frames exceed a 4096-byte stderr read.
    const FRAMES: usize = 256;
    let mut backtrace = String::new();
    for frame in 0..FRAMES {
        writeln!(backtrace, "{frame:4}: agent::run::poll").expect("write a frame");
    }
    let line = alloc::format!("thread '{name}' panicked at {location}:\n{message}\n");
    alloc::format!("\n{line}stack backtrace:\n{backtrace}\n{line}")
}

#[test]
fn each_version_4_fault_reads_as_its_own() {
    use smith_channel as wire;
    use smith_host_domain as host;
    for (fault, expected) in fault_rows() {
        let value = wire::ModelFaultValue { value: fault };
        let reason = wire::RunFailure::Model(value);
        let result = wire::RunResult::Failed(wire::Failed { reason });
        let record = wire::Answer {
            turns: 0,
            spent: 0,
            last_read: None,
            result,
            cut_short: skein_lib::List::with_capacity(0),
            parked_budget: None,
        };
        let decoded = crate::answer::decode_answer(&record, &smith_charter::CEILINGS).unwrap();
        assert_eq!(decoded.result, host::RunResult::Failed { failure: host::RunFailure::Model(expected) });
    }
}

fn wire_completion(failure: smith_channel::CompletionFailure) -> smith_channel::ModelFault {
    use smith_channel as wire;
    wire::ModelFault::Completion(wire::CompletionFault {
        status: None,
        failure,
        evidence: wire::CompletionEvidence::Unknown,
        retry_after: None,
        model: 1,
        attempts: 2,
        code: b"code".as_slice().into(),
        request_id: b"request".as_slice().into(),
        field: b"feature".as_slice().into(),
    })
}

fn host_completion(failure: smith_host_domain::CompletionFailure) -> smith_host_domain::ModelFault {
    use smith_host_domain as host;
    host::ModelFault::Completion {
        failure,
        evidence: host::CompletionEvidence::Unknown,
        model: 1,
        attempts: 2,
        report: host::Report {
            status: None,
            code: b"code".as_slice().into(),
            request: b"request".as_slice().into(),
            field: b"feature".as_slice().into(),
        },
    }
}

fn fault_rows() -> [(smith_channel::ModelFault, smith_host_domain::ModelFault); 12] {
    use smith_channel as wire;
    use smith_host_domain as host;
    [
        (wire::ModelFault::Provider, host::ModelFault::Provider),
        (wire::ModelFault::Declined, host::ModelFault::Declined),
        (wire::ModelFault::Truncated, host::ModelFault::Truncated),
        (wire::ModelFault::Malformed, host::ModelFault::Malformed),
        (
            wire::ModelFault::Limited(wire::LimitedFault { account: 7, reset: None }),
            host::ModelFault::Limited { account: 7, reset: None },
        ),
        (
            wire::ModelFault::Refused(wire::RefusedFault { account: 7, code: b"quota".as_slice().into() }),
            host::ModelFault::Refused { account: 7, code: b"quota".as_slice().into() },
        ),
        (
            wire::ModelFault::Unauthorized(wire::UnauthorizedFault { account: 8 }),
            host::ModelFault::Unauthorized { account: 8 },
        ),
        (
            wire::ModelFault::Program(wire::ProgramFault {
                name: b"login".as_slice().into(),
                exit: Some(2),
                detail: b"unavailable".as_slice().into(),
            }),
            host::ModelFault::Program {
                name: b"login".as_slice().into(),
                exit: Some(2),
                detail: b"unavailable".as_slice().into(),
            },
        ),
        (
            wire::ModelFault::Untooled(wire::ProgramFault {
                name: b"claude_code".as_slice().into(),
                exit: None,
                detail: b"smith: the program started without smith's tools".as_slice().into(),
            }),
            host::ModelFault::Untooled {
                name: b"claude_code".as_slice().into(),
                detail: b"smith: the program started without smith's tools".as_slice().into(),
            },
        ),
        (wire_completion(wire::CompletionFailure::Refused), host_completion(host::CompletionFailure::Refused)),
        (wire_completion(wire::CompletionFailure::Unsupported), host_completion(host::CompletionFailure::Unsupported)),
        (
            wire_completion(wire::CompletionFailure::Exhausted),
            host_completion(host::CompletionFailure::Exhausted { retry_after: None }),
        ),
    ]
}

#[test]
fn a_save_ask_has_no_fields_and_requires_a_write_effect() {
    use smith_channel as wire;
    for effect in [wire::Effect::Read, wire::Effect::Write] {
        let name = wire::CallName { activation: 1, completion: 2, position: 3 };
        let record = wire::Call { name, effect, deadline: skein_lib::Duration::from_secs(30), ask: wire::Ask::Save };
        let expected = if record.effect == wire::Effect::Write { Some(smith_host_domain::Ask::Save) } else { None };
        assert_eq!(crate::translate::decode_ask(&record).expect("typed save"), expected);
    }
}

#[test]
fn a_completion_report_keeps_status_separate_from_evidence() {
    use smith_channel as wire;
    use smith_host_domain as host;
    for status in [Some(403), None] {
        let wire::ModelFault::Completion(fault) = wire_completion(wire::CompletionFailure::Unavailable) else {
            panic!("completion fixture")
        };
        let mut parts = fault;
        parts.status = status;
        parts.evidence = wire::CompletionEvidence::Unsent;
        let fault = wire::ModelFault::Completion(parts);
        let fault = wire::ModelFaultValue { value: fault };
        let result = wire::RunResult::Failed(wire::Failed { reason: wire::RunFailure::Model(fault) });
        let record = wire::Answer {
            turns: 0,
            spent: 0,
            last_read: None,
            result,
            cut_short: skein_lib::List::with_capacity(0),
            parked_budget: None,
        };
        let decoded = crate::answer::decode_answer(&record, &smith_charter::CEILINGS).expect("host answer");
        assert_eq!(
            decoded.result,
            host::RunResult::Failed {
                failure: host::RunFailure::Model(host::ModelFault::Completion {
                    failure: host::CompletionFailure::Unavailable,
                    evidence: host::CompletionEvidence::Unsent,
                    model: 1,
                    attempts: 2,
                    report: host::Report {
                        status,
                        code: b"code".as_slice().into(),
                        request: b"request".as_slice().into(),
                        field: b"feature".as_slice().into(),
                    },
                })
            }
        );
    }
}

#[test]
fn a_typed_resume_start_fits_the_ordinary_turn_and_answer_piece() {
    use skein_lib::{Reader, Token, Writer};
    use smith_domain::session::{llm, record};
    use smith_host_domain::{Transcript, TurnValue, channel};
    use smith_protocol_translate::{encode_part, encode_turn, transcript_piece};

    let answer = |payload: &[u8]| {
        let mut replay = Writer::new(payload.len().checked_add(7).expect("synthetic envelope length"));
        replay.put(&[0, 1, 3]).expect("Responses envelope version and provider");
        replay.put(&u32::try_from(payload.len()).expect("synthetic length").to_be_bytes()).expect("length");
        replay.put(payload).expect("synthetic replay");
        llm::Message { role: llm::Role::Assistant, content: Box::new([llm::Block::Opaque { bytes: replay.finish() }]) }
    };
    let mut limits = process_limits();
    let endpoints = endpoints();
    let mut history = smith_host_world::transcript_value(512).into_value();
    let mut ordinary = history.turns[0].clone();
    ordinary.messages = Box::new([answer(br#"{"type":"reasoning","summary":[]}"#)]);
    let llm::Block::Opaque { bytes } = &ordinary.messages[0].content[0] else { unreachable!("opaque fixture") };
    limits.transcript.opaque_bytes = u32::try_from(bytes.len()).expect("ordinary replay fits exactly");
    let expected = transcript_piece(&[encode_turn(&ordinary, &limits.transcript, &endpoints).expect("ordinary turn")])
        .expect("ordinary piece");
    limits.bodies.start_transcript = u32::try_from(expected.len()).expect("ordinary transcript fits exactly");
    ordinary.kind = record::Kind::Ordinary;
    let expected_part = encode_part(&ordinary, &limits.transcript, &endpoints).expect("ordinary answer part");
    limits.bodies.kept_part_body = u32::try_from(expected_part.len()).expect("ordinary answer fits exactly");
    let display = answer(br#"{"type":"reasoning","summary":[{"type":"summary_text","text":"synthetic display"}]}"#);
    history.turns[0].messages = Box::new([display.clone()]);
    ordinary.messages = Box::new([display]);
    let part = channel::KeptPart {
        activation: 6,
        turn: 1,
        thread: 0,
        call: 0,
        kind: record::PartKind::Answer,
        body: TurnValue::new(ordinary, u64::MAX).expect("owned part"),
    };
    let start = channel::Start {
        parts: Box::new([part]),
        tell_parts: true,
        live: None,
        messages: Box::default(),
        logical_run: Token::new(2),
        identity: None,
        activation: 7,
        workspace: None,
        charter: smith_host_world::charter_value(7),
        transcript: Some(Transcript::new(history, u64::MAX).expect("owned history without saved bytes")),
        answered: Box::default(),
        directories: Box::default(),
        grants: Box::default(),
    };
    let frame = crate::encode_start(
        start,
        channel::Window { turns: 2, bytes: 4096 },
        crate::Values { paths: Box::default(), credentials: Box::default() },
        &limits.bodies,
        &limits.charter,
        &limits.transcript,
        &endpoints,
    )
    .expect("ordinary start fits");
    let record = smith_channel::Start::decode(&limits.bodies, &mut Reader::new(&frame.bytes()[8..])).expect("start");
    assert_eq!(record.transcript, expected);
    let mut parts = Reader::new(&record.parts);
    let length = parts.u32().expect("part length");
    let part = smith_channel::KeptPart::decode(&limits.bodies, &mut Reader::new(parts.bytes(length).expect("part")))
        .expect("kept answer");
    assert_eq!(part.body, expected_part);
    assert!(parts.is_empty());
}
