//! Work beneath a chat's accepted offers (temper/docs/design/domain/copies/following.md, 2 and 7).
use super::{Copies, forge, tasks};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people;
use skein_lib::{List, Map};
use temper_engine_domain_forge_change as changes;
use temper_engine_domain_forge_issues as issues;

// Later states take precedence. Starting and Ended are for a checkpoint and an
// archived task whose exact ending is no longer on hand, respectively.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum State {
    Working,
    Waiting,
    Landing,
    InReview,
    AsksYou,
    Cancelled,
    Failed,
    Landed,
    Ended,
    Starting,
}

impl State {
    const fn words(self) -> &'static [u8] {
        match self {
            Self::Working => b"working",
            Self::Waiting => b"waiting",
            Self::Landing => b"landing",
            Self::InReview => b"in review",
            Self::AsksYou => b"asks you",
            Self::Cancelled => b"cancelled",
            Self::Failed => b"failed",
            Self::Landed => b"landed",
            Self::Ended => b"ended",
            Self::Starting => b"starting",
        }
    }
}

#[derive(Debug)]
struct Work {
    offer: u32,
    task: u64,
    way: Box<[u8]>,
    state: State,
    milestone: Option<forge::CopyWorkMilestone>,
    reds: List<forge::CopyWorkRed>,
    questions: Map<u64, forge::CopyWorkQuestion>,
    answered: u32,
    cut: bool,
}

impl Work {
    fn new(offer: u32, way: &[u8], task: u64, state: State, milestone: Option<forge::CopyWorkMilestone>) -> Self {
        Self {
            offer,
            task,
            way: way.into(),
            state,
            milestone,
            reds: List::with_capacity(forge::COPY_WORK_REDS),
            questions: Map::with_capacity(forge::COPY_WORK_QUESTIONS),
            answered: 0,
            cut: false,
        }
    }

    fn view(mut self) -> forge::CopyStartedView {
        let mut questions = List::with_capacity(self.questions.len());
        for _ in 0..self.questions.len() {
            let (&number, _) = self.questions.first().expect("one remaining question per step");
            let question = self.questions.remove(&number).expect("question present");
            questions.push(question).expect("bounded questions");
        }
        forge::CopyStartedView {
            offer: self.offer,
            task: self.task,
            way: self.way,
            state: self.state.words().into(),
            milestone: self.milestone,
            reds: self.reds.into_boxed(),
            questions: questions.into_boxed(),
            answered: self.answered,
            cut: self.cut,
        }
    }
}

struct Started {
    rows: List<Work>,
    roots: Map<u64, u32>,
}

impl Started {
    fn add(&mut self, work: Work) {
        self.roots.insert(work.task, self.rows.len()).expect("one root per started offer");
        self.rows.push(work).expect("bounded offers");
    }

    fn work(&mut self, domain: &Copies<'_>, mut task: u64) -> Option<&mut Work> {
        for _ in 0..=domain.depth {
            if let Some(index) = self.roots.get(&task) {
                return self.rows.get_mut(*index);
            }
            let row = domain.engine.task_context(task)?;
            let tasks::Party::Task(parent) = row.requester else { break };
            task = parent;
        }
        None
    }
}

pub(super) fn read(
    domain: &Copies<'_>,
    copy: &forge::CopyRecord,
    project: u32,
    holder: u64,
    reader: u64,
) -> Box<[forge::CopyStartedView]> {
    let bound = forge::COPY_OFFER_HISTORY.saturating_add(forge::COPY_EXIT_LIMIT);
    let mut started = Started { rows: List::with_capacity(bound), roots: Map::with_capacity(bound) };
    let after = match copy.change {
        Some(change) if !change.landed => Some(change.task),
        Some(_) | None => None,
    };
    for old in &copy.older_offers {
        if let Some(checkpoint) = copy.milestone_start(old.number) {
            started.add(starting(checkpoint));
        } else if let Some(task) = old.started
            && let Some(way) = &old.way
        {
            started.add(work(domain, project, after, old.number, way, task));
        }
    }
    for entry in &copy.offers {
        let offer = &entry.offer;
        if let Some(checkpoint) = copy.milestone_start(offer.number) {
            started.add(starting(checkpoint));
        } else if let Some(task) = offer.state.started()
            && let Some(way) = &offer.way
        {
            started.add(work(domain, project, after, offer.number, way, task));
        }
    }
    if started.rows.is_empty() {
        return Box::default();
    }
    landings(domain, project, &mut started);
    for (_, red) in domain.forge.open_reds() {
        if let Some(work) = started.work(domain, red.goal) {
            if work.reds.room() == 0 {
                work.cut = true;
            } else {
                work.reds.push(forge::CopyWorkRed { goal: red.goal, key: red.key.clone() }).expect("room checked");
            }
        }
    }
    if super::chat_person(domain, holder) == Some(reader) {
        attention(domain, project, holder, reader, &mut started);
    }
    let mut rows = List::with_capacity(started.rows.len());
    for work in started.rows.into_boxed() {
        rows.push(work.view()).expect("one row per offer");
    }
    rows.into_boxed()
}

