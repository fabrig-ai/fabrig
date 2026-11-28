//! Give jig the project's charter set (temper/docs/design/domain/agent/project-charters.md, 3–4).
use alloc::boxed::Box;
use jig_domain_contract::{Up, lifecycle};
use jig_domain_core::{CharterPart, ComposedCharter, Event, ProjectCharter, ProjectCharters};
use jig_domain_tasks::{REASON_NAMES, Reasons};
use skein_lib::{Env, List, bytes};
use temper_protocol_temper_dir::{self as method, AgentCharter, Executor};

use super::{Decision, Domain, Limits, commit_text, forge, repository_name};
use crate::{Delivery, Fact, ProjectChartersDiagnostic, ProjectChartersFault};

const WAYS_TOML: &[u8] = b".temper/ways.toml";

pub(super) fn moved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: &forge::DotTemperRevision) {
    let offered = has_ways(row);
    if offered || domain.engine.core().project_charters(row.project) != 0 {
        let set = read(domain, row, offered);
        give(domain, env, decision, set);
    }
}

/// A way's creation can use only the set at the revision it resolves.
pub(in crate::route) fn ensure(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    revision: u64,
) {
    if revision == 0 || domain.engine.core().project_charters(project) == revision {
        return;
    }
    let row = domain.forge.temper_revision(project).expect("the work resolved an own revision");
    let set = read(domain, row, true);
    give(domain, env, decision, set);
}

pub(super) fn begin_restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    if let Some(project) = next(domain, 0) {
        resume(env, decision, Some(project));
    } else {
        restored(domain);
    }
}

/// Each backfill gets its own decision; the core advances past the forge only
/// once the last of these decisions is durable.
pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    if domain.engine.core().stopping() || domain.settling.active() {
        return;
    }
    if let Some(project) = project {
        let row = domain.forge.temper_revision(project).expect("the loaded revision waits for this backfill");
        let set = read(domain, row, true);
        give(domain, env, decision, set);
        resume(env, decision, next(domain, project));
    } else {
        restored(domain);
    }
}

fn next(domain: &Domain, mut after: u32) -> Option<u32> {
    while let Some(row) = domain.forge.next_temper_revision(after) {
        if has_ways(row) && row.number != domain.engine.core().project_charters(row.project) {
            return Some(row.project);
        }
        after = row.project;
    }
    None
}

fn resume(env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    super::emit(decision, &env.limits, Delivery::Resume(crate::StartResume::ProjectCharters(project)));
}

fn restored(domain: &mut Domain) {
    crate::route::forge_up(domain, Up::Lifecycle(lifecycle::Up::Done { stage: forge::RestartStage::Restored }));
}

fn has_ways(row: &forge::DotTemperRevision) -> bool {
    revision_file(row, WAYS_TOML).is_some()
}

#[expect(clippy::manual_find, reason = "step code scans the revision without a closure")]
fn revision_file<'a>(row: &'a forge::DotTemperRevision, path: &[u8]) -> Option<&'a forge::DotTemperFile> {
    for file in &row.files {
        if file.path.as_ref() == path {
            return Some(file);
        }
    }
    None
}

fn give(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    set: Result<Option<ProjectCharters>, ProjectChartersDiagnostic>,
) {
    match set {
        Ok(Some(set)) => {
            let out = super::step_core(domain, env, Event::ProjectCharters(set));
            crate::route::route_engine_requests(domain, env, decision, out);
        }
        Ok(None) => {}
        Err(fault) => super::super::diagnostics::emit(domain, Fact::ProjectCharters(fault)),
    }
}

fn read(
    domain: &Domain,
    row: &forge::DotTemperRevision,
    offered: bool,
) -> Result<Option<ProjectCharters>, ProjectChartersDiagnostic> {
    let Some(commit) = &row.commit else { return Ok(None) };
    let Some(home) = domain.forge.repository(row.home) else { return Ok(None) };
    if home.project != row.project || domain.forge.home(row.project).is_none() {
        return Ok(None);
    }
    let (charters, composed) = if offered {
        let charters = read_files(row)?;
        let composed = read_composed(row, &charters)?;
        (charters, composed)
    } else {
        (Box::<[ProjectCharter]>::default(), Box::<[ComposedCharter]>::default())
    };
    let source = source(home, commit);
    Ok(Some(ProjectCharters { project: row.project, revision: row.number, source, charters, composed }))
}

pub(in crate::route) fn source(home: &forge::Repository, commit: &skein_forge::api::Commit) -> Box<[u8]> {
    let digits = commit_text(commit);
    let prefix = digits.get(..12).expect("a commit has at least twelve hex digits");
    bytes::concat(&[&repository_name(home), b" at ", prefix])
}

fn read_composed(
    row: &forge::DotTemperRevision,
    charters: &[ProjectCharter],
) -> Result<Box<[ComposedCharter]>, ProjectChartersDiagnostic> {
    let file = revision_file(row, WAYS_TOML).expect("the revision offers ways");
    let offers = match method::read_ways_toml(&file.bytes) {
        Ok(offers) => offers,
        Err(faults) => return Err(way_unreadable(row, file, &faults)),
    };
    let mut composed = List::uncapped();
    for name in &offers.offer {
        let path = bytes::concat(&[b".temper/ways/", name, b".toml"]);
        let Some(file) = revision_file(row, &path) else { return Err(missing(row, &path)) };
        let way = match method::read_way(name, &file.bytes) {
            Ok(way) => way,
            Err(faults) => return Err(way_unreadable(row, file, &faults)),
        };
        for recipe in way.tasks {
            if let Some(charter) = assemble(row, charters, &way.name, recipe)? {
                composed.push(charter).expect("the revision bounds offered ways and recipes");
            }
        }
    }
    Ok(composed.into_boxed())
}

