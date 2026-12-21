//! Translate neutral operations before the raw call can retain them.

use alloc::boxed::Box;

use skein_forge::api::{Check, Commit, Error, Excess, Kind, MergeHow, Op, Read, UpdateStyle, Verdict, Write};
use skein_forge::marker;
use skein_lib::usize_of;

use super::{MARKER_WORD, View};
use crate::api as raw;
use crate::{Config, Limits, commit_count};

pub(in crate::neutral) fn prepare(op: Op, bounds: super::Bounds, config: &Config) -> Result<(raw::Op, View), Error> {
    match op {
        Op::Read(read) => {
            let (read, view) = prepare_read(read, bounds.rows)?;
            Ok((raw::Op::Read(read), view))
        }
        Op::Write(write) => {
            let (write, view) = prepare_write(write, &config.limits)?;
            Ok((raw::Op::Write(write), view))
        }
    }
}

fn prepare_read(read: Read, rows: u32) -> Result<(raw::Read, View), Error> {
    Ok(match read {
        Read::Items { single, since, page, kind } => (
            raw::Read::Items {
                order: raw::Order::LeastUpdated,
                since,
                page,
                kind: match kind {
                    Some(Kind::Issue) => Some(raw::Kind::Issue),
                    Some(Kind::Pull) => Some(raw::Kind::Pull),
                    None => None,
                },
                state: None,
                labels: Box::new([]),
                author: None,
                // Raw zero means its default page size, not zero retained rows.
                limit: if single { 1 } else { rows.max(1) },
            },
            View::Items,
        ),
        Read::Item { number, after, since } => (raw::Read::Item { number, after, since: Some(since) }, View::Item),
        Read::Pull { number, ci } => (raw::Read::Pull { number }, View::Pull { ci }),
        Read::PullFor { head, base } => (raw::Read::PullFor { head, base }, View::Pull { ci: false }),
        Read::Reviews { number, page, skip } => (raw::Read::Pull { number }, View::Reviews { page, skip }),
        Read::Remarks { number, .. } => (raw::Read::Pull { number }, View::Remarks),
        Read::Statuses { commit, page } => (raw::Read::Statuses { commit: count(&commit)? }, View::Statuses { page }),
        Read::Locate { .. }
        | Read::Branch { .. }
        | Read::Ref { .. }
        | Read::Branches { .. }
        | Read::PullFiles { .. }
        | Read::Compare { .. }
        | Read::Checks { .. }
        | Read::Job { .. }
        | Read::JobState { .. }
        | Read::File { .. }
        | Read::Protection { .. }
        | Read::Settings
        | Read::Collaborators { .. }
        | Read::Permission { .. }
        | Read::Runs { .. }
        | Read::Run { .. }
        | Read::Tree { .. }
        | Read::Artifact { .. }
        | Read::History { .. }
        | Read::Commits { .. } => return Err(Error::Refused),
    })
}

fn prepare_write(write: Write, limits: &Limits) -> Result<(raw::Write, View), Error> {
    Ok(match write {
        Write::CreateIssue { key, title, body } => {
            fits(&title, limits.title_bytes)?;
            let body = keyed(&key, &body, limits.body_bytes)?;
            (raw::Write::CreateIssue { title, body, labels: Box::new([]) }, View::Created)
        }
        Write::OpenPull { title, body, head, base } => {
            fits(&title, limits.title_bytes)?;
            fits(&body, limits.body_bytes)?;
            if head.len().max(base.len()) > usize_of(limits.name_bytes) {
                return Err(Error::Missing);
            }
            (raw::Write::OpenPull { title, body, head, base, opens_empty: false }, View::Created)
        }
        Write::Post { number, key, body } => {
            let body = keyed(&key, &body, limits.body_bytes)?;
            (raw::Write::Comment { number, body }, View::Commented)
        }
        Write::Review { number, key, body, verdict } => {
            let body = keyed(&key, &body, limits.body_bytes)?;
            let verdict = match verdict {
                Verdict::Approve => raw::Verdict::Approve,
                Verdict::RequestChanges => raw::Verdict::RequestChanges,
                Verdict::Comment => raw::Verdict::Comment,
            };
            (raw::Write::Review { number, body, verdict: Some(verdict) }, View::Reviewed)
        }
        Write::Edit { number, title, body } => {
            if let Some(title) = &title {
                fits(title, limits.title_bytes)?;
            }
            if let Some(body) = &body {
                fits(body, limits.body_bytes)?;
            }
            (raw::Write::EditItem { number, title, body }, View::Done)
        }
        Write::SetReviewers { number, reviewers } => {
            if crate::store::fit_numbers(&reviewers, limits.users).is_err() {
                return Err(TOO_LARGE);
            }
            (raw::Write::SetReviewers { number, reviewers }, View::Done)
        }
        Write::Close { number } => (raw::Write::Close { number }, View::Done),
        Write::Reopen { number } => (raw::Write::Reopen { number }, View::Done),
        Write::Merge { number, head, how } => {
            let head = count(&head)?;
            let how = match how {
                MergeHow::Style => raw::MergeHow::Style,
                MergeHow::FastForwardOnly => raw::MergeHow::FastForwardOnly,
                MergeHow::Recorded { commit } => raw::MergeHow::Recorded { commit: count(&commit)? },
            };
            (raw::Write::Merge { number, head, how }, View::Merged)
        }
        Write::Update { number, style } => {
            let style = match style {
                UpdateStyle::Merge => raw::UpdateStyle::Merge,
                UpdateStyle::Rebase => raw::UpdateStyle::Rebase,
            };
            (raw::Write::Update { number, style }, View::Done)
        }
        Write::Status { commit, context, check, description, link } => {
            let commit = count(&commit)?;
            // Raw status admission checks its text bounds before allowing a late landing.
            let state = match check {
                Check::Pending => raw::Check::Pending,
                Check::Passed => raw::Check::Passed,
                Check::Failed => raw::Check::Failed,
            };
            (raw::Write::Status { commit, context, state, description, link }, View::Done)
        }
        Write::Dispatch { .. } | Write::Rerun { .. } | Write::CreateBranch { .. } | Write::DeleteBranch { .. } => {
            return Err(Error::Refused);
        }
    })
}

fn count(commit: &Commit) -> Result<u64, Error> {
    commit_count(commit).ok_or(Error::Missing)
}

fn keyed(key: &[u8], body: &[u8], limit: u32) -> Result<Box<[u8]>, Error> {
    marker::encode(MARKER_WORD, key, body, limit).ok_or(TOO_LARGE)
}

fn fits(bytes: &[u8], limit: u32) -> Result<(), Error> {
    if crate::store::fits(bytes, limit).is_err() { Err(TOO_LARGE) } else { Ok(()) }
}

const TOO_LARGE: Error = Error::TooLarge(Excess::unnamed());
