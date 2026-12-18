//! The protocol layer the engine world plays (testing-strategy.md, 4): the
//! hub's link records a worker sends, the decode and render of engine tools,
//! the reading of an ended run's outcome, and the accounts component.
//! jig's worlds play the same parts (`testing/jig-test-service`).

use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_core::engine::store as engine_store;
use jig_domain_host as host;
use jig_domain_link::{Bounds, EndpointBound, Form, Hosting, JobBound, JobKind, Phase, Scheme};
use jig_domain_tasks as tasks;
use skein_lib::{Duration, ReplyTo, Token};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain as engine;

/// The bounds every scripted worker says in its hello: wide enough for the
/// world's one charter (jig's `domain/hosts/charters.md`).
#[must_use]
pub fn bounds() -> Bounds {
    Bounds {
        program_endpoints: Box::new([]),
        endpoints: Box::new([EndpointBound { endpoint: 1, window: 1024, output: 1024 }]),
        turns: 8,
        spend: 1000,
        time: Duration::from_secs(60),
        waiting: Duration::from_secs(60),
        // Checks finish within a changing charter's reserved time.
        checks: Duration::from_secs(10),
        message_bytes: 128,
        inbox: 4,
        unacknowledged: 8,
        reply_bytes: None,
    }
}

/// The merge kind advertised by the scripted worker (temper/docs/design/domain/worker/jobs.md).
#[must_use]
pub fn merge_bound() -> JobBound {
    JobBound { kind: JobKind(3), spec: 4096, result: 512, deadline: Duration::from_secs(86_400) }
}

/// Keep the engine world's small prepare carriers and use the stock deadline.
#[must_use]
pub fn prepare_bound() -> JobBound {
    JobBound { spec: 4096, result: 512, ..temper_service_core::limits::prepare_bound() }
}

/// One worker's hello on `channel`, listing the runs it hosts.
#[must_use]
pub fn hello(channel: Token, hosting: Box<[Hosting]>) -> engine::Event {
    hello_slots(channel, 1, hosting)
}

/// One worker's hello on `channel` with `slots` slots, listing the runs it hosts.
#[must_use]
pub fn hello_slots(channel: Token, slots: u32, hosting: Box<[Hosting]>) -> engine::Event {
    hello_at(channel, 0, slots, hosting)
}

/// A configured worker's hello at `worker`, with its slots and hosted runs.
#[must_use]
pub fn hello_at(channel: Token, worker: u32, slots: u32, hosting: Box<[Hosting]>) -> engine::Event {
    hello_with(channel, worker, slots, bounds(), hosting)
}

/// A configured worker's hello at `worker`, saying `bounds`.
#[must_use]
pub fn hello_with(channel: Token, worker: u32, slots: u32, bounds: Bounds, hosting: Box<[Hosting]>) -> engine::Event {
    hello_with_jobs(channel, worker, slots, bounds, hosting, Box::new([prepare_bound(), merge_bound()]))
}

#[must_use]
pub fn hello_with_jobs(
    channel: Token,
    worker: u32,
    slots: u32,
    bounds: Bounds,
    hosting: Box<[Hosting]>,
    jobs: Box<[JobBound]>,
) -> engine::Event {
    link(
        channel,
        engine::Link::Hello {
            worker,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs,
                slots,
                stop_bound: Duration::from_millis(100),
                workstreams: Box::new([]),
                hosting,
                bounds,
            },
        },
    )
}

/// A hosted run in a worker's hello.
#[must_use]
pub fn hosting(task: u64, attempt: u64, phase: Phase) -> Hosting {
    Hosting { run: Token::new(task), attempt: Token::new(attempt), phase }
}

/// A worker channel closing.
#[must_use]
pub fn lost(channel: Token) -> engine::Event {
    link(channel, engine::Link::Lost)
}

/// One numbered turn of a run: its cumulative spend, the last message it
/// read, and its opaque body. The first turn opens the run's window.
#[must_use]
pub fn turn(
    channel: Token,
    task: u64,
    attempt: u64,
    number: u32,
    cumulative: u64,
    read: Option<u64>,
    body: &[u8],
) -> engine::Event {
    up(
        channel,
        host::LinkUp::Turn {
            run: Token::new(task),
            attempt: Token::new(attempt),
            turn: host::Turn {
                opens_window: number == 1,
                refused: Box::new([]),
                turn: number,
                spent: cumulative,
                read: read.map(Token::new),
                body: body.into(),
            },
        },
        engine::Parts::none(),
    )
}

