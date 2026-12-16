//! Generic delegate executor and symbolic-grant decisions owned by the core
//! (domain/engine/vocabulary.md, 1.4, and domain/engine/settings.md, 3).
#![expect(
    clippy::result_large_err,
    reason = "bounded owner refusal keeps exact revision and capacity facts inline instead of allocating on refusal"
)]

pub use jig_domain_core_vocabulary::runs::delegation::*;

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::ops::{Refused, Why};
use jig_domain_tasks as tasks;
use skein_lib::{List, Queue, Wall};

use crate::{CallKey, CallPart, Core, Limits, settings::binding, translate};

impl Core {
    pub(crate) fn delegate_executors(
        &self,
        limits: &Limits,
        task: u64,
        batch: &[Delegate],
        checked: Option<&[tasks::Executor]>,
    ) -> Result<Box<[tasks::Executor]>, tasks::Refusal> {
        let size = u32::try_from(batch.len()).unwrap_or(u32::MAX);
        if size > limits.tasks.batch {
            return Err(tasks::Refusal::Batch);
        }
        if size == 0 {
            return Ok(Box::new([]));
        }
        let project = self.tasks.task(task).ok_or(tasks::Refusal::Unknown)?.project;
        let mut executors = List::with_capacity(size);
        for (at, member) in batch.iter().enumerate() {
            let Ok(bound) = self.bind_recipe_member(
                limits,
                project,
                member.executor,
                member.charter_scope,
                member.charter.as_ref(),
                Some(task),
                member.recipe.as_deref(),
                member.recipes.as_deref(),
            ) else {
                return Err(tasks::Refusal::Executor);
            };
            let executor = binding::executor(member.executor, bound.as_ref());
            if let Some(checked) = checked
                && checked.get(at) != Some(&executor)
            {
                return Err(tasks::Refusal::Executor);
            }
            executors.push(executor).expect("one executor per delegate");
        }
        Ok(executors.into_boxed())
    }

    /// Admit one procedure's delegated batch against its current task authority.
    pub fn procedure_batch_admit(
        &self,
        limits: &Limits,
        task: u64,
        batch: &[Delegate],
        decision: Wall,
    ) -> Result<(), Refused> {
        let executors = match self.delegate_executors(limits, task, batch, None) {
            Ok(executors) => executors,
            Err(why) => return Err(Refused { at: None, why: crate::routing::effect::procedure::problem(task, why) }),
        };
        match self.procedure_batch_admit_bound(&limits.tasks, task, batch, &executors, decision) {
            Ok(()) => Ok(()),
            Err(why) => Err(Refused { at: None, why }),
        }
    }

