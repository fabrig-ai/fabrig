//! The agent process as io and smith's process protocol would run it: smith's
//! agent world, with its fake LLM, behind the worker's process face (smith's
//! `smith_host_domain::process`). The world mounts the tree the worker
//! prepared, as the process protocol attaches a spawned agent's directories,
//! and carries the channel's typed records each way; it chooses no turn, call
//! or ending of smith's. One record answers each read; once smith has said
//! its last word and the worker read it, the process exits and is reaped.

use std::collections::VecDeque;

use super::{Agent, provider::Provider};
use jig_domain_host as host;
use skein_fake_checkout::Checkout as Disk;
use skein_fake_llm_domain::api::{Script, Turn as Scripted};
use skein_lib::{Duration, ReplyTo, Time, Token};
use smith_agent_world::{Job, Settings};
use smith_domain as smith;
use smith_domain_run as run;
use smith_domain_session::{llm, record};
use temper_engine_domain as engine;
use temper_engine_domain::Record;
use temper_engine_domain_world::store::Store;
use temper_fake_checkout::Checkout;
use temper_worker_checkout_world::translate as git;
use temper_worker_domain::{self as worker, agent, checkout::git::Place};

use super::Observed;

/// The agent process's token, as io names it.
const PROCESS: Token = Token::new(701);

/// One activation's process at a time, and what crossed its channel.
#[expect(clippy::struct_excessive_bools, reason = "the process fixture keeps independent channel and clock controls")]
pub(crate) struct Process {
    pub(crate) charter: Box<[u8]>,
    seed: u64,
    /// Let the composed clock reach each Smith deadline before driving it.
    pub(super) clocked: bool,
    /// A composed workload must not advance a provider beyond its outer clock.
    pub(super) bounded_clock: bool,
    pub(super) wire: bool,
    pub(super) draw: Option<skein_fake_llm_domain::api::Seeds>,
    stretch_prefix: Option<usize>,
    previous_provider: Option<Box<Provider>>,
    sent_queries: usize,
    clock_start: Option<Time>,
    /// The fake LLM's script, extended by each resumed activation.
    pub(super) script: Script,
    /// The previous activation's concrete turns, which a resume restores.
    history: Option<smith::Transcript>,
    pub(super) fresh: Option<Script>,
    pub(super) history_messages: Option<u32>,
    pub(super) tool_payload: Option<u32>,
    pub(super) configure_settings: Option<fn(&mut Settings)>,
    /// The first activation of the composed park cell mounts one long-running command.
    pub(super) park_cell_job: bool,
    mounts: Vec<(Vec<u8>, Vec<u8>)>,
    agent: Option<Agent>,
    attempt: Option<(u64, u64)>,
    up: VecDeque<agent::Up>,
    reading: Option<Token>,
    waiting: Option<Token>,
    reaping: Option<Token>,
    admitted: bool,
    settled: bool,
    /// smith's last word: its turns and spend, once it said it.
    pub(crate) answered: Option<(u32, u64)>,
    exited: bool,
    sent_turns: usize,
    sent_waits: usize,
    sent_unauthorized: usize,
    pub(super) strikes: Vec<(u32, skein_fake_llm_domain::api::Strike)>,
    pub(super) struck_at: Option<Time>,
    sent_calls: Vec<Token>,
    sent_deliveries: usize,
    owner: Option<Token>,
    producer: Option<Producer>,
    /// Pause Smith after the selected query, before consuming its response.
    pub(super) held_query: Option<usize>,
    pub(super) starts: Option<Vec<(u64, u64)>>,
    /// Pause the selected host call before it crosses the process channel.
    pub(super) held_host_call: Option<usize>,
}

/// The process service's live producer, played here because smith's domain
/// world emits only whole turns (testing/tiers.md, 1.1).
struct Producer {
    count: usize,
    pieces: VecDeque<host::Piece>,
    holding: bool,
}

impl Producer {
    fn hold(&mut self, record: &record::Turn, number: u32) -> host::Piece {
        let mut text = Vec::new();
        for message in &record.messages {
            if message.role == llm::Role::Assistant {
                for block in &message.content {
                    if let llm::Block::Text { text: bytes, .. } = block {
                        text.extend_from_slice(bytes);
                    }
                }
            }
        }
        assert!(text.len() >= self.count, "one nonempty text slice per piece");
        assert!(!self.holding, "one held reply turn");
        for part in 0..self.count {
            let from = text.len() * part / self.count;
            let to = text.len() * (part + 1) / self.count;
            self.pieces.push_back(host::Piece {
                turn: number,
                retry: 0,
                kind: host::LiveKind::Text,
                offset: u64::try_from(from).expect("bounded reply offset"),
                bytes: text[from..to].into(),
            });
        }
        self.holding = true;
        self.pieces.pop_front().expect("the first reply piece")
    }
}

/// What a process request needs of the world around it.
pub(crate) struct Around<'a> {
    pub(crate) now: Time,
    pub(crate) events: &'a mut VecDeque<worker::Event>,
    pub(crate) observed: &'a mut Observed,
    pub(crate) disk: &'a mut Checkout,
    pub(crate) store: &'a Store,
    pub(crate) assignment: Option<&'a engine::Assignment>,
    pub(crate) repository: bool,
    pub(super) playback: Option<&'a super::provider::Playback>,
    pub(super) merge_hook_story: bool,
}

impl Around<'_> {
    fn script_delivery_hooks(&self, agent: &mut Agent) {
        if self.merge_hook_story {
            // The producer sees the merge-only hooks directory; neither Smith check is present.
            agent.script_hooks(vec![Some(run::Hooks { deliver: run::Hook::Missing, finish: run::Hook::Missing })]);
        }
    }
}

