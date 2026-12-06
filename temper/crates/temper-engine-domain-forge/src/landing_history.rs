//! Round transitions, per member (temper/docs/design/domain/landing-history.md, 2.2, 3.2–3.3).
use crate::{Domain, LandingRow, Request, history, preparation::Prepared};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Wall};
use temper_engine_domain_forge_landing as policy;

fn step(row: &LandingRow, member: &policy::Member, what: history::What) -> history::Step {
    history::Step {
        what,
        landing: Some(history::InLanding {
            task: row.landing.task,
            round: member.round.unwrap_or(row.landing.preparation).max(1),
            unit: member.unit,
        }),
        head: None,
        base: None,
        operation: history::Operation::Of(row.landing.task),
        attempt: u32::from(row.landing.preparation.max(1)),
        source_at: None,
        destination: None,
    }
}

fn round(d: &mut Domain, wall: Wall, row: &LandingRow, cause: history::RoundCause, out: &mut Queue<Request>) {
    for member in &row.landing.members {
        if member.base.is_none()
            || member.landed.is_some()
            || member.round.unwrap_or(row.landing.preparation) != row.landing.preparation
        {
            continue;
        }
        let mut event = step(row, member, history::What::RoundEnded { cause });
        event.base = member.base;
        d.write_event(wall, member.change, event, out);
    }
}

fn formed(d: &mut Domain, wall: Wall, row: &LandingRow, out: &mut Queue<Request>) {
    let mut members = List::uncapped();
    for member in &row.landing.members {
        if member.left.is_none()
            && member.base.is_some()
            && member.round.unwrap_or(row.landing.preparation) == row.landing.preparation
        {
            members
                .push(history::Member {
                    change: member.change,
                    unit: member.unit,
                    head: member.head.expect("round head"),
                })
                .expect("admitted round members");
        }
    }
    let members = members.into_boxed();
    let mut place = 0_u16;
    for member in &row.landing.members {
        if member.left.is_some()
            || member.base.is_none()
            || member.round.unwrap_or(row.landing.preparation) != row.landing.preparation
        {
            continue;
        }
        place = place.checked_add(1).expect("bounded stack");
        if row.landing.preparation == 1 {
            let mut event = step(
                row,
                member,
                history::What::Joined { line: history::Line::Landing, place: Some(u32::from(place)), priority: None },
            );
            event.head = member.head;
            d.write_event(wall, member.change, event, out);
        }
        let mut event = step(row, member, history::What::Formed { members: members.clone(), place });
        event.head = member.head;
        event.base = member.base;
        d.write_event(wall, member.change, event, out);
    }
}

fn settled(d: &mut Domain, wall: Wall, before: &LandingRow, after: &LandingRow, out: &mut Queue<Request>) {
    for (old, member) in before.landing.members.iter().zip(&after.landing.members) {
        if old.candidate.is_none()
            && member.candidate.is_some()
            && let Some(settled) = &member.settled
            && settled.count != 0
        {
            let with = if settled.earlier { history::With::Earlier } else { history::With::Branch };
            let mut event = step(after, member, history::What::Settled { with, files: settled.count });
            event.destination = crate::change_history::destination(&after.landing.branch);
            event.head = member.head;
            event.base = member.base;
            d.write_event(wall, member.change, event, out);
        }
    }
}

fn departed(
    d: &mut Domain,
    wall: Wall,
    before: &LandingRow,
    after: &LandingRow,
    outcomes: &[Prepared],
    out: &mut Queue<Request>,
) {
    for (index, (old, member)) in before.landing.members.iter().zip(&after.landing.members).enumerate() {
        if old.left.is_some() {
            continue;
        }
        let Some(cause) = member.left else { continue };
        let with = match cause {
            policy::Leave::Conflict => Some((history::With::Branch, policy::Outcome::Conflict)),
            policy::Leave::EarlierConflict => Some((history::With::Earlier, policy::Outcome::EarlierConflict)),
            policy::Leave::HeadMoved { .. }
            | policy::Leave::Cancelled
            | policy::Leave::Held
            | policy::Leave::Refused { .. }
            | policy::Leave::Failed { .. }
            | policy::Leave::Blamed { .. }
            | policy::Leave::TemperDir { .. }
            | policy::Leave::Unit { .. }
            | policy::Leave::Dependency { .. } => None,
        };
        if let Some((with, outcome)) = with {
            let mut left = None;
            for prepared in outcomes {
                if usize::from(prepared.member) == index && prepared.outcome == outcome {
                    left = prepared.left;
                    break;
                }
            }
            let mut event = step(before, old, history::What::Conflict { with, files: 0, left });
            event.destination = crate::change_history::destination(&before.landing.branch);
            event.operation = history::Operation::Own;
            event.head = old.head;
            event.base = old.base;
            d.write_event(wall, member.change, event, out);
        }
        let mut event = step(
            before,
            old,
            history::What::Departed { line: history::Line::Landing, cause: history::Departure::Landing(cause) },
        );
        // Membership starts in the first round, even when it ends in a later one.
        event.attempt = 1;
        event.head = old.head;
        d.write_event(wall, member.change, event, out);
    }
}

