//! Ordered admission and whole application of a party's task operations (domain/people/acts.md, 1).
mod staged;
use crate::domain::record;
use crate::{Amend, Cancel, Domain, Funder, Limits, Message, Move, Numbers, Party, Problem, Refusal, Release, Request};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, ReplyTo};
pub use staged::CompoundTask;

/// One authenticated party operation in a single project's whole request.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Cancel(Cancel),
    Move(Move),
    Amend(Amend),
    Release(Release),
    Message(Message),
    Stop { task: u64, hold: u64, reason: Box<[u8]> },
}
impl Operation {
    /// The task this operation addresses.
    #[must_use]
    pub const fn task(&self) -> u64 {
        match self {
            Self::Cancel(Cancel { task, .. })
            | Self::Release(Release { task, .. })
            | Self::Move(Move { task, .. })
            | Self::Amend(Amend { task, .. })
            | Self::Message(Message { task, .. })
            | Self::Stop { task, .. } => *task,
        }
    }
}

pub(crate) enum Plan {
    Cancel(Box<crate::control::CancelPlan>),
    Move { plan: Box<crate::moving::Plan>, reason: Box<[u8]> },
    Amend(Box<crate::control::AmendPlan>),
    ForceResult(crate::control::ForceResult),
    Release(Box<crate::control::ReleasePlan>),
    Message(Box<crate::inbox::MessagePlan>),
    Stop(Box<crate::placed::Placement>),
    Proposal(Box<crate::Proposal>),
}

impl Plan {
    pub(crate) fn placement(&self) -> Option<&crate::placed::Placement> {
        match self {
            Self::Stop(plan) => Some(plan),
            Self::Proposal(_)
            | Self::Cancel(_)
            | Self::Move { .. }
            | Self::Amend(_)
            | Self::ForceResult(_)
            | Self::Release(_)
            | Self::Message(_) => None,
        }
    }
    pub(crate) fn placed_change(&self) -> Option<&crate::placed::ReleaseChanges> {
        match self {
            Self::Release(plan) => plan.placed.as_deref(),
            Self::Amend(plan) => plan.release.as_ref()?.placed.as_deref(),
            Self::Proposal(_)
            | Self::Cancel(_)
            | Self::Move { .. }
            | Self::Message(_)
            | Self::Stop(_)
            | Self::ForceResult(_) => None,
        }
    }
}

