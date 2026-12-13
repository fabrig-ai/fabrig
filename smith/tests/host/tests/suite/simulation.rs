//! Supervision stories, entirely through boundary
//! observations (domain/host.md, section 10; testing-strategy.md, sections 2.2, 6).
use skein_lib::{Duration, Time, Token};
use smith_host_domain::{
    Answer, Ask, CallName, Delivered, Delivery, Down, Effect, End, Fault, Grant, Input, Invalid, MessageRefusal,
    ModelFault, Receipt, Reply, RunFailure, RunResult, Signal, Start, Turn, Up,
};
use smith_host_domain::{parent, process};
use smith_host_world::{Lower, World, limits, start};

fn call(world: &mut World, callback: u64, completion: u32, delivery: bool, deadline: u64) {
    let ask = if delivery {
        Ask::Deliver { fields: smith_host_world::fields_value(64) }
    } else {
        Ask::Host { tool: Box::from(&b"tool"[..]), effect: Effect::Write, body: Box::from(&b"request"[..]) }
    };
    world.up(Up::Call {
        call: Token::new(callback),
        name: CallName { activation: 1, completion, position: 2 },
        deadline: Time::ZERO.saturating_add(Duration::from_secs(deadline)),
        ask,
    });
}

#[test]
fn call_from_a_different_activation_is_a_channel_rule_fault() {
    let mut world = World::new(50, limits());
    world.live();
    world.up(Up::Call {
        call: Token::new(20),
        name: CallName { activation: 2, completion: 1, position: 0 },
        deadline: Time::ZERO.saturating_add(Duration::from_secs(100)),
        ask: Ask::Host { tool: b"tool".as_slice().into(), effect: Effect::Read, body: b"{}".as_slice().into() },
    });
    faulted(&mut world, Fault::Rules);
}
fn reply(world: &mut World, callback: u64, response: Reply) {
    world.event(Input::Parent(parent::Event::Answer {
        agent: world.agent(),
        call: Token::new(callback),
        reply: response,
    }));
}
fn last(world: &mut World, result: RunResult, turns: u32, spent: u64) {
    let read = world.seen.read;
    world.up(Up::Answer {
        answer: Answer { cut_short: Box::default(), parked_budget: None, read, turns, spent, result },
    });
}
fn finish(world: &mut World) {
    last(world, RunResult::Parked, 0, 0);
    world.clean_end();
}
fn faulted(world: &mut World, fault: Fault) {
    assert_eq!(world.seen.fault, Some(fault));
    world.clean_end();
}
fn receipts(text: &[u8]) -> Delivered {
    Delivered::new(Box::new([Receipt::new(0, Box::from(text)).expect("valid receipt")])).expect("valid sealed delivery")
}
fn turn(world: &mut World, number: u32, spent: u64, read: Option<Token>, bytes: usize) {
    world.up(turn_record(number, spent, read, bytes));
}
fn turn_record(number: u32, spent: u64, read: Option<Token>, bytes: usize) -> Up {
    Up::Turn {
        turn: Turn {
            spent,
            read,
            ..smith_host_world::turn(number, smith_host_world::turn_value(u64::try_from(bytes).expect("fixture bytes")))
        },
    }
}
fn message(world: &mut World, name: u64, bytes: usize) {
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.agent(),
        name: Token::new(name),
        label: Box::new([]),
        text: vec![b'm'; bytes].into_boxed_slice(),
    }));
}
fn grant(world: &mut World, generation: u64) {
    world.event(Input::Parent(parent::Event::Grant {
        agent: world.agent(),
        grant: Grant {
            account: 1,
            generation,
            valid: Duration::from_secs(60),
            form: smith_host_domain::Form::Credential(smith_host_domain::Scheme::Bearer),
        },
    }));
}
fn count_answers(world: &World, wanted: Token) -> usize {
    world
        .seen
        .down
        .iter()
        .filter(|message| match message {
            Down::Answer { call, .. } => *call == wanted,
            Down::Start { .. }
            | Down::Message { .. }
            | Down::PartKept { .. }
            | Down::Acknowledge { .. }
            | Down::Renewals { .. }
            | Down::Grant { .. }
            | Down::Cancel
            | Down::Drain { .. } => false,
        })
        .count()
}

#[test]
fn process_started_precedes_agent_admitted_and_start_is_first() {
    let mut world = World::new(1, limits());
    world.spawn(start());
    assert!(world.seen.agent.is_none());
    assert!(!world.seen.admitted);
    // A guessed lower token before Started is not a legitimate parent handle.
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.owner(),
        name: Token::new(2),
        label: Box::new([]),
        text: Box::from(&b"early"[..]),
    }));
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::Ending]
    );
    world.spawned();
    assert!(!world.seen.admitted);
    match world.seen.down.first().expect("Start issued") {
        Down::Start { start: seen, window } => {
            assert_eq!(
                *window,
                smith_host_domain::Window { turns: limits().turns, bytes: limits().unacknowledged_bytes }
            );
            assert_eq!(seen.charter, start().charter);
            assert_eq!(seen.transcript, start().transcript);
            assert_eq!(seen.answered, start().answered);
            assert_eq!(seen.workspace, None);
        }
        Down::Message { .. }
        | Down::Answer { .. }
        | Down::PartKept { .. }
        | Down::Acknowledge { .. }
        | Down::Renewals { .. }
        | Down::Grant { .. }
        | Down::Cancel
        | Down::Drain { .. } => {
            panic!("Start must be first")
        }
    }
    // Messages may queue while Start is still owned by the lower Send.
    for name in 11..14 {
        message(&mut world, name, 62);
    }
    assert_eq!(world.seen.down.len(), 1);
    world.sent();
    world.up(Up::Admitted);
    assert!(world.seen.admitted);
    for _ in 0..3 {
        world.sent();
    }
    finish(&mut world);
}

#[test]
fn admission_refusals_preserve_separate_process_rights() {
    let cases = [
        (Start { charter: smith_host_world::charter_value(limits().charter_bytes + 1), ..start() }, Invalid::Charter),
        (
            Start { transcript: Some(smith_host_world::transcript_value(limits().transcript_bytes + 1)), ..start() },
            Invalid::Transcript,
        ),
        (
            Start {
                answered: Box::new([smith_host_domain::AnsweredCall {
                    name: CallName { activation: 1, completion: 1, position: 0 },
                    tool: Box::from(&b"tool"[..]),
                    reply: smith_host_domain::SavedReply::Host {
                        error: false,
                        body: vec![0; usize::try_from(limits().answered_bytes + 1).expect("answer bound")]
                            .into_boxed_slice(),
                    },
                }]),
                ..start()
            },
            Invalid::Answered,
        ),
        (
            Start {
                grants: Box::new([Grant {
                    account: 1,
                    generation: 0,
                    valid: Duration::ZERO,
                    form: smith_host_domain::Form::Credential(smith_host_domain::Scheme::Bearer),
                }]),
                ..start()
            },
            Invalid::Grants,
        ),
        (
            Start {
                directories: Box::new([smith_host_domain::Directory {
                    results: None,
                    hooks: None,
                    host: Box::from(b"/host".as_slice()),
                    root: Token::new(1),
                    name: Box::from(&b"a"[..]),
                    writable: false,
                    git: false,
                    conflicts: Box::new([Box::from(&b"file"[..])]),
                }]),
                ..start()
            },
            Invalid::Directories,
        ),
        (Start { activation: 0, ..start() }, Invalid::Activation),
    ];
    for (seed, (request, invalid)) in cases.into_iter().enumerate() {
        let mut world = World::new(u64::try_from(seed).expect("case seed"), limits());
        world.spawn(request);
        assert_eq!(world.seen.gone, Some(End::Invalid(invalid)));
        world.settled();
    }
}

#[test]
fn zero_agent_capacity_refuses_before_process_spawn() {
    let mut bounds = limits();
    bounds.agents = 0;
    let mut world = World::new(9, bounds);
    world.spawn(start());
    assert_eq!(world.seen.gone, Some(End::Busy));
    world.settled();
}