fn held(d: &mut Domain, wall: Wall, row: &LandingRow, reason: &[u8], out: &mut Queue<Request>) {
    for member in &row.landing.members {
        if member.left.is_some() || member.round.unwrap_or(row.landing.preparation) != row.landing.preparation {
            continue;
        }
        let open = landing_hold(d, member.change);
        if open.is_some() {
            continue;
        }
        let mut event = step(
            row,
            member,
            history::What::Held {
                on: history::On::Landing,
                reason: Box::from(reason),
                by: Some(history::By::Task(row.landing.task)),
            },
        );
        event.operation = history::Operation::Own;
        if let Some(number) = d.write_event(wall, member.change, event, out) {
            hold_start(d, member.change, Some(number), out);
        }
    }
}
fn landing_hold(d: &Domain, change: u64) -> Option<u64> {
    d.change(change)?.history?.landing_held
}
fn hold_start(d: &mut Domain, change: u64, number: Option<u64>, out: &mut Queue<Request>) {
    let row = d.changes.get_mut(&change).expect("member change");
    row.history.as_mut().expect("written history").landing_held = number;
    let row = row.clone();
    crate::domain::save_change(d, out, row);
}
fn released(d: &mut Domain, wall: Wall, row: &LandingRow, reason: &[u8], out: &mut Queue<Request>) {
    for member in &row.landing.members {
        let Some(number) = landing_hold(d, member.change) else { continue };
        let mut event = step(
            row,
            member,
            history::What::Released { on: history::On::Landing, reason: Box::from(reason), by: None },
        );
        event.operation = history::Operation::Of(number);
        event.attempt = 0;
        d.write_event(wall, member.change, event, out);
        hold_start(d, member.change, None, out);
    }
}

fn ended(d: &mut Domain, wall: Wall, after: &LandingRow, outcome: history::LandingOutcome, out: &mut Queue<Request>) {
    let mut any = false;
    for member in &after.landing.members {
        if member.left.is_none() && member.round.unwrap_or(after.landing.preparation) == after.landing.preparation {
            any = true;
            d.write_event(wall, member.change, step(after, member, history::What::LandingEnded { outcome }), out);
        }
    }
    if !any && let Some(index) = after.landing.last_left {
        let member = after.landing.members.get(usize::from(index)).expect("last leave");
        d.write_event(wall, member.change, step(after, member, history::What::LandingEnded { outcome }), out);
    }
}

pub(crate) fn transition(
    d: &mut Domain,
    wall: Wall,
    before: &LandingRow,
    after: &LandingRow,
    outcomes: &[Prepared],
    out: &mut Queue<Request>,
) {
    settled(d, wall, before, after, out);
    departed(d, wall, before, after, outcomes, out);
    if after.landing.preparation != before.landing.preparation {
        formed(d, wall, after, out);
    }
    if before.landing.round.ending.is_none()
        && let Some(ending) = after.landing.round.ending
        && ending != policy::RoundEnd::Cut
    {
        let cause = match ending {
            policy::RoundEnd::Stale => history::RoundCause::Stale,
            policy::RoundEnd::Leave | policy::RoundEnd::Conflict => history::RoundCause::Left,
            policy::RoundEnd::Cut => history::RoundCause::Cut,
        };
        round(d, wall, before, cause, out);
    }
    if before.landing.round.ending == Some(policy::RoundEnd::Cut) && after.landing.round.ending.is_none() {
        for (old, member) in before.landing.members.iter().zip(&after.landing.members) {
            if old.base.is_some()
                && old.landed.is_none()
                && old.round.unwrap_or(before.landing.preparation) == before.landing.preparation
                && (old.candidate.is_some() && member.candidate.is_none()
                    || after.landing.preparation != before.landing.preparation
                    || after.landing.phase == policy::Phase::Landed)
            {
                let mut event = step(before, old, history::What::RoundEnded { cause: history::RoundCause::Cut });
                event.base = old.base;
                d.write_event(wall, old.change, event, out);
            }
        }
    }
    for (old, member) in before.landing.members.iter().zip(&after.landing.members) {
        if old.landed.is_none() && member.landed.is_some() && old.candidate.is_some() {
            let mut event = step(before, old, history::What::RoundEnded { cause: history::RoundCause::Turned });
            event.base = old.base;
            d.write_event(wall, old.change, event, out);
        }
    }
    if let policy::Phase::Held { .. } = after.landing.phase {
        let reason = d.landing_hold_reason(after).unwrap_or(Box::new([]));
        held(
            d,
            wall,
            after,
            reason.get(..usize::try_from(history::REASON_BYTES).expect("reason bound")).unwrap_or(&reason),
            out,
        );
    } else if let policy::Phase::Held { .. } = before.landing.phase {
        let reason = d.landing_hold_reason(before).unwrap_or(Box::new([]));
        released(
            d,
            wall,
            before,
            reason.get(..usize::try_from(history::REASON_BYTES).expect("reason bound")).unwrap_or(&reason),
            out,
        );
    }
    if after.landing.phase == policy::Phase::Cancelled
        && before.landing.preparation != 0
        && before.landing.phase != policy::Phase::Cancelled
        && before.landing.phase != policy::Phase::Landed
    {
        if before.landing.round.ending.is_none() {
            round(d, wall, before, history::RoundCause::Cancelled, out);
        }
        ended(d, wall, after, history::LandingOutcome::Cancelled, out);
    } else if after.landing.phase == policy::Phase::Landed && before.landing.phase != policy::Phase::Landed {
        ended(d, wall, after, history::LandingOutcome::Done, out);
    }
}
