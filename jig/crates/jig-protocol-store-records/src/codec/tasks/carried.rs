//! Values carried by core rows in their own family (protocol/store/records.md, 1).
use super::{Context, JobSpecs};
use crate::generated::tasks as mapped;
use crate::tasks_v13::{self as wire, Record};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Reader};
type Limits = wire::Limits;

pub fn problem(value: &tasks::Problem, limits: &Limits) -> Result<Box<[u8]>, wire::Problem> {
    let tasks::Problem { task, why, blocked_by, capacity, recipe, deferral: _ } = value;
    let (deferral, deferral_horizon) = deferral_fields(value.deferral_check());
    let deferral_stall = if let Some(tasks::DeferralRefusal::AtStall { stall }) = value.deferral_check() {
        Some(stall.as_nanos())
    } else {
        None
    };
    let blocked_by = if let Some(numbers) = blocked_by {
        let Ok(count) = u32::try_from(numbers.len()) else {
            return Err(wire::paths::TASK_PROBLEM_BLOCKED_BY.problem(skein_codec::Reason::Bound));
        };
        let mut list = List::with_capacity(count);
        for &value in numbers.as_ref() {
            list.push(wire::Number { value }).expect("one output per blocked task");
        }
        Some(list)
    } else {
        None
    };
    wire::TaskProblem {
        task: *task,
        why: mapped::refusal_to_record(why),
        blocked_by,
        capacity: if let Some(capacity) = capacity { Some(mapped::capacity_to_record(capacity)) } else { None },
        recipe: recipe.clone(),
        deferral,
        deferral_horizon,
        deferral_stall,
        deferral_at_not_allowed: value.deferral_check() == Some(tasks::DeferralRefusal::AtNotAllowed),
        deferral_task_not_work: if let Some(tasks::DeferralRefusal::TaskNotWork { task }) = value.deferral_check() {
            Some(task)
        } else {
            None
        },
        deferral_subject: match value.deferral_subject() {
            Some(subject) => Some(Box::from(subject)),
            None => None,
        },
    }
    .encode(limits)
}
pub fn read_problem(bytes: &[u8], limits: &Limits) -> Result<tasks::Problem, wire::Problem> {
    let wire::TaskProblem {
        task,
        why,
        blocked_by,
        capacity,
        recipe,
        deferral,
        deferral_horizon,
        deferral_subject,
        deferral_stall,
        deferral_at_not_allowed,
        deferral_task_not_work,
    } = wire::TaskProblem::decode(limits, &mut Reader::new(bytes))?;
    let why = mapped::refusal_to_domain(why);
    let deferral = if deferral_at_not_allowed {
        Some(tasks::DeferralRefusal::AtNotAllowed)
    } else if let Some(task) = deferral_task_not_work {
        Some(tasks::DeferralRefusal::TaskNotWork { task })
    } else if let Some(stall) = deferral_stall {
        Some(tasks::DeferralRefusal::AtStall { stall: skein_lib::Wall::from_nanos(stall) })
    } else if let Some(horizon) = deferral_horizon {
        Some(tasks::DeferralRefusal::AtHorizon { horizon })
    } else {
        match deferral {
            Some(why) => Some(mapped::deferral_refusal_to_domain(why)),
            None if deferral_subject.is_some() && why == tasks::Refusal::State => {
                Some(tasks::DeferralRefusal::HoldingNotHeld)
            }
            None => None,
        }
    };
    let blocked_by = if let Some(list) = blocked_by {
        let mut numbers = List::with_capacity(list.len());
        for number in list.into_boxed() {
            numbers.push(number.value).expect("one output per blocked task");
        }
        Some(numbers.into_boxed())
    } else {
        None
    };
    let capacity = if let Some(capacity) = capacity { Some(mapped::capacity_to_domain(capacity)) } else { None };
    let mut problem = tasks::Problem { task, why, blocked_by, capacity, recipe, deferral: None };
    problem.set_deferral(deferral, deferral_subject);
    Ok(problem)
}
fn deferral_fields(value: Option<tasks::DeferralRefusal>) -> (Option<wire::DeferralRefusal>, Option<u64>) {
    use tasks::DeferralRefusal as Domain;
    use wire::DeferralRefusal as Kept;
    let Some(value) = value else { return (None, None) };
    let kept = match value {
        Domain::NotOpen { question } => Kept::NotOpen(wire::DeferralQuestion { question }),
        Domain::NotHeld { question } => Kept::NotHeld(wire::DeferralQuestion { question }),
        Domain::NoBound { question } => Kept::NoBound(wire::DeferralQuestion { question }),
        Domain::Words => Kept::Words,
        Domain::Answer { question } => Kept::Answer(wire::DeferralQuestion { question }),
        Domain::Task { task } => Kept::Task(wire::DeferralTask { task }),
        Domain::AtPast => Kept::AtPast,
        Domain::AtBound { question, bound } => {
            Kept::AtBound(wire::DeferralAtBound { question, bound: bound.as_nanos() })
        }
        Domain::Circle { question } => Kept::Circle(wire::DeferralQuestion { question }),
        Domain::AtHorizon { horizon } => return (None, Some(horizon)),
        // A missing subject is carried by deferral_subject with the State refusal.
        // A connector’s ConditionRoom reply does not leave a task problem.
        Domain::HoldingNotHeld
        | Domain::ConditionRoom
        | Domain::AtStall { .. }
        | Domain::AtNotAllowed
        | Domain::TaskNotWork { .. } => return (None, None),
    };
    (Some(kept), None)
}