/// A scripted worker's terminal answer when its checkout could not be prepared.
#[must_use]
pub fn failed_preparation(channel: Token, task: u64, attempt: u64, preparation: engine::Preparation) -> engine::Event {
    let ending = host::Ending::Failed {
        failure: host::Failure::Unprepared(host::Preparation::Permanent { resource: None }),
        detail: Box::new([]),
        work: host::Work { left: None, saved: None },
        model: None,
    };
    let answer = host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 1,
        ending,
    };
    let parts = engine::Parts {
        documents: None,
        copy: None,
        saved: None,
        pushed: Box::new([]),
        preparation: Some(preparation),
    };
    up(channel, host::LinkUp::Answer { run: Token::new(task), attempt: Token::new(attempt), answer }, parts)
}

/// A worker's run cut by its shutdown, without an agent outcome or check results.
#[must_use]
pub fn shutdown(channel: Token, task: u64, attempt: u64, spent: u64) -> engine::Event {
    up(
        channel,
        host::LinkUp::Answer {
            run: Token::new(task),
            attempt: Token::new(attempt),
            answer: host::RunAnswer {
                bound: None,
                cut: Box::new([]),
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent,
                ending: host::Ending::Failed {
                    failure: host::Failure::Cancelled(host::Reason::Shutdown),
                    detail: Box::new([]),
                    work: host::Work { left: None, saved: None },
                    model: None,
                },
            },
        },
        engine::Parts::none(),
    )
}

/// A read as relayed by the worker, with the run's completion and original input.
#[must_use]
pub fn host_read(task: u64, attempt: u64, completion: u32, tool: &[u8], input: &[u8]) -> host::LinkUp {
    let mut name = skein_lib::Writer::new(16);
    name.put(&attempt.to_be_bytes()).expect("attempt");
    name.put(&completion.to_be_bytes()).expect("completion");
    name.put(&0_u32.to_be_bytes()).expect("first call in the completion");
    host::LinkUp::Call {
        run: Token::new(task),
        attempt: Token::new(attempt),
        contract: Protocol::TOOL_CONTRACT,
        call: name.finish(),
        tool: tool.into(),
        writes: false,
        input: input.into(),
        deadline: Duration::from_secs(10),
    }
}

/// One hub record with no application part.
#[must_use]
pub fn up(channel: Token, up: host::LinkUp, parts: engine::Parts) -> engine::Event {
    link(channel, engine::Link::Up { up, parts })
}

fn link(channel: Token, link: engine::Link) -> engine::Event {
    engine::Event::Worker(engine::WorkerInput::Link { channel, link })
}

pub type HostReply = (Box<[u8]>, bool, Box<[u8]>);

/// Ended runs' terminals by outcome bytes, and each typed answer rendered.
#[derive(Hash, Debug, Default)]
pub struct Protocol {
    pub sign_in_sources: BTreeSet<u32>,
    /// The deployment models in numbered execution positions.
    pub(crate) models: Box<[engine::Model]>,
    /// Whole model settings used by internal settings-note decoding.
    pub(crate) catalogue: Box<[core::settings::CatalogueModel]>,
    /// Catalogue replacements for the clients component joined to this world.
    pub catalogues: Vec<Box<[core::settings::CatalogueModel]>>,
    ends: BTreeMap<Box<[u8]>, tasks::End>,
    serial: u64,
    /// Each decided call's typed answer, by its opaque call name, in render order.
    pub answers: Vec<(Box<[u8]>, engine::CallAnswer)>,
    /// The read supplied to the host renderer, after root resolution.
    pub read_forms: BTreeMap<Box<[u8]>, skein_forge::api::Read>,
    pub read_pages: BTreeMap<Box<[u8]>, (u32, u32)>,
    pub read_jobs: BTreeMap<Box<[u8]>, skein_forge::api::JobAttempt>,
    /// The root's render-only asking route, separate from each durable decision.
    pub asks: BTreeMap<Box<[u8]>, engine::AskHow>,
    /// Let a story cut between the durable decision and its rendered answer.
    pub defer_render: bool,
    /// Decode and render opaque worker calls with the application's protocol adapter.
    pub host_calls: bool,
    pub host_replies: Vec<HostReply>,
    /// The `see` answers the root gave, as the root gave them, before they were rendered.
    pub seen: Vec<Box<engine::SeeAnswer>>,
    pub pending_renders: Vec<(ReplyTo, Box<[u8]>)>,
    /// Each account component request the root made.
    pub accounts: Vec<accounts::Request>,
    /// A source whose `Want` the story answers instead of the fake's automatic grant.
    pub defer_grant_for: Option<u32>,
    pub key_failure: Option<accounts::KeyFailure>,
    /// Worker channels that received their program-source inventory.
    pub sources: Vec<Token>,
    /// Core read loads the world answered as gone.
    pub reads: Vec<core::reads::Range>,
    /// List reads held by the scripted worker until the story supplies an answer.
    pub list_reads: std::collections::VecDeque<(Token, u64)>,
}

