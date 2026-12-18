//! A chat keeps its activity and model window across engine restarts (temper/docs/design/domain/root-restart.md, 1.3).
mod opening;

use super::{Chat, FIRST, add_account, chat_number, command, json_answer};
use crate::{
    ctl::{self, Caller, Command},
    fixtures,
    referee::Store,
    stories,
    world::{self, HarnessProcess, ServiceObserver, Story},
};
use jig_domain_core as core;
use jig_domain_tasks::{Active, Phase, Stored, TaskRecord};
use serde_json::Value;
use skein_fake_llm_domain::api::{Finish, Line, Piece, Script, Turn};
use skein_fake_peers::llm::{Observation, Peer};
use skein_io::kernel::{Complete, Done, Exit, Fd, ServiceSignal, Signalled, Submit};
use skein_lib::{Time, Wall};
use skein_shell::Host;
use skein_world::{Controls, Cut, Inherited, StartupRoot};
use std::{
    cell::{Cell, RefCell},
    net::SocketAddr,
    rc::Rc,
};
use temper_engine_domain::{Key, Record};
use temper_playground::{
    documents::Configuration,
    fakes,
    machine::{self, Machine},
    programs::{self, Harness},
    service::Observe,
};

const WORDS: [&str; 3] = ["Tell me about basalt.", "What about obsidian?", "And how does pumice form?"];
const REPLIES: [&str; 3] = ["Basalt is fine grained.", "Obsidian is volcanic glass.", "Pumice forms from foamy lava."];
const KEYS: [&[u8]; 3] = [b"open-geology", b"ask-obsidian", b"ask-pumice"];
const HOLD: &[u8] = b"third-reply";
const THIRD: u64 = 3;

/// The five guards; `BoxStore` exercises the claimed boundary, then the settled chat it leaves.
#[derive(Clone, Copy)]
pub enum Case {
    Settled,
    Claimed,
    BoxStore,
    Aborted,
    PowerLoss,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stop {
    Settled,
    Claimed,
    /// A claimed chat after its retry settled: a second restart reads it whole.
    Retried,
    Aborted,
    PowerLoss,
}
impl Stop {
    fn retry(self) -> bool {
        matches!(self, Self::Claimed | Self::Aborted)
    }
    /// The chat's fourth run began and ended.
    fn reran(self) -> bool {
        self.retry() || self == Self::Retried
    }
}

#[derive(Clone, Copy, Debug)]
enum Start {
    First,
    Cold(u64),
    /// The cold client is still signed in: its second reading of the same chat.
    Again(u64),
}
thread_local! {
    // The restart factories are functions. The referee switches these before a power cut.
    static COLD: Cell<bool> = const { Cell::new(false) };
    static HOLD_THIRD: Cell<bool> = const { Cell::new(false) };
    static BOX_STORE: Cell<bool> = const { Cell::new(false) };
}

struct History;
type Proc = programs::Process<History>;
impl Harness for History {
    type Service = Observer;
    type Process = HarnessProcess;

    fn seeds(seed: u64) -> temper_service::settings::Seeds {
        Chat::seeds(seed)
    }
    fn given(document: &Configuration) -> temper_service::stock::Given {
        Chat::given(document)
    }
    fn agent_llm_address() -> Option<SocketAddr> {
        Chat::agent_llm_address()
    }
    fn provider(_: u64) -> Peer {
        let turns = REPLIES
            .iter()
            .enumerate()
            .map(|(index, reply)| {
                let text = if index == 2 && HOLD_THIRD.get() && !COLD.get() {
                    Line::Pieces {
                        pieces: Box::new([Piece { text: reply.as_bytes().into(), hold: Some(HOLD.into()) }]),
                    }
                } else {
                    Line::Text { text: reply.as_bytes().into() }
                };
                Turn {
                    lines: Box::new([
                        text,
                        Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() },
                    ]),
                    finish: Finish::ToolCalls,
                    tokens: 1,
                }
            })
            .collect();
        // The empty system cue indexes turns by the assistant messages in each request.
        fakes::scripted_provider_at(
            FIRST,
            skein_llm::Credential::key(fixtures::LLM_TOKEN.into()),
            Box::new([Script { pace: None, cue: Box::default(), turns }]),
            17,
        )
        .keeping_bodies()
    }
}