fn starting(start: &forge::MilestoneStart) -> Work {
    let goals = u32::try_from(start.made.len()).expect("bounded goals in an offer");
    let milestone = forge::CopyWorkMilestone { goals, landed: 0 };
    Work::new(start.offer, &start.way, start.milestone, State::Starting, Some(milestone))
}

fn work(domain: &Copies<'_>, project: u32, after: Option<u64>, offer: u32, way: &[u8], task: u64) -> Work {
    let milestone = if let Some(kept) = domain.forge.milestone(task)
        && kept.project == project
        && let Some(ended) = &kept.ended
    {
        Some(forge::CopyWorkMilestone {
            goals: ended.done.saturating_add(ended.failed).saturating_add(ended.closed),
            landed: ended.done,
        })
    } else if let Some(row) = domain.engine.task_context(task)
        && row.project == project
        && tasks::gathering::executor(row.executor)
        && let Some((live, done, failed, cancelled)) = domain.engine.task_delegate_counts(task)
    {
        Some(forge::CopyWorkMilestone {
            goals: live.saturating_add(done).saturating_add(failed).saturating_add(cancelled),
            landed: done,
        })
    } else {
        None
    };
    let task_row = domain.engine.task_context(task);
    let state = match task_row {
        Some(row) => live_state(domain.engine, &row, after, milestone.is_some()),
        None => ended_state(domain, task),
    };
    Work::new(offer, way, task, state, milestone)
}

fn live_state(engine: &jig_domain_core::Engine, row: &tasks::RunContext, after: Option<u64>, milestone: bool) -> State {
    match &row.phase {
        tasks::Phase::Ended(ending) => return ended(ending),
        tasks::Phase::Closing(closing) => match &closing.ending {
            tasks::Ending::Done(_) => {}
            tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { .. } => return ended(&closing.ending),
        },
        tasks::Phase::Held { why, .. } if *why != tasks::Hold::Circle => return State::AsksYou,
        tasks::Phase::Held { .. } | tasks::Phase::Waiting | tasks::Phase::Active(_) => {}
    }
    if let Some(after) = after {
        if row.pending.contains(&after) {
            return State::Waiting;
        }
        if milestone {
            for goal in &row.delegates {
                if let Some(goal) = engine.task_context(goal.task)
                    && goal.pending.contains(&after)
                {
                    return State::Waiting;
                }
            }
        }
    }
    State::Working
}

const fn ended(ending: &tasks::Ending) -> State {
    match ending {
        tasks::Ending::Done(_) => State::Landed,
        tasks::Ending::Failed { .. } => State::Failed,
        tasks::Ending::Cancelled { .. } => State::Cancelled,
    }
}

fn ended_state(domain: &Copies<'_>, task: u64) -> State {
    if let Some(status) = domain.engine.task_end_status(task) {
        return match status {
            tasks::Status::Done => State::Landed,
            tasks::Status::Failed => State::Failed,
            tasks::Status::Cancelled => State::Cancelled,
        };
    }
    if let Some(row) = domain.forge.change(task)
        && let Some(ending) = &row.ending
    {
        return match ending {
            forge::Ending::Landed | forge::Ending::NoChange => State::Landed,
            forge::Ending::Cancelled => State::Cancelled,
            forge::Ending::Failed { .. } => State::Failed,
        };
    }
    if let Some(row) = domain.forge.issue(task)
        && let Some(view) = &row.desired
    {
        match view.phase {
            issues::Phase::Done => return State::Landed,
            issues::Phase::Failed => return State::Failed,
            issues::Phase::Cancelled => return State::Cancelled,
            issues::Phase::Waiting | issues::Phase::Active | issues::Phase::Settling | issues::Phase::Held => {}
        }
    }
    if let Some(row) = domain.forge.milestone(task)
        && let Some(end) = &row.ended
    {
        return match end.outcome {
            forge::MilestoneOutcome::Complete => State::Landed,
            forge::MilestoneOutcome::Closed => State::Cancelled,
            forge::MilestoneOutcome::Ended => State::Ended,
        };
    }
    State::Ended
}

