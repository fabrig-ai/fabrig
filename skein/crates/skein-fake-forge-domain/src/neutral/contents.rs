//! Neutral branch, history and content calls over the raw repository store.

use alloc::boxed::Box;

use skein_forge::api::{self, Answer, Bound, Commit, Error, Excess, Op, Read, Write};
use skein_forge::measure::{self, ENTRY_BYTES, FILE_BYTES, STRING_BYTES};
use skein_lib::{List, bytes::copy_of, len_u64, usize_of};

use super::{Bounds, page_range};
use crate::api as raw;
use crate::{Config, Domain, commit_bytes, commit_count};

#[derive(Debug)]
pub(super) enum View {
    Direct,
    Branches { prefix: Box<[u8]> },
    PullFiles { head: Commit, skip: u32, sides: bool },
    File { head: Commit, path: Box<[u8]>, room: u32 },
    Commits { page: u32 },
}

pub(super) fn prepare(op: Op, bounds: Bounds, config: &Config) -> Result<(raw::Op, View), Error> {
    match op {
        Op::Read(read) => prepare_read(read, bounds, config),
        Op::Write(write) => Ok((raw::Op::Write(prepare_write(write)?), View::Direct)),
    }
}

fn prepare_read(read: Read, bounds: Bounds, config: &Config) -> Result<(raw::Op, View), Error> {
    let (read, view) = match read {
        Read::Branch { branch } => (raw::Read::Branch { branch }, View::Direct),
        Read::Ref { name } => {
            skein_forge::reference::suffix(&name).ok_or(Error::Empty)?;
            (raw::Read::Ref { name }, View::Direct)
        }
        Read::Branches { prefix } => {
            if prefix.is_empty() {
                return Err(Error::Empty);
            }
            crate::store::fits(&prefix, config.limits.name_bytes).or(Err(Error::TooLarge(Excess::unnamed())))?;
            return Ok((raw::Op::Git(raw::Git::Clone), View::Branches { prefix }));
        }
        Read::PullFiles { number, head, page, skip, sides } => {
            (raw::Read::PullFiles { number, page, limit: bounds.rows }, View::PullFiles { head, skip, sides })
        }
        Read::Compare { before, after } => (
            raw::Read::Compare { base: count(&before)?, head: count(&after)?, page: 1, limit: bounds.rows },
            View::Direct,
        ),
        Read::File { head, path, max_bytes } => {
            let commit = count(&head)?;
            let size = len_u64(path.len());
            check_bytes(size, bounds.answer_bytes)?;
            let room = max_bytes.min(bounds.answer_bytes.saturating_sub(u32::try_from(size).expect("path fits")));
            let read = raw::Read::File { commit, path: path.clone() };
            (read, View::File { head, path, room })
        }
        Read::Tree { object, page } => {
            (raw::Read::GitTree { object: tree_of(&object)?, page, limit: bounds.rows }, View::Direct)
        }
        Read::History { head, page } => (raw::Read::History { head: count(&head)? }, View::Commits { page }),
        Read::Commits { before, after, page } => {
            (raw::Read::Commits { before: count(&before)?, after: count(&after)? }, View::Commits { page })
        }
        Read::Locate { .. }
        | Read::Items { .. }
        | Read::Item { .. }
        | Read::Pull { .. }
        | Read::PullFor { .. }
        | Read::Reviews { .. }
        | Read::Statuses { .. }
        | Read::Remarks { .. }
        | Read::Checks { .. }
        | Read::Job { .. }
        | Read::JobState { .. }
        | Read::Protection { .. }
        | Read::Settings
        | Read::Collaborators { .. }
        | Read::Permission { .. }
        | Read::Runs { .. }
        | Read::Run { .. }
        | Read::Artifact { .. } => return Err(Error::Refused),
    };
    Ok((raw::Op::Read(read), view))
}

fn prepare_write(write: Write) -> Result<raw::Write, Error> {
    Ok(match write {
        Write::CreateBranch { branch, commit } => raw::Write::CreateBranch { branch, commit: count(&commit)? },
        Write::DeleteBranch { branch } => raw::Write::DeleteBranch { branch },
        Write::CreateIssue { .. }
        | Write::OpenPull { .. }
        | Write::Post { .. }
        | Write::Review { .. }
        | Write::Edit { .. }
        | Write::SetReviewers { .. }
        | Write::Close { .. }
        | Write::Reopen { .. }
        | Write::Merge { .. }
        | Write::Update { .. }
        | Write::Status { .. }
        | Write::Dispatch { .. }
        | Write::Rerun { .. } => return Err(Error::Refused),
    })
}

fn count(commit: &Commit) -> Result<u64, Error> {
    commit_count(commit).ok_or(Error::Missing)
}

fn tree_of(object: &Commit) -> Result<raw::TreeOf, Error> {
    if let Some(count) = commit_count(object) {
        return Ok(raw::TreeOf::Commit(count));
    }
    let (id, padding) = object.split_first_chunk().ok_or(Error::Missing)?;
    if padding != [0; 12] {
        return Err(Error::Missing);
    }
    Ok(raw::TreeOf::Tree(*id))
}

