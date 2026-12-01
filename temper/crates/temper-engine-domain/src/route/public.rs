//! Public admission and the forge handoff (temper/docs/design/client/forge/README.md, 9.1–9.2).
use super::{Decision, Delivery, Domain, Env, Limits, core, emit};
use crate::boundary::Work;
use alloc::boxed::Box;
use skein_lib::{List, ReplyTo};
use temper_client_protocol_wire as wire;
use temper_engine_domain_forge::{PublicAsk, PublicTask};
use temper_engine_domain_views::public_goal;

pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    mut read: core::PublicRead,
) {
    let forge = wire::number(wire::Owner::Forge).checked_add(1).expect("family owner");
    if read.owner == forge {
        read.owner = domain.config.forge_connector.checked_add(1).expect("connector owner");
    } else if read.owner != 0 {
        emit(decision, &env.limits, Delivery::Public { reply, answer: core::PublicAnswer::Unknown });
        return;
    }
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::PublicRead { reply, read })));
}

pub(crate) fn ask(domain: &mut Domain, env: &Env<Limits>, connector: u16, ask: jig_domain_contract::parts::Ask) {
    let jig_domain_contract::parts::Ask::Public { reply, kind, version, project, task, public, goals } = ask else {
        unreachable!("public ask")
    };
    let answer = if connector == domain.config.forge_connector {
        let public = public_tasks(&public, &goals);
        match domain
            .forge
            .public(&PublicAsk { kind, version, project, task, public: &public, now: env.wall }, &env.limits.forge)
        {
            Some(made) => Some(core::PublicApplication { tasks: made.tasks, record: made.record }),
            None => None,
        }
    } else {
        None
    };
    domain.work.push(Work::Connector(
        jig_domain_contract::Connector(connector),
        jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Public { reply, answer }),
    ));
}
pub(crate) fn public_tasks(public: &[u64], goals: &[u64]) -> Box<[PublicTask]> {
    assert_eq!(public.len(), goals.len(), "one admitted goal per public task");
    let mut tasks = List::with_capacity(u32::try_from(public.len()).expect("core public tasks bound"));
    for (&task, &goal) in public.iter().zip(goals) {
        tasks.push(PublicTask { task, goal: Some(goal) }).expect("public tasks room");
    }
    tasks.into_boxed()
}

pub(crate) fn busy(domain: &mut Domain, reply: ReplyTo) {
    let mut out = skein_lib::Queue::uncapped();
    out.push(crate::Request::Party(crate::PartyRequest::Deliver(Delivery::Public {
        reply,
        answer: core::PublicAnswer::Busy,
    })));
    crate::domain::stage_now(domain, &mut out);
}