pub(crate) struct Staged {
    pub(crate) rows: List<crate::TaskRecord>,
    pub(crate) batch_goals: u32,
    pub(crate) batch_members: List<(u64, crate::Executor)>,
    pub(crate) closing: List<u64>,
    pub(crate) moved: List<u64>,
    pub(crate) reserved: u64,
    pub(crate) plans: List<Plan>,
    pub(crate) circles: List<Option<(u64, crate::Circle)>>,
    pub(crate) funding: List<(Funder, Numbers)>,
}
impl Staged {
    pub(crate) fn new(bound: u32) -> Self {
        Self {
            rows: List::with_capacity(bound),
            batch_goals: 0,
            batch_members: List::with_capacity(bound),
            closing: List::with_capacity(bound),
            moved: List::with_capacity(bound),
            reserved: 0,
            plans: List::with_capacity(bound),
            circles: List::with_capacity(bound),
            funding: List::with_capacity(bound.saturating_mul(5)),
        }
    }
    pub(crate) fn after(&mut self, domain: &Domain, limits: &Limits, plan: &Plan) {
        let circle = self.returned_circle(domain, limits, plan);
        self.circles.push(circle).expect("one return judgement per operation");
        match plan {
            Plan::Cancel(plan) => {
                let closing = plan.closing();
                if let Some(closing) = closing {
                    for task in closing {
                        if !has(&self.closing, *task) {
                            self.closing.push(*task).expect("live tasks bound");
                        }
                    }
                }
            }
            Plan::Move { plan, .. } => {
                if !has(&self.moved, plan.number) {
                    self.moved.push(plan.number).expect("operation bound");
                }
                if self.numbers(domain, plan.destination).is_none() {
                    let mut period = match self.numbers(domain, plan.period_source) {
                        Some(numbers) => numbers,
                        None => Numbers { budget: plan.period_budget, spent: 0, spent_below: 0, reserved: 0 },
                    };
                    period.reserved = period.reserved.checked_add(plan.pool_budget).expect("admission checked");
                    self.funding.push((plan.period_source, period)).expect("period creation per move");
                }
                if plan.source != plan.destination {
                    let mut source = self.numbers(domain, plan.source).expect("checked source");
                    source.reserved = source.reserved.checked_sub(plan.budget).expect("source checked");
                    source.spent_below = source.spent_below.checked_add(plan.spent).expect("admission checked");
                    self.funding.push((plan.source, source)).expect("three ledgers per move");
                    let mut destination = match self.numbers(domain, plan.destination) {
                        Some(numbers) => numbers,
                        None => Numbers { budget: plan.pool_budget, spent: 0, spent_below: 0, reserved: 0 },
                    };
                    destination.reserved = destination.reserved.checked_add(plan.left).expect("admission checked");
                    self.funding.push((plan.destination, destination)).expect("three ledgers per move");
                    self.reserved = self.reserved.checked_add(plan.left).expect("admission checked");
                    let mut numbers = self.record(domain, plan.number).expect("moved task").numbers;
                    numbers.budget = plan.left;
                    numbers.spent = 0;
                    numbers.spent_below = 0;
                    self.funding.push((Funder::Task(plan.number), numbers)).expect("task normalization per move");
                }
            }
            Plan::Amend(plan) => {
                if let Some((destination, budget)) = plan.funding {
                    let row = self.record(domain, plan.number).expect("checked task");
                    let funder = row.funder;
                    let before = row.numbers;
                    let spent = crate::funders::total(before).expect("refunding checked spend");
                    let left = budget.saturating_sub(spent);
                    let mut source = self.numbers(domain, funder).expect("checked source");
                    source.reserved = source.reserved.checked_sub(before.budget).expect("refunding checked source");
                    source.spent_below = source.spent_below.checked_add(spent).expect("refunding checked source");
                    self.funding.push((funder, source)).expect("source per amendment");
                    let mut target = self.numbers(domain, destination).expect("checked destination");
                    target.reserved = target.reserved.checked_add(left).expect("refunding checked destination");
                    self.funding.push((destination, target)).expect("destination per amendment");
                    self.funding
                        .push((
                            Funder::Task(plan.number),
                            Numbers { budget: left, spent: 0, spent_below: 0, reserved: before.reserved },
                        ))
                        .expect("task normalization per amendment");
                } else if let Some(authority) = &plan.amendment.authority {
                    let row = self.record(domain, plan.number).expect("checked task");
                    let funder = row.funder;
                    let budget = row.numbers.budget;
                    let row_numbers = row.numbers;
                    let mut numbers = self.numbers(domain, funder).expect("checked funder");
                    numbers.reserved = numbers
                        .reserved
                        .checked_sub(budget)
                        .expect("reservation checked")
                        .checked_add(authority.budget.spend)
                        .expect("resize checked");
                    self.funding.push((funder, numbers)).expect("one ledger per amendment");
                    let mut numbers = row_numbers;
                    numbers.budget = authority.budget.spend;
                    self.funding.push((Funder::Task(plan.number), numbers)).expect("task budget per amendment");
                }
            }
            Plan::Message(plan) => self.message_credits(domain, limits, plan),
            Plan::Proposal(_) | Plan::Release(_) | Plan::Stop(_) | Plan::ForceResult(_) => {}
        }
    }
}

pub(crate) struct Compound {
    pub reply_to: ReplyTo,
    pub operations: List<Operation>,
    pub context: CompoundContext,
    pub closing: Option<u64>,
}

pub(crate) fn compound(domain: &mut Domain, env: &Env<Limits>, request: Compound, out: &mut Queue<Request>) {
    if request.operations.len() > env.limits.tasks {
        return out.push(Request::CompoundRefused {
            reply_to: request.reply_to,
            at: 0,
            problem: Problem::new(None, Refusal::Batch),
        });
    }
    let context = request.context;
    let mut admission = CompoundAdmission::new(domain, env.limits.tasks);
    for (at, operation) in request.operations.into_boxed().into_iter().enumerate() {
        let fallback = match &operation {
            Operation::Move(Move { task, reason }) if request.closing.is_some() => {
                Some(Operation::Cancel(Cancel { task: *task, grace: None, message: None, reason: reason.clone() }))
            }
            Operation::Move(_)
            | Operation::Cancel(_)
            | Operation::Amend(_)
            | Operation::Release(_)
            | Operation::Message(_)
            | Operation::Stop { .. } => None,
        };
        let mut checked = admission.check_for(env, context, operation, request.closing);
        if checked.is_err()
            && let Some(cancel) = fallback
        {
            checked = admission.check_for(env, context, cancel, request.closing);
        }
        if let Err(problem) = checked {
            return out.push(Request::CompoundRefused {
                reply_to: request.reply_to,
                at: u32::try_from(at).expect("bounded operations"),
                problem: *problem,
            });
        }
    }
    let staged = admission.staged;
    let reroute = !staged.moved.is_empty();
    for plan in staged.plans.into_boxed() {
        apply(domain, env, context.by, plan, out);
    }
    if reroute {
        crate::moving::reroute(domain, env, out);
    }
    out.push(Request::Done { reply_to: request.reply_to });
}

