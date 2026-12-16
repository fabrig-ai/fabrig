//! The worker routes each child output before returning (domain/hosts/README.md, section 4).
use crate::{
    Encodable, Encoded, Event, Limits, Request,
    hand_out::{Finish, Pending},
    jobs::{self, Jobs},
    translate,
    workspace::Workspace,
};
use alloc::boxed::Box;
use host::{AgentActivity, Event as HubEvent, FromAgent};
use jig_domain_host as host;
use jig_domain_link::Phase;
use skein_lib::{Env, Map, Queue, Time, Token};
use smith_host_domain as smith;

/// A hand-off goes to the hub or a capability, back, and at most once
/// more back and forth (the worker's design, 3): rounds enough for that.
const HAND_OFF_ROUNDS: u32 = 4;

#[derive(Debug)]
pub(crate) struct Call {
    owner: Token,
    agent: Token,
    callback: Token,
    deadline: Time,
    ask: Option<smith::Ask>,
    name: Option<Box<[u8]>>,
    withdrawn: bool,
    delivered: Option<smith::Delivery>,
    delivery: bool,
}

impl Call {
    fn new(owner: Token, agent: Token, callback: Token, deadline: Time, ask: smith::Ask) -> Self {
        let delivery = match &ask {
            smith::Ask::Save | smith::Ask::Deliver { .. } => true,
            smith::Ask::Host { .. } | smith::Ask::Model { .. } => false,
        };
        Self {
            owner,
            agent,
            callback,
            deadline,
            ask: Some(ask),
            name: None,
            withdrawn: false,
            delivered: None,
            delivery,
        }
    }
}

#[derive(Debug)]
pub struct Domain {
    hub: host::Hub,
    agent: smith::Domain,
    agents: Map<Token, Token>,
    calls: Map<(Token, Token), Call>,
    pending: Queue<Pending>,
    gone: Map<Token, Box<[u8]>>,
    hub_out: Queue<host::Request>,
    agent_out: Queue<smith::Output>,
    workspace: Workspace,
    jobs: Option<Jobs>,
    stopping: bool,
    drain_deadline: Option<Time>,
}

impl Domain {
    #[must_use]
    pub fn new(limits: &Limits) -> Self {
        assert!(crate::valid(limits), "worker child bounds are representable");
        Self {
            hub: host::Hub::new(&limits.hub),
            agent: smith::Domain::new(&limits.agent),
            agents: Map::with_capacity(limits.hub.slots),
            calls: Map::with_capacity(limits.hub.slots.checked_mul(limits.agent.calls).expect("validated calls")),
            pending: Queue::uncapped(),
            gone: Map::with_capacity(limits.hub.slots),
            hub_out: Queue::uncapped(),
            agent_out: Queue::uncapped(),
            workspace: Workspace::new(limits.hub.slots),
            jobs: None,
            stopping: false,
            drain_deadline: None,
        }
    }

    /// Enable the test application's scripted job before opening the link.
    pub fn enable_scripted_jobs(&mut self, limits: &Limits) {
        self.jobs = Some(Jobs::new(limits.hub.slots));
    }

    fn ready_job(&self) -> Option<Token> {
        self.jobs.as_ref()?.ready()
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        [self.agent.next_deadline(), self.hub.next_deadline(), self.drain_deadline].into_iter().flatten().min()
    }

    pub fn reclaim(&mut self) {
        self.hub.reclaim();
        self.agent.reclaim();
    }

    /// Entries still being routed or awaiting a payload hand-out return.
    #[must_use]
    pub fn backlog(&self) -> u64 {
        u64::from(self.hub_out.len())
            .saturating_add(u64::from(self.agent_out.len()))
            .saturating_add(u64::from(self.pending.len()))
    }

    #[must_use]
    pub fn holds_grant(&self, account: u32, generation: u64) -> bool {
        self.hub.holds_grant(account, generation)
    }

