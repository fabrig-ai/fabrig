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
        Ask::Documents(outcome) => {
            forge_route::push_admission::told_documents(domain, env, decision, asking, outcome);
            return;
        }
        Ask::Results(results) => {
            forge_route::reds::check_results(domain, env, decision, context, attempt, results);
            Answer::Kept
        }
        ask @ (Ask::Reds | Ask::Landed { .. }) => wire::answer(domain, context, attempt, ask),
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
    fn a_stale_documents_end_is_refused_before_forge_take_up() {
        use crate::tests::guides::{ATTEMPT, CHANNEL, claimed_in};
        use crate::{Event, WorkerInput};
        let (mut domain, env, task) = claimed_in(jig_domain_link::Phase::Active);
        jig_domain_core::test_access::core_mut(&mut domain.engine).counters =
            jig_domain_core::Counters::new(domain.deployment());
        let asking = Asking { channel: CHANNEL, run: Token::new(task), attempt: Token::new(ATTEMPT + 1), number: 1 };
        let end = Ask::Documents(CopyLanding::Landed { commit: [5; 32] });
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
        domain.host_calls.stage_ask(owner, Box::new(Ask::Documents(CopyLanding::Landed { commit: [5; 32] }))).unwrap();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        take_up(&mut domain, &env, &mut decision, owner, asking, &context, None);

        let mut out = Queue::uncapped();
        assert!(crate::domain::close(&mut domain, &env, decision, &mut out), "the answer makes no decision");
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::Worker(WorkerRequest::Deliver(Delivery::Host(Box::new(HostDelivery::Asked {
                asking,
                answer: Answer::Unadmitted { words: b"no documents push awaits its end".as_slice().into() },
            })))))
        );
        assert!(out.is_empty());
    }
}
