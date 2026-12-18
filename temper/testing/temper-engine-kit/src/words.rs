//! Words and amendments to a task, and the words its runs were handed: what a person says to a change in
//! work, what a goal rules on it, and what the producer reads of both.
use crate::agents::{charters, live};
use crate::palette::HOME;
use crate::script::Who;
use crate::{D, TICKS};
use jig_domain_contract::ops::{Actor, Amending, MessageKind, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::fixtures;

/// The reason the kit gives an amendment.
const REASON: &[u8] = b"Amended";

impl D {
    /// The person sends words to the task, as the owner does on its page.
    pub fn tell(&mut self, task: u64, words: &str) {
        if let Err(why) = self.try_tell(task, words) {
            panic!("the words to task {task} were refused: {why}");
        }
    }

    /// Like `tell`, but where the words are refused, the refusal comes back in place of a panic.
    pub fn try_tell(&mut self, task: u64, words: &str) -> Result<(), String> {
        self.try_act(task, Op::Message { task, words: words.as_bytes().into(), kind: MessageKind::Words })
    }

    /// The requester amends the task's words: the run of the goal that asked for it, while that run is running,
    /// and the person otherwise. The task's parameters stay as they are.
    pub fn amend(&mut self, task: u64, words: &str) {
        let row = live(&self.world, task);
        let revision = row.revisions.spec;
        let spec = row.spec.clone();
        let running = match row.requester {
            tasks::Party::Task(requester) => match live(&self.world, requester).phase {
                tasks::Phase::Active(tasks::Active::Running { attempt }) => {
                    self.world.assigned.iter().find(|run| run.task == requester && run.attempt == attempt).cloned()
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(run) = running {
            let amendment = fixtures::task_amendment(Some(words.as_bytes()), None, REASON);
            let number = self.call_number();
            let answer = self.world.scripted_call(
                &run,
                number,
                engine::Tool::Amend { keep_parameters: true, target: task, revision, amendment },
            );
            assert!(matches!(answer, engine::CallAnswer::Amended { .. }), "task {task} was not amended: {answer:?}");
            return;
        }
        let parameters = spec
            .parameters
            .iter()
            .map(|parameter| match parameter {
                tasks::Parameter::Number { name, value } => people::Parameter::Number { name: *name, value: *value },
                tasks::Parameter::Bytes { name, value } => {
                    people::Parameter::Bytes { name: *name, value: value.clone() }
                }
                tasks::Parameter::Resource { name, connector, resource } => {
                    people::Parameter::Resource { name: *name, connector: *connector, resource: *resource }
                }
            })
            .collect();
        let amendment = people::Amendment {
            tracked: None,
            addressed: None,
            instructions: None,
            spec: Some(people::Spec {
                words: words.as_bytes().into(),
                parameters,
                inputs: spec.inputs.clone(),
                asks: spec.asks,
            }),
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: REASON.into(),
            cadence: None,
            name: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
        if let Err(why) = self.try_act(task, Op::Amend { task, revision, change }) {
            panic!("the amendment of task {task} was refused: {why}");
        }
    }

    /// The words the runs matching `who` were handed, in order: for each run its brief's text, the messages it
    /// was offered with, then the messages that reached it live and are still unread.
    #[must_use]
    pub fn told(&self, who: Who) -> Vec<Box<[u8]>> {
        let mut told = Vec::new();
        for run in &self.world.assigned[..self.agents.runs] {
            if !self.is_for(run, who) {
                continue;
            }
            for section in &run.sections {
                if let engine::BriefBody::Text(text) = &section.body {
                    told.push(text.clone());
                }
            }
            told.extend(run.messages.iter().map(|word| word.words.clone()));
            let live_words = self.world.delivered_messages.get(&(run.task, run.attempt)).into_iter().flatten();
            for number in live_words {
                if run.messages.iter().any(|word| word.number == *number) {
                    continue;
                }
                told.extend(self.inbox(run.task).filter(|word| word.number == *number).map(|word| word.words.clone()));
            }
        }
        told
    }

    /// The unread words of a live task.
    fn inbox(&self, task: u64) -> impl Iterator<Item = &tasks::Word> {
        let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)));
        match self.world.store.rows.get(&key) {
            Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) => row.inbox.iter(),
            _ => [].iter(),
        }
    }

    /// Whether the run is one `who` names.
    fn is_for(&self, run: &engine::Assignment, who: Who) -> bool {
        match who {
            Who::Task(task) => self.within(run.task, task),
            Who::Charter(charter) => {
                let project = [tasks::Key::Live(run.task), tasks::Key::Ended(run.task)].into_iter().find_map(|key| {
                    match self.world.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(key))) {
                        Some(engine::Record::Core(jig_domain_core::Record::Tasks(
                            tasks::Stored::Live(row) | tasks::Stored::Ended(row),
                        ))) => match row.scope() {
                            Some(tasks::CharterRef::Project(name)) => Some(name.clone()),
                            _ => None,
                        },
                        _ => None,
                    }
                });
                let name = project.unwrap_or_else(|| charters().get(&run.charter).cloned().unwrap_or_default());
                charter.as_bytes() == name.as_ref()
            }
        }
    }

    /// Park the run with no work in hand, so that words or an amendment wake it again.
    pub(crate) fn rest(&mut self, run: &engine::Assignment) {
        self.park(run);
    }

    /// An act of the owner in the project `task` runs in, and the wait for its outcome: its refusal, if any.
    fn try_act(&mut self, task: u64, op: Op) -> Result<(), String> {
        let project = self.projects.get(&task).copied().unwrap_or(HOME);
        let key = self.next_key();
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Project(project),
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(_)) => return Ok(()),
                Some(reply) => panic!("the act on task {task} got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act on task {task} got no outcome");
    }
}
