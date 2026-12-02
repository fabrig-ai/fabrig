//! Translate one prepared start to filesystem grants and the agent's environment
//! (temper/docs/design/domain/worker/reach.md, 2, 3 and 7). No paths are opened here.
use alloc::boxed::Box;
use jig_protocol_config::{Problems, What};
use skein_io::kernel::{Fd, Reach, Rights, Rule};
use skein_lib::{Decimal, List, Token, bytes::concat};
use smith_host_domain::{Form, SourceName, Start};
use smith_host_protocol::Launch;
use temper_worker_domain::{Domain, checkout::git};
use temper_worker_protocol_git::invocation;

use crate::{
    settings::{Confinement, ReachSettings, Way},
    worker_alone::{GrantedPath, SharedCache, SpawnReach},
};

/// Roots and paths resolved by the shell for a confined worker.
#[derive(Debug)]
pub struct ReachRuntime {
    /// A descriptor for `/`.
    pub machine: Fd,
    pub program: Option<ProgramReach>,
    /// Absolute, resolved paths and rights for files named by the pinned agent
    /// document, and for the fetched ripgrep directory when it is on PATH.
    pub extra: Box<[GrantedPath]>,
}

/// The programs root and the executable that serves its named sources.
#[derive(Debug)]
pub struct ProgramReach {
    pub root: Fd,
    pub directory: Box<[u8]>,
    /// Absolute, with links resolved.
    pub executable: Box<[u8]>,
}

#[derive(Debug)]
pub(super) struct Confined {
    pub settings: Box<ReachSettings>,
    pub runtime: ReachRuntime,
}

pub(super) fn configure(
    confinement: &Confinement,
    runtime: Option<ReachRuntime>,
) -> Result<(Option<Confined>, SpawnReach), Problems> {
    match confinement {
        Confinement::Unconfined => Ok((None, SpawnReach::Unconfined)),
        Confinement::Confined(_) if cfg!(target_os = "macos") => Ok((None, SpawnReach::MacOs)),
        Confinement::Confined(settings) => {
            use crate::worker_settings::problem;

            if settings.scratch.is_some() {
                return Err(problem(b"reach", What::Because(b"only the worker's default scratch parent is supported")));
            }
            let runtime = runtime.ok_or(problem(b"reach", What::Missing))?;
            Ok((Some(Confined { settings: settings.clone(), runtime }), SpawnReach::Unconfined))
        }
    }
}

#[derive(Debug)]
pub(super) struct Plan {
    pub launch: Launch,
    pub note: SpawnReach,
    pub program_files: bool,
}

impl Confined {
    pub fn plan(
        &self,
        domain: &Domain,
        start: &Start,
        worker_path: &[u8],
        configuration: &[u8],
        run_directory: &[u8],
        mut launch: Launch,
    ) -> Result<Plan, &'static [u8]> {
        let mut builder = Builder::new(self.runtime.machine, &launch.environment);
        self.machine_rules(&mut builder, start.workspace, launch.root, worker_path);
        for extra in &self.runtime.extra {
            builder.absolute(&extra.path, extra.rights);
        }
        workspace_rules(&mut builder, domain, start, launch.root);
        let program = launch.program.clone();
        for (path, rights) in [(program.as_ref(), Rights::READ_EXECUTE), (configuration, Rights::READ)] {
            let Some(relative) = beneath(worker_path, path) else {
                return Err(b"the pinned agent is not beneath the worker root");
            };
            builder.rule(launch.root, relative, relative, rights);
        }
        let scratch = concat(&[b"scratch/", run_directory, b"/scratch"]);
        let home = absolute(worker_path, &scratch);
        builder.rule(launch.root, &scratch, &scratch, Rights::FULL);
        builder.bind(b"HOME", &home);
        builder.bind(b"TMPDIR", &home);
        builder.bind(b"SMITH_REACH", b"1");
        let mut program_files = false;
        for grant in &start.grants {
            match grant.form {
                Form::Credential(_) => {}
                Form::Program(source) => {
                    self.source(&mut builder, source)?;
                    program_files = true;
                }
            }
        }
        if program_files {
            let program = concat(&[b"scratch/", run_directory, b"/program"]);
            builder.rule(launch.root, &program, &program, Rights::FULL_BUT_EXECUTE);
            builder.bind(b"SMITH_PROGRAM_FILES", &absolute(worker_path, &program));
        }
        launch.directory = scratch;
        launch.environment = builder.environment.into_boxed();
        launch.reach = Some(Box::new(Reach { abi: Reach::ABI, rules: builder.rules.into_boxed() }));
        Ok(Plan {
            launch,
            note: SpawnReach::Confined { paths: builder.paths.into_boxed(), shared: builder.shared.into_boxed() },
            program_files,
        })
    }

    fn machine_rules(&self, builder: &mut Builder, workspace: Option<Token>, root: Fd, worker_path: &[u8]) {
        for path in &self.settings.machine {
            builder.absolute(path, Rights::READ_EXECUTE);
        }
        for toolchain in &self.settings.toolchains {
            builder.absolute(&toolchain.path, Rights::READ_EXECUTE);
            for variable in &toolchain.variables {
                builder.bind(variable, &toolchain.path);
            }
        }
        for cache in &self.settings.caches {
            let (path, rights) = match &cache.way {
                Way::ReadOnly(path) => (path, Rights::READ_EXECUTE),
                Way::Workstream => {
                    if let Some(workspace) = workspace {
                        let path = invocation::workstream_cache(workspace, &cache.name);
                        builder.rule(root, &path, &path, Rights::FULL);
                        let absolute = absolute(worker_path, &path);
                        for variable in &cache.variables {
                            builder.bind(variable, &absolute);
                        }
                    }
                    continue;
                }
                Way::Shared(path) => {
                    builder
                        .shared
                        .push(SharedCache { name: cache.name.clone(), path: path.clone() })
                        .expect("shared cache");
                    (path, Rights::FULL)
                }
            };
            builder.absolute(path, rights);
            for variable in &cache.variables {
                builder.bind(variable, path);
            }
        }
        for device in [b"/dev/null".as_slice(), b"/dev/zero", b"/dev/full", b"/dev/random", b"/dev/urandom"] {
            builder.absolute(device, Rights::READ_WRITE_FILE);
        }
        builder.absolute(b"/proc", Rights::READ);
    }

    fn source(&self, builder: &mut Builder, source: SourceName) -> Result<(), &'static [u8]> {
        let Some(program) = &self.runtime.program else {
            return Err(b"the program source has no prepared programs root and executable");
        };
        // Since SourceName is checked, its bytes are precisely the one component
        // that smith's configuration_directory appends to the programs root.
        let name = source.as_bytes();
        builder.rule(program.root, name, &absolute(&program.directory, name), Rights::FULL_BUT_EXECUTE);
        builder.absolute(&program.executable, Rights::READ_EXECUTE);
        Ok(())
    }
}

