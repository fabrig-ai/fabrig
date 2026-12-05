//! Protocol routing stand-in: bytes enter here before the fleet's fence.
use core::engine::host::{self, Hosting};
use jig_domain_contract::{Connector, requests};
use jig_domain_core as core;
use jig_protocol_tools as tools;
use jig_test_domain as root;
use skein_lib::{Duration, ReplyTo, Token};
use smith_channel::Record;
use std::collections::BTreeMap;

type Envelope = (Token, Box<[u8]>, Box<[u8]>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservedCall {
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub input: Box<[u8]>,
    pub writes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Prepared {
    run: Token,
    attempt: Token,
    call: ObservedCall,
    echo: bool,
}

/// Wrap a host ending whose outcome needs no application decoding.
pub(crate) fn ended(channel: Token, run: Token, attempt: Token, answer: host::Answer) -> root::Event {
    root::Event::Link {
        channel,
        link: host::In::Ended(Box::new(host::Ended {
            run,
            attempt,
            answer,
            end: None,
            saved: None,
            invalid_saved: false,
            invalid: false,
            part: None,
            stopped: jig_domain_tasks::RunStop::empty(),
        })),
    }
}

pub(crate) enum TakeUp {
    Manual(Token, u64, u64, ObservedCall),
    Echo(Vec<root::Event>),
    Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stand {
    limits: tools::Limits,
    name_bytes: u64,
    prepared: BTreeMap<Token, Prepared>,
    next_owner: u64,
    calls: BTreeMap<core::CallKey, Envelope>,
    settings_limits: jig_protocol_store::settings_v3::Limits,
    models: Box<[core::settings::ModelName]>,
}

impl Stand {
    #[must_use]
    pub fn new(limits: core::Limits) -> Self {
        Self::with_models(limits, &jig_test_profile::config(0).core.settings.models)
    }
    #[must_use]
    pub fn with_models(limits: core::Limits, models: &[core::Model]) -> Self {
        Self {
            settings_limits: jig_protocol_store::codec::settings::limits(&limits).expect("settings codec limits"),
            models: core::settings::model_names(models),
            limits: tools::Limits {
                input_bytes: 8192,
                words: limits.tasks.message_bytes,
                batch: limits.tasks.batch,
                depth: 16,
            },
            calls: BTreeMap::new(),
            name_bytes: limits.fleet.call_name_bytes,
            prepared: BTreeMap::new(),
            next_owner: 1,
        }
    }

    pub fn arrival(
        &mut self,
        channel: Token,
        run: Token,
        attempt: Token,
        call: ObservedCall,
        fallback: Option<u32>,
        deadline: Duration,
    ) -> root::Event {
        let mut envelope = host::Call {
            run,
            attempt,
            name: call.name,
            tool: call.tool,
            input: call.input.clone(),
            writes: call.writes,
            deadline,
            decoded: host::Decoded::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) }),
        };
        if envelope.name.len() as u64 <= self.name_bytes {
            envelope.decoded = match self.decode(channel, &envelope, &call.input) {
                Some(decoded) => decoded,
                None if fallback.is_some() && envelope.writes => {
                    self.stage(&envelope, call.input, fallback.expect("the scripted echo has a completion"), true)
                }
                None if fallback.is_some() => {
                    host::Decoded::Answered(core::SettledAnswer::Host { error: false, body: call.input })
                }
                None => unreadable(&envelope.tool, &tools::Problem { field: b"tool", why: tools::Why::Range }),
            };
        }
        input(channel, envelope)
    }

    fn decode(&mut self, channel: Token, call: &host::Call, input: &[u8]) -> Option<host::Decoded> {
        let decoded = tools::decode(&call.tool, input, &self.limits);
        if let tools::Decoded::NotMine = decoded {
            return None;
        }
        let Some(name) = jig_protocol_charter::call_key(&call.name, call.attempt.raw()) else {
            return Some(unreadable(&call.tool, &tools::Problem { field: b"name", why: tools::Why::Malformed }));
        };
        let completion = name.completion;
        let position = name.position;
        let key = core::CallKey { task: call.run.raw(), attempt: call.attempt.raw(), completion, position };
        let event = match decoded {
            tools::Decoded::Settings { against, set, reason } => {
                let settings_key = core::settings::Key::Proposal {
                    proposer: jig_domain_people::Proposer::Task(key.task),
                    proposal: 1,
                };
                let decoded = jig_protocol_store::codec::settings::decode(
                    &settings_key,
                    &set,
                    &self.settings_limits,
                    &self.models,
                );
                let Ok(core::settings::Record::Proposal { value, .. }) = decoded else {
                    return Some(unreadable(&call.tool, &tools::Problem { field: b"set", why: tools::Why::Malformed }));
                };
                if value.against != against {
                    return Some(unreadable(
                        &call.tool,
                        &tools::Problem { field: b"against", why: tools::Why::Malformed },
                    ));
                }
                let (op, carrying) = core::settings::Proposed { against, items: value.items, reason }.into_act_parts();
                host::Decoded::Act { completion, position, op: Box::new(op), carrying: Some(carrying) }
            }
            tools::Decoded::Act(op) => host::Decoded::Act { completion, position, op: Box::new(op), carrying: None },
            tools::Decoded::Read(read) => {
                host::Decoded::Read { completion, position, standing: core::reads::Standing::Itself, read: *read }
            }
            tools::Decoded::Problem(problem) => return Some(unreadable(&call.tool, &problem)),
            tools::Decoded::NotMine => return None,
        };
        self.calls.entry(key).or_insert_with(|| (channel, call.name.clone(), call.tool.clone()));
        Some(event)
    }

    fn stage(&mut self, call: &host::Call, input: Box<[u8]>, completion: u32, echo: bool) -> host::Decoded {
        let owner = Token::new(self.next_owner);
        self.next_owner += 1;
        self.prepared.insert(
            owner,
            Prepared {
                run: call.run,
                attempt: call.attempt,
                echo,
                call: ObservedCall { name: call.name.clone(), tool: call.tool.clone(), writes: call.writes, input },
            },
        );
        host::Decoded::Staged {
            completion,
            position: 0,
            connector: Connector(0),
            owner,
            recorded: true,
            checks: Box::new([]),
            named_tasks: Box::new([]),
            answers: None,
        }
    }

    pub(crate) fn manual(
        &mut self,
        channel: Token,
        (run, attempt): (Token, Token),
        completion: u32,
        call: ObservedCall,
    ) -> root::Event {
        let mut envelope = host::Call {
            run,
            attempt,
            name: call.name,
            tool: call.tool,
            input: call.input.clone(),
            writes: call.writes,
            deadline: Duration::from_secs(2),
            decoded: host::Decoded::Answered(core::SettledAnswer::Host { error: true, body: Box::new([]) }),
        };
        envelope.decoded = self.stage(&envelope, call.input, completion, false);
        input(channel, envelope)
    }

    pub(crate) fn take_up(&mut self, ask: requests::Ask) -> TakeUp {
        match ask {
            requests::Ask::Call { owner, to, key, .. } => {
                let Prepared { run, attempt, call, echo } =
                    self.prepared.remove(&owner).expect("one prepared fixture call");
                let token = to.into_token();
                if !echo {
                    return TakeUp::Manual(token, run.raw(), attempt.raw(), call);
                }
                TakeUp::Echo(vec![
                    root::Event::Engine(core::Event::Hosting(core::engine::host::Hosting::Decided {
                        to: ReplyTo::new(token),
                        key,
                        part: core::CallPart::Unavailable,
                    })),
                    root::Event::Engine(core::Event::Hosting(Hosting::Rendered {
                        to: ReplyTo::new(token),
                        key,
                        call: core::SettledCall {
                            serial: 0,
                            tool: call.tool,
                            answer: core::SettledAnswer::Host { error: false, body: call.input },
                        },
                    })),
                ])
            }
            requests::Ask::Drop { owner } => {
                self.prepared.remove(&owner).expect("one prepared fixture call");
                TakeUp::Dropped
            }
            requests::Ask::Decide { .. }
            | requests::Ask::Continued { .. }
            | requests::Ask::PartAnswered { .. }
            | requests::Ask::Asked { .. }
            | requests::Ask::Kept { .. }
            | requests::Ask::Reserved { .. } => {
                unreachable!("fixture calls only")
            }
        }
    }

    /// Take up a staged opaque scripted call at the testing protocol stand.
    pub fn scripted_take_up(&mut self, ask: requests::Ask) -> Vec<root::Event> {
        match self.take_up(ask) {
            TakeUp::Echo(events) => events,
            TakeUp::Dropped => Vec::new(),
            TakeUp::Manual(..) => unreachable!("the scripted worker answers its own fixture calls"),
        }
    }

    pub fn forget_relay(&mut self, channel: Token, task: u64, attempt: u64, name: &[u8]) {
        let Some(parts) = jig_protocol_charter::call_key(name, attempt) else { return };
        let key = core::CallKey { task, attempt, completion: parts.completion, position: parts.position };
        if let Some((kept_channel, kept_name, _)) = self.calls.get(&key)
            && *kept_channel == channel
            && kept_name.as_ref() == name
        {
            self.calls.remove(&key);
        }
    }

    pub fn settings_answer(
        &mut self,
        to: Token,
        key: core::CallKey,
        answer: &core::SettingsAnswer,
    ) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let call = jig_conformance::core::peers::settled_answer(tool, tools::settings_answer(answer));
        Some(root::Event::CallAnswered { to: ReplyTo::new(to), call })
    }

    pub fn proposal_read(&mut self, to: Token, key: core::CallKey, answer: &core::ProposalRead) -> Option<root::Event> {
        let (_, _, tool) = self.calls.remove(&key)?;
        let call = jig_conformance::core::peers::settled_answer(tool, tools::proposal_read(answer));
        Some(root::Event::CallAnswered { to: ReplyTo::new(to), call })
    }

    pub fn answer(
        &mut self,
        to: Token,
        key: core::CallKey,
        part: &core::CallPart,
        durable: bool,
    ) -> Option<root::Event> {
        let to = ReplyTo::new(to);
        let (_, _, tool) = self.calls.remove(&key)?;
        let call = jig_conformance::core::peers::settled_answer(tool, tools::render(part));
        Some(if durable {
            root::Event::Engine(core::Event::Hosting(Hosting::Rendered { to, key, call }))
        } else {
            root::Event::CallAnswered { to, call }
        })
    }
}