struct Observer {
    world: ServiceObserver,
    opening: RefCell<Option<opening::Opening>>,
    opened: RefCell<Option<opening::Opened>>,
    terminations: usize,
}
impl Observe for Observer {
    fn started(root: Fd, inherited: &Inherited) -> Self {
        Self {
            world: ServiceObserver::started(root, inherited),
            opening: RefCell::new(None),
            opened: RefCell::new(None),
            terminations: 0,
        }
    }
    fn complete(&mut self, complete: Complete, service: &mut temper_service::Service) -> Option<Complete> {
        if matches!(
            complete.result,
            Ok(Done::Signalled(Signalled::Termination { signal: ServiceSignal::Terminate, .. }))
        ) {
            self.terminations += 1;
        }
        self.world.complete(complete, service)
    }
    fn before_iterate(&mut self, service: &mut temper_service::Service, now: Time, wall: Wall) -> bool {
        if let Some(opening::Opened { store, settings, capture }) = self.opened.get_mut().take() {
            service.engine_component().take_limit_store(store, settings);
            self.world.use_capture(capture);
        }
        self.world.before_iterate(service, now, wall)
    }
    fn submitted(&mut self, submit: &Submit) {
        self.world.submitted(submit);
    }
}

fn serve(inherited: &Inherited) -> Proc {
    let Proc::Service(mut host) = programs::service::<History>(inherited) else { unreachable!("service factory") };
    if BOX_STORE.get() {
        let root = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"state").expect("state root").1;
        let opening = opening::Opening::new(root, &mut host.service);
        *host.observer.opening.get_mut() = Some(opening);
    }
    Proc::Service(host)
}
fn caller(inherited: &Inherited) -> Proc {
    let directory = if COLD.get() { b"/client/cold".as_slice() } else { b"/client/private" };
    Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted_restartable_at(inherited, directory))))
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Link(Start),
    Created,
    Turn { chat: u64, attempt: u64 },
    Restored(u64),
    Read,
    Settling,
    Stopping,
    ClosingPeer,
    Done,
}
struct Judge {
    controls: Controls,
    stop: Stop,
    store: Rc<RefCell<Store>>,
    stage: Stage,
    answered: usize,
    target: usize,
    wake: Option<Time>,
}

fn task(store: &Store, chat: u64) -> Option<&TaskRecord> {
    let key = Key::Core(core::Key::Tasks(jig_domain_tasks::Key::Live(chat)));
    match store.rows.get(&key)? {
        Record::Core(core::Record::Tasks(Stored::Live(task))) => Some(task),
        _ => None,
    }
}
fn parked(store: &Store, chat: u64, attempt: u64) -> bool {
    task(store, chat).is_some_and(|row| row.phase == Phase::Active(Active::Idle) && row.attempt == attempt)
}

impl Judge {
    fn considered(&mut self, caller: &Caller) -> bool {
        for answer in &caller.answers[self.answered..] {
            self.answered += 1;
            assert_eq!(
                answer.exit,
                Exit::Code(0),
                "ctl call {}: {}",
                self.answered,
                String::from_utf8_lossy(&answer.error)
            );
        }
        self.answered == self.target
    }
    fn turn(&mut self, caller: &mut Caller, peer: &Peer, chat: u64, attempt: u64) {
        if attempt < THIRD {
            if parked(&self.store.borrow(), chat, attempt) {
                let next = usize::try_from(attempt).expect("one of the three turns");
                command(
                    caller,
                    &[b"task", b"message", chat.to_string().as_bytes(), WORDS[next].as_bytes(), b"--key", KEYS[next]],
                );
                self.target += 1;
                self.stage = Stage::Turn { chat, attempt: attempt + 1 };
            }
            return;
        }
        if self.stop.retry() {
            if !peer.is_held(HOLD) {
                return;
            }
            let store = self.store.borrow();
            let row = task(&store, chat).expect("third request has a durable claim");
            assert_eq!(row.phase, Phase::Active(Active::Running { attempt: THIRD }));
            assert!(!store.rows.values().any(|row| matches!(row,
                Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) if turn.task == chat && turn.attempt == THIRD
            )), "the held reply has not committed");
        } else if !parked(&self.store.borrow(), chat, THIRD) {
            return;
        }
        if self.stop == Stop::PowerLoss {
            check_requests(peer.bodies(), &[0, 1, 2]);
            COLD.set(true);
            self.store.borrow_mut().recovering();
            self.controls.cut(0, Cut::PowerLoss);
            self.stage = Stage::Link(Start::Cold(chat));
            self.answered = 0;
            self.target = 0;
        } else {
            caller.closed = true;
            self.controls.signal(0, ServiceSignal::Terminate);
            self.stage = if self.stop == Stop::Aborted { Stage::Settling } else { Stage::Stopping };
        }
    }
}

