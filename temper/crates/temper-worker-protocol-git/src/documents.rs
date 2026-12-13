//! Bare-store git sequences for workspace documents (temper/docs/design/domain/documents/README.md, 3–4).
use alloc::boxed::Box;
use skein_lib::{Buffer, List, Token, bytes::find, usize_of};
use temper_worker_domain_checkout::{
    documents::{File, Operation},
    git, goal_plan,
};

use crate::{
    invocation::{self, Command, words},
    output::{self, Status},
    sequence::{self, Next},
};

const TREE_OUTPUT: u32 = 16_384;
const BLOB_OUTPUT: u32 = 270_336; // 262,144 content bytes plus at most 32 batch headers.

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Fetch { workspace: Token, remote: Box<[u8]>, reference: Box<[u8]> },
    Ancestor { start: git::Commit, tip: git::Commit },
    List { start: git::Commit },
    Blobs { entries: Box<[Entry]> },
    Hash { index: usize, tree: Box<[u8]> },
    Tree { input: Box<[u8]> },
    Commit { tree: git::Commit, parent: Option<git::Commit> },
    Push { reference: Box<[u8]>, remote: Box<[u8]>, commit: git::Commit, expected: Option<git::Commit> },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    name: Box<[u8]>,
    id: Box<[u8]>,
    size: u32,
}

pub(crate) fn first(at: &temper_worker_domain_checkout::documents::Place, operation: &Operation) -> Next {
    let step = match operation {
        Operation::Prepare { remote, reference, .. } | Operation::Tip { remote, reference, .. } => {
            Step::Fetch { workspace: at.workspace, remote: remote.clone(), reference: reference.clone() }
        }
        Operation::Empty => return Next::WriteDocuments { files: Box::new([]) },
        Operation::Scan => return Next::ReadDocuments,
        Operation::Commit { files, .. } => {
            if files.is_empty() {
                Step::Tree { input: Box::new([]) }
            } else {
                Step::Hash { index: 0, tree: Box::new([]) }
            }
        }
        Operation::Push { reference, remote, commit, expected, .. } => {
            Step::Push { reference: reference.clone(), remote: remote.clone(), commit: *commit, expected: *expected }
        }
    };
    run(step)
}

pub(crate) fn after(op: &git::Op, step: &Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let git::Op::Documents { operation, .. } = op else { unreachable!("documents invocation") };
    match step {
        Step::Fetch { workspace, .. } if code == 0 => {
            if let Some(tip) = output::fetched(stdout, &reference_at(*workspace)) {
                return match operation.as_ref() {
                    Operation::Prepare { start, .. } if *start == tip => run(Step::List { start: *start }),
                    Operation::Prepare { start, .. } => run(Step::Ancestor { start: *start, tip }),
                    Operation::Tip { .. } => Next::End(git::Done::Fetched { commit: tip }),
                    Operation::Scan | Operation::Empty | Operation::Commit { .. } | Operation::Push { .. } => {
                        unreachable!("a documents fetch verifies or prepares")
                    }
                };
            }
        }
        Step::Fetch { .. } => return sequence::failed(output::classify(tail, git::Kind::Fetch), tail, cut),
        Step::Ancestor { start, .. } if code == 0 => return run(Step::List { start: *start }),
        Step::Ancestor { .. } if code == 1 || code == 128 => {
            return sequence::failed(git::Fault::Missing { missing: git::Missing::Commit }, tail, cut);
        }
        Step::List { .. } if code == 0 => {
            if let Some(entries) = entries(stdout) {
                return if entries.is_empty() {
                    Next::WriteDocuments { files: Box::new([]) }
                } else {
                    run(Step::Blobs { entries })
                };
            }
        }
        Step::Blobs { entries } if code == 0 => {
            if let Some(files) = blobs(entries, stdout) {
                return Next::WriteDocuments { files };
            }
        }
        Step::Hash { index, tree } if code == 0 => {
            let Operation::Commit { files, .. } = operation.as_ref() else { unreachable!("documents commit") };
            if let Some(id) = stdout.strip_suffix(b"\n")
                && invocation::object(id).is_some()
            {
                let file = files.get(*index).expect("one hash per document");
                let input = invocation::joined(&[tree, b"100644 blob ", id, b"\t", &file.name, b"\0"]);
                let next = index.checked_add(1).expect("bounded documents count");
                return if next == files.len() {
                    run(Step::Tree { input })
                } else {
                    run(Step::Hash { index: next, tree: input })
                };
            }
        }
        Step::Tree { .. } if code == 0 => {
            let Operation::Commit { parent, .. } = operation.as_ref() else { unreachable!("documents commit") };
            if let Some(tree) = id(stdout) {
                return run(Step::Commit { tree, parent: *parent });
            }
        }
        Step::Commit { .. } if code == 0 => {
            if let Some(commit) = id(stdout) {
                return Next::End(git::Done::Committed { commit });
            }
        }
        Step::Push { reference, expected, .. } => {
            let kind = match output::reference_status(stdout, reference) {
                Some(status) => {
                    if let Some(next) = sequence::remote_rejected(status, stdout, tail, cut) {
                        return next;
                    }
                    Some(status.kind)
                }
                None => None,
            };
            return match kind {
                Some(Status::NewBranch) if code == 0 && expected.is_none() => Next::End(git::Done::Succeeded),
                Some(Status::FastForward) if code == 0 && expected.is_some() => Next::End(git::Done::Succeeded),
                // Git doesn't check a lease when the advertised head already equals the source.
                Some(Status::UpToDate | Status::StaleInfo | Status::FetchFirst | Status::NonFastForward) => {
                    Next::End(git::Done::Rejected)
                }
                Some(
                    Status::FastForward
                    | Status::NewBranch
                    | Status::ForcedUpdate
                    | Status::Declined
                    | Status::Workflows
                    | Status::Other,
                )
                | None => sequence::failed(
                    if code == 0 { git::Fault::Broken } else { output::classify(tail, git::Kind::Push) },
                    tail,
                    cut,
                ),
            };
        }
        Step::Ancestor { .. }
        | Step::List { .. }
        | Step::Blobs { .. }
        | Step::Hash { .. }
        | Step::Tree { .. }
        | Step::Commit { .. } => {}
    }
    sequence::failed(git::Fault::Broken, tail, cut)
}

