//! Script transitions and journal release identities (jig/docs/design/domain/engine/restart.md).
use crate::engine::{Peer, Request, Resume, application};
use crate::{
    Core, Key, Limits, Output, Queue, Write,
    routing::flight::Flight,
    start::{Action, AfterCommit, Failure, Linked, LiveSet, Phase, Resumed, SweepInput},
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::Env;

impl Core {
    pub(crate) fn next_connector(&self, previous: u16) -> Option<u16> {
        let mut found = false;
        for &connector in self.config.connectors() {
            if found {
                return Some(connector);
            }
            found = connector == previous;
        }
        None
    }

    #[expect(clippy::too_many_lines, reason = "the start script keeps its ordered phase transitions together")]
    pub(crate) fn start_done(&mut self, env: &Env<Limits>, done: Phase, out: &mut Queue<Output>) -> Action {
        self.start_input();
        self.start_collect_failure();
        if let Some(failure) = self.start_failure() {
            return Action::Refused(failure);
        }
        assert!(
            self.lifecycle.script().phase == Some(done) && self.lifecycle.script().waiting.is_none(),
            "start phase completed in order"
        );
        if self.stopping() || (done == Phase::Link && !crate::settings::application::defaults_received(self)) {
            return Action::Idle;
        }
        let next = match done {
            Phase::LoadCore => {
                if let Some(failure) = self.start_settings_finish(env, out) {
                    return Action::Refused(failure);
                }
                self.restore_project_charter_stamps();
                if !crate::admission::deletion::restored(self) {
                    self.start_collect_failure();
                    return Action::Refused(self.start_failure().expect("named project policy failure"));
                }
                self.counters.finish_restore();
                // The first start commit (Wires at the latest) saves the header.
                // Do not dirty it here: a loaded header is not a first-start seed.
                for kind in crate::runs::waits::STARTUP_KINDS {
                    let _kept = self.counters.deployment.set_wait_floor(kind, self.lifecycle.script().at);
                }
                if self.counters.dirty() && self.settings.kinds().is_empty() {
                    super::first::start_seed(self, env, out);
                    self.start_collect_failure();
                    if let Some(failure) = self.start_failure() {
                        return Action::Refused(failure);
                    }
                    return self.start_commit(AfterCommit::LoadInbox);
                }
                if let Some(failure) = self.start_charter_room() {
                    return self.start_refuse(failure);
                }
                Phase::LoadInbox
            }
            Phase::LoadInbox => {
                self.start_inbox_done();
                match self.config.connectors().first() {
                    Some(&connector) => Phase::RestoreConnector { connector },
                    None => Phase::Link,
                }
            }
            Phase::RestoreConnector { connector } => match self.next_connector(connector) {
                Some(connector) => Phase::RestoreConnector { connector },
                None => Phase::Link,
            },
            Phase::Link => {
                let before = out.len();
                let catalogue_before = self.catalogue_told();
                if let Some(failure) = self.start_application_seed(env, out) {
                    return Action::Refused(failure);
                }
                self.start_projections_link(out);
                if self.start_failure().is_none() {
                    self.start_projections_repair(out);
                }
                self.start_link(env, out);
                if let Some(failure) = self.start_failure() {
                    return Action::Refused(failure);
                }
                if let Some(failure) = self.start_settings_commit(env, before, out) {
                    return Action::Refused(failure);
                }
                self.people.start_sweep();
                self.runs.finish_restoring();
                let added = out.len().checked_sub(before).expect("link only appends requests");
                let catalogue = u32::from(!catalogue_before && self.catalogue_told());
                let (charters, models) = crate::settings::facts::preview_charters(self, &env.limits);
                out.push(Output::Port(Request::Now(Peer::Application(application::Out::SettingsRestored {
                    revision: self.settings.current().newest(),
                    kept: self.settings_kept(),
                    unnamed: Box::from(self.settings_unnamed()),
                    charters,
                    catalogue: models,
                }))));
                if added != catalogue {
                    return self.start_commit(AfterCommit::BeginSweep);
                }
                Phase::Sweep
            }
            Phase::Sweep => unreachable!("sweep completes through Finished"),
            Phase::Switch => Phase::Wires,
            Phase::Wires => return self.start_commit(AfterCommit::AdoptRuns),
            Phase::AdoptRuns => {
                self.start_store_reports();
                if let Some(wait) = self.counters.deployment.restart_wait_ms {
                    let mut child = crate::routing::step(
                        self,
                        env,
                        crate::CoreEvent::Fleet(jig_domain_fleet::Event::Restarting {
                            wait: skein_lib::Duration::from_millis(wait),
                        }),
                    );
                    for _ in 0..child.len() {
                        out.push(child.pop().expect("restart hold output count"));
                    }
                }
                // Each restored claim is delivered once before the fleet opens placement.
                for _ in 0..self.lifecycle.adoption_count() {
                    let event = self.lifecycle.pop_adoption().expect("restored claims are bounded by live tasks");
                    let mut child = crate::routing::step(self, env, crate::CoreEvent::Fleet(event));
                    for _ in 0..child.len() {
                        out.push(child.pop().expect("bounded fleet outputs"));
                    }
                }
                let mut child =
                    crate::routing::step(self, env, crate::CoreEvent::Fleet(jig_domain_fleet::Event::Loaded));
                for _ in 0..child.len() {
                    out.push(child.pop().expect("bounded fleet outputs"));
                }
                Phase::Open
            }
            Phase::Open => {
                self.lifecycle.open();
                self.settings.report_brought(self.lifecycle.script_mut().brought.take().unwrap_or_default());
                out.push(Output::Port(Request::Now(Peer::Application(application::Out::SettingsBrought(Box::new(
                    self.settings.brought().clone(),
                ))))));
                self.decision.set_clock(env.now, env.wall);
                crate::runs::waits::alarm::restore(self);
                // The deployment roster is linked and durable on either first-start path.
                self.tell_sole_owner(true, out);
                self.tell_funding_policy_change(people::DEPLOYMENT, None, out);
                for project in self.projects.numbers().to_boxed() {
                    crate::public::publish(self, env.limits.public, project);
                    self.tell_funding_policy_change(project, None, out);
                    self.tell_funding_period_change(project, self.period(project), None, out);
                }
                self.lifecycle.script_mut().phase = None;
                crate::settings::facts::revision(self, &env.limits, out);
                for &connector in self.config.connectors() {
                    out.push(Output::Port(Request::Ask(
                        contract::Connector(connector),
                        contract::Ask::Lifecycle(contract::lifecycle::Ask::CatchUp),
                    )));
                }
                return Action::Idle;
            }
        };
        self.start_ask(next)
    }

    pub(crate) fn start_sweep(&mut self, env: &Env<Limits>, input: SweepInput, out: &mut Queue<Output>) -> Action {
        self.start_input();
        if let Some(failure) = self.start_failure() {
            return Action::Refused(failure);
        }
        assert!(
            self.lifecycle.script().phase == Some(Phase::Sweep) && self.lifecycle.script().waiting.is_none(),
            "sweep waits for its commit"
        );
        if self.stopping() {
            return Action::Idle;
        }
        match input {
            SweepInput::Next => {
                let Some(record) = self.lifecycle.script_mut().sweep.pop() else { return Action::Idle };
                match &record {
                    // The sweep erases only expired rows (jig/docs/design/domain/engine/restart.md).
                    people::Stored::Policy { .. }
                    | people::Stored::EndedRead { .. }
                    | people::Stored::Deleted { .. }
                    | people::Stored::Public { .. }
                    | people::Stored::Deletion { .. } => return Action::Idle,
                    people::Stored::Acted { .. }
                    | people::Stored::Person { .. }
                    | people::Stored::ReadResults { .. }
                    | people::Stored::ReadConversation { .. }
                    | people::Stored::SignIn { .. }
                    | people::Stored::Roles { .. }
                    | people::Stored::Answer { .. } => {}
                }
                let mut child = Queue::uncapped();
                self.people.start_sweep_row(
                    &Env { wall: self.lifecycle.script().at, ..env.with(env.limits.people) },
                    &record,
                    &mut child,
                );
                if child.is_empty() {
                    return Action::Idle;
                }
                for _ in 0..child.len() {
                    let request = child.pop().expect("one expiry output per row");
                    #[expect(clippy::wildcard_enum_match_arm, reason = "the borrowed expiry walk emits only erases")]
                    match request {
                        people::Request::Erase { key } => {
                            out.push(Output::Port(Request::Write(Write::Erase(Key::People(key)))));
                        }
                        _ => unreachable!("expiry walk only erases"),
                    }
                }
                self.start_commit(AfterCommit::SweepPage)
            }
            SweepInput::Finished => {
                assert!(self.lifecycle.script().sweep.is_empty(), "sweep rows finish before the switch");
                self.start_ask(Phase::Switch)
            }
        }
    }

    pub(crate) fn start_resumed(&mut self, env: &Env<Limits>, after: AfterCommit, out: &mut Queue<Output>) -> Resumed {
        self.lifecycle.script_mut().waiting = None;
        match after {
            AfterCommit::AdoptRuns => Resumed::Adopted(self.start_adopting(env, out)),
            AfterCommit::LoadInbox => {
                let action = match self.start_charter_room() {
                    Some(failure) => self.start_refuse(failure),
                    None => self.start_ask(Phase::LoadInbox),
                };
                Resumed::Drive(action)
            }
            AfterCommit::BeginSweep => Resumed::Drive(self.start_ask(Phase::Sweep)),
            AfterCommit::SweepPage => Resumed::SweepPage,
        }
    }

    fn start_adopting(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) -> Result<(), Failure> {
        assert!(self.people.start_complete(&env.with(env.limits.people)), "linked people complete after durable Wires");
        let _adoption = self.start_ask(Phase::AdoptRuns);
        self.tell_restored_proofs(out);
        for _ in 0..self.lifecycle.script().held.len() {
            let request = self.lifecycle.script_mut().held.pop().expect("start output held through Wires");
            out.push(request);
        }
        let pending = core::mem::replace(&mut self.lifecycle.script_mut().waiting_tasks, Queue::uncapped());
        crate::routing::start_task_outputs(self, env, pending, out);
        let mut activated = crate::routing::step(self, env, crate::CoreEvent::Tasks(tasks::Event::Restored));
        for _ in 0..activated.len() {
            let request = activated.pop().expect("bounded restored activation outputs");
            out.push(request);
        }
        if let Some((task, held)) = self.restored_worker_claims()
            && held > u64::from(self.config.restart_attempts())
        {
            let failure = Failure::LiveSet {
                set: LiveSet::WorkerClaims,
                key: Key::Tasks(tasks::Key::Live(task)),
                held,
                limit: u64::from(self.config.restart_attempts()),
            };
            return Err(self.start_record_failure(failure));
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn start_resume(&mut self, env: &Env<Limits>, resume: Resume, out: &mut Queue<Output>) -> Action {
        use crate::routing::flight::Kind;
        if self.lifecycle.script().waiting != Some(resume) {
            return Action::Idle;
        }
        match self.flights.land_kind(resume.0, Kind::Resume) {
            Some(Flight::ResumeStart(after)) => match self.start_resumed(env, after, out) {
                Resumed::Drive(action) => action,
                Resumed::SweepPage => Action::Step(Phase::Sweep),
                Resumed::Adopted(Ok(())) => Action::Step(Phase::AdoptRuns),
                Resumed::Adopted(Err(failure)) => Action::Refused(failure),
            },
            Some(_) | None => Action::Idle,
        }
    }

    fn start_store_reports(&mut self) {
        if let Some(census) = self.lifecycle.script_mut().census.take() {
            self.store.report_census(census);
            self.touch_deployment();
        }
        if let Some(bytes) = self.lifecycle.script_mut().fill.take() {
            self.store.report_fill(bytes);
        }
    }

    pub(crate) fn start_collect_failure(&mut self) {
        if self.lifecycle.script().phase.is_none() || self.lifecycle.script().failure.is_some() {
            return;
        }
        let failure = if let Some(failure) = self.people.restore_failure() {
            let record = Key::People(failure.key);
            Some(match failure.cause {
                people::RestoreCause::Bound { which, held, limit } => {
                    Failure::LiveSet { set: LiveSet::PeopleBound(which), key: record, held, limit }
                }
                people::RestoreCause::Link { target } => {
                    Failure::Link { record, linked: Linked::Record(Key::People(target)) }
                }
            })
        } else if let Some(failure) = self.tasks.restore_failure() {
            let key = Key::Tasks(failure.key);
            Some(match failure.cause {
                tasks::RestoreCause::Bound { which, held, limit } => {
                    Failure::LiveSet { set: LiveSet::TasksBound(which), key, held, limit }
                }
                tasks::RestoreCause::Link { target } => {
                    Failure::Link { record: key, linked: Linked::Record(Key::Tasks(target)) }
                }
                tasks::RestoreCause::Charter { charter, revision } => {
                    Failure::Link { record: key, linked: Linked::Charter { charter, revision } }
                }
                tasks::RestoreCause::Holder { resource } => {
                    Failure::Link { record: key, linked: Linked::Holder(resource) }
                }
                tasks::RestoreCause::Accounting => Failure::Accounting { key },
                tasks::RestoreCause::LlmChoice { .. } => Failure::LlmChoice { key },
            })
        } else if let Some(failure) = self.accounts.restore_link() {
            Some(Failure::Link {
                record: Key::Accounts(failure.key),
                linked: Linked::Record(Key::Accounts(failure.target)),
            })
        } else if let Some(failure) = self.lifecycle.restore_failure() {
            Some(failure.clone())
        } else {
            match self.accounts.restore_limit() {
                Some(failure) => Some(Failure::AccountsPastLimit { failure }),
                None => None,
            }
        };
        if let Some(failure) = failure {
            let _refused = self.start_refuse(failure);
        }
    }

    fn start_link(&mut self, env: &Env<Limits>, out: &mut Queue<Output>) {
        if self.lifecycle.script().failure.is_some() {
            return;
        }
        if let Some((task, party, _)) = self.inbox.census_position() {
            let _refused = self.start_refuse(Failure::Link {
                record: Key::People(people::Key::EndedRead { task, party }),
                linked: Linked::Record(Key::Tasks(tasks::Key::Ended(task))),
            });
            return;
        }
        if let Some((record, target)) = self.lifecycle.script().missing.clone() {
            let _refused = self.start_refuse(Failure::Link { record, linked: Linked::Record(target) });
            return;
        }
        if let Err((project, _reason)) = self.authority.start_link() {
            let _refused = self.start_refuse(Failure::ProjectPolicy { project });
            return;
        }
        if !self.people.start_link() {
            self.start_collect_failure();
            return;
        }
        let mut child = Queue::uncapped();
        crate::routing::step::step_tasks(self, env, tasks::Event::Check, &mut child);
        self.start_collect_failure();
        if self.lifecycle.script().failure.is_some() {
            return;
        }
        if let Err(failure) = self.start_cross_links() {
            let _refused = self.start_refuse(failure);
            return;
        }
        let mut accounts = crate::routing::want_accounts(self, env);
        self.start_collect_failure();
        if self.lifecycle.script().failure.is_some() {
            return;
        }
        for _ in 0..accounts.len() {
            let request = accounts.pop().expect("accounts restore writes");
            out.push(request);
        }
        for _ in 0..child.len() {
            let request = child.pop().expect("bounded derived wait writes");
            #[expect(
                clippy::wildcard_enum_match_arm,
                reason = "Check links and publishes derived wait state without activation"
            )]
            match request {
                tasks::Request::RestoreRefused { .. } => unreachable!("start refusal collected before task outputs"),
                tasks::Request::Save { record } => {
                    out.push(Output::Port(Request::Write(Write::Save(crate::Record::Tasks(record)))));
                }
                tasks::Request::Released { revision } => self.release_revision(env, revision, out),
                request => self.lifecycle.script_mut().waiting_tasks.push(request),
            }
        }
    }

    fn start_ask(&mut self, phase: Phase) -> Action {
        self.lifecycle.script_mut().phase = Some(phase);
        Action::Step(phase)
    }

    fn start_commit(&mut self, after: AfterCommit) -> Action {
        let token = self.flights.fly(Flight::ResumeStart(after));
        let resume = Resume(token);
        self.lifecycle.script_mut().waiting = Some(resume);
        Action::Commit(resume)
    }
}
