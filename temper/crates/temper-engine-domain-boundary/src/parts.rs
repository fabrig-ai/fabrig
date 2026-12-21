//! Reduce the worker's reports to saved-start tags and engine evidence.

use crate::{Parts, Preparation};
use alloc::boxed::Box;
use skein_lib::List;
use temper_domain_parts as worker;
use temper_engine_domain_forge as forge;

impl Parts {
    /// Interpret a decoded worker report. Saved-start tags replace the previous set only
    /// for a repository save; copy and document outcomes are evidence of this run.
    #[must_use]
    #[expect(clippy::manual_map, reason = "step code projects optional documents without a closure")]
    pub fn from_work(work: worker::Work, preparation: Option<worker::Preparation>) -> Self {
        let worker::Work { landed, saved, documents, replayed, unhanded, unhanded_more } = work;
        let has_unhanded = !unhanded.is_empty() || unhanded_more != 0;
        let (saved, outcomes) = match saved {
            Some(rows) => {
                let (tags, outcomes) = saved_repositories(rows);
                // An empty repository list accompanying only file reports is not a repository save.
                let saved =
                    if outcomes.is_empty() && (documents.is_some() || has_unhanded) { None } else { Some(tags) };
                (saved, outcomes)
            }
            None => (None, Box::default()),
        };
        Self {
            copy: if outcomes.is_empty() && replayed.is_empty() && !has_unhanded {
                None
            } else {
                Some(Box::new(forge::CopyWork { saved: outcomes, replayed, unhanded, unhanded_more }))
            },
            documents: match documents {
                Some(outcome) => Some(Box::new(copy_landing(*outcome))),
                None => None,
            },
            saved,
            pushed: landed,
            preparation: permanent_preparation(preparation),
        }
    }
}

fn saved_repositories(rows: Box<[worker::SavedRepository]>) -> (Box<[u64]>, Box<[forge::CopySaved]>) {
    let count = u32::try_from(rows.len()).expect("decoded repository count fits in u32");
    let mut tags = List::with_capacity(count);
    let mut outcomes = List::allocated(count);
    for row in rows {
        let kept = match row.landing {
            worker::Landing::Landed { .. } => true,
            worker::Landing::Conflicted { .. }
            | worker::Landing::Explained { .. }
            | worker::Landing::Moved
            | worker::Landing::Failed
            | worker::Landing::Refused
            | worker::Landing::Unchanged => row.from_saved,
        };
        if kept {
            tags.push(row.tag).expect("at most one tag per repository");
        }
        outcomes
            .push(forge::CopySaved { tag: row.tag, outcome: copy_landing(row.landing) })
            .expect("one outcome per repository");
    }
    (tags.into_boxed(), outcomes.into_boxed())
}

fn copy_landing(value: worker::Landing) -> forge::CopyLanding {
    match value {
        worker::Landing::Conflicted { files } => forge::CopyLanding::Conflicted { files },
        worker::Landing::Explained { failure } => forge::CopyLanding::Explained(forge::CopyPushFailure {
            repository: failure.repository,
            reason: failure.reason,
            diagnostic: forge::CopyDiagnostic {
                output: failure.diagnostic.output().into(),
                cut: failure.diagnostic.cut(),
            },
        }),
        worker::Landing::Landed { commit } => forge::CopyLanding::Landed { commit },
        worker::Landing::Moved => forge::CopyLanding::Moved,
        worker::Landing::Failed => forge::CopyLanding::Failed,
        worker::Landing::Refused => forge::CopyLanding::Refused,
        worker::Landing::Unchanged => forge::CopyLanding::Unchanged,
    }
}

fn permanent_preparation(preparation: Option<worker::Preparation>) -> Option<Preparation> {
    match preparation {
        Some(worker::Preparation::Missing { tag, missing }) => Some(Preparation::Missing { tag, missing }),
        Some(worker::Preparation::Refused { tag }) => Some(Preparation::Refused { tag }),
        Some(worker::Preparation::Conflicted { tag, head }) => Some(Preparation::Conflicted { tag, head }),
        Some(worker::Preparation::Transient) | None => None,
    }
}

#[cfg(test)]
mod tests;
