//! Take up application asks after the fleet fences them (jig/docs/design/domain/engine/decoding.md, 4).
//! Documents push outcomes arrive here (temper/docs/design/domain/documents/README.md, 4, *Settled*).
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
        Ask::Admit { tag, branch, expected, commit, copy, goals, documents, documents_parent } => {
            forge_route::push_admission::ask(
                domain,
                env,
                decision,
                asking,
                tag,
                &branch,
                expected,
                commit,
                copy,
                goals,
                documents,
                documents_parent,
            );
            return;
        }
        Ask::Documents(outcome) => {
            forge_route::push_admission::told_documents(domain, env, decision, asking, outcome);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Request, WorkerRequest};
    use skein_lib::Queue;
    use temper_engine_domain_forge::CopyLanding;

    #[test]
    fn a_documents_end_without_a_push_answers_without_a_decision() {
        const ASKING: Asking = Asking { channel: Token::new(7), run: Token::new(1), attempt: Token::new(1), number: 1 };
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let owner = domain.fresh_part();
        domain.staged_asks.insert(owner, Box::new(Ask::Documents(CopyLanding::Landed { commit: [5; 32] }))).unwrap();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        take_up(&mut domain, &env, &mut decision, owner, ASKING);

        let mut out = Queue::uncapped();
        assert!(crate::domain::close(&mut domain, &env, decision, &mut out), "the answer makes no decision");
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Asked {
                asking: ASKING,
                answer: Answer::Unadmitted { words: b"no documents push awaits its end".as_slice().into() },
            })))))
        );
        assert!(out.is_empty());
    }
}
