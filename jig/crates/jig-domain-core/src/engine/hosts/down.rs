//! Consume host continuations and translate the outputs marked by the core.

use super::{Link, Payload, payload, relay_answer};
use crate::{
    Event, Held, LinkNow, Now, PayloadRefusal, Request, SettledAnswer, SettledCall,
    engine::{
        Out, Peer,
        host::{Channel, Down},
    },
};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use skein_lib::{Queue, Token};

/// Translate connected host outputs and hold each fleet callback until release.
#[expect(clippy::too_many_lines, reason = "one exhaustive dispatcher routes held host notices and callbacks")]
pub(in crate::engine) fn held(link: &mut Link, value: Box<Held>, out: &mut Queue<Out>) {
    let (channel, down) = match *value {
        Held::ReadUsage { channel, read, source } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::ReadUsage { read, source }))
        }
        Held::ReadList { channel, read, endpoint, grant } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::ReadList { read, endpoint, grant }))
        }
        Held::Sources { channel, sources } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::Sources { sources }))
        }
        Held::PauseWorker { channel, mode } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::Pause { mode }))
        }
        Held::CheckSource { channel, name } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::Check { name }))
        }
        Held::SignOutSource { channel, name } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::SignOut { name }))
        }
        Held::Acknowledge { channel, run, attempt } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::Acknowledge { run, attempt }))
        }
        Held::AcknowledgePart { channel, run, attempt, part } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::PartKept { run, attempt, part }))
        }
        Held::AcknowledgeTurn { channel, run, attempt, turn } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::TurnKept { run, attempt, turn }))
        }
        Held::Cancel { channel, run, attempt } if link.connected(channel) => {
            (channel, Down::Link(wire::LinkDown::Cancel { run, attempt }))
        }
        Held::Grant { channel, run, attempt, grant } if link.connected(channel) => {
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
        Held::Inbound { channel, run, attempt, message } => {
            let Some(Payload::InboxWord(word)) = link.take(message.words) else {
                unreachable!("retained inbox word");
            };
            (channel, Down::Message { run, attempt, word })
        }
        Held::Relay { task, attempt, word, .. } => {
            let name = Token::new(word.number);
            let body = link.retain(Payload::InboxWord(word));
            link.hold(
                fleet::Event::Inbound {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    message: fleet::Message { name, sender: body, words: body },
                },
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
        | Held::NotesDeleted { .. }
        | Held::ReadUsage { .. }
        | Held::ReadList { .. }
        | Held::Sources { .. }
        | Held::PauseWorker { .. }
        | Held::CheckSource { .. }
        | Held::SignOutSource { .. }
        | Held::Acknowledge { .. }
        | Held::AcknowledgePart { .. }
        | Held::AcknowledgeTurn { .. }
        | Held::Cancel { .. }
        | Held::Grant { .. } => {
            out.push(Out::Core(Request::Held(value)));
            return;
        }
    };
    out.push(Out::Held(Peer::Host(Channel(channel), down)));
}

pub(in crate::engine) fn now(link: &mut Link, value: Box<Now>, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    match *value {
        Now::Link(value) => handout(link, value, pending, out),
        Now::PartBusy { key } => pending.push(Event::Fleet(fleet::Event::PartBusy {
            run: Token::new(key.task),
            attempt: Token::new(key.attempt),
            part: key.number,
        })),
        Now::CallBusy { to } => pending.push(Event::Fleet(relay_answer(link, to, None))),
        Now::RelayBusy { channel, run, attempt, call } => {
            link.host_calls.remove(&call);
            out.push(Out::Now(Peer::Host(Channel(channel), Down::Relayed { run, attempt, call, answer: None })));
        }
        Now::DropCall { call } => {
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
        }
        Now::Undelivered { message, .. } => {
            drop(link.take(message.words));
        }
        Now::DropAssignment { task } => {
            link.runs.remove(&task);
            link.jobs.remove(&task);
            out.push(Out::Core(Request::Now(value)));
        }
        Now::RecipesMoved { .. }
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
        Payload::Part(_) | Payload::Turn { .. } | Payload::Answer(_) | Payload::InboxWord(_) => {
            unreachable!("relay answer family")
        }
    };
    Down::Relayed { run, attempt, call, answer }
}

fn handout(link: &mut Link, value: LinkNow, pending: &mut Queue<Event>, out: &mut Queue<Out>) {
    let event = match value {
        LinkNow::Asked { channel, run, attempt, number, answer } => {
            if link.connected(channel) {
                let down = Down::Link(wire::LinkDown::Asked { run, attempt, number, answer });
                out.push(Out::Now(Peer::Host(Channel(channel), down)));
            }
            return;
        }
        LinkNow::Relayed { channel, run, attempt, call, answer } => {
            out.push(Out::Now(Peer::Host(Channel(channel), relayed(link, run, attempt, call, answer))));
            return;
        }
        LinkNow::DropPayload { payload } => {
            if let Some(Payload::Answer(answer)) = link.take(payload) {
                link.drop_receipt(answer.channel, payload, out);
            }
            return;
        }
        LinkNow::PartPayload { run, attempt, part, body } => {
            let Some(Payload::Part(record)) = link.take(body) else { unreachable!("admitted part payload") };
            assert_eq!(
                record.key,
                crate::PartKey { task: run.raw(), attempt: attempt.raw(), number: part },
                "fenced part identity"
            );
            Event::PartPayload { record }
        }
        LinkNow::TurnPayload { run, attempt, turn, body } => {
            let Some(Payload::Turn { cumulative, read, refused, .. }) = link.payloads.get_mut(&body) else {
                unreachable!("fleet retained the turn body");
            };
            let refused = core::mem::replace(refused, Box::new([]));
            Event::TurnPayload { run, attempt, turn, body, cumulative: *cumulative, read: *read, refused }
        }
        LinkNow::AcceptedTurn { payload, task, attempt, turn, accepted } => {
            let Some(Payload::Turn { cumulative, read, transcript, opens_window, .. }) = link.take(payload) else {
                unreachable!("accepted turn body");
            };
            Event::AcceptedTurn { task, attempt, turn, accepted, opens_window, cumulative, read, transcript }
        }
        LinkNow::RefusedPayload { request, problem } => {
            let payload = match link.take(request) {
                Some(Payload::Turn { task, attempt, turn, .. }) => Some(PayloadRefusal::Turn { task, attempt, turn }),
                Some(Payload::Answer(answer)) => {
                    link.drop_receipt(answer.channel, request, out);
                    Some(PayloadRefusal::Answer { task: answer.task, attempt: answer.attempt })
                }
                Some(Payload::Busy | Payload::Part(_) | Payload::InboxWord(_) | Payload::SettledCall(_)) => {
                    unreachable!("turn or terminal")
                }
                None => {
                    out.push(Out::Core(Request::Now(Box::new(Now::Link(LinkNow::RefusedPayload {
                        request,
                        problem,
                    })))));
                    return;
                }
            };
            Event::RefusedPayload { request, problem, payload }
        }
        LinkNow::AnswerPayload { run, attempt, payload, worker, window } => {
            if let Some((channel, down)) = payload::read(link, run, attempt, payload, worker, window) {
                out.push(Out::Now(Peer::Host(channel, down)));
            }
            return;
        }
    };
    pending.push(event);
}