fn fixture_call(
    channel: Token,
    task: u64,
    attempt: u64,
    name: u64,
    tool: &[u8],
    decoded: engine::CallInput,
) -> engine::Event {
    engine::Event::Worker(engine::WorkerInput::Call {
        channel,
        call: Box::new(engine::IncomingCall {
            start_contract: false,
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: name.to_be_bytes().into(),
            tool: tool.into(),
            input: Box::new([]),
            writes: true,
            deadline: Duration::from_secs(10),
            decoded,
        }),
    })
}

impl Protocol {
    pub const TOOL_CONTRACT: u16 = temper_engine_smith::wire::VERSION;

    pub fn admit(
        &mut self,
        attempt: (Token, u64, u64),
        ask: temper_protocol_worker_wire::v1::Admit,
    ) -> (u64, engine::Event) {
        self.ask_worker(attempt, &temper_protocol_worker_wire::v1::Ask::Admit(Box::new(ask)))
    }

    /// Ask with a fresh link number, as the scripted worker before or after a push.
    pub fn ask_worker(
        &mut self,
        attempt: (Token, u64, u64),
        ask: &temper_protocol_worker_wire::v1::Ask,
    ) -> (u64, engine::Event) {
        self.ask_worker_bytes(attempt, temper_protocol_worker_wire::ask(ask))
    }

    pub fn ask_worker_bytes(
        &mut self,
        (channel, run, attempt): (Token, u64, u64),
        bytes: Box<[u8]>,
    ) -> (u64, engine::Event) {
        self.serial += 1;
        let number = self.serial;
        (
            number,
            up(
                channel,
                host::LinkUp::Ask { run: Token::new(run), attempt: Token::new(attempt), number, bytes },
                engine::Parts::none(),
            ),
        )
    }

    /// A run's call that the world's protocol answers as an undecodable tool.
    pub fn undecodable(&mut self, channel: Token, task: u64, attempt: u64, name: u64) -> engine::Event {
        fixture_call(
            channel,
            task,
            attempt,
            name,
            b"unknown",
            engine::CallInput::Answered(core::SettledAnswer::Host {
                error: true,
                body: b"unknown tool".as_slice().into(),
            }),
        )
    }

    /// A run's call answered successfully by the world's protocol at decode.
    pub fn answered_at_decode(
        &mut self,
        channel: Token,
        task: u64,
        attempt: u64,
        name: u64,
        text: &[u8],
    ) -> engine::Event {
        fixture_call(
            channel,
            task,
            attempt,
            name,
            b"unknown",
            engine::CallInput::Answered(core::SettledAnswer::Host { error: false, body: text.into() }),
        )
    }

    /// A named call already read by the protocol stand.
    pub fn call(&mut self, channel: Token, task: u64, attempt: u64, name: u64, body: engine::Call) -> engine::Event {
        fixture_call(channel, task, attempt, name, b"engine", engine::CallInput::Tool(body))
    }

