//! Task facts at the decision that tells a peer (jig/docs/design/domain/engine/peers.md, 5.2).
use crate::domain::{Domain, record};
use crate::{DelegateState, Executor, Party, Phase, Recipes, Request, RunContext, TaskRecord, Was, Word};
use alloc::boxed::Box;
use jig_domain_contract::ops::{AncestorContext, ChatContext, GoalContext, QuestionContext, Reasons, WorkBinding};
use jig_domain_contract::parts::ExecutorKind;
use jig_domain_contract::procedures::Ask;
use skein_lib::{List, Queue};

impl Domain {
    /// Fresh task facts; admission must not trust an older asynchronous snapshot.
    #[must_use]
    pub fn run_context(&self, number: u64) -> Option<Box<RunContext>> {
        let task = record(self, number)?;
        match task.executor {
            Executor::Person(_) => None,
            Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => read(self, task, None),
        }
    }

    /// Fresh connector facts about any live task, including a person task with no run.
    #[must_use]
    pub fn task_context(&self, number: u64) -> Option<Box<RunContext>> {
        read(self, record(self, number)?, None)
    }

    /// The next priority after this project's live tracked tasks, saturating at the ceiling.
    #[must_use]
    pub fn tail_priority(&self, project: u32) -> u32 {
        let mut priority = 0;
        for (_, id) in &self.names {
            let row = &self.tasks.get(*id).expect("name indexes live task").record;
            if row.project == project
                && let Some(existing) = row.tracked
            {
                priority = priority.max(existing.saturating_add(1));
            }
        }
        priority
    }

    /// This connector's live procedure tasks, in task number order.
    #[must_use]
    pub fn restored_procedures(&self, connector: u16) -> Box<[Box<RunContext>]> {
        let mut contexts = List::with_capacity(self.names.len());
        for (number, _) in &self.names {
            let task = record(self, *number).expect("live task name");
            // Link will refuse incomplete restorations. Do not assert those links here.
            if procedure_owner(task) == Some(connector)
                && let Some(context) = self.run_context(*number)
            {
                contexts.push(context).expect("one snapshot per live task");
            }
        }
        contexts.into_boxed()
    }
}

fn read(domain: &Domain, task: &TaskRecord, ended_work: Option<Box<Recipes>>) -> Option<Box<RunContext>> {
    let number = task.number;
    let payer = domain.payer(number)?;
    let delegates = delegates(domain, task);
    let inbox = inbox(domain, task);
    let mut reasons = crate::wake::reasons(domain, number, &inbox);
    if crate::questions::holdings::gives_reason(domain, task) {
        reasons = reasons.union(Reasons::QUESTION);
    }
    if !task.unrecorded.is_empty() {
        reasons = reasons.union(Reasons::WORDS);
    }
    let mut questions = List::with_capacity(u32::try_from(task.questions.len()).expect("bounded question credits"));
    for credit in &task.questions {
        questions.push(credit.context()).expect("counted question credits");
    }
    let (lineage, served_chat, goal) = ancestors(domain, task);
    Some(Box::new(RunContext {
        session_wake: task.flags.ended_by == crate::EndedBy::Standing && !task.activation_open,
        session_kinds: crate::wake::session_kinds(domain, number, &inbox),
        reasons,
        ended_by: task.flags.ended_by,
        llm: task.llm.clone(),
        payer,
        task: number,
        root: task.root,
        depth: task.depth,
        lineage,
        served_chat,
        goal,
        tracked: task.tracked,
        asked_requester: task.asked_requester,
        label: task.label,
        closer: task.closer,
        phase: task.phase.clone(),
        revisions: task.revisions,
        placed: task.placed,
        due_reason: task.due_reason,
        phase_since: task.ended_at.unwrap_or(task.phase_since),
        held_since: match task.phase {
            Phase::Held { .. } => Some(task.held_since.unwrap_or(task.phase_since)),
            Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
        },
        last_activity: task.last_activity,
        procedure_offered: domain.procedure_offered(number),
        procedure_pending: task.ended_at.is_none() && domain.procedure_pending(number),
        questions: questions.into_boxed(),
        last_message: match inbox.last() {
            Some(word) => task.last_message.max(word.number),
            None => task.last_message,
        },
        inbox,
        delegates,
        ended_delegates: task.ended_delegates,
        references: task.references.clone(),
        started_from: task.started_from.clone(),
        dependencies: task.dependencies.clone(),
        added: task.added.clone(),
        pending: task.waiting_on.clone(),
        saved: task.saved.clone(),
        previous_attempt: task.attempt,
        ever_turned: task.ever_turned,
        tries: task.tries,
        invalid_result: task.invalid_result,
        project: task.project,
        executor: task.executor,
        spec: task.spec.clone(),
        recipe: task.recipe.clone(),
        recipes: match ended_work {
            Some(recipes) => Some(recipes),
            None => recipes(domain, number),
        },
        contract: task.contract.clone(),
        requester: task.requester,
        authority: task.authority.clone(),
        numbers: task.numbers,
        tasks_left: tasks_left(task).unwrap_or(0),
        subscriptions: task.subscriptions.clone(),
    }))
}

