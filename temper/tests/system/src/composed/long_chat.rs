//! Long saved conversations cross the engine, worker decoding and Smith admission.
//! Contract: temper/docs/design/domain/agent/README.md, 6; jig/docs/design/domain/engine/briefs.md, 1.
use super::{World, engine, open_config, parties, people, tasks, text_script, worker};

const HISTORY_BYTES: u32 = 2 * 1_048_576;
const EXCHANGES: u8 = 22;
const DESCRIPTION: &[u8] = b"Write the description of the configuration we agreed.";
const ANSWER: &[u8] = b"The configuration description is ready.";
const INSTRUCTIONS: &[u8] = b"You configure temper for the person.";

fn config(seed: u64) -> engine::Config {
    let mut config = open_config(seed);
    config.core.defaults.charters[0].policy.instructions = INSTRUCTIONS.into();
    let mut owner = config.core.owners[0].clone();
    owner.project = people::DEPLOYMENT;
    config.core.owners = Box::new([config.core.owners[0].clone(), owner]);
    let settings = jig_domain_core::ToolFamilies::JIG.settings;
    config.core.defaults.charters[0].policy.tools.0 |= settings;
    config.core.defaults.rules.ceiling.tools.0 |= settings;
    config.core.seed_projects[0].policy.policy.ceiling.tools.0 |= settings;
    for role in &mut config.core.seed_projects[0].policy.policy.roles {
        role.authority.tools.0 |= settings;
    }
    config.core.settings.resume_bytes = HISTORY_BYTES;
    config
}

fn window_config(seed: u64) -> engine::Config {
    let mut config = config(seed);
    config.core.settings.resume_bytes = 32768;
    config
}

fn reply() -> Vec<u8> {
    vec![b'x'; 48 * 1024]
}

fn recovery_script() -> super::Script {
    let mut script = text_script(ANSWER);
    script.cue = INSTRUCTIONS.into();
    script
}

fn limits(limits: &mut engine::Limits) {
    limits.journal.transcript_bytes = HISTORY_BYTES;
    limits.journal.run_bytes = 8192;
    limits.loads.transcript_bytes = 65536;
    limits.loads.bytes = 262_144;
    limits.loads.read_bytes = 262_144;
    limits.loads.reply_bytes = 262_144;
    limits.people.requests = 64;
    limits.people.initial_owners = 2;
}

impl World {
    /// Replay 22 configuring exchanges beyond the sighting's byte count.
    /// Mode 0 bounds engine resume bytes, 1 bounds worker decoding, and 2
    /// bounds Smith history admission after restarting both roots.
    pub fn recover_long_chat(mode: u8) {
        let reply = reply();
        let mut world = Self::long_chat(mode, &reply);
        world.replay_long_chat(&reply);
        world.recover_description(mode);
    }

    /// Modes 1 and 2 build their history on one configuration: the exchanges
    /// run once, and mode 2 recovers from a copy of the world made before mode 1's recovery.
    pub fn recover_long_chat_pair() {
        let reply = reply();
        let mut world = Self::long_chat(1, &reply);
        world.replay_long_chat(&reply);
        let mut copy = world.restarted_copy(&reply);
        copy.assert_long_chat();
        world.recover_description(1);
        copy.recover_description(2);
    }

    /// Repeated real activations retain over a MiB of valid turns: the
    /// system tier joins history decoding, worker classification and recovery.
    fn replay_long_chat(&mut self, reply: &[u8]) {
        self.run();
        for number in 1..EXCHANGES {
            let proposal = self.pending_configuration();
            self.lanes[0].process.resume(exchange(&self.restart_config, reply, u32::from(number) + 1));
            self.act(
                parties::Ask::Decision { proposer: parties::Proposer::Task(1), proposal, accept: true },
                [number; 16],
            );
            self.run();
        }
        self.assert_long_chat();
    }

    fn assert_long_chat(&self) {
        let bytes: usize = self.store.rows.values().filter_map(transcript_bytes).sum();
        assert!(bytes > 1_053_156, "valid saved turns cross the observed correlation: {bytes}");
        assert_eq!(self.observed.assignments, usize::from(EXCHANGES));
        assert_eq!(self.long_task().tries(), tasks::Tries::NONE, "these claims are not lost");
    }

    fn long_chat(mode: u8, reply: &[u8]) -> Self {
        let mut world = Self::configured_limits(
            933,
            exchange(&config(933), reply, 1),
            false,
            if mode == 0 { window_config } else { config },
            limits,
        );
        let bounds = &mut world.lanes[0].worker_env.limits;
        bounds.host.transcript_bytes = u64::from(HISTORY_BYTES);
        bounds.agent.transcript_bytes = u64::from(HISTORY_BYTES);
        bounds.reply_bytes = 8192;
        bounds.agent.call_bytes = 8192;
        bounds.checkout.message_bytes = 8192;
        bounds.host.turn_bytes = 65536;
        bounds.agent.turn_bytes = 65536;
        bounds.host.turn_queue_bytes = 131_072;
        bounds.agent.unacknowledged_bytes = 131_072;
        world.lanes[0].worker = worker::Domain::new(bounds, Box::new([]));
        world.lanes[0].process.history_messages = Some(257);
        world
    }

