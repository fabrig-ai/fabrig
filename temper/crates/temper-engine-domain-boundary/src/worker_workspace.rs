//! Project forge checkout choices into the worker's workspace vocabulary.

use crate::{ForgeRepository, ForgeStart};
use alloc::boxed::Box;
use temper_domain_parts::{Access, Repository, Start, Target, Workspace};

/// Bind an already resolved locator to the engine's checkout and lease choices.
/// A publication start must describe only its pinned base and create target.
#[must_use]
pub fn repository(
    source: &ForgeRepository,
    resume: bool,
    remote: Box<[u8]>,
    git: Option<Box<[u8]>>,
    account: Option<u64>,
    qualified: Option<Box<str>>,
) -> Option<Repository> {
    let (access, admit) = access(source)?;
    let copy = source.copy.is_some();
    Some(Repository {
        copy,
        admit,
        save: if resume || copy { source.save.clone() } else { None },
        tag: source.tag,
        name: source.name.clone(),
        qualified,
        remote,
        git,
        start: start(&source.start),
        access,
        identity: source.identity,
        account,
    })
}

fn access(source: &ForgeRepository) -> Option<(Access, bool)> {
    if let ForgeStart::PublishWays { branch, .. } = &source.start {
        if source.copy.is_some()
            || !source.prefixes.is_empty()
            || source.save.is_some()
            || source.push.is_some()
            || source.expected.is_some()
            || source.landing.is_some()
            || source.delivered.is_some()
            || source.pin.is_some()
            || source.delivers
        {
            return None;
        }
        return Some((Access::CreateOnly { branch: branch.clone() }, true));
    }
    if !source.prefixes.is_empty() {
        return Some((Access::Prefixes { branches: source.prefixes.clone() }, true));
    }
    Some(match &source.push {
        Some(push) => {
            let (expected, offer) = match &source.copy {
                Some(copy) => {
                    (Some(copy.copy_head), Some(Target { branch: copy.offer.clone(), expected: Some(copy.offer_head) }))
                }
                None => (source.expected, None),
            };
            (
                Access::Writable {
                    push: push.clone(),
                    expected,
                    landing: source.landing.clone(),
                    delivered: source.delivered,
                    pin: source.pin,
                    offer,
                },
                true,
            )
        }
        None => (Access::ReadOnly, false),
    })
}

fn start(start: &ForgeStart) -> Start {
    match start {
        ForgeStart::Base(branch) => Start::Base { branch: branch.clone() },
        ForgeStart::Branch(branch) => Start::Branch { branch: branch.clone() },
        ForgeStart::Saved(branch) => Start::Saved { branch: branch.clone() },
        ForgeStart::PublishWays { base, .. } | ForgeStart::Commit(base) => Start::Commit { commit: *base },
        ForgeStart::Merge { branch, base } => Start::Merge { branch: branch.clone(), base: *base },
        ForgeStart::Replay { branch, from, onto } => Start::Replay { branch: branch.clone(), from: *from, onto: *onto },
        ForgeStart::Merged { branch, heads } => Start::Merged { branch: branch.clone(), heads: heads.clone() },
    }
}

/// Finish already holds the workspace writer. A push with an expected head
/// uses that lease; a check-only checkout still needs its usual admission.
#[must_use]
pub fn finish_lease(workspace: &mut Workspace) -> bool {
    let [repository] = workspace.repositories.as_mut() else { return false };
    let Access::Writable { expected, pin, .. } = &repository.access else { return false };
    if repository.copy || pin.is_none() {
        return false;
    }
    if expected.is_some() {
        repository.admit = false;
    }
    true
}
