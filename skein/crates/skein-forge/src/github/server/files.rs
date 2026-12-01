//! Sized comparison envelopes and streamed-list documents.
use super::{document, output_limits};
use crate::api;
use skein_json::writer::Encoder;
use skein_lib::{Overflow, Writer};

/// Writes a comparison page's complete commit messages and total range count.
pub fn commits(total: u64, rows: &[api::CommitMessage], out: &mut Writer) -> Result<(), Overflow> {
    let limits = output_limits(out)?;
    let mut measure = Encoder::measure(&limits);
    commits_json(total, rows, &mut measure)?;
    let length = measure.measured().or(Err(Overflow))?;
    let mut json = Encoder::write(length, &limits);
    commits_json(total, rows, &mut json)?;
    out.put(&json.finish())
}
fn commits_json(total: u64, rows: &[api::CommitMessage], json: &mut Encoder) -> Result<(), Overflow> {
    json.object_start();
    json.key(b"total_commits");
    json.unsigned(total);
    json.key(b"commits");
    commit_rows_json(rows, json)?;
    json.object_end();
    Ok(())
}

/// Writes a history page in the order supplied by the server.
pub fn history(rows: &[api::CommitMessage], out: &mut Writer) -> Result<(), Overflow> {
    let limits = output_limits(out)?;
    let mut measure = Encoder::measure(&limits);
    commit_rows_json(rows, &mut measure)?;
    let length = measure.measured().or(Err(Overflow))?;
    let mut json = Encoder::write(length, &limits);
    commit_rows_json(rows, &mut json)?;
    out.put(&json.finish())
}

fn commit_rows_json(rows: &[api::CommitMessage], json: &mut Encoder) -> Result<(), Overflow> {
    json.array_start();
    for row in rows {
        json.object_start();
        json.key(b"sha");
        json.string(&crate::github::id::write_commit(&row.id).ok_or(Overflow)?);
        json.key(b"parents");
        json.array_start();
        for parent in &row.parents {
            commit_json(parent, json)?;
        }
        json.array_end();
        json.key(b"commit");
        json.object_start();
        json.key(b"message");
        json.string(&row.message);
        json.key(b"committer");
        json.object_start();
        json.key(b"date");
        json.string(&crate::time::write(skein_lib::Wall::from_nanos(row.time.saturating_mul(1_000_000_000))));
        json.object_end();
        json.object_end();
        json.object_end();
    }
    json.array_end();
    Ok(())
}
/// Writes GitHub's nonrecursive tree envelope, preserving git's entry order.
pub fn tree(entries: &[api::TreeEntry], truncated: bool, out: &mut Writer) -> Result<(), Overflow> {
    let limits = output_limits(out)?;
    let mut measure = Encoder::measure(&limits);
    tree_json(entries, truncated, &mut measure)?;
    let length = measure.measured().or(Err(Overflow))?;
    let mut json = Encoder::write(length, &limits);
    tree_json(entries, truncated, &mut json)?;
    out.put(&json.finish())
}
fn tree_json(entries: &[api::TreeEntry], truncated: bool, json: &mut Encoder) -> Result<(), Overflow> {
    json.object_start();
    json.key(b"tree");
    json.array_start();
    for entry in entries {
        json.object_start();
        json.key(b"path");
        json.string(&entry.name);
        json.key(b"mode");
        let mut digits = [b'0'; 11];
        json.string(mode(entry.mode, &mut digits));
        json.key(b"type");
        json.string(match entry.kind {
            api::TreeEntryKind::Blob => b"blob",
            api::TreeEntryKind::Tree => b"tree",
            api::TreeEntryKind::Commit => b"commit",
        });
        json.key(b"sha");
        json.string(&crate::github::id::write_commit(&entry.object).ok_or(Overflow)?);
        json.object_end();
    }
    json.array_end();
    json.key(b"truncated");
    json.boolean(truncated);
    json.object_end();
    Ok(())
}
fn mode(mut value: u32, digits: &mut [u8; 11]) -> &[u8] {
    let mut start = 5usize; // GitHub writes e.g. 040000, with the leading zero.
    for (index, digit) in digits.iter_mut().enumerate().rev() {
        *digit = b'0'.saturating_add(u8::try_from(value % 8).expect("octal digit"));
        value = value.checked_div(8).expect("nonzero radix");
        if value == 0 {
            start = start.min(index);
            break;
        }
    }
    digits.get(start..).expect("octal range")
}

/// Writes comparison metadata, commits and filenames.
pub fn compare(
    row: &document::Compare,
    commits: &[api::Commit],
    files: &[document::File],
    out: &mut Writer,
) -> Result<(), Overflow> {
    let limits = output_limits(out)?;
    let mut measure = Encoder::measure(&limits);
    compare_json(row, commits, files, &mut measure)?;
    let Ok(length) = measure.measured() else {
        return Err(Overflow);
    };
    let mut json = Encoder::write(length, &limits);
    compare_json(row, commits, files, &mut json)?;
    out.put(&json.finish())
}
fn compare_json(
    row: &document::Compare,
    commits: &[api::Commit],
    files: &[document::File],
    json: &mut Encoder,
) -> Result<(), Overflow> {
    json.object_start();
    json.key(b"total_commits");
    json.unsigned(row.total_commits);
    json.key(b"ahead_by");
    json.unsigned(row.ahead_by);
    json.key(b"behind_by");
    json.unsigned(row.behind_by);
    if let Some(base) = row.merge_base {
        json.key(b"merge_base_commit");
        commit_json(&base, json)?;
    }
    json.key(b"commits");
    json.array_start();
    for commit in commits {
        commit_json(commit, json)?;
    }
    json.array_end();
    json.key(b"files");
    json.array_start();
    for file in files {
        json.object_start();
        json.key(b"filename");
        json.string(&file.path);
        json.object_end();
    }
    json.array_end();
    json.object_end();
    Ok(())
}
fn commit_json(commit: &api::Commit, json: &mut Encoder) -> Result<(), Overflow> {
    json.object_start();
    json.key(b"sha");
    json.string(&crate::github::id::write_commit(commit).ok_or(Overflow)?);
    json.object_end();
    Ok(())
}

/// Writes one page of pull file descriptors.
pub fn file_rows(rows: &[document::File], out: &mut Writer) -> Result<(), Overflow> {
    let limits = output_limits(out)?;
    let mut measure = Encoder::measure(&limits);
    file_rows_json(rows, &mut measure);
    let Ok(length) = measure.measured() else {
        return Err(Overflow);
    };
    let mut json = Encoder::write(length, &limits);
    file_rows_json(rows, &mut json);
    out.put(&json.finish())
}
fn file_rows_json(rows: &[document::File], json: &mut Encoder) {
    json.array_start();
    for row in rows {
        json.object_start();
        json.key(b"filename");
        json.string(&row.path);
        json.key(b"status");
        json.string(status(row.status));
        if let Some(previous) = &row.previous {
            json.key(b"previous_filename");
            json.string(previous);
        }
        json.object_end();
    }
    json.array_end();
}
fn status(status: document::FileStatus) -> &'static [u8] {
    match status {
        document::FileStatus::Added => b"added",
        document::FileStatus::Removed => b"removed",
        document::FileStatus::Renamed => b"renamed",
        document::FileStatus::Modified => b"modified",
        document::FileStatus::Changed => b"changed",
        document::FileStatus::Copied => b"copied",
        document::FileStatus::Unchanged => b"unchanged",
    }
}
