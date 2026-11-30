//! Deployment file preparation and the look commands' git argument lists (tools/tiers/layers.md, 6).
mod look_git;

mod drive {
    mod deployment {
        pub(super) use temper_client_journeys_tool::{drive::deployment::secret_pair, testing::configuration};
    }
    mod tests {
        mod deployment;
    }
}
