//! Private scan indexes (temper/docs/design/protocol/git-operations.md, 1.7).
use super::{Command, invocation, k, spawn};
use crate::{Refusal, check};

const HOME: &[u8] = b"/fixture/worker/home";
const WORKER_ROOT: &[u8] = b"fixture/worker";
const GIT_DIR: &[u8] = b"gitdirs/7/app";
const NATIVE_GIT_DIR: &[u8] = b"/fixture/worker/gitdirs/7/app";
const INDEX: &[u8] = b"/fixture/worker/gitdirs/7/app/temper-scan";
const WRONG_DIRECTORY: &[u8] = b"/fixture/worker/gitdirs/7/app-other/temper-scan";
const OUTSIDE_GIT_DIR: &[u8] = b"/fixture/worker/workspaces/7/app/temper-scan";
const WRONG_INDEX: Refusal = Refusal::Broken("the private index must belong to the worker git directory");

fn indexed(at: &[u8], git_dir: &[u8], index: &[u8]) -> k::Spawn {
    let mut spawn = spawn(&Command::Add);
    spawn.dir = at.into();
    spawn.args = invocation::arguments_at(&Command::Add, Some(git_dir), Some(b"workspaces/7/app"));
    let mut env = spawn.env.into_vec();
    let home = env.iter_mut().find(|entry| entry.starts_with(b"HOME=")).expect("the git environment's home");
    *home = [b"HOME=", HOME].concat().into_boxed_slice();
    env.push([b"GIT_INDEX_FILE=", index].concat().into_boxed_slice());
    spawn.env = env.into_boxed_slice();
    spawn
}

#[test]
fn a_worker_relative_private_index_resolves_to_its_git_directory() {
    let checked = check(&indexed(b".", GIT_DIR, INDEX)).expect("the worker-relative index is admitted");
    assert_eq!(checked.private_index.as_deref(), Some(b"gitdirs/7/app/temper-scan".as_slice()));
}

#[test]
fn a_native_private_index_does_not_repeat_the_worker_root() {
    for git_dir in [GIT_DIR, NATIVE_GIT_DIR] {
        let checked = check(&indexed(WORKER_ROOT, git_dir, INDEX)).expect("the native index is admitted");
        assert_eq!(checked.private_index.as_deref(), Some(b"fixture/worker/gitdirs/7/app/temper-scan".as_slice()));
    }
}

#[test]
fn a_worker_relative_private_index_refuses_paths_outside_its_git_directory() {
    for index in [WRONG_DIRECTORY, OUTSIDE_GIT_DIR] {
        assert_eq!(check(&indexed(b".", GIT_DIR, index)).err(), Some(WRONG_INDEX));
    }
}

#[test]
fn a_native_private_index_refuses_paths_outside_its_git_directory() {
    for index in [WRONG_DIRECTORY, OUTSIDE_GIT_DIR, b"/fixture/worker/fixture/worker/gitdirs/7/app/temper-scan"] {
        assert_eq!(check(&indexed(WORKER_ROOT, GIT_DIR, index)).err(), Some(WRONG_INDEX));
    }
    let outside = indexed(WORKER_ROOT, b"/fixture/worker-other/app", b"/fixture/worker-other/app/temper-scan");
    assert_eq!(check(&outside).err(), Some(WRONG_INDEX));
}