fn workspace_rules(builder: &mut Builder, domain: &Domain, start: &Start, root: Fd) {
    let mut repository = 0_u32;
    for directory in &start.directories {
        let at = git::Place { workspace: directory.root, repository: directory.name.clone(), git: None };
        let tree = invocation::place(&at);
        builder.rule(root, &tree, &tree, if directory.writable { Rights::FULL } else { Rights::READ_EXECUTE });
        if directory.git {
            let objects = concat(&[&invocation::git_dir(&at), b"/objects"]);
            builder.rule(root, &objects, &objects, Rights::READ);
            let store = domain.prepared_store(at.workspace, repository).expect("prepared repository borrows a store");
            let objects = concat(&[&invocation::store_dir(store), b"/objects"]);
            builder.rule(root, &objects, &objects, Rights::READ);
            repository = repository.checked_add(1).expect("bounded repositories");
        }
    }
}

pub(super) fn run_name(owner: Token) -> Box<[u8]> {
    concat(&[b"run-", Decimal::of(owner.raw()).as_bytes()])
}

fn absolute(parent: &[u8], relative: &[u8]) -> Box<[u8]> {
    concat(&[parent.strip_suffix(b"/").unwrap_or(parent), b"/", relative])
}

fn beneath<'a>(parent: &[u8], path: &'a [u8]) -> Option<&'a [u8]> {
    path.strip_prefix(parent.strip_suffix(b"/").unwrap_or(parent))?.strip_prefix(b"/")
}

struct Builder {
    machine: Fd,
    rules: List<Rule>,
    paths: List<GrantedPath>,
    shared: List<SharedCache>,
    environment: List<Box<[u8]>>,
}

impl Builder {
    fn new(machine: Fd, environment: &[Box<[u8]>]) -> Builder {
        let mut initial = List::uncapped();
        for entry in environment {
            initial.push(entry.clone()).expect("base environment");
        }
        Builder {
            machine,
            rules: List::uncapped(),
            paths: List::uncapped(),
            shared: List::uncapped(),
            environment: initial,
        }
    }

    fn absolute(&mut self, path: &[u8], rights: Rights) {
        self.rule(self.machine, path.strip_prefix(b"/").expect("prepared absolute rule path"), path, rights);
    }

    fn rule(&mut self, root: Fd, relative: &[u8], display: &[u8], rights: Rights) {
        let rule = Rule { root, path: relative.into(), rights };
        if !self.rules.as_slice().contains(&rule) {
            self.rules.push(rule).expect("reach rule");
            self.paths.push(GrantedPath { path: display.into(), rights }).expect("reach path");
        }
    }

    fn bind(&mut self, variable: &[u8], value: &[u8]) {
        let entry = concat(&[variable, b"=", value]);
        for existing in self.environment.iter_mut() {
            if let Some(suffix) = existing.strip_prefix(variable)
                && suffix.starts_with(b"=")
            {
                *existing = entry;
                return;
            }
        }
        self.environment.push(entry).expect("reach environment binding");
    }
}
