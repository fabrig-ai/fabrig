//! Temper's stock run names (temper/docs/design/protocol/configuration/engine.md, 9).
use alloc::boxed::Box;
use jig_domain_core::RunNames;
use jig_domain_core_vocabulary::documents::summary::AgentRunNames;
use skein_lib::bytes;

/// The startup map of run names for stock charters.
#[must_use]
pub fn agent_run_names() -> Box<[AgentRunNames]> {
    Box::new([AgentRunNames {
        charter: bytes::copy_of(b"goal"),
        runs: RunNames { first: bytes::copy_of(b"designer"), later: bytes::copy_of(b"coordinator") },
    }])
}
