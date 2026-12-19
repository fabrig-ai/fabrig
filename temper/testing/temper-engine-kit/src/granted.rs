//! A standing triager granted ways: the grant's words (`Ways: change, milestone`) are the role's own, and its run
//! starts work in them by its tools. A way it may start by itself is made at once; a milestone is proposed, and
//! made only when its person accepts.
use crate::D;
use crate::agents::live;
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::reads::{Answer, Read};
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;

/// The stock charter the standing triager acts by.
const TRIAGER: u32 = 14;
/// What the granted triager may spend over its life.
const BUDGET: u64 = 190_000;

/// What a standing role's tool call (`Act::Start`, `Act::Propose`) was answered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Granted {
    /// The work was made: its task.
    Started(u64),
    /// The work waits for the person to accept it: the proposal's number, the task it will be, and whether the
    /// person it waits for is the deployment's owner.
    Proposed { proposal: u64, task: u64, owner: bool },
    /// The call was refused, in these words.
    Refused(String),
}

impl D {
    /// The owner makes a standing role in `project`, of the stock charter the triager acts by, with these words, as
    /// the roles page does, and it parks. Returns its task. A grant in its words (`Ways: change, milestone`) is the
    /// role's own. It is not the project's triager: it holds no findings.
    pub fn seat_standing_role(&mut self, project: u32, words: &str) -> u64 {
        let ask = self.world.standing(project, TRIAGER, BUDGET, words.as_bytes());
        let Some(Op::Create { batch: Batch::People(batch) }) = ask.ops.into_boxed().into_iter().next() else {
            panic!("the standing role's creation")
        };
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let made = self.act_in(sign_in, ApplicationScope::Project(project), Op::Create { batch: Batch::People(batch) });
        made.expect("the standing role was made");
        self.run_until_quiet();
        let role = self
            .world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                    if row.executor() == tasks::Executor::Agent { charter: TRIAGER } =>
                {
                    Some(row.number)
                }
                _ => None,
            })
            .max()
            .expect("the standing role was made");
        self.projects.insert(role, project);
        role
    }

    /// What the standing roles' tool calls were answered, in order.
    #[must_use]
    pub fn granted(&self) -> &[Granted] {
        &self.granted
    }

    /// Whether the task has been made: a page shows it, live or ended.
    pub fn is_made(&mut self, task: u64) -> bool {
        matches!(self.world.party_read(Read::Task { task }), Answer::Document(_) | Answer::Ended(_))
    }

    /// The run starts work by its `start` tool, in `way` or its first granted way, and parks.
    pub(crate) fn call_start(&mut self, run: &engine::Assignment, way: Option<&str>, words: &str) {
        let work = engine::RoleWork { way: way.map(|way| way.as_bytes().into()), ..engine::RoleWork::default() };
        // A gathering holds no branch and makes no change: it takes no repository.
        let repository = (way != Some("milestone")).then(|| crate::HOME_REPOSITORY.as_bytes().into());
        let call = engine::ChangeCall { work, ..engine::ChangeCall::words(words.as_bytes().into(), repository) };
        let tool = engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]),
        };
        let number = self.call_number();
        let outcome = match self.world.scripted_call(run, number, tool) {
            engine::CallAnswer::Delegated(made) => {
                let [member] = made.as_ref() else { panic!("one start: {made:?}") };
                Granted::Started(member.task)
            }
            engine::CallAnswer::Proposed { proposal, holder } => self.proposed(run, proposal, holder),
            other => Granted::Refused(format!("{other:?}")),
        };
        self.granted.push(outcome);
        self.park(run);
    }

    /// The proposal the run's call made: its number, the task it will be and who it waits for.
    fn proposed(&self, run: &engine::Assignment, proposal: u64, holder: tasks::ProposalHolder) -> Granted {
        let tasks::ProposalAction::Batch(batch) =
            &live(&self.world, run.task).proposal.as_ref().expect("the pending proposal").action
        else {
            panic!("a batch proposal")
        };
        let owner = self.world.signed_in.map(|sign_in| self.party_of(sign_in));
        Granted::Proposed {
            proposal,
            task: batch[0].number,
            owner: matches!((holder, owner), (tasks::ProposalHolder::Person(person), Some(owner)) if person == owner),
        }
    }

    /// The run proposes a goal of `way` by its `goal` tool, and parks.
    pub(crate) fn call_propose(&mut self, run: &engine::Assignment, way: &str, words: &str) {
        let work = engine::RoleWork { way: Some(way.as_bytes().into()), ..engine::RoleWork::default() };
        let tool =
            engine::Tool::Goal { words: words.as_bytes().into(), work, recipe: None, advisor: false, agree: false };
        let number = self.call_number();
        let outcome = match self.world.scripted_call(run, number, tool) {
            engine::CallAnswer::Proposed { proposal, holder } => self.proposed(run, proposal, holder),
            other => Granted::Refused(format!("{other:?}")),
        };
        self.granted.push(outcome);
        self.park(run);
    }

    /// The run answers each question it heard from a task, in these words, and parks.
    pub(crate) fn answer_heard(&mut self, run: &engine::Assignment, words: &str) {
        for word in &run.messages {
            let question = match word.kind {
                tasks::MessageKind::Question => word.number,
                tasks::MessageKind::DeferralMet { question } => question,
                _ => continue,
            };
            let tasks::Party::Task(asker) = word.from else { panic!("the question comes from a task") };
            let number = self.call_number();
            self.world.goal_answer(run, number, asker, question, words.as_bytes());
        }
        self.park(run);
    }
}
