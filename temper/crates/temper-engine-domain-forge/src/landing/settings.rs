//! A project's landing in force (temper/docs/design/domain/landing-settings.md, 1.1, 1.4 and 1.5).
use super::{Domain, Env, Limits, List, Map, Queue, Request, api, change, file_checks, policy, project_file};
use alloc::boxed::Box;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LandingUpdate {
    RestoreHome,
    Repository(api::Repository),
    Home,
}

impl Domain {
    pub(crate) fn project_landing_wait(&self, project: u32) -> change::Wait {
        match self.after_landing(project) {
            Some(after) => after.wait,
            None => change::Wait::Cleared,
        }
    }

    pub(crate) fn restore_repository_checks(&mut self, out: &mut Queue<Request>) {
        for (&repository, revision) in &self.repository_revisions.rows {
            if let Some(file) = file_checks::read(self, repository, revision, Some(out)) {
                self.tier_ops.dirty |= file_checks::tiers_changed(None, Some(&file));
                self.landing.file_checks.insert(repository, file).expect("one file per repository");
            }
        }
    }

    pub(crate) fn restore_home_landing_files(&mut self, out: &mut Queue<Request>) {
        let mut projects = List::with_capacity(self.temper_revisions.rows.len());
        for (&project, row) in &self.temper_revisions.rows {
            if row.landing_file().is_some() {
                projects.push(project).expect("one candidate file per project");
            }
        }
        for project in projects.into_boxed() {
            self.rebuild_project_landing(project, LandingUpdate::RestoreHome, None, out);
        }
    }

    pub(crate) fn refresh_project_landing(
        &mut self,
        env: &Env<Limits>,
        project: u32,
        update: LandingUpdate,
        out: &mut Queue<Request>,
    ) {
        let before = self.copy_idle_ask_seconds(project);
        let wait = self.project_landing_wait(project);
        let bound = self.verification_bound(project);
        let tiers = crate::tiers::configuration::before(self, project);
        self.rebuild_project_landing(project, update, Some(env), out);
        crate::tiers::configuration::after(self, env, tiers, out);
        let pin_wait = self.project_landing_wait(project) != wait;
        let wake = self.verification_bound(project) != bound;
        if pin_wait || wake {
            self.refresh_change_waits(env, project, wait, pin_wait, wake);
        }
        if self.copy_idle_ask_seconds(project) != before {
            let mut bounds = Map::with_capacity(1);
            bounds.insert(project, before).expect("one changed project");
            self.refresh_copy_idle_bounds(&env.limits, Some(&bounds), out);
        }
    }

    pub(crate) fn verification_bound(&self, project: u32) -> skein_lib::Duration {
        match self.after_landing(project) {
            Some(after) => after.bound,
            None => skein_lib::Duration::from_secs(7200),
        }
    }

    fn refresh_change_waits(
        &mut self,
        env: &Env<Limits>,
        project: u32,
        wait: change::Wait,
        pin_wait: bool,
        wake: bool,
    ) {
        let mut tasks = List::with_capacity(self.changes.len());
        for (task, row) in &self.changes {
            if !row.terminal()
                && let Some(repository) = self.repository(row.repository)
                && repository.project == project
            {
                tasks.push(*task).expect("one wait per live change");
            }
        }
        for task in tasks.into_boxed() {
            let row = self.changes.get_mut(&task).expect("live change");
            if pin_wait && row.landing_wait.is_none() {
                // Older rows take their start's wait. A normal save keeps it.
                row.landing_wait = Some(wait);
            }
            if wake {
                self.wait_change(env, task, Some(env.wall));
                crate::waits::changed(self, task);
            }
        }
    }

    fn rebuild_project_landing(
        &mut self,
        project: u32,
        update: LandingUpdate,
        env: Option<&Env<Limits>>,
        out: &mut Queue<Request>,
    ) {
        let previous_sign_off = self.temper_dir_sign_off_in_force(project);
        let file = match update {
            LandingUpdate::Repository(repository) => {
                let revision = self.repository_revision(repository).expect("the repository revision was saved");
                let file = file_checks::read(self, repository, revision, None);
                let old = self.landing.file_checks.remove(&repository);
                self.tier_ops.dirty |= file_checks::tiers_changed(old.as_ref(), file.as_ref());
                self.landing.main_keys_changed.insert(repository).expect("one mark per repository");
                if let Some(file) = file {
                    self.landing.file_checks.insert(repository, file).expect("one file per repository");
                }
                return;
            }
            LandingUpdate::RestoreHome => project_file::read(self, project, Some(out)),
            LandingUpdate::Home => project_file::read(self, project, None),
        };
        let rules = if let Some((revision, file)) = file {
            self.landing.files_in_force.insert(project, revision).expect("one file per home");
            self.take_project_landing(project, file.landing);
            Some(project_file::rules(project, file.rules))
        } else {
            self.landing.files_in_force.remove(&project);
            if self.landing.settings.remove(&project).is_some() {
                self.landing.projects.remove(&project);
                self.landing.repairs.remove(&project);
            }
            None
        };
        match update {
            LandingUpdate::RestoreHome => {
                if let Some(rules) = rules {
                    self.held_rules.file_projects.insert(project, rules).expect("one rule list per project");
                }
            }
            LandingUpdate::Home => {
                let sign_off_moved = previous_sign_off != self.temper_dir_sign_off_in_force(project);
                self.keep_file_rules(env.expect("live home revision"), project, rules, sign_off_moved, out);
            }
            LandingUpdate::Repository(_) => unreachable!("repository checks already refreshed"),
        }
    }

    fn take_project_landing(&mut self, project: u32, settings: crate::settings::ProjectLanding) {
        assert!(
            self.project_landing(
                project,
                settings.by,
                Box::new([]),
                policy::Project {
                    gate_retries: u32::from(settings.gate_retries),
                    gate_timeout: skein_lib::Duration::from_millis(settings.gate_timeout_ms)
                },
                crate::AfterLanding {
                    wait: settings.wait,
                    verdict: temper_engine_domain_forge_tiers::Settings {
                        retries: u32::from(settings.tier_retries),
                        suspects: temper_engine_domain_forge_tiers::Suspects::Bisect
                    },
                    bound: skein_lib::Duration::from_millis(settings.verification_bound_ms)
                }
            ),
            "judged landing settings"
        );
        if settings.batch != 1 {
            assert!(self.project_batch(project, settings.batch), "judged batch");
        }
        if let Some(repairs) = &settings.repairs {
            let resolved = if self.landing.repair_specs_fit {
                Ok(crate::settings::Repairs {
                    goals: repairs.goals,
                    attempts: repairs.attempts,
                    deadline_ms: repairs.deadline_ms,
                })
            } else {
                Err(b"tasks.spec_bytes".as_slice())
            };
            self.landing.repairs.insert(project, resolved).expect("one resolution per project");
        } else {
            self.landing.repairs.remove(&project);
        }
        self.landing.settings.insert(project, settings).expect("one landing setting per project");
    }
}
