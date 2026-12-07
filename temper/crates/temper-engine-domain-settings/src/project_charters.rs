//! Read and compose the project charter set from one home revision
//! (temper/docs/design/domain/agent/project-charters.md, 3–4).
use alloc::boxed::Box;
use jig_domain_core::{CharterPart, ComposedCharter, ProjectCharter, ProjectCharters};
use jig_domain_core_vocabulary::tasks::Reasons;
use skein_lib::{List, bytes};
use temper_engine_domain_boundary::{ProjectChartersDiagnostic, ProjectChartersFault};
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::work::offers::source;
use temper_protocol_temper_dir::{self as method, AgentCharter, Executor};

const WAYS_TOML: &[u8] = b".temper/ways.toml";

/// Whether this revision has a ways catalogue.
#[must_use]
pub fn has_ways(row: &forge::DotTemperRevision) -> bool {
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

/// Build the charter set for a project's home revision, if it has a commit.
/// # Errors
/// An offered charter, way or recipe file is missing or unreadable.
pub fn read(
    forge: &forge::Domain,
    row: &forge::DotTemperRevision,
    offered: bool,
) -> Result<Option<ProjectCharters>, ProjectChartersDiagnostic> {
    let Some(home) = forge.repository(row.home) else { return Ok(None) };
    if home.project != row.project || forge.home(row.project).is_none() {
        return Ok(None);
    }
    from_home(row, home, offered)
}

pub(crate) fn from_home(
    row: &forge::DotTemperRevision,
    home: &forge::Repository,
    offered: bool,
) -> Result<Option<ProjectCharters>, ProjectChartersDiagnostic> {
    let Some(commit) = &row.commit else { return Ok(None) };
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

fn read_composed(
    row: &forge::DotTemperRevision,
    charters: &[ProjectCharter],
) -> Result<Box<[ComposedCharter]>, ProjectChartersDiagnostic> {
    let Some(file) = revision_file(row, WAYS_TOML) else { return Ok(Box::new([])) };
    let offers = match method::read_ways_toml(&file.bytes) {
        Ok(offers) => offers,
        Err(faults) => return Err(way_unreadable(row, file, &faults)),
    };
    let mut composed = List::uncapped();
    if let Some(charter) = assemble(row, charters, b"chat", offers.chat)? {
        composed.push(charter).expect("one composed chat");
    }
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
        Executor::Agent { charter: AgentCharter::Composed { instructions, parts }, settings, .. } => {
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
    let mut charters = List::uncapped();
    for file in &row.files {
        let Some(path) = file.path.strip_prefix(b".temper/charters/") else { continue };
        let Some(name) = path.strip_suffix(b".md") else { continue };
        if name.contains(&b'/') {
            continue;
        }
        let charter = match core::str::from_utf8(&file.bytes) {
            Ok(text) => match method::read_project_charter(name, text) {
                Ok(charter) => charter,
                Err(fault) => {
                    return Err(unreadable(row, file, fault.line, alloc::fmt::format(format_args!("{fault}")).into()));
                }
            },
            Err(_error) => return Err(unreadable(row, file, 0, "not UTF-8".into())),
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
