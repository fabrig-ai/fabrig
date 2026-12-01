//! A goal's mechanical close, landing and report (temper/docs/design/domain/forge/branches-closer.md, 1).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{Box, Decision, Domain, Env, Limits, List, ProcedureStep, StepEnd, Work, append, forge, tasks};
use jig_domain_contract::ops::{Op, Why};
use jig_domain_contract::{Up, procedures, resources};
use temper_engine_domain_forge_closer as c;
use temper_engine_domain_views::closer::{self as view, landing_words, prepared_words, report_hold_words};
mod catch_up;
pub(crate) mod goal_report;
mod relay;
#[derive(Hash, Debug)]
pub(crate) struct Pending {
    relay: c::relay::Relay,
    asked: bool,
    more: bool,
    replacement: Option<Replacement>,
}

#[derive(Hash, Debug)]
struct Replacement {
    change: u64,
    landed: Box<[u64]>,
}

pub(crate) fn resume_closer_step(domain: &mut Domain, env: &Env<Limits>, journal: &mut Decision, task: u64) {
    if let Some(context) = domain.forge.procedure_context(task).cloned() {
        start_closer_step(domain, env, journal, &context);
    }
}

fn hold_relay_stall(domain: &mut Domain, task: u64) -> bool {
    if !domain.forge.closer_relay_stalled(task) {
        return false;
    }
    let words = domain.forge.closer_stall_words(task).expect("expired relay has an account");
    let words = forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"...");
    let source = super::holds::source(domain, None, words);
    // A timer hold does not take an offered inbox or send a held answer.
    super::super::forge_up(
        domain,
        Up::Resources(resources::Up::Hold {
            task,
            fence: None,
            why: tasks::Hold::Procedure,
            source: Some(Box::new(source)),
        }),
    );
    true
}

