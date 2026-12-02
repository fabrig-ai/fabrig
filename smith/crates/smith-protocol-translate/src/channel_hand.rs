//! Checked saved answers at agent admission (smith/docs/design/protocol/channel.md, section 5).
use crate::generated::channel;
use skein_codec::Reason;
use skein_lib::List;
use smith_channel::v14 as wire;
use smith_domain::run;

pub(crate) fn delivery_to_domain(value: wire::Delivery) -> Result<run::Delivery, wire::Problem> {
    Ok(match value {
        wire::Delivery::Delivered(delivered) => run::Delivery::Delivered(delivered_to_domain(delivered)?),
        wire::Delivery::Nothing => run::Delivery::Nothing(None),
        wire::Delivery::NothingExplained(why) => run::Delivery::Nothing(Some(
            run::NothingWhy::new(why.explanation)
                .ok_or(wire::paths::NOTHING_WHY_EXPLANATION.problem(Reason::Malformed))?,
        )),
        wire::Delivery::Refused(refusal) => run::Delivery::Refused(delivery_refusal_to_domain(refusal)?),
        wire::Delivery::Failed(failure) => run::Delivery::Failed(delivery_failure_to_domain(failure)),
        wire::Delivery::Stale => run::Delivery::Stale,
    })
}

fn delivered_to_domain(record: wire::Delivered) -> Result<run::Delivered, wire::Problem> {
    let rows = record.receipts;
    let mut receipts = List::with_capacity(rows.len());
    let path = wire::paths::DELIVERED_RECEIPTS;
    for row in rows.into_boxed() {
        let receipt = run::Receipt::new(row.directory, row.text).ok_or(path.problem(Reason::Malformed))?;
        receipts.push(receipt).or(Err(path.problem(Reason::Bound)))?;
    }
    run::Delivered::new(receipts.into_boxed()).ok_or(path.problem(Reason::Malformed))
}

fn delivery_refusal_to_domain(record: wire::DeliveryRefusal) -> Result<run::DeliveryRefusal, wire::Problem> {
    let marker = match record.marker {
        Some(marker) => Some(
            run::Marker::new(marker.directory, marker.path)
                .ok_or(wire::paths::DELIVERY_REFUSAL_MARKER.problem(Reason::Malformed))?,
        ),
        None => None,
    };
    run::DeliveryRefusal::new(marker, record.explanation)
        .ok_or(wire::paths::DELIVERY_REFUSAL_EXPLANATION.problem(Reason::Malformed))
}

fn delivery_failure_to_domain(record: wire::DeliveryFailure) -> run::DeliveryFailure {
    run::DeliveryFailure {
        directory: record.directory,
        reason: channel::delivery_reason_to_domain(record.reason),
        diagnostic: run::Diagnostic::new(&record.diagnostic, record.dropped),
    }
}

pub(crate) fn host_reply_to_domain(record: wire::HostReply) -> Result<run::HostAnswer, wire::Problem> {
    run::HostAnswer::new(record.text, record.error).ok_or(wire::paths::HOST_REPLY_TEXT.problem(Reason::Bound))
}

/// Project the agent's named program-speed refusal to the channel's `llm` reason.
pub(crate) fn invalid_start_to_record(value: &run::Invalid) -> wire::InvalidStart {
    use crate::generated::channel as mapped;
    use run::Invalid;
    use wire::InvalidStart;

    match value {
        Invalid::CharterVersion => InvalidStart::CharterVersion,
        Invalid::MalformedCharter => InvalidStart::MalformedCharter,
        Invalid::Activation => InvalidStart::Activation,
        Invalid::Window => InvalidStart::Window,
        Invalid::Conventions => InvalidStart::Conventions,
        Invalid::TooLarge => InvalidStart::TooLarge,
        Invalid::Workspace => InvalidStart::Workspace,
        Invalid::Grants => InvalidStart::Grants,
        Invalid::Outcome => InvalidStart::Outcome,
        Invalid::Budget(reason) => {
            InvalidStart::Budget(wire::BudgetRefusalValue { value: mapped::budget_refusal_to_record(reason) })
        }
        Invalid::Price(rate) => InvalidStart::Price(wire::PriceRateValue { value: mapped::price_rate_to_record(rate) }),
        Invalid::Llm | Invalid::ProgramSpeed { .. } => InvalidStart::Llm,
        Invalid::Conversation => InvalidStart::Conversation,
        Invalid::Endpoint => InvalidStart::Endpoint,
        Invalid::Messages => InvalidStart::Messages,
        Invalid::HostPart { bound } => InvalidStart::HostPart(wire::WindowBound { bound: *bound }),
        Invalid::Room { bound } => InvalidStart::Room(wire::WindowBound { bound: *bound }),
        Invalid::Effort => InvalidStart::Effort,
        Invalid::Ripgrep => InvalidStart::Ripgrep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_host_reply_at_the_stock_payload_stays_whole() {
        // smith/docs/design/protocol/limits-derivation.md, 1.10: stock tool payload.
        const HOST_REPLY_BYTES: usize = 106_464;
        let mut text = skein_lib::bytes::zeroed(HOST_REPLY_BYTES);
        text.fill(b'x');
        let saved = wire::SavedReply::Host(wire::HostReply { text: text.clone(), error: true });
        let answer = channel::saved_reply_to_domain(saved).expect("saved reply fits the vocabulary");
        let smith_domain::Answered::Host(answer) = answer else { panic!("a saved host answer") };
        assert_eq!(answer.into_parts(), (text, true));
    }
}