    #[must_use]
    pub fn hosted(&self) -> u32 {
        self.hub.hosted()
    }

    #[must_use]
    pub fn work_pending(&self) -> bool {
        self.hub.is_ready()
            || !self.hub_out.is_empty()
            || !self.agent_out.is_empty()
            || self.ready_job().is_some()
            || self.stopping_ready()
    }

    /// Whether source checks are due; they wait independently of admitted timer work.
    #[must_use]
    pub fn sources_due(&self, now: Time) -> bool {
        host::sources_due(&self.hub, now)
    }

    /// Whether the event must stay behind this held entrance (domain/hosts/README.md, 4).
    #[must_use]
    pub fn must_follow(&self, held: &Event, event: &Event) -> bool {
        crate::admission::must_follow(self, held, event)
    }

    pub(crate) fn process_agent(&self, owner: Token) -> Option<Token> {
        self.agents.get(&owner).copied()
    }

    fn stopping_ready(&self) -> bool {
        self.stopping
            && self.hub.sources_settled()
            && self.hub.hosted() == 0
            && self.agent.agents() == 0
            && self.pending.is_empty()
            && self.hub.retained_turns() == 0
    }

    #[must_use]
    pub fn delivery(&self, workspace: Token) -> Option<&crate::Content> {
        self.workspace.contents.get(&workspace)?.as_ref()
    }
}

pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::Source(event) => hub(domain, env, *event),
        Event::Link(link) => hub(domain, env, HubEvent::Down(link)),
        Event::Ready => hub(
            domain,
            env,
            HubEvent::Opened {
                application: Box::new([]),
                jobs: if domain.jobs.is_some() { Box::new([jobs::BOUND]) } else { Box::default() },
                stop_bound: env.limits.stop_bound,
                workstreams: env.limits.workstreams.clone(),
                bounds: env.limits.bounds.clone(),
            },
        ),
        Event::Lost => hub(domain, env, HubEvent::LinkLost),
        Event::GracePassed => {
            hub(domain, env, HubEvent::CancelAll { reason: host::Reason::Contact });
            if domain.stopping {
                domain.hub.give_up_turns();
            }
        }
        Event::Drain => {
            if !domain.stopping {
                domain.stopping = true;
                domain.drain_deadline = Some(env.now.saturating_add(env.limits.drain));
                hub(domain, env, HubEvent::Drain);
            }
        }
        Event::Shutdown => {
            domain.stopping = true;
            domain.drain_deadline = None;
            hub(domain, env, HubEvent::CancelAll { reason: host::Reason::Shutdown });
        }
        Event::Resend { run, attempt, turn } => {
            if let Some(up) = domain.hub.turn(run, attempt, turn) {
                out.push(Request::Link(host::LinkUp::Turn { run, attempt, turn: up }));
            }
        }
        Event::ResendOutput { run, attempt, output } => {
            if let Some(output) = domain.hub.output(run, attempt, output) {
                out.push(Request::Link(host::LinkUp::Output { run, attempt, output }));
            }
        }
        Event::ResendPart { run, attempt, part } => {
            if let Some(part) = domain.hub.part(run, attempt, part) {
                out.push(Request::Link(host::LinkUp::Part { run, attempt, part }));
            }
        }
        Event::RelayCancelled { run, attempt, call } => {
            hub(domain, env, HubEvent::RelayCancelled { run, attempt, call });
        }
        Event::Process(event) => agent(domain, env, smith::Input::Process(*event)),
        Event::Live { agent: source, piece } => {
            let mut owner = None;
            for (client, agent) in &domain.agents {
                if *agent == source {
                    owner = Some(*client);
                    break;
                }
            }
            if let Some(owner) = owner {
                agent(domain, env, smith::Input::Process(smith::process::Event::Progress { owner: source }));
                hub(domain, env, HubEvent::Agent(FromAgent::Piece { owner, piece }));
            }
        }
        Event::Decoded { agent: owner, start } => decoded(domain, env, owner, start),
        Event::Encoded { owner, encoded: value } => {
            encoded(domain, env, owner, value);
            if !hand_out_pending(domain, owner)
                && let Some(detail) = domain.gone.remove(&owner)
            {
                gone(domain, env, owner, detail);
            }
        }
        Event::Activity { owner, activity } => {
            if let Some(activity) = activity {
                hub(domain, env, HubEvent::Agent(FromAgent::Activity { owner, activity }));
            }
        }
        Event::Checks => host::fire_sources(&mut domain.hub, &hub_env(env), &mut domain.hub_out),
        Event::Timer => {
            if let Some(deadline) = domain.drain_deadline
                && deadline <= env.now
            {
                domain.drain_deadline = None;
                let event = if domain.stopping {
                    HubEvent::CancelAll { reason: host::Reason::Shutdown }
                } else {
                    HubEvent::DrainPassed
                };
                hub(domain, env, event);
            }
            host::resume_runs(&mut domain.hub, &hub_env(env), &mut domain.hub_out);
            smith::fire(&mut domain.agent, &agent_env(env), &mut domain.agent_out);
            tell_job(domain, env);
        }
    }
    route(domain, env, out);
}

