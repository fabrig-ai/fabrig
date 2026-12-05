//! Checked record dispatch (protocol/channel.md, sections 3–4).
//! The channel state admits a record before its handler changes the call,
//! turn, live-piece or long-operation ledger. No host policy is interpreted.

use super::{CallKey, Component, Received, State};
use crate::Error;
use crate::generated::channel as mapped;
use alloc::boxed::Box;
use skein_lib::{Reader, Token};
use smith_channel::Record;
use smith_host_domain::channel;

use smith_channel::kind::{
    ACCOUNT_REFUSED, ADMITTED, ANSWER, BACKGROUND, BACKGROUND_ENDED, CALL, FACT, GUIDES, LIMITED, LIVE, LONG,
    LONG_DONE, MESSAGE_REFUSED, PART, SIGNALLED, TURN, UNAUTHORIZED, USAGE, WAITING, WITHDRAW,
};

/// What a refusal says of a record it could not take: its order, its call, or its kind.
pub(super) fn refusal_text(kind: u16, error: Error) -> &'static [u8] {
    match error {
        Error::Order => return b"record out of order",
        Error::Calls => return b"duplicate call or call capacity exhausted",
        Error::Codec(_)
        | Error::Channel(_)
        | Error::MissingValue
        | Error::Grants
        | Error::Body(_)
        | Error::Frame(_)
        | Error::Write(_)
        | Error::InvalidAnswer
        | Error::Value => {}
    }
    match kind {
        ADMITTED => b"invalid admission",
        CALL => b"invalid call",
        WITHDRAW => b"invalid withdrawal",
        TURN => b"invalid turn",
        PART => b"invalid part",
        WAITING => b"invalid waiting record",
        SIGNALLED => b"invalid signal notice",
        BACKGROUND | BACKGROUND_ENDED => b"invalid background command notice",
        LONG | LONG_DONE => b"invalid long operation",
        UNAUTHORIZED | LIMITED | ACCOUNT_REFUSED | USAGE => b"invalid account notice",
        FACT => b"invalid fact",
        GUIDES => b"invalid guide report",
        ANSWER => b"invalid answer",
        MESSAGE_REFUSED => b"invalid message refusal",
        LIVE => b"invalid live piece",
        _ => b"unknown record",
    }
}

impl Component {
    pub(super) fn receive(&mut self, kind: u16, body: Box<[u8]>) -> Result<Option<Received>, Error> {
        let event = match kind {
            ADMITTED => self.admitted(&body)?,
            ANSWER => self.answer(&body)?,
            _ => {
                if self.state != State::Admitted {
                    return Err(Error::Order);
                }
                match kind {
                    CALL => self.call(&body)?,
                    WITHDRAW => return self.withdraw(&body),
                    TURN => self.turn(&body)?,
                    PART => self.part(&body)?,
                    WAITING => self.waiting(&body)?,
                    SIGNALLED => self.signalled(&body)?,
                    LONG => self.long(&body)?,
                    LONG_DONE => self.long_done(&body)?,
                    BACKGROUND => {
                        let record = match smith_channel::Background::decode(&self.bodies, &mut Reader::new(&body)) {
                            Ok(record) => record,
                            Err(problem) => return Err(Error::Body(problem)),
                        };
                        Received::Message {
                            message: channel::Up::Background { number: record.number, description: record.description },
                        }
                    }
                    BACKGROUND_ENDED => {
                        let record = match smith_channel::BackgroundEnded::decode(&self.bodies, &mut Reader::new(&body))
                        {
                            Ok(record) => record,
                            Err(problem) => return Err(Error::Body(problem)),
                        };
                        Received::Message { message: channel::Up::BackgroundEnded { number: record.number } }
                    }
                    UNAUTHORIZED | LIMITED | ACCOUNT_REFUSED | USAGE => {
                        super::notices::decode(&self.bodies, kind, &body)?
                    }
                    GUIDES => self.guides(&body)?,
                    FACT => {
                        match smith_channel::Fact::decode(&self.bodies, &mut Reader::new(&body)) {
                            Ok(_) => (),
                            Err(problem) => return Err(Error::Body(problem)),
                        }
                        Received::Message { message: smith_host_domain::Up::Fact { body } }
                    }
                    MESSAGE_REFUSED => self.message_refused(&body)?,
                    LIVE => self.live(&body)?,
                    _ => return Err(Error::Order),
                }
            }
        };
        Ok(Some(event))
    }

    fn guides(&self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::v14::Guides::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(value) => value,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let mut guides = skein_lib::List::with_capacity(record.guides.len());
        for guide in record.guides.into_boxed() {
            guides
                .push(smith_domain::run::facts::Guide {
                    directory: guide.directory,
                    path: guide.path,
                    digest: guide.digest,
                    bytes: guide.bytes,
                    whole: guide.whole,
                })
                .expect("bounded guide report");
        }
        Ok(Received::Message { message: channel::Up::Prepared { guides: guides.into_boxed() } })
    }

