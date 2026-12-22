//! Translate workspace and terminal parts between their shared values and worker records.

use crate::generated::worker_wire as maps;
use alloc::boxed::Box;
use skein_lib::List;
use temper_domain_parts as parts;
use temper_protocol_worker_wire::{LEFT_BYTES, v1};

// A documents tell carries the same push failure as a terminal save report.
pub use maps::{push_failure_to_domain, push_failure_to_record};

/// Translate a workspace, deriving the compatibility bits from its copies.
pub fn items(workspace: &parts::Workspace, limits: &v1::Limits) -> Result<v1::Items, v1::Problem> {
    let mut repositories = List::with_capacity(limits.items_repositories);
    let mut has_copy = false;
    for repository in &workspace.repositories {
        let record = repository_to_record(repository, limits)?;
        repositories.push(record).or(Err(v1::paths::ITEMS_REPOSITORIES.problem(skein_codec::Reason::Bound)))?;
        has_copy |= repository.copy;
    }
    Ok(v1::Items {
        confined: workspace.confined,
        rerun: workspace.rerun,
        hook_timeout_max_seconds: workspace.hook_timeout_max_seconds,
        repositories,
        documents: match &workspace.documents {
            Some(item) => Some(documents_item_to_record(item)?),
            None => None,
        },
        files: match &workspace.files {
            Some(item) => Some(maps::files_item_to_record(item)?),
            None => None,
        },
        read_goals: has_copy,
        read_offer_wake: has_copy,
        offer_answers: has_copy,
        check_offer_way: has_copy,
    })
}

/// Return the shared workspace, without the wire-only compatibility bits.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn workspace(items: v1::Items) -> parts::Workspace {
    let mut repositories = List::with_capacity(items.repositories.len());
    for repository in items.repositories.into_boxed() {
        repositories.push(repository_to_domain(repository)).expect("one output per repository");
    }
    parts::Workspace {
        confined: items.confined,
        hook_timeout_max_seconds: items.hook_timeout_max_seconds,
        repositories: repositories.into_boxed(),
        rerun: items.rerun,
        documents: match items.documents {
            Some(item) => Some(documents_item_to_domain(item)),
            None => None,
        },
        files: match items.files {
            Some(item) => Some(maps::files_item_to_domain(item)),
            None => None,
        },
    }
}

fn repository_to_record(repository: &parts::Repository, limits: &v1::Limits) -> Result<v1::Repository, v1::Problem> {
    let address =
        repository.address.as_resolved().ok_or(v1::paths::REPOSITORY_REMOTE.problem(skein_codec::Reason::Malformed))?;
    check_start(&repository.start, limits)?;
    Ok(v1::Repository {
        tag: repository.tag,
        name: repository.name.clone(),
        remote: address.remote.clone(),
        git: address.git.clone(),
        start: maps::start_to_record(&repository.start)?,
        access: maps::access_to_record(&repository.access)?,
        identity: repository.identity,
        account: repository.account,
        save: repository.save.clone(),
        admit: repository.admit,
        copy: repository.copy,
    })
}

/// Check the configured merged-head count before inserting a repository.
pub fn check_start(start: &parts::Start, limits: &v1::Limits) -> Result<(), v1::Problem> {
    match start {
        parts::Start::Merged { heads, .. } => {
            if heads.len() > skein_lib::usize_of(limits.merged_heads) {
                return Err(v1::paths::MERGED_HEADS.problem(skein_codec::Reason::Bound));
            }
        }
        parts::Start::Merge { .. }
        | parts::Start::Replay { .. }
        | parts::Start::Base { .. }
        | parts::Start::Branch { .. }
        | parts::Start::Commit { .. }
        | parts::Start::Saved { .. } => {}
    }
    Ok(())
}

fn repository_to_domain(repository: v1::Repository) -> parts::Repository {
    let qualified = qualified_name(&repository.remote, &repository.name);
    parts::Repository {
        qualified,
        tag: repository.tag,
        name: repository.name,
        address: parts::CheckoutAddress::Resolved(parts::GitAddress { remote: repository.remote, git: repository.git }),
        start: maps::start_to_domain(repository.start),
        access: maps::access_to_domain(repository.access),
        identity: repository.identity,
        account: repository.account,
        save: repository.save,
        admit: repository.admit,
        copy: repository.copy,
    }
}

