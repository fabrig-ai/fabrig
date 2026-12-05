//! Progress from the bound chat's offer, work and goals (temper/docs/design/client/forge/family.md, 7.1).
use super::{Accepted, Armed, Decision, Domain, Env, Instance, Limits, Red, Work, core, forge, publish, running};
use alloc::boxed::Box;
use core::reads::{ApplicationFacts, Filter, Group, Read, Reader};
use forge::playground_story::{TourFocus, TourPoint, TourReached, TourStep, TourWhen};
use jig_domain_contract::ops::{Active, Phase, RunContext};
use jig_domain_core::engine::application::{Facts, Read as FactRead};
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, ReplyTo, Token};

fn active(domain: &Domain) -> Option<Instance> {
    let instance = running(domain.forge.playground())?;
    if domain.tours.instance == Some(instance) { Some(instance) } else { None }
}

fn next(domain: &Domain, armed: u32) -> Option<&TourStep> {
    let row = domain.tours.armed.get(armed)?;
    let tour = domain.forge.playground_config()?.story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?;
    tour.steps.get(usize::from(reached(row)))
}

fn reached(row: &Armed) -> u8 {
    if let Some(reached) = &row.reached { reached.step } else { 0 }
}

fn point(focus: &TourFocus) -> TourPoint {
    match focus {
        TourFocus::Offer { .. } => TourPoint::Offer,
        TourFocus::ChatWork { .. } => TourPoint::ChatWork,
        TourFocus::Work { .. } => TourPoint::Work,
        TourFocus::Need { .. } => TourPoint::Need,
        TourFocus::FailedCheck { .. } => TourPoint::FailedCheck,
    }
}

/// One step at a time in story order, with just the identity the step points at.
pub(super) fn reach(domain: &mut Domain, armed: u32, when: TourWhen, focus: Option<TourFocus>) {
    let Some(next) = next(domain, armed) else { return };
    if next.when != when {
        return;
    }
    let focus = match &focus {
        Some(target) if next.points_at == Some(point(target)) => focus,
        Some(_) | None => None,
    };
    let row = domain.tours.armed.get_mut(armed).expect("bound tour");
    row.reached = Some(TourReached {
        step: reached(row).checked_add(1).expect("bounded tour steps"),
        revision: domain.tours.revision.checked_add(1).expect("playground revision space"),
        focus,
    });
    publish(domain);
}

/// The connector joins the request's selected offer to its retained success.
/// Neither a partially made milestone nor a replay supplies a new receipt.
pub(in crate::route) fn accepted(domain: &mut Domain, holder: u64, offer: u32, token: Token) {
    if active(domain).is_none() {
        return;
    }
    for armed in 0..domain.tours.armed.len() {
        let row = domain.tours.armed.get(armed).expect("bounded armed tours");
        if row.chat != Some(holder) || row.offer != Some(offer) || row.work.is_some() {
            continue;
        }
        let outcome = domain.forge.application_outcome(token);
        let (work, focus) = if let Some(forge::ApplicationOutcome::OfferStarted { task, goals, .. }) = outcome
            && !goals.is_empty()
        {
            (Accepted { task: *task, goals: goals.clone() }, work_focus(*task))
        } else if let Some(
            forge::ApplicationOutcome::OfferStarted { task, .. } | forge::ApplicationOutcome::OfferLanding { task },
        ) = outcome
        {
            (Accepted { task: *task, goals: Box::new([]) }, TourFocus::ChatWork { task: *task })
        } else {
            return;
        };
        domain.tours.armed.get_mut(armed).expect("bound tour").work = Some(work);
        reach(domain, armed, TourWhen::Accepted, Some(focus));
    }
}

/// A new head can replace the failed head only through the same change's CI
/// repair. An unchanged head can pass by an ordinary fresh check.
pub(in crate::route) fn repaired(domain: &mut Domain, task: u64, from: Commit, head: Commit) {
    if active(domain).is_none() {
        return;
    }
    for armed in 0..domain.tours.armed.len() {
        let row = domain.tours.armed.get_mut(armed).expect("bounded armed tours");
        if let Some(red) = &mut row.red
            && red.task == task
            && red.repaired_head.unwrap_or(red.failed_head) == from
        {
            red.repaired_head = Some(head);
        }
    }
}

