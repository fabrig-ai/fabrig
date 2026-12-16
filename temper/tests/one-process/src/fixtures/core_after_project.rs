//! No core wait: the gate is open and the root ready; a two-membership client
//! rejects the mandatory `me` after project three (temper/docs/design/client/ctl/bounds.md, 1;
//! jig/docs/design/client/domain/contract/documents.md, 1), and meets those memberships again at restart.
use crate::{
    ctl::{Caller, Command},
    fixtures,
    referee::Store,
    stories,
    world::{self, HarnessProcess, Person, ServiceObserver, Story},
};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use serde_json::{Value, json};
use skein_io::kernel::{Exit, ServiceSignal};
use skein_lib::Time;
use skein_shell::Host;
use std::{cell::RefCell, rc::Rc};
use temper_engine_domain as root;
use temper_playground::{
    machine::{Machine, SignalHost},
    programs::{self, Harness},
    service::{Observe, ServiceHost},
};

// Each native call keeps the shipped client's thirty-second deadline.
const ANSWER_BOUND: skein_lib::Duration = temper_client_shell_cli::limits::DEADLINE;
const LOGIN: &str = "personal";
const PROJECT: &str = "proof-5-clearer-words";
const ITEMS: usize = 10; // Rules, five charters, two templates and two policies.
const INCIDENT_CHARTER: u32 = 5;

struct Incident;
type Proc = programs::Process<Incident>;
impl Harness for Incident {
    type Service = ServiceObserver;
    type Process = HarnessProcess;
    fn seeds(_: u64) -> temper_service::settings::Seeds {
        fixtures::seeds()
    }
    fn files() -> temper_service::settings::Files {
        fixtures::files()
    }
    fn configure(value: &mut temper_playground::documents::Configuration) {
        value["world_settings"] = fixtures::world_document()["world_settings"].clone();
        for (name, count) in [
            ("people.projects", 4),
            ("authority.projects", 3),
            ("people.holdings", 8),
            ("tasks.tasks", 12),
            ("tasks.project_tasks", 12),
            ("tasks.tree_tasks", 12),
            ("tasks.funders", 16),
            ("tasks.delegates", 8),
            ("people.inbox_tasks", 24),
            ("people.operations", 12),
            ("people.sign_ins", 8),
            ("tasks.spec_bytes", 4096),
            ("authority.grants", 16),
            ("notes.scopes", 32),
            ("tasks.authority_grants", 16),
            ("tasks.authority_bytes", 512),
            ("tasks.executor_kinds", 12),
            ("core.policy_bytes", 40_000),
            ("core.run_bytes", 45_000),
            ("hub.charter_bytes", 65_536),
        ] {
            value.jig_over(name, count);
        }
        value.jig_over("hub.charter_bytes", 65_536);
        value.temper_over("root.journal.run_bytes", 45_000);
        value.temper_over("forge.judge_projects", 3);
        value["world_settings"]["llm"]["providers"][0]["sources"]["programs"] = json!(["claude_code"]);
        value["world_settings"]["llm"]["providers"][0]["manage_usage"] = "https://provider.example/usage".into();
        value["world_settings"]["adopt_only"] = true.into();
        let grant = |kind| json!({"connector":1,"kind":kind,"pattern":{"segments":["forge","127.0.0.1:3000"],"last":"open","value":"acme"}});
        let tools = 3 | if crate::worker_openings::active() { core::ToolFamilies::JIG.read.0 } else { 0 };
        let authority = json!({"tools":tools,"grants":[grant(3),grant(4),grant(7),grant(8),grant(9),grant(10),grant(11),grant(12)],"delegation":{"kinds":[{"kind":"charter","number":INCIDENT_CHARTER},{"kind":"charter","number":4},{"kind":"procedure","number":2}],"tasks":8,"depth":5},"budget":{"spend":500,"deadline_unix_seconds":null},"notes":0,"note_resources":[]});
        let policy = &mut value["world_settings"]["policies"][0]["policy"];
        policy["ceiling"] = authority.clone();
        policy["roles"][0]["authority"] = authority;
        policy["period_spend"] = 1000.into();
        policy["roles"][0]["period_spend"] = 1000.into();
        policy["projections"] =
            json!([grant(3), grant(4), grant(7), grant(8), grant(9), grant(10), grant(11), grant(12)]);
    }
    fn given(document: &temper_playground::documents::Configuration) -> temper_service::stock::Given {
        let mut given = temper_playground::documents::given_with(document, false, false);
        let temper_service::stock::Given::Own { jig, .. } = &mut given else { panic!("world defaults") };
        // The goal and its build recipe share the fixture's short, shell-enabled policy.
        let mut incident = jig.charters.iter().find(|charter| charter.number == 2).expect("implementer").clone();
        let goal = jig.charters.iter_mut().find(|charter| charter.number == INCIDENT_CHARTER).expect("goal charter");
        incident.number = goal.number;
        incident.name.clone_from(&goal.name);
        incident.policy.tools = goal.policy.tools;
        *goal = incident;
        let mut policies = skein_lib::Map::with_capacity(2);
        let policy = jig.policies.get(&1).expect("world policy").clone();
        policies.insert(1, policy.clone()).expect("policy one");
        policies.insert(2, policy).expect("policy two");
        jig.policies = policies;
        given
    }
}

