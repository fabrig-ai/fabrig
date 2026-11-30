//! Connector-owned subjects and parts (`domain/connectors-facts.md`, 1.5;
//! `client/domain/root.md`, section 6). Reads do not mutate their source state.
use crate::{ApplicationObject, Domain, Limits, Request};
use skein_lib::{List, Queue, Token};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClientScope {
    Project(u32),
    Deployment,
    Own,
}

/// Requested slice of connector-owned rows; other cursor kinds are unknown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClientWindow {
    pub rows: u32,
    pub after: Option<ClientCursor>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClientCursor {
    Number(u64),
    Unknown,
}

/// The root gives this owner's typed subject a fresh opaque name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClientSubject {
    Object { project: u32, object: u64 },
    Panel { project: u32, task: u64 },
    Result { project: u32, task: u64 },
    Effect { project: u32, proposal: u64 },
    Outbox { project: u32, entry: u64 },
    Hold { project: u32, task: u64 },
    Project { project: u32 },
    Deployment,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentMissing {
    Unknown,
    NotAllowed,
}

/// What this owner knows of a named resource, including an absent/stale fact.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ClientResource {
    pub path: crate::Path,
    pub role: crate::ResourceRole,
    pub hold: crate::Hold,
    pub fact: Option<crate::Fact>,
}

/// Whether the connector supplies a system diagnostic in its deployment document.
/// No system response or rate budget is retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticAvailability {
    /// This connector does not keep the diagnostic.
    NotKept,
}

/// Whole current values; paths and lists keep this connector's bounds.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ClientDocument {
    Object {
        object: u64,
        now: ApplicationObject,
    },
    Panel {
        task: u64,
        procedure: Option<crate::ProcedureState>,
        result: Option<u16>,
        resources: List<ClientResource>,
        effects: List<crate::OutboxEntry>,
    },
    Result {
        task: u64,
        code: u16,
    },
    Effect {
        proposal: u64,
        task: u64,
        effect: crate::Effect,
        description: crate::Description,
    },
    Outbox {
        entry: crate::OutboxEntry,
        description: crate::Description,
    },
    Hold {
        task: u64,
        resources: List<ClientResource>,
        effects: List<crate::OutboxEntry>,
    },
    Project {
        project: u32,
        resources: List<ClientResource>,
    },
    Deployment {
        outbox: List<crate::OutboxEntry>,
        subject_limit: u32,
        staged_limit: u32,
        request_budget: DiagnosticAvailability,
        system_last_response: DiagnosticAvailability,
    },
}

pub(crate) fn prepare(domain: &mut Domain, token: Token, subject: ClientSubject) {
    // A full bounded table leaves this name unknown; construction gives one terminal.
    let _prepared = domain.client_subjects.insert(token, subject);
}

fn scoped(scope: ClientScope, project: u32) -> Result<(), DocumentMissing> {
    if scope == ClientScope::Project(project) { Ok(()) } else { Err(DocumentMissing::Unknown) }
}

fn task(domain: &Domain, project: u32, number: u64) -> Result<&[crate::Path], DocumentMissing> {
    match domain.tasks.get(&number) {
        Some(crate::Record::Task { project: owner, resources, .. }) if *owner == project => Ok(resources),
        Some(
            crate::Record::Task { .. }
            | crate::Record::ApplicationObject { .. }
            | crate::Record::ApplicationAnswer { .. }
            | crate::Record::Proposal { .. }
            | crate::Record::Procedure(_)
            | crate::Record::ProcedureDelegateOutcome { .. }
            | crate::Record::Result { .. }
            | crate::Record::Adoption { .. }
            | crate::Record::Subscription { .. }
            | crate::Record::Pool { .. }
            | crate::Record::Outbox(_)
            | crate::Record::Made { .. }
            | crate::Record::SettingDefault { .. }
            | crate::Record::SettingChange { .. }
            | crate::Record::SettingReplaced { .. }
            | crate::Record::SettingProposal { .. },
        ) => Err(DocumentMissing::Unknown),
        None => match domain.procedures.get(&number) {
            Some(procedure) if procedure.project == project => Ok(&[]),
            Some(_) | None => Err(DocumentMissing::Unknown),
        },
    }
}