/// Observe the fully routed decision's own facts, never a sequence of live
/// reads whose individual Running phases might not have overlapped.
pub(in crate::route::playground) fn observe(domain: &mut Domain, env: &Env<Limits>, decision: &Decision) -> bool {
    let Some(instance) = active(domain) else { return false };
    for armed in 0..domain.tours.armed.len() {
        let Some(next) = next(domain, armed) else { continue };
        let when = next.when;
        let focus = match when {
            TourWhen::Offer => standing(domain, armed),
            TourWhen::ConcurrentGoals => concurrent(domain, env, instance.project, armed),
            TourWhen::CiFailed => failed(domain, instance, armed),
            TourWhen::CiPassedAgain => passed(domain, armed),
            TourWhen::Question => {
                if decision.write_free() && observe_need(domain, instance, armed) {
                    return true;
                }
                None
            }
            TourWhen::Landed => landed(domain, instance, armed),
            TourWhen::MilestoneEnded => complete(domain, instance.project, armed),
            TourWhen::Request | TourWhen::Accepted => None, // Only the application receipts can reach these.
        };
        if let Some(focus) = focus {
            reach(domain, armed, when, Some(focus));
            return true;
        }
    }
    false
}

fn standing(domain: &mut Domain, armed: u32) -> Option<TourFocus> {
    let row = domain.tours.armed.get_mut(armed)?;
    let chat = row.chat?;
    let way = &domain.forge.playground_config()?.story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?.way;
    let copy = domain.forge.copy(chat)?;
    if let Some(offer) = &copy.offer
        && standing_way(offer, way)
    {
        row.offer = Some(offer.number);
        return Some(TourFocus::Offer { chat, offer: offer.number });
    }
    for entry in &copy.offers {
        if standing_way(&entry.offer, way) {
            let offer = entry.offer.number;
            row.offer = Some(offer);
            return Some(TourFocus::Offer { chat, offer });
        }
    }
    None
}

fn standing_way(offer: &forge::CopyOffer, way: &[u8]) -> bool {
    offer.state == forge::CopyOfferState::Standing && offer.way.as_deref() == Some(way)
}

fn context(domain: &mut Domain, env: &Env<Limits>, task: u64) -> Option<Box<RunContext>> {
    let Facts::TaskContext(context) = crate::route::application::facts(domain, env, FactRead::TaskContext { task })
    else {
        unreachable!("task fact read answers with a task context")
    };
    context
}

fn concurrent(domain: &mut Domain, env: &Env<Limits>, project: u32, armed: u32) -> Option<TourFocus> {
    let milestone = domain.tours.armed.get(armed)?.work.as_ref()?.task;
    let snapshot = context(domain, env, milestone)?;
    let accepted = domain.tours.armed.get(armed)?.work.as_ref()?;
    if snapshot.project != project {
        return None;
    }
    let mut tasks = List::with_capacity(temper_client_protocol_wire::v1::CEILINGS.tour_work_tasks);
    for goal in &snapshot.delegates {
        if let Phase::Active(Active::Running { .. }) = &goal.phase
            && accepted.goals.contains(&goal.task)
        {
            tasks.push(goal.task).expect("room for the next running goal");
            if tasks.room() == 0 {
                break;
            }
        }
    }
    if tasks.len() >= 2 { Some(TourFocus::Work { tasks: tasks.into_boxed() }) } else { None }
}

fn home(domain: &Domain, instance: Instance) -> Option<&forge::Repository> {
    let home = domain.forge.home(instance.project)?;
    if home.provider.forge == instance.forge { Some(home) } else { None }
}

fn failed(domain: &mut Domain, instance: Instance, armed: u32) -> Option<TourFocus> {
    let repository = home(domain, instance)?.provider;
    let row = domain.tours.armed.get_mut(armed)?;
    let (goal, task, failed_head) = domain.forge.failed_goal_landing(repository, &row.work.as_ref()?.goals)?;
    row.red = Some(Red { goal, task, failed_head, repaired_head: None });
    Some(TourFocus::FailedCheck { task })
}

fn passed(domain: &Domain, armed: u32) -> Option<TourFocus> {
    let red = domain.tours.armed.get(armed)?.red.as_ref()?;
    let ci = domain.forge.change_ci(red.task)?;
    if ci.status == temper_engine_domain_forge_change::Status::Passed
        && ci.head == red.repaired_head.unwrap_or(red.failed_head)
    {
        Some(work_focus(red.goal))
    } else {
        None
    }
}

