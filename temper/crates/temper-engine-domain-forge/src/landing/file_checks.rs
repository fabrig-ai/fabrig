//! The repository's checks in force (temper/docs/design/domain/landing-settings.md, 1.4).
use crate::{ChecksRevision, Domain, DotTemperRefusal, RepositoryGates, RepositoryRevision, Request, Tier, Tries};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::Queue;
use temper_protocol_temper_dir::{CI_TOML, Verdict, read_ci};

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
    NotTaken { revision: ChecksRevision, refusal: DotTemperRefusal },
}

impl StartFile {
    pub(super) fn is_taken(&self) -> bool {
        match self {
            Self::Taken(_) => true,
            Self::NotTaken { .. } => false,
        }
    }
}

pub(super) fn read(
    d: &Domain,
    repository: Repository,
    revision: &RepositoryRevision,
    startup: Option<&mut Queue<Request>>,
) -> Option<StartFile> {
    let adopted = crate::repository_revision::writable(d, repository)?;
    if adopted.project != revision.project {
        return None;
    }
    let (body, commit) = (revision.ci()?, revision.commit?);
    let checks_revision = ChecksRevision { number: revision.number, commit };
    let checked = match read_ci(body) {
        Ok(file) => crate::ci_checks(&file, repository, &d.landing.limits),
        Err(faults) => Err(faults),
    };
    match checked {
        Ok((gates, tries)) => {
            Some(StartFile::Taken(Checks { project: adopted.project, revision: checks_revision, gates, tries }))
        }
        Err(faults) => {
            let verdict = Verdict { method: false, ci: true, faults, more: 0, warnings: Box::default() };
            let fault = crate::temper_revision::fault_words(&verdict).expect("a refused CI file has a fault");
            if let Some(out) = startup {
                super::startup_file_warning(adopted, CI_TOML, commit, &fault, out);
            }
            let refusal = DotTemperRefusal { commit: Some(commit), observed: revision.observed, words: fault };
            Some(StartFile::NotTaken { revision: checks_revision, refusal })
        }
    }
}

pub(super) fn tiers_changed(before: Option<&StartFile>, after: Option<&StartFile>) -> bool {
    tiers(before) != tiers(after)
}

fn tiers(file: Option<&StartFile>) -> &[Tier] {
    match file {
        Some(StartFile::Taken(checks)) => &checks.gates.tiers,
        Some(StartFile::NotTaken { .. }) | None => &[],
    }
}