impl Process {
    pub(super) fn outer_time(&self, at: Time) -> Time {
        self.clock_start.unwrap_or(Time::ZERO).saturating_add(Duration::from_nanos(at.as_nanos()))
    }

    /// Raw fake-provider failures in the outer world's clock.
    pub(super) fn provider_faults(&mut self) -> Vec<(Time, Token, u32, skein_fake_llm_domain::api::Error)> {
        let Some(agent) = &mut self.agent else { return Vec::new() };
        let Provider::Typed(provider) = agent.backend_mut() else { return Vec::new() };
        let start = self.clock_start.unwrap_or(Time::ZERO);
        provider
            .take_faults()
            .into_iter()
            .map(|(at, call, account, error)| {
                (start.saturating_add(skein_lib::Duration::from_nanos(at.as_nanos())), call, account, error)
            })
            .collect()
    }

    pub(super) fn strike(&mut self, credential: u32, strike: skein_fake_llm_domain::api::Strike) {
        if let Some(agent) = &mut self.agent {
            let now = agent.now();
            agent.backend_mut().strike(credential, strike.clone(), now);
            self.struck_at = Some(now);
        }
        self.strikes.push((credential, strike));
    }

    pub(super) fn clear(&mut self, credential: u32, strike: &skein_fake_llm_domain::api::Strike) {
        if let Some(agent) = &mut self.agent {
            let now = agent.now();
            agent.backend_mut().clear(credential, strike, now);
        }
        self.strikes.retain(|(account, held)| *account != credential || held != strike);
    }

    pub(crate) fn notice(&mut self, notice: agent::Up) {
        self.up.push_front(notice);
    }
    pub(crate) fn new(seed: u64, script: Script) -> Process {
        Process {
            charter: Box::default(),
            seed,
            clocked: false,
            bounded_clock: false,
            wire: false,
            draw: None,
            stretch_prefix: None,
            previous_provider: None,
            sent_queries: 0,
            clock_start: None,
            script,
            history: None,
            fresh: None,
            history_messages: None,
            tool_payload: None,
            configure_settings: None,
            park_cell_job: false,
            mounts: Vec::new(),
            agent: None,
            attempt: None,
            up: VecDeque::new(),
            reading: None,
            waiting: None,
            reaping: None,
            admitted: false,
            settled: false,
            answered: None,
            exited: false,
            sent_turns: 0,
            sent_waits: 0,
            sent_unauthorized: 0,
            strikes: Vec::new(),
            struck_at: None,
            sent_calls: Vec::new(),
            sent_deliveries: 0,
            owner: None,
            producer: None,
            held_query: None,
            starts: None,
            held_host_call: None,
        }
    }

    pub(crate) fn in_pieces(&mut self, count: usize) {
        assert!(count > 0, "a reply has at least one piece");
        self.producer = Some(Producer { count, pieces: VecDeque::new(), holding: false });
    }

    /// Release the next piece, or the turn and its following channel records
    /// after the last piece has been observed.
    pub(crate) fn release_reply(&mut self, events: &mut VecDeque<worker::Event>) {
        let producer = self.producer.as_mut().expect("a reply in pieces");
        assert!(producer.holding, "a held reply");
        if let Some(piece) = producer.pieces.pop_front() {
            // A live channel record consumes a read just like a whole turn;
            // the worker's Progress terminal grants the following read.
            assert_eq!(self.reading.take(), self.owner, "a granted read for the live piece");
            events.push_back(worker::Event::Live { agent: self.owner.expect("spawned agent"), piece });
        } else {
            producer.holding = false;
        }
    }

    /// The next activation, with smith's concrete history and more script.
    pub(crate) fn resume(&mut self, script: Script) {
        let agent = self.agent.as_ref().expect("parked activation");
        let history = parked_history(agent, self.history.take());
        let fresh = if script.turns.is_empty() { self.fresh.take() } else { Some(script.clone()) };
        let mut turns = std::mem::take(&mut self.script.turns).into_vec();
        turns.extend(script.turns);
        let previous_provider =
            if self.wire { self.agent.take().map(|agent| Box::new(agent.into_backend())) } else { None };
        *self = self.next(history, fresh, turns, previous_provider);
    }

    /// What `resume` would make of this parked activation, leaving it as it is
    /// so that a world copied from it resumes the same history again.
    pub(crate) fn resumed(&self, script: Script) -> Process {
        assert!(!self.wire, "a wire provider moves to its successor");
        let agent = self.agent.as_ref().expect("parked activation");
        let history = parked_history(agent, self.history.clone());
        let fresh = if script.turns.is_empty() { self.fresh.clone() } else { Some(script.clone()) };
        let mut turns = self.script.turns.to_vec();
        turns.extend(script.turns);
        self.next(history, fresh, turns, None)
    }

    /// The activation after this one: its history and script, and the controls a resume carries.
    fn next(
        &self,
        history: Option<smith::Transcript>,
        fresh: Option<Script>,
        turns: Vec<Scripted>,
        previous_provider: Option<Box<Provider>>,
    ) -> Process {
        let script = Script { pace: None, cue: self.script.cue.clone(), turns: turns.into_boxed_slice() };
        let mut next = Process::new(self.seed, script);
        next.history = history;
        next.fresh = fresh;
        next.history_messages = self.history_messages;
        next.clocked = self.clocked;
        next.bounded_clock = self.bounded_clock;
        next.wire = self.wire;
        next.draw = self.draw;
        next.previous_provider = previous_provider;
        next.tool_payload = self.tool_payload;
        next.configure_settings = self.configure_settings;
        next
    }

