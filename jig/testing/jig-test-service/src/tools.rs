//! Decode attested calls and render their terminals outside the root (protocol/channel/owners.md, 1.3).
use alloc::boxed::Box;
use core::engine::host::{self, Hosting};
use jig_domain_core as core;
use jig_domain_host::Assignment;
use jig_domain_host::LinkUp;
use jig_domain_tasks as tasks;
use jig_protocol_charter::{self as charter, EndpointName};
use jig_protocol_tools as kit;
use jig_test_domain as root;
use skein_lib::{Map, ReplyTo, Token};

type CallName = (Token, Box<[u8]>, Box<[u8]>);
#[derive(Debug)]
pub(super) struct Tools {
    limits: kit::Limits,
    name_bytes: u64,
    calls: Map<core::CallKey, CallName>,
}
impl Tools {
    pub fn new(limits: &core::Limits) -> Self {
        Self {
            limits: kit::Limits {
                input_bytes: limits.call_answer_bytes,
                words: limits.tasks.message_bytes,
                batch: limits.tasks.batch,
                depth: 16,
            },
            name_bytes: limits.fleet.call_name_bytes,
            calls: Map::with_capacity(limits.call_records),
        }
    }
    pub fn arrival(&mut self, channel: Token, up: LinkUp) -> host::In {
        match up {
            LinkUp::Ask { run, attempt, number, bytes } => host::In::Ask(Box::new(host::Ask {
                run,
                attempt,
                number,
                decoded: host::Asked::Answered(jig_domain_link::AskAnswer::Bytes(bytes)),
            })),
            LinkUp::Call { run, attempt, call: name, tool, writes, input, deadline, contract: _ } => {
                let decoded = self.decode(channel, (run, attempt), &name, &tool, &input);
                host::In::Call(Box::new(host::Call { run, attempt, name, tool, input, writes, deadline, decoded }))
            }
            LinkUp::Model { run, attempt, call, model } => host::In::Model { run, attempt, call, model },
            LinkUp::Answer { run, attempt, answer } => {
                let end = if let jig_domain_link::Ending::Ended { outcome, .. } = &answer.ending {
                    Some(result(outcome))
                } else {
                    None
                };
                ended(run, attempt, host::Answer::Run(Box::new(answer)), end)
            }
            LinkUp::JobAnswer { run, attempt, answer } => {
                ended(run, attempt, host::Answer::Job(Box::new(answer)), None)
            }
            up @ (LinkUp::Guides { .. }
            | LinkUp::Paused { .. }
            | LinkUp::Draining
            | LinkUp::Usage { .. }
            | LinkUp::UsageRead { .. }
            | LinkUp::ListRead { .. }
            | LinkUp::Piece { .. }
            | LinkUp::Background { .. }
            | LinkUp::Logins { .. }
            | LinkUp::SignedOut { .. }
            | LinkUp::Activity { .. }
            | LinkUp::Unauthorized { .. }
            | LinkUp::Limited { .. }
            | LinkUp::AccountRefused { .. }
            | LinkUp::Part { .. }
            | LinkUp::Output { .. }
            | LinkUp::Turn { .. }) => host::In::Up(up),
        }
    }
    fn decode(
        &mut self,
        channel: Token,
        (run, attempt): (Token, Token),
        name: &[u8],
        tool: &[u8],
        input: &[u8],
    ) -> host::Decoded {
        if skein_lib::length::len_u64(name.len()) > self.name_bytes {
            // The fleet will refuse this envelope; do not parse its name or input.
            return host::Decoded::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) });
        }
        let Some(parts) = jig_protocol_charter::call_key(name, attempt.raw()) else {
            return invalid(tool, b"name", kit::Why::Malformed);
        };
        let completion = parts.completion;
        let position = parts.position;
        let key = core::CallKey { task: run.raw(), attempt: attempt.raw(), completion, position };
        if self.calls.len() == self.calls.capacity() && self.calls.get(&key).is_none() {
            return invalid(tool, b"call", kit::Why::TooLarge);
        }
        let decoded = match kit::decode(tool, input, &self.limits) {
            kit::Decoded::Act(op) => host::Decoded::Act { completion, position, op: Box::new(op), carrying: None },
            kit::Decoded::Read(read) => {
                host::Decoded::Read { completion, position, standing: core::reads::Standing::Itself, read: *read }
            }
            kit::Decoded::Settings { .. } => return invalid(tool, b"set", kit::Why::Range),
            kit::Decoded::Problem(problem) => return invalid(tool, problem.field, problem.why),
            kit::Decoded::NotMine => return invalid(tool, b"tool", kit::Why::Range),
        };
        if !self.calls.contains_key(&key) {
            self.calls.insert(key, (channel, name.into(), tool.into())).expect("bounded call correlation");
        }
        decoded
    }
    pub fn settings_answer(
        &mut self,
        to: ReplyTo,
        key: core::CallKey,
        answer: &core::SettingsAnswer,
    ) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let rendered = kit::settings_answer(answer);
        Some(root::Event::CallAnswered {
            to,
            call: core::SettledCall {
                serial: 0,
                tool,
                answer: core::SettledAnswer::Host { error: rendered.error, body: rendered.text },
            },
        })
    }

    pub fn proposal_read(
        &mut self,
        to: ReplyTo,
        key: core::CallKey,
        answer: &core::ProposalRead,
    ) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let rendered = kit::proposal_read(answer);
        Some(root::Event::CallAnswered {
            to,
            call: core::SettledCall {
                serial: 0,
                tool,
                answer: core::SettledAnswer::Host { error: rendered.error, body: rendered.text },
            },
        })
    }

    pub fn render(
        &mut self,
        to: ReplyTo,
        key: core::CallKey,
        part: &core::CallPart,
        durable: bool,
    ) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let rendered = kit::render(part);
        let call = core::SettledCall {
            serial: 0,
            tool,
            answer: core::SettledAnswer::Host { error: rendered.error, body: rendered.text },
        };
        Some(if durable {
            root::Event::Engine(core::Event::Hosting(Hosting::Rendered { to, key, call }))
        } else {
            root::Event::CallAnswered { to, call }
        })
    }
    pub fn forget_name(&mut self, channel: Token, run: Token, attempt: Token, name: &[u8]) {
        if skein_lib::length::len_u64(name.len()) > self.name_bytes {
            return;
        }
        let Some(parts) = jig_protocol_charter::call_key(name, attempt.raw()) else { return };
        let key = core::CallKey {
            task: run.raw(),
            attempt: attempt.raw(),
            completion: parts.completion,
            position: parts.position,
        };
        if let Some((kept_channel, candidate, _)) = self.calls.get(&key)
            && *kept_channel == channel
            && candidate.as_ref() == name
        {
            self.forget(key);
        }
    }
    #[cfg(test)]
    pub fn tracks(&self, key: core::CallKey) -> bool {
        self.calls.contains_key(&key)
    }
    pub fn forget(&mut self, key: core::CallKey) {
        drop(self.calls.remove(&key));
    }
}
fn invalid(tool: &[u8], field: &'static [u8], why: kit::Why) -> host::Decoded {
    let rendered = kit::problem(tool, &kit::Problem { field, why });
    host::Decoded::Answered(core::SettledAnswer::Host { error: rendered.error, body: rendered.text })
}
fn ended(run: Token, attempt: Token, answer: host::Answer, end: Option<tasks::End>) -> host::In {
    host::In::Ended(Box::new(host::Ended {
        run,
        attempt,
        answer,
        end,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: tasks::RunStop::empty(),
    }))
}
fn result(bytes: &[u8]) -> tasks::End {
    match jig_protocol_charter::result(bytes) {
        Ok(jig_protocol_charter::RunResult::Report { words }) => tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words },
            cancel_delegates: false,
        },
        Ok(jig_protocol_charter::RunResult::Failure { reason }) => {
            tasks::End::Finished { result: tasks::TaskResult::Failure { reason }, cancel_delegates: false }
        }
        Ok(jig_protocol_charter::RunResult::Verdict { label, fields, words }) => verdict(label, fields, words),
        Err(error) => tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason: Box::from(error.words()) },
    }
}
fn verdict(label: Box<[u8]>, fields: Box<[jig_protocol_charter::Field]>, words: Box<[u8]>) -> tasks::End {
    let Some(code) = number(&label) else {
        return tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: Box::from(b"its verdict label is not a 32-bit unsigned integer".as_slice()),
        };
    };
    let mut mapped = skein_lib::List::with_capacity(u32::try_from(fields.len()).expect("bounded result fields"));
    for field in fields {
        mapped.push(tasks::ResultField { name: field.name, value: field.value }).expect("field room");
    }
    tasks::End::Finished {
        result: tasks::TaskResult::Verdict { raised: Box::new([]), code, fields: mapped.into_boxed(), words },
        cancel_delegates: false,
    }
}

