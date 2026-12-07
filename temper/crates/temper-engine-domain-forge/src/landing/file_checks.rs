//! The repository's file in force at this start (temper/docs/design/domain/landing-settings.md, 1.4).
use crate::{ChecksRevision, Domain, RepositoryGates, Request, Tries};
use alloc::boxed::Box;
use skein_lib::{Map, Queue, bytes};
use temper_protocol_temper_dir::{Verdict, read_ci};

#[derive(Hash, Debug)]
pub(super) struct Checks {
    pub(super) project: u32,
    pub(super) revision: ChecksRevision,
    pub(super) gates: RepositoryGates,
    pub(super) tries: Tries,
}

pub(super) fn restore(d: &mut Domain, projects: &mut Map<u32, ()>, out: &mut Queue<Request>) {
    for (repository, revision) in &d.repository_revisions.rows {
        let Some(adopted) = crate::repository_revision::writable(d, *repository) else { continue };
        if adopted.project != revision.project {
            continue;
        }
        let (Some(file), Some(commit)) = (revision.ci(), revision.commit) else { continue };
        let checks_revision = ChecksRevision { number: revision.number, commit };
        let read = match read_ci(file) {
            Ok(file) => crate::ci_checks(&file, *repository, &d.landing.limits),
            Err(faults) => Err(faults),
        };
        let (gates, tries) = match read {
            Ok(checks) => checks,
            Err(faults) => {
                let verdict = Verdict { method: false, ci: true, faults, more: 0, warnings: Box::default() };
                let fault = crate::temper_revision::fault_words(&verdict).expect("a refused CI file has a fault");
                let hex = crate::commit_text(&commit);
                out.push(Request::StartupWarning {
                    line: bytes::concat(&[
                        &adopted.owner,
                        b"/",
                        &adopted.name,
                        b": .temper/ci.toml at ",
                        hex.get(..12).expect("commit has twelve digits"),
                        b" is not taken at this start: ",
                        &fault,
                    ]),
                });
                d.landing
                    .refused_file_checks
                    .insert(*repository, checks_revision)
                    .expect("one refusal per restored repository");
                continue;
            }
        };
        let project = adopted.project;
        projects.insert(project, ()).expect("restored projects");
        d.tier_ops.dirty |= !gates.tiers.is_empty();
        d.landing
            .file_checks
            .insert(*repository, Checks { project, revision: checks_revision, gates, tries })
            .expect("one file per restored repository");
    }
}