pub(super) fn answer(
    view: View,
    answer: raw::Answer,
    bounds: Bounds,
    _actor: u64,
    _repository: &[u8],
    _domain: &Domain,
    config: &Config,
) -> Result<Answer, Error> {
    match answer {
        raw::Answer::Commit(id) => Ok(Answer::Commit(commit_bytes(id))),
        raw::Answer::Branch(created) => Ok(Answer::Branch(match created {
            raw::Created::Created => api::BranchCreation::Created,
            raw::Created::Exists => api::BranchCreation::Exists,
        })),
        raw::Answer::Done => Ok(Answer::Done),
        raw::Answer::Cloned { branches, .. } => {
            let View::Branches { prefix } = view else { return Err(Error::InvalidAnswer) };
            branches_answer(branches, &prefix, bounds.answer_bytes)
        }
        raw::Answer::PullFiles { head, files, more } => {
            let View::PullFiles { head: wanted, skip, sides } = view else { return Err(Error::InvalidAnswer) };
            let head = commit_bytes(head);
            if head != wanted {
                return Err(Error::Stale);
            }
            pull_files(head, files, skip, sides, more, bounds)
        }
        raw::Answer::Comparison { base, head, ahead, behind, files, .. } => {
            Ok(compare(base, head, ahead, behind, files, bounds))
        }
        raw::Answer::File(content) => {
            let View::File { head, path, room } = view else { return Err(Error::InvalidAnswer) };
            Ok(file_answer(head, path, content, room))
        }
        raw::Answer::Directory(entries) => {
            let View::File { head, path, room } = view else { return Err(Error::InvalidAnswer) };
            Ok(directory(head, path, entries, room))
        }
        raw::Answer::GitTree { entries, truncated } => tree(entries, truncated, bounds, config.limits.page_size),
        raw::Answer::Commits { commits } => {
            let View::Commits { page } = view else { return Err(Error::InvalidAnswer) };
            commits_answer(commits, page, bounds)
        }
        raw::Answer::Copied { .. }
        | raw::Answer::Artifacts(_)
        | raw::Answer::Artifact { .. }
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
        | raw::Answer::Checks(_)
        | raw::Answer::Protection(_)
        | raw::Answer::Settings(_)
        | raw::Answer::Collaborators(_)
        | raw::Answer::Statuses(_)
        | raw::Answer::Permission(_)
        | raw::Answer::Comment { .. }
        | raw::Answer::Dependencies(_)
        | raw::Answer::Labels(_)
        | raw::Answer::Tree(_)
        | raw::Answer::Pages { .. }
        | raw::Answer::Page(_)
        | raw::Answer::Created(_)
        | raw::Answer::Commented(_)
        | raw::Answer::Reviewed(_)
        | raw::Answer::Merged(_)
        | raw::Answer::Revision(_)
        | raw::Answer::Pushed(_)
        | raw::Answer::PushNew { .. } => Err(Error::InvalidAnswer),
    }
}

fn check_bytes(size: u64, limit: u32) -> Result<(), Error> {
    if size > u64::from(limit) {
        Err(Error::TooLarge(Excess::at_least(Bound::AnswerBytes, u64::from(limit), size)))
    } else {
        Ok(())
    }
}

fn branches_answer(branches: Box<[raw::Head]>, prefix: &[u8], answer_bytes: u32) -> Result<Answer, Error> {
    let capacity = u32::try_from(branches.len()).expect("bounded raw branches");
    let mut names = List::with_capacity(capacity);
    let mut size = 0u64;
    for head in branches {
        if head.branch.starts_with(prefix) {
            size = size.saturating_add(width(STRING_BYTES, &head.branch));
            check_bytes(size, answer_bytes)?;
            names.push(head.branch).expect("one name per branch");
        }
    }
    Ok(Answer::Branches(names.into_boxed()))
}

fn width(fixed: usize, bytes: &[u8]) -> u64 {
    len_u64(fixed).saturating_add(len_u64(bytes.len()))
}

fn pull_files(
    head: Commit,
    files: Box<[raw::ChangedFile]>,
    skip: u32,
    sides: bool,
    more: bool,
    bounds: Bounds,
) -> Result<Answer, Error> {
    let skip = usize_of(skip).min(files.len());
    let capacity = u32::try_from(files.len().saturating_sub(skip)).expect("bounded raw file page");
    if capacity > bounds.rows {
        return Err(Error::TooLarge(Excess::at_least(Bound::Rows, u64::from(bounds.rows), u64::from(capacity))));
    }
    let mut kept = List::with_capacity(capacity);
    let mut size = 0u64;
    let mut cut = false;
    for file in files.into_iter().skip(skip) {
        let before = if sides { file.before } else { None };
        let after = if sides { file.after } else { None };
        size = size
            .saturating_add(width(FILE_BYTES, &file.path))
            .saturating_add(side_bytes(before.as_deref()))
            .saturating_add(side_bytes(after.as_deref()));
        if let Err(error) = check_bytes(size, bounds.answer_bytes) {
            if kept.is_empty() {
                return Err(error);
            }
            cut = true;
            break;
        }
        kept.push(api::File { path: file.path, before, after }).expect("one row per returned file");
    }
    Ok(Answer::PullFiles { head, files: kept.into_boxed(), more: more || cut, cut })
}

