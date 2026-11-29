//! Stored forming refusals (temper/docs/design/domain/landing-forming.md, 3).
use crate::{Domain, FormingRefusal, LandingTrain, RefusedTrain, RefusedTrainCause, Request, Stored, TrainRefusal};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::{List, Map, Queue, Wall, usize_of};
use temper_client_protocol_wire::v1::CEILINGS;
use temper_engine_domain_forge_change::Ready;

impl Domain {
    pub(crate) fn refused_trains_view(&self, project: u32, now: Wall) -> (Box<[RefusedTrain]>, u32) {
        let mut oldest = Map::with_capacity(CEILINGS.landings_panel_refused);
        let mut more = 0_u32;
        for (provider, repo) in &self.repositories {
            if repo.project != project {
                continue;
            }
            for refusal in &repo.refusals {
                let key = (refusal.since, *provider, refusal.branch.as_ref());
                if oldest.len() == oldest.capacity()
                    && let Some((last, _)) = oldest.last()
                {
                    more = more.saturating_add(1);
                    if key >= *last {
                        continue;
                    }
                    let last = *last;
                    assert!(oldest.remove(&last).is_some(), "the last refusal is in the list");
                }
                oldest.insert(key, (repo, refusal)).expect("room for an oldest refusal");
            }
        }
        let mut rows = List::with_capacity(oldest.len());
        let mut holders: Option<Box<[u64]>> = None;
        for ((since, provider, branch), (repo, refusal)) in &oldest {
            let cause = match &refusal.cause {
                FormingRefusal::Landings => {
                    if holders.is_none() {
                        let all = self.landing_room_holders();
                        let shown = all.len().min(usize_of(CEILINGS.refused_train_landings_holders));
                        holders = Some(Box::from(all.get(..shown).expect("at most all holders")));
                    }
                    RefusedTrainCause::Landings {
                        landings: self.landing.limits.landings,
                        holders: holders.as_ref().expect("computed holders for the landings cause").clone(),
                    }
                }
                FormingRefusal::Jig { number, why, retry } => {
                    RefusedTrainCause::Jig { make: *number, why: why.clone(), retry: *retry }
                }
            };
            rows.push(RefusedTrain {
                train: LandingTrain {
                    repository: *provider,
                    owner: repo.owner.clone(),
                    name: repo.name.clone(),
                    branch: refusal.branch.clone(),
                },
                since: *since,
                cause,
                changes: self.refused_train_changes(*provider, branch, now),
            })
            .expect("one row per shown refusal");
        }
        (rows.into_boxed(), more)
    }

    fn refused_train_changes(&self, repository: Repository, branch: &[u8], now: Wall) -> Box<[u64]> {
        let ready = self.waiting_changes(repository, branch);
        let window = self.landing.limits.queue_window;
        let limit = u32::try_from(ready.len()).expect("bounded changes").min(CEILINGS.refused_train_changes);
        let mut changes = List::with_capacity(limit);
        for _ in 0..limit {
            let mut first = None;
            for candidate in &ready {
                if changes.as_slice().contains(&candidate.task) {
                    continue;
                }
                if let Some(prior) = first
                    && Ready::before(prior, candidate, window, now)
                {
                    continue;
                }
                first = Some(candidate);
            }
            let Some(first) = first else { break };
            changes.push(first.task).expect("room for a shown change");
        }
        changes.into_boxed()
    }

    /// The train's episode and, for a table refusal, its current holders in task order.
    #[must_use]
    pub fn forming_refusal(&self, repository: Repository, branch: &[u8]) -> Option<(&TrainRefusal, Box<[u64]>)> {
        let row = self.repository(repository)?;
        for refusal in &row.refusals {
            if refusal.branch.as_ref() == branch {
                let holders = match refusal.cause {
                    FormingRefusal::Landings => self.landing_room_holders(),
                    FormingRefusal::Jig { .. } => Box::new([]),
                };
                return Some((refusal, holders));
            }
        }
        None
    }

    /// The first jig retry not already judged at the root's quiet point.
    #[must_use]
    pub fn forming_retry_after(&self, judged: Option<Wall>) -> Option<Wall> {
        let mut next: Option<Wall> = None;
        for (_, row) in &self.repositories {
            for refusal in &row.refusals {
                let retry = match refusal.cause {
                    FormingRefusal::Jig { retry, .. } => retry,
                    FormingRefusal::Landings => continue,
                };
                if let Some(judged) = judged
                    && retry <= judged
                {
                    continue;
                }
                next = Some(match next {
                    Some(prior) => prior.min(retry),
                    None => retry,
                });
            }
        }
        next
    }

    /// The next stored episode whose train has no waiting changes.
    #[must_use]
    pub fn empty_refused_train(&self, waiting: &[(Repository, Box<[u8]>)]) -> Option<(Repository, Box<[u8]>)> {
        for (provider, row) in &self.repositories {
            for refusal in &row.refusals {
                let mut found = false;
                for (repository, branch) in waiting {
                    if provider == repository && refusal.branch == *branch {
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Some((*provider, refusal.branch.clone()));
                }
            }
        }
        None
    }
}

pub(crate) fn replace(
    d: &mut Domain,
    out: &mut Queue<Request>,
    repository: Repository,
    branch: Box<[u8]>,
    cause: Option<FormingRefusal>,
    now: Wall,
) {
    let Some(row) = d.repositories.get_mut(&repository) else { return };
    let mut since = now;
    let mut found = false;
    for refusal in &row.refusals {
        if refusal.branch == branch {
            found = true;
            since = refusal.since;
            break;
        }
    }
    if cause.is_none() && !found {
        return;
    }
    let mut next = match cause {
        Some(cause) => Some(TrainRefusal { branch: branch.clone(), since, cause }),
        None => None,
    };
    let mut updated = List::with_capacity(d.landing.limits.changes);
    for refusal in &row.refusals {
        if refusal.branch >= branch
            && let Some(next) = next.take()
        {
            updated.push(next).expect("bounded by waiting changes");
        }
        if refusal.branch != branch {
            updated.push(refusal.clone()).expect("bounded by waiting changes");
        }
    }
    if let Some(next) = next {
        updated.push(next).expect("bounded by waiting changes");
    }
    row.refusals = updated.into_boxed();
    out.push(Request::Save { read_afresh: None, release: None, record: Stored::Repository(row.as_ref().clone()) });
    let project = row.project;
    out.push(Request::Marked {
        tasks: Box::new([crate::landings_subject(project, false), crate::landings_subject(project, true)]),
    });
    for (task, change) in &d.changes {
        if change.repository == repository && change.base == branch {
            d.wait_reports.changed(*task);
        }
    }
}
