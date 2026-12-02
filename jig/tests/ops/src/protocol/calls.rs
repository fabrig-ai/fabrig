//! Call decoding and answer rendering on arrival, before the fleet fences a run.
use super::host::HostOutput;
use super::tools;
use core::engine::host;
use jig_domain_core as core;
use jig_domain_host::{LinkDown, LinkUp};
use jig_ops_domain as root;
use jig_protocol_tools as protocol;
use skein_lib::ReplyTo;
use std::collections::BTreeMap;

type Envelope = (host::Channel, Box<[u8]>, Box<[u8]>);

pub struct Stand {
    limits: protocol::Limits,
    observability: jig_ops_domain_observability::Vocabulary,
    name_bytes: u64,
    calls: BTreeMap<core::CallKey, Envelope>,
}

impl Stand {
    #[must_use]
    pub fn new(limits: &root::Limits) -> Self {
        Self {
            limits: protocol::Limits {
                input_bytes: 65536,
                words: limits.engine.tasks.message_bytes,
                batch: limits.engine.tasks.batch,
                depth: 16,
            },
            observability: limits.observability.vocabulary,
            name_bytes: limits.engine.fleet.call_name_bytes,
            calls: BTreeMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.calls.clear();
    }

    pub fn arrival(&mut self, event: root::Event) -> root::Event {
        if let root::Event::Jig(core::Event::Host(channel, host::In::Up(LinkUp::Ask { run, attempt, number, .. }))) =
            &event
        {
            return root::Event::Jig(core::Event::Host(
                *channel,
                host::In::Ask(Box::new(host::Ask {
                    run: *run,
                    attempt: *attempt,
                    number: *number,
                    decoded: host::Asked::Answered(jig_domain_link::AskAnswer::Refused),
                })),
            ));
        }
        let root::Event::Jig(core::Event::Host(
            channel,
            host::In::Up(LinkUp::Call { run, attempt, call: name, tool, writes, input, deadline, contract: _ }),
        )) = event
        else {
            return event;
        };
        let mut call = host::Call {
            run,
            attempt,
            name,
            tool,
            input: input.clone(),
            writes,
            deadline,
            decoded: host::Decoded::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) }),
        };
        if call.name.len() as u64 > self.name_bytes {
            // The fleet refuses this envelope without any decoding.
            return envelope(channel, call);
        }
        let Some(name) = jig_protocol_charter::call_key(&call.name, attempt.raw()) else {
            call.decoded = problem(&call.tool, protocol::Problem { field: b"name", why: protocol::Why::Malformed });
            return envelope(channel, call);
        };
        let completion = name.completion;
        let position = name.position;
        let key = core::CallKey { task: run.raw(), attempt: attempt.raw(), completion, position };
        call.decoded = match protocol::decode(&call.tool, &input, &self.limits) {
            protocol::Decoded::Read(read)
                if writes
                    || matches!(
                        read.as_ref(),
                        core::reads::Read::Settings
                            | core::reads::Read::Setting { .. }
                            | core::reads::Read::Revision { .. }
                            | core::reads::Read::Revisions { .. }
                    ) =>
            {
                host::Decoded::Read { completion, position, standing: core::reads::Standing::Itself, read: *read }
            }
            protocol::Decoded::Act(op) if writes => {
                host::Decoded::Act { completion, position, op: Box::new(op), carrying: None }
            }
            protocol::Decoded::Settings { .. } => {
                problem(&call.tool, protocol::Problem { field: b"set", why: protocol::Why::Range })
            }
            protocol::Decoded::Problem(why) => problem(&call.tool, why),
            protocol::Decoded::NotMine => return self.connector_call(channel, key, call, &input),
            protocol::Decoded::Read(_) | protocol::Decoded::Act(_) => {
                problem(&call.tool, protocol::Problem { field: b"tool", why: protocol::Why::Type })
            }
        };
        if matches!(call.decoded, host::Decoded::Act { .. }) {
            self.remember(channel, key, &call);
        }
        envelope(channel, call)
    }

    /// The script already identified the tool as a connector tool. Its typed
    /// completion number is independent of the host protocol's name encoding.
    pub(crate) fn opaque(
        &mut self,
        call: jig_conformance::Opaque,
        number: u32,
        deadline: skein_lib::Duration,
    ) -> root::Event {
        let key = core::CallKey { task: call.run.raw(), attempt: call.attempt.raw(), completion: number, position: 0 };
        let envelope = host::Call {
            run: call.run,
            attempt: call.attempt,
            name: call.name,
            tool: call.tool,
            input: call.input.clone(),
            writes: call.writes,
            deadline,
            decoded: host::Decoded::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) }),
        };
        self.connector_call(call.channel, key, envelope, &call.input)
    }

    fn connector_call(
        &mut self,
        channel: host::Channel,
        key: core::CallKey,
        mut call: host::Call,
        input: &[u8],
    ) -> root::Event {
        let writes = call.writes;
        let decoded = match tools::decode(&call.tool, input) {
            Ok(tools::Decoded::Read(read)) if !writes => {
                use jig_ops_domain_connectors::{Connector, number};
                let description = read.description(number(Connector::Observability), &self.observability);
                return staged(channel, key, call, root::CallBody::Read { read, description });
            }
            Ok(tools::Decoded::Effect { effect, reason }) if writes => {
                self.remember(channel, key, &call);
                return staged(channel, key, call, root::CallBody::Effect { effect, proposal: reason });
            }
            Err(why) => problem(&call.tool, why),
            Ok(tools::Decoded::Read(_) | tools::Decoded::Effect { .. }) => {
                problem(&call.tool, protocol::Problem { field: b"tool", why: protocol::Why::Type })
            }
        };
        call.decoded = decoded;
        envelope(channel, call)
    }

    fn remember(&mut self, channel: host::Channel, key: core::CallKey, call: &host::Call) {
        self.calls.entry(key).or_insert_with(|| (channel, call.name.clone(), call.tool.clone()));
    }

    pub(crate) fn forget_relay(&mut self, channel: host::Channel, output: &HostOutput) {
        let HostOutput::Link(LinkDown::Relayed { run, attempt, call, .. }) = output else { return };
        let Some(name) = jig_protocol_charter::call_key(call, attempt.raw()) else { return };
        let key = core::CallKey {
            task: run.raw(),
            attempt: attempt.raw(),
            completion: name.completion,
            position: name.position,
        };
        if let Some((kept_channel, name, _)) = self.calls.get(&key)
            && *kept_channel == channel
            && name == call
        {
            self.calls.remove(&key);
        }
    }

    pub fn settings_answer(
        &mut self,
        to: ReplyTo,
        key: core::CallKey,
        answer: &core::SettingsAnswer,
    ) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let call = jig_conformance::core::peers::settled_answer(tool, protocol::settings_answer(answer));
        Some(root::Event::Jig(core::Event::Hosting(host::Hosting::Answered { to, answer: Some(call) })))
    }

    pub fn answer(&mut self, to: ReplyTo, key: core::CallKey, part: &core::CallPart, durable: bool) -> root::Event {
        let (_, _, tool) = self.calls.remove(&key).expect("protocol call envelope");
        let call = jig_conformance::core::peers::settled_answer(tool, protocol::render(part));
        if durable {
            root::Event::Jig(core::Event::Hosting(host::Hosting::Rendered { to, key, call }))
        } else {
            root::Event::Jig(core::Event::Hosting(host::Hosting::Answered { to, answer: Some(call) }))
        }
    }

    pub fn busy(&mut self, to: ReplyTo, key: core::CallKey) -> root::Event {
        let (_, _, tool) = self.calls.remove(&key).expect("protocol note envelope");
        answered(to, tool, true, b"busy".as_slice().into())
    }

    pub fn refused(&mut self, to: ReplyTo, key: core::CallKey, tool: Box<[u8]>, admission: bool) -> root::Event {
        self.calls.remove(&key);
        let words = if admission { b"refused".as_slice() } else { b"unavailable".as_slice() };
        answered(to, tool, true, words.into())
    }
}

