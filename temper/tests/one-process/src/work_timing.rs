//! By-hand native work timing (temper/docs/design/playground.md, 9).
use crate::{
    ctl::{self, Caller, Command},
    world::HarnessProcess,
};
use serde_json::{Value, json};
use skein_fake_forge_domain::api;
use skein_io::kernel::{Exit, ServiceSignal};
use skein_lib::{Duration, Time};
use skein_shell::{Clock, Host};
use std::{cell::Cell, rc::Rc};
use temper_fake::{forge, llm};
use temper_playground::{
    Links, documents,
    machine::{self, Machine, SignalHost},
    programs::{self, Harness},
    stories::A,
};

const SEED: u64 = 23;
const REPO: &[u8] = b"playground/widget";
const MAIN: &[u8] = b"main";
const FILE: &str = "README.md";
const BEFORE: &str = "# Widget\n\nA small repository for temper's QA loop.\n";
const AFTER: &str = "# Widget\n\nA small repository for temper's QA loop.\n\nWidget prints a table.\n";
const EDIT: &str = "Document the table";
const GOAL: &str = "Document widget's output";
const REPORT: &str = "The README describes widget's table.";
const DEADLINE: Time = Time::ZERO.saturating_add(Duration::from_secs(1200));

struct Timing;
impl Harness for Timing {
    type Service = ();
    type Process = HarnessProcess;

    fn agent_workspace_roots() -> u32 {
        2
    }
}
type Proc = programs::Process<Timing>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Change,
    Goal,
}
impl Way {
    fn name(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Goal => "goal",
        }
    }
    fn words(self) -> &'static str {
        match self {
            Self::Change => EDIT,
            Self::Goal => GOAL,
        }
    }
    fn start(self) -> Command {
        Command::new(&[
            b"work",
            b"start",
            b"--project",
            b"Demo",
            b"--way",
            self.name().as_bytes(),
            b"--as-allowed",
            b"--key",
            b"timed-work",
            self.words().as_bytes(),
        ])
    }
    fn terminal(self, task: u64) -> Command {
        let (subject, state) = match self {
            Self::Change => (b"change".as_slice(), b"landed".as_slice()),
            Self::Goal => (b"task".as_slice(), b"ended".as_slice()),
        };
        Command::new(&[subject, b"show", task.to_string().as_bytes(), b"--until", state])
    }
}

fn model(seed: u64) -> skein_fake_peers::llm::Peer {
    let mut document: Value = serde_json::from_slice(A.llm).expect("playground model document");
    let call =
        |name, arguments| json!({"lines":[{"call":name,"arguments":arguments}],"finish":"tool_calls","tokens":16});
    document["pace"] = json!({"reply_ms":{"min":0,"max":0}});
    document["asked"] = json!([]);
    document["otherwise"] = json!([]);
    document["cued"] = json!([
        {"cue":format!("## Task\n\n{EDIT}"),"turns":[
            call("read", json!({"path":FILE})),
            call("edit", json!({"path":FILE,"edits":[{"old":BEFORE,"new":AFTER}]})),
            call("finish", json!({"form":"change","fields":{"title":EDIT,"body":REPORT}}))
        ]},
        {"cue":"Review this change at the named head","turns":[
            call("finish", json!({"form":"verdict","label":"1","text":"The README describes the table.","fields":{},"items":[]}))
        ]},
        // Record the note before parking: the closer can end the goal as soon as its child has landed.
        {"cue":format!("## Task\n\n{GOAL}"),"pace":{"reply_ms":{"min":0,"max":0}},"turns":[
            call("start", json!({"recipe":"change","words":EDIT,"questions":"up"})),
            {"lines":[
                {"take":"goal","before":"[This task: ","after":",","source":"system"},
                {"call":"note","arguments":{"scope":{"kind":"goal","project":1,"goal":"{{#goal}}"},
                    "description":"report: Document widget's table","body":"The README should describe the table in one line."}}
            ],"finish":"tool_calls","tokens":16},
            call("wait", json!({}))
        ],"inputs":[
            {"cue":" revision 1 written","turn":2},
            {"cue":"Delegated tasks:","turn":1},
            {"cue":"","turn":0}
        ]}
    ]);
    let document = llm::Document::decode(&serde_json::to_vec(&document).expect("model JSON"))
        .expect("ranged model document")
        .with_strict(true);
    llm::recording_peer(llm::configuration(&document, documents::KEY, seed)).expect("modeled provider")
}

