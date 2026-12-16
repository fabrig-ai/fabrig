//! Translate a change procedure's child task and job requests (temper/docs/design/domain/root-translation.md, 1).
use crate::{CHANGE_CODE, change_plan::Inputs};
use alloc::boxed::Box;
use forge::change_words::{
    CONTEXT_OPENING, REVIEW_BASE_PARAMETER, change_context, delegate_words, parameter_word_room, repair_flake,
    repair_no_test,
};
use forge::routing::{child_authority, gate_executor};
use jig_domain_contract::settings::Budgets;
use jig_domain_core::Delegate;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, commit_text};
use temper_engine_domain_forge_change as forge_change;

#[derive(Clone, Copy, Debug)]
pub struct JobRoom {
    pub spec: u32,
    pub result: u32,
    pub deadline: skein_lib::Duration,
}

impl Inputs<'_> {
    /// jig owns both the descendant ledger and remaining spend; take a fresh snapshot.
    #[must_use]
    pub fn change_authority_lack(&self, task: u64) -> Option<forge_change::AuthorityHold> {
        use forge_change::{AuthorityHold, AuthorityLack};
        let context = self.core.tasks.delegation(task)?;
        let (lack, had) = if context.tasks_left == 0 {
            (AuthorityLack::Tasks, u64::from(context.authority.delegation.tasks))
        } else if context.authority.delegation.depth == 0 {
            (AuthorityLack::Depth, 0)
        } else {
            let available = context
                .numbers
                .budget
                .saturating_sub(context.numbers.spent)
                .saturating_sub(context.numbers.spent_below)
                .saturating_sub(context.numbers.reserved);
            if self.core.counters.deployment().budgets == Budgets::Off
                || available > self.core.authority.rules().minimum_run_spend
            {
                return None;
            }
            (AuthorityLack::Spend, available)
        };
        Some(AuthorityHold { recovery: self.change_recovery(task)?, lack, had, released: false })
    }

    fn change_recovery(&self, task: u64) -> Option<forge_change::AuthorityRecovery> {
        let row = self.core.tasks.task(task)?;
        Some(forge_change::AuthorityRecovery {
            task,
            spec: row.revisions.spec,
            hold: row.revisions.hold.checked_add(1)?,
            // made includes the change itself; that count admits one more descendant.
            tasks: u64::from(row.made),
        })
    }

    #[must_use]
    pub fn change_spend(&self, task: u64) -> Option<forge_change::DelegateSpend> {
        let context = self.core.tasks.delegation(task)?;
        let row = self.forge.change(task)?;
        let left = context
            .numbers
            .budget
            .saturating_sub(context.numbers.spent)
            .saturating_sub(context.numbers.spent_below)
            .saturating_sub(context.numbers.reserved);
        Some(forge_change::DelegateSpend {
            recovery: self.change_recovery(task)?,
            left,
            coding: jig_domain_core::reserve_floor(&self.core.charter(row.producing_charter)?.policy)
                .unwrap_or(u64::MAX),
            review: jig_domain_core::reserve_floor(&self.core.charter(row.review_charter)?.policy).unwrap_or(u64::MAX),
        })
    }

    #[expect(clippy::too_many_lines, reason = "each change delegate keeps its executor, spec and contract together")]
    #[must_use]
    pub fn change_delegate(
        &self,
        row: &forge::ChangeRow,
        kind: forge_change::Delegate,
        catch_up_head: Option<skein_forge::api::Commit>,
        questions: &forge_change::Questions,
        job: Option<JobRoom>,
    ) -> Option<Delegate> {
        let task = row.task;
        let context = self.core.tasks.delegation(task)?;
        if kind == forge_change::Delegate::Produce
            && let Some(encoded) = self.forge.written_parameter(task)
        {
            return write_delegate(encoded, job?, &context);
        }
        if kind == forge_change::Delegate::Finish {
            let bound = job?;
            let (hook, push) = match &row.copy_update {
                Some(update) => (update.hook, true),
                None => (true, false),
            };
            return Some(hook_delegate(
                forge::FINISH_KIND,
                forge::jobs::finish(bound.spec, bound.result, hook, push)?,
                bound.result,
                skein_lib::Duration::from_secs(u64::from(self.forge_limits.hook_ceiling_seconds())),
                close_authority(&context),
            ));
        }
        let mut authority = if kind == forge_change::Delegate::Close {
            close_authority(&context)
        } else {
            child_authority(&context, self.core.counters.deployment().budgets)?
        };
        // domain/agent/agents.md: only producing, repairs and resolutions may ask.
        authority.tools.0 &= !self.core.settings.configured().tools.settings;
        let asking = match kind {
            forge_change::Delegate::Produce
            | forge_change::Delegate::Repair(_)
            | forge_change::Delegate::Resolve { .. } => row.questions.route != forge_change::Route::None,
            forge_change::Delegate::Gate { .. }
            | forge_change::Delegate::Merge { .. }
            | forge_change::Delegate::Close
            | forge_change::Delegate::Head { .. }
            | forge_change::Delegate::Land { .. }
            | forge_change::Delegate::Finish => false,
        };
        if !asking {
            authority.tools.0 &= !self.core.settings.configured().tools.message.0;
        }
        if let forge_change::Delegate::Merge { base, from } = kind {
            let bound = job?;
            let repository = self.forge.repository(row.repository)?;
            let head = from.or(catch_up_head)?;
            return Some(hook_delegate(
                forge::MERGE_KIND,
                forge::jobs::merge(&repository.name, &head, &base, bound.spec)?,
                bound.result,
                skein_lib::Duration::from_secs(u64::from(self.forge_limits.hook_ceiling_seconds())),
                authority,
            ));
        }
        if kind == forge_change::Delegate::Close {
            let bound = job?;
            let repository = self.forge.repository(row.repository)?;
            return Some(hook_delegate(
                forge::CLOSE_KIND,
                forge::jobs::close(&repository.name, row.close.as_deref()?, bound.spec)?,
                bound.result,
                skein_lib::Duration::from_secs(u64::from(self.forge_limits.hook_ceiling_seconds())),
                authority,
            ));
        }
        if let forge_change::Delegate::Head { .. } = kind {
            let bound = job?;
            return Some(hook_delegate(
                forge::HEAD_KIND,
                forge::jobs::head(row.goal?, &row.source_head?, &row.prepared_base?, bound.spec)?,
                bound.result,
                bound.deadline,
                authority,
            ));
        }
        let mut parameters = List::with_capacity(self.task_limits.parameters);
        parameters
            .push(tasks::Parameter::Resource {
                name: 1,
                connector: self.connector,
                resource: forge::tag(row.repository.forge, row.repository.repository),
            })
            .ok()?;
        let (base, branch) = if let forge_change::Delegate::Gate { .. } = kind
            && let forge_change::State::Judging { target, .. } = &row.change.state
        {
            (target.base.clone(), target.branch.clone())
        } else {
            let branch = match kind {
                forge_change::Delegate::Repair(_) | forge_change::Delegate::Resolve { .. } => row.writing_branch(),
                forge_change::Delegate::Produce
                | forge_change::Delegate::Gate { .. }
                | forge_change::Delegate::Merge { .. }
                | forge_change::Delegate::Close
                | forge_change::Delegate::Head { .. }
                | forge_change::Delegate::Land { .. }
                | forge_change::Delegate::Finish => &row.branch,
            };
            (row.base.clone(), branch.into())
        };
        parameters.push(tasks::Parameter::Bytes { name: 2, value: base }).ok()?;
        parameters.push(tasks::Parameter::Bytes { name: 3, value: branch }).ok()?;
        let failure = match &kind {
            forge_change::Delegate::Repair(why) => self.forge.landing_failure(task, why),
            forge_change::Delegate::Produce
            | forge_change::Delegate::Close
            | forge_change::Delegate::Head { .. }
            | forge_change::Delegate::Land { .. }
            | forge_change::Delegate::Finish
            | forge_change::Delegate::Gate { .. }
            | forge_change::Delegate::Resolve { .. }
            | forge_change::Delegate::Merge { .. } => None,
        };
        let choices: Box<[tasks::Verdict]> = if let forge_change::Delegate::Repair(why) = &kind
            && repair_flake(why, failure.as_ref())
        {
            Box::from([tasks::Verdict {
                code: forge::REPAIR_FLAKE,
                words: self.task_limits.result_bytes,
                followups: 0,
                fields: Box::new([]),
            }])
        } else if let forge_change::Delegate::Repair(why) = &kind
            && repair_no_test(why, failure.as_ref())
        {
            Box::from([tasks::Verdict {
                code: forge::REPAIR_NO_TEST,
                words: self.task_limits.result_bytes,
                followups: 0,
                fields: Box::new([]),
            }])
        } else {
            Box::new([])
        };
        let change_contract = tasks::Contract::Change {
            connector: self.connector,
            kind: 2,
            words: self.task_limits.result_bytes,
            choices,
        };
        let (executor, contract, llm, charter_scope) = match kind {
            forge_change::Delegate::Merge { .. }
            | forge_change::Delegate::Close
            | forge_change::Delegate::Head { .. }
            | forge_change::Delegate::Land { .. }
            | forge_change::Delegate::Finish => {
                return None;
            }
            forge_change::Delegate::Produce | forge_change::Delegate::Repair(_) => (
                tasks::Executor::Agent { charter: row.producing_charter },
                change_contract,
                row.producing_llm.clone(),
                tasks::CharterScope::Project,
            ),
            forge_change::Delegate::Resolve { base } => {
                parameters.push(tasks::Parameter::Bytes { name: 6, value: commit_text(&base) }).ok()?;
                (
                    tasks::Executor::Agent { charter: row.producing_charter },
                    change_contract,
                    row.producing_llm.clone(),
                    tasks::CharterScope::Project,
                )
            }
            forge_change::Delegate::Gate { number, head } => {
                parameters.push(tasks::Parameter::Number { name: 7, value: number }).ok()?;
                parameters.push(tasks::Parameter::Bytes { name: 8, value: commit_text(&head) }).ok()?;
                if let Some(base) = self.forge.review_base(row, head) {
                    parameters
                        .push(tasks::Parameter::Bytes { name: REVIEW_BASE_PARAMETER, value: commit_text(&base) })
                        .ok()?;
                }
                let mut found = None;
                for gate in &row.change.gates {
                    if gate.number == number {
                        found = Some(*gate);
                    }
                }
                let gate = found?;
                self.gate_authority(&mut authority, gate.kind)?;
                (
                    gate_executor(row, gate.kind),
                    tasks::Contract::Verdict {
                        choices: Box::new([
                            tasks::Verdict {
                                code: 1,
                                words: self.task_limits.result_bytes,
                                followups: 0,
                                fields: Box::new([]),
                            },
                            tasks::Verdict {
                                code: CHANGE_CODE,
                                words: self.task_limits.result_bytes,
                                followups: 0,
                                fields: Box::new([]),
                            },
                        ]),
                    },
                    match gate.kind {
                        forge_change::GateKind::Agent => review_llm(row, number).cloned(),
                        forge_change::GateKind::Check => row.producing_llm.clone(),
                        forge_change::GateKind::Follow => unreachable!("the forge dispatches a follow check"),
                        forge_change::GateKind::Person => None,
                    },
                    if gate.kind == forge_change::GateKind::Agent {
                        tasks::CharterScope::Deployment
                    } else {
                        tasks::CharterScope::Project
                    },
                )
            }
        };
        let (executor, charter_scope, charter) =
            match temper_engine_domain_ways::work::change::delegate(row, kind.clone()) {
                Some((executor, scope, reference)) => (executor, scope, reference),
                None => (executor, charter_scope, None),
            };
        let change = self.core.tasks.task(task)?;
        let words = delegate_words(
            row,
            &kind,
            (change.revisions.spec, &change.spec.words, change.requester),
            questions,
            failure.as_ref(),
            (parameters.as_slice(), self.task_limits.spec_bytes),
            self.forge.review_touched(row),
        )?;
        Some(Delegate {
            wake_mark: false,
            charter,
            recipe: None,
            recipes: None,
            charter_scope,
            deadline: tasks::Deadline::Named,
            tracked: None,
            label: 0,
            flags: tasks::Flags::PLAIN,
            budget: people::Budget::Named,
            executor,
            spec: tasks::Spec {
                job: None,
                asks: false,
                words,
                parameters: parameters.into_boxed(),
                inputs: Box::new([]),
            },
            contract,
            authority,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: Some(tasks::WakePolicy::DEFAULT),
            llm,
        })
    }

    /// The producer's brief: the change's words, then its scope, if the spec's
    /// bound has room for both beside its branches; the words alone otherwise.
    /// domain/agent/agents.md: a review holds only the run's existing reads.
    fn gate_authority(&self, authority: &mut tasks::Authority, kind: forge_change::GateKind) -> Option<()> {
        if kind != forge_change::GateKind::Agent {
            return Some(());
        }
        authority.tools.0 &= self.core.settings.configured().tools.read.0;
        let mut grants = List::with_capacity(self.task_limits.authority_grants);
        for grant in &authority.grants {
            if grant.connector == self.connector && forge::READ_KINDS.contains(&grant.kind) {
                grants.push(grant.clone()).ok()?;
            }
        }
        authority.grants = grants.into_boxed();
        Some(())
    }
}