// Only immutable inputs cross the stop: each open, provider and client starts fresh.
struct Inputs {
    deployment: temper_playground::documents::Configuration,
    given: temper_service::stock::Given,
    codec: jig_protocol_store::codec::View,
    families: temper_protocol_store::Bounds,
    projects: Box<[jig_protocol_config::Project]>,
    agent: temper_service::settings::Agent,
    llm: temper_fake::llm::Document,
}
impl Inputs {
    fn new() -> Self {
        let mut document = fixtures::document();
        Incident::configure(&mut document);
        let given = Incident::given(&document);
        let parsed = temper_playground::documents::settings::configuration(&document);
        let codec = jig_protocol_store::codec::limits(&parsed.limits.core).expect("incident record bounds");
        let families =
            temper_protocol_store::bounds(&temper_limits_fixtures::small().forge, parsed.limits.core.tasks.spec_bytes)
                .expect("incident forge bounds");
        temper_playground::documents::settings::strip_models(&mut document);
        document.as_object_mut().expect("deployment object").remove("world_settings");
        let mut agent = temper_playground::documents::agent();
        agent.programs = Box::new([temper_service::settings::Program {
            adapter: temper_service::settings::Adapter::ClaudeCode,
            path: b"/usr/bin/claude".as_slice().into(),
            directory: b"/worker/programs".as_slice().into(),
        }]);
        Self {
            deployment: document,
            given,
            codec,
            families,
            projects: parsed.projects,
            agent,
            llm: provider_document(),
        }
    }
    fn provider(&self) -> skein_fake_peers::llm::Peer {
        let configuration = temper_fake::llm::configuration(&self.llm, fixtures::LLM_TOKEN, 17);
        if crate::worker_openings::active() {
            temper_fake::llm::recording_peer(configuration).expect("recorded provider")
        } else {
            temper_fake::llm::peer(configuration).expect("provider")
        }
    }
}
thread_local! {
    static CONTEXT: RefCell<Option<(programs::Parameters, Rc<Inputs>)>> = const { RefCell::new(None) };
}
fn service(inherited: &skein_world::Inherited) -> Proc {
    let (parameters, inputs) = CONTEXT.with(|at| at.borrow().as_ref().expect("incident context").clone());
    let root = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"state").expect("state root").1;
    let worker = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"worker").expect("worker root").1;
    let seeds = Incident::seeds(parameters.seed);
    let files = Incident::files();
    let mut checked = temper_service::startup::checked_start_with_limits(
        &serde_json::to_vec(&inputs.deployment).expect("deployment document"),
        &jig_protocol_config::Directories::working(),
        &files,
        Some(&inputs.agent),
        &seeds,
        temper_playground::documents::forges(),
        None,
        &inputs.given,
        Some(b"/usr/bin/git"),
        &inputs.deployment.jig,
        &inputs.deployment.limits,
    )
    .unwrap_or_else(|problems| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&problems))));
    temper_playground::documents::settings::seed_projects(&mut checked.engine_mut().jig, inputs.projects.clone());
    checked.engine_mut().jig.acts =
        Box::new([jig_domain_people::ActGrant { connector: 1, may: Box::new([jig_domain_people::ActKind::Adopt]) }]);
    checked.engine_mut().schemas = crate::schemas::binary_schemas();
    let mut service = temper_service::startup::from_checked(
        checked,
        &files,
        Some(&inputs.agent),
        &seeds,
        None,
        Some(temper_service::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: worker,
            path: b"/worker".as_slice().into(),
            agent: temper_playground::documents::pinned_agent(),
        }),
        None,
        None,
        Box::new([]),
    )
    .unwrap_or_else(|problems| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&problems))));
    let parent =
        inherited.roots.iter().find(|(name, _)| name.as_ref() == b"programs_parent").expect("programs parent").1;
    let resources =
        temper_service::program_sources::configured(&inputs.agent.programs[0], Box::new([]), 1000, Some(parent))
            .expect("synthetic program resources");
    service.configure_program_sources(resources).expect("worker program source");
    service.adopt_store(root, 1000).expect("same service store");
    service.adopt_signals(inherited.signal).expect("service signal");
    Proc::Service(Box::new(ServiceHost::new(
        service,
        ServiceObserver::started(root, inherited).with_codec(&inputs.codec, &inputs.families),
        parameters,
    )))
}