fn run(step: Step) -> Next {
    Next::Run(Command::Documents(step))
}

fn id(stdout: &[u8]) -> Option<git::Commit> {
    invocation::object(stdout.strip_suffix(b"\n")?)
}

fn entries(mut stdout: &[u8]) -> Option<Box<[Entry]>> {
    let mut entries = List::with_capacity(goal_plan::FILES);
    let mut bounds = goal_plan::Bounds::empty();
    for _ in 0..stdout.len() {
        if stdout.is_empty() {
            break;
        }
        let (entry, next) = split(stdout, b'\0')?;
        stdout = next;
        let (fields, name) = split(entry, b'\t')?;
        let (mode, fields) = split(fields, b' ')?;
        if mode != b"100644" && mode != b"100755" {
            continue;
        }
        let rest = fields.strip_prefix(b"blob ")?;
        let (id, size) = split(rest, b' ')?;
        invocation::object(id)?;
        let size = decimal(size)?;
        if name.contains(&b'/') || bounds.regular(name, u64::from(size)).is_some() {
            return None;
        }
        entries.push(Entry { name: name.into(), id: id.into(), size }).ok()?;
    }
    Some(entries.into_boxed())
}

fn split(bytes: &[u8], at: u8) -> Option<(&[u8], &[u8])> {
    let index = find(bytes, &[at])?;
    Some((bytes.get(..index)?, bytes.get(index.checked_add(1)?..)?))
}

fn decimal(bytes: &[u8]) -> Option<u32> {
    let mut value = 0_u32;
    let mut started = false;
    for byte in bytes {
        if !started && *byte == b' ' {
            continue;
        }
        started = true;
        let digit = byte.checked_sub(b'0')?;
        if digit > 9 {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u32::from(digit))?;
    }
    if started { Some(value) } else { None }
}

fn blobs(entries: &[Entry], mut stdout: &[u8]) -> Option<Box<[File]>> {
    let mut files = List::with_capacity(goal_plan::FILES);
    for entry in entries {
        let (header, next) = split(stdout, b'\n')?;
        let (id, fields) = split(header, b' ')?;
        if id != entry.id.as_ref() || decimal(fields.strip_prefix(b"blob ")?)? != entry.size {
            return None;
        }
        let (bytes, rest) = next.split_at_checked(usize_of(entry.size))?;
        stdout = rest.strip_prefix(b"\n")?;
        files.push(File { name: entry.name.clone(), bytes: bytes.into() }).ok()?;
    }
    if stdout.is_empty() { Some(files.into_boxed()) } else { None }
}

pub(crate) fn reference_at(workspace: Token) -> Box<[u8]> {
    invocation::workspace_reference(workspace, b"refs/temper/documents")
}