#[expect(clippy::too_many_lines, reason = "the procedure gathers its goal and submits one exhaustive step decision")]
pub(crate) fn start_closer_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    journal: &mut Decision,
    context: &tasks::RunContext,
) {
    if domain.engine_settling {
        return;
    }
    let task = context.task;
    let Some((_, _, procedure_step)) = domain.forge.offered_step(task) else { return };
    if hold_relay_stall(domain, task) {
        return;
    }
    let goal = match context.requester {
        tasks::Party::Task(goal) => goal,
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
            super::holds::hold(domain, task, b"the goal closer requires its goal as requester");
            return;
        }
    };
    let Some(goal_record) = context.lineage.first() else { return };
    let bound = match goal_record.contract {
        tasks::Contract::Report { words } => words,
        tasks::Contract::Job { .. }
        | tasks::Contract::Approval { .. }
        | tasks::Contract::Verdict { .. }
        | tasks::Contract::Change { .. } => {
            super::holds::hold(domain, task, b"the goal closer requires its goal's report contract");
            return;
        }
    };
    let Some(repository) = domain.forge.home(context.project).cloned() else {
        super::holds::hold(domain, task, b"the goal closer requires the project's adopted home");
        return;
    };
    domain.forge.bind_closer_project(task, context.project);
    let mut row = domain.forge.closer(task).cloned().unwrap_or(forge::CloserRow {
        task,
        goal,
        closer: c::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        relay: c::relay::Relay::new(),
        done: false,
    });
    row.done = false;
    // Its admission answer owns the pending change. A wake before that answer
    // must not delegate the same close or landing step again.
    if domain.closer_steps.get(&(task, procedure_step)).is_some() {
        return;
    }
    if row.making.is_some() {
        submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), None);
        return;
    }
    if let Some(words) = domain.forge.closer_stall_words(task) {
        let words = forge::text::fit(words, skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), b"...");
        let decision = ProcedureStep::new(StepEnd::HoldFrom {
            why: tasks::Hold::Procedure,
            source: Box::new(super::holds::source(domain, None, words)),
        });
        submit(domain, env, row, decision, None);
        return;
    }
    let branch = match goal_branch(domain, env, goal, context.root, &repository) {
        Some((branch, name)) => {
            if domain.forge.goal_branch_waiting(&name) {
                let wait = if view::live_closer_delegate(&domain.forge, &row) {
                    forge::CloserPark::DelegateOrHeld
                } else {
                    forge::CloserPark::Making(name)
                };
                submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), Some(wait));
                return;
            }
            Some(branch)
        }
        None => None,
    };
    let Some(goal_context) = &context.goal else { return };
    let goal_words = goal_context.words.clone();
    let landing_check = match domain.forge.closer_checked(task, procedure_step) {
        Some(Ok(landing)) => Some(landing.clone()),
        Some(Err(_)) => {
            submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), None);
            return;
        }
        None => None,
    };
    let dependencies = context.dependencies.len();
    let at = goal_report::At { step: procedure_step, dependencies };
    let observation = if tasks::gathering::executor(goal_record.executor) {
        c::ReportRead::Read(c::ReportFields::empty())
    } else {
        let Some(observation) = goal_report::observed(domain, env, task, at) else { return };
        observation
    };
    let facts = view::facts(
        context,
        &domain.forge,
        &row,
        branch.as_deref(),
        landing_check,
        observation,
        view::Options {
            close_job: domain.config.close_kind.is_some(),
            merge_job: domain.config.merge_kind.is_some(),
            default_attempts: crate::LANDING_ATTEMPTS,
        },
    );
    let stepped = c::step(&row.closer, &facts);
    let mut replacement = None;
    let (decision, wait) = match stepped.decision {
        c::Decision::ReadReport => {
            // If new work invalidated the note observation, recheck its tip too.
            domain.forge.discard_closer_answer(task);
            if row.closer != stepped.closer {
                row.closer = stepped.closer;
                domain.work.push(Work::Forge(forge::Event::Closer { row }));
            }
            let scope = jig_domain_core_vocabulary::notes::Scope::Goal { project: context.project, goal };
            goal_report::start(domain, env, journal, task, scope, at);
            return;
        }
        c::Decision::HoldReport => {
            row.closer = stepped.closer;
            let decision = super::holds::decision(domain, env, task, report_hold_words(&row.closer));
            (decision, Some(forge::CloserPark::DelegateOrHeld))
        }
        c::Decision::Check => {
            row.closer = stepped.closer;
            let base = match landing(domain, env, context, goal, &repository, branch.as_deref()) {
                Ok(landing) => landing.base,
                Err(why) => {
                    let words = match why {
                        super::ChangeRefused::Words(words) => words,
                        super::ChangeRefused::Refusal(_) => short_words(Short::Terms),
                    };
                    let decision = super::holds::decision(domain, env, task, words);
                    submit(domain, env, row, decision, Some(forge::CloserPark::DelegateOrHeld));
                    return;
                }
            };
            if let Some(what) = super::branch_what(&base, env.limits.forge.name_bytes) {
                let name =
                    forge::Name { forge: repository.provider.forge, repository: repository.provider.repository, what };
                if domain.forge.goal_branch_waiting(&name) {
                    submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::Making(name)));
                    return;
                }
            }
            domain.work.push(Work::Forge(forge::Event::Closer { row }));
            domain.work.push(Work::Forge(forge::Event::CheckCloser {
                task,
                step: procedure_step,
                repository: repository.provider,
                branch: branch.expect("only a held goal branch asks containment"),
                base,
            }));
            return;
        }
        c::Decision::SkipClose { change } => {
            let mut decision = ProcedureStep::new(StepEnd::Wait);
            super::append_ops(&mut decision, Box::new([supersede(env, change, &row.closer, &facts.landed)]));
            replacement = Some(Replacement { change, landed: facts.landed });
            (decision, None)
        }
        making @ (c::Decision::Make(_) | c::Decision::Supersede { .. }) => {
            let (kind, supersedes) = match making {
                c::Decision::Make(kind) => (kind, None),
                c::Decision::Supersede { change } => (c::Step::Close, Some(change)),
                c::Decision::ReadReport
                | c::Decision::HoldReport
                | c::Decision::Check
                | c::Decision::SkipClose { .. }
                | c::Decision::Wake { .. }
                | c::Decision::Wait
                | c::Decision::Hold(_)
                | c::Decision::Report => {
                    unreachable!("only a new or superseded step makes a change")
                }
            };
            if kind == c::Step::Land && domain.forge.landing_held() {
                submit(domain, env, row, ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::OperatorHold));
                return;
            }
            let branch = branch.expect("only a held goal branch makes a step");
            let draft = delegate(domain, env, &row, &repository, &branch, &goal_words, kind, &facts);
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
                        super::holds::decision(domain, env, task, short_words(short))
                    };
                    submit(domain, env, row, decision, Some(forge::CloserPark::DelegateOrHeld));
                    return;
                }
            };
            let mut decision = ProcedureStep::new(StepEnd::Wait);
            super::append_ops(&mut decision, Box::new([super::create(delegate)]));
            if let Some(change) = supersedes {
                super::append_ops(&mut decision, Box::new([supersede(env, change, &row.closer, &facts.landed)]));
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
            crate::route::forge_up(domain, Up::Procedures(procedures::Up::Wake { task: change }));
            (ProcedureStep::new(StepEnd::Wait), Some(forge::CloserPark::DelegateOrHeld))
        }
        c::Decision::Hold(hold) => {
            row.closer = stepped.closer;
            let decision = ProcedureStep::new(StepEnd::HoldFrom {
                why: tasks::Hold::Procedure,
                source: Box::new(super::holds::source(
                    domain,
                    None,
                    view::hold_words(
                        context,
                        &domain.forge,
                        &env.limits.forge,
                        &row,
                        hold,
                        domain.config.merge_kind.is_some(),
                        crate::LANDING_ATTEMPTS,
                    ),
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
                    | c::LandingCheck::Contained
                    | c::LandingCheck::HeldBranch
                    | c::LandingCheck::Prepared { .. },
                )
                | None => None,
            };
            let mut report = view::report(context, &domain.forge, &row, &goal_words, branch.as_deref());
            if keep.is_some() {
                report.landing = c::Landing::OnlyPlan;
            }
            prepare_selections(domain, &mut row, &report);
            if c::selection_read(&row.closer).is_some() {
                domain.work.push(Work::Forge(forge::Event::Closer { row }));
                domain
                    .work
                    .push(Work::Forge(forge::Event::ReadCloserSelection { task, repository: repository.provider }));
                return;
            }
            report.selections = settled_selections(&row.closer);
            // The closing row and the plan's Reading row are saved in this decision.
            if let Some(head) = keep {
                forge::goal_plan::keep(&mut domain.forge, goal, repository.provider, head);
            }
            row.done = true;
            (ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { words: c::words(&report, bound) })), None)
        }
    };
    submit_replacing(domain, env, row, decision, wait, replacement);
}

