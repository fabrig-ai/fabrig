//! A limit its owner raises: the figure the deployment's settings hold, and the work that waited on it.
use crate::D;
use jig_domain_core::settings::Override;
use temper_engine_domain as engine;
use temper_engine_domain_world::kinds;

impl D {
    /// The owner raises the forge limit `member` ("forge.entries", "forge.holds" or "forge.tasks") to `figure`
    /// with a reason, and the deployment takes the durable figure as the service does: the work the limit held
    /// goes on by itself, with no restart and no release.
    pub fn raise_limit(&mut self, member: &str, figure: u32) {
        let key = self.next_key();
        let raised = Override {
            name: member.as_bytes().into(),
            value: u64::from(figure),
            reason: b"room for held work".as_slice().into(),
        };
        kinds::commit_limits(&mut self.world, key, &[raised]);
        let forge = &mut self.world.env.limits.forge;
        match member {
            "forge.entries" => forge.entries = figure,
            "forge.holds" => forge.holds = figure,
            "forge.tasks" => forge.tasks = figure,
            _ => panic!("the kit raises the forge's entries, holds and tasks, not {member}"),
        }
        self.world.send(engine::Event::LimitsRaised);
    }
}