fn resource(domain: &Domain, project: u32, path: &crate::Path) -> Result<ClientResource, DocumentMissing> {
    let role = domain.resource_role(project, path).ok_or(DocumentMissing::Unknown)?;
    let specification = crate::domain::resource_spec(&domain.config, path).ok_or(DocumentMissing::Unknown)?;
    Ok(ClientResource {
        path: path.clone(),
        role,
        hold: specification.hold,
        fact: crate::requirements::current(domain, path),
    })
}

fn resources(
    domain: &Domain,
    limits: &Limits,
    project: u32,
    paths: &[crate::Path],
    window: ClientWindow,
) -> Result<List<ClientResource>, DocumentMissing> {
    let mut values = List::with_capacity(limits.resources_per_task);
    for (index, path) in paths.iter().enumerate() {
        if !in_window(
            window,
            u64::try_from(index).expect("bounded resource index").checked_add(1).expect("bounded row"),
            values.len(),
        ) {
            continue;
        }
        values.push(resource(domain, project, path)?).expect("admitted task resource count");
    }
    Ok(values)
}

fn effects(domain: &Domain, limits: &Limits, task: Option<u64>, window: ClientWindow) -> List<crate::OutboxEntry> {
    let mut effects = List::with_capacity(limits.entries);
    for (_, entry) in &domain.outbox.entries {
        if (task.is_none() || task == Some(entry.task)) && in_window(window, entry.number, effects.len()) {
            effects.push(entry.clone()).expect("bounded outbox entries");
        }
    }
    effects
}

fn description(domain: &Domain, effect: &crate::Effect) -> Result<crate::Description, DocumentMissing> {
    let mut kind = None;
    for configured in &domain.config.kinds {
        if configured.kind == effect.kind {
            kind = Some(configured);
            break;
        }
    }
    let kind = kind.ok_or(DocumentMissing::Unknown)?;
    let description = crate::Description {
        kind: effect.kind,
        resources: effect.resources.clone(),
        purpose: effect.purpose,
        condition: effect.condition.is_some(),
        form: kind.form,
        recovery: kind.recovery,
        price: kind.price,
        state: effect.state,
    };
    Ok(description)
}

fn make(
    domain: &Domain,
    limits: &Limits,
    scope: ClientScope,
    token: Token,
    _party: u64,
    window: ClientWindow,
) -> Result<ClientDocument, DocumentMissing> {
    let after = match window.after {
        None => 0,
        Some(ClientCursor::Number(number)) => number,
        Some(ClientCursor::Unknown) => return Err(DocumentMissing::Unknown),
    };
    let subject = domain.client_subjects.get(&token).ok_or(DocumentMissing::Unknown)?;
    match subject {
        ClientSubject::Object { project, object } => {
            scoped(scope, *project)?;
            let specification = domain.specification_resource(*object).ok_or(DocumentMissing::Unknown)?;
            match domain.resource_role(*project, &specification.path) {
                Some(
                    crate::ResourceRole::Owned | crate::ResourceRole::Participating | crate::ResourceRole::Context,
                ) => {}
                Some(crate::ResourceRole::Unavailable) | None => return Err(DocumentMissing::Unknown),
            }
            if let Some(fact) = crate::requirements::current(domain, &specification.path)
                && fact.state.is_none()
                && !fact.pending
            {
                return Err(DocumentMissing::Unknown);
            }
            Ok(ClientDocument::Object { object: *object, now: domain.application.object(*object) })
        }
        ClientSubject::Panel { project, task: number } => {
            scoped(scope, *project)?;
            let paths = task(domain, *project, *number)?;
            Ok(ClientDocument::Panel {
                task: *number,
                procedure: domain.procedures.get(number).cloned(),
                result: domain.results.get(number).copied(),
                resources: resources(domain, limits, *project, paths, window)?,
                effects: effects(domain, limits, Some(*number), window),
            })
        }
        ClientSubject::Result { project, task: number } => {
            scoped(scope, *project)?;
            task(domain, *project, *number)?;
            let code = domain.results.get(number).copied().ok_or(DocumentMissing::Unknown)?;
            Ok(ClientDocument::Result { task: *number, code })
        }
        ClientSubject::Effect { project, proposal } => {
            scoped(scope, *project)?;
            let (owner_project, number, effect) =
                domain.outbox.proposals.get(proposal).ok_or(DocumentMissing::Unknown)?;
            scoped(scope, *owner_project)?;
            let description = description(domain, effect)?;
            Ok(ClientDocument::Effect { proposal: *proposal, task: *number, effect: effect.clone(), description })
        }
        ClientSubject::Outbox { project, entry: number } => {
            scoped(scope, *project)?;
            for (_, entry) in &domain.outbox.entries {
                if entry.number == *number {
                    task(domain, *project, entry.task)?;
                    return Ok(ClientDocument::Outbox {
                        entry: entry.clone(),
                        description: description(domain, &entry.effect)?,
                    });
                }
            }
            Err(DocumentMissing::Unknown)
        }
        ClientSubject::Hold { project, task: number } => {
            scoped(scope, *project)?;
            Ok(ClientDocument::Hold {
                task: *number,
                resources: resources(domain, limits, *project, task(domain, *project, *number)?, window)?,
                effects: effects(domain, limits, Some(*number), window),
            })
        }
        ClientSubject::Project { project } => {
            scoped(scope, *project)?;
            let mut resources = List::with_capacity(limits.adoptions);
            for (index, specification) in domain.config.resources.iter().enumerate() {
                let row = u64::try_from(index).expect("bounded resource index").checked_add(1).expect("bounded row");
                if row > after
                    && resources.len() < window.rows
                    && domain.adoptions.get(&(*project, specification.path.clone())).is_some()
                {
                    resources.push(resource(domain, *project, &specification.path)?).expect("bounded adoptions");
                }
            }
            Ok(ClientDocument::Project { project: *project, resources })
        }
        ClientSubject::Deployment => {
            if scope != ClientScope::Deployment && scope != ClientScope::Own {
                return Err(DocumentMissing::Unknown);
            }
            Ok(ClientDocument::Deployment {
                outbox: effects(domain, limits, None, window),
                subject_limit: limits.values,
                staged_limit: limits.staged,
                request_budget: DiagnosticAvailability::NotKept,
                system_last_response: DiagnosticAvailability::NotKept,
            })
        }
    }
}