#[test]
fn a_failed_process_spawn_keeps_the_bounded_operator_tail() {
    let mut world = World::new(10, limits());
    world.spawn(start());
    world.event(Input::Process(process::Event::Unspawned {
        owner: world.owner(),
        exit: None,
        detail: (0..100u8).collect::<Vec<u8>>().into_boxed_slice(),
    }));
    assert_eq!(world.seen.gone, Some(End::Unspawned));
    assert_eq!(world.seen.gone_detail.as_deref(), Some((68..100).collect::<Vec<u8>>().as_slice()));
    world.settled();
}

#[test]
fn admission_refusal_and_working_traffic_are_distinct() {
    for refusal in [
        smith_host_domain::Refusal::Busy,
        smith_host_domain::Refusal::Invalid(smith_host_domain::RunInvalid::Endpoint),
        smith_host_domain::Refusal::Invalid(smith_host_domain::RunInvalid::CharterVersion),
    ] {
        let mut world = World::new(11, limits());
        world.spawn(start());
        world.spawned();
        world.sent();
        last(&mut world, RunResult::Refused { refusal: refusal.clone() }, 0, 0);
        assert_eq!(
            world.seen.answer.as_ref().expect("refusal reaches the parent").result,
            RunResult::Refused { refusal }
        );
        world.clean_end();
    }
    for record in [Up::Fact { body: Box::new([]) }, Up::Admitted] {
        let mut world = World::new(12, limits());
        world.live();
        world.up(record);
        if world.seen.fault.is_some() {
            faulted(&mut world, Fault::Rules);
        } else {
            finish(&mut world);
        }
    }
    let mut world = World::new(13, limits());
    world.spawn(start());
    world.spawned();
    world.sent();
    world.up(Up::Fact { body: Box::new([]) });
    faulted(&mut world, Fault::Rules);
}

#[test]
fn a_live_run_calls_tells_waits_and_finishes() {
    let mut world = World::new(14, limits());
    world.live();
    call(&mut world, 20, 1, false, 100);
    world.up(Up::Fact { body: Box::from(&b"opaque fact"[..]) });
    assert_eq!(world.seen.told, 1);
    world.up(Up::Waiting { read: None });
    world.at(40);
    assert_eq!(world.seen.fault, None);
    reply(&mut world, 20, Reply::Host { error: false, body: Box::from(&b"result"[..]) });
    world.sent();
    last(&mut world, RunResult::Accepted { outcome: smith_host_world::declared_value(8) }, 0, 9);
    world.clean_end();
}

#[test]
fn a_run_may_fail_as_it_reports_it() {
    for failure in [
        RunFailure::Model(ModelFault::Provider),
        RunFailure::Budget { exhausted: smith_host_domain::Exhausted::Time, used: None, bound: None },
        RunFailure::Budget { exhausted: smith_host_domain::Exhausted::Turns, used: None, bound: None },
        RunFailure::Budget { exhausted: smith_host_domain::Exhausted::Spend, used: None, bound: None },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Overflow(smith_host_domain::Overflow::Spend),
            used: None,
            bound: None,
        },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Overflow(smith_host_domain::Overflow::Usage),
            used: None,
            bound: None,
        },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Tokens(smith_host_domain::ReceivingLimit::Input),
            used: None,
            bound: None,
        },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Tokens(smith_host_domain::ReceivingLimit::Output),
            used: None,
            bound: None,
        },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Tokens(smith_host_domain::ReceivingLimit::CacheRead),
            used: None,
            bound: None,
        },
        RunFailure::Budget {
            exhausted: smith_host_domain::Exhausted::Tokens(smith_host_domain::ReceivingLimit::CacheWrite),
            used: None,
            bound: None,
        },
        RunFailure::Policy(smith_host_domain::Policy::Unfinished { nudges: 2, rejected: 3 }),
        RunFailure::Stale,
    ] {
        let mut world = World::new(15, limits());
        world.live();
        last(&mut world, RunResult::Failed { failure: failure.clone() }, 0, 10);
        assert_eq!(world.seen.answer.as_ref().expect("last word").result, RunResult::Failed { failure });
        world.clean_end();
    }
}

#[test]
fn busy_overflow_reserves_names_and_pauses_reads_until_send_terminal() {
    let mut bounds = limits();
    bounds.calls = 1;
    let mut world = World::new(16, bounds);
    world.live();
    call(&mut world, 20, 1, false, 100);
    call(&mut world, 21, 2, false, 100);
    call(&mut world, 22, 3, false, 100);
    call(&mut world, 23, 4, false, 100);
    assert!(!world.lower.contains(Lower::Read));
    assert_eq!(world.seen.calls.len(), 1);
    world.sent();
    assert!(world.lower.contains(Lower::Read));
    world.sent();
    world.sent();
    reply(&mut world, 20, Reply::Unavailable);
    world.sent();
    finish(&mut world);
}

#[test]
fn durable_call_names_and_callback_owners_are_independently_fenced() {
    for (callback, name) in [(20, 2), (21, 1), (21, 0)] {
        let mut world = World::new(17, limits());
        world.live();
        call(&mut world, 20, 1, false, 100);
        call(&mut world, callback, name, false, 100);
        assert_eq!(world.seen.fault, Some(Fault::Rules));
        reply(&mut world, 20, Reply::Unavailable);
        world.clean_end();
    }
    let mut world = World::new(18, limits());
    world.live();
    call(&mut world, 20, 1, false, 100);
    reply(&mut world, 20, Reply::Host { error: false, body: Box::from(&b"durable replay"[..]) });
    world.sent();
    call(&mut world, 21, 1, false, 100);
    assert!(world.seen.calls.contains(&Token::new(21)));
    reply(&mut world, 21, Reply::Host { error: false, body: Box::from(&b"durable replay"[..]) });
    world.sent();
    finish(&mut world);
}

#[test]
fn an_overflow_name_is_fenced_until_its_busy_answer_terminal_then_reusable() {
    for settle in [false, true] {
        let mut bounds = limits();
        bounds.calls = 1;
        let mut world = World::new(19, bounds);
        world.live();
        call(&mut world, 20, 1, false, 100);
        call(&mut world, 21, 2, false, 100);
        if settle {
            world.sent();
        }
        call(&mut world, 22, 2, false, 100);
        if settle {
            assert_eq!(world.seen.fault, None);
            world.sent();
        } else {
            assert_eq!(world.seen.fault, Some(Fault::Rules));
        }
        reply(&mut world, 20, Reply::Unavailable);
        if settle {
            world.sent();
            finish(&mut world);
        } else {
            world.clean_end();
        }
    }
}

#[test]
fn payloads_beyond_the_limits_break_the_rules() {
    for record in [
        Up::Fact { body: vec![0; usize::try_from(limits().fact_bytes + 1).expect("fact bound")].into() },
        Up::Turn { turn: smith_host_world::turn(1, smith_host_world::turn_value(limits().turn_bytes + 1)) },
        Up::Call {
            call: Token::new(20),
            name: CallName { activation: 1, completion: 1, position: 1 },
            deadline: Time::ZERO,
            ask: Ask::Deliver { fields: smith_host_world::fields_value(limits().call_bytes + 1) },
        },
        Up::Answer {
            answer: Answer {
                cut_short: Box::default(),
                parked_budget: None,
                read: None,
                turns: 0,
                spent: 0,

                result: RunResult::Accepted { outcome: smith_host_world::declared_value(limits().outcome_bytes + 1) },
            },
        },
    ] {
        let mut world = World::new(20, limits());
        world.live();
        world.up(record);
        faulted(&mut world, Fault::TooLarge);
    }
}

#[test]
fn malformed_hangup_and_unsent_have_lower_terminals() {
    let mut world = World::new(21, limits());
    world.live();
    world.event(Input::Process(process::Event::Malformed { owner: world.owner() }));
    faulted(&mut world, Fault::Rules);
    let mut world = World::new(22, limits());
    world.live();
    world.event(Input::Process(process::Event::Hangup { owner: world.owner() }));
    faulted(&mut world, Fault::Exited);
    let mut world = World::new(23, limits());
    world.live();
    message(&mut world, 30, 1);
    world.event(Input::Process(process::Event::Unsent { owner: world.owner() }));
    assert_eq!(world.seen.fault, None);
    world.clean_end();
    assert_eq!(world.seen.fault, Some(Fault::Exited));
}