fn tell_job(domain: &mut Domain, env: &Env<Limits>) {
    let Some(owner) = domain.ready_job() else { return };
    if let Some(output) = domain.jobs.as_mut().expect("ready jobs").tell(owner) {
        hub(domain, env, HubEvent::Job(output));
    } else {
        hub(domain, env, HubEvent::Job(jobs::finished(owner)));
        hub(domain, env, HubEvent::Job(host::FromJob::Gone { owner, detail: Box::new([]) }));
    }
}

pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    step(domain, env, Event::Timer, out);
}

fn hub_env(env: &Env<Limits>) -> Env<host::Limits> {
    env.with(env.limits.hub)
}
fn agent_env(env: &Env<Limits>) -> Env<smith::Limits> {
    env.with(env.limits.agent)
}
fn hub(domain: &mut Domain, env: &Env<Limits>, event: HubEvent) {
    host::step(&mut domain.hub, &hub_env(env), event, &mut domain.hub_out);
}
fn agent(domain: &mut Domain, env: &Env<Limits>, event: smith::Input) {
    smith::step(&mut domain.agent, &agent_env(env), event, &mut domain.agent_out);
}
fn parent(domain: &mut Domain, env: &Env<Limits>, event: smith::parent::Event) {
    agent(domain, env, smith::Input::Parent(event));
}

fn decoded(domain: &mut Domain, env: &Env<Limits>, owner: Token, start: Result<Box<smith::Start>, host::Undecoded>) {
    let Some(hosting) = domain.hub.hosting(owner) else { return };
    if hosting.phase != Phase::Starting {
        hub(domain, env, HubEvent::Agent(FromAgent::Gone { owner, detail: Box::new([]) }));
        return;
    }
    match start {
        Ok(start) => {
            hub(
                domain,
                env,
                HubEvent::Agent(FromAgent::Decoded { owner, contract: start.charter.value().grants.contract }),
            );
            parent(domain, env, smith::parent::Event::Spawn { client: owner, start: *start });
        }
        Err(host::Undecoded::Version(mismatch)) => {
            hub(domain, env, HubEvent::Agent(FromAgent::StartVersion { owner, mismatch }));
        }
        Err(invalid) => {
            let cause = match &invalid {
                host::Undecoded::Version(_) => unreachable!("version handled above"),
                host::Undecoded::Transcript => host::StartCause::Transcript,
                host::Undecoded::Charter | host::Undecoded::Evidence | host::Undecoded::CallName => {
                    host::StartCause::Other
                }
            };
            let why: &[u8] = match invalid {
                host::Undecoded::Version(_) => unreachable!("version handled above"),
                host::Undecoded::Charter | host::Undecoded::Evidence => b"charter",
                host::Undecoded::Transcript => b"transcript",
                host::Undecoded::CallName => b"call name",
            };
            hub(domain, env, HubEvent::Agent(FromAgent::StartRefused { owner, why: Box::from(why), cause }));
        }
    }
}

