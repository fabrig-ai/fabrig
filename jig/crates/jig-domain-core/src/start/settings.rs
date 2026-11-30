//! Settings fits and the release revision belong to the start (jig/docs/design/domain/engine/restart.md, jig/docs/design/domain/engine/settings-store.md, 1).
use crate::{Core, Limits, Output, settings, start::Failure};
use skein_lib::{Env, Queue};

impl Core {
    pub(super) fn start_charter_room(&self) -> Option<Failure> {
        let room = self.charter_room.as_ref()?;
        match room.current(&self.current) {
            Ok(()) => None,
            Err(failure) => Some(failure.restore_failure()),
        }
    }

    pub(super) fn start_application_seed(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) -> Option<Failure> {
        if self.application_first_start() {
            super::first::start_seed(self, env, out);
            self.start_collect_failure();
        }
        self.start_failure()
    }

    pub(crate) fn start_settings_finish(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) -> Option<Failure> {
        let _finished = self.finish_restored_settings(env, out);
        self.start_collect_failure();
        self.start_failure()
    }

    pub(super) fn start_settings_commit(
        &mut self,
        env: &Env<Limits>,
        before_link: u32,
        out: &mut Queue<Output>,
    ) -> Option<Failure> {
        // Leave the deployment header and one brought policy per project out of history's pruning room.
        let room = settings::writes_bound(&env.limits)
            .expect("configured settings writes")
            .saturating_sub(1)
            .saturating_sub(env.limits.authority.projects);
        let mut cleanup = Queue::uncapped();
        self.prune_project_charters(&mut cleanup);
        let mut writes = self.write_restored_settings(env, room.saturating_sub(cleanup.len()));
        self.start_collect_failure();
        if self.start_failure().is_some() {
            return self.start_failure();
        }
        for _ in 0..writes.len() {
            let request = writes.pop().expect("settings release writes");
            out.push(request);
        }
        for _ in 0..cleanup.len() {
            out.push(cleanup.pop().expect("counted project charter erasures"));
        }
        // Check the widened policies against the release's effective settings, not the stored defaults.
        self.bring_delegation(env, before_link, out);
        None
    }
}
