//! Translate one prepared start to filesystem grants and the agent's environment
//! (temper/docs/design/domain/worker/reach.md, 2, 3 and 7). No paths are opened here.
use alloc::boxed::Box;
use skein_io::kernel::{Fd, Reach, Rights, Rule};
use skein_lib::{Decimal, List, Token, bytes::concat};
use smith_host_domain::{Form, SourceName, Start};
use smith_host_protocol::Launch;
use temper_worker_domain::{Domain, checkout::git};
use temper_worker_protocol_git::invocation;

use crate::worker_alone::GrantedPath;

/// The stock roots and paths resolved by the shell before admission.
#[derive(Debug)]
pub struct ReachRuntime {
    /// A descriptor for `/`.
    pub machine: Fd,
    /// Absolute, resolved, present machine paths, deduplicated at startup.
    pub paths: Box<[Box<[u8]>]>,
    pub program: Option<ProgramReach>,
    /// Absolute, resolved configuration, data, programs and worker directories.
    pub protected: Box<[Box<[u8]>]>,
    /// Resolved files named by the pinned agent document and the fetched rg directory.
    pub extra: Box<[GrantedPath]>,
    /// Agents' PATH entries not covered by a startup grant.
    pub outside_path: Box<[Box<[u8]>]>,
}

impl ReachRuntime {
    pub const DEVICES: &[&[u8]] = &[b"/dev/null", b"/dev/zero", b"/dev/full", b"/dev/random", b"/dev/urandom"];
}

/// The programs root and the executable that serves its named sources.
#[derive(Debug)]
pub struct ProgramReach {
    pub root: Fd,
    pub directory: Box<[u8]>,
    /// The absolute path from the agent configuration, with links unresolved.
    pub configured: Box<[u8]>,
}

#[derive(Debug)]
pub(super) struct Plan {
    pub launch: Launch,
    pub paths: Box<[GrantedPath]>,
    pub program_files: bool,
}

pub(super) fn uses_program(start: &Start) -> bool {
    for grant in &start.grants {
        match grant.form {
            Form::Program(_) => return true,
            Form::Credential(_) => {}
        }
    }
    false
}

impl ReachRuntime {
    #[expect(
        clippy::too_many_arguments,
        reason = "the resolved program is separate from the held launch and pinned agent"
    )]
    pub(super) fn plan(
        &self,
        domain: &Domain,
        start: &Start,
        worker_path: &[u8],
        configuration: &[u8],
        run_directory: &[u8],
        mut launch: Launch,
        executable: Option<&[u8]>,
    ) -> Result<Plan, &'static [u8]> {
        let mut builder = Builder::new(self.machine, &launch.environment);
        self.machine_rules(&mut builder);
        for extra in &self.extra {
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
        // Debian bash reads /etc/bash.bashrc at shell level 1 when it thinks
        // a remote login started it; confined runs cannot read it, so each
        // command would warn. An inherited level of 1 makes bash skip it.
        builder.bind(b"SHLVL", b"1");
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
            let executable = executable.expect("program resolved before planning");
            builder.absolute(executable, Rights::READ_EXECUTE);
            let program = concat(&[b"scratch/", run_directory, b"/program"]);
            let files = absolute(worker_path, &program);
            builder.rule(launch.root, &program, &program, Rights::FULL_BUT_EXECUTE);
            builder.bind(b"SMITH_PROGRAM_FILES", &files);
        }
        launch.directory = scratch;
        launch.environment = builder.environment.into_boxed();
        launch.reach = Some(Box::new(Reach { abi: Reach::ABI, rules: builder.rules.into_boxed() }));
        // Keep the program version in the journal even when a stock grant
        // already covers it. Append after the paths indexed by rule failures.
        if let Some(path) = executable {
            let grant = GrantedPath { path: path.into(), rights: Rights::READ_EXECUTE };
            if !builder.paths.as_slice().contains(&grant) {
                builder.paths.push(grant).expect("program path for the journal");
            }
        }
        Ok(Plan { launch, paths: builder.paths.into_boxed(), program_files })
    }

    fn machine_rules(&self, builder: &mut Builder) {
        for path in &self.paths {
            builder.absolute(path, Rights::READ_EXECUTE);
        }
        for device in Self::DEVICES {
            builder.absolute(device, Rights::READ_WRITE_FILE);
        }
        builder.absolute(b"/proc", Rights::READ);
    }

    fn source(&self, builder: &mut Builder, source: SourceName) -> Result<(), &'static [u8]> {
        let Some(program) = &self.program else {
            return Err(b"the program source has no prepared programs root and executable");
        };
        // Since SourceName is checked, its bytes are precisely the one component
        // that smith's configuration_directory appends to the programs root.
        let name = source.as_bytes();
        builder.rule(program.root, name, &absolute(&program.directory, name), Rights::FULL_BUT_EXECUTE);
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

pub(super) fn absolute(parent: &[u8], relative: &[u8]) -> Box<[u8]> {
    concat(&[parent.strip_suffix(b"/").unwrap_or(parent), b"/", relative])
}

fn beneath<'a>(parent: &[u8], path: &'a [u8]) -> Option<&'a [u8]> {
    path.strip_prefix(parent.strip_suffix(b"/").unwrap_or(parent))?.strip_prefix(b"/")
}

/// Resolved paths compare component by component, not by a bare byte prefix.
pub(super) fn covers(parent: &[u8], child: &[u8]) -> bool {
    parent == child || parent == b"/" || beneath(parent, child).is_some()
}

struct Builder {
    machine: Fd,
    rules: List<Rule>,
    paths: List<GrantedPath>,
    environment: List<Box<[u8]>>,
}

impl Builder {
    fn new(machine: Fd, environment: &[Box<[u8]>]) -> Builder {
        let mut initial = List::uncapped();
        for entry in environment {
            initial.push(entry.clone()).expect("base environment");
        }
        Builder { machine, rules: List::uncapped(), paths: List::uncapped(), environment: initial }
    }

    fn absolute(&mut self, path: &[u8], rights: Rights) {
        // The shell counted these absolute grants without rules already covered by ancestors.
        for entry in &self.paths {
            if entry.path.starts_with(b"/") && entry.rights.contains(rights) && covers(&entry.path, path) {
                return;
            }
        }
        for index in (0..self.paths.len()).rev() {
            let entry = self.paths.get(index).expect("granted path");
            if entry.path.starts_with(b"/") && rights.contains(entry.rights) && covers(path, &entry.path) {
                self.rules.swap_remove(index).expect("rule beside each path");
                self.paths.swap_remove(index).expect("covered path");
            }
        }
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
