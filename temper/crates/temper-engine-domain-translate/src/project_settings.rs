//! Translate the core and forge's facts into project-settings judgements
//! (temper/docs/design/domain/routing.md, 6).
use alloc::boxed::Box;
use jig_domain_core::Core;
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, settings};

mod areas;
mod dependencies;
mod follows;
mod landing;
mod repairs;

pub use dependencies::words as dependency_words;
pub use follows::{defaults as follow_defaults, words as follow_words};
pub use repairs::restored_repairs;

pub use landing::{repair_refusal, turn_refusal};

/// Refuse unavailable resources, and file-held gates when judging an apply or acceptance.
#[must_use]
pub fn refusal(
    core: &Core,
    forge: &forge::Domain,
    asked: &settings::Asked,
    standing_owner: bool,
    check_file_held_gates: bool,
) -> Option<Box<[u8]>> {
    follows::refusal(core, forge, asked, standing_owner)
        .or(dependencies::refusal(core, asked))
        .or(landing::gates_refusal(forge, asked, check_file_held_gates))
}

/// Name an area owner or triager absent from the project or deployment.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn owner_refusal_words(
    core: &Core,
    forge: &forge::Domain,
    bounds: &settings::Bounds,
    asked: &settings::Asked,
    check_file: bool,
) -> Option<Box<[u8]>> {
    if check_file && let Some(why) = areas::file_refusal(core, forge, asked) {
        return Some(why);
    }
    match owner_refusal(core, forge, bounds, asked) {
        Some(why) => Some(why.words()),
        None => None,
    }
}
fn owner_refusal(
    core: &Core,
    forge: &forge::Domain,
    bounds: &settings::Bounds,
    asked: &settings::Asked,
) -> Option<settings::Refusal> {
    let value = match &asked.edit {
        settings::Edit::Set(value) => &value.value,
        settings::Edit::Remove | settings::Edit::Reset => return None,
    };
    match value {
        settings::Value::ProjectAreas(value) => {
            let kept = if forge.project_areas(asked.scope).source.is_some() {
                forge.project_area_owners(asked.scope)
            } else {
                &[]
            };
            for area in &value.areas {
                if !kept.contains(area) && !owner_of_project(core, bounds, asked.scope, &area.owner) {
                    let mut name = List::uncapped();
                    for part in [b"area ".as_slice(), area.name.as_ref()] {
                        for &byte in part {
                            name.push(byte).expect("bounded area name");
                        }
                    }
                    return Some(settings::Refusal::Owner { name: name.into_boxed(), owner: area.owner.clone() });
                }
            }
            None
        }
        settings::Value::ProjectTriager(value) => {
            if owner_of_project(core, bounds, asked.scope, &value.owner) {
                None
            } else {
                Some(settings::Refusal::Owner { name: b"triager".as_slice().into(), owner: value.owner.clone() })
            }
        }
        settings::Value::Landing(_)
        | settings::Value::Gates(_)
        | settings::Value::Rule(_)
        | settings::Value::Charter(_)
        | settings::Value::Questions(_)
        | settings::Value::Ways(_)
        | settings::Value::Classes(_)
        | settings::Value::Goal(_)
        | settings::Value::CharterWords(_)
        | settings::Value::ProjectWords(_)
        | settings::Value::Dependency(_)
        | settings::Value::Follow(_)
        | settings::Value::AgentFigures(_)
        | settings::Value::Welcome(_)
        | settings::Value::Limits(_) => None,
    }
}
fn owner_of_project(core: &Core, bounds: &settings::Bounds, project: u32, owner: &settings::AreaOwner) -> bool {
    match owner {
        settings::AreaOwner::Task(number) => {
            let Some(task) = core.tasks.task(*number) else { return false };
            if task.project != project {
                return false;
            }
            match task.phase {
                jig_domain_tasks::Phase::Ended(_) => false,
                jig_domain_tasks::Phase::Closing(_)
                | jig_domain_tasks::Phase::Waiting
                | jig_domain_tasks::Phase::Active(_)
                | jig_domain_tasks::Phase::Held { .. } => true,
            }
        }
        settings::AreaOwner::Party(number) => core.people.role(*number, project).is_some(),
        settings::AreaOwner::Role(number) => *number < bounds.roles,
        settings::AreaOwner::Charter(number) => *number > 0 && *number <= jig_domain_people::NUMBERS,
        settings::AreaOwner::CharterNamed(name) => jig_domain_people::is_name(name),
    }
}