/// Authenticated project and funding context shared by all compound operations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CompoundContext {
    pub by: Party,
    pub project: u32,
    pub period: u64,
    pub pool_budget: u64,
    pub period_budget: u64,
}

/// A borrowed task-domain projection, changed only by admitted operation plans.
pub struct CompoundAdmission<'a> {
    domain: &'a Domain,
    staged: Staged,
    bound: u32,
}
impl core::fmt::Debug for CompoundAdmission<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("CompoundAdmission")
            .field("operations", &self.staged.plans.len())
            .finish_non_exhaustive()
    }
}
impl<'a> CompoundAdmission<'a> {
    /// Reserve bounded scratch, without changing or copying the domain.
    #[must_use]
    pub fn new(domain: &'a Domain, bound: u32) -> Self {
        Self { domain, staged: Staged::new(bound), bound }
    }
    /// Read a task as the preceding admitted operations leave it.
    #[must_use]
    pub fn task(&self, number: u64) -> Option<CompoundTask<'_>> {
        if has(&self.staged.closing, number) {
            return None;
        }
        self.staged.record(self.domain, number)
    }
    /// Financial payer after the preceding compound operations, including moves and refunds.
    #[must_use]
    pub fn payer(&self, number: u64) -> Option<crate::Payer> {
        let mut funder = Funder::Task(number);
        for _ in 0..=self.domain.names.capacity() {
            funder = match funder {
                Funder::Pool { person, .. } => return Some(crate::Payer::Party(person)),
                Funder::Period { project, .. } | Funder::Recurring { project, .. } => {
                    return Some(crate::Payer::Project(project));
                }
                Funder::Task(task) => self.task(task)?.funder,
            };
        }
        None
    }
    /// Read a funder's cumulative balances.
    #[must_use]
    pub fn funding(&self, funder: Funder) -> Option<Numbers> {
        self.staged.numbers(self.domain, funder)
    }
    /// Check a person-address amendment against the projected executor and revision.
    pub fn address_admit(&self, number: u64, change: &Option<crate::AddressChange>) -> Result<(), Refusal> {
        let row = self.task(number).ok_or(Refusal::Unknown)?;
        Staged::address(&row, change.as_ref())
    }
    /// Whether an earlier move has detached this task from its old tree.
    #[must_use]
    pub fn moved(&self, number: u64) -> bool {
        self.staged.detached(number)
    }
    /// Judge against the person-pool opens the root will queue before this compound event.
    /// This changes only the admission projection, not the task domain.
    pub fn opening_pool(&mut self, context: CompoundContext) -> Result<(), Refusal> {
        let person = match context.by {
            Party::Person(person) => person,
            Party::Task(_) | Party::Deployment { .. } => return Err(Refusal::Funding),
        };
        let pool = Funder::Pool { project: context.project, person, period: context.period };
        if self.domain.funding.contains_key(&pool) {
            return Ok(());
        }
        if crate::funders::newer_period(self.domain, context.project, context.period) {
            return Err(Refusal::Funding);
        }
        let period = Funder::Period { project: context.project, period: context.period };
        let empty = Numbers { budget: context.period_budget, spent: 0, spent_below: 0, reserved: 0 };
        let mut opened = match self.domain.funding.get(&period) {
            Some(row) => row.numbers,
            None => empty,
        };
        // Opens precede every operation, so earlier projected refunds cannot pay for them.
        opened.reserved = opened.reserved.checked_add(context.pool_budget).ok_or(Refusal::Funding)?;
        if !crate::funders::fits(self.domain, opened) {
            return Err(Refusal::Funding);
        }
        let needed = if self.domain.funding.contains_key(&period) { 1 } else { 2 };
        if self.domain.funding.len().checked_add(needed).ok_or(Refusal::Funding)? > self.domain.funding.capacity() {
            return Err(Refusal::Busy);
        }
        if self.staged.numbers(self.domain, pool).is_some() {
            return Ok(());
        }
        let mut numbers = self.staged.numbers(self.domain, period).unwrap_or(empty);
        numbers.reserved = numbers.reserved.checked_add(context.pool_budget).ok_or(Refusal::Funding)?;
        if !crate::funders::fits(self.domain, numbers) {
            return Err(Refusal::Funding);
        }
        self.staged.funding.push((period, numbers)).expect("period projection per amendment");
        self.staged
            .funding
            .push((pool, Numbers { budget: context.pool_budget, spent: 0, spent_below: 0, reserved: 0 }))
            .expect("pool projection per amendment");
        Ok(())
    }

    /// Check and retain one plan against the preceding plans; never apply it.
    pub fn check(
        &mut self,
        env: &Env<Limits>,
        context: CompoundContext,
        operation: Operation,
    ) -> Result<(), Box<Problem>> {
        self.check_for(env, context, operation, None)
    }

    fn check_for(
        &mut self,
        env: &Env<Limits>,
        context: CompoundContext,
        operation: Operation,
        closing: Option<u64>,
    ) -> Result<(), Box<Problem>> {
        let number = operation.task();
        let mut moving_as = context.by;
        let allowed = if let Some(chat) = closing {
            match close_actor(self.domain, chat, context, &operation) {
                Some(actor) => {
                    moving_as = actor;
                    true
                }
                None => false,
            }
        } else {
            maker_allowed(context.by, context.project, &operation, self.domain)
        };
        if self.staged.plans.len() >= self.bound {
            return Err(Box::new(Problem::new(None, Refusal::Batch)));
        }
        let problem = if !allowed {
            Some(Refusal::Reference)
        } else if !self.domain.ready() {
            Some(Refusal::NotReady)
        } else if has(&self.staged.closing, number) {
            Some(Refusal::State)
        } else {
            match self.staged.record(self.domain, number) {
                None => Some(Refusal::Unknown),
                Some(row) if row.project != context.project => Some(Refusal::Project),
                Some(_) => None,
            }
        };
        if let Some(why) = problem {
            return Err(Box::new(Problem::new(Some(number), why)));
        }
        let plan = check(self.domain, &self.staged, env, CompoundContext { by: moving_as, ..context }, operation)?;
        self.staged.check_placed_change(&plan)?;
        self.staged.after(self.domain, &env.limits, &plan);
        assert!(self.staged.plans.push(plan).is_ok(), "operation bound");
        Ok(())
    }
}

