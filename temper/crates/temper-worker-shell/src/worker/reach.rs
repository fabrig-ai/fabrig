//! The roots and supplemental paths a confined worker holds from startup
//! (temper/docs/design/domain/worker/reach.md, 2–3).
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
};

use skein_io::kernel::{Fd, Rights};
use temper_worker_service::{ProgramReach, ReachRuntime, settings::Confinement, worker_alone::GrantedPath};

use super::{agent, path};

pub(super) fn prepare(
    confinement: &Confinement,
    agent: &agent::Prepared,
    dump: Option<&[u8]>,
    ripgrep: Option<&Path>,
    owned: &mut Vec<Fd>,
) -> Result<Option<ReachRuntime>, String> {
    if cfg!(target_os = "macos") {
        return Ok(None);
    }
    let Confinement::Confined(settings) = confinement else { return Ok(None) };
    if settings.scratch.is_some() {
        return Err("reach.scratch: this worker supports only the default scratch parent".into());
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
    if let Some(dump) = dump {
        let directory = path(dump);
        make_directory(directory)?;
        extra.push(grant(&resolved(directory)?, Rights::FULL_BUT_EXECUTE));
    }
    if let Some(directory) = ripgrep {
        // The fetch can still be in flight. Its version directory must exist
        // for even a run that doesn't need rg to admit the rule.
        make_directory(directory)?;
        extra.push(grant(&resolved(directory)?, Rights::READ_EXECUTE));
    }
    let program = agent
        .agent
        .programs
        .first()
        .map(|program| {
            let executable = resolved(path(&program.path))?;
            let directory = path(&program.directory);
            let root = skein_shell::make_root(directory, 0o700)
                .map_err(|why| format!("programs directory {}: errno {why}", directory.display()))?;
            owned.push(root);
            Ok::<_, String>(ProgramReach {
                root,
                directory: bytes(&resolved(directory)?),
                executable: bytes(&executable),
            })
        })
        .transpose()?;
    let machine = skein_shell::open_root(Path::new("/")).map_err(|why| format!("reach: open /: errno {why}"))?;
    owned.push(machine);
    Ok(Some(ReachRuntime { machine, program, extra: extra.into_boxed_slice() }))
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
    path.canonicalize().map_err(|why| format!("reach: {}: {why}", path.display()))
}

fn grant(path: &Path, rights: Rights) -> GrantedPath {
    GrantedPath { path: bytes(path), rights }
}

fn bytes(path: &Path) -> Box<[u8]> {
    path.as_os_str().as_bytes().into()
}
