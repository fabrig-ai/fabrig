//! Take up application asks after the fleet fences them (jig/docs/design/domain/engine/decoding.md, 4).
//! Documents push outcomes arrive here (temper/docs/design/domain/documents/README.md, 4, *Settled*).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge_route};
use crate::HostDelivery;
use crate::wire::{self, Answer, Ask, Asking};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, ops::RunContext};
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
            let workspace = if let Ask::Admit { copy, .. } = ask.as_ref() {
                copy.offer.is_some() && !forge_route::push_admission::has_claim(domain, run.raw(), attempt.raw())
            } else {
                false
            };
            domain.host_calls.stage_ask(owner, ask).expect("the staged ask lives only through its fence");
            host::Asked::Staged { owner, connector, named_tasks: Box::new([]), workspace }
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

pub(super) fn take_up(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    owner: Token,
    asking: Asking,
    context: &RunContext,
    workspace: Option<&jig_domain_contract::parts::Preparation>,
) {
    let ask = domain.host_calls.take_ask(&owner).expect("take up the one staged ask");
    let attempt = asking.attempt.raw();
    let answer = match *ask {
        Ask::Admit { tag, branch, expected, commit, copy, goals, documents, documents_parent } => {
            forge_route::push_admission::ask(
                domain,
                env,
                decision,
                asking,
                context,
                tag,
                &branch,
                expected,
                commit,
                copy,
                goals,
                documents,
                documents_parent,
                workspace,
            );
            return;
        }
        Ask::Documents(outcome, phase) => {
            forge_route::push_admission::told_documents(domain, env, decision, asking, outcome, phase);
            return;
        }
        Ask::Results(results) => {
            forge_route::reds::check_results(domain, env, decision, context, attempt, results);
            Answer::Kept
        }
        Ask::AdmitPublication { tag, branch, base, commit } => super::publication::ask(
            domain,
            env,
            decision,
            asking,
            context,
            super::publication::Proposed { tag, branch: &branch, base, commit },
        ),
        ask @ (Ask::Reds
        | Ask::Landed { .. }
        | Ask::CheckOfferWay { .. }
        | Ask::WaitingPiece { .. }
        | Ask::Received { .. }
        | Ask::Hand { .. }) => wire::answer(domain, context, attempt, ask),
    };
    let delivery = Delivery::Host(Box::new(HostDelivery::Asked { asking, answer }));
    let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
}

pub(super) fn answered(domain: &mut Domain, Asking { channel, run, attempt, number }: Asking, answer: AskAnswer) {
    let hosting = host::Hosting::Asked { channel: host::Channel(channel), run, attempt, number, answer };
    domain.work.push(Work::Engine(jig_domain_core::Event::Hosting(hosting)));
}

#[cfg(test)]
mod tests;
