//! A repair is the standing triager's goal, made with the finding decision (domain/red-repairs.md, 4).
use super::{Decision, Domain, Env, Filer, FindingRefusal, Holder, Limits, Work, class, forge, forge_route, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{ops::SeededGoal, procedures};
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_translate::{goal_authority, repair_goal_spec, repair_goal_template, stamp_repair};

pub(super) fn repair(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    project: u32,
    number: u32,
    act: &forge::RepairAct,
) -> Result<u64, FindingRefusal> {
    let repairs = match domain.forge.project_repairs(project) {
        Ok(repairs) => repairs.clone(),
        Err(why) => return Err(FindingRefusal::Words(why)),
    };
    let Some(triager) = triager(domain, project) else {
        return Err(words(&[b"no triager stands in project ", Decimal::of(u64::from(project)).as_bytes()]));
    };
    if act.more.len() > 15 {
        return Err(words(&[b"findings"]));
    }
    let mut exempt = List::with_capacity(16);
    for &number in core::slice::from_ref(&number).iter().chain(&act.more) {
        permission(domain, project, number, by)?;
        if !super::holds(domain, project, number, by)? {
            exempt.push(number).expect("bounded repair findings");
        }
    }
    let writes = domain.forge.prepare_repair_findings(project, number, act, by, exempt.as_slice())?;
    let row = match by {
        Filer::Task(task) if act.answered.is_none() => {
            let Some(judged) = class::for_task(domain, env, project, task) else {
                return Err(class::refusal(project, number, &act.more, false));
            };
            if !judged.decides() {
                return Err(class::refusal(project, number, &act.more, false));
            }
            Some(decided(judged, env.wall, project, task, number, act))
        }
        Filer::Task(_) | Filer::Party(_) => None,
    };
    if act.answered.is_none() {
        domain.forge.check_repair_cap(project, repairs.goals)?;
    }
    let context = domain.engine.task_delegation(triager).ok_or(refused(tasks::Refusal::Tree))?;
    let project = context.project;
    let left = funds_left(context.numbers);
    if left < repairs.goal.budget {
        return Err(words(&[
            b"the triager's period has ",
            Decimal::of(left).as_bytes(),
            b" left, short of the repair goal's budget ",
            Decimal::of(repairs.goal.budget).as_bytes(),
        ]));
    }
    let (label, flags) = repair_goal_template(domain.engine.core(), domain.config.forge_connector)?;
    let spec = repair_goal_spec(&domain.forge, env.limits.tasks.spec_bytes, &writes, &act.words, repairs.attempts)?;
    let draft = GoalDraft { triager, repairs, writes, context, label, flags, spec, answered: act.answered, row };
    super::super::seeds::finding(domain, env, decision, project, draft)
}

fn decided(
    judged: class::Judgement,
    wall: skein_lib::Wall,
    project: u32,
    task: u64,
    number: u32,
    act: &forge::RepairAct,
) -> forge::Decided {
    let question =
        bytes::concat(&[b"Start a repair goal for findings ", &class::addresses(project, number, &act.more), b"?"]);
    let mut row = judged.row(project, task, wall, question);
    let end = bytes::find(&act.words, b"\n").unwrap_or(act.words.len());
    let line = act.words.get(..end).expect("first line of the repair words");
    row.why = bytes::utf8_prefix(line.strip_suffix(b"\r").unwrap_or(line), forge::DECIDED_WHY_BYTES).into();
    row.options = Box::new([b"A repair goal".as_slice().into(), b"Ask you".as_slice().into()]);
    row.took = Some(0);
    row
}

pub(super) fn triager(domain: &Domain, project: u32) -> Option<u64> {
    let owner = domain.forge.project_triager(project)?;
    match super::stands(domain, project, owner) {
        Some(Holder::Task(task)) => Some(task),
        Some(Holder::Party(_) | Holder::Role(_)) | None => None,
    }
}

pub(super) fn funds_left(numbers: tasks::Numbers) -> u64 {
    numbers.budget.saturating_sub(numbers.spent).saturating_sub(numbers.spent_below).saturating_sub(numbers.reserved)
}

pub(in crate::route) struct GoalDraft {
    triager: u64,
    repairs: forge::settings::Repairs,
    writes: Box<[forge::FindingWrite]>,
    context: procedures::DelegationContext,
    label: u32,
    flags: tasks::Flags,
    spec: tasks::Spec,
    answered: Option<u64>,
    row: Option<forge::Decided>,
}

pub(in crate::route) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    draft: GoalDraft,
    seed: Option<Box<procedures::RepairSeed>>,
) -> Result<u64, FindingRefusal> {
    let GoalDraft { triager, repairs, mut writes, context, label, flags, spec, answered, row } = draft;
    let seed = seed.ok_or(FindingRefusal::NoGoal)?;
    let project = context.project;
    let goal = seed.number();
    let root = domain.engine.core().tasks.root(triager).expect("live triager tree");
    let mut names = List::with_capacity(env.limits.tasks.holdings);
    let Ok(holdings) = forge_route::holdings_scope(domain, env).prepare(
        project,
        root,
        goal,
        tasks::Executor::Agent { charter: repairs.goal.charter },
        &spec,
        Some(triager),
        true,
        &[forge_route::GOAL_BRANCH_SYMBOL],
        &mut names,
    ) else {
        return Err(refused(tasks::Refusal::Holds));
    };
    let made = match seed.goal(
        triager,
        &context,
        SeededGoal {
            charter: repairs.goal.charter,
            spec,
            contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
            authority: goal_authority(domain.config.forge_connector, &context, false, repairs.goal.budget),
            llm: repairs.goal.llm,
            budget: repairs.goal.budget,
            tracked: Some(repairs.goal.priority),
            label,
            flags,
            holdings,
        },
    ) {
        Ok(made) => made,
        Err(why) => return Err(refused(why)),
    };
    report_holdings(domain, env, decision, project, &names)?;
    if let Err(why) = domain.engine.core().check_make(&super::super::environment_core(env).limits, &made) {
        return Err(refused(why));
    }
    stamp_repair(&mut writes, goal, env.wall, repairs.deadline_ms, answered.is_some());
    crate::route::forge_procedure(domain, made);
    domain.work.push(Work::RepairFindings { goal, writes, answered });
    if let Some(mut decided) = row {
        decided.goal = Some(goal);
        domain.work.push(Work::RecordFindingDecision(decided));
    }
    Ok(goal)
}