fn route(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..HAND_OFF_ROUNDS {
        for _ in 0..domain.hub_out.len() {
            let request = domain.hub_out.pop().expect("hub output count");
            down(domain, env, request, out);
        }
        for _ in 0..domain.agent_out.len() {
            let request = domain.agent_out.pop().expect("agent output count");
            match request {
                smith::Output::Process(request) => out.push(Request::Process(Box::new(request))),
                smith::Output::Parent(request) => up(domain, env, request, out),
            }
        }
    }
    for _ in 0..env.limits.hub.told {
        let Some(activity) = domain.hub.pop_activity() else { break };
        out.push(Request::Link(activity));
    }
    assert!(
        domain.hub_out.is_empty() && domain.agent_out.is_empty(),
        "child hand-offs finish before the next entrance"
    );
    if domain.stopping_ready() {
        out.push(Request::Stop);
        domain.stopping = false;
        domain.drain_deadline = None;
    }
}

fn down(domain: &mut Domain, env: &Env<Limits>, request: host::Request, out: &mut Queue<Request>) {
    match request {
        host::Request::Asked { run, attempt, number, answer } => {
            out.push(Request::Asked { run, attempt, number, answer });
        }
        host::Request::ReadUsage { read, source } => out.push(Request::ReadUsage { read, source }),
        host::Request::ReadList { read, endpoint, grant } => out.push(Request::ReadList { read, endpoint, grant }),
        host::Request::CancelRead { read } => out.push(Request::CancelRead { read }),
        host::Request::Job(job) => {
            let answer = match &mut domain.jobs {
                Some(jobs) => jobs.receive(job),
                None => job.refused(),
            };
            if let Some(answer) = answer {
                hub(domain, env, HubEvent::Job(answer));
            }
        }
        host::Request::DeliverJob { owner, .. } => hub(
            domain,
            env,
            host::Event::Delivered {
                owner,
                delivery: host::Delivery { outcome: host::DeliveryOutcome::Refused, changed: false, left: owner },
            },
        ),
        host::Request::Agent(request) => to_agent(domain, env, request, out),
        host::Request::Source { owner, name, operation, deadline } => {
            out.push(Request::Source { owner, name, operation, deadline });
        }
        host::Request::SourceFault => out.push(Request::SourceFault),
        host::Request::Paused { state } => {
            domain.drain_deadline = if state == jig_domain_link::PauseState::Draining {
                Some(env.now.saturating_add(env.limits.drain))
            } else {
                None
            };
        }
        host::Request::Up(up) => out.push(Request::Link(up)),
        host::Request::Hello { hello } => {
            out.push(Request::Hello(hello));
            for index in 0..domain.hub.retained_turns() {
                if let Some(turn) = domain.hub.turn_at(index) {
                    out.push(Request::Link(turn));
                }
            }
            for index in 0..domain.hub.retained_outputs() {
                if let Some(output) = domain.hub.output_at(index) {
                    out.push(Request::Link(output));
                }
            }
            for index in 0..domain.hub.kept_answers() {
                if let Some(answer) = domain.hub.answer_at(index) {
                    out.push(Request::Link(answer));
                }
            }
        }
        host::Request::CancelRelay { run, attempt, call } => out.push(Request::CancelRelay { run, attempt, call }),
        host::Request::Prepare { owner, workspace: _ } => {
            let event = domain.workspace.prepare(owner);
            hub(domain, env, event);
        }
        host::Request::Abort { owner } => hub(
            domain,
            env,
            HubEvent::Unprepared { owner, failure: host::Preparation::Transient, detail: Box::new([]) },
        ),
        host::Request::DeliverUnchecked { owner, workspace, .. } => {
            delivered(domain, env, owner, workspace, Box::new([]), Box::new([]));
        }
        host::Request::Deliver { owner, workspace, title, body, .. } => {
            delivered(domain, env, owner, workspace, title, body);
        }
        host::Request::Save { owner, workspace: _ } | host::Request::FinishWorkspace { owner, workspace: _ } => {
            hub(domain, env, HubEvent::Saved { owner, at: None });
        }
        host::Request::Release { workspace } => domain.workspace.release(workspace),
    }
}

