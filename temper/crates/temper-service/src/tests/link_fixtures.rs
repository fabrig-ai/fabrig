//! The protocol world's settings and concrete channel peer.
pub use temper_service_link_fixtures::{
    assignment_with_settings, encoding, forges, repository, socket_stand_with_limits, worker_agent, worker_settings,
};
pub use temper_service_link_fixtures::{link_peer as worker_peers, link_profiles, link_setup::assignment_limits};

#[path = "fixtures/fitted.rs"]
mod fitted;
pub(crate) use fitted::{BriefAssignment, fit_assignment};