fn running_catch_up(closer: &c::Closer) -> bool {
    match closer.running {
        Some(c::Running { step: c::Step::CatchUp, .. }) => true,
        Some(c::Running { step: c::Step::Close | c::Step::Land, .. }) | None => false,
    }
}

fn supersede(env: &Env<Limits>, change: u64, closer: &c::Closer, landed: &[u64]) -> Op {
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
        append(&mut reason, &super::decimal(*number));
    }
    append(&mut reason, b" landed into its branch");
    let reason = forge::text::fit(reason.as_slice(), skein_lib::usize_of(env.limits.tasks.result_bytes), b"...");
    Op::Cancel { task: change, reason, grace: None }
}

fn submit(
    domain: &mut Domain,
    env: &Env<Limits>,
    row: forge::CloserRow,
    decision: ProcedureStep,
    wait: Option<forge::CloserPark>,
) {
    submit_replacing(domain, env, row, decision, wait, None);
}

fn submit_replacing(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut row: forge::CloserRow,
    mut decision: ProcedureStep,
    wait: Option<forge::CloserPark>,
    replacement: Option<Replacement>,
) {
    let task = row.task;
    let Some((connector, code, step)) = domain.forge.offered_step(task) else { return };
    goal_report::submitted(domain, task);
    let previous = row.relay.clone();
    let (asked, more) = relay::apply(domain, env, &mut row, &mut decision);
    let relay = core::mem::replace(&mut row.relay, previous);
    // Step progress keeps its creation marker; only the relay waits for admission.
    if domain.forge.closer(task) != Some(&row) {
        domain.work.push(Work::Forge(forge::Event::Closer { row }));
    }
    if let Some(wait) = wait {
        domain.work.push(Work::Forge(forge::Event::ParkCloser { task, wait }));
    }
    domain
        .closer_steps
        .insert((task, step), Pending { relay, asked, more, replacement })
        .expect("one pending step per closer");
    domain.work.push(super::super::procedure_step(connector, task, step, code, decision));
}

