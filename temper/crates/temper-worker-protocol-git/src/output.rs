//! Machine output and failure tails (protocol/git-operations.md, section 1, and protocol/git.md, section 6).
use crate::{Version, invocation};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use temper_worker_domain_checkout::{self as checkout, git};

/// A push's porcelain status for the requested branch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Status {
    FastForward,
    ForcedUpdate,
    NewBranch,
    UpToDate,
    NonFastForward,
    FetchFirst,
    StaleInfo,
    Declined,
    Other,
}

fn split(input: &[u8], delimiter: u8) -> Option<(&[u8], &[u8])> {
    let at = bytes::find(input, &[delimiter])?;
    Some((input.get(..at)?, input.get(at.checked_add(1)?..)?))
}

/// The bytes following the first empty line of a raw commit object.
pub(crate) fn commit_message(stdout: &[u8]) -> Option<&[u8]> {
    if let Some(message) = stdout.strip_prefix(b"\n") {
        return Some(message);
    }
    let separator = bytes::find(stdout, b"\n\n")?;
    stdout.get(separator.checked_add(2)?..)
}

/// The one decimal packs line from bounded count-objects stdout (protocol/git-operations.md, 1.14).
#[must_use]
pub fn packs(stdout: &[u8]) -> Option<u32> {
    let mut found = None;
    let mut start = 0_usize;
    for (end, byte) in stdout.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let line = stdout.get(start..end)?;
        start = end.checked_add(1)?;
        if let Some(value) = line.strip_prefix(b"packs:") {
            if found.is_some() {
                return None;
            }
            let (count, rest) = number(value.strip_prefix(b" ")?)?;
            if !rest.is_empty() {
                return None;
            }
            found = Some(count);
        }
    }
    if start != stdout.len() {
        return None;
    }
    found
}

/// Exactly one complete porcelain fetch line, with valid old and new ids.
#[must_use]
pub fn fetched(stdout: &[u8], reference: &[u8]) -> Option<git::Commit> {
    let line = stdout.strip_suffix(b"\n")?;
    let (flag, rest) = split(line, b' ')?;
    if flag != b" " && flag != b"+" && flag != b"*" && flag != b"=" && !flag.is_empty() {
        return None;
    }
    // A space flag occupies the first byte; splitting there leaves it empty.
    let rest = if flag.is_empty() { rest.strip_prefix(b" ")? } else { rest };
    let (old, rest) = split(rest, b' ')?;
    let (new, target) = split(rest, b' ')?;
    invocation::object(old)?;
    if old.len() != new.len() || target != reference {
        return None;
    }
    invocation::object(new)
}

/// The requested branch's unique status line; other refs do not decide it.
#[must_use]
pub fn status(stdout: &[u8], branch: &[u8]) -> Option<Status> {
    let target = invocation::joined(&[b"refs/heads/", branch]);
    let mut found = None;
    let mut start = 0_usize;
    if !stdout.ends_with(b"\n") {
        return None;
    }
    for (end, byte) in stdout.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let line = stdout.get(start..end)?;
        start = end.checked_add(1)?;
        let Some((flag, rest)) = split(line, b'\t') else {
            continue;
        };
        if flag.len() != 1 {
            return None;
        }
        let (spec, summary) = split(rest, b'\t')?;
        let (from, to) = split(spec, b':')?;
        if to != &*target {
            continue;
        }
        if found.is_some() {
            return None;
        }
        invocation::object(from)?;
        found = Some(match flag {
            b" " if !summary.is_empty() => Status::FastForward,
            b"+" if !summary.is_empty() => Status::ForcedUpdate,
            b"*" if summary == b"[new branch]" => Status::NewBranch,
            b"=" if summary == b"[up to date]" => Status::UpToDate,
            b"!" => match summary {
                b"[rejected] (non-fast-forward)" => Status::NonFastForward,
                b"[rejected] (fetch first)" => Status::FetchFirst,
                b"[rejected] (stale info)" => Status::StaleInfo,
                other if other.starts_with(b"[remote rejected] (") && other.ends_with(b"declined)") => Status::Declined,
                _ => Status::Other,
            },
            _ => Status::Other,
        });
    }
    found
}

/// NUL-terminated paths, admitted before any owned path is allocated.
#[must_use]
pub fn paths(stdout: &[u8], checkout: &checkout::Limits) -> Option<Box<[Box<[u8]>]>> {
    listed_paths(stdout, checkout, false)
}

/// Streaming admission of changed paths. Retains only the first admitted
/// name, excluding Markdown for design delivery; the conflict count does not bound the stream.
#[derive(Debug)]
pub(crate) struct DesignPaths {
    path: crate::capped::Capped,
    first: Option<Box<[u8]>>,
    invalid: bool,
    markdown: bool,
}

