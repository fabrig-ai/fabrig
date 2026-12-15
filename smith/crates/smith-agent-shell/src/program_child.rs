//! Child-side exec for programs that die with their agent (smith/docs/design/protocol/programs-claude-code.md, 1.1).
//! Keeps only argv until exec, inheriting environment, directory and descriptors.
//! `main` enters this mode; `parse` refuses malformed argv before any exec.

use skein_shell::ExecFailure;
use smith_protocol_program::{PROGRAM_CHILD_EXEC_FAILED, PROGRAM_CHILD_MISSING, PROGRAM_CHILD_SETUP_FAILED};
use std::{ffi::OsString, io::Write, process::ExitCode};

struct Invocation {
    parent: u32,
    program: OsString,
    arguments: Vec<OsString>,
}

fn parse(arguments: &[OsString]) -> Result<Invocation, &'static str> {
    let parent = arguments.first().ok_or("missing parent")?.to_str().ok_or("invalid parent")?;
    if parent.is_empty() || parent.starts_with('0') || !parent.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("invalid parent");
    }
    let parent = parent.parse::<u32>().or(Err("invalid parent"))?;
    let program = arguments.get(1).filter(|program| !program.is_empty()).ok_or("missing program")?;
    Ok(Invocation {
        parent,
        program: program.clone(),
        arguments: arguments.get(2..).expect("program follows parent").to_vec(),
    })
}

#[expect(clippy::disallowed_types, reason = "protocol/programs-claude-code.md, 1.1: the program dies with its agent")]
fn exec(invocation: &Invocation) -> ExecFailure {
    let mut command = std::process::Command::new(&invocation.program);
    command.args(&invocation.arguments);
    skein_shell::exec_dying_with_parent_staged(command, invocation.parent, skein_io::kernel::Signal::Kill)
}

fn run(arguments: &[OsString], errors: &mut dyn Write) -> u8 {
    let (code, why) = match parse(arguments) {
        Ok(invocation) => match exec(&invocation) {
            ExecFailure::Setup(error) => (PROGRAM_CHILD_SETUP_FAILED, error.to_string()),
            ExecFailure::Exec(error) => {
                let code = match error.raw_os_error() {
                    Some(libc::ENOENT | libc::ENOTDIR) => PROGRAM_CHILD_MISSING,
                    Some(_) | None => PROGRAM_CHILD_EXEC_FAILED,
                };
                let path = invocation.program.to_string_lossy();
                (code, format!("{}: {error}", path.escape_debug()))
            }
        },
        Err(why) => (PROGRAM_CHILD_SETUP_FAILED, why.into()),
    };
    let _written = writeln!(errors, "smith-agent: program child: {why}");
    code
}

/// Exec the program with Kill on its agent's death, or report one line and exit 125, 126 or 127.
pub fn main() -> ExitCode {
    ExitCode::from(run(&std::env::args_os().skip(2).collect::<Vec<_>>(), &mut std::io::stderr()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invocation_keeps_the_parent_program_and_status_arguments() {
        let arguments = ["42", "/fixture/claude", "auth", "status"].map(OsString::from);
        let invocation = parse(&arguments).expect("program-child invocation");
        assert_eq!(invocation.parent, 42);
        assert_eq!(invocation.program, "/fixture/claude");
        assert_eq!(invocation.arguments, ["auth", "status"]);
    }

    #[test]
    fn malformed_arguments_refuse_without_exec() {
        for (arguments, why) in [
            (Vec::new(), "missing parent"),
            (vec!["-1", "/must-not-exec"], "invalid parent"),
            (vec!["012", "/must-not-exec"], "invalid parent"),
            (vec!["x", "/must-not-exec"], "invalid parent"),
            (vec!["0", "/must-not-exec"], "invalid parent"),
            (vec!["4294967296", "/must-not-exec"], "invalid parent"),
            (vec!["42"], "missing program"),
        ] {
            let arguments: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
            assert_eq!(parse(&arguments).err(), Some(why), "{arguments:?}");
            let mut errors = Vec::new();
            assert_eq!(run(&arguments, &mut errors), 125, "{arguments:?}");
            assert_eq!(errors, format!("smith-agent: program child: {why}\n").as_bytes(), "{arguments:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[expect(clippy::disallowed_types, reason = "exec can replace only this unit test's subprocess")]
    fn exec_failures_name_the_program_and_keep_setup_distinct() {
        use std::{
            env, fs,
            os::unix::fs::{PermissionsExt, symlink},
            process,
        };

        const PROGRAM: &str = "SMITH_TEST_CHILD_PROGRAM";
        const PARENT: &str = "SMITH_TEST_CHILD_PARENT";
        if let Some(program) = env::var_os(PROGRAM) {
            let arguments = [env::var_os(PARENT).expect("test parent"), program];
            process::exit(i32::from(run(&arguments, &mut std::io::stderr())));
        }

        let scratch = skein_scratch::Scratch::new("program-child-exec");
        let missing = scratch.path().join("missing");
        let dangling = scratch.path().join("dangling");
        symlink(&missing, &dangling).expect("dangling link");
        let denied = scratch.path().join("denied");
        fs::write(&denied, b"not executable").expect("regular file");
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o600)).expect("remove execute permission");

        let parent = process::id();
        for (path, given_parent, code, error) in [
            (missing, parent, 127, Some(libc::ENOENT)),
            (dangling, parent, 127, Some(libc::ENOENT)),
            (denied.join("claude"), parent, 127, Some(libc::ENOTDIR)),
            (denied.clone(), parent, 126, Some(libc::EACCES)),
            (denied, 1, 125, None),
        ] {
            let child = process::Command::new(env::current_exe().expect("test binary"))
                .args(["--exact", "program_child::tests::exec_failures_name_the_program_and_keep_setup_distinct"])
                .env(PROGRAM, &path)
                .env(PARENT, given_parent.to_string())
                .output()
                .expect("run exec in isolation");
            let why = match error {
                Some(errno) => {
                    format!("{}: {}", path.to_string_lossy().escape_debug(), std::io::Error::from_raw_os_error(errno))
                }
                None => "parent changed before exec".into(),
            };
            assert_eq!(child.status.code(), Some(code), "{path:?}: {child:?}");
            assert_eq!(child.stderr, format!("smith-agent: program child: {why}\n").as_bytes(), "{path:?}");
        }
    }
}
