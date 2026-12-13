//! Task facts at the decision that tells a peer (jig/docs/design/domain/engine/peers.md, 5.2).
use crate::domain::{Domain, record};
use crate::placed::Owner;
use crate::{DelegateState, Executor, Party, Phase, Recipes, Request, RunContext, TaskRecord, Was, Word};
use alloc::boxed::Box;
use jig_domain_contract::ops::{
    AncestorContext, ChatContext, DelegateLine, GoalContext, QuestionContext, Reasons, WORK_ROOT_TITLE_BYTES,
    WorkBinding, WorkRootContext,
};
use jig_domain_contract::parts::ExecutorKind;
use jig_domain_contract::procedures::Ask;
use skein_lib::{List, Queue};

impl Domain {
    /// Fresh task facts; admission must not trust an older asynchronous snapshot.
    #[must_use]
    pub fn run_context(&self, number: u64) -> Option<Box<RunContext>> {
        let task = record(self, number)?;
        match task.executor() {
            Executor::Person(_) => None,
            Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => read(self, task, None),
        }
    }

    /// Fresh connector facts about any live task, including a person task with no run.
    #[must_use]
    pub fn task_context(&self, number: u64) -> Option<Box<RunContext>> {
        read(self, live_task(self, number)?, None)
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

fn live_task(domain: &Domain, number: u64) -> Option<&TaskRecord> {
    let task = record(domain, number)?;
    if is_live(task) { Some(task) } else { None }
}

fn is_live(task: &TaskRecord) -> bool {
    match task.phase {
        Phase::Ended(_) => false,
        Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Closing(_) => true,
    }
}

pub(crate) struct WorkFacts {
    root: u64,
    recipes: Box<Recipes>,
    charters: u64,
}

#[expect(clippy::too_many_lines, reason = "one projection supplies the complete run context")]
fn read(domain: &Domain, task: &TaskRecord, ended_work: Option<WorkFacts>) -> Option<Box<RunContext>> {
    let number = task.number;
    let payer = domain.payer(number)?;
    let delegates = delegates(domain, task);
    let inbox = inbox(domain, task);
    let mut reasons = crate::wake::reasons(domain, number, &inbox);
    if crate::questions::holdings::gives_reason(domain, task) {
        reasons = reasons.union(Reasons::QUESTION);
    }
    for message in task.unrecorded() {
        if message.word.kind == crate::MessageKind::Words {
            reasons = reasons.union(Reasons::WORDS);
            break;
        }
    }
    let mut questions = List::with_capacity(u32::try_from(task.questions.len()).expect("bounded question credits"));
    for credit in &task.questions {
        questions.push(credit.context()).expect("counted question credits");
    }
    let (lineage, served_chat, goal) = ancestors(domain, task);
    let binding = match ended_work {
        Some(binding) => Some(binding),
        None => work_facts(domain, number),
    };
    let (work_root, recipes, work_charters) = match binding {
        Some(work) => (Some(work.root), Some(work.recipes), Some(work.charters)),
        None => (None, None, None),
    };
    let (activation_open, tries, invalid_result) = match task.run() {
        Some(run) => (run.activation_open, run.tries, run.invalid_result),
        None => (false, crate::Tries::NONE, None),
    };
    Some(Box::new(RunContext {
        session_wake: task.flags.ended_by == crate::EndedBy::Standing && !activation_open,
        session_kinds: crate::wake::session_kinds(domain, number, &inbox),
        reasons,
        ended_by: task.flags.ended_by,
        flags: task.flags,
        llm: task.llm().cloned(),
        effort_names: match task.effort_names() {
            Some(names) => Some(Box::from(names)),
            None => None,
        },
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
        in_grace: task.grace.is_some(),
        milestone: task.milestone,
        revisions: task.revisions,
        placed: task.placed,
        placed_person: placed_person(domain, task.placed),
        waiting_for_room: match task.room_wait() {
            Some(wait) => Some(wait.room),
            None => None,
        },
        due_reason: task.due_reason,
        phase_since: task.ended_at.unwrap_or(task.phase_since),
        held_since: match task.phase {
            Phase::Held { .. } => Some(task.held_since.unwrap_or(task.phase_since)),
            Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
        },
        last_activity: task.last_activity,
        created_at: task.created_at,
        activity: task.activity,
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
        started_from: task.started_from().into(),
        dependencies: task.dependencies.clone(),
        added: task.added.clone(),
        pending: task.waiting_on.clone(),
        saved: task.saved().into(),
        previous_attempt: task.attempt,
        ever_turned: task.ever_turned(),
        tries,
        invalid_result,
        project: task.project,
        executor: task.executor(),
        spec: task.spec.clone(),
        recipe: task.recipe.clone(),
        recipes,
        work_root,
        work_lineage: work_lineage(domain, task, work_root),
        work_charters,
        contract: task.contract.clone(),
        requester: task.requester,
        authority: task.authority.clone(),
        handed_down: None,
        numbers: task.numbers,
        tasks_left: tasks_left(task).unwrap_or(0),
        subscriptions: task.subscriptions.clone(),
    }))
}

fn work_lineage(domain: &Domain, task: &TaskRecord, root: Option<u64>) -> Box<[WorkRootContext]> {
    if let Executor::Procedure { .. } = task.executor()
        && let Some(number) = root
        && let Some(mut row) = live_task(domain, number)
        && row.project == task.project
    {
        let mut roots = List::with_capacity(row.depth.saturating_add(1));
        for _ in 0..=row.depth {
            if row.work == row.number
                && (row.number == number || !row.flags.conversation)
                && domain.work_record(row.number).is_some()
            {
                let title = skein_lib::bytes::utf8_prefix(row.title(), skein_lib::usize_of(WORK_ROOT_TITLE_BYTES));
                roots
                    .push(WorkRootContext { task: row.number, title: title.into(), flags: row.flags })
                    .expect("bounded requester chain");
            }
            let Party::Task(parent) = row.requester else { break };
            let Some(parent) = live_task(domain, parent) else { break };
            if parent.project != task.project {
                break;
            }
            row = parent;
        }
        return roots.into_boxed();
    }
    Box::new([])
}

fn placed_person(domain: &Domain, placed: Option<u64>) -> Option<u64> {
    match domain.placed_hold(placed?)?.owner {
        Owner::Party { person } => Some(person),
        Owner::Task { .. } => None,
    }
}

pub(crate) fn tasks_left(task: &TaskRecord) -> Option<u32> {
    task.authority.delegation.tasks.checked_sub(task.made.checked_sub(1)?)
}

fn work_facts(domain: &Domain, number: u64) -> Option<WorkFacts> {
    let work = domain.work_record(number)?;
    Some(WorkFacts { root: work.root, recipes: work.recipes.clone(), charters: work.charters })
}

pub(crate) fn procedure_owner(task: &TaskRecord) -> Option<u16> {
    match task.executor() {
        Executor::Procedure { connector, .. }
            if task.recurring().is_none() && !crate::gathering::executor(task.executor()) =>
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

/// A last work member's work facts are still readable before settlement releases the work.
pub(crate) fn ending_work(domain: &Domain, task: &TaskRecord) -> Option<WorkFacts> {
    procedure_owner(task)?;
    work_facts(domain, task.number)
}

pub(crate) fn ended(domain: &Domain, task: &TaskRecord, work: Option<WorkFacts>, out: &mut Queue<Request>) {
    let Some(connector) = procedure_owner(task) else { return };
    let context = read(domain, task, work).expect("ending retains the task facts through settlement");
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
        let work = match domain.work_record(number) {
            Some(work) => Some(WorkBinding {
                name: work.recipes.name.clone(),
                revision: work.recipes.revision,
                recipe: row.recipe.clone(),
                charters: work.charters,
            }),
            None => None,
        };
        lineage
            .push(AncestorContext {
                task: number,
                executor: row.executor(),
                contract: row.contract.clone(),
                requester: row.requester,
                work,
                flags: row.flags,
            })
            .expect("one entry per requester task");
        // A gathering is the subject of its own closer, not of its other delegates.
        if goal.is_none()
            && row.tracked.is_some()
            && (!crate::gathering::executor(row.executor()) || row.closer == Some(task.number))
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
    let executor = match row.executor() {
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
        parked_result: row.parked_result().cloned(),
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
                executor: row.executor(),
                contract: row.contract.clone(),
                phase: row.phase.clone(),
                revisions: row.revisions,
                gathering_delegates: gathering_delegates(domain, row),
            })
            .expect("counted delegates");
    }
    delegates.into_boxed()
}

fn gathering_delegates(domain: &Domain, row: &TaskRecord) -> Box<[DelegateLine]> {
    if !crate::gathering::executor(row.executor()) || !is_live(row) {
        return Box::new([]);
    }
    let mut delegates = List::with_capacity(u32::try_from(row.delegates.len()).expect("bounded gathering delegates"));
    for child in &row.delegates {
        if let Some(delegate) = live_task(domain, *child) {
            delegates
                .push(DelegateLine::of(*child, &delegate.phase, delegate.revisions))
                .expect("counted gathering delegates");
        }
    }
    delegates.into_boxed()
}

fn inbox(domain: &Domain, task: &TaskRecord) -> Box<[Word]> {
    let number = task.number;
    let waiting = crate::decision_holdings::project(domain, number, false);
    let questions = crate::questions::waiting_for(domain, number);
    let holdings = crate::connector_holdings::project(task);
    let kept = crate::words::project(task);
    let capacity = task.inbox.len().checked_add(waiting.len()).expect("bounded inbox and proposals");
    let capacity = capacity.checked_add(questions.len()).expect("bounded inbox and questions");
    let capacity = capacity.checked_add(holdings.len()).expect("bounded inbox and holdings");
    let capacity = capacity.checked_add(kept.len()).expect("bounded kept-message entries");
    let mut unordered = List::with_capacity(u32::try_from(capacity).expect("bounded inbox and proposals"));
    for word in &task.inbox {
        if !crate::inbox::held_words(task.executor(), task.requester, word) {
            unordered.push(word.clone()).expect("inbox counted");
        }
    }
    for entries in [waiting, questions, holdings, kept] {
        for word in entries {
            unordered.push(word).expect("virtual entry counted");
        }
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
