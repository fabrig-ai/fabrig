//! File paths and bounds checked before the worker takes its reach
//! (temper/docs/design/protocol/configuration/reach.md, 2).
use super::{bytes, path};
use skein_io::kernel::{Reach, Rights};
use std::{
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use temper_config_shell::{self as file, CacheWay, Programs};
use temper_shell::directories::{Directories, make_private};
use temper_worker_service::{
    settings::{Cache, Confinement, ReachSettings, Toolchain, Way},
    startup::WorkerPart,
    worker_alone::GrantedPath,
};

pub(in crate::worker) fn settings(
    reach: &file::Reach,
    directories: &Directories,
    programs: &Programs,
    part: &WorkerPart,
) -> Result<Confinement, String> {
    let confined = reach.is_confined();
    if !confined && reach.unconfined.is_none() {
        return Ok(Confinement::Stock);
    }
    let data = path(&directories.data);
    // Protect the programs directory's intended location even when it has
    // not yet been created.
    let protected = [
        ("data", data.to_path_buf()),
        ("configuration", path(&directories.config).to_path_buf()),
        ("programs", programs.directory_in(data)),
    ]
    .map(|(name, path)| protected_path(name, &path));
    let protected = protected.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut resolved = ReachSettings {
        machine: machine(reach.machine.as_deref(), &protected)?,
        toolchains: toolchains(&reach.toolchains, &protected)?,
        caches: caches(&reach.caches, &protected)?,
        scratch: None,
    };
    rule_bound(&resolved, part.limits.checkout.repositories, &[])?;
    if let Some(scratch) = reach.scratch.as_deref() {
        const KEY: &str = "reach.scratch";
        let written: PathBuf = Path::new(scratch).components().collect();
        let target = uncreated(&written).map_err(|why| path_error(KEY, &written, &why))?;
        check_path(KEY, &target, &protected)?;
        for (grant, _) in configured(&resolved) {
            // No run may get another run's scratch through a deployment grant.
            if target.starts_with(grant) || grant.starts_with(&target) {
                return Err(problem(
                    KEY,
                    &format!("{} overlaps the configured grant {}", target.display(), grant.display()),
                ));
            }
        }
        make_private(&written, skein_shell::effective_user()).map_err(|why| problem(KEY, &why))?;
        let actual = resolve(KEY, &written, &protected)?;
        if actual != target {
            return Err(problem(KEY, "the scratch parent changed while preparing it"));
        }
        resolved.scratch = Some(bytes(&actual));
    }
    command_bound(&resolved, &part.named.root, &part.named.program, &part.named.arguments, None)?;
    if confined { Ok(Confinement::Confined(Box::new(resolved))) } else { Ok(Confinement::Unconfined) }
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

fn machine(written: Option<&[String]>, protected: &[Protected]) -> Result<Box<[Box<[u8]>]>, String> {
    let stock = written.is_none();
    let names = match written {
        Some(paths) => paths.iter().map(String::as_str).collect::<Vec<_>>(),
        None => file::reach::MACHINE.to_vec(),
    };
    let mut grants: Vec<PathBuf> = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let key = format!("reach.machine[{index}]");
        let path = Path::new(name);
        let target = match path.canonicalize() {
            Ok(target) => target,
            Err(why) if stock && why.kind() == io::ErrorKind::NotFound => continue,
            Err(why) => return Err(path_error(&key, path, &why)),
        };
        check_path(&key, &target, protected)?;
        if !grants.iter().any(|parent| target.starts_with(parent)) {
            grants.retain(|child| !child.starts_with(&target));
            grants.push(target);
        }
    }
    Ok(grants.iter().map(|path| bytes(path)).collect())
}

fn toolchains(entries: &[file::ToolchainEntry], protected: &[Protected]) -> Result<Box<[Toolchain]>, String> {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let key = format!("reach.toolchains[{index}]");
            let path = resolve(&format!("{key}.path"), Path::new(&entry.path), protected)?;
            Ok(Toolchain { path: bytes(&path), variables: variables(&entry.variables), key: key.into_bytes().into() })
        })
        .collect()
}

