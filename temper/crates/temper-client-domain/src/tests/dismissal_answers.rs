//! What a dismissal's answer does to the request that asked it: the forge's answers and the root's role refusal
//! each end the pending request, and the refusal says what the person's role does not permit.
use super::fixtures as f;
use crate::{Domain, Event, Request, forge::dismissed};
use jig_client::{Answered, Ask, Down, Family, Key, contract as c};
use skein_lib::{Queue, RequestEnvelope, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

const KEY: Key = Key { asker: crate::owner::Owner::Forge.asker(), number: 2102 };

fn signed_in() -> Domain {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let frame = f::start(&mut root, skein_lib::List::with_capacity(0));
    f::confirm(&mut root, frame, f::PARTY, &mut Queue::uncapped());
    root
}

/// The attempt the one dismissal was sent under.
fn sent(root: &mut Domain, request: Ask) -> Token {
    let mut out = Queue::uncapped();
    let event = Event::Client { event: jig_client::Event::Send { key: KEY, name: None, request } };
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    let mut attempt = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt: sent, .. } },
        } = request
        {
            assert!(attempt.is_none(), "one request is sent");
            attempt = Some(sent);
        }
    }
    attempt.expect("the dismissal is sent")
}

fn answered(root: &mut Domain, attempt: Token, answer: Answered) {
    let up = jig_client::Up::Answer { attempt, envelope: RequestEnvelope::Final, answer: Some(answer), why: None };
    let event = Event::Client { event: jig_client::Event::Up { up } };
    crate::step(root, &f::env(&f::limits()), event, &mut Queue::uncapped());
}

fn forge_answer(outcome: w::Outcome) -> Answered {
    let bytes = wire::answer(&w::Answer { outcome });
    Answered::Family(Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })
}

#[test]
fn each_answer_ends_the_pending_dismissal() {
    let skip = dismissed::PersonFact::ToBegin { project: f::PROJECT };
    let goal = dismissed::PersonFact::GoalFrom { project: f::PROJECT, chat: 7, goal: 11, at: 0 };
    let refused = w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::Refused });
    let role = Answered::Jig(c::Answer::Refused { refusal: c::Refusal::Role { held: None }, at: None });
    for (fact, answer) in [
        (skip, forge_answer(w::Outcome::Dismissed)),
        (goal, forge_answer(w::Outcome::Dismissed)),
        (skip, forge_answer(refused)),
        (skip, role),
    ] {
        let mut root = signed_in();
        let attempt = sent(&mut root, dismissed::ask(fact, &f::limits().forge).expect("dismissal request"));
        assert!(root.client().pending(KEY).is_some(), "{fact:?} waits for its answer");
        answered(&mut root, attempt, answer.clone());
        assert!(root.client().pending(KEY).is_none(), "{fact:?} is answered by {answer:?}");
    }
}
