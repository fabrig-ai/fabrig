//! Decisions about a goal closer's acceptable next delegate and retained report selections.
use crate::catch_up;
use crate::change::{self, ChangeBuildRefused, ChangeHead, ChangeOrigin, ChangeRefused};
use alloc::boxed::Box;
use forge::routing::{append, branch_what, decimal, tree_branch};
use jig_domain_contract::ops::Op;
use jig_domain_contract::procedures::Delegate;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List};
use temper_engine_domain_boundary::ChangeCall;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_closer as c;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::GOAL_CLOSER_CODE;
use temper_engine_domain_views::closer::{self as view, landing_words, prepared_words};

#[must_use]
pub fn running_catch_up(closer: &c::Closer) -> bool {
    match closer.running {
        Some(c::Running { step: c::Step::CatchUp, .. }) => true,
        Some(c::Running { step: c::Step::Close | c::Step::Land, .. }) | None => false,
    }
}

#[must_use]
pub fn supersede(env: &Env<Limits>, change: u64, closer: &c::Closer, landed: &[u64]) -> Op {
    let previous = closer.closed.as_deref().unwrap_or(&[]);
    let mut reason = List::uncapped();
    append(&mut reason, b"superseded by the goal's new work: changes ");
    let mut comma = false;
    for number in landed {
        if previous.contains(number) {
            continue;
        }
        if comma {
            append(&mut reason, b", ");
        }
        comma = true;
        append(&mut reason, &decimal(*number));
    }
    append(&mut reason, b" landed into its branch");
    let reason = forge::text::fit(reason.as_slice(), skein_lib::usize_of(env.limits.tasks.result_bytes), b"...");
    Op::Cancel { task: change, reason, grace: None }
}

#[must_use]
pub fn goal_branch(
    forge: &forge::Domain,
    env: &Env<Limits>,
    goal: u64,
    root: u64,
    repository: &forge::Repository,
) -> Option<(Box<[u8]>, forge::Name)> {
    let branch = tree_branch(repository, root, b'g', goal, None, env.limits.forge.name_bytes)?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(&branch, env.limits.forge.name_bytes)?,
    };
    if forge.hold(&name)?.task == goal { Some((branch, name)) } else { None }
}

/// A milestone's closer relays questions on every step, regardless of the project's default.
#[must_use]
pub fn milestone_step(forge: &forge::Domain, connector: u16, requester: tasks::Party) -> bool {
    let tasks::Party::Task(closer) = requester else { return false };
    let Some(row) = forge.procedure_context(closer) else { return false };
    let tasks::Party::Task(holder) = row.requester else { return false };
    row.executor == tasks::Executor::Procedure { connector, code: GOAL_CLOSER_CODE }
        && view::subject(row, holder) == c::Subject::Milestone(holder)
}

#[must_use]
pub fn short_refusal(why: tasks::Refusal, left: u64, minimum: u64, room: u32) -> Short {
    use tasks::Refusal;
    match why {
        Refusal::Funding => Short::Spend { left, minimum },
        Refusal::Tree => Short::Tasks { left: room },
        Refusal::Depth => Short::Depth,
        Refusal::NotStanding
        | Refusal::NotRequester { .. }
        | Refusal::TalkOpen { .. }
        | Refusal::NoTalk
        | Refusal::Placed { .. }
        | Refusal::HoldOwner { .. }
        | Refusal::HoldRevision { .. }
        | Refusal::Account { .. }
        | Refusal::Grace
        | Refusal::Goals
        | Refusal::Unread { .. }
        | Refusal::Unproposable
        | Refusal::PersonRevision { .. }
        | Refusal::ResourceUnavailable
        | Refusal::Unreported
        | Refusal::NotReady
        | Refusal::Unknown
        | Refusal::Busy
        | Refusal::Duplicate
        | Refusal::Empty
        | Refusal::Batch
        | Refusal::Live
        | Refusal::Project
        | Refusal::Delegates
        | Refusal::Reference
        | Refusal::Subscription
        | Refusal::Dependencies
        | Refusal::Circle { .. }
        | Refusal::DependencyEnded { .. }
        | Refusal::Kept
        | Refusal::Concluded { .. }
        | Refusal::KeptQuestion { .. }
        | Refusal::PersonAnswers { .. }
        | Refusal::QuestionAnswered { .. }
        | Refusal::Executor
        | Refusal::Spec
        | Refusal::Contract
        | Refusal::Cadence
        | Refusal::AuthorityShape
        | Refusal::Inputs
        | Refusal::State
        | Refusal::Attempt
        | Refusal::LiveDelegates
        | Refusal::Restore
        | Refusal::Read
        | Refusal::Turn
        | Refusal::HoldKind
        | Refusal::HoldTaken
        | Refusal::Holds
        | Refusal::Llm { .. } => Short::Terms,
    }
}