#[test]
fn inbound_messages_are_ordered_bounded_and_named_opaquely() {
    let mut world = World::new(24, limits());
    world.live();
    for name in [u64::MAX, 0, 31] {
        message(&mut world, name, 62);
    }
    message(&mut world, 32, 62);
    message(&mut world, 33, 63);
    message(&mut world, 0, 1);
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::Full, MessageRefusal::TooLarge, MessageRefusal::NameInUse]
    );
    for _ in 0..3 {
        world.sent();
    }
    let names: Vec<Token> = world
        .seen
        .down
        .iter()
        .filter_map(|word| match word {
            Down::Message { name, .. } => Some(*name),
            Down::Start { .. }
            | Down::Answer { .. }
            | Down::PartKept { .. }
            | Down::Acknowledge { .. }
            | Down::Renewals { .. }
            | Down::Grant { .. }
            | Down::Cancel
            | Down::Drain { .. } => None,
        })
        .collect();
    assert_eq!(names, [Token::new(u64::MAX), Token::new(0), Token::new(31)]);
    finish(&mut world);
}

#[test]
fn a_message_sends_its_label_and_text_to_the_agent_as_given() {
    let mut world = World::new(242, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.agent(),
        name: Token::new(34),
        label: b"reviewer".as_slice().into(),
        text: b"ready to proceed".as_slice().into(),
    }));
    let Some(Down::Message { finish_requested: false, name, label, text }) = world.seen.down.last() else {
        panic!("the host sends the accepted message");
    };
    assert_eq!(*name, Token::new(34));
    assert_eq!(label.as_ref(), b"reviewer");
    assert_eq!(text.as_ref(), b"ready to proceed");
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.agent(),
        name: Token::new(35),
        label: b"x".as_slice().into(),
        text: vec![b'm'; 64].into_boxed_slice(),
    }));
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::TooLarge],
        "label and text share the message byte cap"
    );
    world.sent();
    finish(&mut world);
}

#[test]
fn sent_message_at_run_end_stays_outside_the_read_fence() {
    let mut world = World::new(59, limits());
    world.live();
    world.up(Up::Waiting { read: None });
    message(&mut world, 77, 4);
    world.sent();
    last(&mut world, RunResult::Parked, 0, 0);
    assert_eq!(world.seen.answer.as_ref().expect("final word").turns, 0);
    assert_eq!(world.seen.fault, None);
    message(&mut world, 78, 4);
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::Ending]
    );
    world.clean_end();
}

#[test]
fn read_watermarks_cover_only_sent_names_and_release_exact_prefix() {
    let mut world = World::new(25, limits());
    world.live();
    message(&mut world, 30, 1);
    message(&mut world, 31, 1);
    message(&mut world, 32, 1);
    world.sent();
    world.sent();
    world.sent();
    turn(&mut world, 1, 2, Some(Token::new(31)), 1);
    message(&mut world, 33, 1);
    message(&mut world, 34, 1);
    message(&mut world, 35, 1);
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::Full]
    );
    world.sent();
    world.sent();
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.sent();
    last(&mut world, RunResult::Parked, 1, 2);
    world.clean_end();
    for fence in [None, Some(Token::new(999)), Some(Token::new(30))] {
        let mut world = World::new(26, limits());
        world.live();
        message(&mut world, 30, 1);
        world.sent();
        world.up(Up::Waiting { read: Some(Token::new(30)) });
        if fence == Some(Token::new(30)) {
            message(&mut world, 30, 1);
            assert_eq!(
                world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
                [MessageRefusal::NameInUse]
            );
            finish(&mut world);
        } else {
            world.up(Up::Waiting { read: fence });
            faulted(&mut world, Fault::Rules);
        }
    }
    let mut world = World::new(27, limits());
    world.spawn(start());
    world.spawned();
    message(&mut world, 30, 1);
    world.up(Up::Admitted);
    world.up(Up::Waiting { read: Some(Token::new(30)) });
    faulted(&mut world, Fault::Rules);
}

#[test]
fn old_acknowledged_name_history_is_a_parent_namespace_promise() {
    let mut world = World::new(28, limits());
    world.live();
    message(&mut world, 30, 1);
    message(&mut world, 31, 1);
    world.sent();
    world.sent();
    world.up(Up::Waiting { read: Some(Token::new(31)) });
    // Bounded host metadata rejects current watermark/outstanding reuse, but
    // deliberately does not claim complete history for older opaque names.
    message(&mut world, 30, 1);
    assert_eq!(world.seen.refused_messages.len(), 0);
    world.sent();
    finish(&mut world);
}

#[test]
fn exact_ack_metadata_preserves_parent_payloads_and_shutdown_rights() {
    let mut world = World::new(29, limits());
    world.live();
    let bytes = usize::try_from(limits().turn_bytes).expect("turn ownership cap");
    turn(&mut world, 1, 1, None, bytes);
    turn(&mut world, 2, 2, None, bytes);
    assert_eq!(world.seen.turns[&1].owned_bytes(), limits().turn_bytes);
    assert_eq!(world.seen.turns[&2].owned_bytes(), limits().turn_bytes);
    assert!(!world.lower.contains(Lower::Read));
    world.at(40);
    assert_eq!(world.seen.fault, None);
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 2 }));
    assert!(world.seen.turns.contains_key(&1));
    assert!(!world.lower.contains(Lower::Read), "ACK metadata still reserved during its Send");
    world.sent();
    assert!(world.lower.contains(Lower::Read));
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 2 }));
    last(&mut world, RunResult::Parked, 2, 2);
    world.cleanup(Some(smith_host_domain::Exit::Code(0)));
    assert_eq!(world.seen.gone, None);
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.settled();
}

#[test]
fn turn_numbers_spend_and_answer_counts_are_fenced() {
    for record in [
        turn_record(1, 11, None, 1),
        turn_record(3, 11, None, 1),
        turn_record(2, 9, None, 1),
        Up::Answer {
            answer: Answer {
                cut_short: Box::default(),
                parked_budget: None,
                read: None,
                turns: 0,
                spent: 10,
                result: RunResult::Parked,
            },
        },
    ] {
        let mut world = World::new(30, limits());
        world.live();
        turn(&mut world, 1, 10, None, 1);
        world.up(record);
        assert_eq!(world.seen.fault, Some(Fault::Rules));
        world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
        world.clean_end();
    }
    let mut world = World::new(31, limits());
    world.live();
    turn(&mut world, 1, 10, None, 1);
    last(&mut world, RunResult::Parked, 1, 9);
    assert_eq!(world.seen.fault, Some(Fault::Rules));
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.clean_end();
}

#[test]
fn a_withdrawn_call_keeps_its_once_only_answer_right() {
    let mut world = World::new(32, limits());
    world.live();
    call(&mut world, 20, 1, false, 100);
    world.up(Up::Withdraw { call: Token::new(20) });
    assert!(world.seen.calls.contains(&Token::new(20)));
    reply(&mut world, 20, Reply::Withdrawn);
    world.up(Up::Withdraw { call: Token::new(20) });
    world.sent();
    assert_eq!(count_answers(&world, Token::new(20)), 1);
    finish(&mut world);
    let mut world = World::new(33, limits());
    world.live();
    call(&mut world, 20, 1, false, 100);
    world.up(Up::Withdraw { call: Token::new(20) });
    world.up(Up::Withdraw { call: Token::new(20) });
    assert_eq!(world.seen.fault, Some(Fault::Rules));
    reply(&mut world, 20, Reply::Unavailable);
    world.clean_end();
}

#[test]
fn an_oversized_generic_answer_is_too_large_but_delivery_always_fits() {
    let mut world = World::new(34, limits());
    world.live();
    call(&mut world, 20, 1, false, 100);
    reply(
        &mut world,
        20,
        Reply::Host {
            error: false,
            body: vec![0; usize::try_from(limits().answer_bytes + 1).expect("small")].into_boxed_slice(),
        },
    );
    match world.seen.down.last().expect("send") {
        Down::Answer { reply: Reply::TooLarge, .. } => {}
        Down::Answer { .. }
        | Down::Start { .. }
        | Down::Message { .. }
        | Down::PartKept { .. }
        | Down::Acknowledge { .. }
        | Down::Renewals { .. }
        | Down::Grant { .. }
        | Down::Cancel
        | Down::Drain { .. } => panic!("too large reply"),
    }
    world.sent();
    finish(&mut world);
}