fn goal_branch(
    domain: &Domain,
    env: &Env<Limits>,
    goal: u64,
    root: u64,
    repository: &forge::Repository,
) -> Option<(Box<[u8]>, forge::Name)> {
    let branch = super::tree_branch(repository, root, b'g', goal, None, env.limits.forge.name_bytes)?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: super::branch_what(&branch, env.limits.forge.name_bytes)?,
    };
    if domain.forge.hold(&name)?.task == goal { Some((branch, name)) } else { None }
}

/// A milestone's closer relays questions on every step, regardless of the project's default.
pub(super) fn milestone_step(domain: &Domain, requester: tasks::Party) -> bool {
    let tasks::Party::Task(closer) = requester else { return false };
    let Some(row) = domain.forge.procedure_context(closer) else { return false };
    let tasks::Party::Task(holder) = row.requester else { return false };
    row.executor
        == tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::GOAL_CLOSER_CODE }
        && view::subject(row, holder) == c::Subject::Milestone(holder)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Short {
    Spend { left: u64, minimum: u64 },
    Tasks { left: u32 },
    Depth,
    Terms,
}

impl Short {
    fn is_spend(self) -> bool {
        match self {
            Self::Spend { .. } => true,
            Self::Tasks { .. } | Self::Depth | Self::Terms => false,
        }
    }
}

