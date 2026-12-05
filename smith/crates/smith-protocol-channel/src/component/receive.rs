//! Agent-side receive transitions (smith/docs/design/protocol/channel.md, sections 2–5 and 7).
use super::cancellation::Cancellation;
use super::state::{Active, State};
use super::turns::Turns;
use super::{CallRoute, Component, invalid_answer};
use crate::{Error, Heard, calls, generated::channel};
use alloc::boxed::Box;
use core::mem;
use skein_channel::{Closed, Event, Lower, Request, Role};
use skein_lib::{Queue, Reader, Time, Token};
use smith_channel::Record;
use smith_channel::kind;
use smith_domain::run;
use smith_domain_session::record;
use smith_protocol_translate::{
    decode_charter, decode_resume_part, decode_resume_transcript, invalid_start, saved_delivery, start_context,
};

struct Broken;

impl Component {
    pub(super) fn follow(&mut self, below: &mut Queue<Lower>) {
        self.state.follow(&mut self.machine, &mut self.events, below);
    }

    pub(super) fn drain(&mut self, to_service: &mut Queue<Heard>, below: &mut Queue<Lower>) {
        // Eight child transitions bound opening/terms, one demanded record or
        // refusal, and the resulting output and close notifications.
        for _ in 0_u8..8_u8 {
            let Some(event) = self.events.pop() else { break };
            match event {
                Event::Opening { credential } => {
                    if credential.is_empty() {
                        self.machine.down(Request::Accept, &mut self.events, below);
                    } else {
                        self.machine.down(
                            Request::Refuse {
                                reason: smith_channel::reason::UNAUTHORIZED,
                                text: Box::from(*b"credential on pipe"),
                            },
                            &mut self.events,
                            below,
                        );
                    }
                }
                Event::Ready { terms } => match smith_channel::peer_terms_gap(&self.schema, Role::Responder, &terms) {
                    Some(kind) => self.machine.down(
                        Request::Refuse { reason: smith_channel::reason::LIMITS, text: kind::text(kind) },
                        &mut self.events,
                        below,
                    ),
                    None => {
                        let state = mem::replace(&mut self.state, State::Refused);
                        self.state = match state {
                            State::Opening => State::Opened,
                            State::Opened
                            | State::Started(_)
                            | State::Admitted(_)
                            | State::Answered(_)
                            | State::Refused => unreachable!("the channel becomes ready once"),
                        };
                        to_service.push(Heard::Opened { version: self.schema.version });
                        self.follow(below);
                    }
                },
                Event::Body { kind, body } => {
                    let state = mem::replace(&mut self.state, State::Refused);
                    self.state = match self.receive(state, kind, &body, to_service, below) {
                        Ok(state) => state,
                        Err(Broken) => {
                            self.refuse_rules(below);
                            State::Refused
                        }
                    };
                    self.follow(below);
                }
                Event::Closed { why, .. } => self.ending.end(why, to_service),
                Event::Ended => self.ending.end(Closed::Stream, to_service),
                Event::Unsent { token, why: _ } => self.unsent(token, to_service),
                Event::OutputFailed => to_service.push(Heard::WriteFailed),
                Event::Drained => self.drained = true,
                Event::Ping | Event::Unsupported { .. } | Event::Refused { .. } | Event::Sent { .. } => {}
            }
        }
    }

