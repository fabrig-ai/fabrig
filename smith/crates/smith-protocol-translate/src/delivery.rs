//! Settled delivery translation (smith/docs/design/protocol/channel.md, section 5).
use crate::{Error, channel_hand};
use smith_domain::run;

/// Decode a settled delivery into its bounded domain value.
pub fn saved_delivery(source: smith_channel::Delivery) -> Result<run::Delivery, Error> {
    channel_hand::delivery_to_domain(source).or(Err(Error::InvalidSavedAnswer))
}
