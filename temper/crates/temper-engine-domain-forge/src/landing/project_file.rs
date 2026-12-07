//! The home's landing file at a start and at a revision (temper/docs/design/domain/landing-settings.md, 1.5).
use alloc::boxed::Box;
use skein_forge::api;
use skein_lib::{List, Queue, bytes};
use temper_protocol_temper_dir::{
    FileRule, LANDING_TOML, LandingFile, Verdict, landing_file_checks, read_landing_file,
};

use crate::{Domain, InForce, RepositoryGates, Request, settings};

pub(super) fn read(
    d: &Domain,
    project: u32,
    gates: &[RepositoryGates],
    startup: Option<&mut Queue<Request>>,
) -> Option<((u64, api::Commit), LandingFile)> {
    let (revision, taken) = match d.temper_in_force(project) {
        InForce::Revision(revision) => (revision, true),
        // A file refused on its own still gets the start warning, but cannot supply landing.
        InForce::Stock(_) if startup.is_some() => (d.temper_revision(project)?, false),
        InForce::Unread | InForce::Stock(_) => return None,
    };
    let home = d.repository(revision.home)?;
    let commit = revision.commit?;
    let body = revision.landing_file()?;
    match checked(d, project, body, gates) {
        Ok(file) if taken => Some(((revision.number, commit), file)),
        Ok(_) => None,
        Err(fault) => {
            if let Some(out) = startup {
                super::startup_file_warning(home, LANDING_TOML, commit, &fault, out);
            }
            None
        }
    }
}

pub(super) fn current(d: &Domain, project: u32) -> Option<((u64, api::Commit), LandingFile)> {
    let source = d.landing_file_in_force(project)?;
    let body = d.home_landing_revision(project)?.landing_file()?;
    Some((source, read_landing_file(body).expect("the file in force was judged")))
}

fn checked(d: &Domain, project: u32, body: &[u8], gates: &[RepositoryGates]) -> Result<LandingFile, Box<[u8]>> {
    let faults = match read_landing_file(body) {
        Ok(file) => {
            let faults = landing_file_checks(&file, &settings::Bounds::from_forge(&d.landing.limits));
            if faults.is_empty() {
                if file.landing.by == settings::LandingWay::Turn
                    && let Some(fault) = turn_refusal(d, project, gates)
                {
                    return Err(fault);
                }
                return Ok(file);
            }
            faults
        }
        Err(faults) => faults,
    };
    let verdict = Verdict { method: true, ci: false, faults, more: 0, warnings: Box::default() };
    Err(crate::temper_revision::fault_words(&verdict).expect("a refused landing file has a fault"))
}

fn turn_refusal(d: &Domain, project: u32, gates: &[RepositoryGates]) -> Option<Box<[u8]>> {
    if let Some(words) = &d.landing.file_turn_refusal {
        return Some(words.clone());
    }
    for (provider, repository) in &d.repositories {
        if d.is_writable(repository, project) && !d.turn_supported_on(*provider) {
            return Some(github_refusal(Some(repository)));
        }
    }
    // The existing way check also covers any repositories listed by kind 5.
    for checks in gates {
        if !d.turn_supported_on(checks.repository) {
            return Some(github_refusal(d.repository(checks.repository)));
        }
    }
    None
}

fn github_refusal(repository: Option<&crate::Repository>) -> Box<[u8]> {
    const WHY: &[u8] = b"by: turn cannot fast-forward on GitHub";
    match repository {
        Some(row) => bytes::concat(&[WHY, b" for ", &row.owner, b"/", &row.name]),
        None => WHY.into(),
    }
}

pub(crate) fn rules(project: u32, rules: Box<[FileRule]>) -> Box<[settings::Held]> {
    if rules.is_empty() {
        return Box::new([settings::Held { scope: project, number: 1, rule: settings::stock_project_rule() }]);
    }
    let mut held = List::with_capacity(u32::try_from(rules.len()).expect("bounded file rules"));
    let mut number = 0_u32;
    for file in rules {
        number = number.checked_add(1).expect("bounded file rules");
        held.push(settings::Held { scope: project, number, rule: file.rule }).expect("one held rule per file rule");
    }
    held.into_boxed()
}

pub(crate) fn erase(d: &mut Domain, project: u32) {
    d.landing.files_in_force.remove(&project);
    d.held_rules.file_projects.remove(&project);
}