pub(crate) fn arguments(step: &Step, out: &mut List<Box<[u8]>>) {
    match step {
        Step::Fetch { workspace, remote, reference } => {
            invocation::fetch(out, remote, b"--no-filter", reference, &reference_at(*workspace));
        }
        Step::Ancestor { start, tip } => {
            words(out, &[b"merge-base", b"--is-ancestor", &invocation::hex(*start), &invocation::hex(*tip)]);
        }
        Step::List { start } => words(out, &[b"ls-tree", b"-lz", &invocation::hex(*start)]),
        Step::Blobs { .. } => words(out, &[b"cat-file", b"--batch"]),
        Step::Hash { .. } => words(out, &[b"hash-object", b"-w", b"--stdin"]),
        Step::Tree { .. } => words(out, &[b"mktree", b"-z"]),
        Step::Commit { tree, parent } => {
            words(out, &[b"commit-tree", &invocation::hex(*tree)]);
            if let Some(parent) = parent {
                words(out, &[b"-p", &invocation::hex(*parent)]);
            }
            words(out, &[b"-F", b"-"]);
        }
        Step::Push { reference, remote, commit, expected } => {
            let old = if let Some(commit) = expected { invocation::hex(*commit) } else { Box::new([]) };
            let lease = invocation::joined(&[b"--force-with-lease=", reference, b":", &old]);
            let spec = invocation::joined(&[&invocation::hex(*commit), b":", reference]);
            words(out, &[b"push", b"--porcelain", &lease, b"--", remote, &spec]);
        }
    }
}

