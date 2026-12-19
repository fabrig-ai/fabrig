//! A rejected escalation remains visible while it waits for nobody.
use super::*;

#[test]
fn a_rejected_escalation_still_held_offers_not_waiting() {
    // A caller can admit a person's rejection reason within its result bound.
    const MESSAGE_BYTES: u32 = 106_462;
    let (mut core, mut limits) = tree_core();
    limits.people.words = MESSAGE_BYTES;
    limits.tasks.message_bytes = MESSAGE_BYTES;
    limits.tasks.result_bytes = MESSAGE_BYTES;
    limits.escalation_reason_bytes = limits.people.words.min(limits.tasks.result_bytes);
    sign_in(&mut core, &limits);
    let chat = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(110)),
            creator: tasks::Party::Person(1),
            batch: Box::new([chat]),
        },
    );
    send_task(&mut core, &limits, tasks::Event::HoldTask { task: 1, why: tasks::Hold::Uncertain { entry: 1 } });
    let revision = core.tasks.escalation(1).unwrap().escalation.revision();
    send_task(
        &mut core,
        &limits,
        tasks::Event::RoutedEscalation { task: 1, revision, holder: tasks::EscalationHolder::Person(1), entry: 1 },
    );
    let mut reason = skein_lib::bytes::zeroed(100_000);
    reason.fill(b'r');
    let decision = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::DecideEscalation {
            task: 1,
            revision,
            decision: people::EscalationDecision::Reject { reason: reason.clone() },
        },
    );
    let people::Outcome::EscalationDecided { .. } = ask_now(&mut core, &limits, 2, decision) else {
        unreachable!("the setup decides the escalation");
    };
    let tasks::Escalation::Rejected { reason: kept, .. } = core.tasks.escalation(1).unwrap().escalation else {
        panic!("retained rejection");
    };
    assert_eq!(kept, reason);
    for act in [Act::Release, Act::LeaveHeld, Act::PassUp] {
        assert_eq!(
            offers::admit(&core, &limits, 1, act, &Subject::Escalation { task: 1 }, Wall::EPOCH),
            Admission::Refused(people::Refusal::NotWaiting)
        );
    }
}

#[test]
fn a_failed_read_of_an_ended_escalation_answers_busy_and_the_same_key_retries_to_the_archived_decision() {
    const ENDED: u64 = 77;
    let (mut core, limits) = make_tree();
    sign_in(&mut core, &limits);
    core.counters.deployment.tasks = ENDED;
    assert_eq!(fresh(&mut core.counters, Family::Person), Some(1));
    let ask = || {
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::DecideEscalation { task: ENDED, revision: 1, decision: people::EscalationDecision::Release },
        )
    };
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let asked = |core: &mut Core| {
        let mut out = step_act(core, &env, ask());
        let mut load = None;
        while let Some(output) = out.pop() {
            if let Output::Port(Request::Held(Peer::Store(engine_store::Out::Load {
                load: request,
                range: engine_store::Range::Record(Key::Core(CoreKey::EscalationDecision { task: ENDED, revision: 1 })),
            }))) = output
            {
                load = Some(request);
            }
            if let Output::Port(Request::Write(_)) = output {
                panic!("a read writes nothing");
            }
        }
        load.expect("the ended decision is read from the store")
    };
    let load = asked(&mut core);
    let failed = crate::routing::step_store(&mut core, &env, point_answer(load, None, true));
    assert_eq!(reply(failed), Some(people::Reply::Again(people::Again::Busy)));
    let load = asked(&mut core);
    let row = EscalationDecisionRecord {
        project: 1,
        requester: 1,
        task: ENDED,
        revision: 1,
        by: 1,
        at: Wall::from_nanos(5),
        decision: people::EscalationDecision::Release,
    };
    let kept = crate::routing::step_store(
        &mut core,
        &env,
        point_answer(load, Some(Record::Core(CoreRecord::EscalationDecision(row))), false),
    );
    assert_eq!(
        reply(kept),
        Some(people::Reply::Outcome(people::Outcome::EscalationDecided {
            task: ENDED,
            revision: 1,
            by: 1,
            at: Wall::from_nanos(5),
            choice: people::EscalationChoice::Released,
        }))
    );
}

fn step_act(core: &mut Core, env: &Env<Limits>, ask: people::PartyIntent) -> Queue<Output> {
    step(
        core,
        env,
        CoreEvent::Act {
            act: Box::new(ops::Act {
                by: ops::Actor::Party { reply: ReplyTo::new(Token::new(101)), sign_in: 9, key: [9; 16] },
                scope: ask.scope,
                ops: ask.ops,
                compound: ask.compound,
            }),
            carrying: None,
            models: Box::new([]),
        },
    )
}

fn reply(mut out: Queue<Output>) -> Option<people::Reply> {
    let mut found = None;
    while let Some(output) = out.pop() {
        if let Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { reply, .. }))) = output {
            found = Some(reply.clone());
        }
    }
    found
}