fn call(name: &str, arguments: &Value) -> Value {
    json!({"lines":[{"call":name,"arguments":arguments}],"finish":"tool_calls","tokens":1})
}
fn provider_document() -> temper_fake::llm::Document {
    let mut value: Value = serde_json::from_slice(temper_playground::stories::A.llm).expect("fixture provider");
    // Landing news can cross the first finish. The next model turn then retries after reading it.
    let finish_goal = call("finish", &json!({"form":"report","text":"Done: earlier goal ended","fields":{}}));
    value["cued"] = json!([
        {"cue":"@incident-goal","turns":[
            call("start", &json!({"recipe":"change","words":"@incident-edit"})), call("wait", &json!({})),
            finish_goal, finish_goal]},
        {"cue":"@incident-edit","turns":[
            call("shell", &json!({"command":"echo fixed > conflict.txt"})),
            call("finish", &json!({"form":"change","text":"","fields":{"title":"Earlier change","body":"Fixed"}}))]},
        {"cue":"Review this change at the named head","turns":[
            call("finish", &json!({"form":"verdict","label":"1","text":"approved","fields":{},"items":[]}))]}
    ]);
    if crate::worker_openings::active() {
        value["cued"][1]["turns"]
            .as_array_mut()
            .expect("change turns")
            .insert(0, call("read_task", &json!({"task":3})));
    }
    value["asked"] = json!([]);
    value["otherwise"] = json!([call("finish", &json!({"form":"report","text":"Done","fields":{}}))]);
    value["pace"]["reply_ms"] = 0.into();
    temper_fake::llm::Document::decode(&serde_json::to_vec(&value).expect("provider bytes")).expect("provider document")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Setup,
    ReadWays,
    Goal,
    PriorRevisions,
    Forget,
    ReadSettings,
    Apply,
    Declare,
    Make,
    Calls,
    Native,
    Done,
}
#[derive(Default, Debug)]
pub struct Outcome {
    pub calls: usize,
    pub fresh: usize,
    pub native: bool,
    pub legacy_rejected: bool,
    pub gate: String,
}
#[expect(clippy::struct_excessive_bools, reason = "the story records each independent client and shutdown handoff")]
struct Judge {
    finding: Option<String>,
    controls: skein_world::Controls,
    store: Rc<RefCell<Store>>,
    disk: Rc<RefCell<skein_fake_machine::Machine>>,
    seen: Rc<RefCell<Outcome>>,
    warm: bool,
    whole: bool,
    legacy: bool,
    stage: Stage,
    target: usize,
    answered: usize,
    handed: bool,
    messaged: Option<(u64, u64)>,
    stopping: bool,
    first_link: Box<[u8]>,
    fresh_at: usize,
    fresh_handed: bool,
    native_started: bool,
    readings: usize,
    deadline: Time,
}
impl Judge {
    fn command(caller: &mut Caller, words: &[&str]) {
        caller.commands.push_back(Command::new(&words.iter().map(|word| word.as_bytes()).collect::<Vec<_>>()));
    }
    fn queue(&mut self, caller: &mut Caller, commands: &[&[&str]], next: Stage) {
        self.target = caller.answers.len() + commands.len();
        for words in commands {
            Self::command(caller, words);
        }
        self.stage = next;
    }
    fn calls(&mut self, caller: &mut Caller) {
        let project = "3";
        self.queue(
            caller,
            &[&["project", "show", project], &["me"], &["account", "list"], &["settings", "show"]],
            Stage::Calls,
        );
    }
    fn after_prior(&mut self, caller: &mut Caller) -> Result<(), String> {
        let account = self.account()?;
        self.queue(caller, &[&["account", "forget", &account, "--key", "forget-program"]], Stage::Forget);

        Ok(())
    }
    fn after_forget(&mut self, caller: &mut Caller) {
        self.readings = caller.answers.len();
        let mut commands = vec![vec!["settings", "show", "rules", "--json"]];
        let incident_charter = INCIDENT_CHARTER.to_string();
        for number in [incident_charter.as_str(), "2", "4", "9", "10"] {
            commands.push(vec!["settings", "show", "charter", number, "--json"]);
        }
        for kind in ["template", "policy"] {
            for number in ["1", "2"] {
                commands.push(vec!["settings", "show", kind, number, "--json"]);
            }
        }
        self.target = caller.answers.len() + commands.len();
        for words in commands {
            Self::command(caller, &words);
        }
        self.stage = Stage::ReadSettings;
    }
    fn after_apply(&mut self, caller: &mut Caller) {
        self.queue(
            caller,
            &[&["account", "declare", "1", "claude_code", LOGIN, "--key", "recovered-declaration"]],
            Stage::Declare,
        );
    }
    fn make(&mut self, caller: &mut Caller) {
        let mut commands = Vec::new();
        if self.whole {
            commands.push(["account", "list"].as_slice());
        }
        commands.push(["project", "make", PROJECT, "--key", "incident-project"].as_slice());
        self.queue(caller, &commands, Stage::Make);
    }
    fn account(&self) -> Result<String, String> {
        Ok({
            self.store
                .borrow()
                .rows
                .values()
                .find_map(|row| match row {
                    root::Record::Core(core::Record::Accounts(jig_domain_accounts::Stored::Source {
                        account,
                        name,
                        ..
                    })) if name.as_ref() == LOGIN.as_bytes() => Some(account.to_string()),
                    _ => None,
                })
                .ok_or_else(|| String::from("declared program account"))?
        })
    }
    fn ended_goal(&self) -> bool {
        self.store.borrow().rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(task))) if task.tracked.is_some() && matches!(task.phase, tasks::Phase::Ended(tasks::Ending::Done(_)))))
    }
    fn check_answers(&mut self, caller: &Caller, now: Time) -> Result<(), String> {
        while self.answered < caller.answers.len() {
            let answer = &caller.answers[self.answered];
            match (&(answer.exit), &(Exit::Code(0))) {
                (left, right) if left != right => {
                    let finding = format!(
                        "stage {:?}, call {}: {} {}",
                        self.stage,
                        self.answered,
                        String::from_utf8_lossy(&answer.output),
                        String::from_utf8_lossy(&answer.error)
                    );
                    return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                }
                _ => {}
            }
            self.answered += 1;
            self.deadline = now.saturating_add(ANSWER_BOUND);
        }

        Ok(())
    }
    fn prepare_settings(&mut self, caller: &Caller) -> Result<(), String> {
        let mut items = Vec::new();
        for answer in caller.answers.iter().skip(self.readings).take(ITEMS) {
            let value: Value =
                serde_json::from_slice(&answer.output).map_err(|why| format!("whole setting JSON: {why:?}"))?;
            items.push(json!({"setting":value["setting"],"set":value["value"]}));
        }
        match (&(items.len()), &(ITEMS)) {
            (left, right) if left != right => {
                let finding = String::from("all incident settings read");
                return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
            }
            _ => {}
        }
        for item in &mut items {
            if item["setting"]["kind"] == "charter" && item["setting"]["number"] == INCIDENT_CHARTER {
                item["set"]["instructions"] = "Complete the earlier work carefully.".into();
            }
            if item["setting"]["kind"] == "template" && item["setting"]["number"] == 1 {
                item["set"]["shown"] = "Conversation".into();
            }
        }
        let bytes =
            serde_json::to_vec(&json!({"items":items})).map_err(|why| format!("incident settings file: {why:?}"))?;
        temper_playground::machine::lay_handover(&mut self.disk.borrow_mut(), b"/setup/incident.json", &bytes);

        Ok(())
    }
}
impl Judge {
    #[expect(clippy::too_many_lines, reason = "the referee keeps the incident acts in their required order")]
    fn act_checked(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let (services, rest) = procs.split_at_mut(1);
        let Proc::Service(service) = &mut services[0] else { return Err(String::from("service first")) };
        let (callers, rest) = rest.split_at_mut(1);
        let Proc::Other(HarnessProcess::Calls(caller)) = &mut callers[0] else {
            return Err(String::from("caller second"));
        };
        let (mut person, mut fresh, peers) = if crate::worker_openings::active() {
            (None, None, rest)
        } else {
            let (people, rest) = rest.split_at_mut(1);
            let Proc::Other(HarnessProcess::Client(person)) = &mut people[0] else {
                return Err(String::from("native person third"));
            };
            let (fresh_callers, peers) = rest.split_at_mut(1);
            let Proc::Other(HarnessProcess::Calls(fresh)) = &mut fresh_callers[0] else {
                return Err(String::from("fresh caller fourth"));
            };
            (Some(person), Some(fresh), peers)
        };
        if self.stage == Stage::Setup
            && let Some(end) = service.service.end()
        {
            return Err(format!("incident setup stopped before sign-in: {end:?}"));
        }
        if !self.handed
            && let Some(link) = service.service.links().pop()
        {
            self.first_link.clone_from(&link);
            if self.warm {
                self.calls(caller);
            } else {
                caller.sign_in(&link);
                if self.whole {
                    let commands = [
                        vec!["account", "add-key", "1", "/setup/llm.key", "--deployment", "--key", "incident-key"],
                        vec![
                            "forge",
                            "connect",
                            "forgejo-admin",
                            "/setup/admin.token",
                            "--api",
                            "127.0.0.1:3000",
                            "--git",
                            "http://127.0.0.1:3000",
                            "--key",
                            "incident-forge",
                        ],
                        vec!["forge", "list", "--until", "connected:1"],
                        vec!["project", "make", "Earlier-work", "--key", "earlier-project"],
                        vec!["account", "declare", "1", "claude_code", LOGIN, "--key", "program-account"],
                        vec![
                            "repository",
                            "adopt",
                            "--project",
                            "2",
                            "--owner",
                            "acme",
                            "--name",
                            "app",
                            "--landing",
                            "main",
                            "--key",
                            "incident-adoption",
                        ],
                    ];
                    for words in &commands {
                        if crate::worker_openings::active() && words.starts_with(&["account", "declare"]) {
                            continue;
                        }
                        Self::command(caller, words);
                    }
                    self.target = caller.commands.len();
                    self.stage = Stage::ReadWays;
                } else {
                    Self::command(caller, &["project", "make", "Earlier-work", "--key", "earlier-project"]);
                    self.target = 2;
                    self.stage = Stage::Goal;
                }
            }
            self.handed = true;
        }
        if self.stage == Stage::Make {
            let domain = service.service.engine_domain().ok_or_else(|| String::from("engine root"))?;
            self.seen.borrow_mut().gate = format!(
                "ready={}, start={:?}, projects={}; {:?}",
                domain.ready(),
                domain.start_phase(),
                domain.deployment().projects,
                service.service.pending(now)
            ) + &caller.pending_answer();
        }
        if crate::worker_openings::active() && self.messaged.is_none() && self.stage == Stage::Goal {
            let running = self.store.borrow().rows.values().find_map(|row| match row {
                root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
                    if task.spec.words.windows(b"@incident-edit".len()).any(|part| part == b"@incident-edit")
                        && matches!(task.phase, tasks::Phase::Active(tasks::Active::Running { .. })) =>
                {
                    Some((task.number, task.attempt))
                }
                _ => None,
            });
            if let Some((task, attempt)) = running {
                Self::command(
                    caller,
                    &[
                        "task",
                        "message",
                        &task.to_string(),
                        crate::worker_openings::MESSAGE,
                        "--key",
                        "bridged-message",
                    ],
                );
                self.target += 1;
                self.messaged = Some((task, attempt));
            }
        }
        self.check_answers(caller, now)?;
        if self.handed && caller.answers.len() >= self.target {
            match self.stage {
                Stage::ReadWays => {
                    // An explicit --way sends the keyed start directly. Wait for the adopted home first.
                    let Some(revision) =
                        service.service.engine_domain().and_then(|root| root.forge().temper_revision(2))
                    else {
                        return Ok(());
                    };
                    if let Some(refused) = &revision.refused {
                        return Err(format!("Earlier-work's .temper/: {}", String::from_utf8_lossy(&refused.words)));
                    }
                    self.queue(
                        caller,
                        &[
                            &[
                                "work",
                                "start",
                                "--project",
                                "2",
                                "--way",
                                "goal",
                                "--as-allowed",
                                "--deadline",
                                "2030-01-01T00:00Z",
                                "@incident-goal",
                                "--key",
                                "earlier-goal",
                            ],
                            &["settings", "show", "charter", &INCIDENT_CHARTER.to_string(), "--json"],
                        ],
                        Stage::Goal,
                    );
                }
                Stage::Goal if !self.whole || self.ended_goal() => {
                    if crate::worker_openings::active() {
                        let (number, attempt) = self
                            .messaged
                            .ok_or_else(|| String::from("a message was sent to the goal's running change"))?;
                        if !(self.store.borrow().rows.values().any(|row| matches!(row,
                            root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(task)))
                            if task.number == number && task.attempt == attempt && matches!(task.phase, tasks::Phase::Ended(tasks::Ending::Done(_)))
                        ))) { return Err(String::from("the engine read that running attempt's successful result")); }
                        bridged_readback(peers)?;
                        crate::worker_openings::tasks(&self.store.borrow())?;
                        if !(self.store.borrow().rows.values().any(|row| matches!(row, root::Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::ChangeHot(row) if matches!(row.change.state, temper_engine_domain_forge_change::State::Landed { .. }))))) { return Err(String::from("the bridged goal's change landed")); }
                        self.stage = Stage::Done;
                    } else if self.whole {
                        let saved: Value = serde_json::from_slice(
                            &caller.answers.last().ok_or_else(|| String::from("initial charter answer"))?.output,
                        )
                        .map_err(|why| format!("initial charter: {why:?}"))?;
                        for (file, instructions) in [
                            (b"/setup/prior-two.json".as_slice(), "Complete the earlier work."),
                            (b"/setup/prior-three.json".as_slice(), "Complete the earlier work fully."),
                        ] {
                            let mut charter = saved["value"].clone();
                            charter["instructions"] = instructions.into();
                            let prior = serde_json::to_vec(
                                &json!({"items":[{"setting":{"kind":"charter","number":INCIDENT_CHARTER},"set":charter}]}),
                            )
                            .map_err(|why| format!("prior settings: {why:?}"))?;
                            temper_playground::machine::lay_handover(&mut self.disk.borrow_mut(), file, &prior);
                        }
                        if !(self.store.borrow().rows.values().any(|row| matches!(row, root::Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::ChangeHot(row) if matches!(row.change.state, temper_engine_domain_forge_change::State::Landed { .. }))))) { return Err(String::from("earlier change landed")); }
                        self.queue(
                            caller,
                            &[
                                &[
                                    "settings",
                                    "apply",
                                    "/setup/prior-two.json",
                                    "--against",
                                    "1",
                                    "--key",
                                    "revision-two",
                                ],
                                &[
                                    "settings",
                                    "apply",
                                    "/setup/prior-three.json",
                                    "--against",
                                    "2",
                                    "--key",
                                    "revision-three",
                                ],
                            ],
                            Stage::PriorRevisions,
                        );
                    } else {
                        self.make(caller);
                    }
                }
                Stage::PriorRevisions => self.after_prior(caller)?,
                Stage::Forget => {
                    let forgotten = caller.answers.last().ok_or_else(|| String::from("forget terminal"))?;
                    if !(String::from_utf8_lossy(&forgotten.output).contains("Signed out on every machine")) {
                        return Err(format!(
                            "program forget: {} {}",
                            String::from_utf8_lossy(&forgotten.output),
                            String::from_utf8_lossy(&forgotten.error)
                        ));
                    }
                    self.after_forget(caller);
                }
                Stage::ReadSettings => {
                    self.prepare_settings(caller)?;
                    self.queue(
                        caller,
                        &[&["settings", "apply", "/setup/incident.json", "--against", "3", "--key", "revision-four"]],
                        Stage::Apply,
                    );
                }
                Stage::Apply => self.after_apply(caller),
                Stage::Declare => self.make(caller),
                Stage::Make => {
                    let domain = service.service.engine_domain().ok_or_else(|| String::from("engine root"))?;
                    if !(domain.ready()) {
                        return Err(format!(
                            "gate after act 6: ready={}, start={:?}, root={domain:?}",
                            domain.ready(),
                            domain.start_phase()
                        ));
                    }
                    self.seen.borrow_mut().gate = format!(
                        "ready={}, start={:?}; {:?}",
                        domain.ready(),
                        domain.start_phase(),
                        service.service.pending(now)
                    );
                    self.calls(caller);
                }
                Stage::Calls => {
                    let fresh = fresh.as_mut().ok_or_else(|| String::from("incident fresh caller"))?;
                    let domain = service.service.engine_domain().ok_or_else(|| String::from("engine root"))?;
                    if !(domain.ready()) {
                        return Err(String::from("root ready after answering the calls"));
                    }
                    self.seen.borrow_mut().gate = format!(
                        "ready={}, start={:?}; {:?}",
                        domain.ready(),
                        domain.start_phase(),
                        service.service.pending(now)
                    );
                    self.seen.borrow_mut().calls = 4;
                    if !self.fresh_handed {
                        fresh.sign_in(&self.first_link);
                        self.fresh_handed = true;
                    }
                    eprintln!("core calls answered: {}; gate {}", self.seen.borrow().calls, self.seen.borrow().gate);
                    self.stage = Stage::Native;
                }
                Stage::Native => {
                    let fresh = fresh.as_mut().ok_or_else(|| String::from("incident fresh caller"))?;
                    let person = person.as_mut().ok_or_else(|| String::from("incident native person"))?;
                    if !fresh.answers.is_empty() && self.fresh_at == 0 {
                        if self.warm {
                            self.fresh_at = 1;
                            self.deadline = now.saturating_add(ANSWER_BOUND);
                            Self::command(fresh, &["me"]);
                        } else if let Some(link) = service.service.links().pop() {
                            fresh.sign_in(&link);
                            self.fresh_at = 1;
                            self.deadline = now.saturating_add(ANSWER_BOUND);
                        }
                    }
                    let expected = 2;
                    if fresh.answers.len() >= expected {
                        let last = fresh.answers.last().ok_or_else(|| String::from("fresh sign-in answer"))?;
                        match (&(last.exit), &(Exit::Code(0))) {
                            (left, right) if left != right => {
                                let finding = format!(
                                    "fresh sign-in: {} {}",
                                    String::from_utf8_lossy(&last.output),
                                    String::from_utf8_lossy(&last.error)
                                );
                                return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                            }
                            _ => {}
                        }
                        self.seen.borrow_mut().fresh = 1;
                        if !self.native_started {
                            if self.legacy {
                                let mut limits = stories::client_limits();
                                limits.client.client.domain.projects = 2;
                                person.saved_with_limits(&limits);
                            } else {
                                person.saved();
                            }
                            self.native_started = true;
                            self.deadline = now.saturating_add(ANSWER_BOUND);
                        }
                        if self.legacy && now >= self.deadline {
                            if person.finished {
                                return Err(String::from("two memberships cannot decode the mandatory me"));
                            }
                            if !(service.service.engine_domain().ok_or_else(|| String::from("engine root"))?.ready()) {
                                return Err(format!(
                                    "assertion failed: {}",
                                    stringify!(
                                        service
                                            .service
                                            .engine_domain()
                                            .ok_or_else(|| String::from("engine root"))?
                                            .ready()
                                    )
                                ));
                            }
                            self.seen.borrow_mut().legacy_rejected = true;
                            self.stage = Stage::Done;
                        } else if person.finished {
                            self.seen.borrow_mut().native = true;
                            self.stage = Stage::Done;
                        }
                    }
                }
                Stage::Setup | Stage::Goal | Stage::Done => {}
            }
        }
        if self.stage == Stage::Done && !self.stopping {
            caller.closed = true;
            if let Some(fresh) = fresh {
                fresh.closed = true;
            }
            if let Some(person) = person {
                person.finish();
            }
            self.controls.signal(0, ServiceSignal::Terminate);
            for proc in peers {
                match proc {
                    Proc::Peer(peer) => peer.shutdown(),
                    Proc::Forge(peer) => peer.shutdown(),
                    _ => {}
                }
            }
            self.stopping = true;
        }
        self.store.borrow_mut().pending.clear();

        Ok(())
    }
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
        for proc in procs {
            if let Proc::Service(service) = proc
                && let Some(why) = &service.observer.finding
            {
                return Err(why.clone());
            }
        }

        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (!self.stopping).then_some(self.deadline)
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.stopping && now >= self.deadline).then(|| {
            format!(
                "incident stage {:?}, answers {}/{}, fresh {}, store rows {}, gate {}",
                self.stage,
                self.answered,
                self.target,
                self.fresh_at,
                self.store.borrow().rows.len(),
                self.seen.borrow().gate,
            )
        })
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && (self.stopping)
    }
}

