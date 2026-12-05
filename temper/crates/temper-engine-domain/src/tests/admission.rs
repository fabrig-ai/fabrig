use super::resume_fixture::root;
use crate::{Call, Event, Link, Parts, Tool, WorkerInput};
use alloc::boxed::Box;
use jig_domain_core::test_access;
use jig_domain_host as host;
use skein_lib::{ReplyTo, Token};

#[test]
fn a_full_fleet_takes_other_records_and_answers_turns_and_parts_busy() {
    use crate::{Delivery, Request, WorkerRequest};
    let mut limits = super::resume_fixture::limits();
    limits.fleet.turns = 0;
    let (mut domain, env) = super::budget::turn_root(&limits);
    super::budget::list_turn_worker(&mut domain, &env);
    let channel = Token::new(7);
    let run = Token::new(1);
    let attempt = Token::new(1);
    let mut out = skein_lib::Queue::uncapped();
    for (up, busy) in [
        (
            host::LinkUp::Turn {
                run,
                attempt,
                turn: host::Turn {
                    opens_window: true,
                    refused: Box::new([]),
                    turn: 1,
                    spent: 0,
                    read: None,
                    body: b"turn".as_slice().into(),
                },
            },
            Delivery::TurnBusy { channel, task: 1, attempt: 1, turn: 1 },
        ),
        (
            host::LinkUp::Part {
                run,
                attempt,
                part: jig_domain_link::Part {
                    number: 2,
                    turn: 1,
                    thread: 0,
                    call: 0,
                    kind: jig_domain_link::PartKind::Answer,
                    body: b"part".as_slice().into(),
                },
            },
            Delivery::PartBusy { channel, task: 1, attempt: 1, part: 2 },
        ),
    ] {
        let before = domain.held_bytes();
        crate::try_step(
            &mut domain,
            &env,
            Event::Worker(WorkerInput::Link { channel, link: Link::Up { up, parts: Parts::none() } }),
        )
        .expect("a full fleet does not refuse the input");
        for _ in 0_u32..2 {
            crate::release(&mut domain, &env, &mut out);
        }
        assert_eq!(out.pop(), Some(Request::Worker(WorkerRequest::Deliver(busy))));
        assert_eq!(domain.held_bytes(), before, "no busy body is retained");
    }
    for up in [
        host::LinkUp::Logins { logins: Box::new([]) },
        host::LinkUp::Answer {
            run: Token::new(999),
            attempt: Token::new(999),
            answer: host::RunAnswer {
                bound: None,
                cut: Box::new([]),
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent: 0,
                ending: host::Ending::Refused(host::Refusal::Busy),
            },
        },
    ] {
        let link = if let host::LinkUp::Answer { run, attempt, answer } = up {
            domain.decode_answer(
                run,
                attempt,
                jig_domain_core::engine::host::Answer::Run(Box::new(answer)),
                Parts::none(),
            )
        } else {
            Link::Up { up, parts: Parts::none() }
        };
        crate::try_step(&mut domain, &env, Event::Worker(WorkerInput::Link { channel, link }))
            .expect("fleet turn room does not pace these records");
    }
    assert!(domain.answer_parts.is_empty(), "the engine forgets the stale answer's part");
    for input in [
        WorkerInput::DecodedSettingsNote {
            to: ReplyTo::new(Token::new(8)),
            body: Call { completion: 1, position: 0, tool: Tool::Unavailable },
        },
        WorkerInput::RenderedHostCall {
            to: ReplyTo::new(Token::new(8)),
            answer: jig_domain_core::SettledAnswer::Host { error: true, body: Box::new([]) },
        },
    ] {
        crate::try_step(&mut domain, &env, Event::Worker(input)).expect("call completions need no payload admission");
    }
}

#[test]
fn change_reclamation_is_admitted_at_the_watermark() {
    let mut limits = super::resume_fixture::limits();
    limits.watermark = 1;
    let (mut domain, env) =
        super::resume_fixture::root_with_config_and_limits(super::resume_fixture::config(1), &limits);
    crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Message).unwrap();
    crate::try_step(&mut domain, &env, Event::Resume).unwrap();
    assert_eq!(crate::limits::backlog(&domain), u64::from(env.limits.watermark));

    let event = Event::Forge(Box::new(temper_engine_domain_forge::Event::DropChange { task: 999 }));
    crate::try_step(&mut domain, &env, event).expect("table reclamation advances admitted work at the watermark");
}

#[test]
fn completions_wait_for_earlier_handoffs_and_store_answers() {
    let (mut domain, env) = root();
    domain.work.push(crate::boundary::Work::Forge(temper_engine_domain_forge::Event::BoxClosed));
    let event = Event::Worker(WorkerInput::Link { channel: Token::new(99), link: Link::Lost });
    let event = crate::try_step(&mut domain, &env, event).expect_err("earlier hand-off goes first");
    domain.work.pop().unwrap();
    domain.store_answers.push(Event::Store(crate::StoreInput::Switched));
    let event = crate::try_step(&mut domain, &env, event).expect_err("earlier store answer goes first");
    domain.store_answers.pop().unwrap();
    crate::try_step(&mut domain, &env, event).expect("completion follows the drained prefix");
}