#[test]
fn an_owed_call_pauses_the_watchdog_until_its_deadline() {
    let mut world = World::new(35, limits());
    world.live();
    call(&mut world, 20, 1, false, 20);
    world.at(20);
    assert_eq!(world.seen.fault, None);
    world.at(29);
    assert_eq!(world.seen.fault, None);
    world.at(30);
    assert_eq!(world.seen.fault, Some(Fault::NoProgress));
    reply(&mut world, 20, Reply::Unavailable);
    world.clean_end();
}

#[test]
fn waiting_pauses_the_watchdog_until_a_message_arrives() {
    let mut world = World::new(36, limits());
    world.live();
    world.up(Up::Waiting { read: None });
    world.at(50);
    assert_eq!(world.seen.fault, None);
    message(&mut world, 30, 1);
    world.sent();
    world.at(59);
    assert_eq!(world.seen.fault, None);
    world.at(60);
    faulted(&mut world, Fault::NoProgress);
}

#[test]
fn a_long_span_stretches_the_watchdog() {
    let mut world = World::new(37, limits());
    world.live();
    world.up(Up::Long { operation: smith_host_domain::Operation::Checks, span: Duration::from_secs(30) });
    world.at(39);
    assert_eq!(world.seen.fault, None);
    world.at(40);
    faulted(&mut world, Fault::NoProgress);
}

fn derived_host_limits() -> (smith_host_domain::Limits, smith_agent_profile::Limits) {
    let agent = smith_agent_process_world::configuration();
    let host =
        smith_agent_profile::host_limits(&smith_agent_process_world::profile(), &agent.limits, &agent.domain.limits)
            .expect("world profile derives its watchdog");
    (host, agent.limits)
}

#[test]
fn an_unannounced_tool_call_outlasts_the_old_bound_under_derived_limits() {
    use smith_domain::session::{llm, record};
    let (bounds, agent) = derived_host_limits();
    let mut world = World::new(370, bounds);
    world.live();
    let tool_turn = smith_domain_session_fixtures::turn(
        b"scripted".as_slice().into(),
        record::Kind::Ordinary,
        Box::new([llm::Message {
            role: llm::Role::Assistant,
            content: Box::new([llm::Block::ToolCall(llm::ToolCall {
                id: b"command".as_slice().into(),
                name: b"shell".as_slice().into(),
                input: br#"{"command":"silent work"}"#.as_slice().into(),
                call: llm::Decoded::Builtin { effect: smith_domain::tools::Effect::Write },
                replay: None,
            })]),
        }]),
    );
    world.up(Up::Turn {
        turn: smith_host_world::turn(
            1,
            smith_host_domain::TurnValue::new(tool_turn, bounds.turn_bytes).expect("tool turn"),
        ),
    });
    // This is the scripted agent's own tool, not an owed host Call or a Long.
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.sent();
    let old_bound = bounds.silence.checked_add(agent.io.close_timeout).expect("old watchdog");
    world.at_time(Time::ZERO.saturating_add(old_bound).saturating_add(Duration::from_secs(1)));
    assert_eq!(world.seen.fault, None, "silent tool outlasts silence plus close");
    world.at_time(Time::ZERO.saturating_add(Duration::from_nanos(
        agent.domain.session.tools.tool_deadline.as_nanos() - Duration::from_secs(1).as_nanos(),
    )));
    assert_eq!(world.seen.fault, None, "tool remains within its own deadline");
    let result_turn = smith_domain_session_fixtures::turn(
        b"scripted".as_slice().into(),
        record::Kind::Ordinary,
        Box::new([llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::ToolResult {
                id: b"command".as_slice().into(),
                result: llm::Returned::Text { error: false, text: b"done".as_slice().into(), replay: None },
            }]),
        }]),
    );
    world.up(Up::Turn {
        turn: smith_host_world::turn(
            2,
            smith_host_domain::TurnValue::new(result_turn, bounds.turn_bytes).expect("result turn"),
        ),
    });
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 2 }));
    world.sent();
    last(&mut world, RunResult::Accepted { outcome: smith_host_world::declared_value(0) }, 2, 0);
    assert_eq!(
        world.seen.answer.as_ref().expect("answer reaches parent").result,
        RunResult::Accepted { outcome: smith_host_world::declared_value(0) }
    );
    assert_eq!(world.seen.fault, None);
    world.clean_end();
}

#[test]
fn an_agent_silent_after_admission_faults_at_the_exact_derived_deadline() {
    let (bounds, _) = derived_host_limits();
    let mut world = World::new(371, bounds);
    world.at(7);
    world.live();
    let deadline = world.stage.env.now.saturating_add(bounds.no_progress);
    world.at_time(Time::ZERO.saturating_add(Duration::from_nanos(
        deadline.saturating_since(Time::ZERO).as_nanos() - Duration::from_millis(1).as_nanos(),
    )));
    assert_eq!(world.seen.fault, None, "one millisecond of the derived allowance remains");
    world.at_time(deadline);
    faulted(&mut world, Fault::NoProgress);
}

#[test]
fn the_last_long_done_ends_the_extension() {
    let mut world = World::new(38, limits());
    world.live();
    world.up(Up::Long { operation: smith_host_domain::Operation::Checks, span: Duration::from_secs(30) });
    world.at(2);
    world.up(Up::LongDone);
    world.at(12);
    faulted(&mut world, Fault::NoProgress);
}

#[test]
fn a_long_past_the_allowed_span_is_a_rule_fault() {
    let mut world = World::new(39, limits());
    world.live();
    world.up(Up::Long {
        operation: smith_host_domain::Operation::Checks,
        span: limits().long_span.saturating_add(Duration::from_secs(1)),
    });
    faulted(&mut world, Fault::Rules);
}

#[test]
fn a_wait_crossing_an_unread_or_queued_message_does_not_pause() {
    let mut world = World::new(40, limits());
    world.live();
    message(&mut world, 30, 1);
    world.up(Up::Waiting { read: None });
    world.sent();
    world.at(10);
    faulted(&mut world, Fault::NoProgress);
}

fn wall_cancelled(seed: u64) -> World {
    let mut world = World::new(seed, smith_host_domain::Limits { wall_time: Duration::from_secs(20), ..limits() });
    world.live();
    world.up(Up::Waiting { read: None });
    world.at(20);
    assert_eq!(world.seen.fault, None);
    world.sent();
    world
}

#[test]
fn a_completed_outcome_at_wall_cancellation_keeps_its_spend() {
    let mut world = wall_cancelled(41);
    last(&mut world, RunResult::Accepted { outcome: smith_host_world::declared_value(0) }, 0, 12);
    world.clean_end();
    assert_eq!(world.seen.answer.as_ref().expect("answer").spent, 12);
}

#[test]
fn a_cancelled_answer_at_the_wall_reports_wall_time() {
    let mut world = wall_cancelled(41);
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 12);
    faulted(&mut world, Fault::WallTime);
}

#[test]
fn the_wall_cancel_grace_reports_wall_time() {
    let mut world = wall_cancelled(41);
    world.at(25);
    faulted(&mut world, Fault::WallTime);
}

#[test]
fn explicit_stop_cancels_once_and_does_not_restart_grace() {
    let mut world = World::new(42, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.sent();
    world.at(4);
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.at(5);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.at(7);
    assert_eq!(world.seen.signals, [Signal::Terminate, Signal::Kill]);
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 15);
    assert_eq!(world.seen.answer.as_ref().expect("late honest answer").spent, 15);
    world.clean_end();
}

