//! Decode a start, or one atomic batch (temper/docs/design/domain/agent/tools-start.md, 2).
use crate::calls::{change, named_bool};
use crate::{Problem, json::Value};
use alloc::boxed::Box;
use skein_lib::{Duration, List};
use temper_engine_domain as engine;

// Refuse adjacent members in the order of the call's table, not JSON order.
const MEMBERS: &[&[u8]] = &[
    b"words",
    b"way",
    b"into",
    b"ci",
    b"up_to_date",
    b"approvals",
    b"priority",
    b"deadline",
    b"recipe",
    b"advisor",
    b"agree",
    b"repository",
    b"name",
    b"after",
    b"merge",
    b"repairs",
    b"producer",
    b"llm",
    // The compatibility member is not declared, but keeps its place beside a batch.
    b"questions",
    b"wake",
];

pub(crate) fn decode(value: &Value, models: &[engine::Model]) -> Result<Box<[engine::StartCall]>, Problem> {
    let Some(batch) = value.field(b"batch")? else { return Ok(Box::new([member(value, models)?])) };
    if value.field(b"words")?.is_some() {
        return Err(Problem::Range(b"batch"));
    }
    for &name in MEMBERS {
        if value.field(name)?.is_some() {
            return Err(Problem::BesideStart(name));
        }
    }
    check_members(value, &[b"batch"])?;
    let items = batch.array(b"batch")?;
    if items.is_empty() {
        return Err(Problem::Range(b"batch"));
    }
    let mut starts = List::with_capacity(u32::try_from(items.len()).or(Err(Problem::TooLarge))?);
    for item in items {
        starts.push(member(item, models)?).or(Err(Problem::TooLarge))?;
    }
    Ok(starts.into_boxed())
}

#[expect(clippy::manual_map, reason = "step code matches an optional deadline without closures")]
fn member(value: &Value, models: &[engine::Model]) -> Result<engine::StartCall, Problem> {
    check_members(value, MEMBERS)?;
    let mut call = change(value, models)?;
    call.work.into = positive(value, b"into")?;
    call.work.priority = match value.field(b"priority")? {
        Some(priority) => Some(priority.small(b"priority")?),
        None => None,
    };
    call.work.deadline = match positive(value, b"deadline")? {
        Some(seconds) => Some(Duration::from_secs(seconds)),
        None => None,
    };
    Ok(engine::StartCall {
        call,
        advisor: named_bool(value, b"advisor")?,
        agree: named_bool(value, b"agree")?,
        wake_mark: named_bool(value, b"wake")?.unwrap_or(false),
    })
}

fn check_members(value: &Value, names: &[&[u8]]) -> Result<(), Problem> {
    let Value::Object(members) = value else { return Err(Problem::Type(b"start")) };
    for (name, _) in members {
        if !names.contains(&name.as_ref()) {
            return Err(Problem::ActMember { tool: b"start", member: name.clone() });
        }
    }
    Ok(())
}

fn positive(value: &Value, name: &'static [u8]) -> Result<Option<u64>, Problem> {
    let Some(number) = value.field(name)? else { return Ok(None) };
    match number.number(name)? {
        0 => Err(Problem::Range(name)),
        number => Ok(Some(number)),
    }
}
