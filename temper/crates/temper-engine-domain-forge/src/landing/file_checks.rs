//! The repository's file in force at this start (temper/docs/design/domain/landing-settings.md, 1.4).
use crate::{ChecksRevision, Domain, DotTemperRefusal, RepositoryGates, Request, Tries};
use skein_lib::{Map, Queue, bytes};
use temper_protocol_temper_dir::{Verdict, read_ci};

#[derive(Hash, Debug)]
pub(super) struct Checks {
    pub(super) project: u32,
    pub(super) revision: ChecksRevision,
    pub(super) gates: RepositoryGates,
    pub(super) tries: Tries,
}

#[derive(Hash, Debug)]
pub(super) enum StartFile {
    Taken(Checks),
    NotTaken(DotTemperRefusal),
}

pub(super) fn restore(d: &mut Domain, projects: &mut Map<u32, ()>, out: &mut Queue<Request>) {
    d.landing.file_checks = Map::with_capacity(d.landing.limits.repositories);
    for (repository, revision) in &d.repository_revisions.rows {
        let Some(adopted) = crate::repository_revision::writable(d, *repository) else { continue };
        if adopted.project != revision.project {
            continue;
        }
        let (Some(file), Some(commit)) = (revision.ci(), revision.commit) else { continue };
        let read = match read_ci(file) {
            Ok(file) => crate::ci_checks(&file, *repository, &d.landing.limits),
            Err(faults) => Err(faults),
        };
        let (gates, tries) = match read {
            Ok(checks) => checks,
            Err(faults) => {
                let verdict = Verdict { method: false, ci: true, faults, more: 0 };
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
                let refusal = DotTemperRefusal { commit: Some(commit), observed: revision.observed, words: fault };
                d.landing
                    .file_checks
                    .insert(*repository, StartFile::NotTaken(refusal))
                    .expect("one file per restored repository");
                continue;
            }
        };
        let project = adopted.project;
        projects.insert(project, ()).expect("restored projects");
        d.tier_ops.dirty |= !gates.tiers.is_empty();
        d.landing
            .file_checks
            .insert(
                *repository,
                StartFile::Taken(Checks {
                    project,
                    revision: ChecksRevision { number: revision.number, commit },
                    gates,
                    tries,
                }),
            )
            .expect("one file per restored repository");
    }
}