#[test]
fn an_agent_that_ignores_terminate_is_gone_killed_with_its_signal() {
    let mut world = World::new(60, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.sent();
    world.at(5);
    world.at(7);
    assert_eq!(world.seen.signals, [Signal::Terminate, Signal::Kill]);
    world.cleanup(Some(smith_host_domain::Exit::Signal(9)));
    world.settled();
    assert_eq!(
        world.seen.gone,
        Some(End::Exited { exit: Some(smith_host_domain::Exit::Signal(9)), forced: smith_host_domain::Forced::Killed })
    );
}

#[test]
fn an_agent_that_exits_0_is_gone_not_forced() {
    let mut world = World::new(61, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.clean_end();
    assert_eq!(
        world.seen.gone,
        Some(End::Exited { exit: Some(smith_host_domain::Exit::Code(0)), forced: smith_host_domain::Forced::No })
    );
}

#[test]
fn an_agent_that_exits_1_is_gone_with_its_code() {
    let mut world = World::new(62, limits());
    world.live();
    world.cleanup(Some(smith_host_domain::Exit::Code(1)));
    world.settled();
    assert_eq!(
        world.seen.gone,
        Some(End::Exited { exit: Some(smith_host_domain::Exit::Code(1)), forced: smith_host_domain::Forced::No })
    );
}

#[test]
fn an_agent_that_exits_on_terminate_after_its_answer_is_gone_terminated() {
    let mut world = World::new(63, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.at(5);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.cleanup(Some(smith_host_domain::Exit::Signal(15)));
    world.settled();
    assert_eq!(
        world.seen.gone,
        Some(End::Exited {
            exit: Some(smith_host_domain::Exit::Signal(15)),
            forced: smith_host_domain::Forced::Terminated,
        })
    );
}

#[test]
fn an_answered_agent_is_signalled_only_past_its_exit_grace() {
    let mut bounds = limits();
    bounds.exit_grace = Duration::from_secs(45);
    bounds.teardown = Duration::from_secs(40);
    let mut world = World::new(66, bounds);
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.at(5);
    assert_eq!(world.seen.signals.len(), 0);
    world.at(44);
    assert_eq!(world.seen.signals.len(), 0);
    world.at(45);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.cleanup(Some(smith_host_domain::Exit::Signal(15)));
    world.settled();
    assert_eq!(
        world.seen.gone,
        Some(End::Exited {
            exit: Some(smith_host_domain::Exit::Signal(15)),
            forced: smith_host_domain::Forced::Terminated,
        }),
    );
}

#[test]
fn an_unobserved_exit_preserves_unknown_status() {
    let mut world = World::new(64, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.cleanup(None);
    world.settled();
    assert_eq!(world.seen.gone, Some(End::Exited { exit: None, forced: smith_host_domain::Forced::No }));
}

#[test]
fn stop_and_answer_during_wall_or_draining_preserve_original_shutdown_deadline() {
    let mut bounds = limits();
    bounds.wall_time = Duration::from_secs(20);
    let mut world = World::new(43, bounds);
    world.live();
    world.up(Up::Waiting { read: None });
    world.at(20);
    world.sent();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.at(24);
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 0);
    world.at(25);
    assert_eq!(world.seen.signals.len(), 0);
    world.clean_end();
    let mut world = World::new(44, limits());
    world.live();
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.clean_end();
    assert_eq!(world.seen.fault, None);
}

#[test]
fn buffered_answer_after_exit_is_heard_before_tree_empty_and_gone() {
    let mut world = World::new(45, limits());
    world.live();
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    turn(&mut world, 1, 5, None, 1);
    last(&mut world, RunResult::Parked, 1, 5);
    world.event(Input::Process(process::Event::Reaped { owner: world.owner(), detail: Box::new([]) }));
    world.event(Input::Process(process::Event::Hangup { owner: world.owner() }));
    assert_eq!(world.seen.gone, None);
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.settled();
}

#[test]
fn delivery_right_outlives_process_tree_and_eof_without_abandonment() {
    for delivered in [false, true] {
        let mut world = World::new(46, limits());
        world.live();
        call(&mut world, 20, 1, true, 100);
        world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
        world.sent();
        world.cleanup(Some(smith_host_domain::Exit::Code(0)));
        assert_eq!(world.seen.gone, None);
        assert!(world.seen.withdrawals.contains(&Token::new(20)));
        reply(
            &mut world,
            20,
            Reply::Delivery(if delivered {
                Delivery::Delivered(receipts(b"durable effect"))
            } else {
                Delivery::Nothing(None)
            }),
        );
        world.settled();
        assert_eq!(count_answers(&world, Token::new(20)), 0, "lost channel gets no fabricated response");
    }
}

#[test]
fn ordinary_earlier_landing_then_later_stop_remains_an_ordinary_answer() {
    let mut world = World::new(49, limits());
    world.live();
    call(&mut world, 20, 1, true, 100);
    reply(&mut world, 20, Reply::Delivery(Delivery::Delivered(receipts(b"ordinary"))));
    world.sent();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.sent();
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 9);
    world.clean_end();
}

#[test]
fn every_delivery_terminal_survives_withdrawal_and_expired_deadline() {
    let terminals = [
        Delivery::Nothing(None),
        Delivery::Nothing(Some(smith_host_domain::NothingWhy::new(Box::from(&b"nothing new"[..])).expect("words"))),
        Delivery::Stale,
        Delivery::Delivered(receipts(b"landed")),
        Delivery::Refused(smith_host_domain::DeliveryRefusal::new(None, Box::from(&b"reason"[..])).expect("refusal")),
        Delivery::Refused(
            smith_host_domain::DeliveryRefusal::new(
                Some(smith_host_domain::Marker::new(0, Box::from(&b"relative/file"[..])).expect("marker")),
                Box::from(&b"resolve"[..]),
            )
            .expect("refusal"),
        ),
        Delivery::Failed(smith_host_domain::DeliveryFailure {
            directory: 0,
            reason: smith_host_domain::DeliveryReason::Broken,
            diagnostic: smith_host_domain::Diagnostic::new(b"tail", 0),
        }),
    ];
    for terminal in terminals {
        let mut world = World::new(50, limits());
        world.live();
        call(&mut world, 20, 1, true, 5);
        world.up(Up::Withdraw { call: Token::new(20) });
        world.at(5);
        world.at(6);
        reply(&mut world, 20, Reply::Delivery(terminal.clone()));
        match world.seen.down.last().expect("delivery response") {
            Down::Answer { reply: Reply::Delivery(received), .. } => {
                assert_eq!(*received, terminal);
                match received {
                    Delivery::Delivered(landed) => {
                        let receipt = landed.receipts().first().expect("one changed mount");
                        assert_eq!(receipt.directory(), 0);
                        assert_eq!(receipt.text(), b"landed");
                    }
                    Delivery::Refused(refusal) => {
                        assert!(refusal.explanation() == b"reason" || refusal.explanation() == b"resolve");
                        if let Some(marker) = refusal.marker() {
                            assert_eq!(marker.directory(), 0);
                            assert_eq!(marker.path(), b"relative/file");
                        }
                    }
                    Delivery::Nothing(_) | Delivery::Failed(_) | Delivery::Stale => {}
                }
            }
            Down::Answer { .. }
            | Down::Start { .. }
            | Down::Message { .. }
            | Down::PartKept { .. }
            | Down::Acknowledge { .. }
            | Down::Renewals { .. }
            | Down::Grant { .. }
            | Down::Cancel
            | Down::Drain { .. } => panic!("full terminal required"),
        }
        world.sent();
        finish(&mut world);
    }
}

#[test]
fn grant_generation_races_are_fenced_by_emission_not_queued_refresh() {
    let mut world = World::new(51, limits());
    world.spawn(start());
    world.spawned();
    world.up(Up::Admitted);
    grant(&mut world, 2);
    grant(&mut world, 3);
    world.up(Up::Unauthorized { account: 1, generation: 1 });
    assert_eq!(world.seen.account_notices, [Up::Unauthorized { account: 1, generation: 1 }]);
    world.sent();
    match world.seen.down.last().expect("coalesced refresh") {
        Down::Grant { grant } => assert_eq!(grant.generation, 3),
        Down::Start { .. }
        | Down::Message { .. }
        | Down::Answer { .. }
        | Down::PartKept { .. }
        | Down::Acknowledge { .. }
        | Down::Renewals { .. }
        | Down::Cancel
        | Down::Drain { .. } => {
            panic!("latest refresh")
        }
    }
    world.up(Up::Unauthorized { account: 1, generation: 1 });
    world.up(Up::Unauthorized { account: 1, generation: 3 });
    world.sent();
    finish(&mut world);
    for (account, generation) in [(1, 2), (1, 3), (2, 1), (1, 0)] {
        let mut world = World::new(52, limits());
        world.spawn(start());
        world.spawned();
        world.up(Up::Admitted);
        grant(&mut world, 2);
        world.up(Up::Unauthorized { account, generation });
        faulted(&mut world, Fault::Rules);
    }
}

#[test]
fn credential_refresh_coalescing_preserves_other_traffic_and_answer_order() {
    let mut world = World::new(53, limits());
    world.live();
    message(&mut world, 30, 1);
    grant(&mut world, 2);
    call(&mut world, 20, 1, false, 100);
    reply(&mut world, 20, Reply::Unavailable);
    grant(&mut world, 3);
    world.sent();
    world.sent();
    world.sent();
    assert_eq!(count_answers(&world, Token::new(20)), 1);
    finish(&mut world);
}

#[test]
fn an_agent_has_gone_only_after_every_io_right_even_after_answer() {
    let mut world = World::new(54, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    world.event(Input::Process(process::Event::Reaped { owner: world.owner(), detail: Box::new([]) }));
    assert_eq!(world.seen.gone, None);
    world.at(5);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.event(Input::Process(process::Event::Hangup { owner: world.owner() }));
    assert_eq!(world.seen.gone, None);
    world.event(Input::Process(process::Event::Signalled { owner: world.owner() }));
    world.settled();
}

#[test]
fn trailing_records_terminate_without_fabricating_a_second_run_answer() {
    let mut world = World::new(55, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 0);
    world.up(Up::Fact { body: Box::new([]) });
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    assert_eq!(world.seen.fault, None);
    world.clean_end();
}

#[test]
fn facts_are_kept_whatever_the_estimate() {
    // Started, Admitted, Answered and Gone are this lifecycle's four observations.
    const LIFECYCLE_FACTS: u32 = 4;
    let mut none = limits();
    none.facts = 0;
    let mut terminals = None;
    for estimate in [none, limits()] {
        let mut world = World::new(56, estimate);
        world.live();
        finish(&mut world);
        assert_eq!(world.domain.backlog(), LIFECYCLE_FACTS);
        assert!(matches!(world.domain.pop_fact(), Some(smith_host_domain::Fact::Started { .. })));
        assert!(matches!(world.domain.pop_fact(), Some(smith_host_domain::Fact::Admitted { .. })));
        assert!(matches!(world.domain.pop_fact(), Some(smith_host_domain::Fact::Answered { .. })));
        assert!(matches!(world.domain.pop_fact(), Some(smith_host_domain::Fact::Gone { .. })));
        assert_eq!(world.domain.pop_fact(), None);
        assert_eq!(world.domain.backlog(), 0);
        let seen = (world.seen.answer, world.seen.fault, world.seen.gone, world.seen.gone_detail, world.seen.unread);
        match &terminals {
            Some(previous) => assert_eq!(&seen, previous),
            None => terminals = Some(seen),
        }
    }
}

#[test]
fn a_seed_replays_the_same_v2_boundary_history() {
    skein_world::domain::assert_replays(57, 58, |seed| {
        let mut world = World::new(seed, limits());
        world.live();
        world.at(seed % 3);
        world.up(Up::Fact { body: Box::from(&b"progress"[..]) });
        finish(&mut world);
        (world.trace.lines().to_vec(), world.seen.gone)
    });
}

#[test]
fn final_answers_cannot_abandon_parent_or_queued_delivery_terminals() {
    for queued in [false, true] {
        for result in [
            RunResult::Accepted { outcome: smith_host_world::declared_value(0) },
            RunResult::Failed { failure: RunFailure::Cancelled },
        ] {
            let mut world = World::new(61, limits());
            world.live();
            if queued {
                message(&mut world, 30, 1);
            }
            call(&mut world, 20, 1, true, 100);
            if queued {
                reply(&mut world, 20, Reply::Delivery(Delivery::Delivered(receipts(b"landed"))));
            }
            last(&mut world, result, 0, 1);
            assert_eq!(world.seen.fault, Some(Fault::Rules));
            world.cleanup(Some(smith_host_domain::Exit::Code(0)));
            if !queued {
                assert_eq!(world.seen.gone, None);
                reply(&mut world, 20, Reply::Delivery(Delivery::Nothing(None)));
            }
            world.settled();
        }
    }
    // The response can reach the agent before its Send terminal returns.
    let mut world = World::new(62, limits());
    world.live();
    call(&mut world, 20, 1, true, 100);
    reply(&mut world, 20, Reply::Delivery(Delivery::Delivered(receipts(b"landed"))));
    last(
        &mut world,
        RunResult::Failed {
            failure: RunFailure::Budget { exhausted: smith_host_domain::Exhausted::Time, used: None, bound: None },
        },
        0,
        1,
    );
    assert!(world.seen.answer.is_some());
    world.clean_end();
}

#[test]
fn cancelled_and_draining_paths_keep_work_and_drop_answers_only_after_a_reported_fault() {
    let mut world = World::new(63, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.sent();
    call(&mut world, 20, 1, false, 100);
    world.up(Up::Fact { body: Box::new([]) });
    reply(&mut world, 20, Reply::Unavailable);
    world.sent();
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 7);
    world.clean_end();
    for malformed in [false, true] {
        let mut world = World::new(64, limits());
        world.live();
        world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
        world.sent();
        if malformed {
            world.event(Input::Process(process::Event::Malformed { owner: world.owner() }));
        } else {
            world.up(Up::Long {
                operation: smith_host_domain::Operation::Checks,
                span: limits().long_span.saturating_add(Duration::from_secs(1)),
            });
        }
        assert_eq!(world.seen.fault, None, "explicit parent stop owns shutdown");
        assert_eq!(world.seen.signals, [Signal::Terminate]);
        let mut saw_diagnostic = false;
        while let Some(fact) = world.domain.pop_fact() {
            match fact {
                smith_host_domain::Fact::Faulted { fault, .. } => {
                    assert_eq!(fault, Fault::Rules);
                    saw_diagnostic = true;
                }
                smith_host_domain::Fact::Started { .. }
                | smith_host_domain::Fact::Admitted { .. }
                | smith_host_domain::Fact::Answered { .. }
                | smith_host_domain::Fact::Gone { .. } => {}
            }
        }
        assert!(saw_diagnostic);
        if !malformed {
            world.up(Up::Fact { body: Box::new([]) });
            assert_eq!(world.seen.told, 0);
            last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 8);
            assert!(world.seen.answer.is_some(), "first last word still heard after untold diagnostic");
        }
        world.clean_end();
    }
    let mut world = World::new(65, limits());
    world.live();
    world.at(10);
    assert_eq!(world.seen.fault, Some(Fault::NoProgress));
    world.up(Up::Answer {
        answer: Answer {
            cut_short: Box::default(),
            parked_budget: None,
            read: None,
            turns: 0,
            spent: 10,
            result: RunResult::Parked,
        },
    });
    assert!(world.seen.answer.is_none());
    world.at(12);
    world.up(Up::Fact { body: Box::new([]) });
    assert_eq!(world.seen.told, 0);
    world.clean_end();
    let mut world = World::new(66, limits());
    world.live();
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    world.event(Input::Process(process::Event::Malformed { owner: world.owner() }));
    faulted(&mut world, Fault::Rules);
    let mut world = World::new(67, limits());
    world.live();
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    world.at(5);
    assert_eq!(world.seen.fault, Some(Fault::Exited));
    world.clean_end();
}

#[test]
fn a_wall_cancelled_run_reports_wall_time_on_hangup() {
    let mut world = wall_cancelled(68);
    world.event(Input::Process(process::Event::Hangup { owner: world.owner() }));
    assert_eq!(world.seen.fault, Some(Fault::WallTime));
    world.clean_end();
}

#[test]
fn a_cancelled_answer_after_process_exit_reports_the_wall_cause() {
    let mut world = wall_cancelled(68);
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 3);
    assert_eq!(world.seen.fault, Some(Fault::WallTime));
    world.clean_end();
}

#[test]
fn a_long_past_its_bound_during_wall_cancellation_is_a_rule_fault() {
    let mut world = wall_cancelled(68);
    world.up(Up::Long {
        operation: smith_host_domain::Operation::Checks,
        span: limits().long_span.saturating_add(Duration::from_secs(1)),
    });
    assert_eq!(world.seen.fault, Some(Fault::Rules));
    world.clean_end();
}

#[test]
fn a_malformed_record_during_wall_cancellation_is_a_rule_fault() {
    let mut world = wall_cancelled(68);
    world.event(Input::Process(process::Event::Malformed { owner: world.owner() }));
    assert_eq!(world.seen.fault, Some(Fault::Rules));
    world.clean_end();
}

#[test]
fn continual_progress_reaches_only_the_independent_wall_deadline() {
    let mut bounds = limits();
    bounds.wall_time = Duration::from_secs(20);
    let mut world = World::new(69, bounds);
    world.live();
    for second in [6, 12, 18] {
        world.schedule.send(
            Time::ZERO.saturating_add(Duration::from_secs(second)),
            Input::Process(process::Event::Received {
                owner: world.owner(),
                message: Up::Fact { body: Box::from(&b"progress"[..]) },
            }),
        );
        world.at(second);
        assert_eq!(world.seen.fault, None);
        assert_eq!(world.seen.signals.len(), 0);
    }
    assert_eq!(world.seen.told, 3);
    world.at(20);
    assert_eq!(world.seen.fault, None);
    assert_eq!(world.seen.signals.len(), 0);
    match world.seen.down.last().expect("wall Cancel") {
        Down::Cancel => {}
        Down::Start { .. }
        | Down::Message { .. }
        | Down::Answer { .. }
        | Down::PartKept { .. }
        | Down::Acknowledge { .. }
        | Down::Renewals { .. }
        | Down::Grant { .. }
        | Down::Drain { .. } => panic!("wall must politely cancel first"),
    }
    world.sent();
    world.at(25);
    assert_eq!(world.seen.fault, Some(Fault::WallTime));
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.clean_end();
}

#[test]
fn surviving_descendants_keep_reap_right_through_terminate_and_kill() {
    let mut world = World::new(70, limits());
    world.live();
    last(&mut world, RunResult::Parked, 0, 4);
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    assert!(world.lower.contains(Lower::Reap));
    assert_eq!(world.seen.gone, None);
    world.at(5);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    assert_eq!(world.seen.gone, None);
    world.at(7);
    assert_eq!(world.seen.signals, [Signal::Terminate, Signal::Kill]);
    assert_eq!(world.seen.gone, None);
    assert!(world.lower.contains(Lower::Reap), "descendant containment is still outstanding");
    world.event(Input::Process(process::Event::Hangup { owner: world.owner() }));
    world.event(Input::Process(process::Event::Reaped {
        owner: world.owner(),
        detail: Box::from(&b"descendants gone"[..]),
    }));
    assert_eq!(world.seen.gone, None, "both signal rights also remain");
    world.event(Input::Process(process::Event::Signalled { owner: world.owner() }));
    assert_eq!(world.seen.gone, None);
    world.event(Input::Process(process::Event::Signalled { owner: world.owner() }));
    world.settled();
    assert_eq!(world.seen.fault, None);
    assert_eq!(world.seen.gone_detail.as_deref(), Some(b"descendants gone".as_slice()));
}

#[test]
fn the_kit_counts_the_label_separator_at_the_exact_message_bound_and_one_byte_over() {
    let mut world = World::new(1051, smith_host_domain::Limits { message_bytes: 12, messages: 2, ..limits() });
    world.live();
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.agent(),
        name: Token::new(1),
        label: Box::from(*b"peer"),
        text: Box::from(*b"123456"),
    }));
    assert!(world.seen.refused_messages.is_empty(), "twelve rendered bytes fit");
    world.sent();
    world.event(Input::Parent(parent::Event::Message {
        finish_requested: false,
        agent: world.agent(),
        name: Token::new(2),
        label: Box::from(*b"peer"),
        text: Box::from(*b"1234567"),
    }));
    assert_eq!(
        world.seen.refused_messages.iter().map(|(_, reason)| *reason).collect::<Vec<_>>(),
        [MessageRefusal::TooLarge]
    );
    finish(&mut world);
}

