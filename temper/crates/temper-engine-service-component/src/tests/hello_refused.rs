//! The engine's refusal text and consecutive note suppression (protocol/cluster.md, 3).
use super::fixtures;
use jig_domain_fleet::{AgentShortfall as A, Figures, HelloRefusal as H, HelloRefused};
use skein_lib::Token;

fn agent(why: A, figures: Option<Figures>) -> HelloRefused {
    HelloRefused { why: H::Agent { why }, figures }
}

fn sent(engine: &mut crate::engine::Engine, channel: u64, hello: Option<HelloRefused>) -> Box<[u8]> {
    let jig_protocol_engine_workers::Event::NotAdmitted { channel: actual, text } =
        crate::route::refuse(engine, Token::new(channel), hello)
    else {
        panic!("a refusal sends NotAdmitted")
    };
    assert_eq!(actual, Token::new(channel));
    text
}

#[test]
fn a_check_reserve_refusal_is_the_wire_text_and_the_noted_line() {
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    engine.notes.clear();
    let hello = Some(agent(A::Checks { charter: 2 }, Some(Figures { required: 60_000, offered: 90_000 })));
    let text = sent(engine, 7, hello);
    assert_eq!(engine.notes.pop(), Some(crate::Note::HelloRefused { channel: 7, text }));
}

#[test]
fn a_refused_hello_sends_its_words_and_notes_them() {
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    engine.notes.clear();
    let hello = Some(agent(A::Turns { charter: 3 }, Some(Figures { required: 64, offered: 32 })));
    let words = b"charter 3: needs 64 turns; the agent's profile.policy.max_turns allows 32";
    assert_eq!(sent(engine, 7, hello).as_ref(), words);
    assert_eq!(engine.notes.pop(), Some(crate::Note::HelloRefused { channel: 7, text: words.as_slice().into() }));
    // The real delivery arm preserves the reason, including the fallback.
    crate::route::request(
        engine,
        temper_engine_domain::Request::Worker(temper_engine_domain::WorkerRequest::Deliver(
            temper_engine_domain::Delivery::Refuse {
                channel: Token::new(8),
                hello: Some(agent(A::Turns { charter: 3 }, Some(Figures { required: 65, offered: 32 }))),
            },
        )),
    );
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::HelloRefused {
            channel: 8,
            text: b"charter 3: needs 65 turns; the agent's profile.policy.max_turns allows 32".as_slice().into(),
        })
    );
    crate::route::request(
        engine,
        temper_engine_domain::Request::Worker(temper_engine_domain::WorkerRequest::Deliver(
            temper_engine_domain::Delivery::Refuse { channel: Token::new(9), hello: None },
        )),
    );
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::HelloRefused { channel: 9, text: b"not admitted".as_slice().into() })
    );
    assert_eq!(sent(engine, 10, None).as_ref(), b"not admitted");
    assert_eq!(engine.notes.pop(), None);
}

#[test]
fn a_repeat_of_the_same_words_notes_nothing() {
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    engine.notes.clear();
    let first = Some(agent(A::Turns { charter: 3 }, Some(Figures { required: 64, offered: 32 })));
    let different = Some(agent(A::Turns { charter: 3 }, Some(Figures { required: 65, offered: 32 })));
    for (channel, hello, noted) in [(7, first, true), (8, first, false), (9, different, true), (10, first, true)] {
        let text = sent(engine, channel, hello);
        let expected = noted.then_some(crate::Note::HelloRefused { channel, text });
        assert_eq!(engine.notes.pop(), expected);
        assert_eq!(engine.notes.pop(), None);
    }
}

#[test]
fn a_full_note_queue_keeps_the_next_refusal_until_drained() {
    use temper_engine_domain::{Delivery, Request, WorkerRequest};
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    engine.notes = skein_lib::Queue::with_capacity(1);
    for (channel, hello) in [(7, None), (8, Some(HelloRefused { why: H::JobKinds, figures: None }))] {
        engine
            .requests
            .push(Request::Worker(WorkerRequest::Deliver(Delivery::Refuse { channel: Token::new(channel), hello })));
    }
    crate::engine::release(engine);
    assert_eq!(engine.requests.len(), 1);
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::HelloRefused { channel: 7, text: b"not admitted".as_slice().into() })
    );
    assert!(engine.work_pending(engine.env.now));
    crate::engine::release(engine);
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::HelloRefused {
            channel: 8,
            text: b"its job kinds are not ascending and distinct".as_slice().into()
        })
    );
}