#[expect(clippy::too_many_lines, reason = "the world composes its service, clients and fake peers in one loop")]
fn phase(
    warm: bool,
    whole: bool,
    legacy: bool,
    mut disk: skein_fake_machine::Machine,
    store: Rc<RefCell<Store>>,
    transport: &temper_fake_git_hosted::Typed,
    inputs: &Rc<Inputs>,
) -> (skein_fake_machine::Machine, Outcome) {
    world::lower_store(Some(store.clone()));
    if warm {
        store.borrow_mut().recovering();
    }
    let caller = disk.reopen_root(2);
    // The bridged goal reads only the scripted caller, not the incident's two later clients.
    let clients = (!crate::worker_openings::active()).then(|| (disk.reopen_root(2), disk.reopen_root(2)));
    let machine = Machine::new(disk);
    let seen = Rc::new(RefCell::new(Outcome::default()));
    let parameters = programs::Parameters::new(
        inputs.deployment.clone().into(),
        fixtures::SEED,
        temper_playground::Links::Keep,
        transport.clone(),
        None,
        machine.0.clone(),
        None,
        false,
    );
    CONTEXT.with(|at| *at.borrow_mut() = Some((parameters.clone(), inputs.clone())));
    let outcome = programs::with(parameters, || {
        let mut simulation = skein_world::World::new_controlled(
            fixtures::SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                finding: None,
                controls,
                store,
                disk: machine.0.clone(),
                seen: seen.clone(),
                warm,
                whole,
                legacy,
                stage: Stage::Setup,
                target: 0,
                answered: 0,
                handed: false,
                messaged: None,
                stopping: false,
                first_link: Box::new([]),
                fresh_at: 0,
                fresh_handed: false,
                native_started: false,
                readings: 0,
                deadline: Time::ZERO.saturating_add(ANSWER_BOUND),
            },
        )
        .with_machine(machine);
        for (mut program, roots) in programs::programs::<Incident>() {
            program.instances = temper_playground::documents::AGENTS + 1;
            simulation.host_roots(program, roots);
        }
        let mut ctl = crate::ctl::program(|spawn, inherited| {
            Proc::Other(HarnessProcess::Ctl(Box::new(crate::ctl::host(spawn, inherited).capturing())))
        });
        ctl.instances = 2;
        simulation.host_roots(ctl, crate::ctl::roots);
        let mut roots = programs::service_roots();
        roots.push(skein_world::StartupRoot {
            name: b"programs_parent".as_slice().into(),
            path: b"worker".as_slice().into(),
        });
        simulation.spawn_restartable(roots, service);
        let fake = smith_fake_claude::hosted(b"/usr/bin/claude");
        simulation.host_roots(
            skein_world::HostedProgram {
                program: fake.program,
                instances: fake.instances,
                operations: fake.operations,
                make: |spawn, inherited| {
                    Proc::Other(HarnessProcess::ProgramSource(Box::new((smith_fake_claude::hosted(
                        b"/usr/bin/claude",
                    )
                    .make)(spawn, inherited))))
                },
            },
            |_| Vec::new(),
        );
        simulation.spawn_root(skein_sim::Handle::new(caller.raw()), |root| {
            Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted(root))))
        });
        if let Some((native, fresh)) = clients {
            simulation.spawn_root(skein_sim::Handle::new(native.raw()), |root| {
                let steps = vec![
                    skein_fake_person::Step::Go { address: temper_client_domain::Address::Home { project: 3 } },
                    skein_fake_person::Step::See {
                        find: skein_fake_person::Find::text(PROJECT.as_bytes()),
                        within: fixtures::PERSON_WAIT,
                    },
                ];
                Proc::Other(HarnessProcess::Client(Box::new(SignalHost::new(Person::pages(root, steps.into()), None))))
            });
            simulation.spawn_root(skein_sim::Handle::new(fresh.raw()), |root| {
                Proc::Other(HarnessProcess::Calls(Box::new(Caller::at_directory(
                    root,
                    if warm { b"/client/restarted-private" } else { b"/client/fresh-private" },
                ))))
            });
        }
        simulation.spawn(|| {
            Proc::Forge(Box::new(SignalHost::new(
                temper_playground::fakes::forge_peer(transport, fixtures::SEED),
                None,
            )))
        });
        simulation.spawn(|| Proc::Peer(Box::new(SignalHost::new(inputs.provider(), None))));
        simulation.run()
    });
    assert!(outcome.procs.iter().all(Host::is_empty), "incident world drains every process");
    world::lower_store(None);
    CONTEXT.with(|at| *at.borrow_mut() = None);
    let disk = std::mem::replace(&mut *outcome.machine.0.borrow_mut(), temper_playground::machine::fresh());
    (disk, Rc::try_unwrap(seen).expect("released referee").into_inner())
}

