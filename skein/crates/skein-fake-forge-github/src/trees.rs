//! One GitHub tree document over the shared domain's paged tree reads (skein/docs/design/forge/github-operations.md, 1.5).
use crate::{
    answers::{self, Body},
    reads,
    service::{Limits, Outcome, PendingKind},
};
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, api as a};
use skein_forge::api;
use skein_lib::{List, ReplyTo};

#[derive(Debug)]
pub(crate) struct Pending {
    repository: Box<[u8]>,
    object: a::TreeOf,
    user: u64,
    page: u32,
    limit: u32,
    page_size: usize,
    entries: List<api::TreeEntry>,
}

pub(crate) fn start(repository: Box<[u8]>, object: api::Commit, cut: u32, user: u64, reply_to: ReplyTo) -> Outcome {
    let object = match reads::count(&object) {
        Some(commit) => a::TreeOf::Commit(commit),
        None => {
            let mut id = [0; 20];
            for (byte, value) in id.iter_mut().zip(object) {
                *byte = value;
            }
            a::TreeOf::Tree(id)
        }
    };
    call(
        Pending {
            repository,
            object,
            user,
            page: 1,
            limit: cut.saturating_add(1),
            page_size: 0,
            entries: List::with_capacity(cut),
        },
        reply_to,
    )
}

fn call(pending: Pending, reply_to: ReplyTo) -> Outcome {
    let event = fake::Event::Call {
        reply_to,
        user: pending.user,
        repository: pending.repository.clone(),
        op: a::Op::Read(a::Read::GitTree { object: pending.object, page: pending.page, limit: pending.limit }),
    };
    Outcome::Call(crate::service::Pending { rate: None, kind: PendingKind::Tree(pending) }, event)
}

pub(crate) fn finish(
    mut pending: Pending,
    result: Result<a::Answer, a::Error>,
    reply_to: ReplyTo,
    limits: &Limits,
) -> Outcome {
    let answer = match result {
        Ok(answer) => answer,
        Err(error) => return Outcome::Reply(reads::refused(error, limits)),
    };
    let a::Answer::GitTree { entries, truncated } = answer else { return Outcome::Reply(answers::failed()) };
    let count = entries.len();
    for entry in entries {
        if pending.entries.room() == 0 {
            return render(&pending, true, limits);
        }
        pending.entries.push(convert(entry)).expect("cut checked");
    }
    // Domain truncation means there was more than one page, even on a short
    // last page. Learn its effective page size from the full first page.
    if pending.page == 1 {
        pending.page_size = count;
    }
    if !truncated || count < pending.page_size {
        return render(&pending, false, limits);
    }
    let Some(page) = pending.page.checked_add(1) else { return Outcome::Reply(answers::failed()) };
    pending.page = page;
    call(pending, reply_to)
}

fn render(pending: &Pending, truncated: bool, limits: &Limits) -> Outcome {
    Outcome::Reply(answers::response(200, &Body::Tree(pending.entries.as_slice(), truncated), limits))
}

fn convert(entry: a::TreeEntry) -> api::TreeEntry {
    let mut object = [0; 32];
    for (byte, value) in object.iter_mut().zip(entry.object) {
        *byte = value;
    }
    let kind = match entry.kind {
        a::TreeEntryKind::Blob => api::TreeEntryKind::Blob,
        a::TreeEntryKind::Tree => api::TreeEntryKind::Tree,
    };
    api::TreeEntry { name: entry.name, mode: entry.mode, kind, object }
}