    fn receive(
        &mut self,
        state: State,
        kind: u16,
        body: &[u8],
        to_service: &mut Queue<Heard>,
        below: &mut Queue<Lower>,
    ) -> Result<State, Broken> {
        match state {
            State::Opening | State::Refused => Err(Broken),
            State::Opened => {
                if kind != kind::START {
                    return Err(Broken);
                }
                self.start(body, to_service, below)
            }
            State::Started(mut active) => {
                match kind {
                    kind::MESSAGE => self.message(body, to_service)?,
                    kind::RENEWALS => self.renewals(body, to_service)?,
                    kind::CANCEL => cancel(&mut active.cancellation, body, &self.bodies, to_service)?,
                    kind::DRAIN => drain(&mut active.cancellation, active.tell_parts, body, &self.bodies, to_service)?,
                    _ => return Err(Broken),
                }
                Ok(State::Started(active))
            }
            State::Admitted(mut active) => {
                match kind {
                    kind::MESSAGE => self.message(body, to_service)?,
                    kind::RENEWALS => self.renewals(body, to_service)?,
                    kind::HOST_ANSWER => self.host_answer(body, to_service)?,
                    kind::PART_KEPT => part_kept(&mut active.turns, body, &self.bodies, to_service)?,
                    kind::ACKNOWLEDGE => acknowledge(&mut active.turns, body, &self.bodies, to_service)?,
                    kind::GRANT_REFRESH => self.refresh(body, to_service)?,
                    kind::CANCEL => cancel(&mut active.cancellation, body, &self.bodies, to_service)?,
                    kind::DRAIN => drain(&mut active.cancellation, active.tell_parts, body, &self.bodies, to_service)?,
                    _ => return Err(Broken),
                }
                Ok(State::Admitted(active))
            }
            State::Answered(mut turns) => {
                match kind {
                    kind::ACKNOWLEDGE => acknowledge(&mut turns, body, &self.bodies, to_service)?,
                    kind::PART_KEPT => part_kept(&mut turns, body, &self.bodies, to_service)?,
                    _ => return Err(Broken),
                }
                Ok(State::Answered(turns))
            }
        }
    }

    fn start(&mut self, body: &[u8], to_service: &mut Queue<Heard>, below: &mut Queue<Lower>) -> Result<State, Broken> {
        let start = smith_channel::Start::decode(&self.bodies, &mut Reader::new(body)).or(Err(Broken))?;
        let charter = match decode_charter(start.charter.as_ref(), &self.charter, &self.endpoints) {
            Ok(charter) => charter,
            Err(invalid) => {
                let reason = invalid_start(invalid, &self.bodies).or(Err(Broken))?;
                let frame = invalid_answer(&self.bodies, reason).ok_or(Broken)?;
                self.machine.down(Request::Send { token: Token::new(0), frame }, &mut self.events, below);
                self.machine.down(Request::Finish, &mut self.events, below);
                return Ok(State::Refused);
            }
        };
        let (transcript, transcript_bytes) = match decode_resume_transcript(
            start.transcript.as_ref(),
            self.resume_turns,
            self.search_hits,
            &self.transcript,
            &self.endpoints,
        ) {
            Ok(resume) => resume,
            Err(reason) => {
                self.transcript_refused(reason, below).or(Err(Broken))?;
                return Ok(State::Refused);
            }
        };
        let count = match &transcript {
            Some(transcript) => u32::try_from(transcript.turns.len()).unwrap_or(u32::MAX),
            None => 0,
        };
        let parts = self.resumed_parts(&start.parts, count, transcript_bytes).unwrap_or_default();
        self.stash_initial_grants(&start).or(Err(Broken))?;
        let mut start = start_context(start, charter, transcript).or(Err(Broken))?;
        start.parts = parts;
        start.window.turns = start.window.turns.min(self.turn_capacity);
        let active = Active {
            turns: Turns::new(start.window, self.turn_capacity),
            live: start.live.clone(),
            tell_parts: start.tell_parts,
            answered_turn: false,
            cancellation: Cancellation::Waiting,
            long_open: 0,
        };
        to_service.push(Heard::Start { start: Box::new(start) });
        Ok(State::Started(active))
    }

    fn resumed_parts(&self, piece: &[u8], turns: u32, transcript_bytes: usize) -> Option<Box<[record::Resumed]>> {
        let room = self.resume_turns.checked_sub(turns)?;
        // Start checked both raw pieces, and KeptPart checks each raw body.
        // Their shared resume budget is charged for the working copies.
        let mut bytes = usize::try_from(self.bodies.start_transcript).ok()?.checked_sub(transcript_bytes)?;
        let mut reader = Reader::new(piece);
        let mut parts = skein_lib::List::with_capacity(room);
        for _ in 0..room {
            if reader.is_empty() {
                break;
            }
            let length = reader.u32()?;
            let mut body = Reader::new(reader.bytes(length)?);
            let part = smith_channel::KeptPart::decode(&self.bodies, &mut body).ok()?;
            if !body.is_empty() {
                return None;
            }
            let header = usize::try_from(length).ok()?.checked_sub(part.body.len())?.checked_add(4)?;
            let (body, ordinary_bytes) = decode_resume_part(&part.body, &self.transcript, &self.endpoints).ok()?;
            bytes = bytes.checked_sub(header.checked_add(ordinary_bytes)?)?;
            let kind = channel::part_kind_to_domain(part.kind);
            parts
                .push(record::Resumed {
                    activation: part.activation,
                    turn: part.turn,
                    part: record::Part { thread: part.thread, call: part.call, kind, body },
                })
                .ok()?;
        }
        if !reader.is_empty() {
            return None;
        }
        Some(parts.into_boxed())
    }