#[must_use]
pub fn sequence(whole: bool) -> [Outcome; 2] {
    run_sequence(whole, false)
}

/// The unchanged file store created while the shipped client could receive only two memberships.
#[must_use]
pub fn legacy_store() -> [Outcome; 2] {
    run_sequence(false, true)
}

fn run_sequence(whole: bool, legacy: bool) -> [Outcome; 2] {
    stories::set(Story::Adopt);
    stories::setup_settings(world::Phase::Restart);
    let transport = forge();
    let store = Rc::new(RefCell::new(Store::new()));
    let mut disk = temper_playground::machine::fresh();
    temper_playground::machine::setup(&mut disk);
    let inputs = Rc::new(Inputs::new());
    let (disk, before) = phase(false, whole, legacy, disk, store.clone(), &transport, &inputs);
    let (_, after) = phase(true, whole, false, disk, store, &transport, &inputs);
    [before, after]
}

/// Only the model's goal-through-landing phase, without its cold restart.
pub(crate) fn goal_over_worker_link() {
    stories::set(Story::Adopt);
    stories::setup_settings(world::Phase::Restart);
    let transport = forge();
    let store = Rc::new(RefCell::new(Store::new()));
    let mut disk = temper_playground::machine::fresh();
    temper_playground::machine::setup(&mut disk);
    let inputs = Rc::new(Inputs::new());
    phase(false, true, false, disk, store, &transport, &inputs);
}

