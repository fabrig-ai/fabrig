//! Volatile progress through the landing log (temper/docs/design/domain/after-landing.md, 9).
use skein_forge::api::{self, Read, Repository};
use temper_engine_domain_forge::test_results::{Answer, Evidence, Results};

/// One artifact read at a time, in the order of the logged tiers.
#[derive(Hash, Debug)]
pub struct NamedTestsFlight {
    repository: Repository,
    results: Results,
    next: usize,
}

impl NamedTestsFlight {
    #[must_use]
    pub fn new(repository: Repository, results: Results) -> Self {
        Self { repository, results, next: 0 }
    }

    #[must_use]
    pub fn repository(&self) -> Repository {
        self.repository
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.results.entries.len().saturating_sub(self.next)
    }

    #[must_use]
    pub fn read(&mut self, answer_bytes: u32) -> Option<Read> {
        for (at, entry) in self.results.entries.iter().enumerate().skip(self.next) {
            if let Evidence::Artifact(artifact) = &entry.evidence {
                self.next = at;
                return Some(artifact.read(answer_bytes));
            }
        }
        None
    }

    pub fn answered(&mut self, result: Result<api::Answer, api::Error>) {
        let entry = self.results.entries.get_mut(self.next).expect("artifact requested for this entry");
        let Evidence::Artifact(artifact) = &mut entry.evidence else {
            unreachable!("artifact requested for this entry")
        };
        artifact.answered(&self.results.tests, result);
        self.next = self.next.checked_add(1).expect("one step past a logged entry");
    }

    #[must_use]
    pub fn finish(self) -> Answer {
        Answer::Results(self.results)
    }
}
