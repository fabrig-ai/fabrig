//! Settings fits and the release revision belong to the start (jig/docs/design/domain/engine/restart.md, jig/docs/design/domain/engine/settings-store.md, 1).
use crate::{Core, Limits, Output, Record, Write, engine::Request, settings, start::Failure};
use jig_domain_tasks as tasks;
use skein_lib::{Env, Map, Queue};

impl Core {
    pub(super) fn start_charter_room(&self) -> Option<Failure> {
        let room = self.config.charter_room()?;
        match room.current(self.settings.current()) {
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
        // Reserve the header and Link's final task hot/cold rows (including
        // effort bindings), plus delegation's settings, before history uses that room.
        let room = settings::writes_bound(&env.limits)
            .expect("configured settings writes")
            .saturating_sub(1)
            .saturating_sub(settings::brought_writes(&env.limits).expect("configured delegation writes"));
        let mut cleanup = Queue::uncapped();
        self.prune_project_charters(&mut cleanup);
        let (mut writes, deployment) = self.write_restored_settings(env, room.saturating_sub(cleanup.len()));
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
        self.bring_delegation(env, deployment, before_link, out);
        coalesce_hot(before_link, env.limits.tasks.tasks, out);
        None
    }
}

/// Link can save a bound row while rebuilding waits, withdrawing a stale
/// proposal, or bringing delegation. Only the final hot image needs to land.
fn coalesce_hot(before_link: u32, bound: u32, out: &mut Queue<Output>) {
    let mut last = Map::with_capacity(bound);
    let mut repeated = false;
    for (at, request) in out.iter().enumerate().skip(skein_lib::usize_of(before_link)) {
        if let Some(task) = hot_task(request) {
            repeated |= last.insert(task, at).expect("one key per live task").is_some();
        }
    }
    if !repeated {
        return;
    }
    for position in 0..out.len() {
        let request = out.pop().expect("counted link outputs");
        if position >= before_link
            && let Some(task) = hot_task(&request)
            && last.get(&task) != Some(&skein_lib::usize_of(position))
        {
            continue;
        }
        out.push(request);
    }
}

fn hot_task(value: &Output) -> Option<u64> {
    if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = value {
        Some(row.number)
    } else {
        None
    }
}