    #[must_use]
    pub fn arrival(
        &mut self,
        mut event: engine::Event,
        domain: &engine::Domain,
        limits: &engine::Limits,
    ) -> engine::Event {
        if let engine::Event::Worker(engine::WorkerInput::Call { channel, call }) = &mut event
            && let engine::CallInput::Tool(body) = &call.decoded
        {
            let reply = domain.attempt_reply_bound(*channel);
            call.decoded = temper_engine_service_vocabulary::tools::typed(body.clone(), limits, reply);
            return event;
        }
        if let engine::Event::Worker(engine::WorkerInput::Link {
            channel,
            link: engine::Link::Up { up: host::LinkUp::Ask { run, attempt, number, bytes }, .. },
        }) = &event
        {
            let asking = engine::wire::Asking { channel: *channel, run: *run, attempt: *attempt, number: *number };
            return engine::Event::Worker(temper_engine_service_vocabulary::translate::incoming_ask(
                asking,
                bytes,
                &temper_protocol_worker_wire::v1::CEILINGS,
            ));
        }
        let event = if let engine::Event::Worker(engine::WorkerInput::Link {
            channel,
            link: engine::Link::Up { up: up @ (host::LinkUp::Answer { .. } | host::LinkUp::JobAnswer { .. }), parts },
        }) = event
        {
            use core::engine::host::Answer;
            let link = match up {
                host::LinkUp::Answer { run, attempt, answer } if matches!(&answer.ending, host::Ending::Ended { outcome, .. } if self.ends.contains_key(outcome)) =>
                {
                    let end = self.take_end(&answer).expect("the world wrote this outcome");
                    let mut link = domain.decode_answer(run, attempt, Answer::Run(Box::new(answer)), parts);
                    if let engine::Link::Ended { ended, .. } = &mut link
                        && !ended.invalid
                    {
                        ended.end = Some(end);
                    }
                    link
                }
                other => temper_engine_service_vocabulary::tools::answer(domain, other, parts),
            };
            return engine::Event::Worker(engine::WorkerInput::Link { channel, link });
        } else {
            event
        };
        let engine::Event::Worker(engine::WorkerInput::Link {
            channel,
            link: engine::Link::Up { up: up @ host::LinkUp::Call { .. }, parts: _ },
        }) = event
        else {
            return event;
        };
        assert!(self.host_calls, "opaque calls have a protocol decoder in this world");
        let call = temper_engine_service_vocabulary::tools::decode_configured(
            up,
            &self.models,
            &self.catalogue,
            &[],
            limits,
            domain.attempt_reply_bound(channel),
        );
        engine::Event::Worker(engine::WorkerInput::Call { channel, call: Box::new(call) })
    }

    /// Read an opaque call with the service's decoder and the run's configured bounds.
    #[must_use]
    pub fn opaque(domain: &engine::Domain, limits: &engine::Limits, channel: Token, up: host::LinkUp) -> engine::Event {
        let host::LinkUp::Call { run, attempt, .. } = up else { panic!("opaque call") };
        let call = temper_engine_service_vocabulary::tools::decode_configured(
            up,
            domain.models(),
            &domain.catalogue(),
            &domain.repository_identities(run.raw(), attempt.raw()),
            limits,
            domain.attempt_reply_bound(channel),
        );
        engine::Event::Worker(engine::WorkerInput::Call { channel, call: Box::new(call) })
    }

    /// A scripted producer announces the same result form a model would return.
    #[must_use]
    pub fn change_outcome() -> Box<[u8]> {
        use smith_domain_run::outcome::{Change, Declared, Field};
        smith_protocol_translate::encode_result(
            &Declared::Change(Change {
                fields: Box::new([
                    Field { name: b"title".as_slice().into(), value: b"Change".as_slice().into() },
                    Field { name: b"body".as_slice().into(), value: b"pushed".as_slice().into() },
                ]),
            }),
            &smith_charter::CEILINGS,
        )
        .expect("bounded scripted Change outcome")
    }

    /// Read the head part sent beside a scripted result using Temper's worker wire.
    #[must_use]
    pub fn pushed_part(tag: u64, commit: skein_forge::api::Commit) -> engine::Parts {
        use temper_protocol_worker_wire::v1::{self, Record};
        let mut landed = skein_lib::List::with_capacity(1);
        landed.push(v1::Landed { tag, commit, checked: true }).expect("one pushed head");
        let left = v1::Left { replayed: skein_lib::List::with_capacity(0), landed };
        let bytes = left.encode(&v1::CEILINGS).expect("bounded head part");
        let decoded = v1::Left::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("head part decodes");
        temper_engine_service_vocabulary::translate::parts(Some(decoded), None, None)
    }