    fn renewals(&self, body: &[u8], to_service: &mut Queue<Heard>) -> Result<(), Broken> {
        let record = smith_channel::Renewals::decode(&self.bodies, &mut Reader::new(body)).or(Err(Broken))?;
        to_service.push(Heard::Event { event: Box::new(smith_domain::Event::Renewals { held: record.held }) });
        Ok(())
    }

    fn message(&self, body: &[u8], to_service: &mut Queue<Heard>) -> Result<(), Broken> {
        let record = smith_channel::Message::decode(&self.bodies, &mut Reader::new(body)).or(Err(Broken))?;
        let message = channel::message_to_domain(record);
        to_service.push(Heard::Message {
            finish_requested: message.finish_requested,
            name: message.name,
            label: message.label,
            text: message.text,
        });
        Ok(())
    }

    fn host_answer(&mut self, body: &[u8], to_service: &mut Queue<Heard>) -> Result<(), Broken> {
        let answer = smith_channel::HostAnswer::decode(&self.bodies, &mut Reader::new(body)).or(Err(Broken))?;
        let key = channel::call_name_to_domain(answer.name);
        match *self.calls.get(&key).ok_or(Broken)? {
            CallRoute::Host { relay, model, .. } => {
                let reply = calls::host_reply(answer.reply, model, &self.endpoints).ok_or(Broken)?;
                self.remove_call(&key);
                to_service.push(Heard::Event { event: Box::new(smith_domain::Event::HostReturned { relay, reply }) });
            }
            CallRoute::Delivery { owner, send: _ } => match answer.reply {
                smith_channel::Reply::Delivery(delivery) => {
                    let delivery = saved_delivery(delivery.value).or(Err(Broken))?;
                    self.remove_call(&key);
                    to_service
                        .push(Heard::Event { event: Box::new(smith_domain::Event::Delivered { owner, delivery }) });
                }
                smith_channel::Reply::Host(_)
                | smith_channel::Reply::Model(_)
                | smith_channel::Reply::Busy
                | smith_channel::Reply::Unavailable
                | smith_channel::Reply::Withdrawn
                | smith_channel::Reply::Unsent
                | smith_channel::Reply::TooLarge => return Err(Broken),
            },
        }
        Ok(())
    }

    fn refresh(&mut self, body: &[u8], to_service: &mut Queue<Heard>) -> Result<(), Broken> {
        let refresh = smith_channel::GrantRefresh::decode(&self.bodies, &mut Reader::new(body)).or(Err(Broken))?;
        let grant = &refresh.grant;
        if self.credentials.value(grant.account, grant.generation).is_some() {
            to_service.push(Heard::Event {
                event: Box::new(smith_domain::Event::Grant { grant: smith_protocol_translate::refreshed_grant(grant) }),
            });
            return Ok(());
        }
        let value = crate::GrantValue::from_wire(&grant.value).or(Err(Broken))?;
        self.credentials.keep(grant.account, grant.generation, value).or(Err(Broken))?;
        to_service.push(Heard::Grant { grant: smith_protocol_translate::refreshed_grant(grant) });
        Ok(())
    }