fn short_refusal(why: tasks::Refusal, left: u64, minimum: u64, room: u32) -> Short {
    use tasks::Refusal;
    match why {
        Refusal::Funding => Short::Spend { left, minimum },
        Refusal::Tree => Short::Tasks { left: room },
        Refusal::Depth => Short::Depth,
        Refusal::NotStanding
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

fn short_words(short: Short) -> Box<[u8]> {
    let mut words = List::uncapped();
    append(&mut words, b"the goal closer cannot delegate its next change within its authority: ");
    match short {
        Short::Spend { left, minimum } => {
            append(&mut words, b"spend: ");
            append(&mut words, &super::decimal(left));
            append(&mut words, b" left, its change's half must pass ");
            append(&mut words, &super::decimal(minimum));
        }
        Short::Tasks { left } => {
            append(&mut words, b"tasks: ");
            append(&mut words, &super::decimal(u64::from(left)));
            append(&mut words, b" left, its change needs 2");
        }
        Short::Depth => append(&mut words, b"depth"),
        Short::Terms => append(&mut words, b"its change's terms"),
    }
    words.into_boxed()
}

#[cfg(test)]
mod tests;

fn change_tasks(given: u32, room: u32, bound: u8, ended: u32) -> u32 {
    let attempts = u32::from(bound).saturating_sub(ended).max(1);
    let share = room.checked_div(attempts.saturating_add(1)).expect("at least two shares").saturating_sub(1);
    given.min(share).max(1)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the step uses the resolved destination and the goal's latest landed work"
)]
fn delegate(
    domain: &mut Domain,
    env: &Env<Limits>,
    row: &forge::CloserRow,
    repository: &forge::Repository,
    branch: &[u8],
    goal_words: &[u8],
    step: c::Step,
    facts: &c::Facts,
) -> Result<super::super::Delegate, Short> {
    let context = domain.forge.procedure_context(row.task).cloned().ok_or(Short::Terms)?;
    let goal = context.goal.as_ref().ok_or(Short::Terms)?;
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
    let minimum = domain.work_settings.rules().minimum_run_spend;
    let origin =
        super::ChangeOrigin { authority: context.authority.clone(), tasks_left: context.tasks_left, source: None };
    let subject = view::subject(&context, row.goal);
    let (kind, draft) = match step {
        c::Step::Close => {
            let mut words = List::uncapped();
            append(&mut words, b"Settle ");
            append(&mut words, subject.noun());
            append(&mut words, b" ");
            append(&mut words, &super::decimal(row.goal));
            append(&mut words, b"'s status.");
            let change = questions_up(words.into_boxed());
            (c::Step::Close, super::chat_change(domain, env, &origin, &change, repository, branch.into(), None, spend))
        }
        c::Step::Land => {
            let landing = landing(domain, env, &context, row.goal, repository, Some(branch)).or(Err(Short::Terms))?;
            let words = match subject {
                c::Subject::Milestone(_) => c::first_line(goal_words).into(),
                c::Subject::Goal(_) => landing_words(goal_words),
            };
            let (words, head) = match &facts.landing {
                Some(c::LandingCheck::Prepared { files, others }) => {
                    (prepared_words(row.goal, words, files, *others), super::ChangeHead::Prepared(branch.into()))
                }
                Some(c::LandingCheck::HeldBranch) => (words, super::ChangeHead::Held(branch.into())),
                Some(c::LandingCheck::Contained | c::LandingCheck::OnlyPlan { .. }) | None => {
                    unreachable!("the land step has a fresh decision to land")
                }
            };
            let change = questions_up(words);
            let draft = super::build_change(
                domain,
                env,
                &origin,
                &change,
                repository,
                landing.base,
                head,
                landing.text.as_deref(),
                spend,
            );
            (c::Step::Land, draft)
        }
        c::Step::CatchUp => {
            let close = view::catch_up::last_close(&domain.forge, row).expect("a catch-up follows an outdated close");
            (c::Step::CatchUp, catch_up::delegate(domain, env, &origin, repository, close, subject, spend))
        }
    };
    let mut delegate = match draft {
        Ok(delegate) => delegate,
        Err(why) => return Err(short_refusal(super::task_refusal(why), available, minimum, room)),
    };
    let (bound, ended) = match kind {
        c::Step::CatchUp => (1, 0),
        c::Step::Close | c::Step::Land => (
            view::attempt_bound(&domain.forge, context.project, crate::LANDING_ATTEMPTS),
            view::ended_count(&domain.forge, row, kind),
        ),
    };
    delegate.authority.delegation.tasks = change_tasks(delegate.authority.delegation.tasks, room, bound, ended);
    let mut kinds = List::uncapped();
    for kind in &delegate.authority.delegation.kinds {
        kinds.push(*kind).expect("uncapped executor list");
    }
    let close = tasks::AuthorityExecutor::Job(forge::CLOSE_KIND);
    if context.authority.delegation.kinds.contains(&close) && !kinds.as_slice().contains(&close) {
        kinds.push(close).expect("uncapped executor list");
    }
    delegate.authority.delegation.kinds = kinds.into_boxed();
    if step == c::Step::Close {
        let mut expanded = List::uncapped();
        for parameter in delegate.spec.parameters {
            expanded.push(parameter).expect("uncapped parameter list");
        }
        let request = match view::catch_up::reclose_request(&domain.forge, row, &facts.landed) {
            Some(request) => request.into(),
            None => view::close_request(&context, &domain.forge, row, branch),
        };
        expanded.push(tasks::Parameter::Bytes { name: 17, value: request }).expect("uncapped parameter list");
        delegate.spec.parameters = expanded.into_boxed();
    }
    Ok(delegate)
}

struct BranchLanding {
    base: Box<[u8]>,
    text: Option<Box<[u8]>>,
}

/// The goal owns the branch and its recipe. The closer itself is off the way's edges.
fn landing(
    domain: &Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    goal: u64,
    repository: &forge::Repository,
    branch: Option<&[u8]>,
) -> Result<BranchLanding, super::ChangeRefused> {
    const INVALID: super::ChangeRefused = super::ChangeRefused::Refusal(tasks::Refusal::Unknown);
    let ancestor = context.lineage.first().ok_or(INVALID)?;
    let Some(binding) = &ancestor.work else {
        return Ok(BranchLanding { base: repository.landing.clone(), text: None });
    };
    let Some(recipe) = binding.recipe.as_deref() else {
        return Ok(BranchLanding { base: repository.landing.clone(), text: None });
    };
    let Some(branch) = branch else { return Err(INVALID) };
    let Some(what) = super::branch_what(branch, env.limits.forge.name_bytes) else {
        return Err(INVALID);
    };
    let name = forge::Name { forge: repository.provider.forge, repository: repository.provider.repository, what };
    let holder = super::work_change::branch_holder(domain, env, &name).ok_or(INVALID)?;
    if holder.task != goal {
        return Err(INVALID);
    }
    if let Some(recipes) = &holder.recipes
        && let Some(recipe) = recipes.named(recipe)
        && let Some(text) =
            super::work_change::change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)
    {
        let base = super::work_change::held_destination(domain, env, holder, repository, text)?;
        Ok(BranchLanding { base, text: Some(text.into()) })
    } else {
        Ok(BranchLanding { base: repository.landing.clone(), text: None })
    }
}

