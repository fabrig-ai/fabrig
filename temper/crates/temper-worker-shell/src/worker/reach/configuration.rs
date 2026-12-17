//! Stock paths and bounds checked before the worker takes its reach
//! (temper/docs/design/domain/worker/reach.md, 3–4).
use super::{bytes, path};
use skein_io::kernel::{Reach, Rights};
use std::{
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use temper_worker_service::{ReachRuntime, worker_alone::GrantedPath};

/// The stock machine paths; the worker leaves out stock paths its machine lacks.
const MACHINE: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/etc/ssl",
    "/etc/ca-certificates",
    "/etc/pki",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/host.conf",
    "/etc/gai.conf",
    "/etc/nsswitch.conf",
    "/etc/passwd",
    "/etc/group",
    "/etc/locale.alias",
    "/etc/localtime",
    "/etc/timezone",
    "/etc/ld.so.cache",
    "/etc/ld.so.conf",
    "/etc/ld.so.conf.d",
    "/etc/alternatives",
];

pub(super) fn protected(
    configuration: &Path,
    data: &Path,
    programs: &Path,
    worker: &Path,
) -> Result<Vec<Protected>, String> {
    [("configuration", configuration), ("data", data), ("programs", programs), ("worker root", worker)]
        .into_iter()
        .map(|(name, path)| protected_path(name, path))
        .collect()
}

pub(super) fn machine(protected: &[Protected]) -> Result<Box<[Box<[u8]>]>, String> {
    machine_with(protected, Path::canonicalize)
}