pub fn end(value: &tasks::End, limits: &Limits) -> Result<Box<[u8]>, wire::Problem> {
    end_with_specs(value, limits, JobSpecs::Undeclared)
}

pub(crate) fn end_with_specs(
    value: &tasks::End,
    limits: &Limits,
    specs: JobSpecs<'_>,
) -> Result<Box<[u8]>, wire::Problem> {
    let context = &mut Context::with_specs(limits, None, specs);
    let value = wire::EndRecord { value: mapped::end_to_record(value, context)? };
    value.encode(limits)
}
pub fn read_end(bytes: &[u8], limits: &Limits) -> Result<tasks::End, wire::Problem> {
    read_end_with_specs(bytes, limits, JobSpecs::Undeclared)
}

pub(crate) fn read_end_with_specs(
    bytes: &[u8],
    limits: &Limits,
    specs: JobSpecs<'_>,
) -> Result<tasks::End, wire::Problem> {
    let context = &mut Context::with_specs(limits, None, specs);
    let value = wire::EndRecord::decode(&context.read_limits(), &mut Reader::new(bytes))?;
    mapped::end_to_domain(value.value, context)
}
pub fn phase(value: &tasks::Phase, limits: &Limits) -> Result<Box<[u8]>, wire::Problem> {
    phase_with_specs(value, limits, JobSpecs::Undeclared)
}

pub(crate) fn phase_with_specs(
    value: &tasks::Phase,
    limits: &Limits,
    specs: JobSpecs<'_>,
) -> Result<Box<[u8]>, wire::Problem> {
    let context = &mut Context::with_specs(limits, None, specs);
    let value = wire::PhaseRecord { value: mapped::phase_to_record(value, context)? };
    value.encode(limits)
}
pub fn read_phase(bytes: &[u8], limits: &Limits) -> Result<tasks::Phase, wire::Problem> {
    read_phase_with_specs(bytes, limits, JobSpecs::Undeclared)
}

pub(crate) fn read_phase_with_specs(
    bytes: &[u8],
    limits: &Limits,
    specs: JobSpecs<'_>,
) -> Result<tasks::Phase, wire::Problem> {
    let context = &mut Context::with_specs(limits, None, specs);
    let value = wire::PhaseRecord::decode(&context.read_limits(), &mut Reader::new(bytes))?;
    mapped::phase_to_domain(value.value, context)
}
pub fn change(value: &tasks::Change, limits: &Limits) -> Result<Box<[u8]>, wire::Problem> {
    let value = wire::ChangeRecord { value: mapped::change_to_record(value) };
    value.encode(limits)
}
pub fn read_change(bytes: &[u8], limits: &Limits) -> Result<tasks::Change, wire::Problem> {
    let value = wire::ChangeRecord::decode(limits, &mut Reader::new(bytes))?;
    Ok(mapped::change_to_domain(value.value))
}