#[must_use]
pub fn short_words(short: Short) -> Box<[u8]> {
    let mut words = List::uncapped();
    append(&mut words, b"the goal closer cannot delegate its next change within its authority: ");
    match short {
        Short::Spend { left, minimum } => {
            append(&mut words, b"spend: ");
            append(&mut words, &decimal(left));
            append(&mut words, b" left, its change's half must pass ");
            append(&mut words, &decimal(minimum));
        }
        Short::Tasks { left } => {
            append(&mut words, b"tasks: ");
            append(&mut words, &decimal(u64::from(left)));
            append(&mut words, b" left, its change needs 2");
        }
        Short::Depth => append(&mut words, b"depth"),
        Short::Terms => append(&mut words, b"its change's terms"),
    }
    words.into_boxed()
}

fn change_tasks(given: u32, room: u32, bound: u8, ended: u32) -> u32 {
    let attempts = u32::from(bound).saturating_sub(ended).max(1);
    let share = room.checked_div(attempts.saturating_add(1)).expect("at least two shares").saturating_sub(1);
    given.min(share).max(1)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the step uses the resolved destination and the goal's latest landed work"
)]
#[expect(
    clippy::too_many_lines,
    reason = "the three closer steps share the goal’s retained authority and attempt room"
)]
pub fn delegate(
    forge: &forge::Domain,
    connector: u16,
    minimum: u64,
    budgets: Budgets,
    default_attempts: u8,
    env: &Env<Limits>,
    row: &forge::CloserRow,
    repository: &forge::Repository,
    branch: &[u8],
    goal_words: &[u8],
    step: c::Step,
    facts: &c::Facts,
) -> Result<Delegate, Short> {
    let context = forge.procedure_context(row.task).cloned().ok_or(Short::Terms)?;
    let goal = context.goal.as_ref().ok_or(Short::Terms)?;
    let handed_down = context.handed_down.as_ref().ok_or(Short::Terms)?;
    let room = context.tasks_left.min(goal.tasks_left);
    if room < 2 {
        return Err(Short::Tasks { left: room });
    }
    if context.authority.delegation.depth < 2 {
        return Err(Short::Depth);
    }
    let available = context
        .numbers
        .budget
        .saturating_sub(context.numbers.spent)
        .saturating_sub(context.numbers.spent_below)
        .saturating_sub(context.numbers.reserved);
    let spend = available.checked_div(2).expect("nonzero divisor");
    let origin =
        ChangeOrigin { authority: handed_down.authority.clone(), tasks_left: context.tasks_left, source: None };
    let subject = view::subject(&context, row.goal);
    let (kind, draft) = match step {
        c::Step::Close => {
            let mut words = List::uncapped();
            append(&mut words, b"Settle ");
            append(&mut words, subject.noun());
            append(&mut words, b" ");
            append(&mut words, &decimal(row.goal));
            append(&mut words, b"'s status.");
            let change = ChangeCall::words(words.into_boxed(), None);
            (
                c::Step::Close,
                change::chat_change(
                    forge,
                    connector,
                    env,
                    &origin,
                    &change,
                    repository,
                    branch.into(),
                    None,
                    spend,
                    budgets,
                ),
            )
        }
        c::Step::Land => {
            let landing =
                landing(forge, connector, env, &context, row.goal, repository, Some(branch)).or(Err(Short::Terms))?;
            let words = match subject {
                c::Subject::Milestone(_) => c::first_line(goal_words).into(),
                c::Subject::Goal(_) => landing_words(goal_words),
            };
            let (words, head) = match &facts.landing {
                Some(c::LandingCheck::Prepared { files, others, .. }) => {
                    (prepared_words(row.goal, words, files, *others), ChangeHead::Prepared(branch.into()))
                }
                Some(c::LandingCheck::HeldBranch { .. }) => (words, ChangeHead::Held(branch.into())),
                Some(
                    c::LandingCheck::Contained { .. }
                    | c::LandingCheck::OnlyPlan { .. }
                    | c::LandingCheck::Repair { .. },
                )
                | None => {
                    unreachable!("the land step has a fresh decision to land")
                }
            };
            let change = ChangeCall::words(words, None);
            let draft = change::build_change(
                forge,
                connector,
                env,
                &origin,
                &change,
                repository,
                landing.base,
                head,
                landing.text.as_deref(),
                spend,
                budgets,
            );
            (c::Step::Land, draft)
        }
        c::Step::CatchUp => {
            let close = view::catch_up::last_close(forge, row).expect("a catch-up follows an outdated close");
            (
                c::Step::CatchUp,
                catch_up_delegate(forge, connector, env, &origin, repository, close, subject, spend, budgets),
            )
        }
    };
    let mut delegate = match draft {
        Ok(delegate) => delegate,
        Err(why) => return Err(short_refusal(why.task_refusal(), available, minimum, room)),
    };
    let (bound, ended) = match kind {
        c::Step::CatchUp => (1, 0),
        c::Step::Close | c::Step::Land => {
            (view::attempt_bound(forge, context.project, default_attempts), view::ended_count(forge, row, kind))
        }
    };
    delegate.authority.delegation.tasks = change_tasks(delegate.authority.delegation.tasks, room, bound, ended);
    let mut kinds = List::uncapped();
    for kind in &delegate.authority.delegation.kinds {
        kinds.push(*kind).expect("uncapped executor list");
    }
    let close = tasks::AuthorityExecutor::Job(forge::CLOSE_KIND);
    if handed_down.authority.delegation.kinds.contains(&close) && !kinds.as_slice().contains(&close) {
        kinds.push(close).expect("uncapped executor list");
    }
    delegate.authority.delegation.kinds = kinds.into_boxed();
    if step == c::Step::Close {
        let mut expanded = List::uncapped();
        for parameter in delegate.spec.parameters {
            expanded.push(parameter).expect("uncapped parameter list");
        }
        let request = match view::catch_up::reclose_request(forge, row, &facts.landed) {
            Some(request) => request.into(),
            None => view::close_request(&context, forge, row, branch),
        };
        expanded.push(tasks::Parameter::Bytes { name: 17, value: request }).expect("uncapped parameter list");
        delegate.spec.parameters = expanded.into_boxed();
    }
    Ok(delegate)
}

