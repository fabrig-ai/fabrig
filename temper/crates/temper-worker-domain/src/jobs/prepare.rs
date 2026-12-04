//! Temper's own request and bounded result (temper/docs/design/protocol/tooling.md, 4;
//! temper/docs/design/domain/worker/jobs.md).
use super::commit;
use crate::{checkout, wire};
use alloc::boxed::Box;
use skein_json::{
    Document, Kind,
    writer::{Encoder, Limits},
};

#[derive(Debug)]
pub(super) struct Request {
    pub(super) repository: Box<[u8]>,
    base: checkout::git::Commit,
    from: checkout::git::Commit,
    upstream: Option<checkout::git::Commit>,
    hooks: bool,
    members: Box<[Member]>,
}
#[derive(Debug)]
struct Member {
    number: u64,
    head: checkout::git::Commit,
    prefix: Option<Box<[u8]>>,
    message: Box<[u8]>,
    squash_message: Box<[u8]>,
    squash: bool,
    head_trailers: bool,
}

pub(super) fn decode(bytes: &[u8]) -> Option<Request> {
    let d = skein_json::parse(
        bytes,
        &skein_json::tokenizer::Limits { depth: 8, string: 16_384, number: 20, chunk: 256, length: 16_384 },
        &skein_json::document::Limits { tokens: 16_384, text: 16_384 },
    )
    .ok()?;
    if text(&d, field(&d, 0, b"version")?, Kind::Number)? != b"1" {
        return None;
    }
    let train_squash = squash(string(&d, 0, b"combine")?)?;
    let hooks = flag(&d, 0, b"hooks")?;
    let at = field(&d, 0, b"members")?;
    if d.token(at)?.kind != Kind::ArrayStart {
        return None;
    }
    let mut cursor = at.checked_add(1)?;
    let mut members = skein_lib::List::uncapped();
    for _ in 0..d.len() {
        if d.token(cursor)?.kind == Kind::ArrayEnd {
            break;
        }
        let number = text(&d, field(&d, cursor, b"number")?, Kind::Number)?;
        let mut member_number = 0_u64;
        for byte in number {
            if !byte.is_ascii_digit() {
                return None;
            }
            member_number = member_number.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
        }
        if string(&d, cursor, b"branch")?.is_empty() || member_number == 0 {
            return None;
        }
        let message = string(&d, cursor, b"message")?;
        let squash_message = string(&d, cursor, b"squash")?;
        if message.is_empty() || squash_message.is_empty() || message.contains(&0) || squash_message.contains(&0) {
            return None;
        }
        let prefix = match optional_field(&d, cursor, b"prefix").ok()? {
            Some(at) => Some(text(&d, at, Kind::String)?.into()),
            None => None,
        };
        let member_squash = match optional_field(&d, cursor, b"combine").ok()? {
            Some(at) => squash(text(&d, at, Kind::String)?)?,
            None => train_squash,
        };
        let head_trailers = flag(&d, cursor, b"head_trailers")?;
        members
            .push(Member {
                number: member_number,
                head: commit(string(&d, cursor, b"head")?)?,
                prefix,
                message: message.into(),
                squash_message: squash_message.into(),
                squash: member_squash,
                head_trailers,
            })
            .ok()?;
        cursor = skip(&d, cursor)?;
    }
    if members.is_empty() || d.token(cursor)?.kind != Kind::ArrayEnd {
        return None;
    }
    // This built kind has no project tooling, upstream repositories or keys.
    for name in [b"upstreams".as_slice(), b"gates".as_slice()] {
        let at = field(&d, 0, name)?;
        if d.token(at)?.kind != Kind::ArrayStart || d.token(at.checked_add(1)?)?.kind != Kind::ArrayEnd {
            return None;
        }
    }
    let upstream = match optional_field(&d, 0, b"train_upstream").ok()? {
        Some(at) => Some(commit(text(&d, at, Kind::String)?)?),
        None => None,
    };
    let base = commit(string(&d, 0, b"main")?)?;
    let from = match optional_field(&d, 0, b"from").ok()? {
        Some(at) => commit(text(&d, at, Kind::String)?)?,
        None => base,
    };
    Some(Request {
        repository: string(&d, 0, b"repository")?.into(),
        base,
        from,
        upstream,
        hooks,
        members: members.into_boxed(),
    })
}

