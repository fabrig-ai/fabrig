//! Offered topic calls are reads before they enter the task hub (domain/authority-checks.md, 1.5).
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::{CallHolder, CallKey, CallPart, Core, CoreEvent, Family, Limits, Output, RoutedCall, fresh, routing::Work};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::topics;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

pub(in crate::routing) fn number_topic(core: &mut Core, request: Token, task: u64) -> topics::Ask {
    match fresh(&mut core.counters, Family::Message) {
        Some(subscription) => topics::Ask::TopicNumbered { request, task, subscription, topic: subscription },
        None => topics::Ask::Refused { request },
    }
}

pub(in crate::routing) fn number_call(core: &mut Core, request: Token, reply: ReplyTo, key: CallKey) -> topics::Ask {
    match fresh(&mut core.counters, Family::Message) {
        Some(subscription) => {
            topics::Ask::CallNumbered { request, key, reply: reply.into_token(), subscription, topic: subscription }
        }
        None => topics::Ask::Refused { request },
    }
}

pub(crate) fn subscribe(
    core: &mut Core,
    _env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: CallKey,
    topic: (u16, u64),
    resources: &[authority::Effect],
) -> Queue<Output> {
    let (connector, topic) = topic;
    let mut out = Queue::uncapped();
    if !core.current_proof(key.task, key.attempt) {
        return out;
    }
    if let Some(record) = core.call_record(key) {
        out.push(Output::Port(Request::Held(Peer::Hosting(Assemble::Answer {
            to,
            key,
            part: record.part,
            executors: Box::new([]),
        }))));
        return out;
    }
    if core.counters.deployment().calls == u64::MAX || !core.reserve_call(key, CallHolder::Routed) {
        out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect { to, key, part: CallPart::Unavailable }))));
        return out;
    }
    let mut findings = Queue::uncapped();
    let answer = core.topic_admit(key, resources, &mut findings);
    if answer != authority::Answer::Allow {
        let part = CallPart::ToolDenied {
            answer,
            findings: {
                let mut found = skein_lib::List::with_capacity(findings.len());
                for _ in 0..findings.len() {
                    found.push(findings.pop().expect("finding count")).expect("finding room");
                }
                found.into_boxed()
            },
        };
        crate::routing::run::calls::call_decision(core, &mut out, to, key, part);
    } else if let Some(subscription) = fresh(&mut core.counters, Family::Message) {
        let token = to.into_token();
        let token = core.fly_call(token, RoutedCall::Subscribe { key, subscription, topic: Some((connector, topic)) });
        work.push(Work::Event(CoreEvent::Tasks(tasks::Event::SubscribeTopic {
            reply_to: ReplyTo::new(token),
            task: key.task,
            subscription: tasks::Subscription {
                number: subscription,
                kind: tasks::SubscriptionKind::Topic { connector, topic },
            },
        })));
    } else {
        crate::routing::run::calls::call_decision(core, &mut out, to, key, CallPart::Unavailable);
    }
    out
}