fn report_holdings(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    names: &List<forge::Name>,
) -> Result<(), FindingRefusal> {
    // Preflight sees the same reports as Make. These names are the new task's
    // private branches; creation is queued on the connector's port.
    for name in names {
        let Some((role, hold)) = domain.forge.resource_facts(name) else {
            return Err(refused(tasks::Refusal::Unreported));
        };
        let connector = domain.config.forge_connector;
        let Some(up) = forge_route::resource_report(connector, &env.limits.tasks, project, name, role, hold) else {
            return Err(refused(tasks::Refusal::Holds));
        };
        let input = jig_domain_core::Event::Connector(jig_domain_contract::Connector(connector), up);
        let routed = forge_route::step_engine(domain, env, input);
        super::super::route_engine_requests(domain, env, decision, routed);
    }
    Ok(())
}

fn permission(domain: &Domain, project: u32, number: u32, by: Filer) -> Result<(), FindingRefusal> {
    match super::permitted(domain, project, number, by) {
        Ok(()) => Ok(()),
        Err(why) => Err(FindingRefusal::Words(why.words(project, number, b""))),
    }
}
fn words(parts: &[&[u8]]) -> FindingRefusal {
    FindingRefusal::Words(bytes::concat(parts))
}

fn refused(why: tasks::Refusal) -> FindingRefusal {
    FindingRefusal::Words(why.words())
}
