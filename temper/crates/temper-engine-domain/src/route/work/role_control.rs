//! Root admission calls the standing-role policy using the kept forge.
use super::{Domain, tasks};
use crate::Delegate;
pub(in crate::route) use temper_engine_domain_procedures::role_control::amendment;
pub(in crate::route) fn batch(
    domain: &Domain,
    task: &tasks::RunContext,
    members: &[Delegate],
) -> Option<&'static [u8]> {
    temper_engine_domain_procedures::role_control::batch(&domain.forge, domain.config.forge_connector, task, members)
}