    pub(super) fn lost_call(&mut self, to_service: &mut Queue<Heard>) {
        if !self.ended() || to_service.room() == 0 {
            return;
        }
        let send = match self.calls.iter().next() {
            Some((_, CallRoute::Host { send, .. } | CallRoute::Delivery { send, .. })) => *send,
            None => return,
        };
        self.unsent(send, to_service);
    }
    fn unsent(&mut self, token: Token, to_service: &mut Queue<Heard>) {
        let mut found = None;
        for (key, route) in &self.calls {
            let send = match route {
                CallRoute::Host { send, .. } | CallRoute::Delivery { send, .. } => *send,
            };
            if send == token {
                found = Some(*key);
            }
        }
        if let Some(key) = found {
            match self.remove_call(&key) {
                Some(CallRoute::Host { relay, .. }) => to_service.push(Heard::Event {
                    event: Box::new(smith_domain::Event::HostReturned {
                        relay,
                        reply: run::HostReply::Unanswered(run::Unanswered::Lost),
                    }),
                }),
                Some(CallRoute::Delivery { owner, send: _ }) => to_service.push(Heard::DeliveryUnsent { owner }),
                None => {}
            }
        }
    }

    fn transcript_refused(&mut self, reason: record::Refusal, below: &mut Queue<Lower>) -> Result<(), Error> {
        let reason = match reason {
            record::Refusal::Version => run::TranscriptRefusal::Version,
            record::Refusal::Malformed => run::TranscriptRefusal::Malformed,
            record::Refusal::Unresolved => run::TranscriptRefusal::Unresolved,
            record::Refusal::TooLarge => run::TranscriptRefusal::TooLarge,
        };
        let admitted = smith_channel::Admitted {};
        let admitted = match smith_channel::frame(smith_channel::Body::Admitted(admitted)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token: Token::new(0), frame: admitted }, &mut self.events, below);
        let answer = smith_protocol_translate::answer_record(
            Time::ZERO,
            run::Answer::Failed { failure: run::RunFailure::Transcript(reason), spent: run::Spend::ZERO, turns: 0 },
            None,
            Box::default(),
            &self.bodies,
            &self.charter,
        )?;
        let frame = match smith_channel::frame(smith_channel::Body::Answer(answer)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Frame(problem)),
        };
        self.machine.down(Request::Send { token: Token::new(0), frame }, &mut self.events, below);
        self.machine.down(Request::Finish, &mut self.events, below);
        Ok(())
    }
}

fn drain(
    cancellation: &mut Cancellation,
    tell_parts: bool,
    body: &[u8],
    limits: &smith_channel::Limits,
    to_service: &mut Queue<Heard>,
) -> Result<(), Broken> {
    let record = smith_channel::Drain::decode(limits, &mut Reader::new(body)).or(Err(Broken))?;
    if record.grace.is_some() && !tell_parts {
        return Err(Broken);
    }
    cancellation.drain().or(Err(Broken))?;
    to_service.push(Heard::Drain { grace: record.grace });
    Ok(())
}

fn cancel(
    cancellation: &mut Cancellation,
    body: &[u8],
    limits: &smith_channel::Limits,
    to_service: &mut Queue<Heard>,
) -> Result<(), Broken> {
    smith_channel::Cancel::decode(limits, &mut Reader::new(body)).or(Err(Broken))?;
    cancellation.request().or(Err(Broken))?;
    to_service.push(Heard::Cancel);
    Ok(())
}

fn part_kept(
    turns: &mut Turns,
    body: &[u8],
    limits: &smith_channel::Limits,
    to_service: &mut Queue<Heard>,
) -> Result<(), Broken> {
    let record = smith_channel::PartKept::decode(limits, &mut Reader::new(body)).or(Err(Broken))?;
    turns.acknowledge_part(record.number).or(Err(Broken))?;
    to_service.push(Heard::PartKept { number: record.number });
    Ok(())
}