mod inline;

#[test]
fn overlapping_completion_and_command_spans_keep_the_later_deadline_until_the_last_end() {
    for order in [[30, 60], [60, 30]] {
        let mut bounds = limits();
        bounds.long_open = 2;
        let mut world = World::new(91, bounds);
        world.live();
        world.up(Up::Long { operation: smith_host_domain::Operation::Completion, span: Duration::from_secs(order[0]) });
        world.up(Up::Long { operation: smith_host_domain::Operation::Command, span: Duration::from_secs(order[1]) });
        world.at(11);
        assert_eq!(world.seen.fault, None);
        world.up(Up::LongDone);
        world.at(40);
        assert_eq!(world.seen.fault, None, "either first terminal leaves the latest extension in force");
        world.up(Up::LongDone);
        world.at(49);
        assert_eq!(world.seen.fault, None);
        world.at(50);
        faulted(&mut world, Fault::NoProgress);
    }
}

#[test]
fn long_capacity_and_unowned_endings_are_channel_rule_faults() {
    let mut world = World::new(92, limits());
    world.live();
    world.up(Up::LongDone);
    faulted(&mut world, Fault::Rules);
    let mut bounds = limits();
    bounds.long_open = 1;
    let mut world = World::new(93, bounds);
    world.live();
    world.up(Up::Long { operation: smith_host_domain::Operation::Completion, span: Duration::from_secs(30) });
    world.up(Up::Long { operation: smith_host_domain::Operation::Command, span: Duration::from_secs(30) });
    faulted(&mut world, Fault::Rules);
}

