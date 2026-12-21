//! Neutral issue, pull and status calls.

mod prepare;

use alloc::boxed::Box;

use skein_forge::{api, marker};
use skein_lib::{List, usize_of};

use super::{Bounds, page_range};
use crate::api as raw;
use crate::{Config, Domain, commit_bytes};

pub(super) use prepare::prepare;

const MARKER_WORD: &[u8] = b"temper";

#[derive(Debug)]
pub(super) enum View {
    Items,
    Item,
    Pull { ci: bool },
    Reviews { page: u32, skip: u32 },
    Remarks,
    Statuses { page: u32 },
    Created,
    Commented,
    Reviewed,
    Merged,
    Done,
}

pub(super) fn answer(
    view: View,
    answer: raw::Answer,
    bounds: Bounds,
    _actor: u64,
    _repository: &[u8],
    _domain: &Domain,
    _config: &Config,
) -> Result<api::Answer, api::Error> {
    Ok(match (view, answer) {
        (View::Items, raw::Answer::Items { items, more, now }) => {
            let (items, clipped) = summaries(items, bounds.rows);
            api::Answer::Items { items, more: more || clipped, now, cut: false }
        }
        (View::Item, raw::Answer::Item { item, comments, more }) => {
            let (comments, clipped) = thread(comments, bounds.rows);
            api::Answer::Item { item: summary(item), comments, more: more || clipped }
        }
        (View::Pull { ci }, raw::Answer::Pull(pull)) => api::Answer::Pull(pull_view(pull, ci)),
        (View::Reviews { page, skip }, raw::Answer::Pull(pull)) => reviews_page(pull.reviews, page, skip, bounds.rows),
        (View::Remarks, raw::Answer::Pull(_)) => {
            api::Answer::Remarks { remarks: Box::new([]), more: false, cut: false }
        }
        (View::Statuses { page }, raw::Answer::Statuses(statuses)) => statuses_page(statuses, page, bounds.rows),
        (View::Created, raw::Answer::Created(number)) => api::Answer::Created(number),
        (View::Commented, raw::Answer::Commented(id)) => api::Answer::Commented(id),
        (View::Reviewed, raw::Answer::Reviewed(id)) => api::Answer::Reviewed(id),
        (View::Merged, raw::Answer::Merged(commit)) => api::Answer::Merged(commit_bytes(commit)),
        (View::Done, raw::Answer::Done) => api::Answer::Done,
        (
            View::Items
            | View::Item
            | View::Pull { .. }
            | View::Reviews { .. }
            | View::Remarks
            | View::Statuses { .. }
            | View::Created
            | View::Commented
            | View::Reviewed
            | View::Merged
            | View::Done,
            raw::Answer::Copied { .. }
            | raw::Answer::Artifacts(_)
            | raw::Answer::Artifact { .. }
            | raw::Answer::Commits { .. }
            | raw::Answer::Located { .. }
            | raw::Answer::Items { .. }
            | raw::Answer::Item { .. }
            | raw::Answer::Pull(_)
            | raw::Answer::Pulls(_)
            | raw::Answer::Comments(_)
            | raw::Answer::Runs(_)
            | raw::Answer::Run(_)
            | raw::Answer::Jobs(_)
            | raw::Answer::Job { .. }
            | raw::Answer::PullFiles { .. }
            | raw::Answer::Comparison { .. }
            | raw::Answer::Checks(_)
            | raw::Answer::Protection(_)
            | raw::Answer::Settings(_)
            | raw::Answer::Collaborators(_)
            | raw::Answer::Statuses(_)
            | raw::Answer::Permission(_)
            | raw::Answer::Comment { .. }
            | raw::Answer::Dependencies(_)
            | raw::Answer::Labels(_)
            | raw::Answer::Commit(_)
            | raw::Answer::Tree(_)
            | raw::Answer::GitTree { .. }
            | raw::Answer::File(_)
            | raw::Answer::Directory(_)
            | raw::Answer::Pages { .. }
            | raw::Answer::Page(_)
            | raw::Answer::Created(_)
            | raw::Answer::Commented(_)
            | raw::Answer::Reviewed(_)
            | raw::Answer::Merged(_)
            | raw::Answer::Revision(_)
            | raw::Answer::Done
            | raw::Answer::Cloned { .. }
            | raw::Answer::Pushed(_)
            | raw::Answer::Branch(_)
            | raw::Answer::PushNew { .. },
        ) => return Err(api::Error::InvalidAnswer),
    })
}

fn summaries(items: Box<[raw::Summary]>, limit: u32) -> (Box<[api::Summary]>, bool) {
    let kept = usize_of(limit).min(items.len());
    let mut rows = List::with_capacity(row_count(kept));
    let more = kept < items.len();
    for item in items.into_iter().take(kept) {
        rows.push(summary(item)).expect("the retained rows fit");
    }
    (rows.into_boxed(), more)
}