    pub(crate) fn procedure_batch_admit_bound(
        &self,
        limits: &tasks::Limits,
        task: u64,
        batch: &[Delegate],
        executors: &[tasks::Executor],
        decision: Wall,
    ) -> Result<(), Why> {
        let Some(context) = self.tasks.delegation(task) else {
            return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch));
        };
        if batch.is_empty() {
            return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch));
        }
        let mut asked = List::with_capacity(limits.batch);
        for (member, &effective) in batch.iter().zip(executors) {
            if let Some(closer) = missing_closer(member.flags, &member.authority) {
                return Err(Why::Denied {
                    answer: authority::Answer::Refuse,
                    findings: Box::new([authority::Finding::Executor {
                        source: authority::Source::Task,
                        executor: Some(tasks::AuthorityExecutor::Procedure(closer.code)),
                    }]),
                });
            }
            if let tasks::Executor::Person(tasks::PersonAddress::Person(person)) = member.executor
                && self.people.identity(person).is_none()
            {
                return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Unknown));
            }
            if !member.spec.inputs.is_empty() {
                return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch));
            }
            let Some(executor) = self.delegation_executor(context.project, effective) else {
                return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch));
            };
            let Some(symbolic) = symbolic_grants(&member.symbolic_grants, self.authority.limits().grants) else {
                return Err(crate::routing::effect::procedure::problem(task, tasks::Refusal::Batch));
            };
            asked
                .push(authority::Delegate {
                    executor,
                    authority: crate::admission::deadlines::authority(&member.authority, member.deadline, decision),
                    symbolic,
                })
                .expect("bounded procedure batch");
        }
        let mut findings = Queue::uncapped();
        let checked = self.connector_batch_admit(
            context.project,
            &context.authority,
            context.numbers,
            context.tasks_left,
            asked.into_boxed(),
            &mut findings,
        );
        if checked.answer == authority::Answer::Allow {
            return Ok(());
        }
        let mut reasons = List::with_capacity(findings.len());
        for _ in 0..findings.len() {
            reasons.push(findings.pop().expect("finding count")).expect("finding bound");
        }
        Err(Why::Denied { answer: checked.answer, findings: reasons.into_boxed() })
    }
    /// A delegate's models are its creator's, as a batch names none; a procedure's delegates take
    /// those it keeps, though it names none itself (domain/authority.md, sections 3 and 5).
    pub(crate) fn take_models(&self, task: u64, batch: &mut [Delegate]) {
        let models = self.kept_models(task);
        for member in batch {
            member.authority.models = models;
        }
    }
    /// A delegate naming no deadline ends with its creator's: its
    /// deadline is never later (domain/authority.md, 5, and domain/authority-budgets.md, 1).
    pub(crate) fn take_deadline(&self, task: u64, batch: &mut [Delegate]) {
        let Some(context) = self.tasks.delegation(task) else { return };
        for member in batch {
            if member.deadline == tasks::Deadline::Named && member.authority.budget.deadline.is_none() {
                member.authority.budget.deadline = context.authority.budget.deadline;
            }
        }
    }
    /// Check a named task delegation at `decision`, before any retained
    /// input load or connector handoff.
    pub fn delegate_preflight(
        &self,
        limits: &Limits,
        key: CallKey,
        batch: &[Delegate],
        decision: Wall,
    ) -> Result<Box<[tasks::Executor]>, Box<CallPart>> {
        self.delegate_preflight_named(limits, key, batch, decision, &mut Queue::uncapped())
    }

    pub(crate) fn delegate_preflight_named(
        &self,
        limits: &Limits,
        key: CallKey,
        batch: &[Delegate],
        decision: Wall,
        executors_refused: &mut Queue<authority::ExecutorFinding>,
    ) -> Result<Box<[tasks::Executor]>, Box<CallPart>> {
        if !self.current_proof(key.task, key.attempt) {
            return Err(Box::new(delegate_refused(Some(key.task), tasks::Refusal::State)));
        }
        let executors = match self.delegate_executors(limits, key.task, batch, None) {
            Ok(executors) => executors,
            Err(why) => return Err(Box::new(delegate_refused(None, why))),
        };
        self.delegate_check_recipes(&limits.tasks, key.task, batch, &executors)?;
        self.delegate_preflight_bound(&limits.tasks, key, batch, &executors, decision, executors_refused)?;
        Ok(executors)
    }

    /// Reuse the tasks check before any unprivileged creation reaches authority.
    pub(crate) fn delegate_check_recipes(
        &self,
        limits: &tasks::Limits,
        task: u64,
        batch: &[Delegate],
        checked: &[tasks::Executor],
    ) -> Result<(), Box<CallPart>> {
        if !asks_for_recipe(batch) && self.tasks.work(task).is_none() {
            return Ok(());
        }
        let mut shapes = List::with_capacity(limits.batch);
        for (member, effective) in batch.iter().zip(checked) {
            let number = u64::from(shapes.len()).saturating_add(1);
            shapes
                .push(tasks::New {
                    recipe: member.recipe.clone(),
                    recipes: member.recipes.clone(),
                    symbols: self.tasks.recipe_symbols(task, member),
                    number,
                    project: 0,
                    executor: member.executor,
                    charter: member.charter.clone(),
                    cadence: None,
                    charter_scope: member.charter_scope,
                    spec: tasks::Spec {
                        asks: false,
                        job: None,
                        words: Box::new([]),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    },
                    contract: member.contract.clone(),
                    authority: member.authority.clone(),
                    deadline: member.deadline,
                    numbers: tasks::Numbers {
                        budget: member.authority.budget.spend,
                        spent: 0,
                        spent_below: 0,
                        reserved: 0,
                    },
                    funder: tasks::Funder::Task(task),
                    dependencies: Box::new([]),
                    holdings: Box::new([]),
                    wake: member.wake.unwrap_or(crate::admission::amendments::default_wake(self, effective)),
                    wake_mark: member.wake_mark,
                    recurring: None,
                    tracked: member.tracked,
                    label: member.label,
                    flags: member.flags,
                    llm: member.llm.clone(),
                })
                .expect("checked batch count");
        }
        match self.tasks.check_recipes(
            limits,
            tasks::Party::Task(task),
            tasks::RecipeOrigin::Delegate,
            shapes.as_slice(),
            None,
        ) {
            Ok(()) => {
                for member in shapes.as_slice() {
                    for symbol in &member.symbols {
                        if !self.config.resource_recipients().contains(&symbol.connector) {
                            return Err(Box::new(delegate_refused(None, tasks::Refusal::HoldKind)));
                        }
                    }
                }
                Ok(())
            }
            Err(mut problem) => {
                problem.task = None;
                Err(Box::new(CallPart::DelegationRefused(problem)))
            }
        }
    }

    pub(crate) fn delegate_preflight_bound(
        &self,
        limits: &tasks::Limits,
        key: CallKey,
        batch: &[Delegate],
        executors: &[tasks::Executor],
        decision: Wall,
        executors_refused: &mut Queue<authority::ExecutorFinding>,
    ) -> Result<(), Box<CallPart>> {
        let Some(context) = self.tasks.delegation(key.task) else {
            return Err(Box::new(delegate_refused(Some(key.task), tasks::Refusal::Unknown)));
        };
        if batch.is_empty() || batch.len() > skein_lib::length::usize_of(limits.batch) {
            return Err(Box::new(delegate_refused(None, tasks::Refusal::Batch)));
        }
        let mut asked = List::with_capacity(limits.batch);
        for (at, (member, &effective)) in batch.iter().zip(executors).enumerate() {
            if let Some(closer) = missing_closer(member.flags, &member.authority) {
                executors_refused.push(authority::ExecutorFinding {
                    member: u32::try_from(at).expect("bounded delegation batch"),
                    executor: authority::Executor::Procedure(closer.code),
                    source: authority::Source::Task,
                });
                return Err(Box::new(CallPart::DelegationDenied {
                    answer: authority::Answer::Refuse,
                    findings: Box::new([authority::Finding::Executor {
                        source: authority::Source::Task,
                        executor: Some(tasks::AuthorityExecutor::Procedure(closer.code)),
                    }]),
                }));
            }
            match member.executor {
                tasks::Executor::Job { .. } => return Err(Box::new(delegate_refused(None, tasks::Refusal::Executor))),
                tasks::Executor::Agent { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => {}
            }
            if let tasks::Executor::Person(tasks::PersonAddress::Person(person)) = member.executor
                && self.people.identity(person).is_none()
            {
                return Err(Box::new(delegate_refused(None, tasks::Refusal::Unknown)));
            }
            if let Err(why) = super::account_preference::executor(member.executor, member.llm.as_ref()) {
                return Err(Box::new(delegate_refused(None, why)));
            }
            if let Some(choice) = &member.llm
                && choice.account.is_some()
            {
                let Some(payer) = self.tasks.payer(key.task) else {
                    return Err(Box::new(delegate_refused(Some(key.task), tasks::Refusal::Funding)));
                };
                if let Err(why) = self.account_preference(Some(choice), payer, context.project, None) {
                    return Err(Box::new(delegate_refused(None, why)));
                }
            }
            let Some(executor) = self.delegation_executor(context.project, effective) else {
                return Err(Box::new(delegate_refused(None, tasks::Refusal::Executor)));
            };
            let Some(symbolic) = symbolic_grants(&member.symbolic_grants, self.authority.limits().grants) else {
                return Err(Box::new(delegate_refused(None, tasks::Refusal::AuthorityShape)));
            };
            let mut authority = crate::admission::deadlines::authority(&member.authority, member.deadline, decision);
            if member.deadline == tasks::Deadline::Named && authority.budget.deadline.is_none() {
                authority.budget.deadline = context.authority.budget.deadline;
            }
            asked.push(authority::Delegate { executor, authority, symbolic }).expect("bounded delegation request");
        }
        let mut findings = Queue::uncapped();
        let checked = self.check_named_delegation(
            &context,
            &context.authority,
            asked.into_boxed(),
            &mut findings,
            executors_refused,
        );
        if checked.answer != authority::Answer::Allow {
            return Err(Box::new(CallPart::DelegationDenied {
                answer: checked.answer,
                findings: findings.into_boxed(),
            }));
        }
        Ok(())
    }

    pub(crate) fn check_named_delegation(
        &self,
        context: &tasks::DelegationContext,
        stored_authority: &tasks::Authority,
        members: Box<[authority::Delegate]>,
        findings: &mut Queue<authority::Finding>,
        executors: &mut Queue<authority::ExecutorFinding>,
    ) -> authority::Checked {
        let ask = authority::BatchAsk {
            project: context.project,
            creator: translate::tasks_authority(stored_authority),
            numbers: translate::authority_numbers(context.numbers),
            tasks_left: context.tasks_left,
            tasks: members,
        };
        authority::check_named_batch(&self.authority, &ask, findings, executors)
    }

    /// Name each retained input once before starting bounded result loads.
    pub(crate) fn delegate_inputs(
        &self,
        limits: &tasks::Limits,
        key: CallKey,
        batch: &[Delegate],
    ) -> Result<(u32, Box<[u64]>), Box<CallPart>> {
        let Some(context) = self.tasks.delegation(key.task) else {
            return Err(Box::new(delegate_refused(Some(key.task), tasks::Refusal::Unknown)));
        };
        let capacity =
            batch.len().checked_mul(skein_lib::length::usize_of(limits.inputs)).expect("bounded batch input count");
        let mut ids = List::with_capacity(u32::try_from(capacity).expect("bounded input IDs"));
        for member in batch {
            if member.spec.inputs.len() > skein_lib::length::usize_of(limits.inputs) {
                return Err(Box::new(delegate_refused(None, tasks::Refusal::Inputs)));
            }
            for &input in &member.spec.inputs {
                let mut known = false;
                for &id in &ids {
                    if id == input {
                        known = true;
                    }
                }
                if !known {
                    ids.push(input).expect("bounded input ID count");
                }
            }
        }
        Ok((context.project, ids.into_boxed()))
    }

    /// Resolve a proposed executor against the current party roles.
    #[must_use]
    pub fn delegation_executor(&self, project: u32, executor: tasks::Executor) -> Option<authority::Executor> {
        match executor {
            tasks::Executor::Job { kind } => Some(authority::Executor::Job(kind)),
            tasks::Executor::Agent { charter } => Some(authority::Executor::Charter(charter)),
            tasks::Executor::Procedure { code, .. } => Some(authority::Executor::Procedure(code)),
            tasks::Executor::Person(tasks::PersonAddress::Role(role)) => Some(authority::Executor::Role(role)),
            tasks::Executor::Person(tasks::PersonAddress::Person(person)) => {
                let holding = self.people.role(person, project)?;
                Some(authority::Executor::Role(holding.number()))
            }
        }
    }
}

