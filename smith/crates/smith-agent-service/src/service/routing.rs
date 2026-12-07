//! IO terminals and kernel submissions routed to their original owners.
//! The service retains owner and operation routes; this stage never interprets
//! domain outcomes. Contract: smith/docs/design/protocol/agent.md, sections 4–6.

use super::teardown::{Step, Teardown};
use super::{COMPONENT_TAG, Frame, Owner, Stages, USAGE_OWNER, face, program, teardown};
use skein_channel::LowerEvent as ChannelLowerEvent;
use skein_io::{self as io, kernel};
use skein_lib::{Id, Token, stream};
use smith_protocol_machine as machine;

pub(super) fn record_usage(service: &mut Stages, frame: Option<&Frame>, usage: io::Measured) {
    let (at, answer, close) = match service.teardown {
        Teardown::Closing { at, answer, close, step: Step::Usage } => (at, answer, close),
        Teardown::Live { .. } | Teardown::Answered { .. } | Teardown::Closing { .. } | Teardown::Closed { .. } => {
            unreachable!("one requested usage terminal")
        }
    };
    service.usage_unread = match usage {
        io::Measured::Read(_) => false,
        io::Measured::Unread => true,
    };
    let channel = match face::channel(frame) {
        Some(channel) => Some(channel.lost_facts()),
        None => None,
    };
    let events = service.events.as_mut().expect("only the event producer requests usage");
    let teardown = match events.answer_at() {
        Some(answer) => Some(service.io_env.now.saturating_since(answer)),
        None => None,
    };
    let origin = events.origin();
    let answered = match service.product_exit {
        Some(_) => events.answer_at().is_some(),
        None => answer.sent(),
    };
    events.sinks().ended(
        service.io_env.now,
        origin,
        &smith_protocol_events::sinks::Ended {
            exit: service.product_exit.unwrap_or(u8::from(!answer.sent())),
            answered,
            aborted: match close {
                teardown::Close::Graceful => false,
                teardown::Close::Aborted => true,
            },
            teardown,
            usage,
            channel,
        },
    );
    service.teardown = Teardown::Closing { at, answer, close, step: Step::Stream };
}

pub(super) fn route_io_event(service: &mut Stages, frame: Option<&mut Frame>, event: io::Event) {
    match &event {
        io::Event::Usage { owner, usage } if *owner == USAGE_OWNER => {
            record_usage(service, frame.as_deref(), *usage);
            return;
        }
        io::Event::Listening { .. }
        | io::Event::Accepted { .. }
        | io::Event::Connecting { .. }
        | io::Event::Connected { .. }
        | io::Event::Stream { .. }
        | io::Event::Output { .. }
        | io::Event::Spawned { .. }
        | io::Event::Exited { .. }
        | io::Event::ChildUsage { .. }
        | io::Event::Usage { .. }
        | io::Event::Resized
        | io::Event::Window { .. }
        | io::Event::Shutdown { .. }
        | io::Event::Failed { .. }
        | io::Event::Closed { .. } => {}
    }
    if let Some(events) = &mut service.events {
        match event.owner() {
            Some(owner) if events.owns(owner) => {
                events.sinks().up(service.io_env.now, event);
                return;
            }
            Some(_) | None => {}
        }
    }
    let event = match frame {
        Some(frame) => framed_event(service, frame, event),
        None => Some(event),
    };
    let Some(event) = event else { return };
    match event {
        io::Event::Resized | io::Event::Window { .. } => {}
        io::Event::Shutdown { .. } => teardown::shutdown(service),
        event @ (io::Event::Listening { .. }
        | io::Event::Accepted { .. }
        | io::Event::Connecting { .. }
        | io::Event::Connected { .. }
        | io::Event::Stream { .. }
        | io::Event::Output { .. }
        | io::Event::Spawned { .. }
        | io::Event::Exited { .. }
        | io::Event::ChildUsage { .. }
        | io::Event::Usage { .. }
        | io::Event::Failed { .. }
        | io::Event::Closed { .. }) => route_owned_io(service, event),
    }
}

pub(super) fn route_owned_io(service: &mut Stages, event: io::Event) {
    let Some(event) = program::pipe_event(service, event) else { return };
    let owner = event.owner().expect("only signal events lack owner");
    if service.pipe_routes.contains_key(&owner) {
        let closed = event.is_closed();
        service.machine.from_below(
            &service.machine_env,
            machine::BelowEvent::Pipe(event),
            &mut service.machine_events,
            &mut service.machine_below,
        );
        if closed {
            service.pipe_routes.remove(&owner);
        }
        return;
    }
    let id = Id::<Owner>::from_token(Token::new(owner.untagged()));
    let route = *service.owners.get(id).expect("IO event has a live component route");
    let closed = event.is_closed();
    match route {
        Owner::Llm(original) => {
            let event = event.with_owner(original);
            service.llm.from_below(&service.llm_env, event, &mut service.llm_events, &mut service.llm_below);
        }
        Owner::Program(original) => {
            let event = event.with_owner(original);
            program::io_event(service, event);
        }
        Owner::Machine(original) => {
            if let io::Event::Spawned { pipes, .. } = &event {
                for pipe in pipes {
                    service.pipe_routes.insert(*pipe, original).expect("bounded process pipes");
                }
            }
            let event = event.with_owner(original);
            service.machine.from_below(
                &service.machine_env,
                machine::BelowEvent::Process(event),
                &mut service.machine_events,
                &mut service.machine_below,
            );
        }
    }
    if closed {
        service.owners.retire(id);
    }
}