fn input(channel: Token, call: host::Call) -> root::Event {
    root::Event::Link { channel, link: host::In::Call(Box::new(call)) }
}

fn unreadable(tool: &[u8], problem: &tools::Problem) -> host::Decoded {
    let rendered = tools::problem(tool, problem);
    host::Decoded::Answered(core::SettledAnswer::Host { error: rendered.error, body: rendered.text })
}

impl crate::world::World {
    /// Relay a smith-named call through the fleet and the protocol stand-in.
    pub fn tool_call(&mut self, tool: &[u8], input: &[u8], writes: bool) -> Token {
        let completion = u32::try_from(self.host_answers.len() + 1)
            .expect("bounded story calls")
            .max(self.answers.iter().map(|(_, key, _)| key.completion + 1).max().unwrap_or(1));
        self.tool_call_at(completion, tool, input, writes)
    }

    /// Ask again under a chosen name, as a host retry does.
    pub fn tool_call_at(&mut self, completion: u32, tool: &[u8], input: &[u8], writes: bool) -> Token {
        let assignment = self.assigned.as_ref().expect("assigned run");
        let name = smith_channel::CallName { activation: assignment.attempt, completion, position: 0 };
        let encoded = name.encode(&smith_channel::CEILINGS).expect("call name has no variable bounds");
        self.relay_call(&encoded, tool, input, writes);
        Token::new(u64::from(completion))
    }