fn side_bytes(bytes: Option<&[u8]>) -> u64 {
    match bytes {
        Some(bytes) => len_u64(bytes.len()),
        None => 0,
    }
}

fn compare(base: u64, head: u64, ahead: u64, behind: u64, files: Box<[raw::ChangedFile]>, bounds: Bounds) -> Answer {
    let changed = len_u64(files.len());
    let capacity = bounds.rows.min(u32::try_from(files.len()).expect("bounded raw diff"));
    let mut paths = List::with_capacity(capacity);
    let mut size = 0u64;
    for file in files {
        size = size.saturating_add(width(STRING_BYTES, &file.path));
        if paths.room() == 0 || size > u64::from(bounds.answer_bytes) {
            break;
        }
        paths.push(file.path).expect("comparison room checked");
    }
    Answer::Compare {
        before: commit_bytes(base),
        after: commit_bytes(head),
        ahead,
        behind,
        files: paths.into_boxed(),
        changed,
        base: None,
    }
}

fn file_answer(head: Commit, path: Box<[u8]>, content: Box<[u8]>, room: u32) -> Answer {
    let limit = usize_of(room);
    let truncated = content.len() > limit;
    let bytes = if truncated { copy_of(content.get(..limit).expect("file fits the cap")) } else { content };
    Answer::File { head, path, bytes, truncated }
}

fn directory(head: Commit, path: Box<[u8]>, entries: Box<[raw::Entry]>, room: u32) -> Answer {
    let count = u32::try_from(entries.len()).expect("bounded raw entries");
    let mut kept = List::with_capacity(count);
    let mut remaining = u64::from(room);
    for entry in entries {
        let Some(left) = remaining.checked_sub(width(ENTRY_BYTES, &entry.name)) else { break };
        remaining = left;
        let kind = match entry.kind {
            raw::EntryKind::File => api::EntryKind::File,
            raw::EntryKind::Directory => api::EntryKind::Directory,
            raw::EntryKind::Link => api::EntryKind::Link,
        };
        kept.push(api::Entry { name: entry.name, kind }).expect("one entry per raw entry");
    }
    Answer::Directory { head, path, truncated: kept.len() < count, entries: kept.into_boxed() }
}

fn tree(entries: Box<[raw::TreeEntry]>, truncated: bool, bounds: Bounds, raw_page: u32) -> Result<Answer, Error> {
    let count = len_u64(entries.len());
    if count > u64::from(bounds.rows) {
        return Err(Error::TooLarge(Excess::at_least(Bound::Rows, u64::from(bounds.rows), count)));
    }
    // The raw tree handles paging; a full raw page may need a continuation.
    let page_size = bounds.rows.min(raw_page);
    let more = truncated || (page_size > 0 && count == u64::from(page_size));
    let capacity = u32::try_from(count).expect("bounded raw tree page");
    let mut kept = List::with_capacity(capacity);
    for entry in entries {
        kept.push(tree_entry(entry)).expect("one row per tree entry");
    }
    measured(Answer::Tree { entries: kept.into_boxed(), more }, bounds)
}

fn tree_entry(entry: raw::TreeEntry) -> api::TreeEntry {
    let mut object = [0; 32];
    for (out, byte) in object.iter_mut().zip(entry.object) {
        *out = byte;
    }
    let kind = match entry.kind {
        raw::TreeEntryKind::Tree => api::TreeEntryKind::Tree,
        raw::TreeEntryKind::Blob => api::TreeEntryKind::Blob,
    };
    api::TreeEntry { name: entry.name, mode: entry.mode, kind, object }
}

fn commits_answer(commits: Box<[raw::CommitMessage]>, page: u32, bounds: Bounds) -> Result<Answer, Error> {
    // Both raw commit reads return a whole snapshot, irrespective of the raw page size.
    let range = page_range(commits.len(), page, bounds.rows);
    let more = range.end < commits.len();
    let count = u32::try_from(range.len()).expect("page within the row bound");
    let mut kept = List::with_capacity(count);
    for row in commits.into_iter().skip(range.start).take(range.len()) {
        kept.push(commit_message(row)).expect("one row per commit on the page");
    }
    measured(Answer::Commits { commits: kept.into_boxed(), more }, bounds)
}

fn commit_message(value: raw::CommitMessage) -> api::CommitMessage {
    let count = u32::try_from(value.parents.len()).expect("bounded raw parents");
    let mut parents = List::with_capacity(count);
    for parent in value.parents {
        parents.push(commit_bytes(parent)).expect("one id per parent");
    }
    api::CommitMessage {
        time: value.time,
        id: commit_bytes(value.id),
        parents: parents.into_boxed(),
        message: value.message,
    }
}

fn measured(answer: Answer, bounds: Bounds) -> Result<Answer, Error> {
    let size = measure::answer(&answer).ok_or(Error::TooLarge(Excess::unnamed()))?;
    check_bytes(size, bounds.answer_bytes)?;
    Ok(answer)
}