fn summary(row: raw::Summary) -> api::Summary {
    api::Summary {
        number: row.number,
        kind: match row.kind {
            raw::Kind::Issue => api::Kind::Issue,
            raw::Kind::Pull => api::Kind::Pull,
        },
        state: state(row.state),
        key: marker::decode(MARKER_WORD, &row.body),
        title: row.title,
        body: row.body,
        labels: row.labels,
        author: row.author,
        updated: row.updated,
    }
}

fn state(value: raw::State) -> api::State {
    match value {
        raw::State::Open => api::State::Open,
        raw::State::Closed => api::State::Closed,
    }
}

fn thread(comments: Box<[raw::Comment]>, limit: u32) -> (Box<[api::Comment]>, bool) {
    // The raw Item route pages by comment id at its own page size. Keep the
    // first requested rows so the last returned id still resumes the thread.
    let kept = usize_of(limit).min(comments.len());
    let mut rows = List::with_capacity(row_count(kept));
    let more = kept < comments.len();
    for row in comments.into_iter().take(kept) {
        let (provenance, version) = match row.edited {
            Some(edited) => (api::Provenance::Revised, edited.as_nanos() ^ u64::MAX),
            None => (api::Provenance::Original, row.created.as_nanos()),
        };
        let comment = api::Comment {
            provenance,
            id: row.id,
            author: row.author,
            revision: digest(&row.body) ^ version,
            key: marker::decode(MARKER_WORD, &row.body),
            body: row.body,
            created: row.created,
        };
        rows.push(comment).expect("the retained rows fit");
    }
    (rows.into_boxed(), more)
}

fn pull_view(pull: raw::Pull, ci: bool) -> api::Pull {
    api::Pull {
        number: pull.number,
        state: state(pull.state),
        head: pull.head,
        base: pull.base,
        commit: commit_bytes(pull.commit),
        base_commit: optional_commit(pull.base_commit),
        merge_base: optional_commit(pull.merge_base),
        merged: optional_commit(pull.merged),
        reviewers: pull.reviewers,
        mergeable: pull.mergeable,
        ci: if ci { combined(&pull.statuses) } else { api::Ci::None },
        queued: None,
        dequeued: None,
        size: Some(api::Size {
            files: pull.size.files,
            additions: pull.size.additions,
            deletions: pull.size.deletions,
        }),
    }
}

#[expect(clippy::manual_map, reason = "step code spells Option transformations with exhaustive matches")]
fn optional_commit(count: Option<u64>) -> Option<api::Commit> {
    match count {
        Some(count) => Some(commit_bytes(count)),
        None => None,
    }
}

fn reviews_page(reviews: Box<[raw::Review]>, page: u32, skip: u32, limit: u32) -> api::Answer {
    let range = page_range(reviews.len(), page, limit);
    let start = range.start.saturating_add(usize_of(skip)).min(range.end);
    let kept = range.end.saturating_sub(start);
    let mut rows = List::with_capacity(row_count(kept));
    let more = range.end < reviews.len();
    for row in reviews.into_iter().skip(start).take(kept) {
        let review = api::Review {
            // A submitted review cannot be edited in this store.
            provenance: api::Provenance::Original,
            id: row.id,
            revision: digest(&row.body) ^ row.at.as_nanos(),
            author: row.author,
            verdict: match row.verdict {
                raw::Verdict::Approve => api::Verdict::Approve,
                raw::Verdict::RequestChanges => api::Verdict::RequestChanges,
                raw::Verdict::Comment => api::Verdict::Comment,
            },
            commit: commit_bytes(row.commit),
            key: marker::decode(MARKER_WORD, &row.body),
            body: row.body,
            at: row.at,
            official: row.official,
        };
        rows.push(review).expect("the retained rows fit");
    }
    api::Answer::Reviews { reviews: rows.into_boxed(), more, cut: false }
}

fn statuses_page(statuses: Box<[raw::Status]>, page: u32, limit: u32) -> api::Answer {
    let ci = combined(&statuses);
    let range = page_range(statuses.len(), page, limit);
    let kept = range.len();
    let mut rows = List::with_capacity(row_count(kept));
    let more = range.end < statuses.len();
    for row in statuses.into_iter().skip(range.start).take(kept) {
        let status = api::Status {
            at: row.at,
            context: row.context,
            check: match row.state {
                raw::Check::Pending => api::Check::Pending,
                raw::Check::Passed | raw::Check::Skipped => api::Check::Passed,
                raw::Check::Failed => api::Check::Failed,
            },
            description: row.description,
            url: row.link,
            job: None,
        };
        rows.push(status).expect("the retained rows fit");
    }
    api::Answer::Statuses { ci, statuses: rows.into_boxed(), more }
}

fn combined(statuses: &[raw::Status]) -> api::Ci {
    if statuses.is_empty() {
        return api::Ci::None;
    }
    let mut ci = api::Ci::Passed;
    for row in statuses {
        match row.state {
            raw::Check::Failed => return api::Ci::Failed,
            raw::Check::Pending => ci = api::Ci::Pending,
            raw::Check::Passed | raw::Check::Skipped => {}
        }
    }
    ci
}

fn digest(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn row_count(kept: usize) -> u32 {
    u32::try_from(kept).expect("the projection bounds the retained row count")
}