fn acknowledge(
    turns: &mut Turns,
    body: &[u8],
    limits: &smith_channel::Limits,
    to_service: &mut Queue<Heard>,
) -> Result<(), Broken> {
    let acknowledge = smith_channel::Acknowledge::decode(limits, &mut Reader::new(body)).or(Err(Broken))?;
    turns.acknowledge(acknowledge.number).or(Err(Broken))?;
    to_service.push(Heard::Acknowledged { turn: acknowledge.number });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::CallKey;

    // smith/docs/design/protocol/limits-derivation.md, 1.10: stock tool payload.
    const HOST_REPLY_BYTES: u32 = 106_464;
    const HOST_CALL: CallKey = CallKey { activation: 1, completion: 1, position: 0 };
    const HOST_RELAY: run::RelayName = run::RelayName { owner: Token::new(5), attempt: 1 };

    fn channel_with_host_call(limits: &crate::Limits) -> Component {
        let mut channel = Component::new(
            limits,
            skein_channel::StreamMode::Two,
            crate::Endpoints::new(skein_lib::List::with_capacity(0)),
        )
        .expect("channel");
        channel
            .calls
            .insert(
                HOST_CALL,
                CallRoute::Host { relay: HOST_RELAY, send: Token::new(10), withdrawn: false, model: false },
            )
            .expect("call room");
        channel
    }

    fn tool_answer(length: u32) -> smith_channel::HostAnswer {
        let mut text = skein_lib::bytes::zeroed(usize::try_from(length).expect("fixture length fits"));
        text.fill(b'x');
        smith_channel::HostAnswer {
            name: channel::call_name_to_record(&HOST_CALL.domain()),
            reply: smith_channel::Reply::Host(smith_channel::HostReply { error: true, text }),
        }
    }

    fn receive_tool_answer(answer: &smith_channel::HostAnswer, events: &mut Queue<Heard>) -> Result<(), Broken> {
        let mut limits = crate::fixture::small();
        limits.calls = 1;
        limits.bodies.host_reply_text = HOST_REPLY_BYTES;
        let start_bytes = smith_channel::Start::encoded_bound(&limits.bodies).expect("fixture Start bound");
        limits.start_bytes = u32::try_from(start_bytes).expect("fixture frame");
        let mut channel = channel_with_host_call(&limits);
        let body = answer.encode(&smith_channel::CEILINGS).expect("wire accepts the fixture");
        channel.host_answer(&body, events)
    }

    #[test]
    fn a_host_reply_at_the_receiving_bound_arrives_whole() {
        let answer = tool_answer(HOST_REPLY_BYTES);
        let mut events = Queue::uncapped();
        let Ok(()) = receive_tool_answer(&answer, &mut events) else {
            panic!("the reply fits the channel's receiving bound");
        };
        let Some(Heard::Event { event }) = events.pop() else {
            panic!("a host terminal is routed to the run");
        };
        let smith_domain::Event::HostReturned { relay, reply: run::HostReply::Answered(received) } = *event else {
            panic!("the channel carries the reply as answered");
        };
        let smith_channel::Reply::Host(sent) = answer.reply else { panic!("a host reply fixture") };
        assert_eq!((relay, received.into_parts()), (HOST_RELAY, (sent.text, sent.error)));
    }

    #[test]
    fn a_host_reply_past_the_receiving_bound_is_not_routed() {
        let mut events = Queue::uncapped();
        assert!(receive_tool_answer(&tool_answer(HOST_REPLY_BYTES + 1), &mut events).is_err());
        assert!(events.is_empty());
    }

    #[test]
    fn a_lost_channel_settles_already_sent_calls_one_at_a_time() {
        let mut limits = crate::fixture::small();
        limits.calls = 2;
        let mut channel = channel_with_host_call(&limits);
        channel
            .calls
            .insert(
                CallKey { activation: 1, completion: 1, position: 1 },
                CallRoute::Delivery { owner: Token::new(6), send: Token::new(11) },
            )
            .expect("call room");
        let mut events = Queue::with_capacity(1);
        let mut below = Queue::uncapped();
        channel.from_below(skein_channel::LowerEvent::Read(skein_lib::stream::Up::End), &mut events, &mut below);
        let Some(Heard::Ended { .. }) = events.pop() else {
            panic!("channel end");
        };
        assert!(channel.has_work(), "written calls still owe terminals after the channel ended");
        channel.fire(&mut events, &mut below);
        let Some(Heard::Event { event }) = events.pop() else {
            panic!("lost host relay");
        };
        assert_eq!(
            *event,
            smith_domain::Event::HostReturned {
                relay: HOST_RELAY,
                reply: run::HostReply::Unanswered(run::Unanswered::Lost),
            }
        );
        assert!(channel.has_work());
        channel.fire(&mut events, &mut below);
        let Some(Heard::DeliveryUnsent { owner }) = events.pop() else {
            panic!("lost delivery");
        };
        assert_eq!(owner, Token::new(6));
        assert!(!channel.has_work());
        channel.fire(&mut events, &mut below);
        assert!(events.is_empty(), "one terminal per call, never a duplicate");
    }
}