impl DesignPaths {
    pub fn new(markdown: bool) -> Self {
        Self { path: crate::capped::Capped::new(0), first: None, invalid: false, markdown }
    }

    pub fn feed(&mut self, bytes: &[u8], path_bytes: u32) {
        for byte in bytes {
            if *byte == 0 {
                let path = core::mem::replace(&mut self.path, crate::capped::Capped::new(path_bytes)).finish();
                if path.is_empty() {
                    self.invalid = true;
                } else if (self.markdown || !path.ends_with(b".md")) && self.first.is_none() {
                    self.first = Some(path);
                }
            } else {
                if self.path.as_bytes().is_empty() {
                    self.path = crate::capped::Capped::new(path_bytes);
                }
                if self.path.write(&[*byte]).is_err() {
                    self.invalid = true;
                }
            }
        }
    }

    pub fn finish(&self) -> Option<Box<[Box<[u8]>]>> {
        if self.invalid || !self.path.as_bytes().is_empty() {
            return None;
        }
        Some(match &self.first {
            Some(path) => Box::new([path.clone()]),
            None => Box::new([]),
        })
    }
}

/// The complete changed-path stream, retaining only the first admitted path.
pub(crate) fn design_paths(stdout: &[u8], checkout: &checkout::Limits, markdown: bool) -> Option<Box<[Box<[u8]>]>> {
    let mut paths = DesignPaths::new(markdown);
    paths.feed(stdout, checkout.path_bytes);
    paths.finish()
}

/// The first checkout-bounded paths, dropping a last incomplete path (protocol/git-operations.md, 1.6).
#[must_use]
pub(crate) fn conflict_paths(stdout: &[u8], checkout: &checkout::Limits) -> Option<Box<[Box<[u8]>]>> {
    listed_paths(stdout, checkout, true)
}

/// The page's literal paths on update-index's stdin.
#[must_use]
pub fn path_input(files: &[Box<[u8]>]) -> Box<[u8]> {
    let mut parts = List::uncapped();
    for file in files {
        parts.push(file.as_ref()).expect("page paths");
        parts.push(b"\0".as_slice()).expect("page delimiters");
    }
    invocation::joined(&parts.into_boxed())
}

fn listed_paths(stdout: &[u8], checkout: &checkout::Limits, prefix: bool) -> Option<Box<[Box<[u8]>]>> {
    let mut count = 0_u32;
    let mut start = 0_usize;
    for (end, byte) in stdout.iter().enumerate() {
        if prefix && count == checkout.conflicts {
            break;
        }
        if *byte != 0 {
            continue;
        }
        let length = u32::try_from(end.checked_sub(start)?).ok()?;
        if length == 0 || length > checkout.path_bytes {
            return None;
        }
        count = count.checked_add(1)?;
        if count > checkout.conflicts {
            return None;
        }
        start = end.checked_add(1)?;
    }
    if !prefix && start != stdout.len() {
        return None;
    }
    let kept = stdout.get(..start)?;
    let mut out = List::with_capacity(count);
    start = 0;
    for (end, byte) in kept.iter().enumerate() {
        if *byte == 0 {
            out.push(Box::from(stdout.get(start..end)?)).expect("validated path count");
            start = end.checked_add(1)?;
        }
    }
    Some(out.into_boxed())
}

fn number(input: &[u8]) -> Option<(u32, &[u8])> {
    let mut value = 0_u32;
    let mut end = 0_usize;
    for byte in input {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value.checked_mul(10)?.checked_add(u32::from(byte.checked_sub(b'0')?))?;
        end = end.checked_add(1)?;
    }
    if end == 0 {
        return None;
    }
    Some((value, input.get(end..)?))
}
/// Version numbers from a complete git-version line, vendor suffix allowed.
#[must_use]
pub fn version(stdout: &[u8]) -> Option<Version> {
    let line = stdout.strip_prefix(b"git version ")?.strip_suffix(b"\n")?;
    let (major, rest) = number(line)?;
    let (minor, rest) = number(rest.strip_prefix(b".")?)?;
    let (patch, suffix) = number(rest.strip_prefix(b".")?)?;
    if bytes::find(suffix, b"\n").is_some() {
        return None;
    }
    if !suffix.is_empty() && !suffix.starts_with(b".") && !suffix.starts_with(b"-") && !suffix.starts_with(b" ") {
        return None;
    }
    Some(Version { major, minor, patch })
}

/// Last matching fatal/error line wins; local failures always are Broken.
#[must_use]
pub fn classify(tail: &[u8], kind: git::Kind) -> git::Fault {
    classify_failure(tail, 0, kind).err().unwrap_or(git::Fault::Broken)
}

