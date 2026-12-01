//! Route the engine's host port at the protocol edge (domain/root.md, 5).
use crate::{Domain, HostOutput, Limits, Output, Released};
use alloc::boxed::Box;
use jig_domain_core::tasks;
use jig_domain_core::{
    SettledAnswer,
    engine::host::{self, Channel, Down},
};
use jig_domain_link as link;
use skein_lib::{Env, Token};

pub(crate) fn delivery(domain: &Domain, env: &Env<Limits>, channel: Channel, down: Down) -> Output {
    if domain.conformance {
        return Output::Host { channel, output: HostOutput::Engine(Box::new(down)) };
    }
    let output = match down {
        Down::Link(down, _) => HostOutput::Link(down),
        Down::Assign(assignment) => match crate::assemble::encode_assignment(domain, env, &assignment) {
            Some(assignment) => HostOutput::Link(link::LinkDown::Assign { assignment }),
            None => {
                return Output::ToChild(Released::Unencodable {
                    channel,
                    run: Token::new(assignment.task),
                    attempt: Token::new(assignment.attempt),
                });
            }
        },
        Down::AssignJob(job) => {
            assert!(job.workspace.is_none(), "ops has no workspace planner");
            HostOutput::Link(link::LinkDown::AssignJob {
                job: link::JobAssignment {
                    run: Token::new(job.task),
                    attempt: Token::new(job.attempt),
                    kind: job.kind,
                    spec: job.spec,
                    deadline: job.deadline,
                    grants: job.grants,
                    workspace: None,
                },
            })
        }
        Down::Message { run, attempt, word } => HostOutput::Link(jig_protocol_charter::message(run, attempt, &word)),
        Down::Relayed { run, attempt, call, answer, .. } => {
            let answer = match answer {
                Some(call) => match call.answer {
                    SettledAnswer::Host { error, body } => link::Relayed::Answer { error, text: body },
                    SettledAnswer::Delivery { .. } => unreachable!("ops has no delivery tool"),
                },
                None => link::Relayed::Busy,
            };
            HostOutput::Link(link::LinkDown::Relayed { run, attempt, call, answer })
        }
        Down::TurnBusy { run, attempt, turn } => HostOutput::TurnBusy { run, attempt, turn },
        Down::PartBusy { run, attempt, part } => HostOutput::PartBusy { run, attempt, part },
        Down::Refuse { hello } => HostOutput::Refuse { hello },
    };
    Output::Host { channel, output }
}

pub(crate) fn invalid_assignment(channel: Channel, run: Token, attempt: Token) -> jig_domain_core::Event {
    jig_domain_core::Event::Host(
        channel,
        host::In::Ended(Box::new(host::Ended {
            run,
            attempt,
            answer: host::Answer::Run(Box::new(link::RunAnswer {
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent: 0,
                // No charter was rendered and there is no outcome to decode.
                ending: link::Ending::Ended { outcome: Box::new([]), work: link::Work { left: None, saved: None } },
            })),
            end: Some(tasks::End::Failed(tasks::Class::Invalid)),
            saved: None,
            invalid_saved: false,
            invalid: false,
            part: None,
        })),
    )
}
