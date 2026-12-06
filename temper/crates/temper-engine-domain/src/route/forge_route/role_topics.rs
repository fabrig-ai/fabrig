//! Reconcile a standing role's named topics at run handoff
//! (temper/docs/design/domain/forge/topics.md, 1.4).

use super::{numbered_topic, subscription_problem, topic_exchange, watch_names};
use crate::route::{application, forge_event, route_engine_requests};
use crate::{Decision, Domain, Limits};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, topics};
use jig_domain_core::{
    self as core, engine,
    engine::application::{Facts, Read},
    engine::store,
    tasks,
};
use skein_lib::{Env, List, Queue};
use temper_engine_domain_forge as forge;
use temper_engine_domain_procedures::change::named_repository;
use temper_protocol_ways::{HEARS_LIMIT, HeardKind, read_hears};

struct Desired {
    topic: forge::Topic,
    paths: Box<[Box<[u8]>]>,
}

pub(in crate::route) fn reconcile(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    attempt: u64,
) {
    if domain.claimed_run(task, attempt).is_none() {
        return;
    }
    let Facts::TaskContext(Some(context)) = application::facts(domain, env, Read::TaskContext { task }) else {
        return;
    };
    if context.ended_by != tasks::EndedBy::Standing {
        return;
    }
    let mut desired = List::with_capacity(HEARS_LIMIT);
    for line in read_hears(&context.spec.words).topics {
        let Ok(adopted) = named_repository(&domain.forge, context.project, Some(line.repository())) else { continue };
        let (kind, paths) = line.into_topic();
        let repository = adopted.provider;
        let topic = match kind {
            HeardKind::Landings { branch } => forge::Topic::Landings { repository, branch },
            HeardKind::Ci { head } => forge::Topic::Ci { repository, head },
            HeardKind::Pull { number } => forge::Topic::Pull { repository, number },
            HeardKind::Participation { number } => forge::Topic::Participation { repository, number },
        };
        assert!(desired.push(Desired { topic, paths }).is_ok(), "bounded Hears lines");
    }
    for (number, topic) in domain.forge.named_topics(task) {
        let mut still_named = false;
        for line in &desired {
            still_named |= topic == line.topic;
        }
        if !still_named {
            step_topic(
                domain,
                env,
                decision,
                topics::Up::Unsubscribe { reply: crate::domain::internal(u64::MAX), task, subscription: number },
            );
            forge_event(domain, env, decision, forge::Event::Unsubscribe { task, topic });
        }
    }
    let mut admitted = List::with_capacity(HEARS_LIMIT);
    for line in desired.into_boxed() {
        if admitted.as_slice().contains(&line.topic) {
            continue;
        }
        if subscribe(domain, env, decision, task, context.project, line.topic.clone(), line.paths) {
            admitted.push(line.topic).expect("bounded Hears lines");
        }
    }
}

fn subscribe(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    project: u32,
    topic: forge::Topic,
    paths: Box<[Box<[u8]>]>,
) -> bool {
    // Reuse a manual interest's number and hub row, even when the spec
    // changes its paths. Root-owned goal topics are not manual interests.
    let previous = domain.forge.topic_subscriber(task, &topic);
    if let Some(previous) = previous {
        if previous.goal_tasks.is_some() {
            return false;
        }
        if previous.named && previous.paths == paths {
            return true;
        }
    }
    let mut row = forge::Subscriber {
        task,
        number: if let Some(previous) = previous { previous.number } else { 1 },
        topic,
        own_change: None,
        goal_tasks: None,
        paths,
        named: true,
    };
    if subscription_problem(domain, &env.limits, project, &row).is_some() {
        return false;
    }
    let names = watch_names(domain, &env.limits, &row).expect("preflighted subscription names");
    if previous.is_none() {
        let Some(number) = install_hub(domain, env, decision, task) else { return false };
        row.number = number;
    }
    forge_event(domain, env, decision, forge::Event::Subscribe { subscription: row });
    if domain.forge.names(task) != Some(names.as_ref()) {
        forge_event(domain, env, decision, forge::Event::Names { task, resources: names });
    }
    true
}

fn install_hub(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) -> Option<u64> {
    let request = domain.subscription_request();
    let answer = topic_exchange(domain, env, topics::Up::NumberTopic { request, task });
    let topics::Ask::TopicNumbered { request: answered, task: owner, subscription, topic } = answer else {
        assert_eq!(answer, topics::Ask::Refused { request }, "numbering answer");
        return None;
    };
    assert_eq!((answered, owner), (request, task), "numbered the requested topic");
    let subscription = numbered_topic(domain, subscription, topic);
    let up = topics::Up::Subscribe { reply: crate::domain::internal(u64::MAX), task, subscription };
    let output = run_topic(domain, env, up);
    // The hub publishes the new interest in its live row only on success.
    // A task-side refusal (e.g. inbox or subscription room) leaves no watch.
    let mut kept = false;
    for request in &output {
        if let engine::Request::Write(store::Write::Save(core::Record::Tasks(tasks::Stored::Live(row)))) = request
            && row.number == task
        {
            kept = row
                .subscriptions
                .contains(&tasks::Subscription { number: subscription.number, kind: subscription.kind });
        }
    }
    route_engine_requests(domain, env, decision, output);
    kept.then_some(subscription.number)
}

fn step_topic(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, up: topics::Up) {
    let output = run_topic(domain, env, up);
    route_engine_requests(domain, env, decision, output);
}

fn run_topic(domain: &mut Domain, env: &Env<Limits>, up: topics::Up) -> Queue<engine::Request> {
    let connector = Connector(domain.config.forge_connector);
    super::step_engine(domain, env, engine::Event::Connector(connector, Up::Topics(up)))
}
