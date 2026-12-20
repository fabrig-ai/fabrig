//! The roots and supplemental paths a confined worker holds from startup.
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
    let protected = configuration::protected(path(&directories.config), path(&directories.data), programs, worker)?;
    let paths = configuration::machine(&protected)?;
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
            let directory = path(&program.directory)
                .canonicalize()
                .map_err(|why| format!("programs directory {}: {why}", path(&program.directory).display()))?;
            Ok::<_, String>((program.path.clone(), directory))
        })
        .transpose()?;
    configuration::rule_bound(&paths, repositories, &extra, program.is_some())?;
    let outside_path = configuration::outside_path(&paths, &extra, &agent.environment);
    make_private(&worker.join("scratch"), skein_shell::effective_user())?;
    #[cfg(target_os = "linux")]
    let open_machine = skein_shell::open_path_root;
    #[cfg(not(target_os = "linux"))]
    let open_machine = skein_shell::open_root;
    let machine = open_machine(Path::new("/")).map_err(|why| format!("reach: open /: errno {why}"))?;
    let program = if let Some((configured, directory)) = program {
        let root = match skein_shell::open_root(&directory) {
            Ok(root) => root,
            Err(why) => {
                skein_shell::close_startup_fd(machine);
                return Err(format!("programs directory {}: errno {why}", directory.display()));
            }
        };
        owned.push(root);
        Some(ProgramReach { root, directory: bytes(&directory), configured })
    } else {
        None
    };
    owned.push(machine);
    let protected = protected.iter().map(|(_, directory)| bytes(directory)).collect();
    Ok(ReachRuntime { machine, paths, program, protected, extra: extra.into_boxed_slice(), outside_path })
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn reach_preparation_keeps_a_broken_program_link_unresolved() {
        let scratch = skein_scratch::Scratch::new("reach-broken-program");
        let directory = scratch.path();
        let directories = crate::tests::configuration::directories(directory);
        let worker = directory.join("worker");
        let programs = directory.join("programs");
        let configured = directory.join("claude");
        let user = skein_shell::effective_user();
        make_private(&worker, user).expect("worker directory");
        make_private(&programs, user).expect("programs directory");
        std::os::unix::fs::symlink("missing-version", &configured).expect("broken link");

        let (document, _) = crate::tests::worker_document(directory);
        let mut document: serde_json::Value = serde_json::from_slice(&document).expect("agent fixture");
        document["programs"] = serde_json::json!({"claude_code":{"path":configured, "directory":programs}});
        document["endpoints"][0]["program"] = "claude_code".into();
        let document = serde_json::to_vec(&document).expect("agent fixture").into_boxed_slice();
        fs::write(directory.join("root.der"), skein_tls_kit::pki::ROOT).expect("fixture trust root");
        let prepared = agent::prepare_bytes(document.clone()).expect("prepared agent document");
        let root = skein_shell::open_root(&worker).expect("worker descriptor");
        let pinned = worker.join("agent.json");
        fs::write(&pinned, document).expect("pinned document");
        let temper = worker.join("temper");
        fs::write(&temper, b"fixture executable").expect("pinned executable");
        let runtime = WorkerRuntime {
            root,
            path: bytes(&worker),
            agent: crate::testing::launch(&temper, &pinned, &[]),
            reach: Err(Box::new([])),
        };
        let mut owned = vec![root];
        let reach = prepare(1, &runtime, &prepared, &directories, &programs, None, None, &mut owned);
        temper_service_shell::close(owned);
        let program = reach.expect("a broken program link does not prevent fence readiness").program.expect("source");
        assert_eq!(program.configured, bytes(&configured));
        assert_eq!(program.directory, bytes(&programs));
    }
}
