//! The copy's local operations (temper/docs/design/domain/copies/offers.md, 2 and 6).
use alloc::boxed::Box;
use skein_lib::List;
use temper_worker_domain_checkout::{FinishHook, git};

use crate::invocation::{self, hex, words};
use crate::sequence::Next;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    Clean,
    Quit,
    Replay { from: git::Commit, onto: git::Commit },
    Head,
    Abort { files: Box<[Box<[u8]>]>, cut: bool },
    HookDirectory { commit: git::Commit },
    HookEntries { tree: git::Commit },
    HookLink { blob: git::Commit, hook: Box<[u8]> },
}

impl Command {
    pub(crate) const fn subject(&self) -> &'static [u8] {
        match self {
            Self::Clean => b"clean",
            Self::Quit | Self::Replay { .. } | Self::Abort { .. } => b"rebase",
            Self::Head => b"rev-parse",
            Self::HookDirectory { .. } | Self::HookEntries { .. } => b"ls-tree",
            Self::HookLink { .. } => b"cat-file",
        }
    }

    pub(crate) const fn delimiter(&self) -> u8 {
        match self {
            Self::HookDirectory { .. } | Self::HookEntries { .. } => 0,
            Self::Clean
            | Self::Quit
            | Self::Replay { .. }
            | Self::Abort { .. }
            | Self::Head
            | Self::HookLink { .. } => b'\n',
        }
    }

    pub(crate) const fn may_fetch(&self) -> bool {
        match self {
            Self::Replay { .. } | Self::Abort { .. } => true,
            Self::Clean
            | Self::Quit
            | Self::Head
            | Self::HookDirectory { .. }
            | Self::HookEntries { .. }
            | Self::HookLink { .. } => false,
        }
    }

    pub(crate) fn arguments(&self, out: &mut List<Box<[u8]>>) {
        match self {
            Self::Clean => words(out, &[b"clean", b"-ffdq"]),
            Self::Quit => words(out, &[b"rebase", b"--quit"]),
            Self::Replay { from, onto } => words(
                out,
                &[
                    b"rebase",
                    b"--quiet",
                    b"--no-rebase-merges",
                    b"--no-autostash",
                    b"--no-update-refs",
                    b"--no-autosquash",
                    b"--no-fork-point",
                    b"--no-gpg-sign",
                    b"--reapply-cherry-picks",
                    b"--empty=keep",
                    b"--force-rebase",
                    b"--onto",
                    &hex(*onto),
                    &hex(*from),
                ],
            ),
            Self::Head => words(out, &[b"rev-parse", b"--verify", b"HEAD"]),
            Self::Abort { .. } => words(out, &[b"rebase", b"--abort"]),
            Self::HookDirectory { commit } => words(out, &[b"ls-tree", b"-z", &hex(*commit), b"--", b".temper/hooks"]),
            Self::HookEntries { tree } => words(out, &[b"ls-tree", b"-z", &hex(*tree), b"--", b"deliver", b"finish"]),
            Self::HookLink { blob, .. } => words(out, &[b"cat-file", b"blob", &hex(*blob)]),
        }
    }
}