    /// Send a typed person read as the assigned run's call, reusing its name on retry.
    pub fn person_read(&mut self, read: core::reads::Read) -> Token {
        self.person_read_at(500, read)
    }

    /// Keep a distinct destination for concurrent typed person reads.
    pub fn person_read_at(&mut self, completion: u32, read: core::reads::Read) -> Token {
        self.run_read_at(completion, core::reads::Standing::Requester, read)
    }

    /// A typed read enters from the root without host decoding.
    pub fn run_read_at(&mut self, completion: u32, standing: core::reads::Standing, read: core::reads::Read) -> Token {
        let key = self.call_key(completion);
        let token = Token::new(u64::from(completion));
        if standing == core::reads::Standing::Requester
            && let Some(reads) = &mut self.reads
        {
            reads.person_requested(token);
        }
        self.send(root::Event::Engine(jig_domain_core::Event::Hosting(jig_domain_core::engine::host::Hosting::Read {
            reader: core::reads::Reader::Run { to: ReplyTo::new(token), key, standing },
            read,
        })));
        token
    }

    /// Relay an encoded host call through the tool protocol.
    pub fn relay_call(&mut self, name: &[u8], tool: &[u8], input: &[u8], writes: bool) {
        let assignment = self.assigned.as_ref().expect("assigned run");
        self.relay_call_from(assignment.task, assignment.attempt, name, tool, input, writes);
    }

    pub fn relay_call_from(&mut self, run: u64, attempt: u64, name: &[u8], tool: &[u8], input: &[u8], writes: bool) {
        let call = ObservedCall { name: name.into(), tool: tool.into(), input: input.into(), writes };
        let protocol = self.peers.as_mut().map_or(&mut self.protocol, |peer| &mut peer.protocol);
        let event =
            protocol.arrival(Token::new(7), Token::new(run), Token::new(attempt), call, None, Duration::from_secs(2));
        self.send(event);
    }
}
