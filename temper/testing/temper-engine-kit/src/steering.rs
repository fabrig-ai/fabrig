//! A chat's milestone: the goals its offer makes, the world's play of them, and the chat steering them.
//!
//! A chat offers a milestone by delivering its copy with the goals file the test asked of it (a file whose path
//! ends `goals.md`; it is read, as the chat's worker reads it, and not committed). The goals the accepted offer
//! makes are played as any goal is: they make the changes the test named for them (`goals_make`), or none.
//! A woken chat steers by the calls an `Act::Steer` lists, one level down: words, a deferral, an amendment, a
//! cancellation; the kit keeps what each was answered.
use crate::D;
use crate::agents::live;
use crate::palette::{File, HOME};
use jig_domain_contract::ops::Op;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_world::fixtures::task_amendment;
use temper_protocol_worker_wire::v1 as wire;

/// The reason the kit gives an amendment of a goal.
const REASON: &[u8] = b"Follow the agreed order";

/// What a chat's run does to the tasks below it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Steer {
    /// Send words to a task.
    Tell { task: u64, words: &'static str },
    /// Defer every question the run heard until the task ends, saying so to its asker.
    Defer { until: u64, words: &'static str },
    /// Amend the goal to wait for another task as well.
    After { goal: u64, after: u64 },
    /// Cancel a task.
    Cancel { task: u64 },
}

/// A call a chat's run made, and how it was answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Steered {
    pub chat: u64,
    pub steer: Steer,
    /// The answer's words where the call was refused.
    pub refused: Option<String>,
}

/// Work a chat started, as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Started {
    pub task: u64,
    pub title: Box<[u8]>,
    /// For a milestone: how many goals it made, and how many have landed.
    pub goals: Option<(u32, u32)>,
    /// Where the work stands, in the words the page uses: `working`, `asks you`, `landed`.
    pub state: Box<[u8]>,
    /// How many of the work's questions the chat has answered by its judgement.
    pub answered: u32,
    /// The questions of the work that wait for the person: each one's number, and the card the chat made of it.
    pub waiting: Vec<(u64, Option<u64>)>,
    /// The reds the work's goals have open, by their keys.
    pub reds: Vec<String>,
}

