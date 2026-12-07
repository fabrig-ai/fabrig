//! The agent wrapper preserves both launch contracts (smith/docs/design/protocol/programs-claude-code.md, 1.1).
#![expect(clippy::disallowed_methods, reason = "ordinary Rust unit fixtures, programming-model.md 10.2")]

use super::{Below, Root, RunFiles, fixtures};
use alloc::boxed::Box;
use skein_io::{self as io, kernel};
use skein_lib::{Queue, Token};

fn configured(parent: Option<u32>) -> super::Backend {
    let mut backend = fixtures::resumable();
    backend.settings.parent = parent;
    backend.settings.environment = Box::new([b"KEEP=value".as_slice().into()]);
    backend
}

fn launches(parent: Option<u32>, run_files: RunFiles, workspace: Option<Root>) -> [kernel::Spawn; 2] {
    let mut backend = configured(parent);
    backend.settings.run_files = run_files.clone();
    backend.settings.workspace = workspace;
    backend.startup = super::startup::Startup::new();
    let request = fixtures::request(&backend);
    let mut below = Queue::uncapped();
    backend.from_domain(&fixtures::env(0), request, &mut Queue::uncapped(), &mut below);
    let status = core::iter::from_fn(|| below.pop())
        .find_map(|request| if let Below::Io(io::Request::Spawn { spawn, .. }) = request { Some(spawn) } else { None })
        .expect("status launch");
    let mut backend = configured(parent);
    backend.settings.run_files = run_files;
    backend.settings.workspace = workspace;
    fixtures::fresh_window(&mut backend);
    let print = backend.launch_spec().expect("print launch");
    [status, print]
}

#[test]
fn first_status_and_print_choose_the_same_working_root() {
    let host = kernel::Fd::new(71);
    let workspace = Root { file: Token::new(80), descriptor: kernel::Fd::new(81) };
    let programs = configured(None).settings.directory.expect("programs root");
    for (run_files, workspace, expected) in [
        (RunFiles::Host { path: b"/run-files".as_slice().into(), root: host }, None, host),
        (RunFiles::Host { path: b"/run-files".as_slice().into(), root: host }, Some(workspace), workspace.descriptor),
        (RunFiles::Programs, None, programs.descriptor),
    ] {
        let [status, print] = launches(None, run_files, workspace);
        assert_eq!(status.root, expected, "first status must not use the path-only programs anchor under host reach");
        assert!(status.dir.is_empty(), "the private work directory is made after status succeeds");
        assert_eq!(print.root, expected);
        assert_eq!(print.dir.is_empty(), workspace.is_some());
    }
}

#[test]
fn both_launches_wrap_only_program_and_arguments() {
    let direct = launches(None, RunFiles::Programs, None);
    for (parent, program, prefix) in [
        (None, b"/claude".as_slice(), Box::<[&[u8]]>::default()),
        (Some(4242), b"/agent".as_slice(), Box::new([b"--program-child".as_slice(), b"4242", b"/claude"])),
    ] {
        for (launch, direct) in launches(parent, RunFiles::Programs, None).iter().zip(&direct) {
            assert_eq!(launch.program.as_ref(), program, "parent={parent:?}");
            let expected: Box<[_]> = prefix.iter().copied().chain(direct.args.iter().map(AsRef::as_ref)).collect();
            let arguments: Box<[_]> = launch.args.iter().map(AsRef::as_ref).collect();
            assert_eq!(arguments, expected, "parent={parent:?}");
            assert_eq!(launch.env, direct.env, "environment unchanged");
            assert_eq!(
                launch
                    .env
                    .iter()
                    .filter(|entry| entry.starts_with(b"ANTHROPIC_"))
                    .map(AsRef::as_ref)
                    .collect::<Box<[_]>>()
                    .as_ref(),
                &[b"ANTHROPIC_CONFIG_DIR=/programs/source/anthropic".as_slice()]
            );
            assert_eq!(launch.dir, direct.dir, "directory unchanged");
            assert_eq!(launch.root, direct.root, "root unchanged");
            assert_eq!(launch.pipes, direct.pipes, "pipes unchanged");
        }
    }
}
