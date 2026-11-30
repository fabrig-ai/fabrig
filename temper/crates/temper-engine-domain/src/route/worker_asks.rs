//! Take up application asks after the fleet fences them (jig/docs/design/domain/engine/decoding.md, 4).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge_route};
use crate::HostDelivery;
use crate::wire::{self, Answer, Ask, Asking};
use alloc::boxed::Box;
use jig_domain_contract::Connector;
use jig_domain_core::engine::host;
use jig_domain_link::AskAnswer;
use skein_lib::Token;

pub(super) fn arrival(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    Asking { channel, run, attempt, number }: Asking,
    decoded: Option<Box<Ask>>,
) {
    let decoded = match decoded {
        Some(ask) => {
            let owner = domain.fresh_part();
            let connector = Connector(domain.config.forge_connector);
            domain.staged_asks.insert(owner, ask).expect("the staged ask lives only through its fence");
            host::Asked::Staged { owner, connector }
        }
        None => host::Asked::Answered(AskAnswer::Refused),
    };
    let input = jig_domain_core::Event::Host(
        host::Channel(channel),
        host::In::Ask(Box::new(host::Ask { run, attempt, number, decoded })),
    );
    let outputs = forge_route::step_engine(domain, env, input);
    super::route_engine_requests(domain, env, decision, outputs);
}

pub(super) fn take_up(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, owner: Token, asking: Asking) {
    let ask = domain.staged_asks.remove(&owner).expect("take up the one staged ask");
    let task = asking.run.raw();
    let attempt = asking.attempt.raw();
    let answer = match *ask {
        Ask::Admit { tag, branch, expected, commit, copy } => {
            forge_route::push_admission::ask(domain, env, decision, asking, tag, &branch, expected, commit, copy);
            return;
        }
        Ask::Results(results) => {
            forge_route::reds::check_results(domain, env, decision, task, attempt, results);
            Answer::Kept
        }
        ask @ (Ask::Reds | Ask::Landed { .. }) => wire::answer(domain, task, attempt, ask),
    };
    let delivery = Delivery::Host(Box::new(HostDelivery::Asked { asking, answer }));
    let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
}

pub(super) fn answered(domain: &mut Domain, Asking { channel, run, attempt, number }: Asking, answer: AskAnswer) {
    let hosting = host::Hosting::Asked { channel: host::Channel(channel), run, attempt, number, answer };
    domain.work.push(Work::Engine(jig_domain_core::Event::Hosting(hosting)));
}