pub(super) fn number(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut value = 0_u32;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u32::from(byte.checked_sub(b'0')?))?;
    }
    Some(value)
}
pub(super) fn charter_room(engine: &jig_protocol_config::Engine) -> charter::Room {
    let mut room = charter::Room::new(charter::limits(), &engine.limits.core, engine.limits.hub.charter_bytes);
    for endpoint in &engine.llm.endpoints {
        room.endpoint(&endpoint.name);
    }
    for declaration in kit::declarations() {
        let family = family(declaration.name);
        if family != 0 {
            room.tool(family, declaration.name, declaration.description, declaration.schema);
        }
    }
    room
}

pub(super) fn charter(value: root::Assignment, names: &[EndpointName], deployment: &[u8; 16]) -> Option<Assignment> {
    let tools = declarations(value.run.policy.call_timeout, value.run.authority.tools.0)?;
    let parts = charter::RootParts { tools, endpoints: names, deployment, limits: &charter::limits() };
    charter::hosted(&value, parts)
}
fn declarations(timeout: skein_lib::Duration, families: u64) -> Option<Box<[jig_protocol_charter::Tool]>> {
    let mut tools = skein_lib::List::with_capacity(u32::try_from(kit::declarations().len()).ok()?);
    for declaration in kit::declarations() {
        if families & family(declaration.name) == 0 {
            continue;
        }
        tools
            .push(jig_protocol_charter::Tool {
                name: declaration.name.into(),
                description: declaration.description.into(),
                schema: declaration.schema.into(),
                timeout,
                effect: if declaration.writes {
                    jig_protocol_charter::ToolEffect::Write
                } else {
                    jig_protocol_charter::ToolEffect::Read
                },
            })
            .ok()?;
    }
    Some(tools.into_boxed())
}
fn family(name: &[u8]) -> u64 {
    let jig = core::ToolFamilies::JIG;
    match name {
        b"delegate" => jig.delegate.0,
        b"message" | b"introduce" => jig.message.0,
        b"cancel" | b"release" | b"amend" => jig.control.0,
        b"decide" | b"withdraw" => jig.decide.0,
        b"propose" => jig.propose.0,
        b"subscribe" | b"unsubscribe" => jig.subscribe.0,
        b"note" => jig.note.0,
        b"recall" => jig.recall.0,
        _ => 0,
    }
}
