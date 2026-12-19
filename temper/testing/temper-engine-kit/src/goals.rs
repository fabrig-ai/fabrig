//! What a goal's story asks of the forge beside its work: a pull's title and body as the forge shows them, and a
//! refusal that does not pass.
use crate::D;
use skein_fake_forge_domain::api as raw;
use temper_engine_forge_world as forge_world;

impl D {
    /// The title the home repository's forge shows for the pull `number`.
    #[must_use]
    pub fn pull_title(&self, number: u64) -> Box<[u8]> {
        let read = raw::Read::Item { number, after: 0, since: None };
        match self.world.fake.inspect(&self.world.fake_env.limits, b"org/repo", &read) {
            Ok(raw::Answer::Item { item, .. }) => item.title,
            other => panic!("no item {number}: {other:?}"),
        }
    }

    /// The body the home repository's forge shows for the pull `number`.
    #[must_use]
    pub fn pull_body(&self, number: u64) -> Box<[u8]> {
        let read = raw::Read::Item { number, after: 0, since: None };
        match self.world.fake.inspect(&self.world.fake_env.limits, b"org/repo", &read) {
            Ok(raw::Answer::Item { item, .. }) => item.body,
            other => panic!("no item {number}: {other:?}"),
        }
    }

    /// The home repository's forge refuses to open a pull request, for good: every opening is told it may not.
    /// Other repositories' forges are not asked.
    pub fn refuse_pulls_at_home(&mut self) {
        self.world.fail_open_writes = true;
        self.world.fail_open_in = Some(forge_world::REPO);
    }
}