/// The written producer is a commandless job, with no charter or model spend.
#[must_use]
pub fn write_delegate(encoded: &[u8], bound: JobRoom, context: &tasks::DelegationContext) -> Option<Delegate> {
    let request = temper_protocol_worker_wire::decode_written_parameter(encoded)?;
    Some(hook_delegate(
        forge::WRITE_KIND,
        forge::jobs::write(request, bound.spec)?,
        bound.result,
        bound.deadline,
        close_authority(context),
    ))
}

fn hook_delegate(
    kind: u32,
    spec: Box<[u8]>,
    result: u32,
    deadline: skein_lib::Duration,
    authority: tasks::Authority,
) -> Delegate {
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Job { kind },
        spec: tasks::Spec {
            job: Some(Box::new(tasks::JobSpec { bytes: spec, deadline, worker: None })),
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Job { bytes: result },
        authority,
        deadline: tasks::Deadline::Named,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        llm: None,
    }
}

// A close job uses no model and reserves none of its change's spend
// (temper/docs/design/domain/forge/change/repairs.md).
#[must_use]
pub fn close_authority(context: &tasks::DelegationContext) -> tasks::Authority {
    let mut authority = context.authority.clone();
    authority.budget.spend = 0;
    authority.delegation.kinds = Box::new([]);
    authority.delegation.tasks = 0;
    authority.delegation.depth = 0;
    authority
}

#[must_use]
pub fn review_llm(row: &forge::ChangeRow, number: u64) -> Option<&tasks::LlmChoice> {
    if let Some(choice) = &row.review_llm {
        return Some(choice);
    }
    // A shared review has the floor's number, not a way gate's number.
    row.way_policy.as_ref()?.gate(number)?.llm.as_ref()
}

#[must_use]
pub fn before_context(words: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(words, CONTEXT_OPENING).unwrap_or(words.len());
    words.get(..end).expect("context starts within words")
}

/// questions.md, 1: a live repair or resolution keeps its opening and refreshes its context.
#[must_use]
pub fn amended_context_words(
    task: u64,
    change: &tasks::TaskRecord,
    spec: &tasks::Spec,
    questions: &forge_change::Questions,
    bound: u32,
) -> Option<Box<[u8]>> {
    let kept = before_context(&spec.words);
    let room = usize::try_from(parameter_word_room(&spec.parameters, bound)).ok()?.checked_sub(kept.len())?;
    let block = change_context(task, change.revisions.spec, &change.spec.words, questions, false, room)?;
    Some(skein_lib::bytes::concat(&[kept, &block]))
}
