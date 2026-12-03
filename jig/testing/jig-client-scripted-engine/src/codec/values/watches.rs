//! Wire projections of watches facts (client/domain/testing.md, 4).
use super::super::{bytes, c, facts, problem, try_pieces, w};
use super::{
    wire_accounts, wire_current_call, wire_deployment, wire_inbox, wire_live_call, wire_me, wire_project,
    wire_proposal, wire_settings_document, wire_task, wire_tasks, wire_tree,
};
pub(in crate::codec) fn wire_delivery_value(
    value: &c::Delivery,
    limits: &w::Limits,
) -> Result<w::DeliveryValue, w::Problem> {
    Ok::<_, w::Problem>(match value {
        c::Delivery::Settings(value) => w::DeliveryValue::Settings(wire_settings_document(value)),
        c::Delivery::Project(value) => w::DeliveryValue::Project(wire_project(value, limits)?),
        c::Delivery::Me(value) => w::DeliveryValue::Me(wire_me(value, limits)?),
        c::Delivery::Task(value) => w::DeliveryValue::Task(Box::new(wire_task(value, limits)?)),
        c::Delivery::Proposal(value) => w::DeliveryValue::Proposal(wire_proposal(value, limits)?),
        c::Delivery::Tree(value) => w::DeliveryValue::Tree(wire_tree(value, limits)?),
        c::Delivery::Chips(value) => w::DeliveryValue::Chips(w::Chips {
            rows: try_pieces((value).iter().map(|item| facts::chip(item, limits)), limits)?,
        }),
        c::Delivery::Inbox(value) => w::DeliveryValue::Inbox(wire_inbox(value, limits)?),
        c::Delivery::Summary(value) => w::DeliveryValue::Summary(wire_summary(value)),
        c::Delivery::Tasks(value) => w::DeliveryValue::Tasks(wire_tasks(value, limits)?),
        c::Delivery::Run(_) => return Err(problem()),
        c::Delivery::RunState(value) => w::DeliveryValue::RunState(wire_run_state(value)?),
        c::Delivery::Deployment(value) => w::DeliveryValue::Deployment(wire_deployment(value, limits)?),
        c::Delivery::Terminal(value) => w::DeliveryValue::Terminal(super::wire_terminal(value)),
        c::Delivery::Accounts(value) => w::DeliveryValue::Accounts(wire_accounts(value, limits)?),
    })
}

fn wire_summary(value: &c::ProjectSummary) -> w::ProjectSummary {
    let mut names = skein_lib::List::with_capacity(value.names.len());
    let mut groups = skein_lib::List::with_capacity(value.groups.len());
    for name in &value.names {
        names
            .push(w::SummaryName { name: name.name.clone(), count: name.count, mark: name.mark })
            .expect("one wire name per name");
    }
    for group in &value.groups {
        let on = match &group.on {
            c::SummaryOn::Whom(whom) => w::SummaryOn::Whom(w::SummaryWhom { value: super::wire_whom(whom) }),
            c::SummaryOn::SignOff => w::SummaryOn::SignOff,
            c::SummaryOn::Other => w::SummaryOn::Other,
        };
        groups
            .push(w::SummaryGroup { held: group.held, on, count: group.count, oldest: group.oldest.as_nanos() })
            .expect("one wire group per group");
    }
    w::ProjectSummary { names, queued: value.queued, idle: value.idle, groups }
}

pub(in crate::codec) fn wire_run_state(value: &c::RunState) -> Result<w::RunState, w::Problem> {
    Ok(w::RunState {
        task: value.task,
        attempt: value.attempt,
        committed_turn: value.committed_turn,
        writing: value.writing.as_ref().map(wire_run_text).transpose()?,
        call: value.call.as_ref().map(wire_current_call),
    })
}

pub(in crate::codec) fn wire_run_text(value: &c::RunText) -> Result<w::RunText, w::Problem> {
    Ok(w::RunText {
        attempt: value.attempt,
        began: value.began.as_ref().map(|item| (item).as_nanos()),
        turn: wire_provisional_turn_name(&value.turn),
        from: value.from,
        through: value.through,
        text: bytes::copy_of(value.text.bytes()),
        cut: value.cut,
        call: value.call.as_ref().map(wire_live_call).transpose()?,
        writing: value.writing.as_ref().map(wire_writing_call),
    })
}

pub(in crate::codec) fn wire_provisional_turn_name(value: &c::ProvisionalTurnName) -> w::ProvisionalTurnName {
    w::ProvisionalTurnName { attempt: value.attempt, number: value.number, retry: value.retry }
}

pub(in crate::codec) fn wire_writing_call(value: &c::WritingCall) -> w::WritingCall {
    w::WritingCall {
        id: bytes::copy_of(value.id.bytes()),
        tool: bytes::copy_of(value.tool.bytes()),
        from: value.from,
        through: value.through,
        input: bytes::copy_of(value.input.bytes()),
        cut: value.cut,
    }
}