fn assemble(
    row: &forge::DotTemperRevision,
    charters: &[ProjectCharter],
    way: &[u8],
    recipe: method::Recipe,
) -> Result<Option<ComposedCharter>, ProjectChartersDiagnostic> {
    let (instructions, parts, settings) = match recipe.executor {
        Executor::Agent { charter: AgentCharter::Composed { instructions, parts }, settings } => {
            (instructions, parts, settings)
        }
        Executor::Agent { charter: AgentCharter::Named(_), .. }
        | Executor::Change
        | Executor::Gathering
        | Executor::Person => return Ok(None),
    };
    let mut text = List::with_capacity(15); // At most eight files and seven separators.
    let mut fallback = None;
    for name in &instructions {
        let file = charter_file(row, charters, name)?;
        if text.is_empty() {
            fallback = Some(&file.settings);
        } else {
            text.push(b"\n\n".as_slice()).expect("one separator between files");
        }
        text.push(file.instructions.as_ref()).expect("one text per file");
    }
    let mut built = List::with_capacity(u32::try_from(parts.len()).expect("way reader bounds parts"));
    for part in parts {
        let file = charter_file(row, charters, &part.file)?;
        let mut on = Reasons::EMPTY;
        for reason in &part.on {
            on = on.union(*reason);
        }
        built.push(CharterPart { on, instructions: file.instructions.clone() }).expect("one part per file link");
    }
    let settings = match settings {
        Some(settings) => settings,
        None => fallback.expect("way reader requires a first file").clone(),
    };
    Ok(Some(ComposedCharter {
        way: way.into(),
        recipe: recipe.name,
        settings,
        instructions: bytes::concat(text.as_slice()),
        parts: built.into_boxed(),
    }))
}

fn charter_file<'a>(
    row: &forge::DotTemperRevision,
    charters: &'a [ProjectCharter],
    name: &[u8],
) -> Result<&'a ProjectCharter, ProjectChartersDiagnostic> {
    for charter in charters {
        if charter.name.as_ref() == name {
            return Ok(charter);
        }
    }
    Err(missing(row, &bytes::concat(&[b".temper/charters/", name, b".md"])))
}

fn missing(row: &forge::DotTemperRevision, path: &[u8]) -> ProjectChartersDiagnostic {
    ProjectChartersDiagnostic {
        project: row.project,
        revision: row.number,
        fault: ProjectChartersFault::Unreadable { path: path.into(), line: 0, why: "missing from revision".into() },
    }
}

#[expect(clippy::disallowed_methods, reason = "the way reader's diagnostic is UTF-8 text")]
fn way_unreadable(
    row: &forge::DotTemperRevision,
    file: &forge::DotTemperFile,
    faults: &[method::Fault],
) -> ProjectChartersDiagnostic {
    let fault = faults.first().expect("the way reader reported a fault");
    let why = core::str::from_utf8(&fault.why).expect("the way reader writes UTF-8");
    unreadable(row, file, fault.line, why.into())
}

#[expect(clippy::disallowed_methods, reason = "the shared charter reader takes the text of a judged file")]
fn read_files(row: &forge::DotTemperRevision) -> Result<Box<[ProjectCharter]>, ProjectChartersDiagnostic> {
    let mut reasons = [""; REASON_NAMES.len()];
    for (text, name) in reasons.iter_mut().zip(REASON_NAMES) {
        *text = core::str::from_utf8(name).expect("jig's reason names are ASCII");
    }
    let mut charters = List::uncapped();
    for file in &row.files {
        let Some(path) = file.path.strip_prefix(b".temper/charters/") else { continue };
        let Some(name) = path.strip_suffix(b".md") else { continue };
        if name.contains(&b'/') {
            continue;
        }
        let read = match core::str::from_utf8(&file.bytes) {
            Ok(text) => match temper_charter_set::read_charter(text, &reasons) {
                Ok(read) => read,
                Err(fault) => {
                    return Err(unreadable(row, file, fault.line, alloc::fmt::format(format_args!("{fault}")).into()));
                }
            },
            Err(_error) => return Err(unreadable(row, file, 0, "not UTF-8".into())),
        };
        let settings = match read.settings {
            Some(settings) => settings.into_boxed_bytes(),
            None => Box::from(name),
        };
        let mut parts = List::with_capacity(u32::try_from(read.parts.len()).expect("parts are bounded by file bytes"));
        for part in read.parts {
            let mut on = Reasons::EMPTY;
            for reason in part.reasons {
                on = on.union(Reasons::named(reason.as_bytes()).expect("the reader checked jig's reason names"));
            }
            parts.push(CharterPart { on, instructions: part.text.into_boxed_bytes() }).expect("one part per heading");
        }
        let charter = ProjectCharter {
            name: Box::from(name),
            settings,
            instructions: read.instructions.into_boxed_bytes(),
            parts: parts.into_boxed(),
        };
        charters.push(charter).expect("one charter per file");
    }
    Ok(charters.into_boxed())
}

fn unreadable(
    row: &forge::DotTemperRevision,
    file: &forge::DotTemperFile,
    line: u32,
    why: Box<str>,
) -> ProjectChartersDiagnostic {
    ProjectChartersDiagnostic {
        project: row.project,
        revision: row.number,
        fault: ProjectChartersFault::Unreadable { path: file.path.clone(), line, why },
    }
}