fn to_agent(domain: &mut Domain, env: &Env<Limits>, request: host::ToAgent, out: &mut Queue<Request>) {
    let event = match request {
        host::ToAgent::Start { owner, start } => {
            let run = domain.hub.hosting(owner).expect("hosted start").run;
            out.push(Request::Decode { agent: owner, run, start });
            return;
        }
        host::ToAgent::Message { agent, name, sender, words, finish_requested } => {
            smith::parent::Event::Message { agent, name, label: sender, text: words, finish_requested }
        }
        host::ToAgent::Renewals { agent: _, held } => smith::parent::Event::Renewals { held },
        host::ToAgent::Acknowledge { agent, turn } => smith::parent::Event::Acknowledge { agent, turn },
        host::ToAgent::AcknowledgePart { agent, number } => smith::parent::Event::AcknowledgePart { agent, number },
        host::ToAgent::Drain { agent, grace } => smith::parent::Event::Drain { agent, grace },
        host::ToAgent::Cancel { agent } => smith::parent::Event::Stop { agent },
        host::ToAgent::Grant { agent, grant } => {
            let Some(grant) = translate::grant(grant) else { return };
            smith::parent::Event::Grant { agent, grant }
        }
        host::ToAgent::Answer { agent, call: name, answer: reply } => {
            let mut key = None;
            for (at, call) in &domain.calls {
                if call.agent == agent && call.name.as_deref() == Some(name.as_ref()) {
                    key = Some(*at);
                    break;
                }
            }
            let Some(key) = key else { return };
            let mut call = domain.calls.remove(&key).expect("owned callback");
            let reply = match reply {
                host::CallAnswer::Relayed { error, text } => smith::Reply::Host { error, body: text },
                host::CallAnswer::Delivered(_) => {
                    smith::Reply::Delivery(call.delivered.take().expect("workspace terminal"))
                }
                host::CallAnswer::Model(_) | host::CallAnswer::Unavailable => smith::Reply::Unavailable,
                host::CallAnswer::Withdrawn => smith::Reply::Withdrawn,
                host::CallAnswer::Unsent => smith::Reply::Unsent,
                host::CallAnswer::Busy => smith::Reply::Busy,
            };
            smith::parent::Event::Answer { agent, call: call.callback, reply }
        }
    };
    parent(domain, env, event);
}