fn documents_item_to_record(item: &parts::DocumentsItem) -> Result<v1::DocumentsItem, v1::Problem> {
    let parts::DocumentsItem { tag, name, address, identity, account, reference, start, writable, destination } = item;
    let address =
        address.as_resolved().ok_or(v1::paths::DOCUMENTS_ITEM_REMOTE.problem(skein_codec::Reason::Malformed))?;
    Ok(v1::DocumentsItem {
        tag: *tag,
        name: name.clone(),
        remote: address.remote.clone(),
        git: address.git.clone(),
        identity: *identity,
        account: *account,
        reference: reference.clone(),
        start: *start,
        writable: *writable,
        destination: destination.clone(),
    })
}

fn documents_item_to_domain(item: v1::DocumentsItem) -> parts::DocumentsItem {
    let v1::DocumentsItem { tag, name, remote, git, identity, account, reference, start, writable, destination } = item;
    parts::DocumentsItem {
        tag,
        name,
        address: parts::CheckoutAddress::Resolved(parts::GitAddress { remote, git }),
        identity,
        account,
        reference,
        start,
        writable,
        destination,
    }
}

/// Derive the guide source from a locator's final `owner/name.git` components and the item name.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "validate the exact source text for the guide report")]
pub fn qualified_name(remote: &[u8], name: &[u8]) -> Option<Box<str>> {
    let without_extension = remote.strip_suffix(b".git")?;
    let owner = without_extension.strip_suffix(name)?.strip_suffix(b"/")?;
    let mut start = 0_usize;
    for (index, byte) in owner.iter().enumerate() {
        if *byte == b'/' {
            start = index.checked_add(1)?;
        }
    }
    if start == owner.len() {
        return None;
    }
    let qualified = without_extension.get(start..)?;
    if qualified.len() > 256 {
        return None;
    }
    Some(Box::from(core::str::from_utf8(qualified).ok()?))
}

/// Keep the landed and replay tags, fitting whole conflict paths in Left's room.
#[must_use]
pub fn work(work: &parts::Work) -> (v1::Left, Option<v1::Saved>) {
    let mut landed = List::with_capacity(u32::try_from(work.landed.len()).expect("bounded repositories"));
    for head in &work.landed {
        landed.push(maps::landed_to_record(head)).expect("one head per repository");
    }
    let replay_count = u32::try_from(work.replayed.len()).expect("bounded repositories");
    let mut replayed = List::with_capacity(replay_count);
    // Reserve room for every replay tag and path count, even when its paths do not fit.
    let reserved = v1::Left::ENCODED_AT_ZERO
        .saturating_add(u64::from(landed.len()).saturating_mul(v1::Landed::ENCODED_AT_ZERO))
        .saturating_add(u64::from(replay_count).saturating_mul(v1::Replayed::ENCODED_AT_ZERO));
    let mut room = u64::from(LEFT_BYTES).checked_sub(reserved).expect("the fixed fields of Left fit its envelope");
    for row in &work.replayed {
        let mut files = List::with_capacity(u32::try_from(row.conflicts.len()).expect("bounded conflicts"));
        for path in &row.conflicts {
            let bytes = v1::Files::ENCODED_AT_ZERO.saturating_add(skein_lib::len_u64(path.len()));
            let Some(left) = room.checked_sub(bytes) else { break };
            room = left;
            files.push(path.clone()).expect("room for each conflict path");
        }
        replayed.push(v1::Replayed { tag: row.tag, conflicts: v1::Files { files } }).expect("one row per replay");
    }
    (v1::Left { landed, replayed }, saved_to_record(work))
}

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
fn saved_to_record(work: &parts::Work) -> Option<v1::Saved> {
    if work.saved.is_none() && work.documents.is_none() && work.unhanded.is_empty() && work.unhanded_more == 0 {
        return None;
    }
    let rows = match &work.saved {
        Some(rows) => rows.as_ref(),
        None => &[],
    };
    let mut repositories = List::with_capacity(u32::try_from(rows.len()).expect("bounded repositories"));
    for row in rows {
        let record = maps::saved_repository_to_record(row);
        repositories.push(record).expect("one saved row per repository");
    }
    let documents = match work.documents.as_deref() {
        Some(outcome) => Some(landing_to_record(outcome)),
        None => None,
    };
    let mut unhanded = List::with_capacity(v1::CEILINGS.saved_unhanded);
    for row in &work.unhanded {
        unhanded.push(maps::unhanded_to_record(row)).expect("bounded unhanded files");
    }
    Some(v1::Saved { repositories, documents, unhanded, unhanded_more: work.unhanded_more })
}