fn bridged_readback(procs: &[Proc]) -> Result<(), String> {
    use skein_fake_llm_domain::api::Part;
    let queries: Vec<_> =
        procs
            .iter()
            .filter_map(|proc| if let Proc::Peer(peer) = proc { Some(peer) } else { None })
            .flat_map(|peer| peer.observations())
            .filter_map(|seen| {
                if let skein_fake_peers::llm::Observation::Query { query, .. } = seen { Some(query) } else { None }
            })
            .collect();
    if !(queries.iter().any(|query| {
        query.messages.iter().flat_map(|message| message.parts.iter()).any(|part| {
            let bytes = match part {
                Part::Text { text } => text,
                Part::Opaque { bytes } => bytes,
                Part::ToolOutput { output, .. } => output,
                Part::ToolCall { .. } => return false,
            };
            bytes
                .windows(crate::worker_openings::MESSAGE.len())
                .any(|part| part == crate::worker_openings::MESSAGE.as_bytes())
        })
    })) {
        return Err(String::from("the run read its message across the bridge"));
    }
    if !(queries.iter().any(|query| {
        let parts: Vec<_> = query.messages.iter().flat_map(|message| message.parts.iter()).collect();
        parts.iter().any(|part| if let Part::ToolCall { id, name, .. } = part {
            name.as_ref() == b"read_task" && parts.iter().any(|answer| matches!(answer, Part::ToolOutput { id: answered, is_error: false, output } if answered == id && !output.starts_with(b"Error:")))
        } else { false })
    })) { return Err(String::from("the run read its host call's answer across the bridge")); }

    Ok(())
}