struct Stamp {
    now: Time,
    steps: u32,
    host: Time,
    cpu: Option<u64>,
}
impl Stamp {
    fn read(now: Time, steps: u32) -> Self {
        let cpu = std::fs::read_to_string("/proc/thread-self/schedstat")
            .ok()
            .and_then(|text| text.split_whitespace().next()?.parse().ok());
        Self { now, steps, host: Clock::new().now().now, cpu }
    }

    fn print(&self, phase: &str, end: &Self) {
        let cpu = self.cpu.zip(end.cpu).and_then(|(first, last)| last.checked_sub(first));
        eprintln!(
            "timing {phase}: sim_ns={} steps={} wall_ns={} thread_cpu_ns={}",
            end.now.as_nanos() - self.now.as_nanos(),
            end.steps - self.steps,
            end.host.as_nanos() - self.host.as_nanos(),
            cpu.map_or_else(|| "unavailable".to_owned(), |ns| ns.to_string())
        );
    }
}

struct Work {
    submitted: Stamp,
    observed: Stamp,
    draining: Stamp,
}

struct Judge {
    controls: skein_world::Controls,
    steps: Rc<Cell<u32>>,
    done: Rc<Cell<Option<Work>>>,
    forge: temper_fake_git_hosted::Typed,
    way: Way,
    queued: bool,
    answered: usize,
    stopping: bool,
    task: u64,
    base: u64,
    start: Option<Stamp>,
}
impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        let [
            Proc::Service(service),
            Proc::Other(HarnessProcess::Calls(caller)),
            Proc::Peer(model),
            Proc::Forge(forge),
            ..,
        ] = procs
        else {
            panic!("service, ctl caller and the playground peers");
        };
        while let Some(note) = service.service.notes().pop() {
            use temper_service::{EngineNote, Note, worker_alone};
            match note {
                Note::Engine(EngineNote::RunFailed(failure)) => {
                    eprintln!("run failed: {}", String::from_utf8_lossy(&failure.detail));
                }
                Note::Worker(worker_alone::Note::Unprepared { detail, .. }) => {
                    eprintln!("unprepared: {}", String::from_utf8_lossy(&detail));
                }
                Note::Engine(EngineNote::RunRefused(_) | EngineNote::BriefFailed { .. })
                | Note::Worker(worker_alone::Note::AgentStopped { .. }) => eprintln!("{note:?}"),
                _ => {}
            }
        }
        if self.stopping {
            return;
        }
        if !self.queued {
            if let Some(link) = service.service.links().pop() {
                caller.sign_in(&link);
                caller.commands.extend([
                    Command::new(&[b"playground", b"start", b"--key", b"timing-ready"]),
                    Command::new(&[b"way", b"list", b"--project", b"Demo"]),
                ]);
                self.queued = true;
            }
            return;
        }
        while let Some(answer) = caller.answers.get(self.answered) {
            let text = std::str::from_utf8(&answer.output).expect("ctl output");
            assert_eq!(
                answer.exit,
                Exit::Code(0),
                "ctl call {}: {text}\n{}",
                self.answered,
                String::from_utf8_lossy(&answer.error)
            );
            self.answered += 1;
            match self.answered {
                1 => {}
                2 => assert_eq!(text.trim(), "running"),
                3 => {
                    assert!(text.starts_with("stock ways\n"), "{text}");
                    self.base = self.forge.forge.borrow().domain.branch(REPO, MAIN).expect("initial main");
                    let start = self.way.start();
                    self.start = Some(Stamp::read(now, self.steps.get() - 1));
                    caller.commands.push_back(start);
                }
                4 => {
                    self.task = text
                        .lines()
                        .next()
                        .and_then(|line| line.strip_prefix("done: task "))
                        .expect("accepted work start")
                        .parse()
                        .expect("task number");
                    assert!(text.lines().any(|line| line.starts_with(&format!("way: {} (stock at temper-engine ", self.way.name()))), "{text}");
                    caller.commands.push_back(self.way.terminal(self.task));
                }
                5 => {
                    let observed = Stamp::read(now, self.steps.get() - 1);
                    assert!(text.lines().any(|line| line == "met"), "{text}");
                    match self.way {
                        Way::Change => {
                            assert!(text.lines().any(|line| line.starts_with("step: landed")), "{text}");
                            assert!(text.lines().any(|line| line == "gate 1 · review · blocking · approved"), "{text}");
                        }
                        Way::Goal => {
                            assert!(text.lines().any(|line| line == "result: Completed"), "{text}");
                            check_note(model.observations(), self.task);
                        }
                    }
                    check_forge(&self.forge.forge.borrow(), self.base, self.way, self.task);
                    self.done.set(Some(Work {
                        submitted: self.start.take().expect("start stamp"),
                        observed,
                        draining: Stamp::read(now, self.steps.get() - 1),
                    }));
                    caller.closed = true;
                    self.controls.signal(0, ServiceSignal::Terminate);
                    model.shutdown();
                    forge.shutdown();
                    self.stopping = true;
                }
                _ => panic!("only setup, work start and one terminal wait"),
            }
        }
    }

    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        if let Proc::Service(service) = &procs[0]
            && let Some(end) = service.service.end()
            && (!self.stopping || *end != temper_service::End::Engine(temper_service::EngineEnd::Drained))
        {
            return Err(format!("work timing service ended: {end:?}"));
        }
        Ok(())
    }

    fn next_deadline(&self) -> Option<Time> {
        Some(DEADLINE)
    }

    fn overdue(&self, now: Time) -> Option<String> {
        (now >= DEADLINE).then(|| format!("work timing did not settle after {} ctl answers", self.answered))
    }

    fn passed(&self) -> bool {
        self.stopping
    }
}

