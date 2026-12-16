//! Take up application asks after the fleet fences them (jig/docs/design/domain/engine/decoding.md, 4).
//! Documents push outcomes arrive here (temper/docs/design/domain/documents/README.md, 4, *Settled*).
use super::{Decision, Delivery, Domain, Env, Limits, Work, forge_route};
use crate::HostDelivery;
use crate::wire::{self, Answer, Ask, Asking};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, ops::RunContext};
use jig_domain_core::engine::host;
use jig_domain_link::AskAnswer;
use skein_lib::{Queue, Token};
use temper_engine_domain_procedures::workspace_claims::{Attempt, files};

pub(super) fn arrival(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking @ Asking { channel, run, attempt, number }: Asking,
    decoded: Option<Box<Ask>>,
) {
    let mut refusal = None;
    let decoded = match decoded {
        Some(ask) => {
            if let Ask::Hand { .. } = ask.as_ref() {
                refusal = Some(HostDelivery::Asked {
                    refused_at_fence: true,
                    asking,
                    answer: Answer::Unadmitted { words: super::forge::HAND_ATTEMPT_WORDS.into() },
                });
            } else if let Ask::WaitingPiece { .. } | Ask::Received { .. } = ask.as_ref() {
                refusal = Some(HostDelivery::FileAskRefused { asking });
            }
            let owner = domain.fresh_part();
            let connector = Connector(domain.config.forge_connector);
            let workspace = if let Ask::Admit { copy, .. } = ask.as_ref() {
                copy.offer.is_some() && !domain.push_claims.contains(run.raw(), attempt.raw())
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
    let mut outputs = forge_route::step_engine(domain, env, input);
    if refusal.is_some() {
        // Keep Jig's fence. Only translate its terminal for this typed ask.
        use jig_domain_core::engine::{Peer, Request};
        for _ in 0..outputs.len() {
            let output = outputs.pop().expect("engine output count");
            if let Request::Now(Peer::Host(
                host::Channel(to),
                host::Down::Link(
                    jig_domain_link::LinkDown::Asked {
                        run: named_run,
                        attempt: named_attempt,
                        number: named_number,
                        answer: AskAnswer::Refused,
                    },
                    None,
                ),
            )) = output
                && (to, named_run, named_attempt, named_number) == (channel, run, attempt, number)
                && let Some(refusal) = refusal.take()
            {
                let delivery = Delivery::Host(Box::new(refusal));
                let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
            } else {
                outputs.push(output);
            }
        }
    }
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
    let turn = Attempt { task: asking.run.raw(), attempt };
    let answer = match *ask {
        Ask::Admit {
            tag,
            branch,
            expected,
            commit,
            copy,
            goals,
            documents,
            documents_parent,
            claims,
            merge_base,
            finish_hook,
        } => {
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
                *copy,
                goals,
                documents,
                documents_parent,
                claims,
                (merge_base, finish_hook),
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
        Ask::WaitingPiece { number, offset } => {
            files::waiting_piece(&domain.push_claims, &domain.forge, turn, number, offset)
        }
        Ask::Received { numbers } => {
            let mut out = Queue::uncapped();
            let answer = files::received(&domain.push_claims, &mut domain.forge, turn, &numbers, &mut out);
            workspace_asked(domain, env, decision, asking, answer, &mut out);
            return;
        }
        Ask::Hand { name, size, sha256, offset, bytes } => {
            let mut out = Queue::uncapped();
            let assigned =
                domain.push_claims.hand(turn.task, attempt, domain.claimed_run(turn.task, attempt).is_some());
            let piece = super::forge::HandPiece { name, size, sha256, offset, bytes };
            let answer =
                files::hand(&mut domain.forge, &env.with(env.limits.forge), turn, context, assigned, piece, &mut out);
            workspace_asked(domain, env, decision, asking, answer, &mut out);
            return;
        }
        ask @ (Ask::Reds | Ask::Landed { .. } | Ask::CheckOfferWay { .. }) => {
            wire::answer(domain, context, attempt, ask)
        }
    };
    immediate(domain, asking, answer);
}

fn workspace_asked(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    asking: Asking,
    answer: Answer,
    out: &mut Queue<super::forge::Request>,
) {
    if out.is_empty() {
        immediate(domain, asking, answer);
    } else {
        forge_route::outputs(domain, env, decision, out);
        super::emit(
            decision,
            &env.limits,
            Delivery::Host(Box::new(HostDelivery::Asked { asking, answer, refused_at_fence: false })),
        );
    }
}

fn immediate(domain: &mut Domain, asking: Asking, answer: Answer) {
    let delivery = Delivery::Host(Box::new(HostDelivery::Asked { asking, answer, refused_at_fence: false }));
    let _sent = crate::domain::now(domain, crate::boundary::delivery_output(delivery));
}

pub(super) fn answered(
    domain: &mut Domain,
    Asking { channel, run, attempt, number }: Asking,
    answer: AskAnswer,
    refused_at_fence: bool,
) {
    if refused_at_fence {
        // Jig already made this terminal: rechecking ownership would discard
        // the refusal for the very reason it was sent.
        let down = jig_domain_link::LinkDown::Asked { run, attempt, number, answer };
        let _sent = crate::domain::now(domain, crate::boundary::delivery_output(Delivery::Link { channel, down }));
        return;
    }
    let hosting = host::Hosting::Asked { channel: host::Channel(channel), run, attempt, number, answer };
    domain.work.push(Work::Engine(jig_domain_core::Event::Hosting(hosting)));
}

#[cfg(test)]
mod tests;