#[expect(clippy::too_many_lines, reason = "exhaustive smith parent notice handling for the test worker")]
fn up(domain: &mut Domain, env: &Env<Limits>, request: smith::parent::Request, out: &mut Queue<Request>) {
    match request {
        smith::parent::Request::Started { client, agent } => {
            let old = domain.agents.insert(client, agent).expect("the hub bounds agents");
            assert!(old.is_none(), "one started agent per hosted owner");
        }
        smith::parent::Request::Admitted { client } => {
            let agent = *domain.agents.get(&client).expect("started before admitted");
            hub(domain, env, HubEvent::Agent(FromAgent::Started { owner: client, agent }));
        }
        smith::parent::Request::Part { client, part } => {
            domain.pending.push(Pending::Part { owner: client });
            out.push(Request::Encode { owner: client, value: Encodable::Part(part) });
        }
        smith::parent::Request::Turn { client, turn } => {
            domain.pending.push(Pending::Turn { owner: client });
            out.push(Request::Encode { owner: client, value: Encodable::Turn(turn) });
        }
        smith::parent::Request::Called { client, logical_run: _, call, name, deadline, ask } => {
            let agent = *domain.agents.get(&client).expect("admitted call");
            let old = domain
                .calls
                .insert((client, call), Call::new(client, agent, call, deadline, ask))
                .expect("Smith bounds callbacks");
            assert!(old.is_none(), "one callback right");
            domain.pending.push(Pending::Call { owner: client, call });
            out.push(Request::Encode { owner: client, value: Encodable::CallName(name) });
        }
        smith::parent::Request::Withdrawn { client, call } => {
            if let Some(call) = domain.calls.get_mut(&(client, call)) {
                call.withdrawn = true;
                if let Some(name) = &call.name {
                    let name = name.clone();
                    hub(domain, env, HubEvent::Agent(FromAgent::Withdrawn { owner: client, call: name }));
                }
            }
        }
        smith::parent::Request::Answered { client, answer, detail: _ } => {
            let finish = Finish::of(&answer.result);
            domain.pending.push(Pending::Result {
                owner: client,
                turns: answer.turns,
                spent: answer.spent,
                read: answer.read,
                finish,
            });
            out.push(Request::Encode { owner: client, value: Encodable::Result(answer.result) });
        }
        smith::parent::Request::Told { client, body } => out.push(Request::Fact { owner: client, body }),
        smith::parent::Request::Waiting { client, read: _ } => {
            hub(domain, env, HubEvent::Agent(FromAgent::Yielded { owner: client }));
        }
        smith::parent::Request::Long { client, operation, span } => {
            let activity = AgentActivity::Long { operation: translate::operation(operation), span };
            hub(domain, env, HubEvent::Agent(FromAgent::Activity { owner: client, activity }));
        }
        smith::parent::Request::LongDone { client } => {
            hub(domain, env, HubEvent::Agent(FromAgent::Activity { owner: client, activity: AgentActivity::LongDone }));
        }
        smith::parent::Request::Unauthorized { client, account, generation } => {
            hub(domain, env, HubEvent::Agent(FromAgent::Unauthorized { owner: client, account, generation }));
        }
        // A later change of this goal relays usage; the hub has no usage notice yet.
        smith::parent::Request::Prepared { .. }
        | smith::parent::Request::Background { .. }
        | smith::parent::Request::BackgroundEnded { .. }
        | smith::parent::Request::Usage { .. }
        | smith::parent::Request::Signalled { .. } => {}
        smith::parent::Request::Limited { client, account, reset } => {
            hub(domain, env, HubEvent::Agent(FromAgent::Limited { owner: client, account, reset }));
        }
        smith::parent::Request::Refused { client, account, code, reason } => {
            hub(domain, env, HubEvent::Agent(FromAgent::AccountRefused { owner: client, account, code, reason }));
        }
        smith::parent::Request::Faulted { client, fault } => {
            hub(domain, env, HubEvent::Agent(FromAgent::Faulted { owner: client, fault: translate::fault(fault) }));
        }
        smith::parent::Request::MessageRefused { client, name, reason } => {
            hub(
                domain,
                env,
                HubEvent::Agent(FromAgent::Refused { owner: client, name, reason: translate::refusal(reason) }),
            );
        }
        smith::parent::Request::Unread { client, names } => {
            if let Some(hosting) = domain.hub.hosting(client)
                && hosting.phase != Phase::Starting
            {
                for name in names {
                    hub(
                        domain,
                        env,
                        HubEvent::Agent(FromAgent::Refused {
                            owner: client,
                            name,
                            reason: host::MessageRefusal::Ending,
                        }),
                    );
                }
            }
        }
        smith::parent::Request::Gone { client, end, detail } => ended(domain, env, client, end, detail),
    }
}

