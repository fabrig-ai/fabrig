//! Route the engine's host port at the protocol edge (domain/root.md, 5).
use crate::domain::{Work, now};
use crate::{Domain, HostOutput, Limits, Output, Released};
use alloc::boxed::Box;
use jig_domain_core::{
    SettledAnswer,
    engine::{
        In,
        host::{self, Channel, Down, Ending},
    },
};
use jig_domain_link as link;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, Token};

pub(crate) fn delivery(domain: &Domain, env: &Env<Limits>, channel: Channel, down: Down) -> Output {
    let output = match down {
        Down::Link(down) => HostOutput::Link(down),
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
        Down::Relayed { run, attempt, call, answer } => {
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
        Down::Answer { .. } => unreachable!("the root reads an answer in its decision"),
        Down::Dropped { .. } => unreachable!("this root does not keep answer parts"),
    };
    Output::Host { channel, output }
}

pub(crate) fn invalid_assignment(channel: Channel, run: Token, attempt: Token) -> In {
    In::Host(
        channel,
        host::In::Up(link::LinkUp::Answer {
            run,
            attempt,
            answer: link::RunAnswer {
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent: 0,
                // Close the committed attempt on its answer path. With no charter
                // rendered there is no result to decode; its reading is invalid.
                ending: link::Ending::Ended { outcome: Box::new([]), work: link::Work { left: None, saved: None } },
            },
        }),
    )
}

pub(crate) fn answer(
    domain: &mut Domain,
    channel: Channel,
    payload: Token,
    ending: Ending,
    end: Option<tasks::End>,
    work: &mut Queue<Work>,
) {
    let Some(end) = end else {
        let Ending::Run(ending) = ending else { unreachable!("the engine reads job endings") };
        let link::Ending::Ended { outcome, .. } = *ending else {
            unreachable!("only a finished run needs a protocol reading");
        };
        now(domain, Output::ReadResult { channel, payload, outcome });
        return;
    };
    work.push(Work::Engine(In::Host(channel, host::In::Answer { payload, end, saved: None, invalid_saved: false })));
}