pub fn landing(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    goal: u64,
    repository: &forge::Repository,
    branch: Option<&[u8]>,
) -> Result<BranchLanding, ChangeRefused> {
    const INVALID: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Unknown);
    goal_recipe(context, goal).ok_or(INVALID)?;
    let what = branch_what(branch.ok_or(INVALID)?, env.limits.forge.name_bytes).ok_or(INVALID)?;
    let name = forge::Name { forge: repository.provider.forge, repository: repository.provider.repository, what };
    let holder = catch_up::branch_holder(forge, connector, env, &name).ok_or(INVALID)?;
    if holder.task != goal {
        return Err(INVALID);
    }
    let text = catch_up::held_recipe(holder).ok_or(INVALID)?;
    let base = catch_up::held_destination(forge, env, holder, repository, text)?;
    Ok(BranchLanding { base, text: Some(text.into()) })
}

fn goal_recipe(context: &tasks::RunContext, goal: u64) -> Option<&[u8]> {
    let ancestor = context.lineage.first()?;
    if ancestor.task != goal {
        return None;
    }
    ancestor.work.as_ref()?.recipe.as_deref()
}

pub fn prepare_selections(forge: &forge::Domain, row: &mut forge::CloserRow, report: &c::Report) {
    let mut pulls = Map::uncapped();
    for selection in &report.selections {
        let mut head = None;
        for task in forge.change_tasks() {
            let change = forge.change(task).expect("enumerated change");
            if change.pull == Some(selection.pull) {
                head = change.change.last_head;
                break;
            }
        }
        let mut progress = c::PullSelection::new(selection.pull, head);
        for previous in &row.closer.selections {
            if previous.pull == selection.pull && (head.is_none() || previous.head == head) {
                progress = previous.clone();
                break;
            }
        }
        pulls.insert(selection.pull, progress).expect("goal tree bounds selections");
    }
    let mut selections = List::uncapped();
    for (_, progress) in &pulls {
        selections.push(progress.clone()).expect("goal tree bounds selections");
    }
    row.closer.selections = selections.into_boxed();
}

#[must_use]
pub fn settled_selections(closer: &c::Closer) -> Box<[c::Selection]> {
    let mut selections = List::uncapped();
    for selection in &closer.selections {
        let line = match &selection.progress {
            c::SelectionProgress::Done { line } => line.clone(),
            c::SelectionProgress::Pull | c::SelectionProgress::Checks | c::SelectionProgress::Jobs { .. } => {
                unreachable!("report waits for selections")
            }
        };
        selections.push(c::Selection { pull: selection.pull, line }).expect("goal tree bounds selections");
    }
    selections.into_boxed()
}