    pub(super) fn model_held(&self) -> bool {
        self.held_query.is_some_and(|query| {
            self.agent.as_ref().is_some_and(|agent| agent.prompts().len() == query && agent.turns().len() + 1 == query)
        })
    }

    pub(super) fn release_model(&mut self) {
        assert!(self.held_query.take().is_some(), "a held model response");
    }

    /// Whether the next activation is waiting to spawn its process.
    pub(crate) fn prepared(&self) -> bool {
        self.agent.is_none()
    }

    /// No local work, including channel delivery, exit and reap, before a worker request.
    pub(super) fn idle_for_landing_wait(&self) -> bool {
        (self.agent.is_none() || self.settled)
            && self.up.is_empty()
            && (self.answered.is_none() || self.exited || self.reading.is_none() || self.waiting.is_none())
            && (!self.exited || self.reaping.is_none())
    }

    /// The next local Smith clock, mapped onto the composed world's clock.
    pub(super) fn wake_at(&self) -> Option<Time> {
        let start = self.clock_start?;
        let agent = self.agent.as_ref()?;
        if self.settled {
            return None;
        }
        Some(start.saturating_add(Duration::from_nanos(agent.now().as_nanos())))
    }

    /// The world of the activation started in this process, with its fleet numbers.
    pub(super) fn activation(&self) -> Option<(&Agent, u64, u64)> {
        let (task, attempt) = self.attempt?;
        Some((self.agent.as_ref()?, task, attempt))
    }

    pub(super) fn channel_up(&self) -> &VecDeque<agent::Up> {
        &self.up
    }

    /// The live or last activation's smith world.
    pub(crate) fn agent(&self) -> &Agent {
        self.agent.as_ref().expect("spawned Smith process")
    }

    /// Model queries and host calls reached by this activation.
    pub(super) fn mid_turn_points(&self) -> (usize, usize) {
        (self.agent().prompts().len(), self.sent_calls.len())
    }

    /// Whether smith has received a host call.
    pub(crate) fn called(&self) -> bool {
        !self.sent_calls.is_empty()
    }

    pub(super) fn host_call_held(&self) -> bool {
        self.held_host_call == Some(self.sent_calls.len())
            && matches!(self.up.front(), Some(agent::Up::Call { ask: agent::Ask::Host { .. }, .. }))
    }

    /// One of the worker's process requests, ended by the terminal smith's
    /// host domain names for it.
    pub(crate) fn request(&mut self, request: agent::process::Request, around: &mut Around<'_>) {
        let event = match request {
            agent::process::Request::Spawn { owner, workspace, .. } => {
                assert!(
                    self.owner.replace(owner).is_none(),
                    "one spawned agent: task {:?}, old process {:?}",
                    around.assignment.map(|a| (a.task, a.charter)),
                    self.agent.as_ref().map(Agent::answer)
                );
                assert_eq!(workspace.is_some(), around.repository);
                around.observed.spawns += 1;
                agent::process::Event::Spawned { owner, process: PROCESS }
            }
            agent::process::Request::Send { owner, process, message } => {
                assert_eq!(process, PROCESS);
                self.down(message, around);
                agent::process::Event::Sent { owner }
            }
            agent::process::Request::Read { owner, process } => {
                assert_eq!(process, PROCESS);
                assert!(self.reading.replace(owner).is_none(), "one live process read");
                return;
            }
            agent::process::Request::Wait { owner, .. } => {
                self.waiting = Some(owner);
                return;
            }
            agent::process::Request::Reap { owner, .. } => {
                self.reaping = Some(owner);
                return;
            }
            agent::process::Request::CloseChannel { .. } => return,
            agent::process::Request::Signal { owner, .. } => {
                around.observed.killed += 1;
                agent::process::Event::Signalled { owner }
            }
        };
        around.events.push_back(worker::Event::Process(Box::new(event)));
    }

    fn down(&mut self, message: agent::Down, around: &mut Around<'_>) {
        match message {
            agent::Down::Start { start, window } => self.start(start, window, around),
            agent::Down::Acknowledge { turn } => {
                let agent = self.agent.as_mut().expect("live agent");
                agent.acknowledge_at(agent.now(), turn);
            }
            agent::Down::Answer { call, reply } => {
                around.observed.replies += 1;
                if let agent::Reply::Delivery(delivery) = reply {
                    self.agent
                        .as_mut()
                        .expect("live agent")
                        .return_delivery(call, delivery)
                        .expect("one delivery reply");
                    return;
                }
                let submission = self
                    .agent()
                    .host_submissions()
                    .iter()
                    .find(|entry| entry.relay.owner == call)
                    .expect("pending host callback")
                    .clone();
                let reply = match reply {
                    agent::Reply::Host { error, body } => {
                        // A refusal before admission commits no call record.
                        if submission.effect == run::HostEffect::Write && !error {
                            assert!(durable(around.store, &submission.name, &body), "durable host-call decision");
                        }
                        run::HostReply::Answered(run::HostAnswer::new(body, error).expect("bounded host answer"))
                    }
                    agent::Reply::Withdrawn => run::HostReply::Withdrawn,
                    agent::Reply::Unsent => run::HostReply::Unsent,
                    agent::Reply::Unavailable => run::HostReply::Unanswered(run::Unanswered::Lost),
                    agent::Reply::Busy => run::HostReply::Busy,
                    agent::Reply::TooLarge => run::HostReply::TooLarge,
                    agent::Reply::Model(_) => panic!("the composed fixture declares no model lookup"),
                    agent::Reply::Delivery(_) => panic!("unscripted delivery reply"),
                };
                let agent = self.agent.as_mut().expect("live agent");
                agent.return_host_reply(submission.relay, reply).expect("one pending relay");
            }
            agent::Down::Message { name, label, text, finish_requested } => {
                assert!(!finish_requested, "finish-request scripts use the shipped process tier");
                around.observed.messages.push((name, text.clone()));
                let agent = self.agent.as_mut().expect("live agent");
                agent.message_at(agent.now(), name, label, text);
            }
            agent::Down::Cancel => {
                around.observed.cancels += 1;
                self.held_query = None;
                self.agent.as_mut().expect("live agent").cancel_run();
            }
            agent::Down::Drain { grace: _ } => {
                let agent = self.agent.as_mut().expect("live agent");
                agent.drain_at(agent.now());
            }
            agent::Down::Renewals { held } => {
                let agent = self.agent.as_mut().expect("live agent");
                agent.renewals_at(agent.now(), held);
            }
            agent::Down::PartKept { .. } | agent::Down::Grant { .. } => {}
        }
    }

