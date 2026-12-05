//! The stock agreed-goal walk through real tool admission and durable answers.
//! Contract: temper/docs/design/domain/agent/charter.md, section 5, and temper/docs/design/domain/agent/agents.md, section 2.
use super::{
    Duration, Finish, Key, Line, Process, ReplyTo, Script, Token, Turn, VecDeque, World, engine, fake, people, run,
    tasks, worker,
};
use std::fmt::Write;
use temper_engine_domain_forge as forge;

/// Stock charters and policies on the composed world's fake model and forge.
pub(super) fn config(seed: u64) -> engine::Config {
    config_with_result_bytes(seed, temper_engine_domain_world::forge_routes::box_limits().tasks.result_bytes)
}

pub(super) fn config_with_result_bytes(seed: u64, result_bytes: u32) -> engine::Config {
    let mut config = super::config(seed);
    let llm = jig_protocol_config::Llm {
        endpoints: Box::default(),
        providers: Box::default(),

        models: (config.core.settings.models.clone())
            .into_iter()
            .enumerate()
            .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                first_read: None,
                number: u32::try_from(at).expect("bounded fixture models") + 1,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
            })
            .collect(),
    };
    let workers = config.core.defaults.workers.clone();
    let providers = config.core.defaults.providers.clone();
    config.core.defaults = temper_engine_service_stock::stock::with_models(llm.models.clone(), result_bytes);
    config.core.defaults.workers = workers;
    config.core.defaults.providers = providers;
    config.core.connectors = Box::new([1]);
    let mut policy = config.core.defaults.policies.get(&1).expect("stock policy").clone();
    let mut roles = policy.policy.roles.to_vec();
    for number in 1..4 {
        let mut role = roles[0].clone();
        role.number = number;
        roles.push(role);
    }
    policy.policy.roles = roles.into_boxed_slice();
    config.core.seed_projects[0].policy = policy;
    config.kinds_stock = temper_engine_domain::landing_stock(&[], &skein_lib::Map::with_capacity(0), 2, 4);
    config
}

fn plan_config(seed: u64) -> engine::Config {
    let mut config = config(seed);
    // The test drives this way's agent to its reserve, then resumes its plan.
    let goal = config.core.defaults.charters.iter_mut().find(|charter| charter.number == 5).expect("goal charter");
    goal.policy.turns = 64;
    goal.policy.reserve_turns = 1;
    goal.policy.resume = true;
    config
}

const PLAN: &str = r#"
headline = "Agree a plan"
start = "director"
takes = ["words"]

[tasks.director]
executor = { agent = "goal" }
contract = "report"
wakes = ["words", "results"]
delegates = { planner = {} }

[tasks.planner]
executor = { agent = "goal" }
contract = "report"
wakes = ["results", "questions", "words"]
delegates = { change = {} }

