//! The reference's assignments and root events around the workers' host (protocol/service-parts.md, 1.3).
use crate::{tools, values::Values};
use alloc::boxed::Box;
use jig_domain_host as host;
use jig_protocol_config::{self as config, Problems};
use jig_protocol_engine_workers as kit;
use jig_protocol_worker_wire as wire;
use jig_test_domain as root;
use skein_io as io;
use skein_lib::{List, Queue, Time, Token};
#[derive(Debug)]
pub(super) struct Workers {
    pub(super) host: kit::host::Workers,
    deployment: [u8; 16],
    charter_bytes: u64,
    endpoints: List<jig_protocol_charter::EndpointName>,
}
/// Immutable channel setup; each reader starts with empty peer caches.
#[derive(Debug)]
pub(super) struct PreparedHost {
    schema: skein_channel::Schema,
    wires: kit::PreparedWires,
}
impl PreparedHost {
    pub(super) fn new(limits: &kit::Limits) -> Result<Self, Problems> {
        let schema = kit::limits::schema(limits).ok_or(kit::host::invalid(config::What::Bound))?;
        let wires = kit::PreparedWires::new(wire::spoken(&[]), application(), &[])
            .or(Err(kit::host::invalid(config::What::Bound)))?;
        Ok(Self { schema, wires })
    }
    pub(super) fn fresh(&self) -> Self {
        Self { schema: self.schema.clone(), wires: self.wires.fresh() }
    }
}
fn application() -> wire::Application {
    wire::Application::opaque(List::with_capacity(0))
}
impl Workers {
    pub fn new(
        config: &config::Engine,
        deployment: [u8; 16],
        limits: &kit::Limits,
        prepared: Option<PreparedHost>,
    ) -> Result<Self, Problems> {
        let tokens = kit::host::Tokens {
            listeners: crate::tokens::WORKER_LISTENERS,
            connections: crate::tokens::WORKER_CONNECTIONS,
        };
        let mut host = match prepared {
            Some(PreparedHost { schema, wires }) => {
                kit::host::Workers::with_prepared_wires(config, tokens, limits, schema, wires)
            }
            None => kit::host::Workers::new(config, tokens, application(), limits, &[]),
        }?;
        let mut limits_by_name = List::with_capacity(wire::CEILINGS.figures_limits);
        for (name, value) in &config::overrides::list(&config.limits) {
            limits_by_name.push(wire::Limit { name: name.as_bytes().into(), value: *value }).expect("uncapped limits");
        }
        let agents = wire::Agents { profile: List::with_capacity(0), endpoints: List::with_capacity(0) };
        let figures = wire::Figures { places: 0, limits: limits_by_name, agents };
        host.down(Time::ZERO, kit::Event::Figures { figures });
        let mut endpoints = List::with_capacity(u32::try_from(config.llm.endpoints.len()).expect("endpoint count"));
        for endpoint in &config.llm.endpoints {
            endpoints
                .push(jig_protocol_charter::EndpointName {
                    number: endpoint.number,
                    name: endpoint.name.clone(),
                    dialect: endpoint.dialect,
                })
                .expect("endpoint count");
        }
        Ok(Self { host, deployment, charter_bytes: u64::from(limits.sizes.charter), endpoints })
    }
    pub fn down(&mut self, now: Time, event: kit::Event, calls: &mut tools::Tools, events: &mut Queue<root::Event>) {
        self.host.down(now, event);
        self.pull(calls, events);
    }
    pub fn assignment(
        &mut self,
        now: Time,
        channel: Token,
        value: root::Assignment,
        values: &Values,
        calls: &mut tools::Tools,
        events: &mut Queue<root::Event>,
    ) {
        let (task, attempt) = (value.task, value.attempt);
        match self.encoded_assignment(now, channel, value, values) {
            Some(event) => self.down(now, event, calls, events),
            None => events.push(root::Event::Answer {
                channel,
                task,
                attempt,
                cumulative: 0,
                read: None,
                refused: Box::default(),
                end: jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Invalid),
            }),
        }
    }
    pub fn encoded_assignment(
        &self,
        now: Time,
        channel: Token,
        value: root::Assignment,
        values: &Values,
    ) -> Option<kit::Event> {
        // A missing endpoint binding or an invalid field (for example,
        // non-UTF-8 text) still prevents encoding after the room check.
        let assignment = tools::charter(value, self.endpoints.as_slice(), &self.deployment)?;
        // Provider lists can update the catalogue inside the core without
        // an application refusal. Keep the room backstop for such settings.
        if skein_lib::len_u64(assignment.assignment.charter.len()) > self.charter_bytes {
            return None;
        }
        Some(delivery(now, channel, host::LinkDown::Assign { assignment }, values))
    }
    pub fn model_given(&self, given: jig_domain_core::engine::host::GivenModel) -> host::LinkDown {
        let jig_domain_core::engine::host::GivenModel { run, attempt, call, model, account } = given;
        let llm = jig_protocol_charter::given_model(model, account);
        let answer = match jig_protocol_charter::encode_llm(llm, self.endpoints.as_slice()) {
            Some(bytes) => host::ModelAnswer::Llm(bytes),
            None => host::ModelAnswer::Refused(b"model record could not be encoded".as_slice().into()),
        };
        host::LinkDown::ModelGiven { run, attempt, call, answer }
    }
    pub fn send(
        &mut self,
        now: Time,
        channel: Token,
        down: host::LinkDown,
        values: &Values,
        calls: &mut tools::Tools,
        events: &mut Queue<root::Event>,
    ) {
        self.down(now, delivery(now, channel, down, values), calls, events);
    }
    pub fn up(
        &mut self,
        now: Time,
        event: io::Event,
        calls: &mut tools::Tools,
        events: &mut Queue<root::Event>,
    ) -> bool {
        let seen = self.host.up(now, event);
        self.pull(calls, events);
        match seen {
            kit::host::Seen::Taken | kit::host::Seen::ListenerClosed { .. } => true,
            kit::host::Seen::Unknown => false,
        }
    }
    pub fn iterate(&mut self, now: Time, calls: &mut tools::Tools, events: &mut Queue<root::Event>) {
        self.host.iterate(now);
        self.pull(calls, events);
    }
    pub fn abort(&mut self, now: Time, calls: &mut tools::Tools, events: &mut Queue<root::Event>) {
        self.host.abort(now);
        self.pull(calls, events);
    }
    pub fn close(&mut self, now: Time, calls: &mut tools::Tools, events: &mut Queue<root::Event>) {
        self.host.close(now);
        self.pull(calls, events);
    }
    fn pull(&mut self, calls: &mut tools::Tools, events: &mut Queue<root::Event>) {
        for _ in 0..self.host.pending() {
            match self.host.output() {
                Some(kit::host::Output::Convert) => {
                    let answer = match self.host.converting() {
                        Some(waiting) => {
                            assert!(
                                jig_protocol_worker_wire::owns(waiting.wire),
                                "the test service declares no application converters"
                            );
                            let mut out = skein_lib::Buffer::with_capacity(waiting.bound);
                            match jig_protocol_worker_wire::convert(
                                waiting.mode,
                                &waiting.from,
                                &waiting.to,
                                waiting.value,
                                &mut out,
                            ) {
                                Ok(()) => Ok(out.to_boxed()),
                                Err(refusal) => Err(refusal),
                            }
                        }
                        None => Ok(Box::<[u8]>::default()),
                    };
                    self.host.converted(self.host.now(), answer);
                }
                Some(kit::host::Output::Hello { channel, worker, hello }) => {
                    events.push(root::Event::Link { channel, link: root::link::Event::Hello { worker, hello } });
                }
                Some(kit::host::Output::Up { channel, up, parts }) => {
                    drop(parts);
                    events.push(root::Event::Link { channel, link: calls.arrival(channel, up) });
                }
                Some(kit::host::Output::Lost { channel }) => {
                    events.push(root::Event::Link { channel, link: root::link::Event::Lost });
                }
                Some(kit::host::Output::Unsent { channel, unsent, .. }) => {
                    if unsent.mismatches() {
                        events.push(root::Event::Link { channel, link: root::link::Event::Mismatch });
                    }
                }
                Some(
                    kit::host::Output::FiguresTaken { .. }
                    | kit::host::Output::Unpaused { .. }
                    | kit::host::Output::Told { .. }
                    | kit::host::Output::Opened { .. }
                    | kit::host::Output::Refused { .. }
                    | kit::host::Output::Unread { .. }
                    | kit::host::Output::Ended { .. },
                )
                | None => {}
            }
        }
    }
}

fn delivery(now: Time, channel: Token, down: host::LinkDown, values: &Values) -> kit::Event {
    let values = values.grants(kit::host::grants(&down), now);
    kit::Event::Down { channel, down, parts: Box::default(), values }
}