#[test]
fn a_process_exit_preserves_the_read_fence_of_its_buffered_answer() {
    let mut world = World::new(65, limits());
    world.live();
    message(&mut world, 1, 1);
    world.sent();
    world.event(Input::Process(process::Event::Exited {
        owner: world.owner(),
        exit: Some(smith_host_domain::Exit::Code(0)),
    }));
    world.up(Up::Waiting { read: Some(Token::new(1)) });
    last(&mut world, RunResult::Parked, 0, 0);
    assert_eq!(world.seen.fault, None);
    assert_eq!(world.seen.answer.as_ref().expect("buffered answer").read, Some(Token::new(1)));
    world.clean_end();
}

#[test]
fn drain_is_once_without_grace_and_stop_starts_its_own_grace() {
    let mut world = World::new(1770, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace: None }));
    assert_eq!(world.seen.down.last(), Some(&Down::Drain { grace: None }));
    world.sent();
    world.at(4);
    world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace: None }));
    assert_eq!(world.seen.down.len(), 2, "start, then one drain");
    world.at(6);
    assert!(world.seen.signals.is_empty(), "no cancel grace for a drain");
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    assert_eq!(world.seen.down.last(), Some(&Down::Cancel));
    world.sent();
    world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace: None }));
    assert_eq!(world.seen.down.len(), 3, "no drain after stop");
    world.at(10);
    assert_eq!(world.seen.signals, Vec::<Signal>::new());
    world.at(11);
    assert_eq!(world.seen.signals, [Signal::Terminate]);
    world.at(13);
    assert_eq!(world.seen.signals, [Signal::Terminate, Signal::Kill]);
    world.clean_end();
}