/// Read the terminal records without reducing the evidence or discarding an empty Saved part.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn decode_work(left: Option<v1::Left>, saved: Option<v1::Saved>) -> parts::Work {
    let (landed, replayed) = match left {
        Some(left) => decode_left(left),
        None => (Box::default(), Box::default()),
    };
    let (saved, documents, unhanded, unhanded_more) = match saved {
        Some(saved) => {
            let mut repositories = List::with_capacity(saved.repositories.len());
            for row in saved.repositories.into_boxed() {
                repositories.push(maps::saved_repository_to_domain(row)).expect("one output per saved row");
            }
            let documents = match saved.documents {
                Some(outcome) => Some(Box::new(landing_to_domain(outcome))),
                None => None,
            };
            let mut unhanded = List::with_capacity(saved.unhanded.len());
            for row in saved.unhanded.into_boxed() {
                unhanded.push(maps::unhanded_to_domain(row)).expect("one output per unhanded file");
            }
            (Some(repositories.into_boxed()), documents, unhanded.into_boxed(), saved.unhanded_more)
        }
        None => (None, None, Box::default(), 0),
    };
    parts::Work { landed, replayed, saved, documents, unhanded, unhanded_more }
}

fn decode_left(left: v1::Left) -> (Box<[parts::Landed]>, Box<[parts::Replayed]>) {
    let mut landed = List::with_capacity(left.landed.len());
    let mut replayed = List::with_capacity(left.replayed.len());
    for row in left.landed.into_boxed() {
        landed.push(maps::landed_to_domain(row)).expect("one output per landed row");
    }
    for row in left.replayed.into_boxed() {
        replayed.push(maps::replayed_to_domain(row)).expect("one output per replayed row");
    }
    (landed.into_boxed(), replayed.into_boxed())
}

pub(crate) fn landing_to_record(landing: &parts::Landing) -> v1::Landing {
    match landing {
        parts::Landing::Conflicted { files } => {
            let mut paths = List::with_capacity(u32::try_from(files.len()).expect("bounded conflict paths"));
            for path in files {
                paths.push(path.clone()).expect("one path per conflict");
            }
            v1::Landing::Conflicted(v1::Files { files: paths })
        }
        parts::Landing::Explained { failure } => v1::Landing::Explained(push_failure_to_record(failure)),
        parts::Landing::Landed { commit } => v1::Landing::Landed(v1::Commit { commit: *commit }),
        parts::Landing::Moved => v1::Landing::Moved,
        parts::Landing::Failed => v1::Landing::Failed,
        parts::Landing::Refused => v1::Landing::Refused,
        parts::Landing::Unchanged => v1::Landing::Unchanged,
    }
}

pub(crate) fn landing_to_domain(landing: v1::Landing) -> parts::Landing {
    match landing {
        v1::Landing::Conflicted(files) => parts::Landing::Conflicted { files: files.files.into_boxed() },
        v1::Landing::Explained(failure) => parts::Landing::Explained { failure: push_failure_to_domain(failure) },
        v1::Landing::Landed(commit) => parts::Landing::Landed { commit: commit.commit },
        v1::Landing::Moved => parts::Landing::Moved,
        v1::Landing::Failed => parts::Landing::Failed,
        v1::Landing::Refused => parts::Landing::Refused,
        v1::Landing::Unchanged => parts::Landing::Unchanged,
    }
}

pub(crate) fn diagnostic_to_record(diagnostic: &parts::PushDiagnostic) -> v1::Diagnostic {
    v1::Diagnostic { output: diagnostic.output().into(), cut: diagnostic.cut() }
}

pub(crate) fn diagnostic_to_domain(diagnostic: v1::Diagnostic) -> parts::PushDiagnostic {
    parts::PushDiagnostic::new(&diagnostic.output, diagnostic.cut)
}

/// Give a permanent failure its resource; for a transient failure there is none.
#[must_use]
pub fn preparation(preparation: &parts::Preparation) -> Option<v1::Preparation> {
    let record = maps::preparation_to_record(preparation);
    match record {
        v1::Preparation::Transient => None,
        v1::Preparation::Missing(_) | v1::Preparation::Refused(_) | v1::Preparation::Conflicted(_) => Some(record),
    }
}

/// Decode a typed preparation record. Its interpretation belongs to the receiver.
#[must_use]
pub fn decode_preparation(preparation: v1::Preparation) -> parts::Preparation {
    maps::preparation_to_domain(preparation)
}
