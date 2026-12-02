//! Private startup files and ordered cleanup (smith/docs/design/protocol/programs.md, section 4.2, smith/docs/design/protocol/programs-claude-code.md, section 1.1).
//! Keeps only created-file flags and directory handles; never scans old runs.

use super::Complete;
use super::Owner;
use super::{Backend, Below, State};
use crate::mcp::{self, json};
use alloc::boxed::Box;
use skein_io::{file, kernel};
use skein_lib::{Decimal, Env, List, Queue, Time, Token};
use smith_domain::{llm, tools::Tool};
use smith_protocol_llm::{self as protocol, ToDomain};

pub(super) const SETTINGS: &[u8] =
    br#"{"permissions":{"allow":["mcp__smith"],"ask":["Read","Glob","Grep","Write","Edit","Bash"]}}"#;

const UNASKED: &[u8] = b"smith: a private file answer the program did not ask for";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Runs,
    Run,
    Work,
    Instructions,
    Mcp,
    Settings,
    RemoveResidue,
    RemoveMcp,
    RemoveInstructions,
    CloseRun,
    RemoveWork,
    RemoveRun,
    CloseRuns,
    CloseRoot,
}

#[expect(clippy::struct_excessive_bools, reason = "each created target is owned until its removal completes")]
pub(super) struct Files {
    runs: Option<Token>,
    runs_descriptor: Option<kernel::Fd>,
    run_descriptor: Option<kernel::Fd>,
    run: Option<Token>,
    pending: Option<Step>,
    work: bool,
    instructions: bool,
    mcp: bool,
    remove_run: bool,
    port: u16,
    residue: Option<file::Residue>,
    residue_source: Option<Step>,
}

impl Files {
    pub fn new() -> Self {
        Self {
            runs: None,
            runs_descriptor: None,
            run_descriptor: None,
            run: None,
            pending: None,
            work: false,
            instructions: false,
            mcp: false,
            remove_run: false,
            port: 0,
            residue: None,
            residue_source: None,
        }
    }
    pub(super) fn prepared(&self) -> bool {
        self.run.is_some()
    }

    fn accept(&mut self, step: Step, event: file::Event, descriptor: Option<kernel::Fd>) -> bool {
        match event {
            file::Event::Opened { file, .. } => match step {
                Step::Runs => {
                    self.runs = Some(file);
                    self.runs_descriptor = descriptor;
                    true
                }
                Step::Run => {
                    self.run = Some(file);
                    self.run_descriptor = descriptor;
                    self.remove_run = true;
                    true
                }
                Step::Work
                | Step::Instructions
                | Step::Mcp
                | Step::Settings
                | Step::RemoveResidue
                | Step::RemoveMcp
                | Step::RemoveInstructions
                | Step::CloseRun
                | Step::RemoveWork
                | Step::RemoveRun
                | Step::CloseRuns
                | Step::CloseRoot => false,
            },
            file::Event::Made { .. } if step == Step::Work => {
                self.work = true;
                true
            }
            file::Event::Stored { .. } => {
                self.stored(step);
                true
            }
            file::Event::Removed { .. } | file::Event::Closed { .. } => {
                self.cleaned(step);
                true
            }
            file::Event::Failed { error, committed, residue, .. } => {
                if committed {
                    self.stored(step);
                }
                if let Some(residue) = residue {
                    self.residue = Some(residue);
                    self.residue_source = Some(step);
                }
                if error == kernel::Error::NotFound
                    && match step {
                        Step::RemoveResidue
                        | Step::RemoveMcp
                        | Step::RemoveInstructions
                        | Step::RemoveWork
                        | Step::RemoveRun => true,
                        Step::Runs
                        | Step::Run
                        | Step::Work
                        | Step::Instructions
                        | Step::Mcp
                        | Step::Settings
                        | Step::CloseRun
                        | Step::CloseRuns
                        | Step::CloseRoot => false,
                    }
                {
                    self.cleaned(step);
                    true
                } else {
                    false
                }
            }
            file::Event::Locked { .. }
            | file::Event::Busy { .. }
            | file::Event::Made { .. }
            | file::Event::Refused { .. }
            | file::Event::Loaded { .. }
            | file::Event::Scanned { .. }
            | file::Event::Conflict { .. }
            | file::Event::TooLarge { .. }
            | file::Event::Stated { .. }
            | file::Event::Written { .. }
            | file::Event::Read { .. }
            | file::Event::Cut { .. }
            | file::Event::Synced { .. }
            | file::Event::Linked { .. }
            | file::Event::Renamed { .. }
            | file::Event::Listed { .. }
            | file::Event::Cancelled { .. } => false,
        }
    }
    fn stored(&mut self, step: Step) {
        match step {
            Step::Instructions => self.instructions = true,
            Step::Mcp => self.mcp = true,
            Step::Runs
            | Step::Run
            | Step::Work
            | Step::Settings
            | Step::RemoveResidue
            | Step::RemoveMcp
            | Step::RemoveInstructions
            | Step::CloseRun
            | Step::RemoveWork
            | Step::RemoveRun
            | Step::CloseRuns
            | Step::CloseRoot => {}
        }
    }
    fn cleaned(&mut self, step: Step) {
        match step {
            Step::RemoveResidue => self.residue = None,
            Step::RemoveMcp => self.mcp = false,
            Step::RemoveInstructions => self.instructions = false,
            Step::CloseRun => self.run = None,
            Step::RemoveWork => self.work = false,
            Step::RemoveRun => self.remove_run = false,
            Step::CloseRuns => self.runs = None,
            Step::Runs | Step::Run | Step::Work | Step::Instructions | Step::Mcp | Step::Settings | Step::CloseRoot => {
            }
        }
    }
}

