//! Results read in the world's protocol routing, as the answer arrives.
use jig_domain_tasks as tasks;
use jig_protocol_charter as charter;

#[must_use]
pub fn result(outcome: &[u8]) -> tasks::End {
    match read_result(outcome) {
        Some(result) => tasks::End::Finished { result, cancel_delegates: false },
        None => tasks::End::Failed(tasks::Class::Invalid),
    }
}

fn read_result(outcome: &[u8]) -> Option<tasks::TaskResult> {
    match charter::result(outcome).ok()? {
        charter::RunResult::Report { words } => Some(tasks::TaskResult::Report { raised: Box::new([]), words }),
        charter::RunResult::Failure { reason } => Some(tasks::TaskResult::Failure { reason }),
        charter::RunResult::Verdict { label, fields, words } => {
            let code = decimal(&label)?;
            Some(tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: u32::try_from(code).ok()?,
                words,
                fields: fields
                    .into_vec()
                    .into_iter()
                    .map(|field| tasks::ResultField { name: field.name, value: field.value })
                    .collect(),
            })
        }
    }
}

fn decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut number = 0_u64;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u64::from(*byte - b'0'))?;
    }
    Some(number)
}

mod calls;
pub(crate) mod host;
mod json;
mod tools;
pub use calls::Stand;
use skein_lib::Duration;

/// Both owners' declarations in the charter's vocabulary.
#[must_use]
pub fn tools(timeout: Duration) -> Box<[charter::Tool]> {
    jig_protocol_tools::declarations()
        .iter()
        .map(|tool| charter::Tool {
            name: tool.name.into(),
            description: tool.description.into(),
            schema: tool.schema.into(),
            effect: if tool.writes { charter::ToolEffect::Write } else { charter::ToolEffect::Read },
            timeout,
        })
        .chain(tools::declarations(timeout))
        .collect()
}

/// Reports with no observer in the ops worlds need not be played by a fake.
pub(crate) fn observed(output: &jig_ops_domain::Output) -> bool {
    use jig_domain_core::engine::{Peer, application::Out, host::Assemble};
    use jig_ops_domain::Output;
    !matches!(
        output,
        Output::Jig(
            Peer::Application(
                Out::BriefFailed { .. }
                    | Out::Workers(_)
                    | Out::Providers(_)
                    | Out::SettingsRestored { .. }
                    | Out::SettingsBrought(_)
                    | Out::RunSettingsRefused { .. }
                    | Out::SettingsHead { .. }
                    | Out::CaughtUp { .. }
                    | Out::FundingPolicy { .. }
                    | Out::SoleOwner { .. }
                    | Out::FundingPeriod { .. }
                    | Out::Status { .. }
                    | Out::Catalogue { .. }
                    | Out::RequestRefused { .. }
            ) | Peer::Hosting(
                Assemble::Dropped { .. }
                    | Assemble::ProofRestored { .. }
                    | Assemble::ProofDropped { .. }
                    | Assemble::CallRoomRefused { .. }
            )
        )
    )
}