pub(crate) fn after(op: &git::Op, ran: &invocation::Command, code: u8, stdout: &[u8]) -> Option<Next> {
    let invocation::Command::Copy(command) = ran else { return None };
    Some(match command {
        // A cut replay may leave metadata. Quit without resetting the freshly
        // checked-out head. Git exits 128 when there is no replay to quit.
        Command::Clean if code == 0 => {
            if let git::Op::CheckOut { copied_index: true, .. } = op {
                crate::workspace_copy::run(invocation::WorkspaceCopy::Refresh)
            } else {
                Next::End(git::Done::Succeeded)
            }
        }
        Command::Quit if code == 0 || code == 128 => {
            let git::Op::Replay { from, onto, .. } = op else { unreachable!("replay operation") };
            run(Command::Replay { from: *from, onto: *onto })
        }
        Command::Replay { .. } if code == 0 => run(Command::Head),
        Command::Replay { .. } if code == 1 => Next::Run(invocation::Command::Unmerged),
        Command::Head if code == 0 => {
            let commit = invocation::object(stdout.strip_suffix(b"\n")?)?;
            Next::End(git::Done::Replayed { commit })
        }
        Command::Abort { files, cut } if code == 0 && (!files.is_empty() || *cut) => {
            Next::End(git::Done::conflicted(files.clone(), *cut))
        }
        Command::HookDirectory { .. } if code == 0 => match entry(stdout, b".temper/hooks")? {
            Entry::Present { kind: b"040000 tree", object: tree, .. } => run(Command::HookEntries { tree }),
            Entry::Present { .. } | Entry::Missing => relation(false, FinishHook::None, None),
        },
        Command::HookEntries { .. } if code == 0 => {
            let deliver = entry(stdout, b"deliver")?;
            match entry(stdout, b"finish")? {
                Entry::Missing => relation(false, FinishHook::None, deliver.identity()),
                Entry::Present { kind: b"120000 blob", object: blob, .. } => match deliver {
                    Entry::Present { kind: b"100644 blob" | b"100755 blob", digits, .. } => {
                        run(Command::HookLink { blob, hook: Box::from(digits) })
                    }
                    Entry::Present { .. } | Entry::Missing => relation(true, FinishHook::Other, deliver.identity()),
                },
                Entry::Present { kind: b"100644 blob" | b"100755 blob", .. } => {
                    relation(true, FinishHook::Other, deliver.identity())
                }
                Entry::Present { .. } => relation(false, FinishHook::Other, deliver.identity()),
            }
        }
        Command::HookLink { hook, .. } if code == 0 => {
            relation(true, if stdout == b"deliver" { FinishHook::Same } else { FinishHook::Other }, Some(hook.clone()))
        }
        Command::Clean
        | Command::Quit
        | Command::Replay { .. }
        | Command::Head
        | Command::Abort { .. }
        | Command::HookDirectory { .. }
        | Command::HookEntries { .. }
        | Command::HookLink { .. } => return None,
    })
}

/// A name too wide for the report does not prevent aborting a replay.
pub(crate) fn conflict_prefix(stdout: &[u8], limits: &temper_worker_domain_checkout::Limits) -> Command {
    let mut files = List::with_capacity(limits.conflicts);
    let mut start = 0_usize;
    for (end, byte) in stdout.iter().enumerate() {
        if *byte != 0 {
            continue;
        }
        let name = stdout.get(start..end).expect("conflict listing cursor");
        if files.len() == limits.conflicts
            || name.is_empty()
            || skein_lib::len_u64(name.len()) > u64::from(limits.path_bytes)
        {
            break;
        }
        files.push(name.into()).expect("checked path count");
        start = end.checked_add(1).expect("prefix ends within the listing");
    }
    Command::Abort { files: files.into_boxed(), cut: start != stdout.len() }
}

fn run(command: Command) -> Next {
    Next::Run(invocation::Command::Copy(command))
}

fn relation(present: bool, finish: FinishHook, hook: Option<Box<[u8]>>) -> Next {
    Next::End(git::Done::FinishHook { present, finish, hook })
}

enum Entry<'a> {
    Missing,
    Present { kind: &'a [u8], object: git::Commit, digits: &'a [u8] },
}

impl Entry<'_> {
    fn identity(&self) -> Option<Box<[u8]>> {
        match self {
            Self::Present { digits, .. } => Some(Box::from(*digits)),
            Self::Missing => None,
        }
    }
}

/// `ls-tree -z` prints mode, type and object id, a tab and the literal path.
fn entry<'a>(stdout: &'a [u8], path: &[u8]) -> Option<Entry<'a>> {
    let mut start = 0_usize;
    for (end, byte) in stdout.iter().enumerate() {
        if *byte != 0 {
            continue;
        }
        let line = stdout.get(start..end)?;
        start = end.checked_add(1)?;
        let tab = skein_lib::bytes::find(line, b"\t")?;
        if line.get(tab.checked_add(1)?..)? == path {
            let header = line.get(..tab)?;
            let mode = skein_lib::bytes::find(header, b" ")?.checked_add(1)?;
            let width = mode.checked_add(skein_lib::bytes::find(header.get(mode..)?, b" ")?)?;
            let kind = header.get(..width)?;
            let object = header.get(width..)?.strip_prefix(b" ")?;
            return Some(Entry::Present { kind, object: invocation::object(object)?, digits: object });
        }
    }
    if start == stdout.len() { Some(Entry::Missing) } else { None }
}