fn caches(entries: &[file::CacheEntry], protected: &[Protected]) -> Result<Box<[Cache]>, String> {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let key = format!("reach.caches[{index}]");
            let way = match entry.way {
                CacheWay::Workstream => Way::Workstream,
                CacheWay::ReadOnly | CacheWay::Shared => {
                    let path = resolve(
                        &format!("{key}.path"),
                        Path::new(entry.path.as_deref().expect("checked cache path")),
                        protected,
                    )?;
                    if entry.way == CacheWay::ReadOnly {
                        Way::ReadOnly(bytes(&path))
                    } else {
                        Way::Shared(bytes(&path))
                    }
                }
            };
            Ok(Cache {
                name: entry.name.as_bytes().into(),
                way,
                variables: variables(&entry.variables),
                key: key.into_bytes().into(),
            })
        })
        .collect()
}

fn variables(names: &[String]) -> Box<[Box<[u8]>]> {
    names.iter().map(|name| name.as_bytes().into()).collect()
}

fn resolve(key: &str, path: &Path, protected: &[Protected]) -> Result<PathBuf, String> {
    let target = path.canonicalize().map_err(|why| path_error(key, path, &why))?;
    check_path(key, &target, protected)?;
    Ok(target)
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
    if target.as_os_str().as_bytes().len() > Reach::PATH {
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
    format!("{}: {key}: {words}", file::FILE)
}

fn configured(settings: &ReachSettings) -> impl Iterator<Item = (&Path, Rights)> {
    settings
        .machine
        .iter()
        .map(|entry| (path(entry), Rights::READ_EXECUTE))
        .chain(settings.toolchains.iter().map(|entry| (path(&entry.path), Rights::READ_EXECUTE)))
        .chain(settings.caches.iter().filter_map(|entry| match &entry.way {
            Way::ReadOnly(at) => Some((path(at), Rights::READ_EXECUTE)),
            Way::Shared(at) => Some((path(at), Rights::FULL)),
            Way::Workstream => None,
        }))
}

pub(super) fn rule_bound(settings: &ReachSettings, repositories: u32, extra: &[GrantedPath]) -> Result<(), String> {
    let mut grants: Vec<(&Path, Rights)> = Vec::new();
    let devices =
        temper_worker_service::settings::REACH_DEVICES.iter().map(|device| (path(device), Rights::READ_WRITE_FILE));
    for (at, rights) in configured(settings)
        .chain(devices)
        .chain([(Path::new("/proc"), Rights::READ)])
        .chain(extra.iter().map(|entry| (path(&entry.path), entry.rights)))
    {
        if !grants.iter().any(|(parent, more)| more.contains(rights) && at.starts_with(parent)) {
            grants.retain(|(child, less)| !(rights.contains(*less) && child.starts_with(at)));
            grants.push((at, rights));
        }
    }
    let workstream = settings.caches.iter().filter(|entry| matches!(entry.way, Way::Workstream)).count();
    // Two pinned agent files, scratch, three program-source rules and documents,
    // plus the tree and its two borrowed object stores for every repository.
    let count = grants.len() + 7 + usize::try_from(repositories).expect("repository bound") * 3 + workstream;
    if count > Reach::RULES {
        return Err(problem(
            "reach",
            &format!("a run may need {count} rules, past skein's {}; name fewer paths", Reach::RULES),
        ));
    }
    Ok(())
}

pub(super) fn command_bound(
    settings: &ReachSettings,
    root: &[u8],
    program: &[u8],
    arguments: &[Box<[u8]>],
    dump: Option<&[u8]>,
) -> Result<(), String> {
    // Four framing bytes per string and per pipe. Both scratch paths include
    // slash, run- and a 20-digit token plus the final directory component.
    const RUN_SUFFIX: usize = b"/scratch/run-18446744073709551615/scratch".len();
    let scratch_root =
        settings.scratch.as_deref().map_or(root.len(), |parent| parent.len() + 1 + super::SCRATCH_NAME_BYTES);
    let scratch = scratch_root + RUN_SUFFIX;
    let bytes = |name: &[u8], value: usize| name.len() + 1 + value + 4;
    let mut count = program.len() + 4 + 3 * 4 + arguments.iter().map(|arg| arg.len() + 4).sum::<usize>();
    count += bytes(b"HOME", scratch) + bytes(b"TMPDIR", scratch) + bytes(b"SMITH_REACH", 1);
    count += bytes(b"SMITH_PROGRAM_FILES", scratch);
    if let Some(dump) = dump {
        count += bytes(b"TEMPER_INTERNAL_DUMP_LLM", dump.len());
    }
    for toolchain in &settings.toolchains {
        count += toolchain.variables.iter().map(|name| bytes(name, toolchain.path.len())).sum::<usize>();
    }
    for cache in &settings.caches {
        let length = match &cache.way {
            Way::ReadOnly(path) | Way::Shared(path) => path.len(),
            Way::Workstream => Reach::PATH,
        };
        count += cache.variables.iter().map(|name| bytes(name, length)).sum::<usize>();
    }
    if count > Reach::COMMAND {
        return Err(problem(
            "reach",
            &format!(
                "a run may need {count} command bytes, past skein's {}; name fewer paths or variables",
                Reach::COMMAND
            ),
        ));
    }
    Ok(())
}

pub(super) fn outside_path(
    settings: &ReachSettings,
    extra: &[GrantedPath],
    environment: &[Box<[u8]>],
) -> Box<[Box<[u8]>]> {
    let configured_path = settings
        .toolchains
        .iter()
        .find(|entry| entry.variables.iter().any(|name| name.as_ref() == b"PATH"))
        .map(|entry| entry.path.as_ref())
        .or_else(|| {
            settings.caches.iter().find_map(|entry| {
                if !entry.variables.iter().any(|name| name.as_ref() == b"PATH") {
                    return None;
                }
                match &entry.way {
                    Way::ReadOnly(path) | Way::Shared(path) => Some(path.as_ref()),
                    Way::Workstream => None,
                }
            })
        });
    let value = configured_path.or_else(|| environment.iter().find_map(|entry| entry.strip_prefix(b"PATH=")));
    let mut outside = Vec::new();
    for written in value.into_iter().flat_map(|value| std::env::split_paths(std::ffi::OsStr::from_bytes(value))) {
        if written.as_os_str().is_empty() {
            continue;
        }
        let resolved = written.canonicalize().unwrap_or_else(|_| written.clone());
        let granted = configured(settings)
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
    fn reach_warns_once_for_each_ungranted_agents_path() {
        let settings = ReachSettings {
            machine: Box::new([b"/usr".as_slice().into()]),
            toolchains: Box::new([]),
            caches: Box::new([]),
            scratch: None,
        };
        let extra = [GrantedPath { path: b"/fetched/rg".as_slice().into(), rights: Rights::READ_EXECUTE }];
        let environment = [b"PATH=/usr/bin:/x/bin:/fetched/rg:/y/bin:/x/bin".as_slice().into()];
        let lines = outside_path(&settings, &extra, &environment)
            .into_vec()
            .into_iter()
            .map(|path| {
                crate::lines::note_line("temper-worker", temper_worker_service::worker_alone::Note::ReachPath { path })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                "reach: the agents' PATH names /x/bin, outside the reach\n",
                "reach: the agents' PATH names /y/bin, outside the reach\n",
            ]
        );
    }

    #[test]
    fn the_agent_command_bound_includes_variable_names_and_framing() {
        let mut toolchain = Toolchain {
            path: b"/toolchain".as_slice().into(),
            variables: Box::new([Box::new([])]),
            key: b"reach.toolchains[0]".as_slice().into(),
        };
        let mut settings =
            ReachSettings { machine: Box::new([]), toolchains: Box::new([]), caches: Box::new([]), scratch: None };
        let estimate =
            |settings: &ReachSettings| command_bound(settings, b"/worker", b"/worker/agent/temper", &[], None);
        assert_eq!(estimate(&settings), Ok(()));
        toolchain.variables = Box::new([vec![b'X'; Reach::COMMAND].into_boxed_slice()]);
        settings.toolchains = Box::new([toolchain]);
        let problem = estimate(&settings).expect_err("oversized command");
        assert!(problem.starts_with(&format!("{}: reach: a run may need ", file::FILE)), "{problem}");
        assert!(problem.ends_with(" command bytes, past skein's 61440; name fewer paths or variables"), "{problem}");
    }
}
