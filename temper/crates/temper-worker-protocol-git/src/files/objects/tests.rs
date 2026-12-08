use crate::files::{Action, Directories, Task};
use crate::sequence::Next;
use crate::testing::fixtures;
use alloc::boxed::Box;
use skein_io::kernel::{Complete, Done, Error, Fd, Op};
use skein_lib::Token;
use temper_worker_domain_checkout::git;

const WORKER: Fd = Fd::new(3);
const TRASH: Fd = Fd::new(4);
const WORKSPACES: Fd = Fd::new(5);
const GITDIRS: Fd = Fd::new(6);
const WORKSPACE: Token = Token::new(41);
const TOKEN_NAME: &[u8] = b"41";

fn mkdir(dir: Fd, name: &[u8]) -> Op {
    Op::MakeDirectory { dir, name: name.into(), mode: 0o700 }
}

fn aside(from_dir: Fd, to: &[u8]) -> Op {
    Op::Rename { from_dir, from: TOKEN_NAME.into(), to_dir: TRASH, to: to.into(), no_replace: true }
}

#[test]
fn make_replaces_only_the_work_and_git_directories() {
    let settings = crate::Settings { root: WORKER, ..fixtures::settings() };
    let limits = fixtures::limits();
    for old in [Err(Error::NotFound), Ok(Done::Nothing)] {
        let mut dirs = Directories::new(100);
        dirs.trash = Some(TRASH);
        dirs.workspaces = Some(WORKSPACES);
        dirs.gitdirs = Some(GITDIRS);
        let mut task = Task::make(WORKSPACE, Box::new([]));
        let mut action = task.first(&mut dirs, &settings, &limits);
        let before = [(aside(WORKSPACES, b"100"), old.clone()), (aside(GITDIRS, b"101"), old)];
        let create_trees =
            [(mkdir(WORKSPACES, TOKEN_NAME), Ok(Done::Nothing)), (mkdir(GITDIRS, TOKEN_NAME), Ok(Done::Nothing))];
        for (expected, result) in before.into_iter().chain(create_trees) {
            let Action::Run(kind) = action else { panic!("expected {expected:?}, got {action:?}") };
            assert_eq!(kind, expected);
            action = task.complete(Complete { op: Token::new(0), kind, result }, &mut dirs, &settings, &limits, false);
        }
        let Action::Operation(Next::End(git::Done::Succeeded)) = action else { panic!("make completed: {action:?}") };
    }
}