#[derive(Debug, Hash)]
pub(super) struct NeedRead {
    reply: Token,
    instance: Instance,
    armed: u32,
    commit: u64,
}

/// A durable store acknowledgement can make the next Needs observation due
/// without advancing any other engine work.
pub(in crate::route) fn needs_due(domain: &Domain) -> bool {
    if active(domain).is_none()
        || domain.tours.need.is_some()
        || domain.commit_position() != domain.deployment().commits
    {
        return false;
    }
    for armed in 0..domain.tours.armed.len() {
        let row = domain.tours.armed.get(armed).expect("bounded armed tours");
        if row.work.is_some()
            && row.needs_at != Some(domain.commit_position())
            && let Some(step) = next(domain, armed)
            && step.when == TourWhen::Question
        {
            return true;
        }
    }
    false
}

/// The same person-scoped, admitted Needs census as playground arrival. The
/// asker's credit alone cannot say that a question held by the chat is visible.
fn observe_need(domain: &mut Domain, instance: Instance, armed: u32) -> bool {
    let commit = domain.commit_position();
    if domain.tours.need.is_some() || commit != domain.deployment().commits {
        return false;
    }
    let row = domain.tours.armed.get_mut(armed).expect("bound tour");
    if row.needs_at == Some(commit) || row.work.is_none() {
        return false;
    }
    row.needs_at = Some(commit);
    let party = row.person;
    let reply = domain.fresh_part();
    domain.tours.need = Some(NeedRead { reply, instance, armed, commit });
    let reader = Reader::Application { reply: ReplyTo::new(reply), party };
    let read =
        Read::Inbox { group: Group::Needs, filter: Filter { project: Some(instance.project), goal: None }, from: None };
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
    true
}

pub(in crate::route) fn need_answered(domain: &mut Domain, reply: Token, facts: Option<&ApplicationFacts>) -> bool {
    if let Some(read) = &domain.tours.need
        && read.reply == reply
    {
        let read = domain.tours.need.take().expect("named need read");
        if let Some(focus) = answered_need(domain, &read, facts) {
            reach(domain, read.armed, TourWhen::Question, Some(focus));
        }
        true
    } else {
        false
    }
}

fn answered_need(domain: &Domain, read: &NeedRead, facts: Option<&ApplicationFacts>) -> Option<TourFocus> {
    if active(domain) != Some(read.instance)
        || domain.commit_position() != read.commit
        || domain.deployment().commits != read.commit
    {
        return None;
    }
    let goals = &domain.tours.armed.get(read.armed)?.work.as_ref()?.goals;
    let Some(ApplicationFacts::ProjectNeeds(needs)) = facts else { return None };
    for need in needs {
        if need.entry.project == read.instance.project
            && let Some(asker) = need.asker
            && goals.contains(&asker)
            && let core::people::EntryKind::Question { message } = need.entry.kind
        {
            // A passed-up question's link may be the chat, not its asker.
            return Some(TourFocus::Need { task: need.entry.task, message });
        }
    }
    None
}

fn landed(domain: &Domain, instance: Instance, armed: u32) -> Option<TourFocus> {
    let task = domain.tours.armed.get(armed)?.work.as_ref()?.task;
    let home = home(domain, instance)?;
    if landed_on(&domain.forge, home.provider, &home.landing, task) { Some(TourFocus::ChatWork { task }) } else { None }
}

fn landed_on(forge: &forge::Domain, repository: Repository, branch: &[u8], task: u64) -> bool {
    let Some(log) = forge.landing_log(repository) else { return false };
    if let Some(recent) = &log.recent_main
        && recent.branch.as_ref() == branch
    {
        for change in &recent.changes {
            if change.task == task {
                return true;
            }
        }
    }
    for landing in &log.landings {
        if landing.branch.as_ref() == branch {
            for change in &landing.changes {
                if change.task == task {
                    return true;
                }
            }
        }
    }
    false
}

fn complete(domain: &Domain, project: u32, armed: u32) -> Option<TourFocus> {
    let row = domain.forge.milestone(domain.tours.armed.get(armed)?.work.as_ref()?.task)?;
    if row.project == project && row.ended.as_ref()?.outcome == forge::MilestoneOutcome::Complete {
        Some(work_focus(row.task))
    } else {
        None
    }
}

fn work_focus(task: u64) -> TourFocus {
    TourFocus::Work { tasks: Box::new([task]) }
}