fn in_window(window: ClientWindow, number: u64, count: u32) -> bool {
    let after = match window.after {
        Some(ClientCursor::Number(number)) => number,
        None | Some(ClientCursor::Unknown) => 0,
    };
    number > after && count < window.rows
}

#[expect(clippy::too_many_arguments, reason = "construction carries its owner and requested slice")]
pub(crate) fn document(
    domain: &Domain,
    limits: &Limits,
    watcher: Token,
    scope: ClientScope,
    subject: Token,
    party: u64,
    window: ClientWindow,
    out: &mut Queue<Request>,
) {
    let document = make(domain, limits, scope, subject, party, window);
    out.push(Request::Document { watcher, subject, document });
}

pub(crate) fn read(
    domain: &mut Domain,
    limits: &Limits,
    scope: ClientScope,
    read: Token,
    party: u64,
    window: ClientWindow,
    out: &mut Queue<Request>,
) {
    let answer = make(domain, limits, scope, read, party, window);
    domain.client_subjects.remove(&read);
    out.push(Request::ReadAnswered { read, answer });
}

/// Owned allocation moved to the root's journal, including nested paths.
#[must_use]
pub fn document_bound(limits: &Limits) -> Option<u64> {
    let path = u64::from(limits.path_segments).checked_mul(u64::from(limits.segment_bytes).checked_add(16)?)?;
    let paths = u64::from(limits.resources_per_effect)
        .checked_mul(path.checked_add(u64::try_from(size_of::<crate::Path>()).ok()?)?)?;
    let effects = List::<crate::OutboxEntry>::price(limits.entries)?
        .checked_add(u64::from(limits.entries).checked_mul(paths)?)?;
    let resources = List::<ClientResource>::price(limits.resources_per_task)?
        .checked_add(u64::from(limits.resources_per_task).checked_mul(path)?)?;
    let panel = resources.checked_add(effects)?.checked_add(path)?;
    let project =
        List::<ClientResource>::price(limits.adoptions)?.checked_add(u64::from(limits.adoptions).checked_mul(path)?)?;
    u64::try_from(size_of::<ClientDocument>()).ok()?.checked_add(panel.max(project).max(paths.checked_mul(2)?))
}