pub(crate) fn counts_failure(tail: &[u8], cut: u64) -> Result<(), git::Fault> {
    classify_failure(tail, cut, git::Kind::Counts)
}

fn classify_failure(tail: &[u8], cut: u64, kind: git::Kind) -> Result<(), git::Fault> {
    match kind {
        git::Kind::Reds
        | git::Kind::Reset
        | git::Kind::Pack
        | git::Kind::Point
        | git::Kind::Clone
        | git::Kind::Look
        | git::Kind::DiffPaths
        | git::Kind::Message
        | git::Kind::Brings
        | git::Kind::IsAncestor
        | git::Kind::Keep
        | git::Kind::Make
        | git::Kind::Commit
        | git::Kind::FinishHook => {
            return Err(git::Fault::Broken);
        }
        git::Kind::Store
        | git::Kind::Fetch
        | git::Kind::Counts
        | git::Kind::Create
        | git::Kind::Push
        | git::Kind::CheckOut
        | git::Kind::Contents
        | git::Kind::Merge
        | git::Kind::Replay => {}
    }
    let mut end = tail.len();
    for (at, byte) in tail.iter().enumerate().rev() {
        if *byte == b'\n' {
            let start = at.checked_add(1).expect("index within tail");
            if let Some(fault) = line_fault(tail.get(start..end).expect("line within tail"), kind, true) {
                return fault;
            }
            end = at;
        }
    }
    line_fault(tail.get(..end).expect("first line within tail"), kind, cut == 0).unwrap_or(Err(git::Fault::Broken))
}
fn line_fault(line: &[u8], kind: git::Kind, whole: bool) -> Option<Result<(), git::Fault>> {
    if whole && kind == git::Kind::Counts && line == b"fatal: couldn't find remote ref refs/temper/counts" {
        return Some(Ok(()));
    }
    if line.starts_with(b"fatal: repository '") && line.ends_with(b"' not found") {
        return Some(Err(git::Fault::Missing { missing: git::Missing::Repository }));
    }
    if kind == git::Kind::Fetch || kind == git::Kind::Counts {
        if line.starts_with(b"fatal: couldn't find remote ref ") {
            return Some(Err(git::Fault::Missing { missing: git::Missing::Branch }));
        }
        if line.starts_with(b"fatal: remote error: upload-pack: not our ref ") {
            return Some(Err(git::Fault::Missing { missing: git::Missing::Commit }));
        }
    }
    if line.starts_with(b"fatal: could not read Username for ")
        || line.starts_with(b"fatal: Authentication failed for ")
    {
        return Some(Err(git::Fault::Refused));
    }
    if let Some(rest) = line.strip_prefix(b"fatal: unable to access '")
        && let Some(at) = bytes::find(rest, b"': ")
    {
        let reason = rest.get(at.checked_add(3)?..)?;
        return Some(Err(match reason {
            b"The requested URL returned error: 401" | b"The requested URL returned error: 403" => git::Fault::Refused,
            b"The requested URL returned error: 404" => git::Fault::Missing { missing: git::Missing::Repository },
            _ => git::Fault::Unreachable,
        }));
    }
    if line.starts_with(b"fatal: the remote end hung up unexpectedly")
        || line.starts_with(b"fatal: early EOF")
        || line.starts_with(b"error: RPC failed")
    {
        return Some(Err(git::Fault::Unreachable));
    }
    None
}

/// A bounded streaming check for conflict marker lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Markers {
    head: [u8; 8],
    seen: u32,
    last: u8,
    found: bool,
}
impl Markers {
    /// Before the first read.
    pub const START: Markers = Markers { head: [0; 8], seen: 0, last: 0, found: false };
    /// Feed any-sized read, preserving a line across reads.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                self.end_line();
            } else {
                if let Some(slot) = self.head.get_mut(usize::try_from(self.seen).unwrap_or(usize::MAX)) {
                    *slot = byte;
                }
                self.seen = self.seen.saturating_add(1);
                self.last = byte;
            }
        }
    }
    /// Finish also checks the last line without a newline.
    #[must_use]
    pub fn finish(mut self) -> bool {
        if self.seen > 0 {
            self.end_line();
        }
        self.found
    }
    fn end_line(&mut self) {
        let length = if self.last == b'\r' { self.seen.saturating_sub(1) } else { self.seen };
        let kept = self.head.get(..usize::try_from(length.min(8)).expect("eight fits")).expect("within head");
        self.found = self.found
            || kept.starts_with(b"<<<<<<< ")
            || kept.starts_with(b">>>>>>> ")
            || (length == 7 && kept == b"=======");
        self.seen = 0;
        self.last = 0;
    }
}
