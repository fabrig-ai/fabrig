//! A project's landing in force (temper/docs/design/domain/landing-settings.md, 1.1, 1.4 and 1.5).
use super::{
    Domain, Env, Limits, List, Map, Queue, RepositoryGates, Request, Set, api, change, file_checks, policy,
    project_file,
};
use alloc::boxed::Box;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LandingUpdate {
    RestoreChecks,
    RestoreHome,
    Settings,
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

    pub(crate) fn restore_landing_settings(&mut self, out: &mut Queue<Request>) {
        use crate::settings::SettingSlot;
        let mut projects = Set::with_capacity(self.landing.limits.judge_projects);
        for (key, _) in &self.setting_rows {
            if (key.kind == 4 || key.kind == 5) && (key.slot == SettingSlot::Change || key.slot == SettingSlot::Default)
            {
                projects.insert(key.scope).expect("restored projects");
            }
        }
        if let Some(stock) = &self.setting_stock {
            for item in stock {
                if item.kind == 4 || item.kind == 5 {
                    projects.insert(item.scope).expect("stock projects");
                }
            }
        }
        for (_, revision) in &self.repository_revisions.rows {
            projects.insert(revision.project).expect("restored repository projects");
        }
        for &project in &projects {
            self.rebuild_project_landing(project, LandingUpdate::RestoreChecks, None, out);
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
        let mut has_file_checks = false;
        match update {
            LandingUpdate::RestoreChecks => {
                for (&repository, revision) in &self.repository_revisions.rows {
                    if revision.project == project
                        && let Some(file) = file_checks::read(self, repository, revision, Some(out))
                    {
                        has_file_checks |= file.is_taken();
                        self.tier_ops.dirty |= file_checks::tiers_changed(None, Some(&file));
                        self.landing.file_checks.insert(repository, file).expect("one file per repository");
                    }
                }
            }
            LandingUpdate::Repository(repository) => {
                let revision = self.repository_revision(repository).expect("the repository revision was saved");
                let file = file_checks::read(self, repository, revision, None);
                let old = self.landing.file_checks.remove(&repository);
                self.tier_ops.dirty |= file_checks::tiers_changed(old.as_ref(), file.as_ref());
                self.landing.main_keys_changed.insert(repository).expect("one mark per repository");
                if let Some(file) = file {
                    self.landing.file_checks.insert(repository, file).expect("one file per repository");
                }
            }
            LandingUpdate::RestoreHome | LandingUpdate::Home | LandingUpdate::Settings => {}
        }
        if update != LandingUpdate::RestoreChecks {
            for (_, file) in &self.landing.file_checks {
                if let file_checks::StartFile::Taken(checks) = file
                    && checks.project == project
                {
                    has_file_checks = true;
                    break;
                }
            }
        }
        let gates = match self.setting(5, project, 1) {
            Some(value) => {
                let crate::settings::Value::Gates(gates) = &value.value else { unreachable!("kind 5 has gates value") };
                Some(self.landing.settings_gates(project, &gates.repositories))
            }
            None => None,
        };
        if update == LandingUpdate::Settings {
            self.mark_changed_base_keys(project, gates.as_deref().unwrap_or(&[]));
        }
        let file = match update {
            LandingUpdate::RestoreChecks => None,
            LandingUpdate::RestoreHome => project_file::read(self, project, gates.as_deref().unwrap_or(&[]), Some(out)),
            LandingUpdate::Home => project_file::read(self, project, gates.as_deref().unwrap_or(&[]), None),
            LandingUpdate::Settings | LandingUpdate::Repository(_) => project_file::current(self, project),
        };
        let mut settings = self.kind_four_landing(project).cloned();
        let mut rules = None;
        if let Some((revision, file)) = file {
            let kind_four = settings.unwrap_or_default();
            settings = Some(crate::settings::ProjectLanding {
                combine_main: kind_four.combine_main,
                combine_other: kind_four.combine_other,
                hook_timeout_max_seconds: kind_four.hook_timeout_max_seconds,
                live_copies_per_person: kind_four.live_copies_per_person,
                ..file.landing
            });
            self.landing.files_in_force.insert(project, revision).expect("one file per home");
            rules = Some(project_file::rules(project, file.rules));
        } else {
            self.landing.files_in_force.remove(&project);
        }
        if settings.is_some() || gates.is_some() || has_file_checks {
            self.take_project_landing(project, gates.unwrap_or_default(), settings.unwrap_or_default());
        } else if self.landing.settings.remove(&project).is_some() {
            if let Some((_, gates, _, _, _)) = self.landing.projects.remove(&project) {
                for repository in &gates {
                    self.tier_ops.dirty |= !repository.tiers.is_empty();
                }
            }
            self.landing.repairs.remove(&project);
        }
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
            LandingUpdate::RestoreChecks | LandingUpdate::Settings | LandingUpdate::Repository(_) => {}
        }
    }

    fn mark_changed_base_keys(&mut self, project: u32, after: &[RepositoryGates]) {
        let before = match self.landing.projects.get(&project) {
            Some((_, checks, _, _, _)) => checks.as_ref(),
            None => &[],
        };
        for (from, to) in [(before, after), (after, before)] {
            for row in from {
                if row.gates.is_empty() || self.repository(row.repository).is_none() {
                    continue;
                }
                let mut same = false;
                for other in to {
                    if row.repository == other.repository {
                        same = row.gates == other.gates;
                        break;
                    }
                }
                if !same {
                    self.landing.main_keys_changed.insert(row.repository).expect("one mark per repository");
                }
            }
        }
    }

    fn take_project_landing(
        &mut self,
        project: u32,
        gates: Box<[RepositoryGates]>,
        settings: crate::settings::ProjectLanding,
    ) {
        assert!(
            self.project_landing(
                project,
                settings.by,
                gates,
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

    fn kind_four_landing(&self, project: u32) -> Option<&crate::settings::ProjectLanding> {
        let value = self.setting(4, project, 1)?;
        let crate::settings::Value::Landing(landing) = &value.value else { unreachable!("kind 4 has landing value") };
        Some(landing)
    }
}
