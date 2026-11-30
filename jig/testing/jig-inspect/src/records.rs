//! The core's structured task waits, checked against the adapter's waits
//! (jig/docs/design/domain/testing-fakes.md, 1.1).

use jig_domain_core::{AtBound, Bound, Core, Timer, Wait as Record, WaitKind, WaitObject};
use jig_domain_people::EntryKind;
use jig_domain_tasks::{Escalation, EscalationHolder, Party, Phase, QuestionDeferral, TaskRecord};
use skein_lib::Wall;
use skein_world::inspect::{Inspection, Moment, Wait, Wake};

/// Check the live tasks' records at a quiet point. `wall` is the greatest wall
/// reading the world has given the core; a record's bound arms nothing.
pub fn records(core: &Core, moment: Moment, wall: Wall) -> Result<(), String> {
    let outcome_wall = core.inspection_wall();
    let withheld = core.inspection_timer_withheld(Timer::Tasks) || core.inspection_timer_withheld(Timer::WaitBounds);
    let mut after = None;
    let mut adapter = Inspection::new("jig", crate::KINDS);
    while let Some(row) = core.tasks.inspection_task_after(after) {
        after = Some(row.number);
        adapter.reset();
        if !matches!(row.phase, Phase::Closing(_)) {
            crate::waits::task(&core.tasks, Some(core), row, &mut adapter);
        }
        let held_at_holder = matches!(row.escalation, Escalation::Waiting { .. });
        let facts = core.inspection_wait_facts(row);
        check_records(row.number, adapter.waits(), &facts, held_at_holder, moment, wall, |kind| core.wait_floor(kind))?;
        for fact in &facts {
            check_deferral(core, row, fact, moment)?;
        }
        if !withheld {
            check_due_outcomes(row.number, &facts, outcome_wall, moment, || {
                matches!(row.phase, Phase::Held { .. }) || core.inspection_wait_hold_pending(row.number)
            })?;
        }
    }
    Ok(())
}

fn check_deferral(core: &Core, row: &TaskRecord, wait: &Record, moment: Moment) -> Result<(), String> {
    let number = match wait.object {
        WaitObject::Question { number, .. }
        | WaitObject::Entry { kind: EntryKind::Question { message: number }, .. } => Some(number),
        _ => None,
    };
    let expected = number.and_then(|number| held_deferral(core, row, number));
    let actual = wait.deferral.as_ref().map(|deferral| (deferral.until, &*deferral.words, deferral.since));
    let expected = expected.map(|deferral| (deferral.until, &*deferral.words, deferral.since));
    if actual != expected {
        return Err(finding(
            row.number,
            moment,
            &format!("{} {:?}: deferral {actual:?}, holding has {expected:?}", name(wait.kind), wait.object),
        ));
    }
    Ok(())
}

// Use the holding, not the wait projection or the offer's context.
fn held_deferral<'a>(core: &'a Core, row: &'a TaskRecord, number: u64) -> Option<&'a QuestionDeferral> {
    let credit = row.questions.iter().find(|credit| credit.number == number)?;
    let holding = if let Some(offer) = &credit.offer {
        let EscalationHolder::Task(_) = offer.holder else { return None };
        offer.holding.as_ref()
    } else {
        let Party::Task(holder) = credit.answerer else { return None };
        core.tasks
            .task(holder)?
            .question_lines
            .iter()
            .find(|line| line.message == number && line.answer.is_none())?
            .holding
            .as_ref()
    }?;
    holding.deferral.as_ref()
}

/// Judge one task's snapshot. Closing and batch waits are not inputs; they
/// describe settlement and admission, not a live task's own waits.
pub fn check_records(
    task: u64,
    waits: &[Wait],
    records: &[Record],
    held_at_holder: bool,
    moment: Moment,
    wall: Wall,
    floor: impl Fn(WaitKind) -> Option<Wall>,
) -> Result<(), String> {
    let live_delegates = waits.iter().any(|wait| wait.kind == "on its delegates" && live_tasks(wait).next().is_some());
    for wait in waits {
        if let Some(missing) = missing(wait, records, held_at_holder, live_delegates) {
            return Err(finding(task, moment, &format!("{}: missing {missing}", wait.kind)));
        }
    }
    for record in records {
        let since = record.since.as_nanos();
        let problem = if record.since > wall {
            format!("since {since} ns is after the moment's wall time {} ns", wall.as_nanos())
        } else if let Some(floor) = floor(record.kind)
            && record.since < floor
        {
            format!("since {since} ns is before its floor {} ns", floor.as_nanos())
        } else if let Bound::At { at, .. } = record.bound
            && at < record.since
        {
            format!("bound {} ns is before its since {since} ns", at.as_nanos())
        } else {
            // A missing bound already carries a reason in Bound::None.
            continue;
        };
        return Err(finding(task, moment, &format!("{} {:?}: {problem}", name(record.kind), record.object)));
    }
    Ok(())
}