#[expect(
    clippy::too_many_arguments,
    reason = "the catch-up names its source close and target repository with its authority"
)]
pub fn catch_up_delegate(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    origin: &ChangeOrigin,
    repository: &forge::Repository,
    close: &forge::ChangeRow,
    subject: c::Subject,
    spend: u64,
    budgets: Budgets,
) -> Result<Delegate, ChangeBuildRefused> {
    let at = close.close_at.expect("an outdated close read its landing tip");
    let mut change = ChangeCall::words(
        forge::closer_words::catch_up(subject, &view::catch_up::source(forge, &env.limits.forge, close), &at.landing),
        None,
    );
    change.merge = Some(at.landing);
    change::chat_change(forge, connector, env, origin, &change, repository, close.base.clone(), None, spend, budgets)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Short {
    Spend { left: u64, minimum: u64 },
    Tasks { left: u32 },
    Depth,
    Terms,
}

impl Short {
    #[must_use]
    pub fn is_spend(self) -> bool {
        match self {
            Self::Spend { .. } => true,
            Self::Tasks { .. } | Self::Depth | Self::Terms => false,
        }
    }
}

#[derive(Debug)]
pub struct BranchLanding {
    pub base: Box<[u8]>,
    pub text: Option<Box<[u8]>>,
}

use jig_domain_contract::procedures;
use jig_domain_contract::procedures::{ProcedureStep, StepEnd};
use skein_lib::{Map, Queue};
use temper_engine_domain_boundary::routing::{Work, procedure_step, route_procedure};
#[derive(Hash, Debug)]
struct Pending {
    relay: c::relay::Relay,
    asked: bool,
    more: bool,
    replacement: Option<Replacement>,
}

#[derive(Hash, Debug)]
pub struct Replacement {
    pub change: u64,
    pub landed: Box<[u64]>,
}

/// The exact fenced step whose proposed relay and replacement await admission.
#[derive(Hash, Debug)]
pub struct Flights {
    steps: Map<(u64, u64), Pending>,
}
impl Flights {
    #[must_use]
    pub fn new(task_limit: u32) -> Self {
        Self { steps: Map::with_capacity(task_limit) }
    }
    #[must_use]
    pub fn pending(&self, task: u64, step: u64) -> bool {
        self.steps.contains_key(&(task, step))
    }
    pub fn retire(&mut self, task: u64, step: u64) {
        drop(self.steps.remove(&(task, step)));
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

mod relay;
use crate::relay::{append_ops, message_room};

#[expect(clippy::too_many_arguments, reason = "the fenced step carries both its relay and any replacement")]
pub fn submit_replacing(
    flights: &mut Flights,
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    mut row: forge::CloserRow,
    mut decision: ProcedureStep,
    wait: Option<forge::CloserPark>,
    replacement: Option<Replacement>,
) {
    let task = row.task;
    let Some((connector, code, step)) = forge.offered_step(task) else { return };
    let previous = row.relay.clone();
    let (asked, more) = relay::apply(forge, env, &mut row, &mut decision);
    let relay = core::mem::replace(&mut row.relay, previous);
    // Step progress keeps its creation marker; only the relay waits for admission.
    if forge.closer(task) != Some(&row) {
        work.push(Work::Forge(forge::Event::Closer { row }));
    }
    if let Some(wait) = wait {
        work.push(Work::Forge(forge::Event::ParkCloser { task, wait }));
    }
    flights
        .steps
        .insert((task, step), Pending { relay, asked, more, replacement })
        .expect("one pending step per closer");
    work.push(procedure_step(connector, task, step, code, decision));
}

#[expect(clippy::too_many_arguments, reason = "the admitted closer step returns its child and question credits")]
pub fn made(
    flights: &mut Flights,
    forge: &forge::Domain,
    connector: u16,
    work: &mut Queue<Work>,
    task: u64,
    step: u64,
    child: Option<u64>,
    credits: &[jig_domain_contract::ops::QuestionContext],
) {
    let mut pending = flights.steps.remove(&(task, step));
    let Some(mut row) = forge.closer(task).cloned() else { return };
    if let Some(pending) = &mut pending
        && let Some(replacement) = pending.replacement.take()
    {
        // Only an admitted cancellation (with a replacement where selected) supersedes an attempt.
        let mut superseded = List::uncapped();
        for change in &row.superseded {
            superseded.push(*change).expect("admitted close changes");
        }
        superseded.push(replacement.change).expect("admitted close change");
        row.superseded = superseded.into_boxed();
        row.closer.closed = Some(replacement.landed);
        if child.is_some() {
            row.making = Some(c::Step::Close);
        } else {
            row.closer.running = None;
            work.push(Work::Forge(forge::Event::Closer { row: row.clone() }));
            pending.more = true;
        }
    }
    if let Some(child) = child
        && let Some(kind) = row.making.take()
    {
        row.closer.running = Some(c::Running { step: kind, change: child });
        let prior = match kind {
            c::Step::Close => &row.close_changes,
            c::Step::Land => &row.landing_changes,
            c::Step::CatchUp => &row.catch_up_changes,
        };
        let mut tasks = List::uncapped();
        for task in prior {
            tasks.push(*task).expect("admitted closer steps");
        }
        tasks.push(child).expect("admitted closer step");
        match kind {
            c::Step::Close => row.close_changes = tasks.into_boxed(),
            c::Step::CatchUp => {
                let close =
                    view::catch_up::last_close(forge, &row).expect("an admitted catch-up follows an outdated close");
                row.closer.caught_up = Some(view::catch_up::request_tasks(close));
                row.catch_up_changes = tasks.into_boxed();
            }
            c::Step::Land => {
                row.landing_changes = tasks.into_boxed();
                row.closer.landing = Some(child);
            }
        }
        work.push(Work::Forge(forge::Event::Closer { row: row.clone() }));
    }
    let Some(mut pending) = pending else { return };
    if pending.asked {
        let mut number = None;
        for credit in credits {
            if credit.asked == tasks::Party::Task(row.goal) {
                number = Some(credit.number);
                break;
            }
        }
        c::relay::asked(&mut pending.relay, number.expect("admitted question has its credit"));
    }
    if pending.relay != row.relay {
        work.push(Work::Forge(forge::Event::CloserRelayed { task, relay: pending.relay }));
    }
    if pending.more {
        route_procedure(work, connector, procedures::Up::Wake { task });
    }
}

#[derive(Debug)]
pub struct StepInputs<'a> {
    pub forge: &'a mut forge::Domain,
    pub connector: u16,
    pub minimum: u64,
    pub budgets: Budgets,
    pub default_attempts: u8,
    pub merge_job: bool,
}
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "the submitted procedure payload moves directly to the root's queue")]
pub enum Next {
    None,
    Report,
    Submit {
        row: forge::CloserRow,
        decision: ProcedureStep,
        wait: Option<forge::CloserPark>,
        replacement: Option<Replacement>,
    },
}
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one exhaustive closer decision uses its goal, branch and admitted facts"
)]
#[must_use]
pub fn decide(
    input: StepInputs<'_>,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    mut row: forge::CloserRow,
    repository: &forge::Repository,
    goal_words: &[u8],
    branch: Option<Box<[u8]>>,
    facts: c::Facts,
    procedure_number: u64,
    bound: u32,
) -> Next {
    let StepInputs { forge, connector, minimum, budgets, default_attempts, merge_job } = input;
    let task = context.task;
    let goal = row.goal;
    if goal_recipe(context, goal).is_none() {
        let decision = hold(forge, connector, env, task, short_words(Short::Terms));
        return submit(row, decision, Some(forge::CloserPark::DelegateOrHeld));
    }
    let goal_context = context.goal.as_ref().expect("a closer decision follows its goal context");
    let stepped = c::step(&row.closer, &facts);
    let mut replacement = None;
    let (decision, wait) = match stepped.decision {
        c::Decision::ReadReport => {
            // If new work invalidated the note observation, recheck its tip too.
            forge.discard_closer_answer(task);
            // The goal's part sees a live closer even during its first report read.
            row.closer = stepped.closer;
            if forge.closer(task) != Some(&row) {
                work.push(Work::Forge(forge::Event::Closer { row }));
            }
            return Next::Report;
        }
        c::Decision::HoldReport => {
            row.closer = stepped.closer;
            let decision = hold(forge, connector, env, task, report_hold_words(&row.closer));
            (decision, Some(forge::CloserPark::DelegateOrHeld))
        }
        c::Decision::HoldAcceptance => {
            row.closer = stepped.closer;
            let decision = hold(forge, connector, env, task, view::acceptance_hold_words(context.project, &row.closer));
            (decision, Some(forge::CloserPark::DelegateOrHeld))
        }
        check @ (c::Decision::Check | c::Decision::CheckRepair { .. }) => {
            let repair = if let c::Decision::CheckRepair { head } = check { Some(head) } else { None };
            row.closer = stepped.closer;
            let base = match landing(forge, connector, env, context, goal, repository, branch.as_deref()) {
                Ok(landing) => landing.base,
                Err(why) => {
                    let words = match why {
                        ChangeRefused::Words(words) => words,
                        ChangeRefused::Refusal(_) => short_words(Short::Terms),
                    };
                    let decision = hold(forge, connector, env, task, words);
                    return submit(row, decision, Some(forge::CloserPark::DelegateOrHeld));
                }
            };
            if let Some(what) = branch_what(&base, env.limits.forge.name_bytes) {
                let name =
                    forge::Name { forge: repository.provider.forge, repository: repository.provider.repository, what };
                if forge.goal_branch_waiting(&name) {
                    return submit(row, ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::Making(name)));
                }
            }
            work.push(Work::Forge(forge::Event::Closer { row }));
            work.push(Work::Forge(forge::Event::CheckCloser {
                task,
                step: procedure_number,
                repository: repository.provider,
                branch: branch.expect("only a held goal branch asks containment"),
                base,
                repair,
            }));
            return Next::None;
        }
        c::Decision::SkipClose { change } => {
            let mut decision = ProcedureStep::new(StepEnd::Wait);
            append_ops(&mut decision, Box::new([supersede(env, change, &row.closer, &facts.landed)]));
            replacement = Some(Replacement { change, landed: facts.landed });
            (decision, None)
        }
        making @ (c::Decision::Make(_) | c::Decision::Supersede { .. }) => {
            let (kind, supersedes) = match making {
                c::Decision::Make(kind) => (kind, None),
                c::Decision::Supersede { change } => (c::Step::Close, Some(change)),
                c::Decision::ReadReport
                | c::Decision::HoldReport
                | c::Decision::HoldAcceptance
                | c::Decision::Check
                | c::Decision::CheckRepair { .. }
                | c::Decision::SkipClose { .. }
                | c::Decision::Wake { .. }
                | c::Decision::Wait
                | c::Decision::Hold(_)
                | c::Decision::Report => {
                    unreachable!("only a new or superseded step makes a change")
                }
            };
            if kind == c::Step::Land && forge.landing_held() {
                return submit(row, ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::OperatorHold));
            }
            let branch = branch.as_deref().expect("only a held goal branch makes a step");
            let draft = delegate(
                forge,
                connector,
                minimum,
                budgets,
                default_attempts,
                env,
                &row,
                repository,
                branch,
                goal_words,
                kind,
                &facts,
            );
            let mut next = stepped.closer;
            if supersedes.is_some() {
                // Keep the old attempt until cancellation and replacement are admitted together.
                next.running = row.closer.running;
            }
            row.closer = next;
            let delegate = match draft {
                Ok(delegate) => delegate,
                Err(short) => {
                    let retrying_catch_up = kind == c::Step::CatchUp && running_catch_up(&row.closer);
                    if supersedes.is_none() && (row.closer.running.is_none() || retrying_catch_up) {
                        row.closer.retry = Some(kind);
                    }
                    let decision = if short.is_spend() && view::goal_run_live(Some(goal_context)) {
                        ProcedureStep::new(StepEnd::Wait)
                    } else {
                        hold(forge, connector, env, task, short_words(short))
                    };
                    return submit(row, decision, Some(forge::CloserPark::DelegateOrHeld));
                }
            };
            let mut decision = ProcedureStep::new(StepEnd::Wait);
            append_ops(
                &mut decision,
                Box::new([Op::Create { batch: jig_domain_contract::ops::Batch::Tasks(Box::new([delegate])) }]),
            );
            if let Some(change) = supersedes {
                append_ops(&mut decision, Box::new([supersede(env, change, &row.closer, &facts.landed)]));
                replacement = Some(Replacement { change, landed: facts.landed });
            } else {
                row.making = Some(kind);
                if kind == c::Step::Close {
                    row.closer.closed = Some(facts.landed);
                }
            }
            (decision, None)
        }
        c::Decision::Wake { change } => {
            row.closer = stepped.closer;
            route_procedure(work, connector, procedures::Up::Wake { task: change });
            (ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::DelegateOrHeld))
        }
        c::Decision::Hold(hold) => {
            row.closer = stepped.closer;
            let decision = ProcedureStep::new(StepEnd::HoldFrom {
                why: tasks::Hold::Procedure,
                source: Box::new(crate::delegates::hold_source(
                    connector,
                    None,
                    view::hold_words(context, forge, &env.limits.forge, &row, hold, merge_job, default_attempts),
                )),
            });
            (decision, Some(forge::CloserPark::DelegateOrHeld))
        }
        c::Decision::Wait => {
            row.closer = stepped.closer;
            // Parking an idle closer clears its wake; keep the report retry.
            let wait = match facts.report {
                c::ReportRead::Failed => None,
                c::ReportRead::Unread | c::ReportRead::Read(_) => Some(forge::CloserPark::DelegateOrHeld),
            };
            (ProcedureStep::new(StepEnd::Wait), wait)
        }
        c::Decision::Report => {
            row.closer = stepped.closer;
            let keep = match facts.landing {
                Some(c::LandingCheck::OnlyPlan { head }) if branch.is_some() => Some(head),
                Some(
                    c::LandingCheck::OnlyPlan { .. }
                    | c::LandingCheck::Contained { .. }
                    | c::LandingCheck::HeldBranch { .. }
                    | c::LandingCheck::Prepared { .. }
                    | c::LandingCheck::Repair { .. },
                )
                | None => None,
            };
            let mut report = view::report(context, forge, &row, goal_words, branch.as_deref());
            if keep.is_some() {
                report.landing = c::Landing::OnlyPlan;
            }
            prepare_selections(forge, &mut row, &report);
            if c::selection_read(&row.closer).is_some() {
                work.push(Work::Forge(forge::Event::Closer { row }));
                work.push(Work::Forge(forge::Event::ReadCloserSelection { task, repository: repository.provider }));
                return Next::None;
            }
            report.selections = settled_selections(&row.closer);
            // The closing row and the plan's Reading row are saved in this decision.
            if let Some(head) = keep {
                forge::goal_plan::keep(forge, goal, repository.provider, head);
            }
            row.done = true;
            (
                ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report {
                    raised: Box::new([]),
                    words: c::words(&report, bound),
                })),
                None,
            )
        }
    };
    Next::Submit { row, decision, wait, replacement }
}
fn hold(forge: &forge::Domain, connector: u16, env: &Env<Limits>, task: u64, words: Box<[u8]>) -> ProcedureStep {
    crate::delegates::hold_decision(forge, connector, env, task, tasks::Hold::Procedure, words)
}
fn submit(row: forge::CloserRow, decision: ProcedureStep, wait: Option<forge::CloserPark>) -> Next {
    Next::Submit { row, decision, wait, replacement: None }
}
use temper_engine_domain_views::closer::report_hold_words;