    /// smith's start, its directories mounted from the trees the worker
    /// prepared, at the path the spawned process would see them.
    fn start(&mut self, mut start: agent::Start, window: agent::Window, around: &mut Around<'_>) {
        self.check_start(&start, window, around);
        if let Some(starts) = &mut self.starts {
            starts.push((start.logical_run.raw(), start.activation));
        }
        let assignment = around.assignment.expect("committed assignment");
        let receiving = receiving(self.tool_payload);
        for directory in &mut start.directories {
            directory.host = [b"/".as_slice(), directory.name.as_ref()].concat().into_boxed_slice();
        }
        start = temper_worker_service::worker_route::fit_start(start, &receiving, 65_536);
        self.charter = smith_protocol_channel::encode_charter(
            start.charter.value(),
            &smith_charter::CEILINGS,
            &super::worker_protocol::endpoints_with_dialect(3),
        )
        .expect("fitted charter encodes");
        let transcript = start.transcript.map(agent::Transcript::into_value);
        let restored = transcript.as_ref().map_or(0, |transcript| transcript.turns.len());
        assert_eq!(restored, assignment.transcript.len(), "the committed turns cross whole");
        if transcript.is_none() && self.history.is_some() {
            assert!(
                around.playback.is_none(),
                "task {} attempt {} lost its {}-turn recorded prefix",
                assignment.task,
                assignment.attempt,
                self.history.as_ref().expect("saved history").turns.len()
            );
            self.script = self.fresh.take().expect("the pending activation's script");
            self.history = None;
        }
        if let Some(history) = &self.history {
            let restored = transcript.as_ref().expect("a resumed conversation");
            assert_eq!(restored.turns, history.turns, "restored concrete history is the committed prefix");
        }
        self.plan_stretches(assignment.task, restored, around);
        let mut mounted = Disk::new();
        let workspace = mount(&start.directories, around.disk, &mut mounted, self.park_cell_job);
        self.mounts = mount_paths(&start.directories);
        let charter = start.charter.into_value();
        if matches!(assignment.run.contract, jig_domain_tasks::Contract::Verdict { .. }) {
            measure(&charter, workspace.as_ref(), &receiving, self.charter.len());
        }
        let mut settings = activation_settings(self.seed, &charter, transcript.is_some(), &receiving);
        if let Some(cap) = self.history_messages {
            settings.limits.session.history_messages = cap;
            settings.limits.session.answer_bytes = 65536;
            settings.limits.session.completion_bytes = 131_072;
            settings.limits.session.history_bytes = 4 * 1_048_576;
            settings.provider.script_bytes = 4 * 1_048_576;
            settings.provider.query_bytes = 4 * 1_048_576;
        }
        if let Some(configure) = self.configure_settings {
            configure(&mut settings);
        }
        if self.wire {
            let client = around.playback.map_or_else(super::provider::wire_limits, |deck| deck.limits).client;
            settings.limits.session.completion_blocks = client.output_items;
            settings.limits.session.failure_bytes = client.detail_bytes;
            settings.limits.session.completion_bytes =
                smith_protocol_llm_world::codec::completion_bound(&client, settings.limits.decoded_call_bytes)
                    .expect("native completion room");
        }
        if self.draw.is_some() {
            settings.provider.calls_per_answer = super::stretches::CALLS;
        }
        let largest = smith::max_turn_bytes(&settings.limits).expect("bounded Smith turn");
        let mut provider = Provider::new(&settings, &self.script, self.wire, around.playback, self.draw, &start.grants);
        if let Some(mut previous) = self.previous_provider.take() {
            provider.continue_provider(&mut previous);
        }
        let event = smith::Event::Start(smith::Start {
            parts: Box::default(),
            tell_parts: false,
            reply_to: ReplyTo::new(Token::new(402)),
            host_run: start.logical_run,
            activation: start.activation,
            identity: start.identity,
            window: smith::Window { turns: window.turns, bytes: largest * u64::from(window.turns) },
            messages: messages(start.messages),
            charter: activation_charter(charter, &settings.limits.run.budget, self.park_cell_job),
            workspace,
            transcript,
            answered: answered(start.answered),
            grants: grants(&start.grants),
        });
        let mut agent =
            Agent::with_selected_backend(&settings, None, Box::default(), None, mounted, provider, None, Some(event));
        around.script_delivery_hooks(&mut agent);
        for (credential, strike) in &self.strikes {
            agent.backend_mut().strike(*credential, strike.clone(), Time::ZERO);
            self.struck_at = Some(Time::ZERO);
        }
        if self.wire {
            agent.start_at(around.now);
        }
        agent.enable_parent_host_calls();
        agent.enable_parent_deliveries();
        self.attempt = Some((assignment.task, assignment.attempt));
        self.agent = Some(agent);
    }

