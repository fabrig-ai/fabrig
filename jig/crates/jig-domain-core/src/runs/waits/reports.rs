//! Connector wait reports (jig/docs/design/domain/engine/waits.md, 6).
use crate::engine::Request;
use crate::{Bound, Core, Figures, Limits, Output, ReportRefusal, Reported, ReportedBound, Wait, WaitKind, WaitObject};
use jig_domain_contract as contract;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, List, Queue, Wall};

pub(crate) fn report(
    core: &mut Core,
    env: &Env<Limits>,
    connector: u16,
    task: u64,
    waits: List<Reported>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if let Err(why) = admit(core, connector, task, waits.as_slice()) {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Procedures(contract::procedures::Ask::WaitsRefused { task, why }),
        )));
        return out;
    }
    if waits.is_empty() {
        if !core.waits.discard_report(task) {
            return out;
        }
    } else {
        if let Some(previous) = core.waits.report(task)
            && previous == waits.as_slice()
        {
            return out;
        }
        let mut report = waits.into_boxed();
        for wait in &mut report {
            core.set_wait_floor(wait.kind, env.wall);
            if let WaitObject::Procedure { things, .. } = &mut wait.object {
                *things = List::from_boxed(things.to_boxed());
            }
        }
        core.waits.keep_report(task, report);
    }
    core.waits.alarms_mut().changed(task);
    core.touch_task_number(&env.limits, task);
    let row = core.tasks.task(task).expect("the report names a live task");
    tell_procedure(core, row, &mut out);
    out
}

/// The same sign-off report is visible only while its procedure is idle.
/// A task save can change that, or change the deadline a report uses.
pub(crate) fn task_saved(core: &Core, task: u64, out: &mut Queue<Output>) {
    let Some(report) = core.waits.report(task) else { return };
    let Some(row) = core.tasks.task(task) else { return };
    for wait in report {
        if wait.kind == WaitKind::SignOff {
            tell_procedure(core, row, out);
            return;
        }
    }
}

// Only a procedure's owner gets the task's full wait facts. A topic lets a connector report, not read them.
fn tell_procedure(core: &Core, row: &tasks::TaskRecord, out: &mut Queue<Output>) {
    let tasks::Executor::Procedure { connector, .. } = row.executor() else { return };
    let task = row.number;
    let waits = core.inspection_wait_facts(row);
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Procedures(contract::procedures::Ask::WaitsChanged { task, waits }),
    )));
}

fn admit(core: &Core, connector: u16, task: u64, waits: &[Reported]) -> Result<(), ReportRefusal> {
    let Some(row) = core.tasks.task(task) else { return Err(ReportRefusal::NotLive) };
    if let tasks::Phase::Ended(_) = row.phase {
        return Err(ReportRefusal::NotLive);
    }
    match row.executor() {
        tasks::Executor::Procedure { connector: owner, .. } => {
            if owner != connector {
                return Err(ReportRefusal::WrongConnector);
            }
        }
        tasks::Executor::Agent { .. } => {
            if !holds_topic(row, connector) {
                return Err(ReportRefusal::NotProcedure);
            }
        }
        tasks::Executor::Person(_) | tasks::Executor::Job { .. } => return Err(ReportRefusal::NotProcedure),
    }
    check_report(waits, core.config.wait_limits().waits)
}

fn holds_topic(row: &tasks::TaskRecord, connector: u16) -> bool {
    for subscription in &row.subscriptions {
        match subscription.kind {
            tasks::SubscriptionKind::Topic { connector: owner, .. } => {
                if owner == connector {
                    return true;
                }
            }
            tasks::SubscriptionKind::Task { .. } | tasks::SubscriptionKind::Timer { .. } => {}
        }
    }
    false
}

/// Check what a connector's replacement report may hold, independent of its task.
pub fn check_report(waits: &[Reported], figures: Figures) -> Result<(), ReportRefusal> {
    if waits.len() > 4 {
        return Err(ReportRefusal::TooManyWaits);
    }
    for wait in waits {
        match wait.kind {
            WaitKind::Step | WaitKind::Room | WaitKind::SignOff => {
                let WaitObject::Procedure { things, .. } = &wait.object else {
                    return Err(ReportRefusal::WrongKindOrObject);
                };
                if things.len() > 4 {
                    return Err(ReportRefusal::TooManyThings);
                }
            }
            WaitKind::Turn => {
                let WaitObject::Task(_) = wait.object else { return Err(ReportRefusal::WrongKindOrObject) };
            }
            WaitKind::Party
            | WaitKind::Question
            | WaitKind::Dependency
            | WaitKind::Resource
            | WaitKind::Account
            | WaitKind::Host
            | WaitKind::Delegate
            | WaitKind::News => {
                return Err(ReportRefusal::WrongKindOrObject);
            }
        }
        if let ReportedBound::Figure(_) = wait.bound
            && figure(figures, wait.kind).is_none()
        {
            return Err(ReportRefusal::NoFigure);
        }
    }
    Ok(())
}

const fn figure(figures: Figures, kind: WaitKind) -> Option<Duration> {
    match kind {
        WaitKind::Step => Some(figures.step),
        WaitKind::Room => Some(figures.room),
        WaitKind::SignOff => Some(figures.sign_off),
        WaitKind::Party
        | WaitKind::Question
        | WaitKind::Dependency
        | WaitKind::Resource
        | WaitKind::Account
        | WaitKind::Host
        | WaitKind::Delegate
        | WaitKind::News
        | WaitKind::Turn => None,
    }
}

/// Make a record from an admitted report's wait. The caller already floored `since`.
#[must_use]
pub fn reported_wait(task: u64, wait: &Reported, since: Wall, figures: Figures, deadline: Option<Wall>) -> Wait {
    let bound = match wait.bound {
        ReportedBound::At { at, then } => Bound::At { at, then },
        ReportedBound::None(why) => Bound::None(why),
        ReportedBound::Figure(then) => {
            let figure = figure(figures, wait.kind).expect("admitted figure kind");
            super::own::clock(since, figure, deadline, then)
        }
    };
    let bound = super::own::not_before(bound, since);
    Wait { task, kind: wait.kind, object: wait.object.clone(), since, bound, hears: None, deferral: None }
}
