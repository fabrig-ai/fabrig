//! Consume host continuations and translate the outputs marked by the core.

use super::{Link, Payload, payload, relay_answer};
use crate::{
    Event, Held, Now, PayloadRefusal, Request, SettledAnswer, SettledCall,
    engine::{
        Out, Peer,
        host::{Channel, Down},
    },
    host_work::HostWork,
};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use skein_lib::{Queue, Token};

/// Translate host outputs and hold each fleet callback until release.
#[expect(clippy::too_many_lines, reason = "one exhaustive dispatcher routes held host notices and callbacks")]
pub(in crate::engine) fn held(link: &mut Link, value: Box<Held>, out: &mut Queue<Out>) {
    // Held notices can outlive their link; the protocol drops them for a closed link.
    let (channel, down) = match *value {
        Held::ReadUsage { channel, read, source } => (channel, Down::Link(wire::LinkDown::ReadUsage { read, source })),
        Held::ReadList { channel, read, endpoint, grant } => {
            (channel, Down::Link(wire::LinkDown::ReadList { read, endpoint, grant }))
        }
        Held::Sources { channel, sources } => (channel, Down::Link(wire::LinkDown::Sources { sources })),
        Held::PauseWorker { channel, mode } => (channel, Down::Link(wire::LinkDown::Pause { mode })),
        Held::CheckSource { channel, name } => (channel, Down::Link(wire::LinkDown::Check { name })),
        Held::SignOutSource { channel, name } => (channel, Down::Link(wire::LinkDown::SignOut { name })),
        Held::Acknowledge { channel, run, attempt } => {
            (channel, Down::Link(wire::LinkDown::Acknowledge { run, attempt }))
        }
        Held::AcknowledgePart { channel, run, attempt, part } => {
            (channel, Down::Link(wire::LinkDown::PartKept { run, attempt, part }))
        }
        Held::AcknowledgeTurn { channel, run, attempt, turn } => {
            (channel, Down::Link(wire::LinkDown::TurnKept { run, attempt, turn }))
        }
        Held::Cancel { channel, run, attempt } => (channel, Down::Link(wire::LinkDown::Cancel { run, attempt })),
        Held::Grant { channel, run, attempt, grant } => {
            (channel, Down::Link(wire::LinkDown::Grant { run, attempt, grant }))
        }

        Held::Assign { channel, run, attempt, .. } => {
            let down = if let Some(job) = link.jobs.get(&run.raw()) {
                assert_eq!(job.attempt, attempt.raw(), "current job assignment fence");
                Down::AssignJob(job.clone())
            } else {
                let assignment = link.runs.remove(&run.raw()).expect("placed claim has an assembled assignment");
                assert_eq!(assignment.attempt, attempt.raw(), "current run assignment fence");
                Down::Assign(assignment)
            };
            (channel, down)
        }
        Held::Relayed { channel, run, attempt, call, answer } => (channel, relayed(link, run, attempt, call, answer)),
        Held::Inbound { channel, run, attempt, message } => (channel, Down::Message { run, attempt, word: message }),
        Held::Relay { task, attempt, word, .. } => {
            let bytes = skein_lib::length::len_u64(word.words.len());
            link.hold_counted(
                fleet::Event::Inbound { run: Token::new(task), attempt: Token::new(attempt), message: word },
                bytes,
                out,
            );
            return;
        }
        Held::TaskTerminalAcknowledged { task, attempt } => {
            if let Some(job) = link.jobs.get(&task)
                && job.attempt == attempt
            {
                link.jobs.remove(&task);
            }
            link.hold(fleet::Event::Acknowledge { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        Held::TaskTurnKept { task, attempt, turn } => {
            link.hold(fleet::Event::TurnKept { run: Token::new(task), attempt: Token::new(attempt), turn }, out);
            return;
        }
        Held::TaskPartKept { key } => {
            link.hold(
                fleet::Event::PartKept {
                    run: Token::new(key.task),
                    attempt: Token::new(key.attempt),
                    part: key.number,
                },
                out,
            );
            return;
        }
        Held::StopRun { task, attempt } => {
            link.hold(fleet::Event::Cancel { run: Token::new(task), attempt: Token::new(attempt) }, out);
            return;
        }
        Held::PartBusy { channel, run, attempt, part } => (channel, Down::PartBusy { run, attempt, part }),
        Held::TurnBusy { channel, run, attempt, turn } => (channel, Down::TurnBusy { run, attempt, turn }),
        Held::Refuse { channel, hello } => {
            link.disconnect(channel, out);
            (channel, Down::Refuse { hello })
        }
        Held::Acted { .. }
        | Held::Connector(..)
        | Held::Drained
        | Held::Restarting { .. }
        | Held::ApplicationDelivery { .. }
        | Held::ApplicationWatchEnded { .. }
        | Held::Store(_)
        | Held::Read { .. }
        | Held::PublicRead { .. }
        | Held::PublicWait { .. }
        | Held::Applied { .. }
        | Held::CarriedUnused { .. }
        | Held::Delivery { .. }
        | Held::WatchEnded { .. }
        | Held::SettledCall { .. }
        | Held::Claimed(_)
        | Held::SourceSignedOut { .. }
        | Held::PeopleReply { .. }
        | Held::CallAnswer { .. }
        | Held::NeedArrived { .. }
        | Held::Result { .. }
        | Held::NotesWritten { .. }
        | Held::NotesDeleted { .. } => {
            out.push(Out::Core(Request::Held(value)));
            return;
        }
    };
    out.push(Out::Held(Peer::Host(Channel(channel), down)));
}

pub(in crate::engine) fn now(link: &mut Link, value: Box<Now>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    match *value {
        Now::Host(pending_work) => work(link, pending_work, pending, out),
        Now::PartBusy { key } => pending.push(Event::Fleet(fleet::Event::PartBusy {
            run: Token::new(key.task),
            attempt: Token::new(key.attempt),
            part: key.number,
        })),
        Now::DropAssignment { task } => {
            link.runs.remove(&task);
            link.jobs.remove(&task);
            out.push(Out::Core(Request::Now(value)));
        }
        Now::RequestRefused { .. }
        | Now::RecipesMoved { .. }
        | Now::ProjectChartersRefused { .. }
        | Now::Ask { .. }
        | Now::TaskRead { .. }
        | Now::SettingsAnswer { .. }
        | Now::PersonAnswer { .. }
        | Now::ProposalRead { .. }
        | Now::EffectAnswer { .. }
        | Now::SettledCallRefused { .. }
        | Now::Call { .. }
        | Now::SignInRefused { .. }
        | Now::WatchRefused { .. }
        | Now::NoteBusy { .. }
        | Now::Account(_)
        | Now::RunText { .. }
        | Now::NotesIndexed { .. }
        | Now::NotesRecalled { .. }
        | Now::NotesRefused { .. }
        | Now::BriefFailed { .. }
        | Now::RestoreRefused => out.push(Out::Core(Request::Now(value))),
    }
}

fn relayed(link: &mut Link, run: Token, attempt: Token, call: Box<[u8]>, answer: Token) -> Down {
    link.host_calls.remove(&call);
    let answer = match link.take(answer).expect("retained relay answer") {
        Payload::Busy => None,
        Payload::SettledCall(call) => Some(call),
        Payload::Answer(_) => {
            unreachable!("relay answer family")
        }
    };
    Down::Relayed { run, attempt, call, answer }
}

fn work(link: &mut Link, value: HostWork, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    let event = match value {
        HostWork::CallBusy { to } => Event::Fleet(relay_answer(link, to, None)),
        HostWork::RelayBusy { channel, run, attempt, call } => {
            link.host_calls.remove(&call);
            out.push(Out::Now(Peer::Host(Channel(channel), Down::Relayed { run, attempt, call, answer: None })));
            return;
        }
        HostWork::DropCall { call } => {
            if let Some(binding) = link.host_calls.remove(&call.name) {
                out.push(Out::Now(Peer::Host(
                    Channel(binding.channel),
                    Down::Relayed {
                        run: binding.run,
                        attempt: binding.attempt,
                        call: call.name,
                        answer: Some(SettledCall {
                            serial: 0,
                            tool: call.tool,
                            answer: SettledAnswer::Host {
                                error: true,
                                body: skein_lib::bytes::copy_of(b"unavailable"),
                            },
                        }),
                    },
                )));
            }
            return;
        }
        HostWork::Send { channel, down } => {
            if link.connected(channel) {
                out.push(Out::Now(Peer::Host(Channel(channel), Down::Link(down))));
            }
            return;
        }
        HostWork::Relayed { channel, run, attempt, call, answer } => {
            out.push(Out::Now(Peer::Host(Channel(channel), relayed(link, run, attempt, call, answer))));
            return;
        }
        HostWork::DropPayload { payload } => {
            if let Some(Payload::Answer(answer)) = link.take(payload) {
                link.drop_receipt(answer.channel, payload, out);
            }
            return;
        }
        HostWork::RefusedPayload { request, problem } => {
            let payload = match link.take(request) {
                Some(Payload::Answer(answer)) => {
                    link.drop_receipt(answer.channel, request, out);
                    Some(PayloadRefusal::Answer { task: answer.task, attempt: answer.attempt })
                }
                Some(Payload::Busy | Payload::SettledCall(_)) => {
                    unreachable!("host terminal")
                }
                None => {
                    out.push(Out::Core(Request::Now(Box::new(Now::RequestRefused { request, problem }))));
                    return;
                }
            };
            Event::RefusedPayload { request, problem, payload }
        }
        HostWork::AnswerPayload { run, attempt, payload, worker, window } => {
            if let Some((channel, down)) = payload::read(link, run, attempt, payload, worker, window) {
                out.push(Out::Now(Peer::Host(channel, down)));
            }
            return;
        }
    };
    pending.push(event);
}
