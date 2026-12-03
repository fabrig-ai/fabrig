//! Resolve starts with a project's admitted settings (temper/docs/design/domain/ways/README.md, 4).
use super::WorkSettings;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::List;
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::work::{Refusal, offers::Origin, words};
use temper_engine_domain_ways::{CharterNames, Resolved, Resolving, WorkValues, resolve, resolve_chat};
use temper_protocol_temper_dir::{self as method, Way};
use temper_protocol_ways::Grant;

/// The selected way or the chartered start of a chat.
#[derive(Debug)]
pub enum StartRecipe {
    Way(Way),
    Chat(Box<method::Recipe>),
}

/// A start with its origin and the policy that narrows it.
#[derive(Debug)]
pub struct Selection<'a> {
    pub person: u64,
    pub start: StartRecipe,
    pub origin: Origin,
    pub grant: Option<&'a Grant>,
    pub roster: Option<&'a jig_domain_contract::settings::Roster>,
}

/// The charter names available at a work's revision.
#[derive(Debug)]
pub struct CharterBindings {
    project: List<method::Name>,
    composed: List<(method::Name, method::Name)>,
    deployment: List<(method::Name, u32)>,
}

impl CharterBindings {
    #[must_use]
    pub fn names(&self) -> CharterNames<'_> {
        CharterNames {
            project: self.project.as_slice(),
            composed: self.composed.as_slice(),
            deployment: self.deployment.as_slice(),
        }
    }
}

/// Return the charter names backed by the admitted settings at this revision.
/// # Panics
/// The deployment's offered charters exceed their own bound.
#[must_use]
pub fn charter_bindings(
    settings: &WorkSettings,
    forge: &forge::Domain,
    project: u32,
    revision: u64,
) -> CharterBindings {
    let mut charters = List::uncapped();
    let mut composed = List::uncapped();
    if let Some(set) = settings.set(project, revision) {
        for charter in &set.charters {
            if settings.charter_named(&charter.settings).is_some() {
                charters.push(charter.name.clone()).expect("the project bounds its charter set");
            }
        }
        for charter in &set.composed {
            if settings.charter_named(&charter.settings).is_some() {
                composed.push((charter.way.clone(), charter.recipe.clone())).expect("one per composed recipe");
            }
        }
    }
    let mut deployment = List::with_capacity(64);
    for charter in &forge.deployment_charters().offered {
        if let Some(number) = settings.charter_named(&charter.name) {
            deployment.push((charter.name.clone(), number)).expect("bounded deployment charters");
        }
    }
    CharterBindings { project: charters, composed, deployment }
}

#[must_use]
pub fn questions(forge: &forge::Domain, project: u32) -> method::Questions {
    match forge.project_questions(project) {
        temper_engine_domain_forge_change::Route::None => method::Questions::None,
        temper_engine_domain_forge_change::Route::Up => method::Questions::Up,
    }
}

/// Resolve a start against the forge facts and the admitted work settings.
/// # Errors
/// Missing templates, invalid recipes or approval signers, or a start beyond the grant.
/// # Panics
/// The work settings offer more than one shape for a creation template.
pub fn resolution_current(
    forge: &forge::Domain,
    settings: &WorkSettings,
    project: u32,
    connector: u16,
    text_bytes: u32,
    selection: &Selection<'_>,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    let Selection { person, start, origin: Origin { revision, source, ways }, grant, roster } = selection;
    let bindings = charter_bindings(settings, forge, project, *revision);
    let names = bindings.names();
    let mut shapes = List::with_capacity(3);
    for shape in settings.project_templates(project) {
        if let 1 | 2 | 8 = shape.number {
            if let tasks::Contract::Report { .. } = shape.contract {
                shapes.push(shape).expect("the three creation shapes");
            } else {
                return Err(words(b"the deployment's chat, goal and milestone templates must report"));
            }
        }
    }
    if shapes.len() != 3 {
        return Err(words(b"the deployment lacks the chat, goal or milestone template"));
    }
    let classes = forge.project_classes(project);
    let name = match start {
        StartRecipe::Way(way) => &way.name,
        StartRecipe::Chat(chat) => &chat.name,
    };
    let input = Resolving {
        ways: ways.as_deref(),
        stock: ways.is_none(),
        name: name.clone(),
        source: source.clone(),
        revision: *revision,
        questions: questions(forge, project),
        classes: &classes,
        values,
        charters: names.project,
        composed: names.composed,
        deployment: names.deployment,
        shapes: shapes.as_slice(),
        text_bytes,
        requester: tasks::PersonAddress::Person(*person),
        forge: connector,
    };
    let resolved = match start {
        StartRecipe::Way(way) => resolve(&input, way),
        StartRecipe::Chat(chat) => resolve_chat(&input, chat),
    };
    let resolved = match resolved {
        Ok(resolved) => resolved,
        Err(why) => return Err(Refusal::Unresolved(why)),
    };
    if let Some(why) = crate::kinds::work_signers(forge, project, *roster, &resolved.approvals) {
        return Err(Refusal::Approval(why));
    }
    if let Some(grant) = grant
        && let StartRecipe::Way(way) = start
        && let Some(why) = temper_engine_domain_ways::loosens(&input, way, grant)
    {
        return Err(Refusal::Words(why));
    }
    Ok(resolved)
}