pub(super) fn component_owner(route: Token) -> Token {
    Token::tagged(COMPONENT_TAG, route.raw()).expect("component route fits namespace")
}

pub(super) fn io_down(service: &mut Stages, frame: Option<&mut Frame>) {
    if let Some(io) = face::io_mut(frame) {
        for _ in 0..service.limits.queue {
            if !io.takes() {
                break;
            }
            let Some(request) = service.io_requests.pop() else { break };
            io::down(io, &service.io_env, request, &mut service.io_submissions);
        }
    }
    for _ in 0..service.limits.queue {
        if !super::submissions_ready(service) {
            break;
        }
        let Some(submit) = service.io_submissions.pop() else { break };
        route_submission(service, submit);
    }
    for _ in 0..service.limits.queue {
        if !super::submissions_ready(service) {
            break;
        }
        let Some(submit) = service.file_submissions.pop() else { break };
        route_submission(service, submit);
    }
}

#[expect(clippy::wildcard_enum_match_arm, reason = "only the external ReadSignal retains a signal read")]
pub(super) fn route_submission(service: &mut Stages, submit: kernel::Submit) {
    service.submitted = service.submitted.checked_add(1).expect("one run does not exhaust submission count");
    service.in_flight = service.in_flight.checked_add(1).expect("bounded kernel operations");
    service.signal_reads = match &submit.kind {
        kernel::Op::ReadSignal { .. } => service.signal_reads.checked_add(1).expect("bounded signal reads"),
        _ => service.signal_reads,
    };
    service.submissions.push(submit);
}

// The transfer queue may still hold channel work not yet admitted by IO.
// Keep every other owner's request in order, then abort the pipe entities.
pub(super) fn abort_channel(service: &mut Stages) {
    for _ in 0..service.io_requests.len() {
        let request = service.io_requests.pop().expect("counted request");
        let for_channel = match &request {
            io::Request::Stream { stream, .. } | io::Request::Output { stream, .. } => {
                Some(*stream) == service.input || Some(*stream) == service.output
            }
            io::Request::Close { entity } | io::Request::CloseAfterFlush { entity } | io::Request::Abort { entity } => {
                Some(*entity) == service.input || Some(*entity) == service.output
            }
            io::Request::Listen { .. }
            | io::Request::Bind { .. }
            | io::Request::Reject { .. }
            | io::Request::Connect { .. }
            | io::Request::Spawn { .. }
            | io::Request::SpawnAlone { .. }
            | io::Request::SpawnMeasured { .. }
            | io::Request::Signal { .. }
            | io::Request::Window { .. }
            | io::Request::Usage { .. } => false,
        };
        if !for_channel {
            service.io_requests.push(request);
        }
    }
    for entity in [service.input, service.output].into_iter().flatten() {
        service.io_requests.push(io::Request::Abort { entity });
    }
}

fn framed_event(service: &mut Stages, frame: &mut Frame, event: io::Event) -> Option<io::Event> {
    match event {
        io::Event::Stream { owner, up } if Some(owner) == service.input => {
            frame.channel.from_below(
                ChannelLowerEvent::Read(up),
                &mut service.channel_events,
                &mut service.channel_below,
            );
        }
        io::Event::Output { owner, up } if Some(owner) == service.output => {
            frame.channel.from_below(
                ChannelLowerEvent::Write(up),
                &mut service.channel_events,
                &mut service.channel_below,
            );
        }
        io::Event::Stream { owner, up } if Some(owner) == service.output => match up {
            stream::Up::Failed(fault) => frame.channel.from_below(
                ChannelLowerEvent::WriteFailed(fault),
                &mut service.channel_events,
                &mut service.channel_below,
            ),
            stream::Up::Bytes(_) | stream::Up::Room | stream::Up::End => {}
        },
        io::Event::Shutdown { signal, from } => super::admission::signalled(service, signal, from),
        io::Event::Closed { owner } if Some(owner) == service.input => {
            service.input = None;
            frame.channel.from_below(
                ChannelLowerEvent::Read(stream::Up::End),
                &mut service.channel_events,
                &mut service.channel_below,
            );
        }
        io::Event::Closed { owner } if Some(owner) == service.output => service.output = None,
        io::Event::Closed { owner } if Some(owner) == service.signals => service.signals = None,
        event @ (io::Event::Listening { .. }
        | io::Event::Accepted { .. }
        | io::Event::Connecting { .. }
        | io::Event::Connected { .. }
        | io::Event::Stream { .. }
        | io::Event::Output { .. }
        | io::Event::Spawned { .. }
        | io::Event::Exited { .. }
        | io::Event::ChildUsage { .. }
        | io::Event::Usage { .. }
        | io::Event::Resized
        | io::Event::Window { .. }
        | io::Event::Failed { .. }
        | io::Event::Closed { .. }) => return Some(event),
    }
    None
}
