//! Domain records translated to generated store families (protocol/store/records.md, 1).
pub mod accounts;
pub mod component;
pub mod convert;
pub mod core;
pub mod job_specs;
pub mod layouts;
mod lowering;
pub mod notes;
pub use lowering::{Lowered, lowering};
pub mod people;
mod pieces;
pub mod settings;
pub mod tasks;
use alloc::boxed::Box;
use jig_domain_core_vocabulary as domain;
use job_specs::JobSpecs;

/// Generated family bounds derived from the component's limits (protocol/store/README.md, 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub settings: crate::settings_v3::Limits,
    pub core: crate::core_v6::Limits,
    pub tasks: crate::tasks_v13::Limits,
    pub people: crate::people_v17::Limits,
    pub notes: crate::notes_v1::Limits,
}

#[must_use]
pub fn limits(domain: &domain::Limits) -> Option<View> {
    let tasks = tasks::limits(&domain.tasks)?;
    let notes = notes::limits(&domain.notes)?;
    let core = core::limits(domain, &tasks, &notes)?;
    Some(View { core, tasks, notes, settings: settings::limits(domain)?, people: people::limits(domain)? })
}

/// The catalogue's names in number order: settings and the people family keep
/// indexed models by name (protocol/store/records.md, 1).
#[must_use]
pub fn names(models: &[domain::Model]) -> Box<[domain::settings::ModelName]> {
    domain::settings::model_names(models)
}
/// Encode a record through its owning family; `names` are [`names`] of today's catalogue.
#[must_use]
pub fn encode(row: &domain::Record, limits: &View, names: &[domain::settings::ModelName]) -> Option<Box<[u8]>> {
    encode_with_specs(row, limits, names, JobSpecs::Undeclared)
}

/// Encode a record, stamping the binary layout id on every job spec it holds.
#[must_use]
pub fn encode_with_specs(
    row: &domain::Record,
    limits: &View,
    names: &[domain::settings::ModelName],
    specs: JobSpecs<'_>,
) -> Option<Box<[u8]>> {
    match row {
        domain::Record::Core(domain::CoreRecord::Settings(row)) => settings::encode(row, &limits.settings, names).ok(),
        domain::Record::Core(row) => core::encode_with_specs(row, limits, specs).ok(),
        domain::Record::Tasks(row) => tasks::encode_with_specs(row, &limits.tasks, names, specs).ok(),
        domain::Record::People(row) => people::encode(row, &limits.people, names).ok(),
        domain::Record::Notes(row) => notes::encode(row, &limits.notes).ok(),
        domain::Record::Accounts(row) => accounts::encode(row).ok(),
    }
}

/// The key's child selects the one decoder for its value; `names` are [`names`] of today's
/// catalogue.
#[must_use]
pub fn decode(
    key: &domain::Key,
    bytes: &[u8],
    limits: &View,
    names: &[domain::settings::ModelName],
) -> Option<domain::Record> {
    decode_with_specs(key, bytes, limits, names, JobSpecs::Undeclared)
}

/// Decode a record, converting any kept job specs to the binary's layout.
#[must_use]
pub fn decode_with_specs(
    key: &domain::Key,
    bytes: &[u8],
    limits: &View,
    names: &[domain::settings::ModelName],
    specs: JobSpecs<'_>,
) -> Option<domain::Record> {
    match key {
        domain::Key::Core(domain::CoreKey::Settings(key)) => Some(domain::Record::Core(domain::CoreRecord::Settings(
            settings::decode(key, bytes, &limits.settings, names).ok()?,
        ))),
        domain::Key::Core(_) => Some(domain::Record::Core(core::decode_with_specs(bytes, limits, specs).ok()?)),
        domain::Key::Tasks(jig_domain_core_vocabulary::tasks::Key::LiveCold(number)) => Some(domain::Record::Tasks(
            tasks::decode_cold_with_specs(*number, bytes, &limits.tasks, names, specs).ok()?,
        )),
        domain::Key::Tasks(key) => {
            Some(domain::Record::Tasks(tasks::decode_with_specs(Some(key), bytes, &limits.tasks, names, specs).ok()?))
        }
        domain::Key::People(_) => Some(domain::Record::People(people::decode(bytes, &limits.people, names).ok()?)),
        domain::Key::Notes(_) => Some(domain::Record::Notes(notes::decode(bytes, &limits.notes).ok()?)),
        domain::Key::Accounts(_) => Some(domain::Record::Accounts(accounts::decode(bytes).ok()?)),
    }
}