/// A closer is a procedure the task's own delegation must name (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
pub(crate) fn missing_closer(flags: tasks::Flags, authority: &tasks::Authority) -> Option<tasks::Closer> {
    match flags.ended_by {
        tasks::EndedBy::Result | tasks::EndedBy::Requester | tasks::EndedBy::Standing => None,
        tasks::EndedBy::Closer(closer) => {
            if authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Procedure(closer.code)) {
                None
            } else {
                Some(closer)
            }
        }
    }
}

fn delegate_refused(task: Option<u64>, why: tasks::Refusal) -> CallPart {
    CallPart::DelegationRefused(tasks::Problem {
        task,
        why,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    })
}

/// Translate open grant patterns for a delegate whose number is not yet fixed.
#[must_use]
pub fn symbolic_grants(grants: &[tasks::Grant], limit: u32) -> Option<Box<[authority::Grant]>> {
    let mut result = List::with_capacity(limit);
    for grant in grants {
        let last = match &grant.pattern.last {
            tasks::Last::Open(prefix) => authority::Last::Open(prefix.clone()),
            tasks::Last::Exact(_) => return None,
        };
        result
            .push(authority::Grant {
                connector: grant.connector,
                kind: grant.kind,
                pattern: authority::Pattern { segments: grant.pattern.segments.clone(), last },
            })
            .ok()?;
    }
    Some(result.into_boxed())
}