type Protected = (&'static str, PathBuf);

fn protected_path(name: &'static str, path: &Path) -> Result<Protected, String> {
    let absolute = std::path::absolute(path).map_err(|why| path_error("reach", path, &why))?;
    uncreated(&absolute).map(|resolved| (name, resolved)).map_err(|why| path_error("reach", &absolute, &why))
}

/// Resolve an intended directory even when some final components have not been made.
/// Do not treat a dangling link as a missing directory to create.
fn uncreated(path: &Path) -> io::Result<PathBuf> {
    let mut ancestor = path;
    let mut tail = Vec::new();
    loop {
        match ancestor.canonicalize() {
            Ok(mut resolved) => {
                for name in tail.into_iter().rev() {
                    resolved.push(name);
                }
                return Ok(resolved);
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => {
                match fs::symlink_metadata(ancestor) {
                    Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                    Ok(_) => return Err(why),
                    Err(why) => return Err(why),
                }
                let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else { return Err(why) };
                tail.push(name);
                ancestor = parent;
            }
            Err(why) => return Err(why),
        }
    }
}

fn machine_with(
    protected: &[Protected],
    mut resolve: impl FnMut(&Path) -> io::Result<PathBuf>,
) -> Result<Box<[Box<[u8]>]>, String> {
    let mut grants: Vec<PathBuf> = Vec::new();
    for name in MACHINE {
        let written = Path::new(name);
        let target = match resolve(written) {
            Ok(target) => target,
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return Err(path_error("stock fence", written, &why)),
        };
        let key = format!("stock fence {name}");
        check_path(&key, &target, protected)?;
        if !grants.iter().any(|parent| target.starts_with(parent)) {
            grants.retain(|child| !child.starts_with(&target));
            grants.push(target);
        }
    }
    Ok(grants.iter().map(|path| bytes(path)).collect())
}

fn check_path(key: &str, target: &Path, protected: &[Protected]) -> Result<(), String> {
    for (name, directory) in protected {
        let relation = if target == directory {
            "is"
        } else if directory.starts_with(target) {
            "holds"
        } else if target.starts_with(directory) {
            "lies beneath"
        } else {
            continue;
        };
        return Err(problem(
            key,
            &format!("{} {relation} the {name} directory {}", target.display(), directory.display()),
        ));
    }
    if target.as_os_str().as_bytes().len().saturating_sub(1) > Reach::PATH {
        return Err(problem(
            key,
            &format!("{}: resolved path exceeds skein's {} bytes", target.display(), Reach::PATH),
        ));
    }
    Ok(())
}

fn path_error(key: &str, at: &Path, why: &io::Error) -> String {
    let words =
        if why.kind() == io::ErrorKind::NotFound { "no such file or directory".to_owned() } else { why.to_string() };
    problem(key, &format!("{}: {words}", at.display()))
}

fn problem(key: &str, words: &str) -> String {
    format!("{key}: {words}")
}

fn machine_grants(machine: &[Box<[u8]>]) -> impl Iterator<Item = (&Path, Rights)> {
    machine.iter().map(|entry| (path(entry), Rights::READ_EXECUTE))
}

pub(super) fn rule_bound(
    machine: &[Box<[u8]>],
    repositories: u32,
    extra: &[GrantedPath],
    program_source: bool,
) -> Result<(), String> {
    let mut grants: Vec<(&Path, Rights)> = Vec::new();
    let devices = ReachRuntime::DEVICES.iter().map(|device| (path(device), Rights::READ_WRITE_FILE));
    for (at, rights) in machine_grants(machine)
        .chain(devices)
        .chain([(Path::new("/proc"), Rights::READ)])
        .chain(extra.iter().map(|entry| (path(&entry.path), entry.rights)))
    {
        if !grants.iter().any(|(parent, more)| more.contains(rights) && at.starts_with(parent)) {
            grants.retain(|(child, less)| !(rights.contains(*less) && child.starts_with(at)));
            grants.push((at, rights));
        }
    }
    // Two pinned files, scratch and documents. A program adds its source,
    // private program directory and one executable wherever it may resolve.
    // Each repository also needs its tree and two object stores.
    let local = if program_source { 7 } else { 4 };
    let count = grants.len() + local + usize::try_from(repositories).expect("repository bound") * 3;
    if count > Reach::RULES {
        return Err(problem("reach", &format!("a run may need {count} rules, past skein's {}", Reach::RULES)));
    }
    Ok(())
}

pub(super) fn command_bound(
    root: &[u8],
    program: &[u8],
    arguments: &[Box<[u8]>],
    dump: Option<&[u8]>,
    program_source: bool,
) -> Result<(), String> {
    // Include each string's and each pipe's four framing bytes, as skein does.
    // The pinned document supplies the ordinary command environment, not this spawn.
    const RUN_SUFFIX: usize = b"/scratch/run-18446744073709551615/scratch".len();
    let scratch = root.len() + RUN_SUFFIX;
    let bytes = |name: &[u8], value: usize| name.len() + 1 + value + 4;
    let mut count = program.len() + 4 + 3 * 4 + arguments.iter().map(|arg| arg.len() + 4).sum::<usize>();
    count += bytes(b"HOME", scratch) + bytes(b"TMPDIR", scratch) + bytes(b"SMITH_REACH", 1) + bytes(b"SHLVL", 1);
    if program_source {
        count += bytes(b"SMITH_PROGRAM_FILES", scratch);
    }
    if let Some(dump) = dump {
        count += bytes(b"TEMPER_INTERNAL_DUMP_LLM", dump.len());
    }
    if count > Reach::COMMAND {
        return Err(problem(
            "reach",
            &format!("a run may need {count} command bytes, past skein's {}", Reach::COMMAND),
        ));
    }
    Ok(())
}

pub(super) fn outside_path(
    machine: &[Box<[u8]>],
    extra: &[GrantedPath],
    environment: &[Box<[u8]>],
) -> Box<[Box<[u8]>]> {
    let value = environment.iter().find_map(|entry| entry.strip_prefix(b"PATH="));
    let mut outside = Vec::new();
    for written in value.into_iter().flat_map(|value| std::env::split_paths(std::ffi::OsStr::from_bytes(value))) {
        if written.as_os_str().is_empty() {
            continue;
        }
        let resolved = written.canonicalize().unwrap_or_else(|_| written.clone());
        let granted = machine_grants(machine)
            .chain(extra.iter().map(|entry| (path(&entry.path), entry.rights)))
            .any(|(parent, rights)| rights.contains(Rights::READ_EXECUTE) && resolved.starts_with(parent));
        let name = bytes(&written);
        if !granted && !outside.contains(&name) {
            outside.push(name);
        }
    }
    outside.into_boxed_slice()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_paths_follow_links_omit_absent_paths_and_reject_protected_overlap() {
        let resolve = |written: &Path| match written.to_str().unwrap() {
            "/usr" => Ok("/usr".into()),
            "/bin" => Ok("/usr/bin".into()),
            "/etc/resolv.conf" => Ok("/run/resolver.conf".into()),
            _ => Err(io::Error::from(io::ErrorKind::NotFound)),
        };
        let protected = [("data", "/deployment/data".into()), ("configuration", "/deployment/config".into())];
        assert_eq!(
            machine_with(&protected, resolve).unwrap().as_ref(),
            [Box::from(b"/usr".as_slice()), Box::from(b"/run/resolver.conf".as_slice()),]
        );
        for (directory, relation) in [("/run", "lies beneath"), ("/usr/data", "holds"), ("/usr", "is")] {
            let error = machine_with(&[("programs", directory.into())], resolve).unwrap_err();
            assert!(error.contains(&format!(" {relation} the programs directory {directory}")), "{error}");
        }
        let at_bound = PathBuf::from(format!("/{}", "p".repeat(Reach::PATH)));
        let too_long = PathBuf::from(format!("{}p", at_bound.display()));
        assert!(check_path("stock fence", &at_bound, &protected).is_ok());
        assert!(check_path("stock fence", &too_long, &protected).unwrap_err().contains("4095 bytes"));
    }

    #[test]
    fn preflight_counts_maximum_rules_after_resolution_and_the_reached_command() {
        let machine = [Box::from(b"/usr".as_slice())];
        let entry = GrantedPath { path: b"/usr/share/ca.der".as_slice().into(), rights: Rights::READ };
        let extra = [entry];
        // With a source, 1 machine, 5 devices, /proc, 7 local or workspace
        // rules, 3 per repository. Without a source or machine rule, 18 repositories fit.
        assert_eq!(rule_bound(&[], 18, &[], false), Ok(()));
        assert_eq!(
            rule_bound(&machine, 18, &extra, true).unwrap_err(),
            "reach: a run may need 68 rules, past skein's 64"
        );
        assert_eq!(rule_bound(&[], 17, &[], true), Ok(()));
        assert_eq!(
            rule_bound(&machine, 17, &extra, true).unwrap_err(),
            "reach: a run may need 65 rules, past skein's 64"
        );
        // The extra command byte includes framing, the environment bindings,
        // conditional program files and the worker's existing diagnostic entry.
        let root = b"/w";
        let executable = b"/w/agent/temper";
        let dump = b"/diagnostics";
        let prep = |length| command_bound(root, executable, &[vec![b'a'; length].into_boxed_slice()], Some(dump), true);
        let at_bound = Reach::COMMAND - 277;
        assert!(prep(at_bound).is_ok());
        assert_eq!(prep(at_bound + 1).unwrap_err(), "reach: a run may need 61441 command bytes, past skein's 61440");
        let program_specific = [vec![b'a'; at_bound + 1].into_boxed_slice()];
        assert_eq!(command_bound(root, executable, &program_specific, Some(dump), false), Ok(()));
    }

    #[test]
    fn the_path_warning_does_not_turn_path_entries_into_grants() {
        let machine = [b"/usr".as_slice().into()];
        let extra = [GrantedPath { path: b"/fetched/rg".as_slice().into(), rights: Rights::READ_EXECUTE }];
        let environment = [b"PATH=/usr/bin:/x/bin:/fetched/rg:/y/bin:/x/bin".as_slice().into()];
        assert_eq!(
            outside_path(&machine, &extra, &environment).as_ref(),
            [Box::from(b"/x/bin".as_slice()), Box::from(b"/y/bin".as_slice()),]
        );
    }
}