impl D {
    /// The work the chat started, as its page lists it.
    pub fn started(&mut self, chat: u64) -> Vec<Started> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return Vec::new() };
        view.started
            .iter()
            .map(|work| Started {
                task: work.task,
                title: work.title.clone(),
                goals: work.milestone.map(|milestone| (milestone.goals, milestone.landed)),
                state: work.state.clone(),
                answered: work.answered,
                waiting: work.questions.iter().map(|question| (question.number, question.card)).collect(),
                reds: work.reds.iter().map(|red| String::from_utf8_lossy(&red.key).into_owned()).collect(),
            })
            .collect()
    }

    /// The goal's producers make these files, as (path, bytes), a change for each, in place of none.
    pub fn goals_make(&mut self, goal: u64, files: &[(&str, &str)]) {
        let files = files.iter().map(|(path, bytes)| (path.as_bytes().into(), bytes.as_bytes().into())).collect();
        self.files.insert(goal, files);
    }

    /// The owner lowers what they may spend on one task to `spend`, as the project's roles page has it, and the
    /// wait for the outcome. Returns what they could spend before.
    pub fn limit_owner_spend(&mut self, spend: u64) -> u64 {
        let key = engine::Key::Core(jig_domain_core::Key::People(people::Key::Policy(HOME)));
        let Some(engine::Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) =
            self.world.store.rows.get(&key)
        else {
            panic!("the project's policy")
        };
        let mut role = value.roles.iter().find(|role| role.number == 0).expect("the owner's role").clone();
        let was = std::mem::replace(&mut role.authority.spend, spend);
        self.act_on(0, Op::ChangePolicy { change: people::PolicyChange::Role(role) });
        was
    }

    /// The calls the chats' runs made as they steered, in order.
    #[must_use]
    pub fn steered(&self) -> &[Steered] {
        &self.steered
    }

    /// Take the goals file out of what the chat commits, and read it as its worker does: only a milestone offer
    /// carries goals.
    pub(crate) fn gathering(way: &str, files: Vec<File>) -> (Vec<File>, wire::DeliveryGoals) {
        if way != "milestone" {
            return (files, wire::DeliveryGoals::NotRead);
        }
        let (goals, files): (Vec<File>, Vec<File>) =
            files.into_iter().partition(|(path, _)| path.ends_with(b"goals.md"));
        let Some((_, file)) = goals.first() else { return (files, wire::DeliveryGoals::None) };
        let read = match engine::wire::goals::read(file) {
            Ok(read) => wire::DeliveryGoals::Read(wire::Goals {
                goals: skein_lib::List::from_boxed(
                    read.goals
                        .into_vec()
                        .into_iter()
                        .map(|goal| wire::Goal {
                            name: goal.name,
                            title: goal.title,
                            after: skein_lib::List::from_boxed(goal.after),
                            budget: goal.budget,
                            budget_line: goal.budget_line,
                            words: goal.words,
                            line: goal.line,
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                ),
            }),
            Err(fault) => wire::DeliveryGoals::Fault(wire::GoalsFault { line: fault.line, why: fault.why }),
        };
        (files, read)
    }

    /// The chat's run makes the calls, one after the other, and parks.
    pub(crate) fn steering(&mut self, run: &engine::Assignment, steps: Vec<Steer>) {
        for steer in steps {
            let tool = self.steer_tool(run, &steer);
            let number = self.call_number();
            let answer = self.world.scripted_call(run, number, tool);
            let refused = matches!(
                answer,
                engine::CallAnswer::ToolDenied { .. }
                    | engine::CallAnswer::MessageRefused(_)
                    | engine::CallAnswer::ControlRefused(_)
                    | engine::CallAnswer::ControlDenied { .. }
            )
            .then(|| format!("{answer:?}"));
            self.steered.push(Steered { chat: run.task, steer, refused });
        }
        self.park(run);
    }

    /// The run ends failed in its class, and the task is left to back off.
    pub(crate) fn crash(&mut self, run: &engine::Assignment) {
        let end = tasks::End::Failed(tasks::Class::Run);
        let event = self.world.protocol.answer(crate::CHANNEL, run.task, run.attempt, 0, end, engine::Parts::none());
        self.world.send(event);
    }

    fn steer_tool(&self, run: &engine::Assignment, steer: &Steer) -> engine::Tool {
        match steer {
            Steer::Tell { task, words } => engine::Tool::Message {
                target: *task,
                form: engine::MessageForm::Words,
                words: words.as_bytes().into(),
            },
            Steer::Defer { until, words } => {
                let heard = run
                    .messages
                    .iter()
                    .find(|word| word.kind == tasks::MessageKind::Question)
                    .unwrap_or_else(|| panic!("task {}'s run heard no question to defer", run.task));
                let tasks::Party::Task(asker) = heard.from else { panic!("the question comes from a task") };
                engine::Tool::Message {
                    target: asker,
                    form: engine::MessageForm::Defer {
                        question: heard.number,
                        until: tasks::DeferUntil::Task { task: *until },
                    },
                    words: words.as_bytes().into(),
                }
            }
            Steer::After { goal, after } => {
                let revision = live(&self.world, *goal).revisions.spec;
                let mut amendment = task_amendment(None, None, REASON);
                amendment.dependencies = Some(Box::new([*after]));
                engine::Tool::Amend { keep_parameters: true, target: *goal, revision, amendment }
            }
            Steer::Cancel { task } => {
                engine::Tool::Cancel { target: *task, reason: b"stop this work".as_slice().into() }
            }
        }
    }
}