impl Step {
    pub(crate) fn remote(&self) -> Option<&[u8]> {
        match self {
            Self::Fetch { remote, .. } | Self::Push { remote, .. } => Some(remote.as_ref()),
            Self::Ancestor { .. }
            | Self::List { .. }
            | Self::Blobs { .. }
            | Self::Hash { .. }
            | Self::Tree { .. }
            | Self::Commit { .. } => None,
        }
    }

    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Fetch { .. } => b"fetch",
            Self::Ancestor { .. } => b"merge-base",
            Self::List { .. } => b"ls-tree",
            Self::Blobs { .. } => b"cat-file",
            Self::Hash { .. } => b"hash-object",
            Self::Tree { .. } => b"mktree",
            Self::Commit { .. } => b"commit-tree",
            Self::Push { .. } => b"push",
        }
    }

    pub(crate) const fn has_input(&self) -> bool {
        match self {
            Self::Blobs { .. } | Self::Hash { .. } | Self::Tree { .. } | Self::Commit { .. } => true,
            Self::Fetch { .. } | Self::Ancestor { .. } | Self::List { .. } | Self::Push { .. } => false,
        }
    }

    pub(crate) fn input(&self, op: &git::Op) -> Box<[u8]> {
        let git::Op::Documents { operation, .. } = op else { unreachable!("documents invocation") };
        match self {
            Self::Blobs { entries } => {
                let mut ids = Buffer::with_capacity(goal_plan::FILES.checked_mul(65).expect("32 object names"));
                for entry in entries {
                    ids.put(&entry.id).expect("room for object name");
                    ids.put(b"\n").expect("room for separator");
                }
                ids.to_boxed()
            }
            Self::Tree { input } => input.clone(),
            Self::Hash { index, .. } => {
                let Operation::Commit { files, .. } = operation.as_ref() else { unreachable!("documents commit") };
                files.get(*index).expect("one hash per document").bytes.clone()
            }
            Self::Commit { .. } => {
                let Operation::Commit { title, .. } = operation.as_ref() else { unreachable!("documents commit") };
                invocation::joined(&[title, b"\n"])
            }
            Self::Fetch { .. } | Self::Ancestor { .. } | Self::List { .. } | Self::Push { .. } => Box::new([]),
        }
    }

    pub(crate) const fn stdout_cap(&self, ordinary: u32) -> u32 {
        match self {
            Self::List { .. } => TREE_OUTPUT,
            Self::Blobs { .. } => BLOB_OUTPUT,
            Self::Fetch { .. }
            | Self::Ancestor { .. }
            | Self::Hash { .. }
            | Self::Tree { .. }
            | Self::Commit { .. }
            | Self::Push { .. } => ordinary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use temper_worker_domain_checkout::documents::Place;

    const REF: &[u8] = b"refs/temper/temper/1/d2";
    const START: &[u8] = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const TIP: &[u8] = b"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const BLOB: &[u8] = b"cccccccccccccccccccccccccccccccccccccccc";
    const TARGET: &[u8] = b"refs/temper/9/documents";

    fn operation(operation: Operation) -> git::Op {
        git::Op::Documents {
            at: Place { workspace: Token::new(9), store: Token::new(2), name: b"notes".as_slice().into(), git: None },
            operation: Box::new(operation),
        }
    }

    fn command(next: Next) -> Step {
        let Next::Run(Command::Documents(step)) = next else { panic!("expected a documents invocation: {next:?}") };
        step
    }

    #[test]
    fn documents_fetch_full_ref_check_ancestry_and_preserve_blob_bytes() {
        let start = invocation::object(START).expect("valid fixture");
        let op = operation(Operation::Prepare {
            start,
            reference: REF.into(),
            remote: b"home".as_slice().into(),
            identity: 1,
            account: None,
        });
        let Next::Run(fetch) = sequence::first(&op) else { panic!("fetch explicitly named ref") };
        let args = invocation::arguments_for(&op, &fetch);
        assert!(args.contains(&invocation::joined(&[b"+", REF, b":", TARGET])));
        assert!(args.contains(&Box::from(b"--git-dir=stores/2".as_slice())));
        let received = invocation::joined(&[b"* 0000000000000000000000000000000000000000 ", TIP, b" ", TARGET, b"\n"]);
        let Command::Documents(fetch) = fetch else { panic!("documents fetch") };
        let ancestor = command(after(&op, &fetch, 0, &received, b"", 0));
        assert_eq!(ancestor, Step::Ancestor { start, tip: invocation::object(TIP).expect("valid fixture") });
        let Next::End(git::Done::FailedWithOutput {
            fault: git::Fault::Missing { missing: git::Missing::Commit }, ..
        }) = after(&op, &ancestor, 1, b"", b"", 0)
        else {
            panic!("an unreachable assignment commit is missing");
        };
        let listing = command(after(&op, &ancestor, 0, b"", b"", 0));
        assert_eq!(listing, Step::List { start });
        let listing_bytes = invocation::joined(&[
            b"100644 blob ",
            BLOB,
            b"       4\ta.md\0",
            b"120000 blob ",
            BLOB,
            b"       4\tignored\0",
        ]);
        let batch = command(after(&op, &listing, 0, &listing_bytes, b"", 0));
        assert_eq!(batch.input(&op), invocation::joined(&[BLOB, b"\n"]));
        let stdout = invocation::joined(&[BLOB, b" blob 4\n", b"x\0\r\n", b"\n"]);
        let Next::WriteDocuments { files } = after(&op, &batch, 0, &stdout, b"", 0) else { panic!("exact blob bytes") };
        assert_eq!(&*files, &[File { name: b"a.md".as_slice().into(), bytes: b"x\0\r\n".as_slice().into() }]);
    }

    fn report(flag: &[u8], summary: &[u8]) -> Box<[u8]> {
        invocation::joined(&[flag, b"\t", TIP, b":", REF, b"\t", summary, b"\n"])
    }

    #[test]
    fn documents_push_uses_an_exact_full_ref_lease_and_does_not_accept_up_to_date() {
        let proposed = invocation::object(TIP).expect("valid fixture");
        for expected in [None, Some(invocation::object(START).expect("valid fixture"))] {
            let op = operation(Operation::Push {
                reference: REF.into(),
                remote: b"home".as_slice().into(),
                commit: proposed,
                expected,
                identity: 1,
                account: None,
            });
            let Next::Run(push) = sequence::first(&op) else { panic!("leased push") };
            let args = invocation::arguments_for(&op, &push);
            let old = if expected.is_some() { START } else { b"".as_slice() };
            assert!(args.contains(&invocation::joined(&[b"--force-with-lease=", REF, b":", old])));
            assert!(args.contains(&invocation::joined(&[TIP, b":", REF])));
            let Command::Documents(push) = push else { panic!("documents push") };
            let ok =
                if expected.is_some() { report(b" ", b"aaaaaaaa..bbbbbbbb") } else { report(b"*", b"[new reference]") };
            assert_eq!(after(&op, &push, 0, &ok, b"", 0), Next::End(git::Done::Succeeded));
            let equal = report(b"=", b"[up to date]");
            assert_eq!(after(&op, &push, 0, &equal, b"", 0), Next::End(git::Done::Rejected));
            let moved = report(b"!", b"[rejected] (stale info)");
            assert_eq!(after(&op, &push, 1, &moved, b"", 0), Next::End(git::Done::Rejected));
        }
    }
}