#[cfg(test)]
mod goal_closer_rows;

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::ops::{AncestorContext, WorkBinding};
    use skein_lib::{Time, Wall};
    use temper_engine_domain_ways::RECIPE_CHANGE;
    use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};

    const CONNECTOR: u16 = 0;
    const CLOSER: u64 = 11;
    const BRANCH: &[u8] = b"temper/10/g10";
    const TEXT: &[u8] = br#"into = "base"
questions = "up"
gates = []
rules = []
landing = { ci = true, up_to_date = true, approvals = [] }
"#;

    struct Landing {
        forge: forge::Domain,
        env: Env<Limits>,
        context: tasks::RunContext,
        repository: forge::Repository,
        resource: tasks::Name,
    }

    impl Landing {
        fn new() -> Self {
            let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
            let repository = owned_repository(1);
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(BRANCH, env.limits.forge.name_bytes).expect("goal branch name"),
            };
            let resource = forge::routing::hub_name(CONNECTOR, &name, &env.limits.tasks).expect("goal branch resource");
            let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
            let mut forge = forge::Domain::new(&env.limits.forge, 7, config, &[], &[], false).expect("forge fixture");
            let holder =
                goal_hold::holder(Box::new([tasks::Parameter::Bytes { name: RECIPE_CHANGE, value: TEXT.into() }]));
            let mut context = holder.clone();
            context.task = CLOSER;
            context.requester = tasks::Party::Task(goal_hold::HOLDER);
            context.lineage = Box::new([AncestorContext {
                task: holder.task,
                executor: holder.executor,
                requester: holder.requester,
                contract: holder.contract.clone(),
                flags: holder.flags,
                work: Some(WorkBinding {
                    name: goal_hold::GOAL.into(),
                    revision: 0,
                    recipe: holder.recipe.clone(),
                    charters: 0,
                }),
            }]);
            forge.resource_taken(resource.clone(), Box::new(holder));
            Self { forge, env, context, repository, resource }
        }

        fn resolve(&self) -> Result<BranchLanding, ChangeRefused> {
            landing(&self.forge, CONNECTOR, &self.env, &self.context, goal_hold::HOLDER, &self.repository, Some(BRANCH))
        }
    }

    #[test]
    fn the_closer_lands_with_the_holders_recipe_and_base() {
        let landing = Landing::new().resolve().expect("landing by the held goal's recipe");
        assert_eq!((landing.base.as_ref(), landing.text.as_deref()), (b"main".as_slice(), Some(TEXT)));
    }

    #[test]
    fn the_closer_refuses_a_goal_without_a_branch_recipe() {
        let mut fixture = Landing::new();
        let context = fixture.context.clone();
        let ancestor = fixture.context.lineage.first_mut().expect("goal ancestor");
        ancestor.work.as_mut().expect("goal binding").recipe = None;
        assert_unknown(fixture.resolve());
        fixture.context.lineage.first_mut().expect("goal ancestor").work = None;
        assert_unknown(fixture.resolve());
        fixture.context = context;
        fixture.forge.resource_taken(fixture.resource.clone(), Box::new(goal_hold::holder(Box::new([]))));
        assert_unknown(fixture.resolve());
    }

    #[test]
    fn a_nested_goals_closer_lands_into_its_parents_held_branch_and_a_top_goals_into_the_base() {
        const PARENT: u64 = 9;
        const NESTED: &[u8] = br#"into = "parent"
questions = "up"
gates = []
rules = []
landing = { ci = true, up_to_date = true, approvals = [] }
"#;
        let mut fixture = Landing::new();
        fixture.forge = change::tests::adopted();
        // The goal below, task 10, is held at `temper/9/g10` by the work of the goal 9 above it.
        let mut parent = goal_hold::holder(Box::new([]));
        parent.task = PARENT;
        parent.root = PARENT;
        let mut child =
            goal_hold::holder(Box::new([tasks::Parameter::Bytes { name: RECIPE_CHANGE, value: NESTED.into() }]));
        child.root = PARENT;
        child.requester = tasks::Party::Task(PARENT);
        let name = |branch: &[u8]| forge::Name {
            forge: fixture.repository.provider.forge,
            repository: fixture.repository.provider.repository,
            what: branch_what(branch, fixture.env.limits.forge.name_bytes).expect("goal branch name"),
        };
        let limits = fixture.env.limits.forge;
        for (entry, task, branch, holder) in
            [(1, PARENT, b"temper/9/g9".as_slice(), parent), (2, 10, b"temper/9/g10", child)]
        {
            let held = name(branch);
            let event = forge::Event::Hold { entry, task, resource: held.clone(), from: None };
            forge::step(&mut fixture.forge, &fixture.env.with(limits), event, &mut Queue::uncapped());
            let resource = forge::routing::hub_name(CONNECTOR, &held, &fixture.env.limits.tasks).expect("resource");
            fixture.forge.resource_taken(resource, Box::new(holder));
        }
        fixture.context.lineage.first_mut().expect("goal ancestor").requester = tasks::Party::Task(PARENT);
        let (forge, env, repository) = (&fixture.forge, &fixture.env, &fixture.repository);
        let nested = landing(forge, CONNECTOR, env, &fixture.context, 10, repository, Some(b"temper/9/g10"))
            .expect("a goal below another lands into the one above");
        assert_eq!((nested.base.as_ref(), nested.text.as_deref()), (b"temper/9/g9".as_slice(), Some(NESTED)));
        let top = Landing::new().resolve().expect("a top goal lands into the repository's landing branch");
        assert_eq!(top.base.as_ref(), b"main");
    }

    fn assert_unknown(result: Result<BranchLanding, ChangeRefused>) {
        let Err(ChangeRefused::Refusal(why)) = result else { panic!("expected a refusal: {result:?}") };
        assert_eq!(why, tasks::Refusal::Unknown);
    }

    #[test]
    fn a_changes_task_share_leaves_room_for_the_attempts() {
        for (given, room, bound, ended, expected) in [
            (80, 83, 3, 0, 19),
            (80, 2, 3, 0, 1),
            (8, 83, 3, 0, 8),
            (80, 83, 3, 2, 40),
            (80, 83, 3, 4, 40),
            (80, 83, 255, 0, 1),
        ] {
            assert_eq!(change_tasks(given, room, bound, ended), expected);
        }
    }
}
