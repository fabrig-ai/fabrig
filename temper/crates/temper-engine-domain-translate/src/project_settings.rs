//! Translate settings handoff facts and the forge's own records into project-settings judgements
//! (temper/docs/design/domain/routing.md, 6).
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::Phase,
    settings::{Facts, Member, Task, Values},
};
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

pub use landing::turn_refusal;

/// Refuse unavailable resources, and changes to file-held settings at apply or acceptance.
#[must_use]
pub fn refusal(
    facts: &Facts,
    forge: &forge::Domain,
    asked: &settings::Asked,
    standing_owner: bool,
    check_file: bool,
) -> Option<Box<[u8]>> {
    if check_file && let Some(why) = landing::home_file_refusal(forge, asked) {
        return Some(why);
    }
    follows::refusal(facts, forge, asked, standing_owner)
        .or(dependencies::refusal(&facts.projects, asked))
        .or(landing::gates_refusal(forge, asked, check_file))
}

/// Name an area owner or triager absent from the project or deployment.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn owner_refusal_words(
    facts: &Facts,
    forge: &forge::Domain,
    bounds: &settings::Bounds,
    asked: &settings::Asked,
    check_file: bool,
) -> Option<Box<[u8]>> {
    if check_file && let Some(why) = areas::file_refusal(facts, forge, asked) {
        return Some(why);
    }
    match owner_refusal(facts, forge, bounds, asked) {
        Some(why) => Some(why.words()),
        None => None,
    }
}
fn owner_refusal(
    facts: &Facts,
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
                if !kept.contains(area) && !owner_of_project(facts, bounds, asked.scope, &area.owner) {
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
            if owner_of_project(facts, bounds, asked.scope, &value.owner) {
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
        | settings::Value::Ways
        | settings::Value::Classes(_)
        | settings::Value::Goal(_)
        | settings::Value::CharterWords(_)
        | settings::Value::ProjectWords
        | settings::Value::Dependency(_)
        | settings::Value::Follow(_)
        | settings::Value::AgentFigures(_)
        | settings::Value::Welcome(_)
        | settings::Value::Limits(_) => None,
    }
}
fn owner_of_project(facts: &Facts, bounds: &settings::Bounds, project: u32, owner: &settings::AreaOwner) -> bool {
    match owner {
        settings::AreaOwner::Task(number) => {
            let Some(task) = task(facts, project, *number) else { return false };
            match task.phase {
                Phase::Ended(_) => false,
                Phase::Closing(_) | Phase::Waiting | Phase::Active(_) | Phase::Held { .. } => true,
            }
        }
        settings::AreaOwner::Party(number) => member(facts, project, *number).is_some(),
        settings::AreaOwner::Role(number) => *number < bounds.roles,
        settings::AreaOwner::Charter(number) => *number > 0 && *number <= jig_domain_core_vocabulary::people::NUMBERS,
        settings::AreaOwner::CharterNamed(name) => jig_domain_core_vocabulary::people::is_name(name),
    }
}

/// The roster for an edited scope. An absent person is not a member there.
#[must_use]
pub fn members(facts: &Facts, project: u32) -> &[Member] {
    for roster in &facts.rosters {
        if roster.scope == project {
            return &roster.members;
        }
    }
    &[]
}

#[must_use]
#[expect(clippy::manual_find, reason = "step code searches the scope roster without a closure")]
pub fn member(facts: &Facts, project: u32, number: u64) -> Option<&Member> {
    for member in members(facts, project) {
        if member.number == number {
            return Some(member);
        }
    }
    None
}

#[must_use]
#[expect(clippy::manual_find, reason = "step code searches the task facts without a closure")]
pub fn task(facts: &Facts, project: u32, number: u64) -> Option<&Task> {
    for task in &facts.tasks {
        if task.project == project && task.number == number {
            return Some(task);
        }
    }
    None
}

/// Whether the task is still standing, rather than closing or ended.
#[must_use]
pub fn standing(phase: &Phase) -> bool {
    use jig_domain_contract::ops::Was;
    match phase {
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => true,
        Phase::Closing(_) | Phase::Ended(_) | Phase::Held { was: Was::Closing(_), .. } => false,
    }
}

#[must_use]
pub fn offered(values: &Values, number: u32) -> Option<&jig_domain_contract::settings::Charter> {
    for charter in &values.charters {
        if charter.made.number == number {
            return charter.offered.as_deref();
        }
    }
    None
}

fn project_name(facts: &Facts, number: u32) -> Option<&str> {
    for project in &facts.projects {
        if project.number == number {
            return project.name.as_deref();
        }
    }
    None
}
