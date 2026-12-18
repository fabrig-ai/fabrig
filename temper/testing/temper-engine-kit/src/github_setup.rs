//! The setup URL as GitHub sends it after an organization member's request, which is not an installation.
use crate::{Browser, D};
use temper_engine_domain_forge_setup::setup::Visit;

impl D {
    /// GitHub sends the browser back to the forge's setup URL with a member's request (not an installation) and the
    /// state of the link they followed: what the browser is answered.
    pub fn visit_setup_request(&mut self, forge: u16, state: &[u8]) -> Browser {
        let visit = Visit::Setup { installation: None, state: Some(state.into()), request: true };
        let call = self.world.github_visit(forge, visit);
        self.run_until_quiet();
        self.world.github_browsed(call).expect("the browser was answered")
    }
}