    /// Read a scripted terminal through the same parts and result translation as the service.
    #[must_use]
    pub fn scripted_end(
        domain: &engine::Domain,
        channel: Token,
        ended: core::engine::host::Ended,
        parts: engine::Parts,
    ) -> (engine::Event, Option<tasks::End>, bool) {
        use core::engine::host::Answer;
        let core::engine::host::Ended { run, attempt, answer, end, .. } = ended;
        let mut link = match answer {
            Answer::Run(answer) if end.is_none() && matches!(answer.ending, host::Ending::Ended { .. }) => {
                temper_engine_service_vocabulary::tools::answer(
                    domain,
                    host::LinkUp::Answer { run, attempt, answer: *answer },
                    parts,
                )
            }
            answer => domain.decode_answer(run, attempt, answer, parts),
        };
        let engine::Link::Ended { ended, .. } = &mut link else { unreachable!("terminal is decoded") };
        if !ended.invalid
            && let Some(end) = end
        {
            ended.end = Some(end);
        }
        let (end, invalid) = (ended.end.clone(), ended.invalid);
        (engine::Event::Worker(engine::WorkerInput::Link { channel, link }), end, invalid)
    }

    /// Read the worker stand's opaque outcome before stepping the root.
    pub fn take_end(&mut self, answer: &host::RunAnswer) -> Option<tasks::End> {
        match &answer.ending {
            host::Ending::Ended { outcome, .. } => self.ends.remove(outcome),
            _ => None,
        }
    }

