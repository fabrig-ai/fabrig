//! An assignment's workspace items, checked at the entrance
//! (`domain/worker/hosted-runs.md`, 1.1): what the checkout cannot take is refused as an
//! invalid start, in words that name the item (jig's `domain/hosts/hub.md`, 3).
//! The hub checks the rest of the assignment: its charter, conversation,
//! inbox and grants. The repositories' names are each the directory a
//! repository sits in, so one path component unique within its workspace;
//! the root relies on the workspace fitting the limits once it has passed.

use temper_worker_domain_checkout as checkout;

use crate::Limits;
use crate::wire::{Access, Repository, Start, Workspace};

/// Only workspace and program-source runs rely on the kernel fence.
pub(crate) fn needs_fence(assignment: &jig_domain_link::RunAssignment) -> bool {
    if assignment.workspace.is_some() {
        return true;
    }
    for grant in &assignment.grants {
        if let jig_domain_link::Form::Program(_) = grant.form {
            return true;
        }
    }
    false
}

/// Whether the workspace `items` and each saved-work branch fit
/// `limits`, and the words for what does not.
pub(crate) fn check(items: &Workspace, limits: &Limits) -> Result<(), &'static [u8]> {
    let count = skein_lib::len_u64(items.repositories.len());
    if count > u64::from(limits.checkout.repositories) {
        return Err(b"too many repositories");
    }
    for repository in &items.repositories {
        self::repository(repository, limits)?;
    }
    // Bounded: the repositories are within the limits, checked above.
    for (index, repository) in items.repositories.iter().enumerate() {
        for other in items.repositories.iter().skip(index.saturating_add(1)) {
            if other.name == repository.name {
                return Err(b"repository named twice");
            }
        }
    }
    if let Some(item) = &items.documents {
        if count >= u64::from(crate::agent::MAX_DIRECTORIES) {
            return Err(b"too many directories with documents");
        }
        if !name(&item.name, limits) || !component(&item.name) {
            return Err(b"documents directory name");
        }
        for repository in &items.repositories {
            if repository.name == item.name {
                return Err(b"documents directory names a repository");
            }
        }
        if !name(&item.remote, limits) {
            return Err(b"documents remote");
        }
        if !name(&item.reference, limits) || !checkout::documents::valid_reference(&item.reference) {
            return Err(b"documents reference");
        }
        if let Some(program) = &item.git
            && (!program.starts_with(b"/") || len(program) > u64::from(checkout::PROGRAM_BYTES) || program.contains(&0))
        {
            return Err(b"documents git");
        }
    }
    if let Some(item) = &items.files {
        let directories = count.saturating_add(u64::from(items.documents.is_some())).saturating_add(2);
        if directories > u64::from(crate::agent::MAX_DIRECTORIES) {
            return Err(b"too many directories with chat files");
        }
        file_directory(items, limits, &item.received, b"received directory name", b"received directory collides")?;
        file_directory(items, limits, &item.to_hand, b"to-hand directory name", b"to-hand directory collides")?;
        if item.received == item.to_hand {
            return Err(b"received and to-hand collide");
        }
        for file in &item.waiting {
            if !checkout::files::valid_name(&file.name) {
                return Err(b"waiting file name");
            }
        }
    }
    Ok(())
}

fn file_directory(
    items: &Workspace,
    limits: &Limits,
    directory: &[u8],
    invalid: &'static [u8],
    collision: &'static [u8],
) -> Result<(), &'static [u8]> {
    if !name(directory, limits) || !component(directory) {
        return Err(invalid);
    }
    for repository in &items.repositories {
        if repository.name.as_ref() == directory {
            return Err(collision);
        }
    }
    if let Some(documents) = &items.documents
        && documents.name.as_ref() == directory
    {
        return Err(collision);
    }
    Ok(())
}