pub(crate) fn tasks_left(task: &TaskRecord) -> Option<u32> {
    task.authority.delegation.tasks.checked_sub(task.made.checked_sub(1)?)
}

fn recipes(domain: &Domain, number: u64) -> Option<Box<Recipes>> {
    Some(domain.work_record(number)?.recipes.clone())
}

fn procedure_owner(task: &TaskRecord) -> Option<u16> {
    match task.executor {
        Executor::Procedure { connector, .. }
            if task.recurring.is_none() && !crate::gathering::executor(task.executor) =>
        {
            Some(connector)
        }
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Agent { .. } | Executor::Job { .. } => None,
    }
}

pub(crate) enum Notice {
    Made,
    Held,
    Released,
    Closing,
}

pub(crate) fn notice(domain: &Domain, number: u64, notice: Notice, out: &mut Queue<Request>) {
    let task = record(domain, number).expect("lifecycle transition names a live task");
    let Some(connector) = procedure_owner(task) else { return };
    let context = domain.run_context(number).expect("procedure lifecycle has its admitted task facts");
    let ask = match notice {
        Notice::Made => Ask::Made { context },
        Notice::Held => Ask::Held { context },
        Notice::Released => Ask::Released { context },
        Notice::Closing => Ask::Closing { context },
    };
    out.push(Request::ProcedureNotice { connector, ask });
}

pub(crate) fn messaged(domain: &Domain, number: u64, word: &Word, out: &mut Queue<Request>) {
    let task = record(domain, number).expect("message admission names a live task");
    let Some(connector) = procedure_owner(task) else { return };
    let context = domain.run_context(number).expect("admitted message has its recipient's task facts");
    let ask = Ask::Messaged { context, word: Box::new(word.clone()) };
    out.push(Request::ProcedureNotice { connector, ask });
}

/// A last work member's recipe set is still readable before settlement releases it.
pub(crate) fn ending_recipes(domain: &Domain, task: &TaskRecord) -> Option<Box<Recipes>> {
    procedure_owner(task)?;
    recipes(domain, task.number)
}

pub(crate) fn ended(domain: &Domain, task: &TaskRecord, recipes: Option<Box<Recipes>>, out: &mut Queue<Request>) {
    let Some(connector) = procedure_owner(task) else { return };
    let context = read(domain, task, recipes).expect("ending retains the task facts through settlement");
    out.push(Request::ProcedureNotice { connector, ask: Ask::Ended { context } });
}

/// Closing includes a pending ending preserved under a hold, but not the stages of its settlement.
pub(crate) fn closing(phase: &Phase) -> Option<&crate::Ending> {
    match phase {
        Phase::Closing(closing) | Phase::Held { was: Was::Closing(closing), .. } => Some(&closing.ending),
        Phase::Waiting
        | Phase::Active(_)
        | Phase::Held { was: Was::Waiting | Was::Active(_), .. }
        | Phase::Ended(_) => None,
    }
}

/// Cancel can discard a hold without releasing the work it kept.
pub(crate) fn released(before: &Phase, after: &Phase) -> bool {
    match before {
        Phase::Held { was, .. } => match after {
            Phase::Waiting | Phase::Active(_) => true,
            Phase::Closing(next) => match was {
                Was::Closing(previous) => next.ending == previous.ending,
                Was::Waiting | Was::Active(_) => false,
            },
            Phase::Held { .. } | Phase::Ended(_) => false,
        },
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    }
}