impl Backend {
    pub(super) fn run_relative(&self) -> Box<[u8]> {
        match &self.settings.run_files {
            super::RunFiles::Programs | super::RunFiles::Unavailable => {
                skein_lib::bytes::concat(&[b".runs/", &self.names.run])
            }
            super::RunFiles::Host { .. } => self.names.run.as_slice().into(),
        }
    }

    pub(super) fn run_path(&self, name: &[u8]) -> Box<[u8]> {
        let parent = match &self.settings.run_files {
            super::RunFiles::Programs | super::RunFiles::Unavailable => &self.settings.program.directory,
            super::RunFiles::Host { path, .. } => path,
        };
        let separator: &[u8] = if parent.ends_with(b"/") { b"" } else { b"/" };
        skein_lib::bytes::concat(&[parent, separator, &self.run_relative(), b"/", name])
    }

    pub(super) fn open_runs(&mut self, now: Time, below: &mut Queue<Below>) {
        let owner = self.token(Owner::Files);
        let request = match &self.settings.run_files {
            super::RunFiles::Programs => file::Request::OpenPrivate {
                owner,
                root: self.settings.directory.expect("checked programs root").file,
                path: b".runs".as_slice().into(),
            },
            super::RunFiles::Host { root, .. } => {
                file::Request::OpenDirectory { owner, root: *root, name: b".".as_slice().into(), no_follow: true }
            }
            super::RunFiles::Unavailable => unreachable!("program start refuses an unavailable files root"),
        };
        self.file(Step::Runs, request, now, below);
    }

    pub(super) fn tools(&self) -> Box<[mcp::Tool]> {
        let Some(Complete { prompt, outcome, deliver, .. }) = self.current.request() else { return Box::default() };
        let Ok(schemas) = protocol::schemas_for_contract(
            prompt,
            &self.settings.translation.stated,
            outcome,
            deliver.as_ref(),
            self.settings.contract_bytes,
        ) else {
            return Box::default();
        };
        let count = schemas.len().checked_add(prompt.served.len()).expect("admitted tool count");
        let mut tools = List::with_capacity(u32::try_from(count).expect("admitted tool count"));
        for schema in schemas {
            match schema.kind {
                protocol::ToolKind::SubAgent => {
                    tools
                        .push(mcp::Tool {
                            name: schema.name,
                            description: skein_lib::bytes::concat(&[
                                &schema.description,
                                b" On this backend a sub-agent reads only: its tools are [\"inspect\"]. Several asked in one message run side by side.",
                            ]),
                            input_schema: if prompt.served.contains(&llm::Served::InspectAgent) {
                                schema.schema
                            } else {
                                json::sub_agent_schema(&schema.schema)
                            },
                        })
                        .expect("inventory capacity");
                }
                protocol::ToolKind::Owned(
                    Tool::Read | Tool::List | Tool::Search | Tool::Write | Tool::Edit | Tool::Shell | Tool::Job,
                ) => {}
                protocol::ToolKind::Finish if self.result_contract() => {}
                protocol::ToolKind::Wait
                | protocol::ToolKind::Save
                | protocol::ToolKind::Deliver
                | protocol::ToolKind::Finish
                | protocol::ToolKind::Owned(Tool::Remove) => {
                    tools
                        .push(mcp::Tool {
                            name: schema.name,
                            description: schema.description,
                            input_schema: schema.schema,
                        })
                        .expect("inventory capacity");
                }
            }
        }
        for descriptor in &prompt.served {
            match descriptor {
                llm::Served::Host(tool) => tools
                    .push(mcp::Tool {
                        name: tool.name.clone(),
                        description: tool.description.clone(),
                        input_schema: tool.schema.clone(),
                    })
                    .expect("host inventory capacity"),
                llm::Served::Wait
                | llm::Served::SubAgent
                | llm::Served::InspectAgent
                | llm::Served::Save
                | llm::Served::Deliver
                | llm::Served::Finish => {}
            }
        }
        tools.into_boxed()
    }