fn check_note(observations: &[skein_fake_peers::llm::Observation], goal: u64) {
    use skein_fake_llm_domain::api::Part;
    use skein_fake_peers::llm::Observation;
    let brief = format!("[This task: {goal},");
    let wrote_note = observations.iter().any(|seen| {
        let Observation::Query { query, .. } = seen else { return false };
        if skein_lib::bytes::find(&query.system, brief.as_bytes()).is_none() {
            return false;
        }
        let parts = query.messages.iter().flat_map(|message| message.parts.iter());
        parts.clone().any(|part| {
            let Part::ToolCall { id, name, arguments } = part else { return false };
            if name.as_ref() != b"note" {
                return false;
            }
            let input: Value = serde_json::from_slice(arguments).expect("note call JSON");
            input["scope"]["goal"].as_u64() == Some(goal)
                && parts.clone().any(|part| {
                    matches!(part,
                    Part::ToolOutput { id: reply, is_error: false, output }
                    if id == reply && output.starts_with(b"Note ")
                        && skein_lib::bytes::find(output, b" revision 1 written").is_some())
                })
        })
    });
    assert!(wrote_note, "the wire host must accept a note scoped by the captured goal number {goal}");
    eprintln!("goal {goal}: captured system number and wrote its report note");
}

fn check_forge(forge: &skein_fake_peers::forge::Forge, base: u64, way: Way, task: u64) {
    let inspect = |read| forge.domain.inspect(&forge.config, REPO, &read).expect("forge readback");
    let main = forge.domain.branch(REPO, MAIN).expect("final main");
    assert_ne!(main, base);
    let landed = forge.domain.object(main).expect("landed commit");
    assert_eq!(landed.tree.get(FILE.as_bytes()).map(AsRef::as_ref), Some(AFTER.as_bytes()));
    let goal_branch = format!("temper/{task}/g{task}");
    let source = match way {
        Way::Change => format!("temper/{task}/c{task}"),
        Way::Goal => goal_branch.clone(),
    };
    let api::Answer::Pull(landing) =
        inspect(api::Read::PullFor { head: source.into_bytes().into(), base: MAIN.into() })
    else {
        panic!("pull into main");
    };
    assert_eq!(landing.merged, Some(main));
    assert_eq!(landed.parent, Some(base));
    assert!(
        !landing.statuses.is_empty() && landing.statuses.iter().all(|check| check.state == api::Check::Passed),
        "{:?}",
        landing.statuses
    );
    let api::Answer::Checks(checks) = inspect(api::Read::Checks { commit: main }) else { panic!("main CI") };
    assert!(!checks.is_empty() && checks.iter().all(|check| check.status.state == api::Check::Passed), "{checks:?}");
    if way == Way::Goal {
        let api::Answer::Items { items, more: false, .. } = inspect(api::Read::Items {
            state: None,
            kind: Some(api::Kind::Pull),
            labels: Box::new([]),
            author: None,
            order: api::Order::LeastUpdated,
            since: Time::ZERO,
            page: 1,
            limit: 8,
        }) else {
            panic!("all goal pulls")
        };
        assert_eq!(items.len(), 2, "one child and one closer pull");
        let child = items.iter().find(|row| row.number != landing.number).expect("child pull number");
        let api::Answer::Pull(child) = inspect(api::Read::Pull { number: child.number }) else { panic!("child pull") };
        assert_eq!(child.base.as_ref(), goal_branch.as_bytes());
        assert_eq!(child.merged, Some(landing.commit));
        let goal_head = forge.domain.object(landing.commit).expect("goal branch's landed head");
        assert_eq!(goal_head.parent, Some(base));
        assert_eq!(goal_head.tree.get(FILE.as_bytes()).map(AsRef::as_ref), Some(AFTER.as_bytes()));
        // The closer can remove the ref before ctl sees the terminal result.
        if let Some(head) = forge.domain.branch(REPO, goal_branch.as_bytes()) {
            assert_eq!(head, landing.commit);
        }
        eprintln!("goal {task}: merged child PR {} into {goal_branch} at {}", child.number, landing.commit);
    }
    let hex = temper_engine_domain_forge::commit_text(&skein_fake_forge_domain::commit_bytes(main));
    eprintln!(
        "{} {task}: merged PR {} into main ({} -> {main}, {}); green CI and exact {FILE}",
        way.name(),
        landing.number,
        landing.commit,
        String::from_utf8_lossy(&hex[..40])
    );
}