    fn admitted(&mut self, body: &[u8]) -> Result<Received, Error> {
        if self.state != State::Started {
            return Err(Error::Order);
        }
        match smith_channel::Admitted::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(_) => (),
            Err(problem) => return Err(Error::Body(problem)),
        }
        self.state = State::Admitted;
        Ok(Received::Message { message: channel::Up::Admitted })
    }

    fn answer(&mut self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::Answer::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let permitted = match &record.result {
            smith_channel::RunResult::Refused(_) => self.state == State::Started,
            smith_channel::RunResult::Accepted(_)
            | smith_channel::RunResult::Parked
            | smith_channel::RunResult::Failed(_) => self.state == State::Admitted,
        };
        if !permitted {
            return Err(Error::Order);
        }
        let answer = crate::answer::decode_answer(&record, &self.charter)?;
        self.state = State::Answered;
        Ok(Received::Answer { answer, record })
    }

    fn call(&mut self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::Call::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let key = CallKey::from_wire(&record.name);
        if self.calls_by_name.contains_key(&key) || self.calls_by_name.len() >= self.calls_by_name.capacity() {
            return Err(Error::Calls);
        }
        let ask = crate::translate::decode_ask(&record)?.ok_or(Error::InvalidAnswer)?;
        let call = Token::new(self.next_call);
        self.next_call = self.next_call.checked_add(1).ok_or(Error::Calls)?;
        if self.calls_by_name.insert(key, call).is_err() {
            return Err(Error::Calls);
        }
        if self.calls_by_token.insert(call, key).is_err() {
            return Err(Error::Calls);
        }
        Ok(Received::Message {
            message: smith_host_domain::Up::Call {
                call,
                name: key.domain(),
                deadline: self.now.saturating_add(record.deadline),
                ask,
            },
        })
    }

    fn withdraw(&self, body: &[u8]) -> Result<Option<Received>, Error> {
        let record = match smith_channel::Withdraw::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let key = CallKey::from_wire(&record.name);
        Ok(match self.calls_by_name.get(&key) {
            Some(call) => Some(Received::Message { message: smith_host_domain::Up::Withdraw { call: *call } }),
            // Crossing the host's answer settles the withdrawal without spending its read.
            None => None,
        })
    }

    fn signalled(&self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::Signalled::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let signal = mapped::signal_to_domain(record.signal);
        Ok(Received::Message { message: channel::Up::Signalled { signal, from: record.from } })
    }

    fn waiting(&self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::Waiting::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let read = match &record.last_read {
            Some(name) => Some(Token::new(*name)),
            None => None,
        };
        Ok(Received::Message { message: smith_host_domain::Up::Waiting { read } })
    }

    fn turn(&mut self, body: &[u8]) -> Result<Received, Error> {
        let turn = match smith_channel::Turn::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let sequence = self.sequence.checked_add(1).ok_or(Error::Value)?;
        let Ok(value) =
            smith_protocol_translate::decode_turn(turn.body.as_ref(), sequence, &self.transcript, &self.endpoints)
        else {
            return Err(Error::Value);
        };
        self.sequence = value.sequence;
        self.live.turn(turn.number);
        if self.turn_number.checked_add(1) != Some(turn.number) {
            return Err(Error::Order);
        }
        self.turn_number = turn.number;
        self.answered_turn = false;
        let body =
            smith_host_domain::TurnValue::new(value, u64::MAX).expect("codec bounds ensure representable ownership");
        Ok(Received::Message {
            message: smith_host_domain::Up::Turn {
                turn: channel::Turn {
                    number: turn.number,
                    opens_window: turn.opens_window,
                    spent: turn.spent,
                    read: match &turn.last_read {
                        Some(name) => Some(Token::new(*name)),
                        None => None,
                    },
                    body,
                },
            },
        })
    }

    fn part(&mut self, body: &[u8]) -> Result<Received, Error> {
        let part = smith_channel::Part::decode(&self.bodies, &mut Reader::new(body))?;
        if !self.tell_parts
            || self.part_number.checked_add(1) != Some(part.number)
            || self.turn_number.checked_add(1) != Some(part.turn)
            || (part.kind == smith_channel::PartKind::Result && !self.answered_turn)
        {
            return Err(Error::Order);
        }
        let value = smith_protocol_translate::decode_part(&part.body, &self.transcript, &self.endpoints)
            .or(Err(Error::Value))?;
        let body = smith_host_domain::TurnValue::new(value, u64::MAX).ok_or(Error::Value)?;
        let kind = mapped::part_kind_to_domain(part.kind.clone());
        self.part_number = part.number;
        if part.thread == 0 && part.kind == smith_channel::PartKind::Answer {
            self.answered_turn = true;
        }
        Ok(Received::Message {
            message: channel::Up::Part {
                part: channel::ToldPart {
                    number: part.number,
                    turn: part.turn,
                    thread: part.thread,
                    call: part.call,
                    kind,
                    body,
                },
            },
        })
    }

    fn long(&mut self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::Long::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let operation = mapped::operation_to_domain(record.operation);
        self.long_open = self.long_open.checked_add(1).ok_or(Error::Order)?;
        Ok(Received::Message { message: smith_host_domain::Up::Long { operation, span: record.span } })
    }

    fn long_done(&mut self, body: &[u8]) -> Result<Received, Error> {
        match smith_channel::LongDone::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(_) => (),
            Err(problem) => return Err(Error::Body(problem)),
        }
        self.long_open = self.long_open.checked_sub(1).ok_or(Error::Order)?;
        Ok(Received::Message { message: channel::Up::LongDone })
    }

    fn message_refused(&self, body: &[u8]) -> Result<Received, Error> {
        let record = match smith_channel::MessageRefused::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        let reason = mapped::message_refusal_to_domain(record.reason);
        Ok(Received::Message {
            message: smith_host_domain::Up::MessageRefused { name: Token::new(record.name), reason },
        })
    }

    fn live(&mut self, body: &[u8]) -> Result<Received, Error> {
        let piece = match smith_channel::Live::decode(&self.bodies, &mut Reader::new(body)) {
            Ok(record) => record,
            Err(problem) => return Err(Error::Body(problem)),
        };
        if self.live.check(&piece).is_err() {
            return Err(Error::Order);
        }
        Ok(Received::Live {
            turn: piece.turn,
            retry: piece.retry,
            kind: piece.kind.clone(),
            offset: piece.offset,
            bytes: Box::from(piece.bytes.as_ref()),
            call: piece.call.clone(),
        })
    }
}
