//! Extra in-process facts, projected only after the ordinary read admits its owner
//! (jig/docs/design/domain/engine/peers.md, 1).

use super::{
    Answer, ApplicationFacts, CharterFacts, EndedValue, Filter, Group, ModelFacts, NeedFacts, ProjectFacts, Read,
    SettingsWindow,
};
use crate::{
    Core, Limits,
    documents::{Document, Member, Text},
    settings::{Setting, Value},
};
use alloc::boxed::Box;
use jig_domain_contract::parts::{TaskFacts, WorkspacePolicy};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, bytes::utf8_prefix, length::usize_of};

pub(super) fn document(
    core: &Core,
    limits: &Limits,
    party: u64,
    read: &Read,
    document: &Document,
) -> Option<ApplicationFacts> {
    if let Document::Inbox(_) = document
        && let Read::Inbox { group: Group::Needs, filter: Filter { project: Some(project), goal: None }, from: None } =
            read
    {
        return project_needs(core, party, *project);
    }
    if let Document::Task(task) = document {
        let row = core.tasks.task(task.chip.number).expect("admitted live task");
        return Some(ApplicationFacts::Task(Box::new(super::parts::facts::task(core, limits, row))));
    }
    if let (Read::PersonTask { task }, Document::PersonTask(need)) = (read, document)
        && need.task.number == *task
        && let Some(row) = core.tasks.task(*task)
        && row.ended_at.is_none()
        && row.project == need.task.details.project
        && core.people.person_task_need(party, row.project, *task)
    {
        return Some(ApplicationFacts::Task(Box::new(super::parts::facts::task(core, limits, row))));
    }
    if let Document::Project(project) = document {
        return project_facts(core, limits, party, project.number);
    }
    if let Document::Settings(_) = document {
        return Some(ApplicationFacts::Settings(settings_window(core, limits)));
    }
    None
}

fn project_needs(core: &Core, party: u64, project: u32) -> Option<ApplicationFacts> {
    use jig_domain_people::EntryKind;
    if !core.open_project(project) || core.people.role(party, project).is_none() {
        return None;
    }
    let entries = core.people.inbox_needs(party)?;
    let mut needs = List::uncapped();
    for &entry in &entries {
        if entry.project != project {
            continue;
        }
        let mut asker = None;
        if let EntryKind::Question { message } = entry.kind
            && let Some(ticket) = core.tasks.question_ticket(entry.task, message)
            && ticket.by.is_none()
            && let Some(row) = core.tasks.task(ticket.asker)
            && row.project == project
        {
            asker = Some(ticket.asker);
        }
        needs.push(NeedFacts { entry, asker }).expect("subset of the addressed need census");
    }
    Some(ApplicationFacts::ProjectNeeds(needs))
}

pub(super) fn ended(answer: &Answer, retained: &mut Map<u64, TaskFacts>) -> Option<ApplicationFacts> {
    let Answer::Ended(ended) = answer else { return None };
    let EndedValue::Task { document, .. } = &ended.value else { return None };
    let facts = retained.remove(&document.chip.number)?;
    Some(ApplicationFacts::Task(Box::new(facts)))
}

pub(super) fn settings_window(core: &Core, limits: &Limits) -> SettingsWindow {
    SettingsWindow { newest: core.settings.current().newest(), oldest: super::settings::oldest(core, limits) }
}

fn project_facts(core: &Core, limits: &Limits, party: u64, project: u32) -> Option<ApplicationFacts> {
    let role = core.people.role(party, project)?;
    let policy = core.authority.policy(project)?;
    let mut models = tasks::Models::NONE;
    for named in &policy.roles {
        if named.number == role.number() {
            models = tasks::Models::Named(named.authority.models.bits());
            break;
        }
    }
    Some(ApplicationFacts::Project(Box::new(ProjectFacts {
        role,
        members: roster(core, project),
        policy: policy.clone(),
        templates: core.project_templates(project),
        charters: charters(core, limits),
        models: catalogue(core),
        offer: core.offer(tasks::Payer::Party(party), project, models),
        settings: settings_window(core, limits),
        application_settings: application_settings(core, project),
    })))
}

fn application_settings(core: &Core, project: u32) -> List<(Setting, Option<u32>)> {
    use crate::settings::application::Follows;
    let mut settings = List::uncapped();
    for (&setting, state) in &core.settings.current().applications {
        let Setting::Application { scope, .. } = setting else { continue };
        if scope == project {
            let revision = match state.follows {
                Follows::Default => None,
                Follows::Changed { revision } | Follows::Removed { revision } => Some(revision),
            };
            settings.push((setting, revision)).expect("bounded application settings");
        }
    }
    settings
}

fn roster(core: &Core, project: u32) -> List<Member> {
    let mut members = List::uncapped();
    let Some(holdings) = core.people.project_members(project) else { return members };
    for holding in holdings {
        let (Some(identity), Some(kind)) = (core.people.identity(holding.person), core.people.kind(holding.person))
        else {
            continue;
        };
        members
            .push(Member {
                party: holding.person,
                kind,
                role: holding.role,
                login: Text { bytes: identity.login.clone(), cut: false },
                name: Text { bytes: identity.name.clone(), cut: false },
            })
            .expect("bounded project roster");
    }
    members
}

fn charters(core: &Core, limits: &Limits) -> List<CharterFacts> {
    let mut charters = List::with_capacity(limits.tasks.charters);
    let inventory = crate::documents::settings_inventory(core);
    for line in &inventory.settings {
        let Setting::Charter(number) = line.setting else { continue };
        let Some(charter) = core.charter(number) else { continue };
        let policy = &charter.policy;
        charters
            .push(CharterFacts {
                number,
                name: charter.name.clone(),
                workspace: WorkspacePolicy {
                    tools: policy.tools,
                    inspect: policy.inspect,
                    modify: policy.modify,
                    shell: policy.shell,
                },
                agents: policy.agents,
                instructions: leading_sentence(&policy.instructions, limits.documents.text_bytes),
                model: policy.model.clone(),
                alternatives: policy.alternatives.clone(),
                rest: charter.rest,
                wake: charter.wake,
            })
            .expect("bounded current charter set");
    }
    charters
}

fn leading_sentence(instructions: &[u8], bytes: u32) -> Text {
    let mut sentence = instructions;
    for (at, pair) in instructions.windows(2).enumerate() {
        if pair == b". " || pair == b".\n" {
            sentence = instructions.get(..at.checked_add(1).expect("sentence end")).expect("sentence prefix");
            break;
        }
    }
    let sentence = sentence.trim_ascii();
    let prefix = utf8_prefix(sentence, usize_of(bytes));
    Text { bytes: Box::from(prefix), cut: prefix.len() != sentence.len() }
}

fn catalogue(core: &Core) -> List<ModelFacts> {
    let mut models = List::with_capacity(tasks::MODELS);
    for (at, model) in core.settings.configured().models.iter().enumerate() {
        if model.is_hole() {
            continue;
        }
        let number = u32::try_from(at).expect("bounded models").checked_add(1).expect("model number");
        let (shown, withdrawn) = if let Some(Value::Model(row)) = core.settings.current().value(Setting::Model(number))
        {
            (row.shown.clone(), row.withdrawn)
        } else {
            (None, false)
        };
        models
            .push(ModelFacts {
                index: u8::try_from(at).expect("bounded model index"),
                model: model.clone(),
                shown,
                withdrawn,
            })
            .expect("one row per configured model");
    }
    models
}