fn flag(d: &Document, object: u32, key: &[u8]) -> Option<bool> {
    let Some(at) = optional_field(d, object, key).ok()? else { return Some(false) };
    match d.token(at)?.kind {
        Kind::True => Some(true),
        Kind::False => Some(false),
        Kind::ObjectStart
        | Kind::ObjectEnd
        | Kind::ArrayStart
        | Kind::ArrayEnd
        | Kind::Key
        | Kind::String
        | Kind::Number
        | Kind::Null
        | Kind::Long => None,
    }
}

fn squash(combine: &[u8]) -> Option<bool> {
    match combine {
        b"merge" => Some(false),
        b"squash" => Some(true),
        _ => None,
    }
}

fn text(d: &Document, at: u32, kind: Kind) -> Option<&[u8]> {
    let token = d.token(at)?;
    if token.kind == kind { d.text(token) } else { None }
}
fn string<'a>(d: &'a Document, at: u32, key: &[u8]) -> Option<&'a [u8]> {
    text(d, field(d, at, key)?, Kind::String)
}
fn field(d: &Document, at: u32, key: &[u8]) -> Option<u32> {
    optional_field(d, at, key).ok()?
}
fn optional_field(d: &Document, at: u32, key: &[u8]) -> Result<Option<u32>, ()> {
    if d.token(at).ok_or(())?.kind != Kind::ObjectStart {
        return Err(());
    }
    let mut cursor = at.checked_add(1).ok_or(())?;
    let mut found = None;
    while d.token(cursor).ok_or(())?.kind != Kind::ObjectEnd {
        let name = text(d, cursor, Kind::Key).ok_or(())?;
        cursor = cursor.checked_add(1).ok_or(())?;
        if name == key {
            if found.is_some() {
                return Err(());
            }
            found = Some(cursor);
        }
        cursor = skip(d, cursor).ok_or(())?;
    }
    Ok(found)
}
fn skip(d: &Document, at: u32) -> Option<u32> {
    let mut depth = 0_u32;
    let mut cursor = at;
    loop {
        match d.token(cursor)?.kind {
            Kind::ObjectStart | Kind::ArrayStart => depth = depth.checked_add(1)?,
            Kind::ObjectEnd | Kind::ArrayEnd => depth = depth.checked_sub(1)?,
            Kind::Key | Kind::String | Kind::Number | Kind::True | Kind::False | Kind::Null | Kind::Long => {}
        }
        cursor = cursor.checked_add(1)?;
        if depth == 0 {
            return Some(cursor);
        }
    }
}
pub(super) fn check(request: &Request, items: &wire::Workspace, limits: &crate::Limits) -> bool {
    let bound = u64::from(limits.checkout.message_bytes);
    if limits.checkout.conflicts == 0 || limits.checkout.path_bytes == 0 {
        return false;
    }
    for member in &request.members {
        if skein_lib::len_u64(member.message.len()) > bound || skein_lib::len_u64(member.squash_message.len()) > bound {
            return false;
        }
    }
    let [repository] = items.repositories.as_ref() else { return false };
    let starts = match repository.start {
        wire::Start::Commit { commit } => commit == request.from.raw(),
        wire::Start::Base { .. }
        | wire::Start::Branch { .. }
        | wire::Start::Replay { .. }
        | wire::Start::Saved { .. }
        | wire::Start::Merge { .. }
        | wire::Start::Merged { .. } => false,
    };
    let access = match &repository.access {
        wire::Access::Prefixes { branches } => {
            if branches.len() != request.members.len() {
                return false;
            }
            for (branch, member) in branches.iter().zip(request.members.iter()) {
                if member.prefix.as_deref() != Some(branch) {
                    return false;
                }
            }
            true
        }
        wire::Access::Writable { push, expected: None, landing: None, .. } => {
            let [member] = request.members.as_ref() else { return false };
            match &member.prefix {
                Some(prefix) => prefix == push,
                None => true,
            }
        }
        wire::Access::Writable { .. } | wire::Access::ReadOnly | wire::Access::CreateOnly { .. } => false,
    };
    repository.name == request.repository && starts && access
}
pub(super) fn start(request: &Request, deadline: skein_lib::Time, ceiling: u32) -> checkout::Start {
    let mut members = skein_lib::List::uncapped();
    for member in &request.members {
        members
            .push(checkout::CandidateMember {
                number: member.number,
                head: member.head,
                message: member.message.clone(),
                squash_message: member.squash_message.clone(),
                squash: member.squash,
                head_trailers: member.head_trailers,
            })
            .expect("admitted members");
    }
    checkout::Start::Prepare {
        request: Box::new(checkout::CandidateSpec {
            base: request.base,
            from: request.from,
            upstream: request.upstream,
            hooks: if request.hooks { Some(checkout::CandidateHooks { deadline, ceiling }) } else { None },
            members: members.into_boxed(),
        }),
    }
}

