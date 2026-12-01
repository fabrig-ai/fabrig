//! A repair is the standing triager's goal, made with the finding decision (domain/red-repairs.md, 4).
use super::{Decision, Domain, Env, Filer, FindingRefusal, Holder, Limits, Work, class, forge, forge_route, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, ops::SeededGoal, procedures, requests::NamedTask, settings::Roster};
use jig_domain_core::{
    self as core,
    engine::{Peer, application},
};
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_translate::{goal_authority, repair_goal_spec, repair_goal_template, stamp_repair};

#[expect(clippy::too_many_arguments, reason = "the repair carries the admitted filer, act, roster and named triager")]
pub(super) fn repair(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    by: Filer,
    project: u32,
    number: u32,
    act: &forge::RepairAct,
    roster: Option<&Roster>,
    named: &[NamedTask],
    caller: Option<&tasks::RunContext>,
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
    for &number in ::core::slice::from_ref(&number).iter().chain(&act.more) {
        permission(domain, project, number, by, roster)?;
        if !super::holds(domain, project, number, by, roster)? {
            exempt.push(number).expect("bounded repair findings");
        }
    }
    let writes = domain.forge.prepare_repair_findings(project, number, act, by, exempt.as_slice())?;
    let row = match by {
        Filer::Task(task) if act.answered.is_none() => {
            let Some(judged) = class::for_task(domain, env, project, caller) else {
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
    let (context, root) = triager_terms(named, triager).ok_or(refused(tasks::Refusal::Tree))?;
    let left = funds_left(context.numbers);
    if left < repairs.goal.budget {
        return Err(words(&[
            b"the triager's period has ",
            Decimal::of(left).as_bytes(),
            b" left, short of the repair goal's budget ",
            Decimal::of(repairs.goal.budget).as_bytes(),
        ]));
    }
    let (label, flags) = repair_goal_template(
        domain.work_settings.template(2),
        domain.work_settings.template(4),
        domain.config.forge_connector,
    )?;
    let spec = repair_goal_spec(&domain.forge, env.limits.tasks.spec_bytes, &writes, &act.words, repairs.attempts)?;
    let draft = GoalDraft { triager, root, repairs, writes, context, label, flags, spec, answered: act.answered, row };
    super::super::seeds::finding(domain, env, decision, project, draft)
}

fn triager_terms(named: &[NamedTask], triager: u64) -> Option<(procedures::DelegationContext, u64)> {
    for fact in named {
        if fact.task == triager {
            return Some((fact.handed_down.clone()?, fact.context.as_ref()?.root));
        }
    }
    None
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
    match super::stands(domain, project, owner, None) {
        Some(Holder::Task(task)) => Some(task),
        Some(Holder::Party(_) | Holder::Role(_)) | None => None,
    }
}

pub(super) fn funds_left(numbers: tasks::Numbers) -> u64 {
    numbers.budget.saturating_sub(numbers.spent).saturating_sub(numbers.spent_below).saturating_sub(numbers.reserved)
}

pub(in crate::route) struct GoalDraft {
    triager: u64,
    root: u64,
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
    let GoalDraft { triager, root, repairs, mut writes, context, label, flags, spec, answered, row } = draft;
    let seed = seed.ok_or(FindingRefusal::NoGoal)?;
    let project = context.project;
    let goal = seed.number();
    let mut names = List::with_capacity(env.limits.tasks.holdings);
    let Ok(holdings) = forge_route::holdings_scope(domain, env).prepare(
        project,
        root,
        goal,
        tasks::Executor::Agent { charter: repairs.goal.charter },
        &spec,
        &[triager],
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
    make(domain, env, decision, made, goal)?;
    stamp_repair(&mut writes, goal, env.wall, repairs.deadline_ms, answered.is_some());
    domain.work.push(Work::RepairFindings { writes, answered });
    if let Some(mut decided) = row {
        decided.goal = Some(goal);
        domain.work.push(Work::RecordFindingDecision(decided));
    }
    Ok(goal)
}

fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut made: procedures::Up,
    goal: u64,
) -> Result<(), FindingRefusal> {
    let procedures::Up::Make { reply, .. } = &mut made else { unreachable!("a seeded repair makes one goal") };
    let to = skein_lib::Token::new(goal);
    *reply = Some(skein_lib::ReplyTo::new(to));
    let connector = Connector(domain.config.forge_connector);
    let input = core::Event::Connector(connector, Up::Procedures(made));
    let mut outputs = forge_route::step_engine(domain, env, input);
    let mut refusal = None;
    let mut installed = false;
    let mut routed = skein_lib::Queue::uncapped();
    while let Some(output) = outputs.pop() {
        if let core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::Live(row)))) = &output
            && row.number == goal
        {
            installed = true;
        }
        match output {
            core::Request::AskApplication(_) => unreachable!("a repair make does not judge an act"),
            core::Request::Now(Peer::Application(application::Out::RequestRefused { request, problem }))
                if request == to =>
            {
                refusal = Some(problem.why);
            }
            other @ (core::Request::Write(_)
            | core::Request::Ask(..)
            | core::Request::AskDecided(..)
            | core::Request::Held(_)
            | core::Request::Now(_)) => routed.push(other),
        }
    }
    super::super::route_engine_requests(domain, env, decision, routed);
    if let Some(why) = refusal {
        return Err(refused(why));
    }
    if !installed {
        return Err(refused(tasks::Refusal::Unknown));
    }
    Ok(())
}

fn report_holdings(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    names: &List<forge::Name>,
) -> Result<(), FindingRefusal> {
    // Make judges the reported holdings. These names are the new task's
    // private branches; creation is queued on the connector's port.
    for name in names {
        let Some((role, hold)) = domain.forge.resource_facts(name) else {
            return Err(refused(tasks::Refusal::Unreported));
        };
        let connector = domain.config.forge_connector;
        let Some(up) = forge_route::resource_report(connector, &env.limits.tasks, project, name, role, hold) else {
            return Err(refused(tasks::Refusal::Holds));
        };
        let input = core::Event::Connector(Connector(connector), up);
        let routed = forge_route::step_engine(domain, env, input);
        super::super::route_engine_requests(domain, env, decision, routed);
    }
    Ok(())
}

fn permission(
    domain: &Domain,
    project: u32,
    number: u32,
    by: Filer,
    roster: Option<&Roster>,
) -> Result<(), FindingRefusal> {
    match super::permitted(domain, project, number, by, roster) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repair_make_returns_jigs_llm_refusal_without_writing_a_goal() {
        let choice = tasks::LlmChoice {
            account: None,
            main: tasks::ModelEffort { model: u8::MAX, effort: None, speed: None },
            subagents: Box::new([]),
            later: None,
        };
        refused_make(1, Some(choice), b"Refused: model not configured");
    }

    #[test]
    fn the_repair_make_returns_jigs_unoffered_charter_refusal_without_writing_a_goal() {
        refused_make(u32::MAX, None, b"Refused: executor");
    }

    fn refused_make(charter: u32, llm: Option<tasks::LlmChoice>, words: &[u8]) {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let goal = 100;
        let mut task = crate::tests::funded_task(
            goal,
            1,
            tasks::Executor::Agent { charter },
            temper_engine_step_kit::assignment::held_assignment().run.authority,
        );
        task.llm = llm;
        let make_goal = procedures::Up::Make {
            reply: None,
            reads_project: true,
            maker: None,
            places: Box::new([]),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([task]),
        };
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        assert_eq!(make(&mut domain, &env, &mut decision, make_goal, goal), Err(FindingRefusal::Words(words.into())));
        assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(goal).is_none());
    }
}