fn model_unoffered(model: &[u8]) -> smith::Reply {
    let prefix = b"model ";
    let suffix = b": this host gives no model";
    let mut words = skein_lib::Writer::new(prefix.len().saturating_add(model.len()).saturating_add(suffix.len()));
    words.put(prefix).expect("fixed prefix");
    words.put(model).expect("bounded model name");
    words.put(suffix).expect("fixed suffix");
    smith::Reply::Model(smith::ModelReply::Refused(words.finish()))
}

#[expect(clippy::too_many_lines, reason = "the fixture routes each encoded agent payload and its matching hand-out")]
fn encoded(domain: &mut Domain, env: &Env<Limits>, owner: Token, encoded: Encoded) {
    let pending = domain.pending.pop().expect("each hand-out is answered once in order");
    match pending {
        Pending::Part { owner: expected } => {
            assert_eq!(owner, expected, "ordered hand-out owner");
            match encoded {
                Encoded::Part(part) => hub(domain, env, HubEvent::Agent(FromAgent::Part { owner, part })),
                Encoded::Undecodable => {
                    hub(domain, env, HubEvent::Agent(FromAgent::Faulted { owner, fault: host::AgentFailure::Rules }));
                }
                Encoded::Turn(_) | Encoded::CallName(_) | Encoded::Result(_) => {
                    unreachable!("routing echoes the hand-out kind")
                }
            }
        }
        Pending::Turn { owner: expected } => {
            assert_eq!(owner, expected, "ordered hand-out owner");
            match encoded {
                Encoded::Turn(turn) => hub(domain, env, HubEvent::Agent(FromAgent::Turn { owner, turn })),
                Encoded::Undecodable => {
                    hub(domain, env, HubEvent::Agent(FromAgent::Faulted { owner, fault: host::AgentFailure::Rules }));
                }
                Encoded::Part(_) | Encoded::CallName(_) | Encoded::Result(_) => {
                    unreachable!("routing echoes the hand-out kind")
                }
            }
        }
        Pending::Call { owner: expected, call } => {
            assert_eq!(owner, expected, "ordered hand-out owner");
            let Encoded::CallName(name) = encoded else {
                let entry = domain.calls.remove(&(owner, call)).expect("pending callback");
                parent(
                    domain,
                    env,
                    smith::parent::Event::Answer { agent: entry.agent, call, reply: smith::Reply::Unavailable },
                );
                hub(domain, env, HubEvent::Agent(FromAgent::Faulted { owner, fault: host::AgentFailure::Rules }));
                return;
            };
            let entry = domain.calls.get_mut(&(owner, call)).expect("pending call owns callback");
            entry.name = Some(name.clone());
            let ask = entry.ask.take().expect("call handed to hub once");
            let deadline = entry.deadline.saturating_since(env.now);
            let withdrawn = entry.withdrawn;
            let ask = match ask {
                smith::Ask::Model { model } => {
                    let agent = entry.agent;
                    domain.calls.remove(&(owner, call)).expect("the model call retains its callback");
                    let reply = model_unoffered(&model);
                    return parent(domain, env, smith::parent::Event::Answer { agent, call, reply });
                }
                smith::Ask::Host { tool, effect, body } => {
                    host::Ask::Relay { tool, writes: effect == smith::Effect::Write, input: body, deadline }
                }
                smith::Ask::Save => host::Ask::Save { deadline },
                smith::Ask::Deliver { fields } => {
                    let mut title: Box<[u8]> = Box::new([]);
                    let mut body: Box<[u8]> = Box::new([]);
                    for field in fields.into_value().fields {
                        match field.name.as_ref() {
                            b"title" => title = field.value,
                            b"body" => body = field.value,
                            _ => {}
                        }
                    }
                    host::Ask::Deliver { title, body, context: None }
                }
            };
            hub(domain, env, HubEvent::Agent(FromAgent::Called { owner, call: name.clone(), ask }));
            if withdrawn {
                hub(domain, env, HubEvent::Agent(FromAgent::Withdrawn { owner, call: name }));
            }
        }
        Pending::Result { owner: expected, turns, spent, read, finish } => {
            assert_eq!(owner, expected, "ordered hand-out owner");
            let Encoded::Result(body) = encoded else {
                hub(domain, env, HubEvent::Agent(FromAgent::Faulted { owner, fault: host::AgentFailure::Rules }));
                return;
            };
            let finish = match finish {
                Finish::Ended => host::Finish::Ended { outcome: body },
                Finish::Parked => host::Finish::Parked,
                Finish::Failed(failure) => host::Finish::Failed { failure, model: None },
                Finish::Busy => {
                    hub(domain, env, HubEvent::Agent(FromAgent::StartBusy { owner }));
                    return;
                }
                Finish::Refused(cause) => {
                    hub(domain, env, HubEvent::Agent(FromAgent::StartRefused { owner, why: body, cause }));
                    return;
                }
            };
            hub(
                domain,
                env,
                HubEvent::Agent(FromAgent::Finished {
                    stopped: jig_domain_link::RunStop::empty(),
                    owner,
                    turns,
                    spent,
                    read,
                    finish,
                }),
            );
        }
    }
}