pub(super) fn result(outcome: &checkout::Candidate, most: u32) -> Option<(Box<[u8]>, u8)> {
    let limits = Limits { depth: 5, length: most };
    let mut kept = 0;
    let mut combined = false;
    let mut conflicts = false;
    for member in &outcome.members {
        match member {
            checkout::Combination::Combined { settled, .. } => {
                combined = true;
                if let Some(conflict) = settled {
                    kept = kept.max(conflict.files.len());
                }
            }
            checkout::Combination::Conflict { conflict, .. } => {
                conflicts = true;
                kept = kept.max(conflict.files.len());
            }
        }
    }
    // A common per-list ceiling cuts every long list, retaining their order.
    loop {
        let mut measure = Encoder::measure(&limits);
        encode(&mut measure, outcome, combined, conflicts, kept);
        if let Ok(length) = measure.measured() {
            let mut writer = Encoder::write(length, &limits);
            encode(&mut writer, outcome, combined, conflicts, kept);
            return Some((writer.finish(), if combined { 0 } else { 3 }));
        }
        kept = kept.checked_sub(1)?;
    }
}
fn encode(json: &mut Encoder, outcome: &checkout::Candidate, combined: bool, conflicts: bool, kept: usize) {
    json.object_start();
    if combined {
        json.key(b"combined");
        json.array_start();
        for member in &outcome.members {
            match member {
                checkout::Combination::Combined { member, squash, settled, .. } => {
                    json.object_start();
                    json.key(b"member");
                    json.unsigned(*member);
                    json.key(b"by");
                    json.string(if *squash { b"squash" } else { b"merge" });
                    if let Some(conflict) = settled {
                        json.key(b"settled");
                        json.object_start();
                        encode_conflict(json, conflict, kept, true);
                        json.object_end();
                    }
                    json.object_end();
                }
                checkout::Combination::Conflict { .. } => {}
            }
        }
        json.array_end();
    }
    if conflicts {
        json.key(b"conflicts");
        json.array_start();
        for member in &outcome.members {
            match member {
                checkout::Combination::Conflict { member, conflict, left } => {
                    json.object_start();
                    json.key(b"member");
                    json.unsigned(*member);
                    encode_conflict(json, conflict, kept, false);
                    if let Some(left) = left {
                        json.key(b"left");
                        json.string(left_word(*left));
                    }
                    json.object_end();
                }
                checkout::Combination::Combined { .. } => {}
            }
        }
        json.array_end();
    }
    json.object_end();
}

fn encode_conflict(json: &mut Encoder, conflict: &checkout::MemberConflict, kept: usize, counted: bool) {
    json.key(b"with");
    json.string(if conflict.branch { b"branch" } else { b"member" });
    if counted {
        json.key(b"count");
        json.unsigned(conflict.count);
    }
    json.key(b"files");
    json.array_start();
    for file in conflict.files.iter().take(kept) {
        json.string(file);
    }
    json.array_end();
    json.key(b"cut");
    json.boolean(conflict.cut || kept < conflict.files.len());
}