    fn plan_stretches(&mut self, task: u64, prefix: usize, around: &mut Around<'_>) {
        let ranges = if self.draw.is_some() {
            let ranges = super::stretches::plan(&self.script);
            assert_eq!(ranges.len(), 2, "a workload producer plays two stretches");
            ranges
        } else if let Some((producer, range)) = around.playback.and_then(|deck| deck.stretch.as_ref())
            && *producer == task
        {
            std::iter::once(range.clone()).collect()
        } else {
            return;
        };
        around.observed.stretches.plan(task, ranges);
        // Smith emits only the new turns; the script counts the committed prefix too.
        self.stretch_prefix = Some(prefix);
    }

    fn check_start(&self, start: &agent::Start, window: agent::Window, around: &Around<'_>) {
        assert!(self.agent.is_none());
        let assignment = around.assignment.expect("committed assignment");
        let asked = assignment.live;
        assert_eq!(
            start.live,
            (asked.text || asked.reasoning || asked.input).then_some(agent::channel::LiveAsk {
                text: asked.text,
                reasoning: asked.reasoning,
                input: asked.input
            }),
            "smith receives the assignment's live ask"
        );
        assert_eq!((start.logical_run.raw(), start.activation), (assignment.task, assignment.attempt));
        let files = assignment.workspace.files.as_deref();
        assert_eq!(
            start.directories.len(),
            usize::from(around.repository)
                + usize::from(assignment.workspace.documents.is_some())
                + 2 * usize::from(files.is_some())
        );
        if let Some(files) = files {
            for name in [&files.received, &files.to_hand] {
                assert!(
                    start.directories.iter().any(|directory| &directory.name == name && directory.writable),
                    "smith receives both writable chat file directories"
                );
            }
        }
        assert_eq!(start.workspace.is_some(), around.repository);
        assert_eq!(window.turns, 2);
        if matches!(assignment.run.contract, jig_domain_tasks::Contract::Verdict { .. }) {
            assert!(start.directories.iter().all(|directory| !directory.writable), "review workspace is read-only");
        }
    }

    /// One iteration of smith's world, then what it said, in order, onto the
    /// channel; and one record for a waiting read.
    pub(crate) fn tick(&mut self, now: Time, around: &mut Around<'_>) {
        self.drive(now, around);
        let held_turn = self.producer.as_ref().is_some_and(|producer| producer.holding)
            && matches!(self.up.front(), Some(agent::Up::Turn { .. }));
        if !held_turn
            && !self.host_call_held()
            && let Some(owner) = self.reading.take()
        {
            match self.up.pop_front() {
                Some(message) => {
                    let event = agent::process::Event::Received { owner, message };
                    around.events.push_back(worker::Event::Process(Box::new(event)));
                }
                None => self.reading = Some(owner),
            }
        }
        if self.answered.is_some()
            && self.up.is_empty()
            && !self.exited
            && let (Some(read), Some(wait)) = (self.reading, self.waiting)
        {
            self.reading = None;
            self.waiting = None;
            let exited = agent::process::Event::Exited { owner: wait, exit: Some(agent::Exit::Code(0)) };
            around.events.push_back(worker::Event::Process(Box::new(exited)));
            around.events.push_back(worker::Event::Process(Box::new(agent::process::Event::Hangup { owner: read })));
            self.exited = true;
        }
        if self.exited
            && let Some(owner) = self.reaping.take()
        {
            let reaped = agent::process::Event::Reaped { owner, detail: Box::new([]) };
            around.events.push_back(worker::Event::Process(Box::new(reaped)));
            around.observed.gone += 1;
        }
    }

    fn drive(&mut self, now: Time, around: &mut Around<'_>) {
        if self.host_call_held() {
            return;
        }
        let Some(agent) = self.agent.as_mut() else { return };
        if self.settled
            || self.held_query.is_some_and(|query| agent.prompts().len() >= query)
            || self.producer.as_ref().is_some_and(|producer| producer.holding)
        {
            return;
        }
        // A composed clock waits for the outer world before firing a lower deadline.
        if self.clocked {
            let start = *self.clock_start.get_or_insert(now);
            let allowed = if self.wire { now } else { Time::ZERO.saturating_add(now.saturating_since(start)) };
            if agent.now() > allowed {
                return;
            }
        }
        self.settled = if self.bounded_clock {
            let start = *self.clock_start.get_or_insert(now);
            let until = Time::ZERO.saturating_add(now.saturating_since(start));
            agent.drive_until(1, until)
        } else {
            agent.drive(1)
        };
        if self.wire {
            for query in &agent.prompts()[self.sent_queries..] {
                around.observed.queries.push((around.assignment.expect("query's assignment").task, now, query.clone()));
            }
            self.sent_queries = agent.prompts().len();
        }
        for (_, grant) in &agent.unauthorized()[self.sent_unauthorized..] {
            self.up.push_back(agent::Up::Unauthorized { account: grant.account, generation: grant.generation });
        }
        self.sent_unauthorized = agent.unauthorized().len();
        for (_, notice) in agent.take_account_notices() {
            self.up.push_back(match notice {
                smith_agent_world::AccountNotice::Limited { account, reset } => {
                    around.observed.limits.push((account, reset));
                    agent::Up::Limited { account, reset }
                }
                smith_agent_world::AccountNotice::Refused { account, code, reason } => {
                    agent::Up::Refused { account, code, reason }
                }
            });
        }
        if !self.admitted
            && agent
                .messages_seen()
                .iter()
                .any(|(_, seen)| matches!(seen, smith_agent_world::messages_referee::Seen::Admitted))
        {
            self.up.push_back(agent::Up::Admitted);
            self.admitted = true;
        }
        host_calls(agent, &mut self.sent_calls, now, &mut self.up);
        for submission in &agent.delivery_submissions()[self.sent_deliveries..] {
            unmount(agent.disk(), around.disk, &self.mounts);
            self.up.push_back(agent::Up::Call {
                call: submission.owner,
                name: submission.name,
                deadline: now.saturating_add(submission.deadline.saturating_since(submission.at)),
                ask: agent::Ask::Deliver {
                    fields: agent::Fields::new(submission.change.clone(), u64::MAX).expect("bounded fields"),
                },
            });
        }
        self.sent_deliveries = agent.delivery_submissions().len();
        self.send_turns(around);
    }