fn hand_out_pending(domain: &Domain, owner: Token) -> bool {
    for pending in &domain.pending {
        let expected = match pending {
            Pending::Turn { owner }
            | Pending::Part { owner }
            | Pending::Call { owner, .. }
            | Pending::Result { owner, .. } => *owner,
        };
        if owner == expected {
            return true;
        }
    }
    false
}

fn gone(domain: &mut Domain, env: &Env<Limits>, owner: Token, detail: Box<[u8]>) {
    if let Some(hosting) = domain.hub.hosting(owner)
        && hosting.phase != Phase::Answered
    {
        hub(domain, env, HubEvent::Agent(FromAgent::Gone { owner, detail }));
    }
}

fn ended(domain: &mut Domain, env: &Env<Limits>, owner: Token, end: smith::End, detail: Box<[u8]>) {
    let started = domain.agents.remove(&owner).is_some();
    let unstarted = match end {
        smith::End::Busy | smith::End::Invalid(_) | smith::End::Unspawned | smith::End::NoRoom => true,
        smith::End::Exited { .. } | smith::End::Settled => false,
    };
    assert!(started || unstarted, "a process terminal follows Started");
    if let Some(why) = translate::unstarted(end) {
        let event = match end {
            smith::End::Busy => FromAgent::StartBusy { owner },
            smith::End::Invalid(smith::Invalid::Transcript) => {
                FromAgent::StartRefused { owner, why: Box::from(why), cause: host::StartCause::Transcript }
            }
            smith::End::Invalid(_)
            | smith::End::Unspawned
            | smith::End::NoRoom
            | smith::End::Exited { .. }
            | smith::End::Settled => {
                FromAgent::StartRefused { owner, why: Box::from(why), cause: host::StartCause::Other }
            }
        };
        hub(domain, env, HubEvent::Agent(event));
    } else if hand_out_pending(domain, owner) {
        drop(domain.gone.insert(owner, detail).expect("one deferred gone per run"));
    } else {
        gone(domain, env, owner, detail);
    }
}

fn delivered(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    workspace: Token,
    title: Box<[u8]>,
    body: Box<[u8]>,
) {
    let delivered = domain.workspace.deliver(workspace, title, body);
    let mut key = None;
    for (at, call) in &domain.calls {
        if call.delivery && call.delivered.is_none() && call.owner == workspace {
            key = Some(*at);
            break;
        }
    }
    domain.calls.get_mut(&key.expect("workspace owns one delivery")).expect("owned callback").delivered =
        Some(delivered);
    hub(
        domain,
        env,
        HubEvent::Delivered {
            owner,
            delivery: host::Delivery { outcome: host::DeliveryOutcome::Delivered, left: workspace, changed: true },
        },
    );
}