const fn left_word(left: checkout::Left) -> &'static [u8] {
    match left {
        checkout::Left::Left => b"left",
        checkout::Left::None => b"none",
        checkout::Left::Failed => b"failed",
        checkout::Left::Time => b"time",
        checkout::Left::Deadline => b"deadline",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepare_bounds_both_path_samples_without_changing_settlement_count() {
        const BOUND: u32 = 4_096;
        const PATHS: u32 = 200;
        const PATH: &[u8] = b"a-very-long-conflicting-path-in-the-round";
        let mut files = skein_lib::List::with_capacity(PATHS);
        for _ in 0..PATHS {
            files.push(Box::from(PATH)).expect("fixture list");
        }
        let conflict =
            checkout::MemberConflict { branch: true, count: u64::from(PATHS), files: files.into_boxed(), cut: false };
        let (bytes, code) = result(
            &checkout::Candidate {
                members: Box::new([
                    checkout::Combination::Combined {
                        member: 1,
                        squash: false,
                        commit: checkout::git::Commit::new([0; 32]),
                        settled: Some(conflict.clone()),
                    },
                    checkout::Combination::Conflict { member: 2, conflict, left: Some(checkout::Left::Left) },
                ]),
            },
            BOUND,
        )
        .expect("bounded result with both rows");
        assert_eq!(code, 0);
        assert!(bytes.len() <= skein_lib::usize_of(BOUND));
        assert_eq!(skein_lib::bytes::count(&bytes, b"\"cut\":true", 3), 2);
        assert_eq!(skein_lib::bytes::count(&bytes, b"\"count\":200", 2), 1);
        let kept = skein_lib::bytes::count(&bytes, PATH, 2 * PATHS);
        assert!(kept > 0 && kept < 2 * PATHS);
    }

    #[test]
    fn conflict_results_keep_a_prefix_within_the_bound_and_preserve_git_truncation() {
        let files = Box::new([
            Box::from(&b"aaaaaaaaaaaaaaaaaaaa"[..]),
            Box::from(&b"bbbbbbbbbbbbbbbbbbbb"[..]),
            Box::from(&b"cccccccccccccccccccc"[..]),
        ]);
        let (bytes, code) = result(
            &checkout::Candidate {
                members: Box::new([checkout::Combination::Conflict {
                    member: 12,
                    conflict: checkout::MemberConflict { branch: true, count: 3, files, cut: false },
                    left: None,
                }]),
            },
            100,
        )
        .expect("bounded prefix");
        assert_eq!(code, 3);
        assert_eq!(
            bytes.as_ref(),
            br#"{"conflicts":[{"member":12,"with":"branch","files":["aaaaaaaaaaaaaaaaaaaa"],"cut":true}]}"#
        );
        let (bytes, code) = result(
            &checkout::Candidate {
                members: Box::new([checkout::Combination::Conflict {
                    member: 12,
                    conflict: checkout::MemberConflict {
                        branch: true,
                        count: 2,
                        files: Box::new([Box::from(&b"code"[..])]),
                        cut: true,
                    },
                    left: None,
                }]),
            },
            4096,
        )
        .expect("git prefix");
        assert_eq!(code, 3);
        assert_eq!(bytes.as_ref(), br#"{"conflicts":[{"member":12,"with":"branch","files":["code"],"cut":true}]}"#);
        let mut members = skein_lib::List::uncapped();
        for member in 1..=5 {
            let mut files = skein_lib::List::uncapped();
            for _ in 0_u32..200 {
                files.push(Box::from(b"a-conflicting-path-long-enough-to-cut".as_slice())).expect("fixture");
            }
            members
                .push(checkout::Combination::Conflict {
                    member,
                    conflict: checkout::MemberConflict {
                        branch: member != 2,
                        count: 200,
                        files: files.into_boxed(),
                        cut: false,
                    },
                    left: None,
                })
                .expect("fixture");
        }
        let (bytes, code) =
            result(&checkout::Candidate { members: members.into_boxed() }, 4096).expect("all lists cut");
        assert_eq!(code, 3);
        assert!(bytes.len() <= 4096);
        assert_eq!(skein_lib::bytes::count(&bytes, b"\"cut\":true", 1000), 5);
        let kept = skein_lib::bytes::count(&bytes, b"a-conflicting-path-long-enough-to-cut", 1000);
        assert!(kept > 0 && kept < 1000);
        let combined = checkout::Candidate {
            members: Box::new([checkout::Combination::Combined {
                member: 1,
                commit: checkout::git::Commit::new([0; 32]),
                squash: false,
                settled: None,
            }]),
        };
        assert_eq!(result(&combined, 4096).expect("combined").1, 0);
    }
}