    /// A run's answer: the hub carries its outcome as opaque bytes, which the
    /// world decodes as `end` at arrival; temper's parts ride beside it.
    pub fn answer(
        &mut self,
        channel: Token,
        task: u64,
        attempt: u64,
        cumulative: u64,
        end: tasks::End,
        parts: engine::Parts,
    ) -> engine::Event {
        self.serial += 1;
        let outcome: Box<[u8]> = self.serial.to_be_bytes().into();
        self.ends.insert(outcome.clone(), end);
        let answer = host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent: cumulative,
            ending: host::Ending::Ended { outcome, work: host::Work { left: None, saved: None } },
        };
        up(channel, host::LinkUp::Answer { run: Token::new(task), attempt: Token::new(attempt), answer }, parts)
    }

    /// Answer the oldest read through the worker link (jig/docs/design/domain/engine/settings-catalogue.md, 2).
    pub fn answer_read(&mut self, outcome: jig_domain_link::ListOutcome) -> engine::Event {
        let (channel, read) = self.list_reads.pop_front().expect("a worker holds the list read");
        up(channel, host::LinkUp::ListRead { read, outcome }, engine::Parts::none())
    }

    /// A job's terminal arrives through the same worker link as a run's answer.
    pub fn answer_job(&mut self, channel: Token, task: u64, attempt: u64, answer: host::JobEnding) -> engine::Event {
        up(
            channel,
            host::LinkUp::JobAnswer { run: Token::new(task), attempt: Token::new(attempt), answer },
            engine::Parts::none(),
        )
    }

    /// Give link readers the same notification that the service sends on the wire.
    #[must_use]
    pub fn wire_output(request: engine::Request) -> engine::Request {
        match request {
            engine::Request::Worker(engine::WorkerRequest::Deliver(engine::Delivery::Host(delivery))) => {
                let delivery = match temper_engine_service_vocabulary::tools::send_host(delivery, usize::MAX) {
                    Ok((channel, down)) => engine::Delivery::Link { channel, down },
                    Err(delivery) => engine::Delivery::Host(delivery),
                };
                engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
            }
            request => request,
        }
    }

    /// Play one root request this layer answers; return any other to the caller.
    ///
    /// # Errors
    /// Returns the request when it is not the protocol layer's to answer.
    #[expect(clippy::too_many_lines, reason = "the protocol fixture routes each root request at one boundary")]
    pub fn play(&mut self, request: engine::Request) -> Result<Vec<engine::Event>, Box<engine::Request>> {
        let request = Self::wire_output(request);
        match request {
            engine::Request::Party(engine::PartyRequest::Catalogue { models }) => {
                self.catalogue.clone_from(&models);
                let highest = models.iter().map(|entry| entry.number).max().unwrap_or(0);
                self.models = vec![engine::Model::hole(); usize::try_from(highest).expect("bounded catalogue")].into();
                for entry in &models {
                    let at = usize::try_from(entry.number - 1).expect("bounded model number");
                    self.models[at] = entry.model.clone();
                }
                self.catalogues.push(models);
                Ok(Vec::new())
            }
            engine::Request::Worker(engine::WorkerRequest::Deliver(engine::Delivery::Link {
                down: host::LinkDown::Relayed { call, answer: host::Relayed::Answer { error, text }, .. },
                ..
            })) if self.host_calls => {
                self.host_replies.push((call, error, text));
                Ok(Vec::new())
            }
            engine::Request::Worker(engine::WorkerRequest::Deliver(engine::Delivery::Link {
                channel,
                down: host::LinkDown::Sources { sources: _ },
            })) => {
                self.sources.push(channel);
                // This scripted worker supplies an empty inventory, including for newly
                // declared sources: no login has been observed on it.
                Ok(vec![up(channel, host::LinkUp::Logins { logins: Box::new([]) }, engine::Parts::none())])
            }
            engine::Request::Worker(engine::WorkerRequest::Deliver(engine::Delivery::Link {
                channel,
                down: host::LinkDown::ReadList { read, .. },
            })) => {
                self.list_reads.push_back((channel, read));
                Ok(Vec::new())
            }
            engine::Request::Worker(engine::WorkerRequest::Host(host_request)) => match *host_request {
                engine::HostRequest::SettingsNote { to, call, body } => {
                    Ok(vec![temper_engine_service_vocabulary::tools::settings_note(to, *call, &body, &self.catalogue)])
                }
            },
            engine::Request::Worker(engine::WorkerRequest::Deliver(engine::Delivery::Host(delivery))) => {
                match *delivery {
                    engine::HostDelivery::Asked { asking, answer, refused_at_fence } => {
                        Ok(vec![engine::Event::Worker(temper_engine_service_vocabulary::translate::asked(
                            asking,
                            answer,
                            refused_at_fence,
                            &temper_protocol_worker_wire::v1::CEILINGS,
                        ))])
                    }
                    engine::HostDelivery::Render { to, name, tool, answer, read, job, page, ask, .. } => {
                        if let Some(read) = &read {
                            self.read_forms.insert(name.clone(), *read.clone());
                        }
                        if self.host_calls {
                            use temper_engine_service_vocabulary::tools;
                            let bounds = temper_engine_smith::ForgeReadBounds::STOCK;
                            let event = match read {
                                Some(read) => tools::render_read(to, &answer, &read, 4096, bounds),
                                None => tools::render(to, &answer, &tool, 4096, bounds),
                            };
                            self.answers.push((name, answer));
                            return Ok(vec![event]);
                        }
                        if let engine::CallAnswer::Decided { .. } = &answer {
                            self.asks.insert(name.clone(), ask);
                        }
                        if let Some(job) = job {
                            self.read_jobs.insert(name.clone(), job);
                        }
                        if let Some(page) = page {
                            self.read_pages.insert(name.clone(), page);
                        }
                        self.answers.push((name.clone(), answer));
                        if self.defer_render {
                            self.pending_renders.push((to, name));
                            Ok(Vec::new())
                        } else {
                            Ok(vec![rendered(to, name)])
                        }
                    }
                    engine::HostDelivery::See { to, line, from, page, answer } if self.host_calls => {
                        let rendered = temper_engine_smith::see_answer(
                            &line,
                            from,
                            page.as_ref(),
                            &answer,
                            &self.catalogue,
                            4096,
                            temper_engine_smith::ForgeReadBounds::STOCK,
                        );
                        let event = engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
                            to,
                            answer: core::SettledAnswer::Host { error: rendered.error(), body: rendered.text().into() },
                        });
                        self.seen.push(answer);
                        Ok(vec![event])
                    }
                    engine::HostDelivery::Ways { to, from, room, answer } if self.host_calls => {
                        Ok(vec![temper_engine_service_vocabulary::tools::render_ways(to, &answer, from, room)])
                    }
                    other @ (engine::HostDelivery::FileAskRefused { .. }
                    | engine::HostDelivery::Settings { .. }
                    | engine::HostDelivery::Ways { .. }
                    | engine::HostDelivery::See { .. }
                    | engine::HostDelivery::Message { .. }
                    | engine::HostDelivery::Answer { .. }) => Err(Box::new(engine::Request::Worker(
                        engine::WorkerRequest::Deliver(engine::Delivery::Host(Box::new(other))),
                    ))),
                }
            }
            // Internal core walks use the real store, not the party-read script.
            engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load {
                load,
                range: engine_store::Range::Read(range),
            })) if range.party != 0 => {
                self.reads.push(*range);
                Ok(vec![engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded {
                    load,
                    result: engine_store::Answer::Failed(engine_store::Failure::Gone),
                }))])
            }
            engine::Request::Account(request) => {
                let answer = self.account(&request);
                self.accounts.push(request);
                Ok(answer)
            }
            other @ (engine::Request::Store(_)
            | engine::Request::Worker(_)
            | engine::Request::Party(_)
            | engine::Request::Forge { .. }
            | engine::Request::LimitSettingsCommitted { .. }
            | engine::Request::ForgeKept(_)
            | engine::Request::ForgeGone { .. }
            | engine::Request::ChoosePlace { .. }
            | engine::Request::BoxGroup { .. }
            | engine::Request::PlaygroundActs { .. }
            | engine::Request::ResetAct { .. }
            | engine::Request::BoxRemove { .. }
            | engine::Request::Connect { .. }
            | engine::Request::Replace { .. }
            | engine::Request::Manifest { .. }
            | engine::Request::AdoptAccess { .. }
            | engine::Request::WelcomeRepository { .. }
            | engine::Request::Reachable { .. }
            | engine::Request::LinkStart { .. }
            | engine::Request::LinkFinish { .. }
            | engine::Request::Install { .. }
            | engine::Request::Accept { .. }
            | engine::Request::EraseCarried { .. }
            | engine::Request::MakingCopied { .. }
            | engine::Request::SetUp { .. }
            | engine::Request::Bound { .. }
            | engine::Request::Setup { .. }
            | engine::Request::ToChild(_)
            | engine::Request::Busy(_)
            | engine::Request::Unsettled(_)
            | engine::Request::Restarting { .. }
            | engine::Request::Start { .. }
            | engine::Request::StartRefused { .. }
            | engine::Request::LayPlayground(_)
            | engine::Request::Drained
            | engine::Request::Stop) => Err(Box::new(other)),
        }
    }

    /// The scripted account component's answer to one accounts request.
    fn account(&self, request: &accounts::Request) -> Vec<engine::Event> {
        match request {
            accounts::Request::Signing(accounts::Signing::Keep { source, .. }) => match self.key_failure {
                Some(why) => {
                    vec![engine::Event::Account(accounts::Event::Component(accounts::FromComponent::KeepFailed {
                        account: *source,
                        why,
                    }))]
                }
                None => vec![granted(*source, 1, false)],
            },
            accounts::Request::Component(accounts::ToComponent::Want { account }) => {
                if self.defer_grant_for == Some(*account) {
                    Vec::new()
                } else {
                    vec![granted(*account, 1, self.sign_in_sources.contains(account))]
                }
            }
            accounts::Request::Component(accounts::ToComponent::Rejected { account, generation }) => {
                vec![granted(*account, generation + 1, self.sign_in_sources.contains(account))]
            }
            accounts::Request::Component(accounts::ToComponent::Release { .. } | accounts::ToComponent::Close)
            | accounts::Request::Programs { .. }
            | accounts::Request::CancelUsage { .. }
            | accounts::Request::ReadUsage { .. }
            | accounts::Request::ReadList { .. }
            | accounts::Request::CheckProgram { .. }
            | accounts::Request::SignOutProgram { .. }
            | accounts::Request::Granted { .. }
            | accounts::Request::Save { .. }
            | accounts::Request::Erase { .. }
            | accounts::Request::Signing(_)
            | accounts::Request::Answer { .. }
            | accounts::Request::Closed => Vec::new(),
        }
    }
}

fn granted(account: u32, generation: u64, sign_in: bool) -> engine::Event {
    engine::Event::Account(accounts::Event::Component(accounts::FromComponent::Granted {
        form: Form::Credential(if sign_in { Scheme::Bearer } else { Scheme::Key }),
        account,
        generation,
        valid: Duration::from_secs(3600),
    }))
}

fn rendered(to: ReplyTo, name: Box<[u8]>) -> engine::Event {
    engine::Event::Worker(engine::WorkerInput::RenderedHostCall {
        to,
        answer: core::SettledAnswer::Host { error: false, body: name },
    })
}