/// Whether the component takes one task's outcomes at their bounds now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taking {
    Now,
    Held,
    Withheld,
}

/// At a quiet point, no bound before the component's last wall reading
/// may stand untaken unless it is overdue, has become a hold, or is withheld.
pub fn check_outcomes(task: u64, records: &[Record], wall: Wall, taking: Taking, moment: Moment) -> Result<(), String> {
    if taking == Taking::Withheld {
        return Ok(());
    }
    check_due_outcomes(task, records, wall, moment, || taking == Taking::Held)
}

fn check_due_outcomes(
    task: u64,
    records: &[Record],
    wall: Wall,
    moment: Moment,
    held: impl Fn() -> bool,
) -> Result<(), String> {
    for record in records {
        let Bound::At { at, then } = record.bound else { continue };
        if at >= wall {
            continue;
        }
        let outcome = match then {
            AtBound::Overdue => continue,
            AtBound::Hold if held() => continue,
            AtBound::Hold => "hold",
            AtBound::PassUp => "pass up",
            AtBound::GiveUp => "give up",
        };
        return Err(finding(
            task,
            moment,
            &format!(
                "{} {:?}: passed its bound {} ns without taking {outcome}",
                name(record.kind),
                record.object,
                at.as_nanos()
            ),
        ));
    }
    Ok(())
}

fn finding(task: u64, moment: Moment, what: &str) -> String {
    Inspection::new("jig", crate::KINDS).finding(moment, &format!("task {task}"), what)
}

fn live_tasks(wait: &Wait) -> impl Iterator<Item = u64> + '_ {
    wait.wakes.iter().filter_map(|wake| match wake {
        Wake::Waiter(waiter) => waiter.strip_prefix("task ")?.parse().ok(),
        Wake::Ended(_) | Wake::Party(_) | Wake::Timer(_) => None,
    })
}

fn missing(wait: &Wait, records: &[Record], held_at_holder: bool, live_delegates: bool) -> Option<String> {
    let kind = wait.kind.strip_suffix(", with no deadline armed").unwrap_or(&wait.kind);
    let has = |kind| records.iter().any(|record| record.kind == kind);
    let party = |accept: fn(EntryKind) -> bool| {
        records.iter().any(|record| {
            matches!(record, Record { kind: WaitKind::Party, object: WaitObject::Entry { kind, .. }, .. } if accept(*kind))
        })
    };
    let expected = match kind {
        "on its dependencies" | "on its delegates" => {
            let expected = if kind == "on its dependencies" { WaitKind::Dependency } else { WaitKind::Delegate };
            return live_tasks(wait)
                .find(|target| {
                    !records.iter().any(|record| record.kind == expected && record.object == WaitObject::Task(*target))
                })
                .map(|target| format!("{} record for task {target}", name(expected)));
        }
        "in a resource's queue" if !has(WaitKind::Resource) => "resource record",
        "on its requester" if !has(WaitKind::Question) && !party(|kind| matches!(kind, EntryKind::Question { .. })) => {
            "question record"
        }
        "on a person's answer" if !party(|kind| matches!(kind, EntryKind::PersonTask)) => {
            "party record for the person task"
        }
        "on its proposal's decision" if !party(|kind| matches!(kind, EntryKind::Proposal { .. })) => {
            "party record for the proposal"
        }
        kind if kind.starts_with("held:")
            && held_at_holder
            && kind != "held: placed"
            && !party(|kind| matches!(kind, EntryKind::Escalation { .. })) =>
        {
            "party record for the escalation"
        }
        "on a watch" | "on a timer" | "on its party" | "paced"
            if !live_delegates
                && !records.iter().any(|record| {
                    matches!(
                        record.kind,
                        WaitKind::News | WaitKind::Step | WaitKind::Room | WaitKind::Turn | WaitKind::SignOff
                    )
                }) =>
        {
            "news or procedure wait record"
        }
        "backing off" if !has(WaitKind::Account) => "account record",
        "suspended" if !has(WaitKind::Host) => "host record",
        _ => return None,
    };
    Some(expected.into())
}

fn name(kind: WaitKind) -> &'static str {
    match kind {
        WaitKind::Party => "party",
        WaitKind::Question => "question",
        WaitKind::Dependency => "dependency",
        WaitKind::Resource => "resource",
        WaitKind::Account => "account",
        WaitKind::Host => "host",
        WaitKind::Delegate => "delegate",
        WaitKind::News => "news",
        WaitKind::Step => "step",
        WaitKind::Room => "room",
        WaitKind::Turn => "turn",
        WaitKind::SignOff => "sign-off",
    }
}