const INCIDENT_WAY: &[u8] = br#"headline = "Earlier work"
start = "goal"
[tasks.goal]
executor = { agent = "incident" }
contract = "report"
tracked = true
delegates = { change = {} }
[tasks.change]
executor = "change"
into = "base"
producer = "build"
[tasks.build]
executor = { agent = "incident" }
contract = "change"
"#;

fn forge() -> temper_fake_git_hosted::Typed {
    use skein_fake_forge_domain::{self as fake, api};
    let mut config = temper_playground::documents::hosted_git::config();
    // Two service calls and the hosted git can be in flight together.
    config.limits.calls = 4;
    config.limits.page_size = 8; // The service requests eight rows per forge page.
    // Forge API timestamps and the service's outbox positions share UTC.
    config.skew = fake::Skew::Ahead(skein_lib::Duration::from_nanos(skein_sim::Config::calm().wall.as_nanos()));
    let mut domain = fake::Domain::new(&config, fixtures::SEED);
    fake::repository(
        &mut domain,
        &config,
        api::Setup {
            id: fixtures::REPOSITORY,
            name: b"acme/app".as_slice().into(),
            default: b"main".as_slice().into(),
            tree: Box::new([
                api::File { path: b"conflict.txt".as_slice().into(), content: b"base\n".as_slice().into() },
                api::File {
                    path: b".temper/ways.toml".as_slice().into(),
                    content: b"offer = ['goal']\n".as_slice().into(),
                },
                api::File { path: b".temper/ways/goal.toml".as_slice().into(), content: INCIDENT_WAY.into() },
                api::File {
                    path: b".temper/charters/incident.md".as_slice().into(),
                    content: b"+++\nsettings = 'goal'\n+++\nComplete the earlier work.\n".as_slice().into(),
                },
            ]),
            workflows: Box::new([]),
            labels: Box::new([]),
            protection: None,
            hooked: false,
            checks: api::Checks {
                sequence: None,
                head_pace: Box::new([]),
                cues: Box::new([]),
                contexts: Box::new([b"check".as_slice().into()]),
                latency_min: skein_lib::Duration::ZERO,
                latency_max: skein_lib::Duration::ZERO,
                silent: 0,
                passes: 1000,
                reruns: 0,
                cue: None,
            },
        },
    );
    fake::grant(&mut domain, b"acme/app", fixtures::WORKER_USER, api::Permission::Write);
    let forge = Rc::new(RefCell::new(skein_fake_peers::forge::Forge::new(domain, config)));
    let mut transport = temper_fake_git_hosted::Typed::new(forge, &stories::forge_table());
    let identity = temper_playground::documents::hosted_git::identity();
    transport.authenticate(Some(&(identity.login, identity.token)));
    transport
}
