use super::*;
use crate::{Request, WorkerRequest};
use skein_lib::Queue;
use temper_engine_domain_forge::CopyLanding;

#[test]
fn a_stale_documents_end_is_refused_before_forge_take_up() {
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    use crate::{Event, WorkerInput};
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    jig_domain_core::test_access::core_mut(&mut domain.engine).counters =
        jig_domain_core::Counters::new(domain.deployment());
    let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT + 1), number: 1 };
    let end = Ask::Documents(CopyLanding::Landed { commit: [5; 32] }, None);
    crate::try_step(&mut domain, &env, Event::Worker(WorkerInput::Ask { asking, decoded: Some(Box::new(end)) }))
        .expect("worker ask delivered");
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Worker(WorkerRequest::Deliver(Delivery::Link {
            channel: CHANNEL,
            down: jig_domain_link::LinkDown::Asked {
                run: asking.run,
                attempt: asking.attempt,
                number: asking.number,
                answer: AskAnswer::Refused,
            },
        })))
    );
    assert!(out.is_empty());
}

#[test]
fn a_documents_end_without_a_push_answers_without_a_decision() {
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    // The claim fixture allocates a task directly; start with its number durable.
    jig_domain_core::test_access::core_mut(&mut domain.engine).counters =
        jig_domain_core::Counters::new(domain.deployment());
    let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT), number: 1 };
    let context =
        jig_domain_core::test_access::core(&domain.engine).tasks.run_context(task).expect("claimed task context");
    let owner = domain.fresh_part();
    domain
        .host_calls
        .stage_ask(owner, Box::new(Ask::Documents(CopyLanding::Landed { commit: [5; 32] }, None)))
        .unwrap();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    take_up(&mut domain, &env, &mut decision, owner, asking, &context, None);

    let mut out = Queue::uncapped();
    assert!(crate::domain::close(&mut domain, &env, decision, &mut out), "the answer makes no decision");
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Asked {
            refused_at_fence: false,
            asking,
            answer: Answer::Unadmitted { words: b"no documents push awaits its end".as_slice().into() },
        })))))
    );
    assert!(out.is_empty());
}

#[test]
fn chat_file_asks_without_a_copy_claim_are_unadmitted() {
    use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
    use crate::{Event, WorkerInput};
    let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
    jig_domain_core::test_access::core_mut(&mut domain.engine).counters =
        jig_domain_core::Counters::new(domain.deployment());
    for (number, ask, words) in [
        (1, Ask::WaitingPiece { number: 3, offset: 0 }, b"no live attempt of this chat asks for files".as_slice()),
        (2, Ask::Received { numbers: Box::new([3]) }, b"no live attempt of this chat asks for files".as_slice()),
        (
            3,
            Ask::Hand {
                name: b"shot.png".as_slice().into(),
                size: 2,
                sha256: [7; 32],
                offset: 0,
                bytes: Box::new([1, 2]),
            },
            super::super::forge::HAND_ATTEMPT_WORDS,
        ),
    ] {
        let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT), number };
        crate::try_step(&mut domain, &env, Event::Worker(WorkerInput::Ask { asking, decoded: Some(Box::new(ask)) }))
            .expect("worker ask delivered");
        let mut out = Queue::uncapped();
        crate::release(&mut domain, &env, &mut out);
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Asked {
                refused_at_fence: false,
                asking,
                answer: Answer::Unadmitted { words: words.into() }
            })))))
        );
        assert!(out.is_empty());
    }
}
