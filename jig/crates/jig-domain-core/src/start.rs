//! Load, link and sweep before durable opening (jig/docs/design/domain/engine/restart.md).

pub use jig_domain_core_vocabulary::start::*;

pub(crate) mod delegation;
pub(crate) mod first;
mod inbox;
mod links;
pub(crate) mod port;
pub(crate) mod projections;
pub mod restore;
mod runs;
mod script;
mod settings;

use crate::{Core, Key, documents::StoreCensus, engine::Resume, routing::flight::Kind};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::Wall;

#[derive(Hash, Debug)]
pub(crate) enum AfterCommit {
    LoadInbox,
    BeginSweep,
    SweepPage,
    AdoptRuns,
}

pub(crate) enum Resumed {
    Drive(Action),
    SweepPage,
    Adopted(Result<(), Failure>),
}

/// The restart script and the engine's lifecycle (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "opening, settling, stopping and a kept restart word are independent facts"
)]
pub(crate) struct Lifecycle {
    script: Script,
    opened: bool,
    restore_failure: Option<Failure>,
    /// Host adoption events held through startup.
    adopted: crate::Queue<jig_domain_fleet::Event>,
    stopping: bool,
    settling: bool,
    restart_said: bool,
    draining: Option<bool>,
}

impl Lifecycle {
    pub(crate) fn new() -> Self {
        Self {
            script: Script::new(),
            opened: false,
            restore_failure: None,
            adopted: crate::Queue::uncapped(),
            stopping: false,
            settling: false,
            restart_said: false,
            draining: None,
        }
    }

    pub(crate) fn script(&self) -> &Script {
        &self.script
    }

    pub(crate) fn script_mut(&mut self) -> &mut Script {
        &mut self.script
    }

    fn open(&mut self) {
        self.opened = true;
    }

    pub(crate) fn restore_failure(&self) -> Option<&Failure> {
        self.restore_failure.as_ref()
    }

    pub(crate) fn keep_restore_failure(&mut self, failure: Failure) {
        if self.restore_failure.is_none() {
            self.record_restore_failure(failure);
        }
    }

    pub(crate) fn record_restore_failure(&mut self, failure: Failure) {
        self.restore_failure = Some(failure);
    }

    pub(crate) fn hold_adoption(&mut self, event: jig_domain_fleet::Event) {
        self.adopted.push(event);
    }

    pub(crate) fn adoptions_idle(&self) -> bool {
        self.adopted.is_empty()
    }

    pub(crate) fn adoption_count(&self) -> u32 {
        self.adopted.len()
    }

    pub(crate) fn pop_adoption(&mut self) -> Option<jig_domain_fleet::Event> {
        self.adopted.pop()
    }

    pub(crate) fn begin_settling(&mut self) {
        self.settling = true;
    }

    pub(crate) fn begin_stopping(&mut self) {
        self.stopping = true;
    }

    pub(crate) fn say_restart(&mut self) {
        self.restart_said = true;
    }

    pub(crate) fn restart_said(&self) -> bool {
        self.restart_said
    }

    pub(crate) fn begin_draining(&mut self) {
        self.draining = Some(true);
    }

    pub(crate) fn draining(&self) -> bool {
        self.draining == Some(true)
    }

    pub(crate) fn finish_draining(&mut self) {
        self.draining = Some(false);
    }

    #[cfg(test)]
    pub(crate) fn adoptions(&self) -> &crate::Queue<jig_domain_fleet::Event> {
        &self.adopted
    }

    #[cfg(test)]
    pub(crate) fn set_opened_for_test(&mut self, opened: bool) {
        self.opened = opened;
    }

    #[cfg(test)]
    pub(crate) fn set_settling_for_test(&mut self, settling: bool) {
        self.settling = settling;
    }
}

#[derive(Hash, Debug)]
pub(crate) struct Script {
    consumed: bool,
    phase: Option<Phase>,
    failure: Option<Failure>,
    missing: Option<(Key, Key)>,
    at: Wall,
    waiting: Option<Resume>,
    held: crate::Queue<crate::Output>,
    brought: Option<crate::settings::Brought>,
    waiting_tasks: crate::Queue<tasks::Request>,
    sweep: crate::Queue<people::Stored>,
    port: port::State,
    fill: Option<u64>,
    census: Option<Box<StoreCensus>>,
    caught_up: skein_lib::Map<u16, (bool, bool)>,
    projections: Option<skein_lib::Map<u64, projections::Assembly>>,
}

impl Script {
    fn new() -> Self {
        Self {
            caught_up: skein_lib::Map::with_capacity(0),
            consumed: false,
            phase: None,
            failure: None,
            missing: None,
            at: Wall::EPOCH,
            waiting: None,
            held: crate::Queue::uncapped(),
            brought: None,
            waiting_tasks: crate::Queue::uncapped(),
            projections: None,
            sweep: crate::Queue::uncapped(),
            port: port::State::new(),
            fill: None,
            census: None,
        }
    }

    pub(crate) fn hold(&mut self, output: crate::Output) {
        self.held.push(output);
    }

    pub(crate) fn report_fill(&mut self, bytes: u64) {
        self.fill = Some(bytes);
    }

    pub(crate) fn report_census(&mut self, census: Box<StoreCensus>) {
        self.census = Some(census);
    }
}

#[cfg(test)]
impl Script {
    pub(crate) fn place_in_phase(&mut self, phase: Phase) {
        self.phase = Some(phase);
    }

    pub(crate) fn consumed(&self) -> bool {
        self.consumed
    }

    pub(crate) fn reset_consumed(&mut self) {
        self.consumed = false;
    }