    pub(super) fn store_instructions(&mut self, now: Time, port: u16, below: &mut Queue<Below>) {
        self.files.port = port;
        let bytes = match self.current.request() {
            Some(Complete { prompt, .. }) => prompt.system.clone(),
            None => {
                unreachable!("startup retains its prompt")
            }
        };
        if let Some(given) = &mut self.given {
            given.push(super::Given::Instructions(bytes.clone()));
            if let Some(server) = self.startup.server() {
                given.push(super::Given::Tools(Box::from(server.tool_list())));
            }
        }
        self.file(
            Step::Instructions,
            file::Request::Store {
                owner: self.token(Owner::Files),
                root: self.files.run.expect("private run root"),
                path: b"instructions.md".as_slice().into(),
                bytes,
                expected: file::Expect::Any,
                no_follow: true,
            },
            now,
            below,
        );
    }

    pub(super) fn file_event(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        event: file::Event,
        descriptor: Option<kernel::Fd>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        let Some(step) = self.files.pending.take() else {
            self.unasked(env, up, below);
            return;
        };
        let success = self.files.accept(step, event, descriptor);
        if self.startup.phase() == State::Ending {
            if success && step == Step::CloseRoot {
                self.settings.directory = None;
            }
            return;
        }
        if !success {
            self.fail(
                env,
                llm::Failure::Program { exit: None },
                b"smith: the private program files could not be prepared",
                up,
                below,
            );
            return;
        }
        match step {
            Step::Runs => self.file(
                Step::Run,
                file::Request::OpenPrivate {
                    owner: self.token(Owner::Files),
                    root: self.files.runs.expect("runs root"),
                    path: self.names.run.as_slice().into(),
                },
                env.now,
                below,
            ),
            Step::Run if self.settings.workspace.is_none() => self.file(
                Step::Work,
                file::Request::MakeDirectory {
                    owner: self.token(Owner::Files),
                    root: self.files.run.expect("private run root"),
                    path: b"work".as_slice().into(),
                    mode: 0o700,
                },
                env.now,
                below,
            ),
            Step::Run | Step::Work => self.prepare_invocation(env, up, below),
            Step::Instructions if self.compaction() => self.launch(env, up, below),
            Step::Instructions => {
                let bytes = self.mcp_configuration();
                self.file(
                    Step::Mcp,
                    file::Request::Store {
                        owner: self.token(Owner::Files),
                        root: self.files.run.expect("run root"),
                        path: b"mcp.json".as_slice().into(),
                        bytes,
                        expected: file::Expect::Any,
                        no_follow: true,
                    },
                    env.now,
                    below,
                );
            }
            Step::Mcp => {
                let path = skein_lib::bytes::concat(&[
                    &self.grant.as_ref().expect("installed source").source,
                    b"/settings.json",
                ]);
                self.file(
                    Step::Settings,
                    file::Request::Store {
                        owner: self.token(Owner::Files),
                        root: self.settings.directory.expect("programs root").file,
                        path,
                        bytes: SETTINGS.into(),
                        expected: file::Expect::Any,
                        no_follow: true,
                    },
                    env.now,
                    below,
                );
            }
            Step::Settings => self.launch(env, up, below),
            Step::RemoveResidue
            | Step::RemoveMcp
            | Step::RemoveInstructions
            | Step::CloseRun
            | Step::RemoveWork
            | Step::RemoveRun
            | Step::CloseRuns
            | Step::CloseRoot => {}
        }
    }