fn last_query_closed(peer: &Peer) -> bool {
    let connection = peer
        .observations()
        .iter()
        .rev()
        .find_map(|seen| match seen {
            Observation::Query { connection, .. } => Some(*connection),
            _ => None,
        })
        .expect("the hold belongs to the last model request");
    peer.observations().contains(&Observation::Closed { connection })
}

impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, _: Time, procs: &mut [Proc]) {
        let [Proc::Service(service), Proc::Other(HarnessProcess::Calls(caller)), Proc::Peer(peer), ..] = procs else {
            panic!("service, ctl caller, then provider")
        };
        self.wake = None;
        if !self.considered(caller) {
            return;
        }
        match self.stage {
            Stage::Link(start) => {
                assert!(service.service.end().is_none(), "service before sign-in: {:?}", service.service.end());
                if let Start::Again(chat) = start {
                    self.stage = Stage::Restored(chat);
                    return;
                }
                let Some(link) = service.service.links().pop() else { return };
                assert_eq!(service.service.engine_component().limits_in_force().is_some(), BOX_STORE.get());
                caller.commands.push_back(Command::sign_in(&link));
                self.stage = match start {
                    Start::First => {
                        add_account(caller, b"/setup/llm.key");
                        command(
                            caller,
                            &[
                                b"chat",
                                b"start",
                                b"--template",
                                b"ask-temper",
                                b"--project",
                                b"1",
                                WORDS[0].as_bytes(),
                                b"--key",
                                KEYS[0],
                            ],
                        );
                        Stage::Created
                    }
                    Start::Cold(chat) | Start::Again(chat) => Stage::Restored(chat),
                };
                self.target = caller.commands.len();
            }
            Stage::Created => {
                let chat = chat_number(&caller.answers.last().expect("chat start receipt").output);
                self.stage = Stage::Turn { chat, attempt: 1 };
            }
            Stage::Turn { chat, attempt } => self.turn(caller, peer, chat, attempt),
            Stage::Restored(chat) => {
                let attempt = THIRD + u64::from(self.stop.reran());
                if parked(&self.store.borrow(), chat, attempt) {
                    assert_eq!(service.service.engine_component().limits_in_force().is_some(), BOX_STORE.get());
                    command(caller, &[b"chat", b"show", chat.to_string().as_bytes(), b"--json"]);
                    self.target += 1;
                    self.stage = Stage::Read;
                }
            }
            Stage::Read => {
                check_activity(&json_answer(caller.answers.last().expect("cold chat read")), self.stop);
                caller.closed = true;
                self.controls.signal(0, ServiceSignal::Terminate);
                self.stage = Stage::Stopping;
            }
            Stage::Settling => {
                if service.observer.terminations == 1 {
                    assert!(service.service.end().is_none(), "second signal falls before the first stop ends");
                    assert!(
                        !service.service.engine_component().draining(),
                        "second signal falls before the root drains"
                    );
                    assert!(peer.is_held(HOLD), "the third reply stays held at the second signal");
                    self.controls.signal(0, ServiceSignal::Terminate);
                    self.stage = Stage::Stopping;
                }
            }
            Stage::Stopping if service.is_empty() => {
                peer.shutdown();
                self.stage = if peer.is_held(HOLD) { Stage::ClosingPeer } else { Stage::Done };
            }
            Stage::ClosingPeer if last_query_closed(peer) => {
                // The fake keeps a detached hold alive. Retire it only after the
                // service ended and the peer closed that query's connection.
                peer.release(HOLD).expect("retire the disconnected third reply");
                self.stage = Stage::Done;
            }
            Stage::Stopping | Stage::ClosingPeer | Stage::Done => {}
        }
    }
    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        if let Proc::Service(service) = &procs[0]
            && let Some(why) = &service.observer.world.finding
        {
            return Err(why.clone());
        }
        Ok(())
    }
    fn idle(&mut self, now: Time, procs: &[Proc], _: bool) {
        // Wake once after the service's last completion, to close the listening peer.
        if matches!(self.stage, Stage::Stopping) && procs[0].is_empty()
            || matches!(self.stage, Stage::ClosingPeer)
                && matches!(&procs[2], Proc::Peer(peer) if last_query_closed(peer))
        {
            self.wake = Some(now);
        }
    }
    fn next_deadline(&self) -> Option<Time> {
        self.wake
    }
    fn passed(&self) -> bool {
        matches!(self.stage, Stage::Done)
    }
}

