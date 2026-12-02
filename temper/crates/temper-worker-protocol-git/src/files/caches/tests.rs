use crate::files::{Action, Directories, Task};
use crate::sequence::Next;
use crate::testing::fixtures;
use alloc::boxed::Box;
use skein_io::kernel::{Complete, Done, Error, Fd, Op, OpenHow};
use skein_lib::Token;
use temper_worker_domain_checkout::git;

const WORKER: Fd = Fd::new(3);
const TRASH: Fd = Fd::new(4);
const WORKSPACES: Fd = Fd::new(5);
const GITDIRS: Fd = Fd::new(6);
const CACHES: Fd = Fd::new(7);
const SLOT: Fd = Fd::new(8);
const WORKSPACE: Token = Token::new(41);
const TOKEN_NAME: &[u8] = b"41";

fn mkdir(dir: Fd, name: &[u8]) -> Op {
    Op::MakeDirectory { dir, name: name.into(), mode: 0o700 }
}

fn aside(from_dir: Fd, to: &[u8]) -> Op {
    Op::Rename { from_dir, from: TOKEN_NAME.into(), to_dir: TRASH, to: to.into(), no_replace: true }
}

#[test]
fn make_empties_the_cache_slot_then_creates_each_private_cache() {
    let settings = crate::Settings { root: WORKER, ..fixtures::settings() };
    let limits = fixtures::limits();
    // Fresh, rebuilt in the same slot, and with the opt-in clone reuse.
    for (trees, old) in [(true, Err(Error::NotFound)), (true, Ok(None)), (false, Ok(None))] {
        let mut dirs = Directories::new(100);
        dirs.trash = Some(TRASH);
        dirs.workspaces = Some(WORKSPACES);
        dirs.gitdirs = Some(GITDIRS);
        dirs.caches = Some(CACHES);
        dirs.cache_names = Box::new([b"cargo".as_slice().into(), b"npm".as_slice().into()]);
        let mut task = Task::make(WORKSPACE, Box::new([]), trees);
        let mut action = task.first(&mut dirs, &settings, &limits);
        let before = [(aside(WORKSPACES, b"100"), old), (aside(GITDIRS, b"101"), old)];
        let cache_aside = [(aside(CACHES, if trees { b"102" } else { b"100" }), old)];
        let create_trees = [(mkdir(WORKSPACES, TOKEN_NAME), Ok(None)), (mkdir(GITDIRS, TOKEN_NAME), Ok(None))];
        let create_caches = [
            (mkdir(CACHES, TOKEN_NAME), Ok(None)),
            (Op::Open { root: CACHES, path: TOKEN_NAME.into(), how: OpenHow::DirectoryNoFollow }, Ok(Some(SLOT))),
            (mkdir(SLOT, b"cargo"), Ok(None)),
            (mkdir(SLOT, b"npm"), Ok(None)),
            (Op::Close { fd: SLOT }, Ok(None)),
        ];
        let before = if trees { before.as_slice() } else { &[] };
        let create_trees = if trees { create_trees.as_slice() } else { &[] };
        for (expected, result) in before.iter().chain(&cache_aside).chain(create_trees).chain(&create_caches) {
            let Action::Run(kind) = action else { panic!("expected {expected:?}, got {action:?}") };
            assert_eq!(kind, *expected);
            let result = match *result {
                Ok(Some(fd)) => Ok(Done::Fd(fd)),
                Ok(None) => Ok(Done::Nothing),
                Err(error) => Err(error),
            };
            action = task.complete(Complete { op: Token::new(0), kind, result }, &mut dirs, &settings, &limits, false);
        }
        let Action::Operation(Next::End(git::Done::Succeeded)) = action else { panic!("make completed: {action:?}") };
    }
}