fn run(way: Way) {
    let setup = Stamp::read(Time::ZERO, 0);
    let mut deployment = A.configuration();
    // Story A's chat carriers do not fit the repository grants or the task
    // tree for a stock goal, its change and its closer's landing.
    deployment.jig_over_all([
        ("tasks.authority_bytes", u64::from(jig_protocol_config::stock().core.tasks.authority_bytes)),
        ("tasks.tasks", 12),
        ("people.inbox_tasks", 24),
        ("tasks.project_tasks", 12),
        ("tasks.tree_tasks", 12),
    ]);
    let seeds = documents::seeds(SEED);
    let model = model(seeds.llm);
    let mut forge: Value = serde_json::from_slice(A.forge).expect("playground forge document");
    forge["pace"] = json!({"ci_ms":{"min":0,"max":0}});
    let forge =
        forge::Document::decode(&serde_json::to_vec(&forge).expect("forge JSON")).expect("ranged forge document");
    let (peer, shared) =
        forge::peer(&forge, &temper_playground::stories::admin_token(SEED), seeds.forge).expect("playground forge");
    let (_, mut table) = forge.seed(seeds.forge);
    table.base = format!("http://{}", deployment.forge).into_bytes().into();
    let transport = temper_fake_git_hosted::Typed::new(shared, &table);
    let mut disk = machine::fresh();
    temper_playground::story::prepare(&mut disk, &deployment, SEED);
    let caller = disk.reopen_root(2);
    let machine = Machine::new(disk);
    let route = temper_playground::story::route(&deployment);
    let parameters = programs::Parameters::new(
        deployment.into(),
        SEED,
        Links::Keep,
        transport.clone(),
        route,
        machine.0.clone(),
        None,
        true,
    );
    let steps = Rc::new(Cell::new(0));
    let done = Rc::new(Cell::new(None));
    let outcome = programs::with(parameters, || {
        let mut world = skein_world::World::new_controlled(
            SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                controls,
                steps: steps.clone(),
                done: done.clone(),
                forge: transport,
                way,
                queued: false,
                answered: 0,
                stopping: false,
                task: 0,
                base: 0,
                start: None,
            },
        )
        .with_machine(machine);
        for (program, roots) in programs::programs::<Timing>() {
            world.host_roots(program, roots);
        }
        world.host_roots(
            ctl::program(|spawn, inherited| {
                Proc::Other(HarnessProcess::Ctl(Box::new(ctl::host_with_seed(spawn, inherited, SEED))))
            }),
            ctl::roots,
        );
        world.spawn_restartable(programs::service_roots(), programs::service::<Timing>);
        world.spawn_root(skein_sim::Handle::new(caller.raw()), |root| {
            Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted(root))))
        });
        world.spawn(|| Proc::Peer(Box::new(SignalHost::new(model, None))));
        world.spawn(|| Proc::Forge(Box::new(SignalHost::new(peer, None))));
        // This hook runs once before each world step, including the first at index zero.
        world.run_with_inputs(|_, _, _| steps.set(steps.get() + 1))
    });
    let end = Stamp::read(outcome.end, outcome.iterations);
    let work = done.take().expect("observed landing");
    setup.print("setup", &work.submitted);
    work.submitted.print(way.name(), &work.observed);
    work.observed.print("proof", &work.draining);
    work.draining.print("drain", &end);
    assert!(outcome.procs.iter().all(Host::is_empty), "deployment and its peers drained");
    assert_eq!(outcome.procs[0].exit(), Some(Exit::Code(0)), "service drained successfully");
    assert!(machine::roots_are_released(), "supplied agent roots released");
}

#[test]
#[ignore = "by-hand timing, not a gate benchmark"]
fn stock_change() {
    run(Way::Change);
}

#[test]
#[ignore = "by-hand timing, not a gate benchmark"]
fn stock_goal() {
    run(Way::Goal);
}
