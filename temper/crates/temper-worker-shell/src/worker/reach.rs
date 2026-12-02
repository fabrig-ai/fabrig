//! The roots and supplemental paths a confined worker holds from startup
//! (temper/docs/design/domain/worker/reach.md, 2–4 and 8–9).
pub(super) mod check;
pub(super) mod configuration;
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    path::{Path, PathBuf},
};

use skein_io::kernel::{Fd, Rights};
use temper_worker_service::{
    ProgramReach, ReachRuntime, ScratchReach, WorkerRuntime, settings::Confinement, startup::WorkerPart,
    worker_alone::GrantedPath,
};

use super::{agent, path};

pub(super) fn prepare(
    part: &WorkerPart,
    runtime: &WorkerRuntime,
    agent: &agent::Prepared,
    dump: Option<&[u8]>,
    ripgrep: Option<&Path>,
    owned: &mut Vec<Fd>,
) -> Result<Option<ReachRuntime>, String> {
    let Confinement::Confined(settings) = &part.worker.confinement else { return Ok(None) };
    configuration::command_bound(settings, &runtime.path, &runtime.agent.program, &runtime.agent.arguments, dump)?;
    if cfg!(target_os = "macos") {
        return configuration::rule_bound(settings, part.limits.checkout.repositories, &[]).map(|()| None);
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
    configuration::rule_bound(settings, part.limits.checkout.repositories, &extra)?;
    let outside_path = configuration::outside_path(settings, &extra, &agent.environment);
    let scratch =
        settings.scratch.as_deref().map(|directory| external(path(directory), &runtime.path, owned)).transpose()?;
    Ok(Some(ReachRuntime { machine, program, scratch, extra: extra.into_boxed_slice(), outside_path }))
}

const SCRATCH_PREFIX: &str = ".temper-worker-";
const SCRATCH_NAME_BYTES: usize = SCRATCH_PREFIX.len() + 64;

fn external(parent: &Path, worker: &[u8], owned: &mut Vec<Fd>) -> Result<ScratchReach, String> {
    use std::fmt::Write as _;
    use temper_shell::directories::make_private;
    let user = skein_shell::effective_user();
    // Put layout and trash on the same filesystem, in this worker's own
    // directory. A sweep must not inspect other workers' or the user's files.
    let worker = resolved(path(worker))?;
    let mut name = SCRATCH_PREFIX.to_owned();
    for byte in skein_lib::sha256::digest(worker.as_os_str().as_bytes()) {
        write!(name, "{byte:02x}").expect("scratch directory name");
    }
    let directory = parent.join(name);
    let named = |why| format!("{}: reach.scratch: {why}", temper_config_shell::FILE);
    make_private(&directory, user).map_err(named)?;
    make_private(&directory.join("trash"), user).map_err(named)?;
    let root =
        skein_shell::open_root(&directory).map_err(|why| named(format!("{}: errno {why}", directory.display())))?;
    owned.push(root);
    Ok(ScratchReach { root, path: bytes(&directory) })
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
    if resolved.as_os_str().as_bytes().len() > skein_io::kernel::Reach::PATH {
        return Err(format!(
            "reach: {}: resolved path exceeds skein's {} bytes",
            path.display(),
            skein_io::kernel::Reach::PATH
        ));
    }
    Ok(resolved)
}

fn grant(path: &Path, rights: Rights) -> GrantedPath {
    GrantedPath { path: bytes(path), rights }
}

fn bytes(path: &Path) -> Box<[u8]> {
    path.as_os_str().as_bytes().into()
}
