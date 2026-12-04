//! The write job's request and checkout (temper/docs/design/domain/worker/jobs.md, 2).
use crate::{checkout, wire};
use alloc::boxed::Box;

pub(super) fn check(
    items: &wire::Workspace,
    request: &checkout::write::Request,
    limits: &crate::Limits,
) -> Result<(), &'static [u8]> {
    if !request.valid() {
        return Err(b"write request");
    }
    let [repository] = items.repositories.as_ref() else { return Err(b"write repository count") };
    let (push, expected) = match &repository.access {
        wire::Access::Writable { push, expected, offer: None, .. } => (push, expected),
        wire::Access::Writable { offer: Some(_), .. }
        | wire::Access::ReadOnly
        | wire::Access::Prefixes { .. }
        | wire::Access::CreateOnly { .. } => {
            return Err(b"write requires one writable branch");
        }
    };
    if repository.save.is_some() || repository.copy || repository.admit {
        return Err(b"write requires one writable branch");
    }
    let Some(expected) = expected else { return Err(b"write expected tip is missing") };
    let starts_at_lease = match &repository.start {
        wire::Start::Commit { commit } => commit == expected,
        wire::Start::Branch { branch } => branch == push,
        wire::Start::Base { .. }
        | wire::Start::Replay { .. }
        | wire::Start::Saved { .. }
        | wire::Start::Merge { .. }
        | wire::Start::Merged { .. } => false,
    };
    if !starts_at_lease {
        return Err(b"write start does not match lease");
    }
    check_message(request, limits)
}

pub(super) fn publication(
    items: &wire::Workspace,
    request: &checkout::write::Request,
    limits: &crate::Limits,
) -> Result<(checkout::git::Commit, Box<[u8]>), &'static [u8]> {
    if !request.valid() {
        return Err(b"write request");
    }
    check_message(request, limits)?;
    let [repository] = items.repositories.as_ref() else { return Err(b"publish ways repository count") };
    let wire::Access::CreateOnly { branch } = &repository.access else {
        return Err(b"publish ways requires one create-only branch");
    };
    if repository.save.is_some() || repository.copy || !repository.admit {
        return Err(b"publish ways requires one admitted create-only branch");
    }
    let wire::Start::Commit { commit } = repository.start else { return Err(b"publish ways requires a pinned base") };
    Ok((checkout::git::Commit::new(commit), branch.clone()))
}

fn check_message(request: &checkout::write::Request, limits: &crate::Limits) -> Result<(), &'static [u8]> {
    if skein_lib::len_u64(request.message.len()) > u64::from(limits.checkout.message_bytes) {
        return Err(b"write message exceeds message bound");
    }
    Ok(())
}