fn ancestors(domain: &Domain, task: &TaskRecord) -> (Box<[AncestorContext]>, Option<ChatContext>, Option<GoalContext>) {
    let mut lineage = List::with_capacity(task.depth);
    let mut served_chat = None;
    let mut goal = None;
    let mut child = task;
    for _ in 0..task.depth {
        let number = match child.requester {
            Party::Task(number) => number,
            Party::Person(_) | Party::Deployment { .. } => break,
        };
        // Link will refuse incomplete restorations.
        let Some(row) = record(domain, number) else { break };
        let work = match domain.work(number) {
            Some(recipes) => Some(WorkBinding { name: recipes.name.clone(), revision: recipes.revision }),
            None => None,
        };
        lineage
            .push(AncestorContext {
                task: number,
                executor: row.executor,
                contract: row.contract.clone(),
                requester: row.requester,
                work,
            })
            .expect("one entry per requester task");
        // A gathering is the subject of its own closer, not of its other delegates.
        if goal.is_none()
            && row.tracked.is_some()
            && (!crate::gathering::executor(row.executor) || row.closer == Some(task.number))
        {
            goal = Some(goal_context(row));
        }
        // A chat serves the whole subtree of its directly requested delegate.
        if row.depth == 0 && domain.served_chat(child.number) == Some(number) {
            served_chat = Some(ChatContext { task: number, requester: row.requester });
        }
        child = row;
    }
    (lineage.into_boxed(), served_chat, goal)
}

fn goal_context(row: &TaskRecord) -> GoalContext {
    let executor = match row.executor {
        Executor::Agent { .. } => ExecutorKind::Agent,
        Executor::Procedure { .. } => ExecutorKind::Procedure,
        Executor::Job { .. } => ExecutorKind::Job,
        Executor::Person(_) => ExecutorKind::Person,
    };
    GoalContext {
        task: row.number,
        words: row.spec.words.clone(),
        executor,
        ended_by: row.flags.ended_by,
        phase: row.phase.clone(),
        parked_result: row.parked_result.clone(),
        closer: row.closer,
        tasks_left: tasks_left(row).unwrap_or(0),
        ended_delegates: row.ended_delegates,
    }
}

fn delegates(domain: &Domain, task: &TaskRecord) -> Box<[DelegateState]> {
    let mut delegates = List::with_capacity(u32::try_from(task.delegates.len()).expect("bounded delegates"));
    for child in &task.delegates {
        // An ending may notify a dependent before the requester drops its edge.
        let Some(row) = record(domain, *child) else { continue };
        delegates
            .push(DelegateState {
                task: *child,
                spec: row.spec.clone(),
                executor: row.executor,
                contract: row.contract.clone(),
                phase: row.phase.clone(),
                revisions: row.revisions,
            })
            .expect("counted delegates");
    }
    delegates.into_boxed()
}

fn inbox(domain: &Domain, task: &TaskRecord) -> Box<[Word]> {
    let number = task.number;
    let waiting = crate::proposals::waiting_for(domain, number);
    let escalations = crate::escalation::waiting_for(domain, number);
    let questions = crate::questions::waiting_for(domain, number);
    let capacity = task.inbox.len().checked_add(waiting.len()).expect("bounded inbox and proposals");
    let capacity = capacity.checked_add(escalations.len()).expect("bounded inbox and decisions");
    let capacity = capacity.checked_add(questions.len()).expect("bounded inbox and questions");
    let mut unordered = List::with_capacity(u32::try_from(capacity).expect("bounded inbox and proposals"));
    for word in &task.inbox {
        unordered.push(word.clone()).expect("inbox counted");
    }
    for word in waiting {
        unordered.push(word).expect("virtual proposal counted");
    }
    for word in escalations {
        unordered.push(word).expect("virtual escalation counted");
    }
    for word in questions {
        unordered.push(word).expect("virtual question counted");
    }
    let mut inbox = List::with_capacity(unordered.len());
    let mut previous = 0_u64;
    for _ in 0..unordered.len() {
        let mut next: Option<&Word> = None;
        for candidate in &unordered {
            if candidate.number > previous {
                next = match next {
                    Some(current) if current.number < candidate.number => Some(current),
                    Some(_) | None => Some(candidate),
                };
            }
        }
        let next = next.expect("distinct globally numbered inbox entries");
        previous = next.number;
        inbox.push(next.clone()).expect("ordered inbox room");
    }
    inbox.into_boxed()
}

impl crate::QuestionCredit {
    pub(crate) const fn context(&self) -> QuestionContext {
        QuestionContext { number: self.number, asked: self.asked, answerer: self.answerer }
    }
}
