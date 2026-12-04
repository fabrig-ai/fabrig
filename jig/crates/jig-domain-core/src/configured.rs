use crate::{Config, Limits, RECURRING, SeedProject, declarations, settings::charter_room};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Declaration, effects::EffectKind};
use jig_domain_core_vocabulary::PartKind;
use jig_domain_link::JobBound;
use jig_domain_people::InitialOwner;
use skein_lib::Set;

/// The core's fixed configuration (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub struct Configured {
    build: Box<str>,
    person_answers: bool,
    question_holds: Box<[crate::QuestionHold]>,
    routes: u32,
    run_inbox: u32,
    /// Task depth and tree size used by proposal-holder inspection.
    proposal_bounds: (u32, u32),
    /// Next-start limits used by standalone reads.
    wait_limits: Limits,
    workers_in_process: bool,
    own_worker: Option<u32>,
    charter_room: Option<charter_room::Room>,
    charter_admission: Option<charter_room::HostPart>,
    restart_attempts: u32,
    jobs: Box<[JobBound]>,
    hub_turns: u32,
    seed_projects: Box<[SeedProject]>,
    seed_owners: Box<[InitialOwner]>,
    person_task_capacity: u32,
    flight_people_capacity: u32,
    flight_tasks_capacity: u32,
    part_kinds: Box<[PartKind]>,
    connectors: Box<[u16]>,
    declarations: Box<[Declaration]>,
    connector_recipients: declarations::Recipients,
}

impl Configured {
    pub(crate) fn new(config: &mut Config, declarations: &[Declaration], limits: &Limits) -> Self {
        let connector_recipients = declarations::recipients(&config.connectors, declarations);
        Self {
            build: core::mem::replace(&mut config.build, Box::from("")),
            person_answers: config.person_answers,
            question_holds: core::mem::replace(&mut config.question_holds, Box::new([])),
            routes: limits.routes,
            run_inbox: limits.tasks.run_inbox,
            proposal_bounds: (limits.tasks.depth, limits.tasks.tree_tasks),
            wait_limits: *limits,
            workers_in_process: config.workers_in_process,
            own_worker: config.own_worker,
            charter_room: config.charter_room.take(),
            charter_admission: config.charter_admission,
            restart_attempts: limits.fleet.attempts,
            jobs: core::mem::replace(&mut config.jobs, Box::new([])),
            hub_turns: config.hub_turns,
            seed_projects: core::mem::replace(&mut config.seed_projects, Box::new([])),
            seed_owners: config.owners.clone(),
            person_task_capacity: limits.people.pending,
            flight_people_capacity: limits.people.pending,
            flight_tasks_capacity: limits.tasks.tasks,
            part_kinds: core::mem::replace(&mut config.parts, Box::new([])),
            connectors: core::mem::replace(&mut config.connectors, Box::new([])),
            declarations: Box::from(declarations),
            connector_recipients,
        }
    }

    pub(crate) fn build(&self) -> &str {
        &self.build
    }

    pub(crate) const fn person_answers(&self) -> bool {
        self.person_answers
    }

    pub(crate) fn question_hold(&self, charter: u32) -> Option<skein_lib::Duration> {
        for hold in &self.question_holds {
            if hold.charter == charter {
                return (hold.bound > skein_lib::Duration::ZERO).then_some(hold.bound);
            }
        }
        None
    }

    pub(crate) const fn routes(&self) -> u32 {
        self.routes
    }

    pub(crate) const fn run_inbox(&self) -> u32 {
        self.run_inbox
    }

    pub(crate) const fn proposal_bounds(&self) -> (u32, u32) {
        self.proposal_bounds
    }

    pub(crate) const fn wait_limits(&self) -> &Limits {
        &self.wait_limits
    }

    pub(crate) const fn workers_in_process(&self) -> bool {
        self.workers_in_process
    }

    pub(crate) const fn own_worker(&self) -> Option<u32> {
        self.own_worker
    }

    pub(crate) const fn charter_room(&self) -> Option<&charter_room::Room> {
        self.charter_room.as_ref()
    }

    pub(crate) const fn charter_admission(&self) -> Option<&charter_room::HostPart> {
        self.charter_admission.as_ref()
    }

    pub(crate) const fn restart_attempts(&self) -> u32 {
        self.restart_attempts
    }

    pub(crate) fn jobs(&self) -> &[JobBound] {
        &self.jobs
    }

    pub(crate) fn job_declaration(&self, kind: u32) -> Option<JobBound> {
        for job in &self.jobs {
            if job.kind.0 == kind {
                return Some(*job);
            }
        }
        None
    }

    pub(crate) const fn hub_turns(&self) -> u32 {
        self.hub_turns
    }

    pub(crate) fn seed_projects(&self) -> &[SeedProject] {
        &self.seed_projects
    }

    pub(crate) fn seed_owners(&self) -> &[InitialOwner] {
        &self.seed_owners
    }

    pub(crate) const fn person_task_capacity(&self) -> u32 {
        self.person_task_capacity
    }

    pub(crate) const fn flight_people_capacity(&self) -> u32 {
        self.flight_people_capacity
    }

    pub(crate) const fn flight_tasks_capacity(&self) -> u32 {
        self.flight_tasks_capacity
    }

    pub(crate) fn part_kinds(&self) -> &[PartKind] {
        &self.part_kinds
    }

    /// Application connectors in configured order.
    #[must_use]
    pub fn connectors(&self) -> &[u16] {
        &self.connectors
    }

    pub(crate) fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    pub(crate) fn resource_recipients(&self) -> &[u16] {
        &self.connector_recipients.resources
    }

    pub(crate) fn effect_recipients(&self) -> &[u16] {
        &self.connector_recipients.effects
    }

    pub(crate) fn projection_recipients(&self) -> &[u16] {
        &self.connector_recipients.projections
    }

    pub(crate) const fn plan_recipients(&self) -> &Set<u16> {
        &self.connector_recipients.plans
    }

    pub(crate) fn application_judges_entrances(&self) -> bool {
        for declaration in &self.declarations {
            if declaration.judges_entrances {
                return true;
            }
        }
        false
    }

    pub(crate) fn effect_kind(&self, connector: u16, kind: u16) -> Option<&EffectKind> {
        for declaration in &self.declarations {
            if declaration.connector == Connector(connector) {
                for effect in &declaration.effects {
                    if effect.kind == kind {
                        return Some(effect);
                    }
                }
                return None;
            }
        }
        None
    }
}

pub(crate) fn assert_connector_registry(connectors: &[u16]) {
    assert!(!connectors.contains(&RECURRING), "the core reserves its recurring connector number");
    for connector in connectors {
        let mut count = 0_u32;
        for other in connectors {
            if connector == other {
                count = count.checked_add(1).expect("bounded connector registry");
            }
        }
        assert_eq!(count, 1, "connector numbers are unique");
    }
}