#[test]
fn drain_before_start_follows_the_start_send() {
    for spawning in [false, true] {
        let mut world = World::new(1771, limits());
        world.spawn(start());
        if spawning {
            world.event(Input::Parent(parent::Event::Drain { agent: world.owner(), grace: None }));
            assert_eq!(world.seen.down, Vec::<Down>::new());
        }
        world.spawned();
        world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace: None }));
        assert_eq!(world.seen.down.len(), 1, "start's send is still owed");
        world.sent();
        assert_eq!(world.seen.down.last(), Some(&Down::Drain { grace: None }));
        world.sent();
        world.up(Up::Admitted);
        last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 0);
        world.clean_end();
    }
    let mut world = World::new(1773, limits());
    world.spawn(start());
    world.event(Input::Parent(parent::Event::Stop { agent: world.owner() }));
    world.event(Input::Parent(parent::Event::Drain { agent: world.owner(), grace: None }));
    world.spawned();
    world.sent();
    assert_eq!(world.seen.down.len(), 1, "a stop supersedes a drain even before spawning ends");
    world.up(Up::Admitted);
    last(&mut world, RunResult::Failed { failure: RunFailure::Cancelled }, 0, 0);
    world.clean_end();
}

#[test]
fn drain_keeps_watchdog_and_wall_supervision() {
    for wall in [false, true] {
        let mut bounds = limits();
        if wall {
            bounds.wall_time = Duration::from_secs(20);
        }
        let mut world = World::new(1772, bounds);
        world.live();
        world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace: None }));
        world.sent();
        if wall {
            for second in [6, 12, 18] {
                world.at(second);
                world.up(Up::Fact { body: Box::default() });
            }
            world.at(20);
            assert_eq!(world.seen.down.last(), Some(&Down::Cancel));
            world.sent();
            world.at(25);
            assert_eq!(world.seen.fault, Some(Fault::WallTime));
        } else {
            world.at(10);
            assert_eq!(world.seen.fault, Some(Fault::NoProgress));
        }
        assert_eq!(world.seen.signals, [Signal::Terminate]);
        world.clean_end();
    }
}

#[test]
fn renewals_reach_the_channel_and_grant_waits_keep_the_watchdog_bounded() {
    let mut world = World::new(73, limits());
    world.live();
    for held in [true, false] {
        world.event(Input::Parent(parent::Event::Renewals { held }));
        assert_eq!(world.seen.down.last(), Some(&Down::Renewals { held }));
        world.sent();
    }
    world.up(Up::Long { operation: smith_host_domain::Operation::Grant, span: Duration::from_secs(30) });
    world.at(39);
    assert_eq!(world.seen.fault, None);
    world.at(40);
    faulted(&mut world, Fault::NoProgress);
}

#[test]
fn a_coalesced_grant_never_passes_its_renewals_notice() {
    let mut world = World::new(74, limits());
    world.live();
    grant(&mut world, 2);
    grant(&mut world, 3);
    world.event(Input::Parent(parent::Event::Renewals { held: false }));
    grant(&mut world, 4);
    world.sent();
    assert!(matches!(world.seen.down.last(), Some(Down::Grant { grant }) if grant.generation == 3));
    world.sent();
    assert_eq!(world.seen.down.last(), Some(&Down::Renewals { held: false }));
    world.sent();
    assert!(matches!(world.seen.down.last(), Some(Down::Grant { grant }) if grant.generation == 4));
    world.sent();
    finish(&mut world);
}

#[test]
fn a_stopped_run_needs_no_renewals_record_to_end() {
    let mut world = World::new(75, limits());
    world.live();
    world.event(Input::Parent(parent::Event::Stop { agent: world.agent() }));
    world.event(Input::Parent(parent::Event::Renewals { held: true }));
    world.sent();
    assert_eq!(world.seen.down.last(), Some(&Down::Cancel));
    finish(&mut world);
}

#[test]
fn an_agents_signal_reaches_its_parent_once_without_stopping_it() {
    let mut world = World::new(8, limits());
    world.live();
    world.up(Up::Signalled { signal: parent::Signal::Terminate, from: Some(42) });
    assert_eq!(world.seen.signalled, [(Token::new(1), parent::Signal::Terminate, Some(42))]);
    assert_eq!(world.seen.signals, []);
    assert!(!world.seen.down.iter().any(|message| matches!(message, Down::Cancel)));
    world.up(Up::Signalled { signal: parent::Signal::Interrupt, from: None });
    assert_eq!(world.seen.signalled.len(), 1, "a duplicate is a rule fault, not a second parent notice");
    world.clean_end();
}

#[test]
fn every_live_terminate_sends_cancel_or_closes_the_channel_first() {
    for busy in [false, true] {
        for reason in ["rules", "no progress", "drop"] {
            let mut world = World::new(8, limits());
            world.live();
            if busy {
                message(&mut world, 30, 1);
            }
            match reason {
                "rules" => world.up(Up::LongDone),
                "no progress" => world.at_time(world.stage.env.now.saturating_add(limits().no_progress)),
                "drop" => world.event(Input::Parent(parent::Event::Drop { agent: world.agent() })),
                _ => unreachable!(),
            }
            assert_eq!(world.seen.controls, [if busy { "close" } else { "cancel" }, "terminate"], "{reason}");
            world.clean_end();
            world.at_time(world.stage.env.now.saturating_add(limits().kill_after));
            assert_eq!(
                world.seen.signals,
                [smith_host_domain::Signal::Terminate],
                "the agent exited before kill grace"
            );
        }
    }
}

fn parts_world() -> World {
    let mut world = World::new(88, limits());
    world.spawn(Start { tell_parts: true, ..start() });
    world.spawned();
    world.sent();
    world.up(Up::Admitted);
    world
}

fn part_record(number: u32) -> Up {
    Up::Part {
        part: smith_host_domain::channel::ToldPart {
            number,
            turn: 1,
            thread: 0,
            call: 0,
            kind: smith_domain::session::record::PartKind::Answer,
            body: smith_host_world::turn_value(32),
        },
    }
}

#[test]
fn a_part_and_turn_fill_one_window_until_the_part_is_kept() {
    let mut world = parts_world();
    world.up(part_record(1));
    turn(&mut world, 1, 0, None, 32);
    assert_eq!(world.seen.order, [(true, 1), (false, 1)], "parent receives the telling order");
    assert!(!world.lower.contains(Lower::Read), "one part and one turn fill the two-record window");
    world.event(Input::Parent(parent::Event::AcknowledgePart { agent: world.agent(), number: 1 }));
    assert_eq!(world.seen.down.last(), Some(&Down::PartKept { number: 1 }));
    world.sent();
    assert!(world.lower.contains(Lower::Read), "part acknowledgement releases one record");
    world.event(Input::Parent(parent::Event::Acknowledge { agent: world.agent(), turn: 1 }));
    world.sent();
    last(&mut world, RunResult::Parked, 1, 0);
    world.clean_end();
}

#[test]
fn dropping_a_run_releases_parts_without_acknowledging_them() {
    let mut world = parts_world();
    world.up(part_record(1));
    assert_eq!(world.seen.parts.len(), 1);
    world.event(Input::Parent(parent::Event::Drop { agent: world.agent() }));
    assert!(!world.seen.down.iter().any(|word| matches!(word, Down::PartKept { .. })));
    world.clean_end();
}

#[test]
fn a_parts_drain_carries_grace_without_arming_a_kit_timer() {
    let mut world = parts_world();
    let grace = Some(Duration::from_secs(1));
    world.event(Input::Parent(parent::Event::Drain { agent: world.agent(), grace }));
    assert_eq!(world.seen.down.last(), Some(&Down::Drain { grace }));
    world.sent();
    world.at(2);
    assert!(!world.lower.contains(Lower::Terminate));
    assert!(!world.seen.down.iter().any(|word| matches!(word, Down::Cancel)));
    finish(&mut world);
}

#[test]
fn part_kept_waits_for_a_contiguous_parent_acknowledgement() {
    let mut world = parts_world();
    world.up(part_record(1));
    world.up(part_record(2));
    world.event(Input::Parent(parent::Event::AcknowledgePart { agent: world.agent(), number: 2 }));
    assert!(
        !world.seen.down.iter().any(|word| matches!(word, Down::PartKept { .. })),
        "a later part cannot acknowledge an unkept earlier part"
    );
    world.event(Input::Parent(parent::Event::AcknowledgePart { agent: world.agent(), number: 1 }));
    assert_eq!(world.seen.down.last(), Some(&Down::PartKept { number: 1 }));
    world.sent();
    assert_eq!(world.seen.down.last(), Some(&Down::PartKept { number: 2 }));
    world.sent();
    finish(&mut world);
}
