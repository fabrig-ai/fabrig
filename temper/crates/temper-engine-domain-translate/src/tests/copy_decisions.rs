//! How a copy chat's judgement of a work question is read back from what jig kept with the call.
use crate::copy_decisions::{answer_feedback, card_feedback};
use jig_domain_contract::ops::{QuestionAnswerer, Refusal};
use jig_domain_core::engine::store::Write;
use jig_domain_core::{CallKey, CallPart, CallRecord, CardRefusal, CoreRecord, Record, Request};
use jig_domain_tasks as tasks;
use skein_lib::Queue;
use temper_engine_domain_forge::{self as forge, CardWhy, DecidedFeedback as Feedback};
use temper_protocol_reaches::{Ask, Class, Classes, Dial, Kind, judge};

const KEY: CallKey = CallKey { task: 8, attempt: 1, completion: 2, position: 3 };
const OTHER: CallKey = CallKey { task: 8, attempt: 1, completion: 3, position: 0 };
const ASKER: u64 = 21;
const QUESTION: u64 = 5;
const CARD: u64 = 40;

fn kept(key: CallKey, part: CallPart) -> Queue<Request> {
    let mut out = Queue::uncapped();
    out.push(Request::Write(Write::Save(Record::Core(CoreRecord::Call(CallRecord { key, part, settled: None })))));
    out
}

/// What the chat's call is told of its answer to a work question, from the part jig kept with it.
#[test]
fn an_answer_is_told_as_sent_answered_meanwhile_or_not_sent() {
    let sent = CallPart::Sent { message: 9, deferred: false, passed: None, subject: None };
    let meanwhile = CallPart::MessageRefused(tasks::Problem::naming(
        None,
        Refusal::QuestionAnswered { question: QUESTION, by: QuestionAnswerer::Person(1) },
        &[],
    ));
    let refused = CallPart::MessageRefused(tasks::Problem::naming(None, Refusal::Executor, &[]));
    for (name, kept, expected) in [
        ("sent", kept(KEY, sent.clone()), Some(Feedback::Answered { asker: ASKER, question: QUESTION })),
        ("answered meanwhile", kept(KEY, meanwhile), Some(Feedback::Meanwhile(QUESTION))),
        ("refused for another reason", kept(KEY, refused), Some(Feedback::NotSent(QUESTION))),
        ("no part kept", Queue::uncapped(), None),
        ("another call's part", kept(OTHER, sent), None),
    ] {
        assert_eq!(answer_feedback(&kept, KEY, ASKER, QUESTION), expected, "{name}");
    }
}

/// What the chat's call is told of the card made for its question, and the record it must keep.
#[test]
fn a_card_is_told_as_made_or_refused_for_each_reason() {
    let reach = judge(
        &Classes::stock(),
        &Ask { kind: Kind::Dependency, paths: &[], under: 0, dial: Dial::AsSet, always: false },
    );
    assert_eq!(reach.class, Class::Ask);
    let made = card_feedback(&kept(KEY, CallPart::Carded { asker: ASKER, question: QUESTION, task: CARD }), KEY, reach);
    let record = forge::ChatCard { chat: KEY.task, card: CARD, asker: ASKER, question: QUESTION, reach };
    assert_eq!(made, Some((Feedback::Carded { question: QUESTION, task: CARD }, Some(record))));
    for (refusal, why) in [
        (CardRefusal::NoPerson, CardWhy::NoPerson),
        (CardRefusal::Closing, CardWhy::Closing),
        (CardRefusal::Held, CardWhy::Held),
        (CardRefusal::NotOpen, CardWhy::NotOpen),
        (CardRefusal::NotHeld, CardWhy::NotHeld),
        (CardRefusal::Linked { to: tasks::AskedAbove::Task(CARD) }, CardWhy::Linked),
        (CardRefusal::Room, CardWhy::Room),
    ] {
        let told = card_feedback(&kept(KEY, CallPart::CardRefused { question: QUESTION, why: refusal }), KEY, reach);
        assert_eq!(told, Some((Feedback::Uncarded { question: QUESTION, why }, None)), "{why:?}: no record kept");
    }
    assert_eq!(card_feedback(&Queue::uncapped(), KEY, reach), None, "no part kept");
    let sent = CallPart::Sent { message: 9, deferred: false, passed: None, subject: None };
    assert_eq!(card_feedback(&kept(KEY, sent), KEY, reach), None, "a part of another kind");
    let carded = CallPart::Carded { asker: ASKER, question: QUESTION, task: CARD };
    assert_eq!(card_feedback(&kept(OTHER, carded), KEY, reach), None, "another call's part");
}