fn repository(repository: &Repository, limits: &Limits) -> Result<(), &'static [u8]> {
    if let Some(branch) = &repository.save
        && !name(branch, limits)
    {
        return Err(b"save branch");
    }
    if !name(&repository.name, limits) || !component(&repository.name) {
        return Err(b"repository name");
    }
    if !name(&repository.remote, limits) {
        return Err(b"remote");
    }
    if let Some(program) = &repository.git
        && (!program.starts_with(b"/") || len(program) > u64::from(checkout::PROGRAM_BYTES) || program.contains(&0))
    {
        return Err(b"repository git");
    }
    match &repository.start {
        Start::Base { branch } | Start::Branch { branch } | Start::Saved { branch } => {
            if !name(branch, limits) {
                return Err(b"branch");
            }
        }
        Start::Replay { branch, .. } => {
            let Access::Writable { push, .. } = &repository.access else { return Err(b"copy replay branch") };
            if !repository.copy
                || !repository.admit
                || push != branch
                || !name(branch, limits)
                || limits.checkout.conflicts == 0
                || limits.checkout.path_bytes == 0
            {
                return Err(b"copy replay branch");
            }
        }
        Start::Commit { .. } => {}
        Start::Merged { branch, heads } => {
            if limits.checkout.conflicts == 0 || limits.checkout.path_bytes == 0 {
                return Err(b"merged heads");
            }
            if !name(branch, limits) {
                return Err(b"branch");
            }
            if heads.is_empty() || heads.len() > 64 {
                return Err(b"merged heads");
            }
        }
        Start::Merge { branch, .. } => {
            if limits.checkout.conflicts == 0 {
                return Err(b"merge in progress");
            }
            if !name(branch, limits) {
                return Err(b"branch");
            }
        }
    }
    match &repository.access {
        Access::ReadOnly => Ok(()),
        Access::CreateOnly { branch } => {
            if name(branch, limits) && checkout::write::valid_publication_branch(branch) {
                Ok(())
            } else {
                Err(b"publication branch")
            }
        }
        Access::Prefixes { branches } => {
            if branches.is_empty() || branches.len() > 5 {
                return Err(b"prefix branches");
            }
            for branch in branches {
                if !name(branch, limits) {
                    return Err(b"prefix branch");
                }
            }
            Ok(())
        }
        Access::Writable { push, landing, pin, offer, .. } => {
            if let Some(target) = offer
                && (!repository.copy || !repository.admit || target.branch == *push || !name(&target.branch, limits))
            {
                return Err(b"offer branch");
            }
            if repository.copy
                && let Some(branch) = &repository.save
                && branch != push
            {
                return Err(b"copy save branch");
            }
            if pin.is_some() && landing.is_some() {
                return Err(b"repository pin and landing");
            }
            if let Some(branch) = landing
                && !name(branch, limits)
            {
                return Err(b"landing branch");
            }
            if name(push, limits) { Ok(()) } else { Err(b"push branch") }
        }
    }
}

/// A name is at least a byte, and at most the limit.
fn name(bytes: &[u8], limits: &Limits) -> bool {
    !bytes.is_empty() && len(bytes) <= u64::from(limits.checkout.name_bytes)
}

/// A repository's name is the directory it sits in: one path component, which
/// names nothing else.
fn component(name: &[u8]) -> bool {
    let special = name == b"." || name == b".." || name.eq_ignore_ascii_case(b".git");
    !(special || name.contains(&b'/') || name.contains(&0))
}

/// The length of `bytes`.
pub(crate) fn len(bytes: &[u8]) -> u64 {
    skein_lib::len_u64(bytes.len())
}

pub(crate) fn has_publication(items: &Workspace) -> bool {
    for repository in &items.repositories {
        if let Access::CreateOnly { .. } = repository.access {
            return true;
        }
    }
    false
}

/// Prefix access belongs only to temper's built prepare job.
pub(crate) fn has_prefixes(items: &Workspace) -> bool {
    for repository in &items.repositories {
        match repository.access {
            Access::Prefixes { .. } => return true,
            Access::ReadOnly | Access::Writable { .. } | Access::CreateOnly { .. } => {}
        }
    }
    false
}