    pub(crate) fn missing(&self) -> Option<&(Key, Key)> {
        self.missing.as_ref()
    }

    pub(crate) fn held(&self) -> &crate::Queue<crate::Output> {
        &self.held
    }

    pub(crate) fn pop_held(&mut self) -> Option<crate::Output> {
        self.held.pop()
    }

    pub(crate) fn projections(&self) -> Option<&skein_lib::Map<u64, projections::Assembly>> {
        self.projections.as_ref()
    }
}

impl Core {
    pub(crate) fn start_loading(&self) -> bool {
        self.lifecycle.script.phase == Some(Phase::LoadCore) && self.lifecycle.script.waiting.is_none()
    }

    pub(crate) fn start_input(&mut self) {
        self.lifecycle.script.consumed = true;
    }

    pub(crate) fn start_runtime_input(&mut self) {
        self.start_input();
        match self.lifecycle.script.phase {
            Some(
                Phase::LoadCore
                | Phase::LoadInbox
                | Phase::RestoreConnector { .. }
                | Phase::Link
                | Phase::Sweep
                | Phase::Switch
                | Phase::Wires,
            ) => {
                unreachable!("runtime input requires durable Wires")
            }
            Some(Phase::AdoptRuns | Phase::Open) | None => {}
        }
    }

    pub(crate) fn start_room(&mut self, set: LiveSet, key: Key, held: u32, limit: u32) -> bool {
        if held < limit {
            return true;
        }
        let _refused = self.start_refuse(Failure::LiveSet {
            set,
            key,
            held: u64::from(held).checked_add(1).expect("bounded table occupancy"),
            limit: u64::from(limit),
        });
        false
    }

    pub(crate) fn start_floor_time(&self) -> Option<Wall> {
        if self.lifecycle.script.phase.is_some() { Some(self.lifecycle.script.at) } else { None }
    }

    /// Begin the start once, capturing the expiry instant before loading.
    pub(crate) fn start_begin(&mut self, _pending: bool, at: Wall) -> Action {
        assert!(!self.lifecycle.script.consumed, "the start begins before input once");
        self.start_input();
        self.people.start_restore(at);
        self.authority.start_restore();
        self.lifecycle.script.phase = Some(Phase::LoadCore);
        self.lifecycle.script.at = at;
        self.lifecycle.script.caught_up = skein_lib::Map::with_capacity(
            u32::try_from(self.config.connectors().len()).expect("configured connectors"),
        );
        for &connector in self.config.connectors() {
            self.lifecycle.script.caught_up.insert(connector, (false, false)).expect("one report pair per connector");
        }
        self.people.end_seeding();
        self.counters.begin_start();
        Action::Step(Phase::LoadCore)
    }

    #[must_use]
    pub fn start_phase(&self) -> Option<Phase> {
        self.lifecycle.script.phase
    }

    #[must_use]
    pub fn start_failure(&self) -> Option<Failure> {
        self.lifecycle.script.failure.clone()
    }

    /// Freeze the script with its first failure.
    pub fn start_refuse(&mut self, failure: Failure) -> Action {
        Action::Refused(self.start_record_failure(failure))
    }

    fn start_record_failure(&mut self, failure: Failure) -> Failure {
        self.start_input();
        assert!(self.lifecycle.script.phase.is_some(), "start refusal requires the start");
        if self.lifecycle.script.failure.is_none() {
            self.lifecycle.script.failure = Some(failure);
        }
        self.discard_start_resume();
        self.start_failure().expect("first start failure")
    }

    fn discard_start_resume(&mut self) {
        if let Some(resume) = self.lifecycle.script.waiting.take() {
            drop(self.flights.land_kind(resume.0, Kind::Resume));
        }
    }

    /// Retain the first externally discovered missing obligation for the Link pass.
    pub(crate) fn start_missing(&mut self, record: Key, target: Key) {
        self.start_input();
        assert!(self.lifecycle.script.phase.is_some(), "missing link belongs to the start");
        if self.lifecycle.script.missing.is_none() {
            self.lifecycle.script.missing = Some((record, target));
        }
    }
}

impl Core {
    /// True once a start has opened decisions.
    #[must_use]
    pub fn start_opened(&self) -> bool {
        self.lifecycle.opened
    }

    pub(crate) fn start_stopped(&self) -> bool {
        self.lifecycle.script.failure.is_some()
    }

    /// Whether the root has told the core to settle before its stop.
    #[must_use]
    pub fn settling(&self) -> bool {
        self.lifecycle.settling
    }

    /// Whether new work is refused while the service drains.
    #[must_use]
    pub fn stopping(&self) -> bool {
        self.lifecycle.stopping
    }

    #[must_use]
    pub fn ready(&self) -> bool {
        self.lifecycle.script.phase.is_none() && !self.start_stopped()
    }
}

impl Core {
    /// Record one half of catching up after decisions have opened.
    pub fn catch_up_done(&mut self, connector: u16, stage: crate::effects::connector::RestartStage) {
        use crate::effects::connector::RestartStage;
        assert!(self.start_opened(), "catching up follows the opening");
        let reports = self.lifecycle.script.caught_up.get_mut(&connector).expect("configured connector reports");
        match stage {
            RestartStage::Restored => unreachable!("restoration is not a half of catching up"),
            RestartStage::ReadAfresh => reports.0 = true,
            RestartStage::Settled => reports.1 = true,
        }
    }

    /// Both halves have reported since this start's opening.
    #[must_use]
    pub fn caught_up(&self, connector: u16) -> bool {
        self.lifecycle.script.caught_up.get(&connector) == Some(&(true, true))
    }
}