fn questions_up(words: Box<[u8]>) -> crate::ChangeCall {
    let mut change = crate::ChangeCall::words(words, None);
    change.questions = Some(crate::ChangeQuestions::Up);
    change
}

pub(crate) fn made(
    domain: &mut Domain,
    task: u64,
    step: u64,
    child: Option<u64>,
    credits: &[jig_domain_contract::ops::QuestionContext],
) {
    let mut pending = domain.closer_steps.remove(&(task, step));
    let Some(mut row) = domain.forge.closer(task).cloned() else { return };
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
            domain.work.push(Work::Forge(forge::Event::Closer { row: row.clone() }));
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
                let close = view::catch_up::last_close(&domain.forge, &row)
                    .expect("an admitted catch-up follows an outdated close");
                row.closer.caught_up = Some(view::catch_up::request_tasks(close));
                row.catch_up_changes = tasks.into_boxed();
            }
            c::Step::Land => {
                row.landing_changes = tasks.into_boxed();
                row.closer.landing = Some(child);
            }
        }
        domain.work.push(Work::Forge(forge::Event::Closer { row: row.clone() }));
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
        domain.work.push(Work::Forge(forge::Event::CloserRelayed { task, relay: pending.relay }));
    }
    if pending.more {
        crate::route::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
    }
}

pub(crate) fn refused(domain: &mut Domain, task: u64, step: u64, why: &Why) -> bool {
    let Some((connector, code, _)) = domain.forge.offered_step(task) else { return false };
    if connector != domain.config.forge_connector || code != super::GOAL_CLOSER_CODE {
        return false;
    }
    domain.closer_steps.remove(&(task, step));
    match why {
        Why::Moved { .. } => false,
        Why::Denied { .. }
        | Why::Problem(_)
        | Why::Refusal(_)
        | Why::Note(_)
        | Why::HoldOwner { .. }
        | Why::Again { .. }
        | Why::Unavailable => {
            if let Some(mut row) = domain.forge.closer(task).cloned() {
                if row.making == Some(c::Step::Close) {
                    row.closer.closed = None;
                } else if row.making == Some(c::Step::CatchUp) && running_catch_up(&row.closer) {
                    row.closer.retry = Some(c::Step::CatchUp);
                }
                row.making = None;
                row.done = false;
                domain.work.push(Work::Forge(forge::Event::Closer { row }));
            }
            if let Some(record) = domain.forge.procedure_context(task)
                && !record.pending.is_empty()
            {
                let Some((connector, code, step)) = domain.forge.offered_step(task) else { return true };
                domain.work.push(super::super::procedure_step(
                    connector,
                    task,
                    step,
                    code,
                    ProcedureStep::new(StepEnd::Wait),
                ));
                return true;
            }
            super::holds::hold(domain, task, b"the goal closer's next change was refused");
            true
        }
    }
}

fn prepare_selections(domain: &Domain, row: &mut forge::CloserRow, report: &c::Report) {
    let mut pulls = skein_lib::Map::uncapped();
    for selection in &report.selections {
        let mut head = None;
        for task in domain.forge.change_tasks() {
            let change = domain.forge.change(task).expect("enumerated change");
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

fn settled_selections(closer: &c::Closer) -> Box<[c::Selection]> {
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