    pub(super) fn unasked(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        match self.startup.phase() {
            State::Ending | State::Ended => {}
            State::Idle | State::Checking | State::Starting | State::Running => {
                self.fail(env, llm::Failure::Program { exit: None }, UNASKED, up, below);
            }
        }
    }

    fn mcp_configuration(&self) -> Box<[u8]> {
        mcp_configuration(
            &self.settings.relay,
            self.files.port,
            self.startup.server().expect("listening server").secret(),
        )
    }

    fn file(&mut self, step: Step, request: file::Request, now: Time, below: &mut Queue<Below>) {
        assert!(self.files.pending.is_none(), "one private file operation at a time");
        self.files.pending = Some(step);
        below.push(Below::File { request, deadline: now.saturating_add(self.settings.startup) });
    }

    pub(super) fn cleanup(&mut self, now: Time, below: &mut Queue<Below>) {
        if self.files.pending.is_some() || self.native.is_some() {
            return;
        }
        let Some(root) = self.settings.directory else {
            self.startup.ended(&mut self.server_up, below);
            return;
        };
        if let Some(residue) = &self.files.residue {
            let (root, name) = if self.files.residue_source == Some(Step::Settings) {
                (
                    root.descriptor,
                    skein_lib::bytes::concat(&[&self.grant.as_ref().expect("source").source, b"/", &residue.name]),
                )
            } else {
                (self.files.run_descriptor.expect("run descriptor"), residue.name.clone())
            };
            self.file(
                Step::RemoveResidue,
                file::Request::Remove { owner: self.token(Owner::Files), root, name, directory: false },
                now,
                below,
            );
        } else if self.files.mcp {
            self.file(
                Step::RemoveMcp,
                file::Request::Remove {
                    owner: self.token(Owner::Files),
                    root: self.files.run_descriptor.expect("opened run descriptor"),
                    name: b"mcp.json".as_slice().into(),
                    directory: false,
                },
                now,
                below,
            );
        } else if self.files.instructions {
            self.file(
                Step::RemoveInstructions,
                file::Request::Remove {
                    owner: self.token(Owner::Files),
                    root: self.files.run_descriptor.expect("opened run descriptor"),
                    name: b"instructions.md".as_slice().into(),
                    directory: false,
                },
                now,
                below,
            );
        } else if self.files.work {
            self.file(
                Step::RemoveWork,
                file::Request::Remove {
                    owner: self.token(Owner::Files),
                    root: self.files.run_descriptor.expect("opened run descriptor"),
                    name: b"work".as_slice().into(),
                    directory: true,
                },
                now,
                below,
            );
        } else if let Some(run) = self.files.run {
            self.file(Step::CloseRun, file::Request::Close { owner: self.token(Owner::Files), file: run }, now, below);
        } else if self.files.remove_run {
            self.file(
                Step::RemoveRun,
                file::Request::Remove {
                    owner: self.token(Owner::Files),
                    root: self.files.runs_descriptor.expect("opened runs descriptor"),
                    name: self.names.run.as_slice().into(),
                    directory: true,
                },
                now,
                below,
            );
        } else if let Some(runs) = self.files.runs {
            self.file(
                Step::CloseRuns,
                file::Request::Close { owner: self.token(Owner::Files), file: runs },
                now,
                below,
            );
        } else {
            self.file(
                Step::CloseRoot,
                file::Request::Close { owner: self.token(Owner::Files), file: root.file },
                now,
                below,
            );
        }
    }
}

pub(super) fn mcp_configuration(relay_path: &[u8], server_port: u16, secret: &[u8]) -> Box<[u8]> {
    let relay = json::quote(relay_path, 32_768).expect("validated relay path");
    let port = Decimal::of(u64::from(server_port));
    skein_lib::bytes::concat(&[
        b"{\"mcpServers\":{\"smith\":{\"type\":\"stdio\",\"command\":",
        &relay,
        b",\"args\":[\"--mcp-relay\",\"127.0.0.1:",
        port.as_bytes(),
        b"\"],\"env\":{\"SMITH_MCP_SECRET\":\"",
        secret,
        b"\"}}}}",
    ])
}

#[cfg(test)]
mod tests;
