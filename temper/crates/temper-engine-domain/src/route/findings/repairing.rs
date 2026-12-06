//! A repair starts a work beneath the standing triager, made with the finding decision (domain/red-repairs.md, 4).
use super::super::work;
use super::{Decision, Domain, Env, Filer, FindingRefusal, Holder, Limits, Work, class, forge, forge_route, tasks};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, procedures, requests::NamedTask, settings::Roster};
use jig_domain_core::{
    self as core,
    engine::{Peer, application},
};
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_translate::stamp_repair;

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
    if act.more.len() > 15 {
        return Err(words(&[b"findings"]));
    }
    let mut exempt = List::with_capacity(16);
    for &number in ::core::slice::from_ref(&number).iter().chain(&act.more) {
        permission(domain, project, number, by, roster)?;
        let row = domain.forge.finding(project, number).expect("admitted finding");
        forge::findings::check_unclaimed(row)?;
        if !super::holds(domain, project, number, by, roster)? {
            exempt.push(number).expect("bounded repair findings");
        }
    }
    let repairs = match domain.forge.project_repairs(project) {
        Ok(repairs) => *repairs,
        Err(why) => return Err(FindingRefusal::Words(why)),
    };
    let Some(triager) = triager(domain, project) else {
        return Err(words(&[b"no triager stands in project ", Decimal::of(u64::from(project)).as_bytes()]));
    };
    let mut writes = domain.forge.repair_candidates(project, number, act)?;
    if let Some(way) = &act.way
        && (way.is_empty() || way.len() > 32 || !bytes::is_utf8(way))
    {
        return Err(words(&[b"way: 1 to 32 UTF-8 bytes"]));
    }
    let (context, standing) = triager_terms(named, triager).ok_or(refused(tasks::Refusal::Tree))?;
    let signature = writes.first().expect("repair findings").row.signature.as_ref().expect("landed red signature");
    let repository = domain.forge.repository(signature.repository).ok_or(FindingRefusal::NoGoal)?.clone();
    let name = bytes::concat(&[&repository.owner, b"/", &repository.name]);
    let spec_words =
        forge::findings::repair_words(&name, &writes, &act.words, repairs.attempts, env.limits.tasks.spec_bytes)
            .ok_or(refused(tasks::Refusal::Spec))?;
    let start = work::repair::Start {
        triager: standing,
        context,
        repository: &repository,
        wanted: act.way.as_deref(),
        by_task: match by {
            Filer::Task(_) => true,
            Filer::Party(_) => false,
        },
        roster,
    };
    let mut member = match work::repair::prepare(domain, env, decision, start, spec_words) {
        Ok(member) => member,
        Err(why) => return Err(FindingRefusal::Words(why)),
    };
    domain.forge.check_repair_findings(&mut writes, act.answered, by, exempt.as_slice(), repairs.attempts)?;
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
    let budgets = domain.deployment().budgets;
    member.delegate = match work::repair::funded(member.delegate, context, budgets) {
        Ok(delegate) => delegate,
        Err(why) => return Err(FindingRefusal::Words(why)),
    };
    let left = funds_left(context.numbers);
    let budget = member.delegate.authority.budget.spend;
    if budgets == jig_domain_contract::settings::Budgets::On && left < budget {
        return Err(words(&[
            b"the triager's period has ",
            Decimal::of(left).as_bytes(),
            b" left, short of the repair's budget ",
            Decimal::of(budget).as_bytes(),
        ]));
    }
    let draft = RepairDraft {
        triager,
        root: standing.root,
        deadline_ms: repairs.deadline_ms,
        writes,
        context: context.clone(),
        member,
        answered: act.answered,
        row,
    };
    super::super::seeds::finding(domain, env, decision, project, draft)
}

fn triager_terms(named: &[NamedTask], triager: u64) -> Option<(&procedures::DelegationContext, &tasks::RunContext)> {
    for fact in named {
        if fact.task == triager {
            return Some((fact.handed_down.as_ref()?, fact.context.as_deref()?));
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
    let (question, why_words) = match forge::findings::repair_title(&act.words) {
        Some((title, body)) => (bytes::concat(&[title, b"?"]), body),
        None => (
            bytes::concat(&[b"Start a repair for findings ", &class::addresses(project, number, &act.more), b"?"]),
            act.words.as_ref(),
        ),
    };
    let mut row = judged.row(project, task, wall, question);
    let end = bytes::find(why_words, b"\n").unwrap_or(why_words.len());
    let line = why_words.get(..end).expect("line of the repair words for why");
    row.why = bytes::utf8_prefix(line.strip_suffix(b"\r").unwrap_or(line), forge::DECIDED_WHY_BYTES).into();
    row.options = Box::new([b"Start the repair".as_slice().into(), b"Ask you".as_slice().into()]);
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

pub(in crate::route) struct RepairDraft {
    triager: u64,
    root: u64,
    deadline_ms: u64,
    writes: Box<[forge::FindingWrite]>,
    context: procedures::DelegationContext,
    member: work::Member,
    answered: Option<u64>,
    row: Option<forge::Decided>,
}

pub(in crate::route) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    draft: RepairDraft,
    seed: Option<Box<procedures::RepairSeed>>,
) -> Result<u64, FindingRefusal> {
    let RepairDraft { triager, root, deadline_ms, mut writes, context, member, answered, row } = draft;
    let seed = seed.ok_or(FindingRefusal::NoGoal)?;
    let project = context.project;
    let goal = seed.number();
    let mut names = List::with_capacity(env.limits.tasks.holdings);
    let work::Member { delegate, symbols, .. } = member;
    let mut local = List::with_capacity(u32::try_from(symbols.len()).expect("bounded recipe symbols"));
    for symbol in &symbols {
        if symbol.connector == domain.config.forge_connector {
            local.push(symbol.symbol).expect("bounded recipe symbols");
        }
    }
    let Ok(holdings) = forge_route::holdings_scope(domain, env).prepare(
        project,
        root,
        goal,
        delegate.executor,
        &delegate.spec,
        &[triager],
        delegate.tracked.is_some(),
        local.as_slice(),
        None,
        &mut names,
    ) else {
        return Err(refused(tasks::Refusal::Holds));
    };
    let made = match seed.work(triager, &context, delegate, symbols, holdings, env.wall, domain.deployment().budgets) {
        Ok(made) => made,
        Err(why) => return Err(refused(why)),
    };
    report_holdings(domain, env, decision, project, &names)?;
    make(domain, env, decision, made, goal)?;
    stamp_repair(&mut writes, goal, env.wall, deadline_ms, answered.is_some());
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
    let procedures::Up::MakeSameDecision { reply, .. } = &mut made else {
        unreachable!("a seeded repair makes work in the same decision")
    };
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
mod tests;