// A standing task leaves its delegates to its person; a conversation only leaves their work roots.
fn close_actor(domain: &Domain, task: u64, context: CompoundContext, operation: &Operation) -> Option<Party> {
    let chat = domain.task(task)?;
    let Party::Person(person) = chat.requester else { return None };
    let standing = chat.flags.ended_by == crate::EndedBy::Standing;
    if (!standing && !chat.flags.conversation)
        || chat.project != context.project
        || !crate::moving::mutable(&chat.phase)
        || context.by != (Party::Deployment { project: chat.project })
    {
        return None;
    }
    let subject = domain.task(operation.task())?;
    let delegate = subject.requester == Party::Task(task) && chat.delegates.contains(&subject.number);
    match operation {
        Operation::Cancel(_) if subject.number == task || delegate => Some(context.by),
        Operation::Move(_) if delegate && standing => Some(Party::Person(person)),
        Operation::Move(_) if delegate && subject.work == subject.number => match subject.funder {
            Funder::Pool { project, person: funds, .. } if project == chat.project && person == funds => {
                Some(Party::Person(person))
            }
            Funder::Pool { .. } | Funder::Task(_) | Funder::Period { .. } | Funder::Recurring { .. } => None,
        },
        Operation::Cancel(_)
        | Operation::Move(_)
        | Operation::Amend(_)
        | Operation::Release(_)
        | Operation::Message(_)
        | Operation::Stop { .. } => None,
    }
}

fn maker_allowed(by: Party, project: u32, operation: &Operation, domain: &Domain) -> bool {
    match by {
        Party::Person(person) => person != 0,
        Party::Task(_) => false,
        Party::Deployment { project: held } => {
            if held != project {
                return false;
            }
            match operation {
                Operation::Cancel(Cancel { task, .. }) => match domain.task(*task) {
                    Some(row) => row.project == project,
                    None => false,
                },
                Operation::Move(_)
                | Operation::Amend(_)
                | Operation::Release(_)
                | Operation::Message(_)
                | Operation::Stop { .. } => false,
            }
        }
    }
}
fn person(by: Party) -> Result<u64, Box<Problem>> {
    match by {
        Party::Person(person) => Ok(person),
        Party::Task(_) | Party::Deployment { .. } => Err(Box::new(Problem::new(None, Refusal::Reference))),
    }
}

