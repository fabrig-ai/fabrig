//! Combining a member onto a prefix (temper/docs/design/domain/landing-prepare.md, 1.2).
use crate::{
    CandidateMember,
    git::{Commit, Op, Place},
};
use alloc::boxed::Box;

/// The clean merge is already in the checkout. Both job kinds use these
/// steps to pick its parents and message.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Step {
    Brings,
    Message,
    Commit { squash: bool },
}

#[must_use]
pub const fn after_merge(member: &CandidateMember, upstream: Option<Commit>) -> Step {
    if member.squash && upstream.is_some() { Step::Brings } else { after_brings(member, false) }
}

#[must_use]
pub const fn after_brings(member: &CandidateMember, brings: bool) -> Step {
    let squash = member.squash && !brings;
    if squash && member.head_trailers { Step::Message } else { Step::Commit { squash } }
}

#[must_use]
pub fn op(
    step: Step,
    (at, identity): (Place, u32),
    member: &CandidateMember,
    (base, parent, upstream): (Commit, Commit, Option<Commit>),
    message: Option<&[u8]>,
    staged: bool,
) -> Op {
    match step {
        Step::Brings => Op::Brings { at, head: member.head, base, upstream: upstream.expect("upstream contribution") },
        Step::Message => Op::Message { at, commit: member.head },
        Step::Commit { squash } => Op::Commit {
            at,
            parent,
            merging: if squash { None } else { Some(member.head) },
            always: true,
            title: if squash { message.unwrap_or(&member.squash_message).into() } else { member.message.clone() },
            body: Box::new([]),
            identity,
            snapshot: None,
            staged,
        },
    }
}

#[must_use]
pub fn message(member: &CandidateMember, head_message: &[u8]) -> Box<[u8]> {
    temper_protocol_member_message::with_head_trailers(&member.squash_message, head_message)
}