    /// The world as it stands once both roots restart from this one's committed history.
    /// The root and the worker are no part of the copy: neither can be cloned, and a restart
    /// builds both anew. The copy keeps what outlives a restart: the durable store, the
    /// clocks, the person and what the world has seen, with the parked process resumed to
    /// the recovery's script. Mode 2 is the recovery that restarts, so it recovers from this.
    fn restarted_copy(&self, reply: &[u8]) -> Self {
        assert!(self.store.idle(), "copy between committed activations");
        assert!(self.finding.is_none() && self.replay.is_none() && self.walk.is_none());
        let mut copy = Self::long_chat(2, reply);
        copy.store = self.store.fork();
        copy.env.now = self.env.now;
        copy.env.wall = self.env.wall;
        copy.iteration = self.iteration;
        copy.checks = self.checks.clone();
        copy.ends = self.ends.clone();
        copy.party = self.party.clone();
        copy.observed = self.observed.clone();
        copy.adoption = self.adoption;
        let (lane, own) = (&self.lanes[0], &mut copy.lanes[0]);
        own.worker_env.now = lane.worker_env.now;
        own.worker_env.wall = lane.worker_env.wall;
        own.disk = lane.disk.clone();
        own.assignment.clone_from(&lane.assignment);
        own.process = lane.process.resumed(recovery_script());
        own.process.history_messages = Some(8);
        copy.restart_long_chat();
        copy
    }

    fn recover_description(&mut self, mode: u8) {
        match mode {
            // Mode 2's copy restarted and resumed when it was made (`restarted_copy`).
            0 | 2 => {}
            1 => self.lanes[0].worker_env.limits.agent.transcript_bytes = 32768,
            _ => panic!("unknown history boundary"),
        }
        if mode != 2 {
            self.lanes[0].process.resume(recovery_script());
        }
        self.act(parties::Ask::Say { task: parties::Task::Last, words: DESCRIPTION.into(), release: None }, [80; 16]);
        for _ in 0..20000 {
            self.tick();
            if self.lanes[0].process.answered.is_some_and(|(turns, _)| turns > 0)
                && self.observed.answers > usize::from(EXCHANGES)
            {
                self.run();
                self.assert_description(mode);
                return;
            }
        }
        panic!(
            "unusable history did not recover: {:?}; tries={:?}; phase={:?}",
            self.observed,
            self.long_task().tries(),
            self.long_task().phase
        );
    }

    fn restart_long_chat(&mut self) {
        assert!(self.store.idle(), "restart between committed activations");
        self.replace_root(config(self.seed));
        self.root_events = super::VecDeque::from([engine::Event::Restart { pending: false }]);
        self.protocol = super::Protocol::default();
        self.lanes[0].worker = worker::Domain::new(&self.lanes[0].worker_env.limits, Box::new([]));
        self.lanes[0].worker_events = super::VecDeque::from([worker::Event::Ready]);
        self.opened = false;
        self.ends.restarted(self.env.now);
    }

    fn assert_description(&self, mode: u8) {
        assert!(self.assignment().transcript.is_empty(), "unusable history starts fresh, mode {mode}");
        assert_eq!(self.assignment().task, 1, "the same chat answers");
        assert!(self.prompt_contains(DESCRIPTION), "the pending person's words reach Smith");
        assert!(
            self.prompt_contains(b"xxxxxxxxxxxxxxxx"),
            "the fresh activation carries the transcript tail, mode {mode}"
        );
        assert!(
            self.agent().turns().iter().flat_map(|turn| &turn.messages).flat_map(|message| &message.content).any(
                |block| {
                    matches!(block, smith_domain_session::llm::Block::Text { text, .. } if text.as_ref() == ANSWER)
                }
            ),
            "Smith answers the description request"
        );
        assert!(self.long_task().tries().lost == 0 && self.long_task().tries().invalid == 0);
    }

    fn prompt_contains(&self, words: &[u8]) -> bool {
        self.agent().prompts().iter().any(|prompt| {
            skein_lib::bytes::find(&prompt.system, words).is_some()
                || prompt.messages.iter().flat_map(|message| &message.parts).any(|part| {
                    matches!(part, skein_fake_llm_domain::api::Part::Text { text }
                        if skein_lib::bytes::find(text, words).is_some())
                })
        })
    }

    fn long_task(&self) -> &tasks::TaskRecord {
        let row = self.store.rows.get(&super::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(1))));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))) = row else {
            panic!("the configuring chat is live")
        };
        task
    }

    fn pending_configuration(&self) -> u64 {
        self.long_task().proposal.as_ref().expect("the configuring agent proposed settings").number
    }
}

fn transcript_bytes(row: &engine::Record) -> Option<usize> {
    match row {
        engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn))) => {
            Some(turn.transcript.len())
        }
        engine::Record::Core(_) | engine::Record::Forge { .. } => None,
    }
}

fn exchange(config: &engine::Config, reply: &[u8], against: u32) -> super::Script {
    use jig_domain_core::{SettingsAnswer, reads::SettingDocument, settings as s};
    let mut charter = config.core.defaults.charters[0].clone();
    charter.policy.instructions =
        [INSTRUCTIONS, format!("\nExplain configuration revision {against}.").as_bytes()].concat().into_boxed_slice();
    let value = SettingsAnswer::Setting(SettingDocument {
        project: None,
        overlay: None,
        setting: s::Setting::Charter(1),
        revision: against,
        value: Some(s::Value::Charter(Box::new(charter))),
        application: None,
        proposed: None,
    });
    let text = temper_engine_smith::settings_text(&value, None, &config.core.defaults.models).expect("setting text");
    let (_, json) = std::str::from_utf8(&text).expect("setting text").split_once('\n').expect("setting heading");
    let value: serde_json::Value = serde_json::from_str(json.trim()).expect("setting JSON");
    let input = serde_json::json!({"against":against,"reason":"Keep the agreed configuration explicit.","items":[{"setting":{"kind":"charter","number":1},"set":value}]});
    let mut script = text_script(reply);
    script.cue = INSTRUCTIONS.into();
    let mut turns =
        vec![super::call(b"settings", b"{}"), super::call(b"propose_settings", input.to_string().as_bytes())];
    turns.extend(script.turns);
    script.turns = turns.into_boxed_slice();
    script
}