fn check(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    request: CompoundContext,
    operation: Operation,
) -> Result<Plan, Box<Problem>> {
    let by = request.by;
    match operation {
        Operation::Cancel(cancel) => {
            Ok(Plan::Cancel(Box::new(crate::control::check_cancel(domain, staged, env, by, cancel)?)))
        }
        Operation::Amend(operation) => check_amend(domain, staged, env, by, operation, false),
        Operation::Release(operation) => {
            let task = operation.task;
            match crate::control::check_release(domain, staged, env, by, operation) {
                Ok(plan) => Ok(Plan::Release(Box::new(plan))),
                Err(why) => Err(Box::new(crate::control::release_problem(domain, staged, &env.limits, task, by, why))),
            }
        }
        Operation::Message(operation) => {
            if operation.word.from != by {
                return Err(Box::new(Problem::new(Some(operation.task), Refusal::Reference)));
            }
            Ok(Plan::Message(Box::new(crate::inbox::check_message(
                domain,
                staged,
                env,
                request.project,
                operation,
                true,
            )?)))
        }
        Operation::Stop { task, hold, reason } => {
            let placed = crate::PlacedHold {
                number: hold,
                project: request.project,
                owner: crate::Owner::Party { person: person(request.by)? },
                mode: crate::Mode::Stop,
                scope: crate::Scope::Subtree { task },
                reason,
                placed_at: env.wall.as_nanos().checked_div(1_000_000).expect("milliseconds divisor"),
                revision: 1,
                exempt: Box::new([]),
                lifted: false,
            };
            Ok(Plan::Stop(Box::new(crate::placed::check_place(domain, staged, &env.limits, placed)?)))
        }
        Operation::Move(Move { task, reason }) => match crate::moving::check(
            domain,
            staged,
            env,
            crate::moving::Moving {
                number: task,
                person: person(request.by)?,
                period: request.period,
                pool_budget: request.pool_budget,
                period_budget: request.period_budget,
                reason: &reason,
            },
        ) {
            Ok(plan) => Ok(Plan::Move { plan: Box::new(plan), reason }),
            Err(problem) => Err(Box::new(problem)),
        },
    }
}

pub(crate) fn check_amend(
    domain: &Domain,
    staged: &Staged,
    env: &Env<Limits>,
    by: Party,
    operation: Amend,
    reads_project: bool,
) -> Result<Plan, Box<Problem>> {
    if operation.amendment.wake_mark.is_some() && record(domain, operation.task).is_none() {
        return match crate::control::check_ended_mark(domain, staged, env, by, &operation, &[]) {
            Ok(plan) => Ok(Plan::ForceResult(plan)),
            Err(why) => Err(Box::new(Problem::new(Some(operation.task), why))),
        };
    }
    let plan = crate::control::check_amend(domain, staged, env, by, operation, &[], reads_project)?;
    Ok(Plan::Amend(Box::new(plan)))
}

pub(crate) fn apply(domain: &mut Domain, env: &Env<Limits>, by: Party, plan: Plan, out: &mut Queue<Request>) {
    match plan {
        Plan::Cancel(plan) => crate::control::apply_cancel(domain, env, by, *plan, out),
        Plan::Move { plan, reason } => crate::moving::make(domain, env, *plan, &reason, out),
        Plan::Amend(plan) => crate::control::apply_amend(domain, env, by, *plan, out),
        Plan::ForceResult(plan) => crate::control::force_result(domain, env, plan, out),
        Plan::Release(plan) => crate::control::apply_release(domain, env, by, *plan, out),
        Plan::Message(plan) => {
            crate::inbox::apply_message(domain, env, *plan, out);
        }
        Plan::Stop(plan) => crate::placed::apply_place(domain, env, *plan, out),
        Plan::Proposal(proposal) => crate::proposals::apply_proposal(domain, env, *proposal, out),
    }
}

pub(crate) fn has(list: &List<u64>, number: u64) -> bool {
    for entry in list {
        if *entry == number {
            return true;
        }
    }
    false
}
