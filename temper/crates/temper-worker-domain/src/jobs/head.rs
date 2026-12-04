//! The head job's request and checkout (temper/docs/design/domain/worker/jobs.md, 2).
use alloc::boxed::Box;
use skein_json::{Document, Kind};
use skein_lib::{Decimal, bytes::concat};

use crate::{checkout, wire};

#[derive(Debug)]
pub(super) struct Request {
    pub(super) source: checkout::git::Commit,
    pub(super) base: checkout::git::Commit,
    pub(super) title: Box<[u8]>,
}

pub(super) fn decode(bytes: &[u8]) -> Option<Request> {
    let document = skein_json::parse(
        bytes,
        &skein_json::tokenizer::Limits { depth: 1, string: 64, number: 20, chunk: 64, length: 4096 },
        &skein_json::document::Limits { tokens: 10, text: 256 },
    )
    .ok()?;
    // Four distinct scalar members, with nothing else in the object.
    if document.len() != 10 || field(&document, b"version", Kind::Number)? != b"1" {
        return None;
    }
    let mut goal = 0_u64;
    for digit in field(&document, b"goal", Kind::Number)? {
        if !digit.is_ascii_digit() {
            return None;
        }
        goal = goal.checked_mul(10)?.checked_add(u64::from(digit.checked_sub(b'0')?))?;
    }
    let source = field(&document, b"source", Kind::String)?;
    let base = field(&document, b"base", Kind::String)?;
    Some(Request {
        source: commit(source)?,
        base: commit(base)?,
        title: concat(&[b"Prepare goal ", Decimal::of(goal).as_bytes(), b"'s landing at ", source.get(..12)?]),
    })
}

fn field<'a>(document: &'a Document, name: &[u8], kind: Kind) -> Option<&'a [u8]> {
    let token = document.token(document.member(0, name)?)?;
    if token.kind == kind { document.text(token) } else { None }
}

fn commit(bytes: &[u8]) -> Option<checkout::git::Commit> {
    for byte in bytes {
        if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
            return None;
        }
    }
    super::commit(bytes)
}

pub(super) fn check(items: &wire::Workspace, request: &Request, limits: &crate::Limits) -> Result<(), &'static [u8]> {
    let [repository] = items.repositories.as_ref() else { return Err(b"head repository count") };
    let (push, expected) = match &repository.access {
        wire::Access::Writable { push, expected, .. } => (push, expected),
        wire::Access::ReadOnly | wire::Access::Prefixes { .. } | wire::Access::CreateOnly { .. } => {
            return Err(b"head repository must be writable");
        }
    };
    let Some(expected) = expected else { return Err(b"head expected tip is missing") };
    let starts = match &repository.start {
        wire::Start::Commit { commit } => commit == expected,
        wire::Start::Branch { branch } => branch == push,
        wire::Start::Base { .. }
        | wire::Start::Replay { .. }
        | wire::Start::Saved { .. }
        | wire::Start::Merge { .. }
        | wire::Start::Merged { .. } => false,
    };
    if !starts {
        return Err(b"head start does not match lease");
    }
    if skein_lib::len_u64(request.title.len()) > u64::from(limits.checkout.message_bytes) {
        return Err(b"head title exceeds message bound");
    }
    Ok(())
}
