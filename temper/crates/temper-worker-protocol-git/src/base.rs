//! A repository base's invocations and their readings (temper/docs/design/protocol/git-bases.md, 1–4).
use crate::{
    contents,
    files::bases::{self as paths, PROBE, PROBE_CLONE},
    invocation::{self, Command as Invoke},
    output,
    sequence::{self, Next},
};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Token, bytes};
use temper_worker_domain_checkout::{self as checkout, bases, git};

const HOOK: &[u8] = b".temper/hooks/warm";

/// Invocations specific to repository bases.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    Fetch { remote: Box<[u8]>, head: git::Commit, base: Token },
    Hook { head: git::Commit },
    CheckOut { head: git::Commit },
    Refresh { head: git::Commit },
    Diff { head: git::Commit },
    Copy { base: Token, by: bases::Copies },
    Workspace(crate::workspace_copy::Command),
    Probe,
}

impl Command {
    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Fetch { .. } => b"fetch",
            Self::Hook { .. } => b"ls-tree",
            Self::CheckOut { .. } => b"checkout",
            Self::Refresh { .. } => b"update-index",
            Self::Diff { .. } => b"diff-index",
            Self::Copy { .. } | Self::Probe => b"cp",
            Self::Workspace(step) => step.word(),
        }
    }

    pub(crate) const fn environment_kind(&self) -> Option<git::Kind> {
        match self {
            Self::Fetch { .. } => Some(git::Kind::Fetch),
            Self::CheckOut { .. } => Some(git::Kind::CheckOut),
            Self::Hook { .. }
            | Self::Refresh { .. }
            | Self::Diff { .. }
            | Self::Copy { .. }
            | Self::Workspace(_)
            | Self::Probe => None,
        }
    }

    pub(crate) const fn delimiter(&self) -> u8 {
        match self {
            Self::Hook { .. } | Self::Diff { .. } => 0,
            Self::Fetch { .. }
            | Self::CheckOut { .. }
            | Self::Refresh { .. }
            | Self::Copy { .. }
            | Self::Workspace(_)
            | Self::Probe => b'\n',
        }
    }

    pub(crate) const fn is_cp(&self) -> bool {
        match self {
            Self::Copy { .. } | Self::Probe => true,
            Self::Workspace(step) => step.is_cp(),
            Self::Fetch { .. }
            | Self::Hook { .. }
            | Self::CheckOut { .. }
            | Self::Refresh { .. }
            | Self::Diff { .. } => false,
        }
    }

    pub(crate) fn cp_arguments(&self) -> Option<Box<[Box<[u8]>]>> {
        match *self {
            Self::Copy { base, by } => Some(copy_arguments(by, &[&paths::kept_dir(base), &paths::directory(base)])),
            Self::Workspace(ref step) => step.cp_arguments(),
            Self::Probe => Some(Box::new([
                Box::from(b"--reflink=always".as_slice()),
                Box::from(b"--".as_slice()),
                Box::from(PROBE),
                Box::from(PROBE_CLONE),
            ])),
            Self::Fetch { .. }
            | Self::Hook { .. }
            | Self::CheckOut { .. }
            | Self::Refresh { .. }
            | Self::Diff { .. } => None,
        }
    }

    pub(crate) fn git_arguments(&self, out: &mut List<Box<[u8]>>) {
        use invocation::{hex, words};
        match self {
            Self::Fetch { remote, head, base } => {
                invocation::fetch(out, remote, b"--filter=blob:none", &hex(*head), &reference(*base));
            }
            Self::Hook { head } => words(out, &[b"ls-tree", b"-z", &hex(*head), b"--", HOOK]),
            Self::CheckOut { head } => words(out, &[b"checkout", b"--force", b"--detach", &hex(*head)]),
            Self::Refresh { .. } => words(out, &[b"update-index", b"-q", b"--refresh"]),
            Self::Diff { head } => {
                words(out, &[b"diff-index", b"-z", b"--name-only", b"--no-renames", &hex(*head), b"--"]);
            }
            Self::Copy { .. } | Self::Probe => unreachable!("cp has its own argument vector"),
            Self::Workspace(step) => step.git_arguments(out),
        }
    }
}

pub(crate) fn copy_arguments(by: bases::Copies, paths: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let flag = match by {
        bases::Copies::Clone => b"--reflink=always".as_slice(),
        bases::Copies::Bytes => b"--reflink=never".as_slice(),
    };
    let mut out = List::with_capacity(6);
    invocation::words(&mut out, &[b"-a", flag, b"--"]);
    invocation::words(&mut out, paths);
    out.into_boxed()
}

pub(crate) fn first(at: &bases::Place, operation: &bases::Operation) -> Next {
    match operation {
        bases::Operation::Look { remote, head, .. } => {
            run(Command::Fetch { remote: remote.clone(), head: *head, base: at.base })
        }
        bases::Operation::Copy { by } => Next::BaseCopy { by: *by },
        bases::Operation::Make { .. } => Next::BaseMake,
        bases::Operation::CheckOut { head, .. } => {
            Next::Run(Invoke::UpdateRef { into: git::Into::Fetched, commit: *head })
        }
        bases::Operation::Contents { head, .. } => {
            Next::Run(Invoke::Contents(contents::Step::Missing { roots: contents::Roots::Base(*head), previous: None }))
        }
        bases::Operation::Check { head } => run(Command::Refresh { head: *head }),
        bases::Operation::Pack { store } => {
            Next::Run(Invoke::CountObjects { store: if *store { Some(at.base) } else { None } })
        }
        bases::Operation::Place { .. } => Next::BasePlace,
        bases::Operation::Discard => Next::BaseDiscard,
        bases::Operation::Retire => Next::BaseRetire,
    }
}

