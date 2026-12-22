//! Project forge checkout choices into the worker's workspace vocabulary.

#[cfg(test)]
mod tests;

use crate::{ForgeRepository, ForgeStart};
use temper_domain_parts::{Access, CheckoutAddress, DocumentsItem, Repository, Start, Target, Workspace};

/// Project the checkout and lease without a forge configuration. If access
/// is invalid, keep the address so the sender can check it before refusing access.
pub fn repository(source: &ForgeRepository, resume: bool) -> Result<Repository, CheckoutAddress> {
    let address = CheckoutAddress::Forge {
        forge: source.provider.forge,
        owner: source.owner.clone(),
        repository: source.name.clone(),
    };
    let Some((access, admit)) = access(source) else { return Err(address) };
    let copy = source.copy.is_some();
    Ok(Repository {
        copy,
        admit,
        save: if resume || copy { source.save.clone() } else { None },
        tag: source.tag,
        name: source.name.clone(),
        address,
        qualified: None,
        start: start(&source.start),
        access,
        identity: source.identity,
        account: None,
    })
}

/// The documents directory names the checkout locally, not on the forge.
#[must_use]
pub fn documents(source: &crate::DocumentsItem) -> DocumentsItem {
    DocumentsItem {
        tag: source.tag,
        name: source.name.clone(),
        address: CheckoutAddress::Forge {
            forge: source.provider.forge,
            owner: source.owner.clone(),
            repository: source.repository.clone(),
        },
        identity: source.identity,
        account: None,
        reference: source.reference.clone(),
        destination: source.destination.clone(),
        start: source.start,
        writable: source.writable,
    }
}

// A publication start describes only its pinned base and create target.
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