[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = []

[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

impl World {
    /// Start a director in its way; its planner must get agreement before changing the repository.
    #[must_use]
    pub fn agreed_goal(seed: u64, mut script: Script) -> Self {
        let director = Script {
            pace: None,
            cue: b"You run one goal.".as_slice().into(),
            turns: Box::new([
                call(b"start", br#"{"words":"Add CSV export to widget. Before anything is changed, tell me its plan and wait for my go-ahead.","agree":true}"#),
                call(b"wait", b"{}"),
            ]),
        };
        let mut world = Self::configured_limits(seed, director.clone(), true, plan_config, |limits| {
            limits.loads.loads = 3;
            limits.fleet.slots = 1;
        });
        world.work_start.entry =
            Some(super::work_start::work(b"goal", b"Get agreement before implementing CSV export.", 600));
        super::work_start::goal_recipe(&mut world, PLAN);
        script.cue = b"You run one goal.".as_slice().into();
        let head = world.forge.branch(b"org/repo", b"main").expect("main exists");
        let mut hex = String::new();
        for byte in skein_fake_forge_domain::object_bytes(head) {
            write!(&mut hex, "{byte:02x}").expect("writing to a string");
        }
        for turn in &mut script.turns {
            for line in &mut turn.lines {
                if let Line::Call { name, arguments } = line
                    && name.as_ref() == b"read_forge"
                {
                    *arguments = String::from_utf8(arguments.to_vec())
                        .expect("fixture JSON")
                        .replace("0000000000000000000000000000000000000001", &hex)
                        .into_bytes()
                        .into_boxed_slice();
                }
            }
        }
        world.scripts = VecDeque::from([director, script]);
        world
    }
}

/// One model completion that calls the named tool with the supplied JSON.
#[must_use]
pub fn call(name: &[u8], arguments: &[u8]) -> Turn {
    Turn {
        lines: Box::new([Line::Call { name: name.into(), arguments: arguments.into() }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    }
}

/// Worker capacities for stock inboxes and the recorded repository reads.
pub(super) fn worker_limits(engine: &engine::Limits) -> worker::Limits {
    let mut limits = super::worker_limits();
    limits.bounds.turns = 800;
    limits.bounds.time = Duration::from_secs(28_800);
    // Retain the stock chat's 64-turn activation across its resume.
    limits.host.transcript_bytes = 131_072;
    limits.agent.transcript_bytes = 131_072;
    // An opening turn keeps its supplied system text beside its conversation messages.
    limits.host.turn_bytes = limits.host.transcript_bytes;
    limits.agent.turn_bytes = limits.agent.transcript_bytes;
    limits.host.turn_queue_bytes = limits.host.turn_bytes * u64::from(limits.agent.turns);
    limits.agent.unacknowledged_bytes = limits.host.turn_queue_bytes;
    limits.bounds.message_bytes = engine.tasks.message_bytes.max(4096);
    limits.bounds.inbox = engine.tasks.run_inbox.max(8);
    limits.host.inbox = limits.bounds.inbox;
    limits.host.held = limits.bounds.inbox;
    limits.agent.messages = limits.bounds.inbox;
    limits.host.event_bytes = u64::from(limits.bounds.message_bytes);
    // The worker adds two separator bytes to each host event.
    limits.agent.message_bytes = (limits.host.event_bytes + 2).max(8192);
    // Stock walks carry repository remotes as well as basenames.
    limits.checkout.name_bytes = 256;
    limits.reply_bytes = 8192;
    limits
}

// The world plays the person's inbox directly; the chat needs no notice activation.
/// Keep routine chat notices without requesting extra model activations.
pub(super) fn quiet(member: &mut people::Member) {
    let wake = member.wake.as_mut().expect("chat fixture names its wake policy");
    wake.notices = people::WakeRule::Never;
    wake.news = people::WakeRule::Never;
    wake.results = people::ResultsWake::Never;
    wake.questions = false;
    wake.answers = false;
    wake.timers = false;
}

const ANSWER: Token = Token::new(902);

/// Acknowledge the direct fake person's durable inbox answer.
pub(super) fn answered(to: Token, reply: &people::Reply) -> bool {
    if to != ANSWER {
        return false;
    }
    assert!(matches!(reply, people::Reply::Outcome(people::Outcome::QuestionAnswered { .. })), "{reply:?}");
    true
}

impl World {
    /// Select the next task's script or restore its parked concrete history.
    pub(super) fn select_process(&mut self, task: u64) {
        if self.lanes[0].assignment.as_ref().is_some_and(|previous| previous.task == task) {
            if self.lanes[0].process.answered.is_some() {
                self.lanes[0].process.resume(Script { pace: None, cue: Box::default(), turns: Box::default() });
            }
            return;
        }
        let next = if let Some(mut parked) = self.parked.remove(&task) {
            if !parked.prepared() {
                let turns = if task == 1 && self.playback.is_none() {
                    Box::from([call(b"wait", b"{}")])
                } else {
                    Box::default()
                };
                parked.resume(Script { pace: None, cue: Box::default(), turns });
            }
            parked
        } else if self.playback.is_some() {
            let mut process =
                Process::new(self.seed, Script { pace: None, cue: Box::default(), turns: Box::default() });
            process.wire = true;
            process
        } else if let Some(script) = self.scripts.pop_front() {
            let mut process = Process::new(self.seed, script);
            // Copy deliveries use the real tool decoder so the way is carried with title and body.
            process.wire = self.store.rows.contains_key(&Key::Forge(forge::Key::Copy(task)));
            process
        } else {
            return;
        };
        let previous = core::mem::replace(&mut self.lanes[0].process, next);
        if let Some(assignment) = &self.lanes[0].assignment {
            assert!(
                previous.answered.is_some() || previous.prepared(),
                "one live process per slot: previous {}, next {task}",
                assignment.task
            );
            self.parked.insert(assignment.task, previous);
        }
    }

    /// Answer the pending plan through the authenticated person's inbox after parking.
    pub fn answer_goal(&mut self, words: &[u8], script: Script) {
        let task = self.assignment().task;
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
            self.store.rows.get(&key)
        else {
            panic!("live goal");
        };
        let question = row.questions[0].number;
        let tasks::Party::Task(requester) = row.questions[0].asked else { panic!("question to the chat") };
        self.lanes[0].process.resume(script);
        self.answer_from_goal(
            requester,
            task,
            question,
            words,
            vec![call(b"finish", br#"{"report":"The agreed plan is complete."}"#)],
        );
    }

    pub(super) fn answer_from_goal(&mut self, goal: u64, asker: u64, question: u64, words: &[u8], then: Vec<Turn>) {
        let input = serde_json::json!({"target":asker,"form":"answer","question":question,
            "words":std::str::from_utf8(words).expect("answer text")});
        let process = if self.assignment().task == goal {
            &mut self.lanes[0].process
        } else {
            self.parked.get_mut(&goal).expect("parked goal")
        };
        let mut turns = vec![call(b"message", input.to_string().as_bytes()), call(b"wait", b"{}")];
        turns.extend(then);
        process.resume(Script {
            pace: None,
            cue: b"You run one goal.".as_slice().into(),
            turns: turns.into_boxed_slice(),
        });
        let key = [u8::try_from(question + 100).expect("fixture question number"); 16];
        self.act(
            super::parties::Ask::Say { task: super::parties::Task::Number(goal), words: words.into(), release: None },
            key,
        );
    }

    /// Answer a numbered question as the authenticated person, on the task shown in their inbox.
    pub fn answer_inbox_question(&mut self, requester: u64, question: u64, words: &[u8]) {
        self.root_events.push_back(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Message {
                        task: requester,
                        words: words.into(),
                        kind: jig_domain_contract::ops::MessageKind::Answer { question },
                    },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(ANSWER),
                        sign_in: self.party.sign_in.expect("signed in"),
                        key: [45; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::default(),
            kinds: Box::new([]),
        }));
    }

    /// Hold the person's answer past parking with no active process to drive.
    pub fn hold_goal(&mut self, duration: Duration) {
        assert!(matches!(self.agent().answer(), run::Answer::Parked { .. }));
        self.jump(duration);
        self.tick();
    }

    /// Assert that the waiting plan owns its answer route and has made no change.
    pub fn pending_plan(&self) {
        let task = self.assignment().task;
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
            self.store.rows.get(&key)
        else {
            panic!("the goal stays live");
        };
        assert!(row.asked_requester);
        assert_eq!(row.questions.len(), 1);
        assert_eq!(self.forge.branches(b"org/repo"), [b"main".to_vec()]);
        assert_eq!(self.observed.assignments, 2, "no change agent before the answer");
        assert!(
            !self.forge.observations().iter().any(|observation| matches!(
                observation,
                skein_fake_forge_domain::Observation::Opened { kind: fake::Kind::Pull, .. }
            )),
            "no pull request before the answer"
        );
    }

    /// Supply the next change agent's model script, without choosing its assignment.
    pub fn next_script(&mut self, script: Script) {
        self.scripts.push_back(script);
    }
}

impl World {
    /// Drive the change and the goal until the goal's successful result is durable.
    pub fn finish_goal(&mut self) {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(2)));
        for _ in 0..10000 {
            if self.lanes[0].process.answered.is_some()
                && self.root_events.is_empty()
                && self.lanes[0].worker_events.is_empty()
                && !self.committing()
            {
                self.jump(Duration::from_secs(1));
            }
            self.tick();
            if let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
                self.store.rows.get(&key)
            {
                assert!(matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_))), "{row:?}");
                return;
            }
        }
        panic!(
            "goal did not end: {:?}; task {}, attempt {}",
            self.observed,
            self.assignment().task,
            self.assignment().attempt
        );
    }
}

/// The fake CI completes one successful build for each pushed head.
pub(super) fn checks() -> fake::Checks {
    fake::Checks {
        sequence: None,
        head_pace: Box::new([]),
        cues: Box::default(),
        contexts: Box::new([b"build".as_slice().into()]),
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        silent: 0,
        passes: 1000,
        reruns: 0,
        cue: None,
    }
}

impl World {
    /// Verify the agreed file, pull request, successful goal and cumulative funding ledger.
    pub fn assert_goal_landed(&mut self) {
        let head = self.forge.branch(b"org/repo", b"main").expect("main exists");
        assert_eq!(
            self.forge.api(
                b"org/repo",
                1,
                fake::Op::Read(fake::Read::File { commit: head, path: b"export.csv".as_slice().into() })
            ),
            Ok(fake::Answer::File(b"fruit,count\n".as_slice().into()))
        );
        assert!(self.forge.observations().iter().any(|observation| matches!(
            observation,
            skein_fake_forge_domain::Observation::Opened { kind: fake::Kind::Pull, .. }
        )));
        assert!(
            self.forge
                .observations()
                .iter()
                .any(|observation| matches!(observation, skein_fake_forge_domain::Observation::Merged { .. }))
        );
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(2)));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
            self.store.rows.get(&key)
        else {
            panic!("ended goal");
        };
        let spent = self
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(
                    terminal,
                ))) if terminal.task == 2 => Some(terminal.cumulative),
                engine::Record::Core(_) | engine::Record::Forge { .. } => None,
            })
            .sum::<u64>();
        assert_eq!(row.numbers.spent, spent, "activations add to the same monetary ledger");
        assert!(spent > 2);
        assert!(spent + row.numbers.spent_below <= row.numbers.budget);
        let prompt = &self.agent().prompts()[0];
        assert_eq!(prompt.choice, skein_fake_llm_domain::api::ToolChoice::Auto);
        assert!(String::from_utf8_lossy(&prompt.system).contains("At open, you have 64 turns"));
        assert!(prompt.messages.iter().flat_map(|message| &message.parts).any(|part| {
            let bytes = match part {
                skein_fake_llm_domain::api::Part::Text { text } => text.as_ref(),
                skein_fake_llm_domain::api::Part::ToolOutput { output, .. } => output.as_ref(),
                skein_fake_llm_domain::api::Part::Opaque { .. } | skein_fake_llm_domain::api::Part::ToolCall { .. } => {
                    return false;
                }
            };
            String::from_utf8_lossy(bytes).contains("Earlier exhaustion and finish-now instructions are superseded")
        }));
    }
}
