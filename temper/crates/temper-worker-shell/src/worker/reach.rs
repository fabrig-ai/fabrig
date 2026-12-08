//! The roots and supplemental paths a confined worker holds from startup
//! (temper/docs/design/domain/worker/reach.md, 2–4 and 8–9).
pub(super) mod check;
pub(super) mod configuration;
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
};

use skein_io::kernel::{Fd, Reach, Rights, Unenforced};
use temper_shell::directories::{Directories, make_private};
use temper_worker_service::{ProgramReach, ReachRuntime, WorkerRuntime, worker_alone::GrantedPath};

use super::{agent, path};

#[expect(
    clippy::too_many_arguments,
    reason = "preflight checks both worker roots and the agent’s pinned launch inputs"
)]
pub(super) fn prepare(
    repositories: u32,
    runtime: &WorkerRuntime,
    agent: &agent::Prepared,
    directories: &Directories,
    programs: &Path,
    dump: Option<&[u8]>,
    ripgrep: Option<&Path>,
    owned: &mut Vec<Fd>,
) -> Result<ReachRuntime, String> {
    if cfg!(target_os = "macos") {
        return Err(Unenforced::Unsupported.to_string());
    }
    let worker = path(&runtime.path);
    let paths = configuration::machine(path(&directories.config), path(&directories.data), programs, worker)?;
    let source = agent.agent.programs.first();
    configuration::command_bound(
        &runtime.path,
        &runtime.agent.program,
        &runtime.agent.arguments,
        dump,
        source.is_some(),
    )?;
    for pinned in [&runtime.agent.program, &runtime.agent.configuration] {
        let at = path(pinned);
        let relative =
            at.strip_prefix(worker).map_err(|_| format!("{}: pinned file outside worker root", at.display()))?;
        check_length(relative, at)?;
    }
    let document = agent::decoded_bytes(&agent.bytes)?;
    let (trust, trace) = document.file_paths();
    let mut extra = Vec::new();
    for file in trust {
        extra.push(grant(&resolved(&file)?, Rights::READ));
    }
    if let Some(trace) = trace {
        prepare_trace(trace)?;
        extra.push(grant(&resolved(trace)?, Rights::READ_WRITE_FILE));
    }
    if let Some(directory) = ripgrep {
        // The fetch can still be in flight. Its version directory must exist
        // for even a run that doesn't need rg to admit the rule.
        make_directory(directory)?;
        extra.push(grant(&resolved(directory)?, Rights::READ_EXECUTE));
    }
    let program = source
        .map(|program| {
            let executable = resolved(path(&program.path))?;
            let directory = path(&program.directory)
                .canonicalize()
                .map_err(|why| format!("programs directory {}: {why}", path(&program.directory).display()))?;
            Ok::<_, String>((executable, directory))
        })
        .transpose()?;
    configuration::rule_bound(&paths, repositories, &extra, program.as_ref().map(|(exe, _)| exe.as_path()))?;
    let outside_path = configuration::outside_path(&paths, &extra, &agent.environment);
    make_private(&worker.join("scratch"), skein_shell::effective_user())?;
    let machine = skein_shell::open_root(Path::new("/")).map_err(|why| format!("reach: open /: errno {why}"))?;
    let program = if let Some((executable, directory)) = program {
        let root = match skein_shell::open_root(&directory) {
            Ok(root) => root,
            Err(why) => {
                skein_shell::close_startup_fd(machine);
                return Err(format!("programs directory {}: errno {why}", directory.display()));
            }
        };
        owned.push(root);
        Some(ProgramReach { root, directory: bytes(&directory), executable: bytes(&executable) })
    } else {
        None
    };
    owned.push(machine);
    Ok(ReachRuntime { machine, paths, program, extra: extra.into_boxed_slice(), outside_path })
}

fn prepare_trace(trace: &Path) -> Result<(), String> {
    // The agent opens this same append destination. Creating an absent file
    // here avoids granting manufacture rights on its parent to a run.
    let trace = std::path::absolute(trace).map_err(|why| format!("trace path: {why}"))?;
    let parent = trace.parent().ok_or("trace path has no parent")?;
    let file = trace.file_name().ok_or("trace path has no filename")?;
    let root = skein_shell::open_root(parent).map_err(|why| format!("trace root {}: errno {why}", parent.display()))?;
    let fd = skein_shell::open_append(root, file.as_bytes(), 0o600);
    skein_shell::close_startup_fd(root);
    skein_shell::close_startup_fd(fd.map_err(|why| format!("trace {}: {why:?}", trace.display()))?);
    Ok(())
}

fn make_directory(directory: &Path) -> Result<(), String> {
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(directory)
        .map_err(|why| format!("{}: {why}", directory.display()))
}

fn resolved(path: &Path) -> Result<PathBuf, String> {
    let resolved = path.canonicalize().map_err(|why| format!("reach: {}: {why}", path.display()))?;
    check_length(resolved.strip_prefix("/").expect("canonical absolute path"), &resolved)?;
    Ok(resolved)
}

fn check_length(rule: &Path, named: &Path) -> Result<(), String> {
    let path = rule.as_os_str().as_bytes();
    if path.len() > Reach::PATH || path.contains(&0) {
        return Err(format!(
            "reach: {}: rule path must have no NUL and fit {} bytes (got {})",
            named.display(),
            Reach::PATH,
            path.len()
        ));
    }
    Ok(())
}

fn grant(path: &Path, rights: Rights) -> GrantedPath {
    GrantedPath { path: bytes(path), rights }
}

fn bytes(path: &Path) -> Box<[u8]> {
    path.as_os_str().as_bytes().into()
}