pub(crate) fn after(
    command: &Command,
    code: u8,
    stdout: &[u8],
    tail: &[u8],
    cut: u64,
    limits: &checkout::Limits,
) -> Next {
    let fault = match command {
        Command::Fetch { head, base, .. } => {
            if code == 0 {
                if output::fetched(stdout, &reference(*base)) == Some(*head) {
                    return run(Command::Hook { head: *head });
                }
                git::Fault::Broken
            } else {
                output::classify(tail, git::Kind::Fetch)
            }
        }
        Command::Hook { .. } if code == 0 => {
            if let Some(hook) = hook(stdout) {
                return Next::End(git::Done::Base(bases::Done::Looked { hook }));
            }
            git::Fault::Broken
        }
        Command::CheckOut { .. } => {
            if code == 0 {
                return Next::Run(Invoke::Copy(crate::copies::Command::Clean));
            }
            output::classify(tail, git::Kind::CheckOut)
        }
        Command::Refresh { head } if code <= 1 => return run(Command::Diff { head: *head }),
        Command::Diff { .. } if code == 0 => {
            if let Some(done) = checked(stdout, false, limits) {
                return Next::End(done);
            }
            git::Fault::Broken
        }
        Command::Workspace(_) => unreachable!("workspace copy has its own sequence"),
        Command::Copy { .. } if code == 0 => return Next::End(git::Done::Succeeded),
        Command::Hook { .. } | Command::Refresh { .. } | Command::Diff { .. } | Command::Copy { .. } => {
            git::Fault::Broken
        }
        Command::Probe => unreachable!("the startup probe settles in the process operation"),
    };
    sequence::failed(fault, tail, cut)
}

pub(crate) fn checked(stdout: &[u8], dropped: bool, limits: &checkout::Limits) -> Option<git::Done> {
    if !dropped && !stdout.is_empty() && !stdout.ends_with(b"\0") {
        return None;
    }
    let files = output::conflict_paths(stdout, limits)?;
    let mut kept = 0_usize;
    for file in &files {
        kept = kept.checked_add(file.len())?.checked_add(1)?;
    }
    Some(git::Done::Base(bases::Done::Checked { files, cut: dropped || kept != stdout.len() }))
}

fn run(command: Command) -> Next {
    Next::Run(Invoke::Base(command))
}

fn reference(base: Token) -> Box<[u8]> {
    invocation::joined(&[b"refs/temper/bases/", Decimal::of(base.raw()).as_bytes()])
}

fn hook(stdout: &[u8]) -> Option<bool> {
    if stdout.is_empty() {
        return Some(false);
    }
    let record = stdout.strip_suffix(b"\0")?;
    if record.contains(&0) {
        return None;
    }
    let tab = bytes::find(record, b"\t")?;
    if record.get(tab.checked_add(1)?..)? != HOOK {
        return None;
    }
    let header = record.get(..tab)?;
    let (mode, rest) = header.split_first_chunk::<6>()?;
    for digit in mode {
        if !(b'0'..=b'7').contains(digit) {
            return None;
        }
    }
    let rest = rest.strip_prefix(b" ")?;
    let space = bytes::find(rest, b" ")?;
    match rest.get(..space)? {
        b"blob" | b"tree" | b"commit" => {}
        _ => return None,
    }
    invocation::object(rest.get(space.checked_add(1)?..)?)?;
    Some(true)
}

pub(crate) fn writes_view(op: &bases::Operation) -> bool {
    match op {
        bases::Operation::Make { .. } | bases::Operation::CheckOut { .. } | bases::Operation::Check { .. } => true,
        bases::Operation::Look { .. }
        | bases::Operation::Copy { .. }
        | bases::Operation::Contents { .. }
        | bases::Operation::Pack { .. }
        | bases::Operation::Place { .. }
        | bases::Operation::Discard
        | bases::Operation::Retire => false,
    }
}

pub(crate) fn uses_git(operation: &bases::Operation) -> bool {
    match operation {
        bases::Operation::Look { .. }
        | bases::Operation::Make { .. }
        | bases::Operation::CheckOut { .. }
        | bases::Operation::Contents { .. }
        | bases::Operation::Check { .. }
        | bases::Operation::Pack { .. } => true,
        bases::Operation::Copy { .. }
        | bases::Operation::Place { .. }
        | bases::Operation::Discard
        | bases::Operation::Retire => false,
    }
}

pub(crate) fn probe_failed(tail: &[u8], fallback: &[u8]) -> Next {
    let tail = tail.trim_ascii_end();
    let mut why = tail;
    for (index, byte) in tail.iter().enumerate().rev() {
        if *byte == b'\n' {
            why = tail.get(index.checked_add(1).expect("index in tail")..).expect("last line in tail");
            break;
        }
    }
    Next::Probed { copies: bases::Copies::Bytes, why: Some(Box::from(if why.is_empty() { fallback } else { why })) }
}
