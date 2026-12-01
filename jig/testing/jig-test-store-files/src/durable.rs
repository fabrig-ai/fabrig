//! The real store under the conformance harness (protocol/store/testing.md 1).
use crate::Store;
impl jig_conformance::Durable for Store {
    type Write = jig_test_domain::Write;
    fn submit(&mut self, number: u64, writes: Box<[Self::Write]>, delay: u32) {
        Self::submit(self, number, writes, delay);
    }
    fn tick(&mut self, hold: bool) -> Result<Option<u64>, u64> {
        Self::tick(self, hold)
    }
    fn release_held(&mut self) -> Option<u64> {
        Self::release_held(self)
    }
    fn crash(&mut self, seed: u64) -> Result<(), String> {
        Self::crash(self, seed).map_err(|finding| format!("{finding:?}"))
    }
    fn fork(&self) -> Result<Self, String> {
        Self::fork(self).map_err(|finding| format!("{finding:?}"))
    }
    fn applied(&self) -> u64 {
        self.applied
    }
    fn idle(&self) -> bool {
        self.pending.is_empty() && !self.loading()
    }
    fn holding(&self) -> bool {
        !self.held.is_empty()
    }
    fn pending(&self) -> bool {
        self.generation_pending
    }
    fn ask(&mut self, out: jig_domain_core::engine::store::Out) {
        Self::ask(self, jig_test_store::StoreOut::Engine(out));
    }
    fn answers(&mut self) -> Vec<jig_domain_core::engine::store::In> {
        self.engine_answers()
    }
    fn view(&self, rows: bool) -> jig_conformance::core::Store<'_> {
        crate::evidence::store_view(self, rows)
    }
}