fn record_markers(text: &str, markers: &[&'static str], context: &mut Vec<&'static str>) {
    let mut found: Vec<_> =
        markers.iter().flat_map(|&marker| text.match_indices(marker).map(move |(at, _)| (at, marker))).collect();
    found.sort_unstable_by_key(|(at, _)| *at);
    context.extend(found.into_iter().map(|(_, marker)| marker));
}

fn check_requests(bodies: &[Box<[u8]>], turns: &[usize]) {
    assert_eq!(bodies.len(), turns.len(), "model requests at this start (expected turn indexes {turns:?})");
    for (body, &turn) in bodies.iter().zip(turns) {
        let query: Value = serde_json::from_slice(body).expect("recorded OpenAI request");
        let items = query["input"].as_array().expect("OpenAI input items");
        let mut context = Vec::new();
        for item in items {
            if item["type"] == "function_call_output" {
                // The follow-up words arrive as the output of the prior reply's wait call.
                record_markers(item["output"].as_str().expect("tool output text"), &WORDS, &mut context);
            } else if let Some(contents) = item["content"].as_array() {
                let markers = if item["role"] == "assistant" { &REPLIES } else { &WORDS };
                for text in contents.iter().filter_map(|content| content["text"].as_str()) {
                    record_markers(text, markers, &mut context);
                }
            }
        }
        let mut expected = vec![WORDS[0]];
        for prior in 0..turn {
            expected.extend([REPLIES[prior], WORDS[prior + 1]]);
        }
        assert_eq!(context, expected, "model input for turn {}", turn + 1);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum LineInChat<'a> {
    Began(u64),
    Ended(u64),
    Words(&'a str),
    Reply(u64, &'a str),
}
fn check_activity(chat: &Value, stop: Stop) {
    use LineInChat::{Began, Ended, Reply, Words};
    assert_eq!(chat["asked"]["words"], WORDS[0]);
    assert!(chat["asked"]["read_on"].is_null());
    let activity = &chat["activity"];
    assert_eq!(activity["cut"], false);
    assert!(activity["before"].is_null() && activity["after"].is_null() && activity["read_on"].is_null());
    let mut actual = Vec::new();
    for row in activity["rows"].as_array().expect("cold chat activity rows") {
        let line = &row["event"]["owner"]["source"]["line"];
        if let Some(run) = line.get("run_began") {
            actual.push(Began(run["attempt"].as_u64().expect("run attempt")));
        } else if let Some(run) = line.get("run_ended") {
            actual.push(Ended(run["attempt"].as_u64().expect("run attempt")));
        } else if let Some(words) = line.get("words") {
            actual.push(Words(words["words"].as_str().expect("person's words")));
        } else if let Some(turn) = line.get("turn") {
            let attempt = turn["attempt"].as_u64().expect("turn attempt");
            let decoded = &row["event"]["owner"]["decoded"]["turn"]["decoded"];
            let messages = decoded["messages"].as_array().expect("decoded turn messages");
            for message in messages.iter().filter(|message| message["speaker"] == "assistant") {
                for part in message["blocks"].as_array().expect("assistant blocks") {
                    if let Some(part) = part.get("text") {
                        assert_eq!(part["bytes_left"], 0, "complete assistant text part");
                        actual.push(Reply(attempt, part["text"].as_str().expect("assistant reply text")));
                    }
                }
            }
        }
    }
    let mut expected = vec![
        Began(1),
        Reply(1, REPLIES[0]),
        Ended(1),
        Words(WORDS[1]),
        Began(2),
        Reply(2, REPLIES[1]),
        Ended(2),
        Words(WORDS[2]),
        Began(3),
    ];
    let last = if stop.reran() {
        expected.extend([Ended(3), Began(4)]);
        4
    } else {
        3
    };
    expected.extend([Reply(last, REPLIES[2]), Ended(last)]);
    assert_eq!(actual, expected, "cold chat request, words, runs and replies in order");
}

fn phase(
    disk: skein_fake_machine::Machine,
    store: &Rc<RefCell<Store>>,
    start: Start,
    stop: Stop,
) -> (skein_fake_machine::Machine, u64) {
    COLD.set(!matches!(start, Start::First));
    let machine = Machine::new(disk);
    let scenario = Story::Chat { words: WORDS[0].as_bytes() };
    let mut parameters = world::parameters(&machine, stories::forge(scenario));
    let mut document = fixtures::world_document();
    document["world_settings"]["llm"]["endpoints"][0]["address"]["socket"] = FIRST.to_string().into();
    parameters.deployment = document.into();
    world::lower_store(Some(store.clone()));
    let outcome = programs::with(parameters, || {
        let mut simulation = skein_world::World::new_controlled(
            fixtures::SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                controls,
                stop,
                store: store.clone(),
                stage: Stage::Link(start),
                answered: 0,
                target: 0,
                wake: None,
            },
        )
        .with_machine(machine);
        for (program, roots) in programs::programs::<History>() {
            simulation.host_roots(program, roots);
        }
        simulation.host_roots(
            ctl::program(|spawn, inherited| Proc::Other(HarnessProcess::Ctl(Box::new(ctl::host(spawn, inherited))))),
            ctl::roots,
        );
        simulation.spawn_restartable(programs::service_roots(), serve);
        simulation.spawn_restartable(
            vec![StartupRoot { name: b"client".as_slice().into(), path: b"client".as_slice().into() }],
            caller,
        );
        simulation.spawn_restartable(Vec::new(), programs::llm::<History>);
        simulation.run_with_inputs(|sim, pids, procs| {
            let Proc::Service(host) = &procs[0] else { unreachable!("service factory") };
            if let Some(opening) = host.observer.opening.take() {
                let opened = opening.run(sim, pids[0], &mut host.parameters.disk.borrow_mut());
                assert!(host.observer.opened.replace(Some(opened)).is_none());
            }
        })
    });
    world::lower_store(None);
    assert!(outcome.procs.iter().all(Host::is_empty), "service, caller and provider stopped");
    let [Proc::Service(service), Proc::Other(HarnessProcess::Calls(caller)), Proc::Peer(peer), ..] = &outcome.procs[..]
    else {
        panic!("service, ctl caller and provider")
    };
    let abort = matches!(start, Start::First) && stop == Stop::Aborted;
    let expected_end = if abort { temper_service::EngineEnd::Aborted } else { temper_service::EngineEnd::Drained };
    assert_eq!(service.observer.terminations, if abort { 2 } else { 1 });
    assert_eq!(service.service.end(), Some(&temper_service::End::Engine(expected_end)));
    let chat = match start {
        Start::First if stop != Stop::PowerLoss => {
            check_requests(peer.bodies(), &[0, 1, 2]);
            chat_number(&caller.answers[4].output)
        }
        Start::First => {
            assert!(COLD.get(), "the settled power cut restarted the roots");
            check_requests(peer.bodies(), &[]);
            0 // This world already restarted after the power cut.
        }
        Start::Cold(chat) | Start::Again(chat) => {
            check_requests(peer.bodies(), if stop.retry() { &[2] } else { &[] });
            chat
        }
    };
    let disk = std::mem::replace(&mut *outcome.machine.0.borrow_mut(), machine::fresh());
    (disk, chat)
}

fn story(stop: Stop, box_store: bool) {
    stories::set(Story::Chat { words: WORDS[0].as_bytes() });
    HOLD_THIRD.set(stop.retry());
    BOX_STORE.set(box_store);
    let mut disk = machine::fresh();
    machine::setup(&mut disk);
    let store = Rc::new(RefCell::new(Store::new()));
    let (disk, chat) = phase(disk, &store, Start::First, stop);
    if stop != Stop::PowerLoss {
        store.borrow_mut().recovering();
        let (disk, _) = phase(disk, &store, Start::Cold(chat), stop);
        if stop == Stop::Claimed && box_store {
            store.borrow_mut().recovering();
            let _ = phase(disk, &store, Start::Again(chat), Stop::Retried);
        }
    }
}

/// Run a three-turn chat over the selected boundary, then read it with a cold ctl.
pub fn run(case: Case) {
    match case {
        Case::Settled => story(Stop::Settled, false),
        Case::Claimed => story(Stop::Claimed, false),
        // The interrupted chat's retry settles, then a second restart reads it whole.
        Case::BoxStore => story(Stop::Claimed, true),
        Case::Aborted => story(Stop::Aborted, false),
        Case::PowerLoss => story(Stop::PowerLoss, false),
    }
}