    fn send_turns(&mut self, around: &mut Around<'_>) {
        let agent = self.agent.as_ref().expect("driven agent");
        for (number, read, spent) in &agent.turn_metadata()[self.sent_turns..] {
            let index = usize::try_from(*number - 1).expect("positive turn");
            let record = agent.turns()[index].clone();
            if self.stretch_prefix.is_some() || around.observed.stretches.counts_shapes() {
                let task = around.assignment.expect("recorded turn's assignment").task;
                let round = self.stretch_prefix.map(|prefix| prefix + index);
                around.observed.stretches.observe(task, round, &record, around.store);
            }
            if let Some(producer) = &mut self.producer {
                let piece = producer.hold(&record, *number);
                assert_eq!(self.reading.take(), self.owner, "a granted read for the live piece");
                around.events.push_back(worker::Event::Live { agent: self.owner.expect("spawned agent"), piece });
            }
            self.up.push_back(agent::Up::Turn {
                turn: agent::Turn {
                    opens_window: matches!(record.kind, record::Kind::First(_)),
                    number: *number,
                    spent: spent.units,
                    read: *read,
                    body: agent::TurnValue::new(record, u64::MAX).expect("an owned turn"),
                },
            });
        }
        self.sent_turns = agent.turn_metadata().len();
        for (_, read) in &agent.waiting()[self.sent_waits..] {
            self.up.push_back(agent::Up::Waiting { read: *read });
        }
        self.sent_waits = agent.waiting().len();
        if self.settled {
            unmount(agent.disk(), around.disk, &self.mounts);
            let read = agent.turn_metadata().iter().filter_map(|(_, read, _)| *read).next_back();
            let (turns, spent, result) = result(agent.answer(), agent.now());
            self.up.push_back(agent::Up::Answer {
                answer: agent::Answer { cut_short: Box::default(), parked_budget: None, read, turns, spent, result },
            });
            self.answered = Some((turns, spent));
        }
    }
}

/// The saved history after one more activation: the turns it ended with follow the earlier ones.
fn parked_history(agent: &Agent, mut history: Option<smith::Transcript>) -> Option<smith::Transcript> {
    if matches!(
        agent.answer(),
        run::Answer::Parked { .. }
            | run::Answer::Failed { failure: run::RunFailure::Cancelled | run::RunFailure::Model(_), .. }
    ) {
        if !agent.turns().is_empty() {
            let mut current = crate::world::transcript(agent);
            if let Some(previous) = history {
                let mut turns = previous.turns.into_vec();
                turns.extend(current.turns);
                current.turns = turns.into_boxed_slice();
            }
            history = Some(current);
        }
    } else {
        assert!(
            matches!(agent.answer(), run::Answer::Failed { failure: run::RunFailure::Transcript(_), .. }),
            "{:?}",
            agent.answer()
        );
    }
    history
}

/// smith's last word on its channel. Only the endings these stories script
/// cross; any other is a finding.
fn result(answer: &run::Answer, now: Time) -> (u32, u64, agent::RunResult) {
    match crate::world::copy_answer(answer) {
        run::Answer::Accepted { outcome, spent, turns } => {
            let outcome = agent::Declared::new(outcome, u64::MAX).expect("a bounded result");
            (turns, spent.units, agent::RunResult::Accepted { outcome })
        }
        run::Answer::Parked { spent, turns, .. } => (turns, spent.units, agent::RunResult::Parked),
        run::Answer::Failed { failure: run::RunFailure::Cancelled, spent, turns } => {
            (turns, spent.units, agent::RunResult::Failed { failure: agent::RunFailure::Cancelled })
        }
        run::Answer::Failed { failure, spent, turns } => {
            let failure = match failure {
                run::RunFailure::Policy(run::Policy::Unfinished { nudges, rejected }) => {
                    agent::RunFailure::Policy(agent::Policy::Unfinished { nudges, rejected })
                }
                run::RunFailure::Model(fault) => {
                    // The channel world uses a zero-based clock for this translation.
                    let mut fault = fault;
                    if let run::Fault::Limited { reset_at: Some(at), .. } = &mut fault {
                        *at = Time::ZERO.saturating_add(at.saturating_since(now));
                    }
                    let mut channel = smith_channel_world::World::admitted();
                    channel.agent_answers(run::Answer::Failed { failure: run::RunFailure::Model(fault), spent, turns });
                    channel.settle();
                    let agent::RunResult::Failed { failure } =
                        channel.take_host_answer().expect("channel answer").result
                    else {
                        unreachable!("a model failure stays a failure");
                    };
                    failure
                }
                run::RunFailure::Transcript(reason) => agent::RunFailure::Transcript(match reason {
                    run::TranscriptRefusal::Version => agent::TranscriptRefusal::Version,
                    run::TranscriptRefusal::Malformed => agent::TranscriptRefusal::Malformed,
                    run::TranscriptRefusal::Unresolved => agent::TranscriptRefusal::Unresolved,
                    run::TranscriptRefusal::TooLarge => agent::TranscriptRefusal::TooLarge,
                }),
                other @ (run::RunFailure::Budget { .. } | run::RunFailure::Cancelled | run::RunFailure::Stale) => {
                    panic!("unscripted Smith failure: {other:?}")
                }
            };
            (turns, spent.units, agent::RunResult::Failed { failure })
        }
        run::Answer::Refused(other) => panic!("unscripted Smith refusal: {other:?}"),
    }
}

