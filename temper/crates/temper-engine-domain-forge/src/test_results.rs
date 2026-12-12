//! Sources and observations for a fresh read of named tests (temper/docs/design/domain/after-landing.md, 9).
use crate::{Domain, LoggedVerdict, TierExecution};
use alloc::boxed::Box;
use skein_forge::api::{self, Commit, Repository};
use skein_lib::List;
pub use temper_engine_domain_forge_tiers::TestObservation;
use temper_engine_domain_forge_tiers::{Enumeration, Format, TestId, enumerate};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Answer {
    IdTooLong { limit: u32 },
    NoLanding(Commit),
    Results(Results),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Results {
    pub tests: Box<[TestId]>,
    pub entries: Box<[Entry]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Entry {
    pub tier: Box<[u8]>,
    pub evidence: Evidence,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Evidence {
    Verifying,
    NoWhole(u64),
    NotConfigured,
    NoJunit,
    Artifact(Box<Artifact>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Artifact {
    pub run: u64,
    pub whole: TierExecution,
    pub name: Box<[u8]>,
    /// None only until the live read answers.
    pub observed: Option<Result<Enumeration, ArtifactRefusal>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ArtifactRefusal {
    NotJunit,
    Forge(api::Error),
}

impl Artifact {
    #[must_use]
    pub fn read(&self, bound: u32) -> api::Read {
        crate::tiers::parts::enumeration_read(self.whole.run.id, self.name.clone(), bound)
    }

    pub fn answered(&mut self, tests: &[TestId], answer: Result<api::Answer, api::Error>) {
        self.observed = Some(match answer {
            Ok(answer) => {
                if let api::Answer::File { bytes, truncated, .. } = answer {
                    enumerate(Format::Junit, &bytes, truncated, Box::from(tests)).ok_or(ArtifactRefusal::NotJunit)
                } else {
                    Err(ArtifactRefusal::Forge(api::Error::InvalidAnswer))
                }
            }
            Err(error) => Err(ArtifactRefusal::Forge(error)),
        });
    }
}

impl Domain {
    #[must_use]
    pub fn named_test_sources(&self, repository: Repository, commit: Commit, tests: Box<[TestId]>) -> Option<Results> {
        let logged = self.logged_landing(repository, commit)?;
        let mut entries = List::with_capacity(u32::try_from(logged.tiers.len()).expect("bounded logged tiers"));
        for entry in &logged.tiers {
            let evidence = self.test_source(repository, &entry.tier, &entry.verdict);
            entries.push(Entry { tier: entry.tier.clone(), evidence }).expect("one source per tier");
        }
        Some(Results { tests, entries: entries.into_boxed() })
    }

    fn test_source(&self, repository: Repository, name: &[u8], verdict: &LoggedVerdict) -> Evidence {
        let (run, whole) = match verdict {
            LoggedVerdict::Verifying => return Evidence::Verifying,
            LoggedVerdict::Cleared { run, whole } | LoggedVerdict::Red { run, whole, .. } => (*run, whole),
        };
        let Some(whole) = whole else { return Evidence::NoWhole(run) };
        let Some((_, tier)) = crate::tiers::setting(self, repository, name) else { return Evidence::NotConfigured };
        let artifact = if let Some(results) = &tier.results {
            results
        } else if tier.format == Format::Junit {
            &tier.artifact
        } else {
            return Evidence::NoJunit;
        };
        Evidence::Artifact(Box::new(Artifact { run, whole: whole.clone(), name: artifact.clone(), observed: None }))
    }
}
