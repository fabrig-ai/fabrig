//! Reviewed landing from an Open program chat (temper/docs/design/testing/tiers.md, 1.5).
use super::{
    Caller, Exit, Host, Local, Proc, Story, Time, command, declare, documents, observations, run, sign_in, stories,
    task_number, verify, world,
};
use serde_json::{Value, json};
use skein_fake_forge_domain::{Observation, api};
use skein_io::kernel::ServiceSignal;
use smith_fake_claude::{Seen, Selection};
use temper_fixtures::landing_story::{
    CODING_WORDS, EDIT, LANDED, README, REQUESTED, change_result, readme_text, verdict,
};

const WORDS: &str = "Land a small change";
const ACCOUNT_LIST: usize = 3;
const CHAT: usize = 12;
const FIRST_REPLY: usize = 14;
const DIGEST: usize = 15;
const ACCEPTED: usize = 16;
const LANDED_REPLY: usize = 20;
const LANDED_IDLE: usize = 21;
const FOLLOW_UP_REPLY: usize = 24;
const ENDED: usize = 27;
const FOLLOW_UP: &str = "The README edit passed CI and review.";

thread_local! { static LANDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
pub(super) fn active() -> bool {
    LANDING.with(std::cell::Cell::get)
}

pub(super) fn configure(value: &mut documents::Configuration) {
    let forge = value.forge.to_string();
    value["world_settings"]["empty_projects"] = true.into();
    documents::chat_policy(value);
    value["world_settings"]["landing"]["projects"] = json!([{"project":1,"rules":[{
        "connector":1,"kind":4,"pattern":{"segments":["forge",forge,"acme","app","branch"],"last":"exact","value":"main"},
        "enforce":true,"ci":true,"up_to_date":true,
        "gates":[{"number":1,"blocking":true,"freshness":"exact"}],"approvals":[]
    }]}]);
    // Park the chat before running its coder, then run the reviewer and resume the chat.
    value["workers"][0]["slots"] = 1.into();
    // The task tree, the delegation and all three landing requirements fit at once.
    value.jig_over_all([
        ("hub.slots", 1),
        ("documents.rows", u64::from(temper_client_tools::limits::ROWS)),
        ("tasks.tasks", 8),
        ("tasks.project_tasks", 8),
        ("tasks.tree_tasks", 8),
        ("tasks.result_bytes", 512),
        ("tasks.authority_bytes", 2048),
        ("tasks.parameters", 10),
        ("tasks.spec_bytes", 2048),
        ("tasks.authority_grants", 16),
        ("tasks.authority_segments", 9),
        ("tasks.executor_kinds", temper_engine_service::stock::counts().1),
        ("authority.executors", temper_engine_service::stock::counts().1),
        ("people.amendment_bytes", 2048),
        ("people.inbox_tasks", 16),
        ("authority.grants", 16),
        ("authority.requirements", 3),
    ]);
}

pub(super) fn give(document: &documents::Configuration, given: &mut temper_service::stock::Given) {
    let temper_service::stock::Given::Own { jig, forge } = given else { unreachable!("landing defaults") };
    let mut stock = jig.policies.get(&1).expect("stock policy").clone();
    stock.name = None;
    *jig.policies.get_mut(&2).expect("fixture policy") = stock;
    // The full change path needs the stock head/ancestry job as well as the
    // program producer and reviewer. Keep the fixture's project floor.
    let limits = temper_service::limits::engine(&document.jig, &document.limits).expect("landing limits");
    let mut defaults = temper_service::stock::forge(&limits).into_vec();
    defaults.extend(forge.iter().filter(|row| row.scope == 1).cloned());
    *forge = defaults.into_boxed_slice();
}

struct Judge {
    controls: skein_world::Controls,
    transport: temper_fake_git_hosted::Typed,
    store: std::rc::Rc<std::cell::RefCell<super::Store>>,
    answered: usize,
    started: bool,
    stopping: bool,
    drained: bool,
    finding: Option<String>,
    deadline: Time,
}

impl Judge {
    fn advance(caller: &mut Caller, at: usize) -> Result<(), String> {
        match at {
            ACCOUNT_LIST => {
                verify(caller, ACCOUNT_LIST)?;
                command(caller, &["account", "list", "--json"]);
                command(caller, &["project", "make", "Program", "--key", "program-project"]);
                command(
                    caller,
                    &[
                        "forge",
                        "connect",
                        "forgejo-admin",
                        "/setup/admin.token",
                        "--api",
                        "127.0.0.1:3000",
                        "--git",
                        "http://127.0.0.1:3000",
                        "--key",
                        "world-forge",
                    ],
                );
                command(caller, &["forge", "list", "--until", "connected:1"]);
                command(
                    caller,
                    &[
                        "repository",
                        "adopt",
                        "--project",
                        "1",
                        "--owner",
                        "acme",
                        "--name",
                        "app",
                        "--landing",
                        "main",
                        "--key",
                        "adopt-app",
                    ],
                );
                command(caller, &["chat", "start", "--project", "1", "--key", "program-land", WORDS]);
            }
            CHAT => {
                let task = task_number(&caller.answers[CHAT].output)?.to_owned();
                command(caller, &["task", "show", &task, "--until", "offered"]);
                command(caller, &["chat", "show", &task]);
                command(caller, &["task", "show", &task, "--json"]);
                command(
                    caller,
                    &["task", "accept", &task, "1", "--as-allowed", "--key", "start-program-change", "--json"],
                );
            }
            ACCEPTED => {
                let accepted: Value =
                    serde_json::from_slice(&caller.answers[ACCEPTED].output).map_err(|why| why.to_string())?;
                let child =
                    accepted["task"].as_u64().ok_or_else(|| format!("accepted change task: {accepted}"))?.to_string();
                let digest = digest(&caller.answers[DIGEST].output)?;
                let task = task_number(&caller.answers[CHAT].output)?.to_owned();
                command(caller, &["change", "show", &child]);
                command(caller, &["change", "show", &child, "--until", "landed"]);
                command(caller, &["task", "show", &task, "--since", &digest, "--until", "replied"]);
                command(caller, &["chat", "show", &task]);
                command(caller, &["task", "show", &task, "--until", "phase:idle", "--json"]);
            }
            LANDED_IDLE => {
                // A parked chat cancels without another turn. Exercise its second resume with a person's words.
                let digest = digest(&caller.answers[LANDED_IDLE].output)?;
                let task = task_number(&caller.answers[CHAT].output)?.to_owned();
                command(caller, &["task", "message", &task, "What passed?", "--key", "program-follow-up"]);
                command(caller, &["task", "show", &task, "--since", &digest, "--until", "replied"]);
                command(caller, &["chat", "show", &task]);
                command(caller, &["task", "show", &task, "--until", "phase:idle"]);
                command(caller, &["task", "cancel", &task, "Change landed"]);
                command(caller, &["task", "show", &task, "--until", "ended", "--json"]);
            }
            _ => {}
        }
        Ok(())
    }

    fn act_checked(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let [Proc::Service(service), Proc::Other(Local::World(super::HarnessProcess::Calls(caller))), hosted @ ..] =
            procs
        else {
            return Err("service and caller first".into());
        };
        if let Some(address) = service.observer.hooks {
            let mut forge = self.transport.forge.borrow_mut();
            if forge.hooks.is_none() {
                forge.hooks = Some(skein_fake_forge_forgejo::delivery::Endpoint {
                    forge: 1,
                    host: address.to_string().into_bytes().into(),
                    secret: skein_lib::Secret::new(super::fixtures::HOOK_SECRET.into()),
                });
            }
        }
        if !self.started
            && let Some(link) = service.service.links().pop()
        {
            sign_in(caller, link);
            command(caller, &["account", "add-key", "1", "/setup/llm.key", "--deployment", "--key", "direct-fallback"]);
            declare(caller);
            self.started = true;
        }
        while self.answered < caller.answers.len() {
            let answer = &caller.answers[self.answered];
            if answer.exit != Exit::Code(0) {
                return Err(format!(
                    "call {}: {:?}: {} {}",
                    self.answered,
                    answer.exit,
                    String::from_utf8_lossy(&answer.output),
                    String::from_utf8_lossy(&answer.error)
                ));
            }
            Self::advance(caller, self.answered)?;
            self.answered += 1;
            self.deadline = now.saturating_add(temper_client_shell_cli::limits::DEADLINE);
        }
        if self.answered == ENDED + 1 && !self.stopping {
            caller.closed = true;
            self.controls.signal(0, ServiceSignal::Terminate);
            for process in hosted {
                match process {
                    Proc::Forge(peer) => peer.shutdown(),
                    Proc::Peer(peer) => peer.shutdown(),
                    _ => {}
                }
            }
            self.stopping = true;
        }
        Ok(())
    }
}

fn digest(output: &[u8]) -> Result<String, String> {
    let value: Value = serde_json::from_slice(output).map_err(|why| why.to_string())?;
    let task = value.get("task").filter(|task| task.is_object()).unwrap_or(&value);
    task["digest"].as_str().map(str::to_owned).ok_or_else(|| format!("task digest: {value}"))
}

impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        let Proc::Service(service) = &procs[0] else { return Err("service first".into()) };
        if let Some(why) = &service.observer.finding {
            return Err(why.clone());
        }
        if let Some(end) = service.service.end() {
            if !self.stopping || *end != temper_service::End::Engine(temper_service::EngineEnd::Drained) {
                return Err(format!("service ended at call {}: {end:?}", self.answered));
            }
            self.drained = true;
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (!self.drained).then_some(self.deadline)
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.drained && now >= self.deadline).then(|| {
            use temper_engine_domain::Record;
            use temper_engine_domain_forge::Stored;
            let machine = super::ProgramMachine(temper_playground::machine::Machine(
                temper_playground::programs::parameters().disk.clone(),
            ));
            let bytes = observations(&machine, super::SOURCE);
            let seen = smith_fake_claude::selections(&bytes);
            let store = self.store.borrow();
            let phases = store
                .rows
                .values()
                .filter_map(|row| match row {
                    Record::Core(jig_domain_core::Record::Tasks(
                        jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
                    )) => Some((task.number, &task.phase)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let change = store.rows.values().find_map(|row| match row {
                Record::Forge { row } if let Stored::ChangeHot(hot) = row.as_ref() => Some(&hot.change),
                _ => None,
            });
            let repo = store.rows.values().find_map(|row| match row {
                Record::Forge { row } if let Stored::Repository(repo) = row.as_ref() => Some((repo.kinds, repo.ci)),
                _ => None,
            });
            format!(
                "landing after {} calls: repo {repo:?}, program {seen:?}, tasks {phases:?}, change {change:?}",
                self.answered
            )
        })
    }
    fn passed(&self) -> bool {
        self.drained && self.finding.is_none()
    }
}

/// Run the reviewed edit through the program backend, then read its resumed chat.
pub fn reviewed_edit() {
    stories::set(Story::Adopt);
    stories::setup_settings(world::Phase::Story);
    let store = std::rc::Rc::new(std::cell::RefCell::new(super::Store::new()));
    world::lower_store(Some(store.clone()));
    // A red base asks for its own repair. Here both base and edit pass CI.
    let transport = stories::forge_with_readme(Story::Adopt, Some((README, README)));
    let outcome = LANDING.with(|slot| {
        slot.set(true);
        let outcome = run(&program_story(README), &transport, |controls| Judge {
            controls,
            transport: transport.clone(),
            store: store.clone(),
            answered: 0,
            started: false,
            stopping: false,
            drained: false,
            finding: None,
            deadline: Time::ZERO.saturating_add(temper_client_shell_cli::limits::DEADLINE),
        });
        slot.set(false);
        outcome
    });
    world::lower_store(None);
    assert!(outcome.procs.iter().all(Host::is_empty), "landing world drains every process");
    let Proc::Other(Local::World(super::HarnessProcess::Calls(caller))) = &outcome.procs[1] else {
        panic!("caller second")
    };
    check_chat(caller);
    check_forge(&mut transport.forge.borrow_mut());
    let peer = outcome
        .procs
        .iter()
        .find_map(|process| if let Proc::Peer(peer) = process { Some(peer) } else { None })
        .expect("direct peer hosted");
    assert!(peer.observations().is_empty(), "no direct request: {:?}", peer.observations());
    check_program(&observations(&outcome.machine, super::SOURCE));
}

fn check_chat(caller: &Caller) {
    assert_eq!(caller.answers.len(), ENDED + 1);
    assert!(caller.answers.iter().all(|answer| answer.exit == Exit::Code(0)), "including final chat end join");
    let first = std::str::from_utf8(&caller.answers[FIRST_REPLY].output).expect("first chat read");
    assert_eq!(first.matches(REQUESTED).count(), 1, "{first}");
    let text = std::str::from_utf8(&caller.answers[LANDED_REPLY].output).expect("landing reply read");
    assert!(text.find(REQUESTED).expect("first reply") < text.find(LANDED).expect("last reply"), "{text}");
    for reply in [REQUESTED, LANDED] {
        assert_eq!(text.matches(reply).count(), 1, "{text}");
    }
    let follow_up = std::str::from_utf8(&caller.answers[FOLLOW_UP_REPLY].output).expect("follow-up reply read");
    assert!(follow_up.contains(FOLLOW_UP), "{follow_up}");
}

fn check_forge(forge: &mut skein_fake_peers::forge::Forge) {
    let mut merged = None;
    while let Some(observation) = forge.domain.pop_observation() {
        if let Observation::Merged { repository, head, .. } = observation {
            assert_eq!(repository.as_ref(), b"acme/app");
            merged = Some(head);
        }
    }
    let head = merged.expect("forge recorded a merge");
    let inspect = |read| forge.domain.inspect(&forge.config, b"acme/app", &read).expect("forge read");
    let api::Answer::Checks(checks) = inspect(api::Read::Checks { commit: head }) else { panic!("merge checks") };
    assert!(!checks.is_empty() && checks.iter().all(|check| check.status.state == api::Check::Passed));
    let api::Answer::Commit(main) = inspect(api::Read::Branch { branch: b"main".as_slice().into() }) else {
        panic!("main commit")
    };
    let object = forge.domain.object(main).expect("main object");
    assert!(object.tree.get(b"README.md".as_slice()).expect("main README").ends_with(EDIT));
}

fn check_program(bytes: &[u8]) {
    let observations = smith_fake_claude::observations(bytes);
    let prints: Vec<_> =
        observations.iter().filter(|seen| seen.arguments.first().is_some_and(|arg| arg == "-p")).collect();
    assert_eq!(prints.len(), 5, "{observations:?}");
    let argument = |index: usize, flag: &str| {
        prints[index].arguments.windows(2).find(|pair| pair[0] == flag).expect("program flag")[1].as_str()
    };
    for resumed in [3, 4] {
        assert_eq!(argument(resumed, "--resume"), argument(0, "--session-id"));
    }
    assert!(prints[..3].iter().all(|print| !print.arguments.iter().any(|arg| arg == "--resume")));
    assert_eq!(
        smith_fake_claude::selections(bytes),
        [
            Seen::Selected { script: Selection::Cued(0), turn: 0 },
            Seen::Selected { script: Selection::Cued(1), turn: 0 },
            Seen::Selected { script: Selection::Otherwise, turn: 0 },
            Seen::Selected { script: Selection::Cued(0), turn: 1 },
            Seen::Selected { script: Selection::Cued(0), turn: 2 },
        ]
    );
    let acts: Vec<_> =
        smith_fake_claude::seen(bytes).into_iter().filter(|seen| matches!(seen, Seen::Acted { .. })).collect();
    assert_eq!(
        acts,
        [
            Seen::Acted { tool: "Read".into(), path: "README.md".into(), error: false },
            Seen::Acted { tool: "Edit".into(), path: "README.md".into(), error: false },
        ]
    );
}

/// The program twin uses built-in file acts and an Open chat's text replies.
fn program_story(readme: &[u8]) -> smith_fake_claude::Story {
    use smith_fake_claude::{Script, Step, Story, Turn};
    let call = |tool: &str, input| Step::Call { tool: tool.into(), input };
    let (original, changed) = readme_text(readme, EDIT);
    Story {
        // The Open system cue keeps the session cursor when a refreshed brief repeats the request.
        cued: vec![
            Script {
                cue: "## Replying\n\nEnd your turn with text to reply".into(),
                turns: vec![
                    Turn {
                        steps: vec![
                            call(
                                "deliver",
                                json!({"fields":{"way":"change","title":CODING_WORDS,"body":"Update the README."}}),
                            ),
                            Step::Text(REQUESTED.into()),
                        ],
                        ..Turn::default()
                    },
                    Turn { steps: vec![Step::Text(LANDED.into())], ..Turn::default() },
                    Turn { steps: vec![Step::Text(FOLLOW_UP.into())], ..Turn::default() },
                ],
            },
            Script {
                cue: format!("## Task\n\n{CODING_WORDS}"),
                turns: vec![Turn::new(vec![
                    Step::Act { tool: "Read".into(), input: json!({"file_path":"README.md"}) },
                    Step::Act {
                        tool: "Edit".into(),
                        input: json!({"file_path":"README.md","old_string":original,"new_string":changed}),
                    },
                    Step::Outcome { input: json!({"outcome":change_result()}) },
                ])],
            },
        ],
        turns: vec![Turn::new(vec![Step::Outcome { input: json!({"outcome":verdict()}) }])],
        ..Story::default()
    }
}