fn landings(domain: &Copies<'_>, project: u32, started: &mut Started) {
    for (task, change) in domain.forge.changes() {
        if change.ending.is_some() {
            continue;
        }
        let Some(row) = domain.engine.task_context(*task) else { continue };
        if row.project != project || !row.pending.is_empty() {
            continue;
        }
        let Some(repository) = domain.forge.repository(change.repository) else { continue };
        if change.base != repository.landing {
            continue;
        }
        if let Some(work) = started.work(domain, *task) {
            let state = if in_review(change) { State::InReview } else { State::Landing };
            work.state = work.state.max(state);
        }
    }
}

fn in_review(row: &forge::ChangeRow) -> bool {
    let (head, prefix, asked) = match &row.change.state {
        changes::State::Gating { head, asked } => (*head, *head, asked),
        changes::State::Judging { head, target, asked, .. } => (*head, target.prefix, asked),
        changes::State::Taking { .. }
        | changes::State::Producing { .. }
        | changes::State::Opening { .. }
        | changes::State::Recreating { .. }
        | changes::State::Reopening { .. }
        | changes::State::Checking { .. }
        | changes::State::Ready { .. }
        | changes::State::Preparing { .. }
        | changes::State::CancellingGates { .. }
        | changes::State::Queued { .. }
        | changes::State::First { .. }
        | changes::State::Updating { .. }
        | changes::State::WaitingProducer { .. }
        | changes::State::Resolving { .. }
        | changes::State::Repairing { .. }
        | changes::State::WaitingCopy { .. }
        | changes::State::Landing { .. }
        | changes::State::Landed { .. }
        | changes::State::NoChange { .. }
        | changes::State::Ended
        | changes::State::Held { .. }
        | changes::State::Red { .. }
        | changes::State::Cleared { .. }
        | changes::State::Uncleared { .. } => return false,
    };
    for gate in &row.change.gates {
        match gate.kind {
            changes::GateKind::Agent | changes::GateKind::Person if gate.blocking && asked.contains(&gate.number) => {
                let verdict =
                    changes::prefix_verdict(&row.change, *gate, &row.verdicts, head, prefix, row.spec_revision);
                if verdict == changes::Status::Unknown || verdict == changes::Status::Pending {
                    return true;
                }
            }
            changes::GateKind::Agent
            | changes::GateKind::Person
            | changes::GateKind::Check
            | changes::GateKind::Follow => {}
        }
    }
    false
}

fn attention(domain: &Copies<'_>, project: u32, chat: u64, person: u64, started: &mut Started) {
    for entry in domain.engine.project_needs(project, person) {
        match entry.kind {
            people::EntryKind::Question { message } => {
                if let Some(asker) = domain.engine.open_question_asker(entry.task, message)
                    && let Some(work) = started.work(domain, asker)
                {
                    work.state = work.state.max(State::AsksYou);
                    if work.questions.len() == forge::COPY_WORK_QUESTIONS {
                        work.cut = true;
                    } else {
                        let question = forge::CopyWorkQuestion { task: asker, number: message, suggestion: None };
                        work.questions.insert(message, question).expect("room checked");
                    }
                }
            }
            people::EntryKind::Escalation { .. } | people::EntryKind::Proposal { .. } => {
                if let Some(work) = started.work(domain, entry.task) {
                    work.state = work.state.max(State::AsksYou);
                }
            }
            people::EntryKind::PersonTask
            | people::EntryKind::Words { .. }
            | people::EntryKind::Reply { .. }
            | people::EntryKind::ChatReply { .. } => {}
        }
    }
    for &row in &domain.forge.chat_judgements(project, person, chat) {
        let Some(answer) = &row.answered else { continue };
        let Some(work) = started.work(domain, answer.asker) else { continue };
        if row.took.is_some() {
            work.answered = work.answered.saturating_add(1);
        } else if let Some(question) = work.questions.get_mut(&answer.question)
            && let Some(suggestion) = &row.suggestion
            && let Some(took) = suggestion.options.get(usize::from(suggestion.took))
        {
            question.suggestion = Some(forge::CopyWorkSuggestion { took: took.clone(), why: suggestion.why.clone() });
        }
    }
}