fn envelope(channel: host::Channel, call: host::Call) -> root::Event {
    root::Event::Jig(core::Event::Host(channel, host::In::Call(Box::new(call))))
}
fn staged(channel: host::Channel, key: core::CallKey, call: host::Call, body: root::CallBody) -> root::Event {
    root::Event::StagedCall {
        channel,
        call: Box::new(root::StagedCall {
            key,
            name: call.name,
            tool: call.tool,
            input: call.input,
            deadline: call.deadline,
            body,
        }),
    }
}
fn problem(tool: &[u8], why: protocol::Problem) -> host::Decoded {
    let rendered = protocol::problem(tool, &why);
    host::Decoded::Answered(core::SettledAnswer::Host { error: rendered.error, body: rendered.text })
}
fn answered(to: ReplyTo, tool: Box<[u8]>, error: bool, body: Box<[u8]>) -> root::Event {
    root::Event::Jig(core::Event::Hosting(host::Hosting::Answered {
        to,
        answer: Some(core::SettledCall { serial: 0, tool, answer: core::SettledAnswer::Host { error, body } }),
    }))
}

#[cfg(test)]
#[test]
fn ops_refuses_application_asks_at_decode() {
    use skein_lib::Token;
    let (_, limits) = crate::conformance::config::root(1);
    let mut stand = Stand::new(&limits);
    let run = Token::new(17);
    let attempt = Token::new(29);
    let event =
        stand.arrival(crate::worker::up_event(LinkUp::Ask { run, attempt, number: 31, bytes: Box::new([1, 2]) }));
    let root::Event::Jig(core::Event::Host(channel, host::In::Ask(ask))) = &event else {
        panic!("the wire ask must not pass through to the root");
    };
    assert_eq!((channel.0, ask.run, ask.attempt, ask.number), (Token::new(7), run, attempt, 31));
    assert!(matches!(ask.decoded, host::Asked::Answered(jig_domain_link::AskAnswer::Refused)));
}
