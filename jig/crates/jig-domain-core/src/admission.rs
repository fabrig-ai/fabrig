//! Admission of party and task changes (`jig/docs/design/domain/engine/vocabulary.md`, 1.4, and `jig/docs/design/domain/engine/views.md`, 5).

pub(crate) mod amendments;
pub(crate) mod as_allowed;
pub(crate) mod authority_facts;
pub(crate) mod batches;
pub(crate) mod compound;
pub(crate) mod deadlines;
pub(crate) mod escalation;
pub(crate) mod goal_of;
pub(crate) mod messages;
pub(crate) mod person_task;
pub(crate) mod policy;
pub(crate) mod projects;
pub(crate) mod proposal_budget;
pub(crate) mod proposals;
pub(crate) mod roles;

pub(crate) mod goals;

pub(crate) mod deletion;
pub(crate) mod visibility;