/// Whether the engine keeps the decision of the call `name`, settled as `body`.
fn durable(store: &Store, name: &run::CallName, body: &[u8]) -> bool {
    store.rows.values().any(|record| {
        matches!(record,
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Call(record)))
                if record.key.completion == name.completion
                    && record.key.position == name.position
                    && matches!(&record.settled, Some(jig_domain_core::SettledCall {
                        answer: jig_domain_core::SettledAnswer::Host { body: kept, .. }, ..
                    }) if kept.as_ref() == body))
    })
}

/// Mount each prepared directory into smith's disk, under its name, at the
/// absolute path the process would see it.
fn mount(
    directories: &[agent::Directory],
    disk: &Checkout,
    mounted: &mut Disk,
    park_cell_job: bool,
) -> Option<run::Workspace> {
    if park_cell_job {
        mounted.program(
            b"park-cell-job",
            skein_fake_checkout::Program {
                duration: std::time::Duration::from_secs(60),
                output: Vec::new(),
                exit: skein_fake_checkout::Exit::Code(0),
                changes: Vec::new(),
            },
        );
    }
    if directories.is_empty() {
        return None;
    }
    let mut mounts = Vec::with_capacity(directories.len());
    for directory in directories {
        let place = Place { git: None, workspace: directory.root, repository: directory.name.clone() };
        let prefix = [git::path(&place).as_slice(), b"/"].concat();
        for (file, content) in disk.files() {
            if let Some(relative) = file.strip_prefix(prefix.as_slice()) {
                mounted.write(&[directory.name.as_ref(), b"/", relative].concat(), content);
            }
        }
        mounts.push(run::Directory {
            results: None,
            hooks: None,
            name: directory.name.clone(),
            host: [b"/".as_slice(), directory.name.as_ref()].concat().into_boxed_slice(),
            root: Token::new(mounted.root(&directory.name)),
            writable: directory.writable,
            git: directory.git,
            conflicts: directory.conflicts.clone(),
        });
    }
    Some(run::Workspace { directories: mounts.into_boxed_slice() })
}

fn messages(messages: Box<[agent::Message]>) -> Box<[run::Message]> {
    let mut translated = Vec::with_capacity(messages.len());
    for message in messages {
        translated.push(run::Message {
            name: message.name,
            label: message.label,
            text: message.text,
            finish_requested: message.finish_requested,
        });
    }
    translated.into_boxed_slice()
}

fn answered(calls: Box<[agent::AnsweredCall]>) -> Box<[smith::AnsweredCall]> {
    let mut translated = Vec::with_capacity(calls.len());
    for call in calls {
        let answer = match call.reply {
            agent::SavedReply::Host { error, body } => {
                smith::Answered::Host(run::HostAnswer::new(body, error).expect("bounded host answer"))
            }
            agent::SavedReply::TooLarge => smith::Answered::TooLarge,
            agent::SavedReply::Delivery(_) => panic!("unscripted delivery replay"),
        };
        let name = run::CallName {
            activation: call.name.activation,
            completion: call.name.completion,
            position: call.name.position,
        };
        translated.push(smith::AnsweredCall { name, tool: call.tool, answer });
    }
    translated.into_boxed_slice()
}

fn grants(grants: &[agent::Grant]) -> Box<[smith::Grant]> {
    let mut translated = Vec::with_capacity(grants.len());
    for grant in grants {
        let name = smith::GrantName { account: grant.account, generation: grant.generation };
        translated.push(smith::Grant {
            name,
            valid: grant.valid,
            renewable: matches!(grant.form, agent::Form::Credential(agent::Scheme::Bearer)),
        });
    }
    translated.into_boxed_slice()
}

#[cfg(test)]
mod notices;

// Agent edits cross the writable mount; git metadata belongs to the worker.
fn unmount(source: &Disk, destination: &mut Checkout, mounts: &[(Vec<u8>, Vec<u8>)]) {
    let files = source.files();
    for (local, remote) in mounts {
        let removed = destination
            .files()
            .keys()
            .filter_map(|path| {
                let relative = path.strip_prefix(remote.as_slice())?;
                if relative.starts_with(b".git/") {
                    return None;
                }
                (!files.contains_key([local.as_slice(), relative].concat().as_slice())).then(|| path.to_vec())
            })
            .collect::<Vec<_>>();
        for path in removed {
            destination.remove(&path);
        }
        for (path, content) in &files {
            if let Some(relative) = path.strip_prefix(local.as_slice())
                && !relative.starts_with(b".git/")
            {
                destination.write(&[remote.as_slice(), relative].concat(), content);
            }
        }
    }
}