/// Narrow a delegate's symbolic grants with its newly assigned task number.
#[must_use]
pub fn resolved_delegate_authority(
    base: &tasks::Authority,
    symbolic: &[tasks::Grant],
    task: u64,
    limits: &authority::Limits,
) -> Option<tasks::Authority> {
    let symbols = symbolic_grants(symbolic, limits.grants)?;
    let resolved = authority::resolve_task_grants(&symbols, task, limits)?;
    let mut authority = translate::tasks_authority(base);
    let mut grants = List::with_capacity(limits.grants);
    for grant in &authority.grants {
        grants.push(grant.clone()).ok()?;
    }
    for grant in resolved {
        grants.push(grant).ok()?;
    }
    authority.grants = grants.into_boxed();
    Some(translate::task_authority(&authority))
}

/// One delegation waiting for the task child's durable creation reply.
pub type Delegating = (CallKey, Box<[tasks::Stub]>, Option<jig_domain_people::Given>, Box<[tasks::Executor]>);

/// A procedure's job takes its application's bounds and may name a current worker
/// (jig/docs/design/domain/engine/executors.md, 5; domain/engine/fleet.md, 2).
pub(crate) fn job_member(
    jobs: &[jig_domain_link::JobBound],
    current: &crate::settings::Current,
    member: &mut Delegate,
) -> Result<(), tasks::Refusal> {
    let tasks::Executor::Job { kind } = member.executor else { return Ok(()) };
    let mut declared = None;
    for bound in jobs {
        if bound.kind.0 == kind {
            declared = Some(bound);
            break;
        }
    }
    let bound = declared.ok_or(tasks::Refusal::Executor)?;
    let spec = member.spec.job.as_ref().ok_or(tasks::Refusal::Spec)?;
    if spec.bytes.len() > skein_lib::length::usize_of(bound.spec) || spec.deadline > bound.deadline {
        return Err(tasks::Refusal::Spec);
    }
    check_job_worker(current, spec.worker)?;
    if member.llm.is_some() {
        return Err(tasks::Refusal::Executor);
    }
    // Placement keeps the kind's declaration. The tasks child checks the separate result contract.
    if let tasks::Contract::Job { .. } = member.contract {
        return Ok(());
    }
    member.contract = tasks::Contract::Job { bytes: bound.result };
    Ok(())
}

pub(crate) fn check_job_worker(current: &crate::settings::Current, worker: Option<u32>) -> Result<(), tasks::Refusal> {
    let Some(number) = worker else { return Ok(()) };
    let setting = current.value(crate::settings::Setting::Worker(number));
    let Some(worker) = crate::settings::workers::worker(setting) else { return Err(tasks::Refusal::Spec) };
    if worker.withdrawn {
        return Err(tasks::Refusal::Spec);
    }
    Ok(())
}

fn asks_for_recipe(batch: &[Delegate]) -> bool {
    for member in batch {
        if member.recipe.is_some() || member.recipes.is_some() {
            return true;
        }
    }
    false
}
