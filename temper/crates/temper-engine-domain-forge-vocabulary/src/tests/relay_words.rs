//! What the relay says when a requester's words go to a change's producer.
use crate::relay_route::word_message;
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use jig_domain_core_vocabulary::tasks::{MessageKind, Party};
use temper_engine_domain_forge_change::{Route, WordAct};

const REQUESTER: u64 = 40;
const PRODUCER: u64 = 42;
const BOUND: u32 = 512;
const WORDS: &[u8] = b"Go on: 3541 landed";

fn words(act: &WordAct, route: Route, bound: u32) -> (u64, Box<[u8]>) {
    let Op::Message { task, kind, words } = word_message(act, Party::Task(REQUESTER), route, bound) else {
        panic!("every act of the relay is one message")
    };
    assert_eq!(kind, MessageKind::Words);
    (task, words)
}

#[expect(clippy::disallowed_methods, reason = "the test reads its words as text to print them")]
fn text(words: &[u8]) -> &str {
    core::str::from_utf8(words).expect("UTF-8 words")
}

#[test]
fn each_act_of_a_requesters_words_says_what_the_producer_and_the_requester_read() {
    let question: Box<[u8]> = b"Which behavior should hold?".as_slice().into();
    let tell = |line: Option<Box<[u8]>>| WordAct::Tell { requester: REQUESTER, producer: PRODUCER, line };
    // (the act, the task it is sent to, its words)
    let rows: [(WordAct, u64, &str); 5] = [
        (
            WordAct::Pass { producer: PRODUCER, from: REQUESTER, words: WORDS.into() },
            PRODUCER,
            "From task 40, your change's requester:\n\nGo on: 3541 landed",
        ),
        (tell(None), REQUESTER, "Passed to task 42, this change's producer."),
        (
            tell(Some(question)),
            REQUESTER,
            "Passed to task 42, this change's producer. Its question still waits, and words do not answer it: Which behavior should hold?. Answer it with message form=answer; read_task on this change gives the question's number.",
        ),
        (
            WordAct::NotPassed { requester: REQUESTER, words: b"Not passed: sixteen wait".as_slice().into() },
            REQUESTER,
            "Not passed: sixteen wait",
        ),
        (
            WordAct::Fallback { requester: REQUESTER },
            REQUESTER,
            "A change takes no questions, answers or words; its requester is task 40.",
        ),
    ];
    for (act, target, expected) in rows {
        let (task, said) = words(&act, Route::None, BOUND);
        assert_eq!(task, target, "{act:?}");
        assert_eq!(text(&said), expected, "{act:?}");
    }
}

#[test]
fn words_to_a_change_without_a_live_producer_answer_by_its_route() {
    let fallback = WordAct::Fallback { requester: REQUESTER };
    for (route, expected) in [
        (Route::None, "A change takes no questions, answers or words; its requester is task 40."),
        (
            Route::Up,
            "Relays questions. Use read_task on this change; message target=this change, form=answer, question=number. Words do not answer.",
        ),
    ] {
        let (task, said) = words(&fallback, route, BOUND);
        assert_eq!(task, REQUESTER);
        assert_eq!(text(&said), expected, "{route:?}");
    }
}

#[test]
fn a_message_longer_than_the_bound_is_cut_with_an_ellipsis() {
    let pass = WordAct::Pass { producer: PRODUCER, from: REQUESTER, words: [b'x'; 64].as_slice().into() };
    let (_, said) = words(&pass, Route::None, 32);
    assert_eq!(said.len(), 32);
    assert!(text(&said).ends_with('…'), "{said:?}");
}
