//! Public document access for the helper stories, on a scripted worker's reports.
use super::{
    Duration, Engine, Event, Front, Handle, Latest, Link, List, Net, Story, Time, Watchable, client, fixtures,
};
use jig_client::contract as c;
use jig_fake_workers::{Call, Script, Worker};
const ME: Handle = Handle { asker: client::Asker::JIG, number: 20 };
const TASK_WATCH: Handle = Handle { asker: client::Asker::JIG, number: 21 };
const LINES: Handle = Handle { asker: client::Asker::JIG, number: 22 };
const READY: Duration = Duration::from_secs(1);
const WRITING: Duration = Duration::from_millis(100);
const WORKER: u64 = 1;
const TURN: u32 = 1;
const CHAT: u64 = 1;
impl Story {
    #[must_use]
    pub fn writing_chat(seed: u64) -> Self {
        Self::writing_chat_then(seed, Script::Park)
    }

    /// Keep the chat's turn live after it delegates, without sending a parked answer.
    #[must_use]
    pub fn writing_chat_without_parking(seed: u64) -> Self {
        Self::writing_chat_then(seed, Script::Wait)
    }

    fn writing_chat_then(seed: u64, after_delegate: Script) -> Self {
        let scripts = vec![
            Box::new([
                Script::Writing,
                Script::Text { turn: TURN, offset: 0, text: Box::from(b"Writing".as_slice()) },
                Script::Silence { for_: WRITING },
                Script::Call(Call::Delegate { words: Box::from(b"ask the requester".as_slice()), budget: 10 }),
                after_delegate,
            ]) as Box<[Script]>,
            Box::new([
                Script::Call(Call::Question { target: CHAT, words: Box::from(b"Which next?".as_slice()) }),
                Script::Wait,
            ]),
        ];
        let peers = jig_core_kit::peers::Peers::new(vec![Worker::new(WORKER, 1, scripts)], Vec::new());
        let mut config = jig_test_profile::config(seed);
        let mut rules = config.core.defaults.rules.clone();
        rules.maximum_run_spend = 20;
        let policy = config.core.seed_projects[0].policy.policy.clone();
        config.core.defaults.rules =
            (jig_domain_authority::Domain::new(rules, fixtures::owner_limits().engine.authority)
                .expect("chat run budget leaves room for its delegate"))
            .rules()
            .clone();
        config.core.seed_projects[0].policy.policy = policy;
        // The delegate first waits for the conversation. Only at its question
        // bound does the question pass to the conversation's requester.
        let mut limits = fixtures::owner_limits();
        limits.engine.waits.question = Duration::from_millis(200);
        let mut story = Self {
            front: Front::new(seed),
            second: None,
            engine: Engine::with_peers(seed, &limits, config, peers),
            net: Net::new(seed),
            now: Time::ZERO,
            seen: Vec::new(),
        };
        story.event(Event::Start { kept: List::with_capacity(0) });
        story.advance();
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == Link::Live, READY));
        story.watch(ME, Watchable::Jig(c::Subject::Me));
        story
    }
    pub fn watch_chat_facts(&mut self, task: u64) {
        self.watch(TASK_WATCH, Watchable::Jig(c::Subject::Task { task }));
        let query = c::TaskQuery { tracked: None, ..fixtures::task_query(fixtures::PROJECT) };
        self.watch(LINES, Watchable::Jig(c::Subject::Tasks { query, window: 2 }));
    }
    #[must_use]
    pub fn me(&self) -> Option<&c::Me> {
        match self.client.document(ME)?.latest {
            Some(Latest::Jig(c::Delivery::Me(me))) => Some(me),
            _ => None,
        }
    }
    #[must_use]
    pub fn line(&self, task: u64) -> Option<&c::TaskLine> {
        fixtures::task_lines(self, LINES)?.rows.iter().find(|row| row.chip.task == task)
    }
    #[must_use]
    pub fn chat_document(&self) -> Option<&c::Task> {
        match self.client.document(TASK_WATCH)?.latest {
            Some(Latest::Jig(c::Delivery::Task(task))) => Some(task),
            _ => None,
        }
    }
    #[must_use]
    pub fn chat_statuses(&self, task: u64) -> Option<(client::facts::ChatStatus, client::facts::ChatStatus)> {
        let me = self.me()?;
        let page = self.chat_document()?;
        let line = self.line(task)?;
        Some((
            client::facts::chat_status(&page.chip, &page.waits_on, page.run_wait.as_ref(), page.project, me),
            client::facts::chat_status(&line.chip, &line.waits_on, None, line.project, me),
        ))
    }
}