fn mount_paths(directories: &[agent::Directory]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut mounts = Vec::new();
    for directory in directories {
        if directory.writable {
            let place = Place { git: None, workspace: directory.root, repository: directory.name.clone() };
            mounts.push(([directory.name.as_ref(), b"/"].concat(), [git::path(&place).as_slice(), b"/"].concat()));
        }
    }
    mounts
}

fn host_calls(agent: &Agent, sent_calls: &mut Vec<Token>, now: Time, up: &mut VecDeque<agent::Up>) {
    for submission in agent.pending_host_calls() {
        if sent_calls.contains(&submission.relay.owner) {
            continue;
        }
        sent_calls.push(submission.relay.owner);
        let effect = match submission.effect {
            run::HostEffect::Read => agent::Effect::Read,
            run::HostEffect::Write => agent::Effect::Write,
        };
        up.push_back(agent::Up::Call {
            call: submission.relay.owner,
            name: agent::CallName {
                activation: submission.name.activation,
                completion: submission.name.completion,
                position: submission.name.position,
            },
            deadline: now.saturating_add(submission.deadline.saturating_since(submission.at)),
            ask: agent::Ask::Host { tool: submission.tool.clone(), effect, body: submission.input.bytes().into() },
        });
    }
}

fn receiving(tool_payload: Option<u32>) -> run::Limits {
    // The shipped profile is immutable; retain only its derived, allocation-free
    // limits, not another parsed stock document for every activation.
    static STOCK: std::sync::OnceLock<run::Limits> = std::sync::OnceLock::new();
    match tool_payload {
        None => *STOCK.get_or_init(|| derive_receiving(None)),
        Some(_) => derive_receiving(tool_payload),
    }
}

fn derive_receiving(tool_payload: Option<u32>) -> run::Limits {
    use smith_agent_service::profile::{self, Configuration, Endpoint, Limits as DeclaredLimits};
    let agents = temper_engine_service_stock::stock::agents();
    let endpoint = agents.fallback;
    let declarations = Configuration {
        role_bound: None,
        environment_bytes: 0,
        endpoints: Box::new([Endpoint {
            number: 0,
            provider: skein_llm::Provider::OpenAi,
            option_bytes: 0,
            connect: Duration::from_secs(10),
            handshake: Duration::from_secs(10),
            limits: DeclaredLimits {
                window: endpoint.window,
                output: endpoint.output,
                reasoning_item: endpoint.reasoning_item,
                oversized_reasoning: profile::OversizedReasoning::Fail,
                head: Duration::from_millis(endpoint.head_ms),
                idle: Duration::from_millis(endpoint.idle_ms),
            },
        }]),
    };
    let mut template: serde_json::Value = temper_agent_fixtures::stock(true);
    if let Some(bytes) = tool_payload {
        template["profile"]["declared"]["tool_payload"] = bytes.into();
    }
    let selected = smith_agent_shell::config::profile_from_value(template.get("profile").expect("profile").clone())
        .expect("shipped receiving profile");
    profile::derive(&selected, &declarations).expect("production receiving profile").domain.run
}

fn measure(charter: &run::Charter, workspace: Option<&run::Workspace>, limits: &run::Limits, encoded: usize) {
    let owned = charter.owned_bytes().expect("charter ownership");
    let room = run::charter_room(workspace, limits).expect("workspace fits");
    let workspace_bytes = limits.run_bytes - room;
    let host = limits.host_part - u64::from(run::brief_room(charter, workspace, limits).expect("fixed host fits"))
        + run::brief_bytes(&charter.brief).expect("brief render");
    eprintln!(
        "admission encoded={encoded} charter={owned} workspace={workspace_bytes} sum={} run_bytes={} host={host} host_part={}",
        owned + workspace_bytes,
        limits.run_bytes,
        limits.host_part
    );
}

fn activation_charter(mut charter: run::Charter, ceilings: &run::Budget, park_cell_job: bool) -> run::Charter {
    // The lower world's referee reads the answer deadline from the supplied charter.
    charter.budget = charter.budget.with_ceiling_defaults(ceilings);
    if park_cell_job {
        // One ordinary turn to yield the shell, then a granted wait in wind-down.
        // Only the cell's first activation uses this charter; resume makes a new Process.
        charter.budget.turns = 2;
        charter.reserve.turns = 1;
    }
    charter
}

fn activation_settings(seed: u64, charter: &run::Charter, resumed: bool, receiving: &run::Limits) -> Settings {
    let mut settings = Settings::calm(seed);
    // No story here reads the agent world's replay trace.
    settings.trace = false;
    settings.window = 1_048_576;
    settings.limits.session.tools.repos = receiving.directories;
    settings.limits.session.tools.path_bytes =
        settings.limits.session.tools.path_bytes.max(receiving.directory_name_bytes);
    settings.limits.session.tools.host_path_bytes = receiving.host_path_bytes;
    settings.limits.run = *receiving;
    settings.job = Job::Reporting;
    settings.resume = resumed;
    // A charter with no turn or time bound inherits the receiving agent's ceiling.
    settings.budget = charter.budget.with_ceiling_defaults(&receiving.budget);
    settings.limits.run.budget = settings.budget;
    settings.limits.run.host_tools = crate::world::host_tool_count();
    settings.limits.run.brief_sections = 16;
    settings.limits.run.host_reply_bytes = 8192;
    settings.limits.session.spend = charter.budget.spend;
    settings.limits.session.budget.turns = settings.budget.turns;
    settings.limits.session.budget.time = settings.budget.time;
    // A parked activation and its resumed run retain both sides of each completion.
    settings.limits.session.history_messages = settings.budget.turns.saturating_mul(4).saturating_add(1);
    settings
}
