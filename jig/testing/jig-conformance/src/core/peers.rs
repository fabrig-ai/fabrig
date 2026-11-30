//! Plain peer answers shared by application conformance adapters
//! (`jig/docs/design/domain/testing.md`, 5).
use jig_domain_accounts as accounts;
use jig_domain_core_vocabulary as core;
use jig_domain_link::{Form, Scheme};
use jig_protocol_tools as tools;
use skein_lib::Duration;
use std::collections::BTreeMap;

/// Answer the scripted account component's shared request vocabulary.
#[must_use]
pub fn account(request: accounts::ToComponent, valid: Duration) -> Option<accounts::Event> {
    let answer = match request {
        accounts::ToComponent::Want { account } => {
            accounts::FromComponent::Granted { form: Form::Credential(Scheme::Bearer), account, generation: 1, valid }
        }
        accounts::ToComponent::Close => accounts::FromComponent::Closed,
        accounts::ToComponent::Rejected { .. } | accounts::ToComponent::Release { .. } => return None,
    };
    Some(accounts::Event::Component(answer))
}

/// Build a settled call from a rendered host answer for the application's root.
#[must_use]
pub fn settled_answer(tool: Box<[u8]>, rendered: tools::Rendered) -> core::SettledCall {
    let tools::Rendered { error, text } = rendered;
    core::SettledCall { serial: 0, tool, answer: core::SettledAnswer::Host { error, body: text } }
}

/// The externally visible position of a core-owned restart phase.
pub(crate) fn restart_position(phase: core::start::Phase, connectors: &[u16]) -> Result<Option<u32>, String> {
    use core::start::Phase;
    match phase {
        Phase::LoadCore => Ok(Some(0)),
        Phase::RestoreConnector { connector } => connectors
            .iter()
            .position(|number| *number == connector)
            .map(|index| Some(u32::try_from(index + 1).expect("bounded connectors")))
            .ok_or_else(|| format!("start restored an unconfigured connector {connector}")),
        Phase::LoadInbox
        | Phase::Sweep
        | Phase::Switch
        | Phase::Link
        | Phase::Wires
        | Phase::AdoptRuns
        | Phase::Open => Ok(None),
    }
}

/// Load a committed transcript window in attempt/turn order.
///
/// # Errors
/// Returns an unread window answer when the requested opening turn is missing.
pub fn transcript(
    records: &BTreeMap<core::Key, &core::Record>,
    task: u64,
    from: (u64, u32),
) -> Result<Vec<core::TurnRecord>, core::engine::store::Failure> {
    let mut rows: Vec<_> = records
        .values()
        .filter_map(|record| {
            if let core::Record::Core(core::CoreRecord::Turn(row)) = record
                && row.task == task
                && (row.attempt, row.turn) >= from
            {
                Some(row.clone())
            } else {
                None
            }
        })
        .collect();
    rows.sort_by_key(|row| (row.attempt, row.turn));
    if !rows.first().is_some_and(|row| (row.attempt, row.turn) == from && row.opens_window) {
        return Err(core::engine::store::Failure::Unread);
    }
    Ok(rows)
}
