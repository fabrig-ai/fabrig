//! Lazy child startup and private entropy-derived names (smith/docs/design/protocol/programs.md, 3, smith/docs/design/protocol/programs-claude-code.md, 1.1 and 1.6).
//! Keeps no login; separates launch failures from the program's subscription status.

use super::Complete;
use super::Owner;
use super::{Backend, Below, State};
use crate::{
    Command, Ended, Launch, PROGRAM_CHILD_EXEC_FAILED, PROGRAM_CHILD_MISSING, PROGRAM_CHILD_SETUP_FAILED, STATUS,
    Status, configuration_directory, environment, mcp,
};
use alloc::boxed::Box;
use skein_io::{self as io, kernel};
use skein_lib::{Decimal, Env, List, Queue, Secret, Writer, sha256};
use smith_domain::llm;
use smith_protocol_llm::{self as protocol, ToDomain};

const COULD_NOT_START: &[u8] = b"smith: the program could not start: ";

fn check_detail(prefix: &[u8], path: &[u8], suffix: &[u8], detail: &[u8]) -> Box<[u8]> {
    let separator = if detail.is_empty() { b"".as_slice() } else { b"\n" };
    let parts = [prefix, path, suffix, separator, detail];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded status diagnostic");
    }
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("status diagnostic room");
    }
    writer.finish()
}

pub(super) struct Names {
    pub mcp: Secret,
    pub run: [u8; 32],
}

impl Names {
    pub fn new(entropy: &Secret) -> Self {
        let mut mcp_hash = sha256::Sha256::new();
        mcp_hash.update(entropy.expose());
        mcp_hash.update(b"mcp");
        let mcp = Secret::new(Box::from(mcp_hash.finish().as_slice()));
        let mut run_hash = sha256::Sha256::new();
        run_hash.update(entropy.expose());
        run_hash.update(b"run");
        let run_hex = mcp::secret_text(&run_hash.finish());
        let mut run = [0; 32];
        for (target, source) in run.iter_mut().zip(run_hex) {
            *target = source;
        }
        Self { mcp, run }
    }
}

impl Backend {
    pub(super) fn start(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        request: Complete,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        let (owner, name) = (request.owner, request.grant);
        if self.startup.phase() != State::Idle {
            self.current.claim(owner, up);
            self.fail(env, llm::Failure::Invalid, b"smith: a program conversation is already started", up, below);
            return;
        }
        self.begin_prompt(request.observation.is_some());
        self.current.claim(owner, up);
        let valid = match &self.grant {
            Some(grant) => match name {
                Some(name) => {
                    name.account == grant.name.account
                        && name.generation <= grant.name.generation
                        && env.now < grant.lapses
                }
                None => false,
            },
            None => false,
        };
        if !valid {
            self.fail(env, llm::Failure::SignedOut, b"smith: the program source grant is unavailable", up, below);
            return;
        }
        let files_unavailable = match &self.settings.run_files {
            super::RunFiles::Programs | super::RunFiles::Host { .. } => false,
            super::RunFiles::Unavailable => true,
        };
        if files_unavailable {
            self.fail(
                env,
                llm::Failure::Program { exit: None },
                b"smith: SMITH_PROGRAM_FILES is not an existing private absolute directory",
                up,
                below,
            );
            return;
        }
        if self.files.prepared() {
            self.current.retain(request, up);
            self.startup.prepare(&mut self.server_up, below);
            self.prepare_invocation(env, up, below);
            return;
        }
        // The programs root still anchors the source, but may be path-only.
        let root = match self.working_root() {
            Some(root) if self.settings.directory.is_some() => root,
            Some(_) | None => {
                self.fail(env, llm::Failure::SignedOut, b"smith: the program source is not signed in", up, below);
                return;
            }
        };
        let Ok(configuration) =
            configuration_directory(&self.settings.program, &self.grant.as_ref().expect("validated grant").source)
        else {
            self.fail(env, llm::Failure::Invalid, b"smith: invalid program source", up, below);
            return;
        };
        let Ok(environment) = environment(&self.settings.environment, &configuration) else {
            self.fail(env, llm::Failure::Program { exit: None }, b"smith: invalid program environment", up, below);
            return;
        };
        self.current.retain(request, up);
        let mut arguments = List::with_capacity(2);
        for argument in STATUS {
            arguments.push(Box::from(argument)).expect("status arguments");
        }
        let mut arguments = arguments.into_boxed();
        let program = self.executable(&mut arguments);
        let mut requests = Queue::uncapped();
        let check = Command::new(
            self.token(Owner::Status),
            Launch { program, arguments, environment, root, directory: Box::default(), reach: None },
            env.now.saturating_add(self.settings.startup),
            self.settings.receiving.max_failure_bytes,
            &mut requests,
        );
        for _ in 0..requests.len() {
            below.push(Below::Io(requests.pop().expect("command request")));
        }
        self.startup.checking(check, &mut self.server_up, below);
    }

    pub(super) fn progress(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        self.consume_stdout(env, up, below);
        self.checked(env, up, below);
        self.server_events(env, up, below);
        self.switch_progress(env, up, below);
        if self.stopping.intent() == super::stopping::Intent::YieldRequested {
            self.yield_for_wind_down(env, up, below);
        }
        if self.startup.phase() == State::Ending && self.process.child().is_none() && !self.process.spawning() {
            self.startup.close_server(&mut self.server_up, below);
        }
        if self.startup.phase() == State::Ending
            && self.startup.check().is_none()
            && self.process.settled()
            && (self.startup.server().is_none() || self.startup.server_ended())
        {
            self.cleanup(env.now, below);
        }
    }

    fn checked(&mut self, env: &Env<protocol::ComponentLimits>, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
        let path = &self.settings.program.claude;
        let (status, exit, detail) = match match self.startup.check() {
            Some(check) => check.ended(),
            None => None,
        } {
            Some(Ended::Exited { exit: kernel::Exit::Code(code), stdout, detail }) => {
                let (status, detail) = match code {
                    PROGRAM_CHILD_MISSING => {
                        (Status::Unreadable, check_detail(b"smith: the program is missing: ", path, b"", detail))
                    }
                    PROGRAM_CHILD_EXEC_FAILED => (
                        Status::Unreadable,
                        check_detail(
                            b"smith: the program can't run: ",
                            path,
                            b" is denied execute, by the run's reach or its mode",
                            detail,
                        ),
                    ),
                    PROGRAM_CHILD_SETUP_FAILED => {
                        (Status::Unreadable, check_detail(COULD_NOT_START, path, b"", detail))
                    }
                    _ => (crate::status(code, stdout.unwrap_or_default()), detail.into()),
                };
                (status, Some(u32::from(code)), detail)
            }
            Some(Ended::Exited { exit: kernel::Exit::Signal(signal), detail, .. }) => {
                (Status::Unreadable, Some(128_u32.checked_add(signal).expect("signal code")), detail.into())
            }
            Some(Ended::Unspawned { detail }) => {
                (Status::Unreadable, None, check_detail(COULD_NOT_START, path, b"", detail))
            }
            Some(Ended::Deadline { detail }) => (Status::Unreadable, None, detail.into()),
            None => return,
        };
        self.startup.checked(&mut self.server_up, below);
        if self.startup.phase() == State::Ending {
            return;
        }
        match status {
            Status::Usable => {
                self.startup.prepare(&mut self.server_up, below);
                self.open_runs(env.now, below);
            }
            Status::NotSignedIn | Status::Otherwise(_) => self.fail(
                env,
                llm::Failure::SignedOut,
                b"smith: the program source is not signed in through a subscription",
                up,
                below,
            ),
            Status::Unreadable => self.fail(env, llm::Failure::Program { exit }, &detail, up, below),
        }
    }

    pub(super) fn server_events(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        for _ in 0..self.server_up.capacity() {
            let event = self.server_up.pop();
            match event {
                Some(mcp::Up::Listening { port }) => {
                    if self.startup.phase() == State::Starting {
                        self.store_instructions(env.now, port, below);
                    }
                }
                Some(mcp::Up::Connected) => {}
                Some(prompt @ mcp::Up::Prompt { .. }) => self.permission(prompt, below),
                Some(call @ mcp::Up::Call { .. }) => {
                    self.calls.push(call).expect("server bounds admitted calls");
                    self.match_calls(below);
                }
                Some(mcp::Up::Cancel { call }) => self.drop_call(call, up, below),
                Some(mcp::Up::Ended(_)) => {
                    self.mcp_ended(env, up, below);
                }
                None => break,
            }
        }
    }

    pub(super) fn launch(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        let Some(launch) = self.launch_spec() else {
            self.fail(
                env,
                llm::Failure::Program { exit: None },
                b"smith: the program command exceeds its bounds",
                up,
                below,
            );
            return;
        };
        if let Some(given) = &mut self.given {
            given.push(super::Given::Arguments(launch.args.clone()));
        }
        if !self.compaction() && !self.startup.resuming() {
            self.first_prompt_measure(env.now);
        }
        below.push(Below::Io(io::Request::Spawn { owner: self.token(Owner::Program), spawn: launch }));
        self.process.spawn();
        self.startup.launch(env.now.saturating_add(self.settings.startup), &mut self.server_up, below);
    }

    pub(super) fn mcp_ended(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        // Relay EOF can precede waitpid. Let the child and stderr settle
        // before choosing its program fault (smith/docs/design/protocol/programs-claude-code.md, 1.6).
        let waiting = self.startup.phase() == State::Running && self.process.child().is_some();
        let until =
            if waiting && !self.startup.switching() { Some(env.now.saturating_add(self.settings.grace)) } else { None };
        self.startup.relay_ended(until, &mut self.server_up, below);
        if !self.startup.switching()
            && !waiting
            && self.startup.phase() != State::Ending
            && self.startup.phase() != State::Ended
        {
            self.fail_program(env, b"smith: the MCP server ended", up, below);
        }
    }

    fn executable(&self, arguments: &mut Box<[Box<[u8]>]>) -> Box<[u8]> {
        match self.settings.parent {
            None => self.settings.program.claude.clone(),
            Some(parent) => {
                let capacity = u32::try_from(arguments.len())
                    .expect("bounded program argv")
                    .checked_add(3)
                    .expect("wrapper argv fits");
                let mut wrapped = List::with_capacity(capacity);
                wrapped.push(Box::from(crate::PROGRAM_CHILD_FLAG.as_bytes())).expect("wrapper flag");
                wrapped.push(Box::from(Decimal::of(u64::from(parent)).as_bytes())).expect("wrapper parent");
                wrapped.push(self.settings.program.claude.clone()).expect("wrapper program");
                for argument in core::mem::replace(arguments, Box::new([])) {
                    wrapped.push(argument).expect("direct argv fits wrapper");
                }
                *arguments = wrapped.into_boxed();
                self.settings.relay.clone()
            }
        }
    }

    fn working_root(&self) -> Option<kernel::Fd> {
        let private = match &self.settings.run_files {
            super::RunFiles::Programs => match self.settings.directory {
                Some(root) => Some(root.descriptor),
                None => None,
            },
            super::RunFiles::Host { root, .. } => Some(*root),
            super::RunFiles::Unavailable => return None,
        };
        match self.settings.workspace {
            Some(workspace) => Some(workspace.descriptor),
            None => private,
        }
    }

    pub(super) fn launch_spec(&mut self) -> Option<kernel::Spawn> {
        let prompt = &self.current.request()?.prompt;
        let outcome = &self.current.request()?.outcome;
        if !super::compact::is_compaction(prompt) {
            match &prompt.choice {
                llm::ToolChoice::Only(_) | llm::ToolChoice::None => {
                    self.stopping.intend(super::stopping::Intent::Finishing);
                }
                llm::ToolChoice::Auto => {}
            }
        }
        let schema = if self.result_contract() {
            let contract = protocol::finish_schema(outcome, self.settings.contract_bytes).ok()?;
            mcp::json::outcome_schema(&contract, self.settings.contract_bytes)?
        } else {
            Box::default()
        };
        let root = self.working_root()?;
        let directory = if self.settings.workspace.is_some() {
            Box::default()
        } else {
            skein_lib::bytes::concat(&[&self.run_relative(), b"/work"])
        };
        let configuration = configuration_directory(&self.settings.program, &self.grant.as_ref()?.source).ok()?;
        let instructions = self.run_path(b"instructions.md");
        let mcp_file = self.run_path(b"mcp.json");
        let mut arguments = if super::compact::is_compaction(prompt) {
            super::compact::arguments(
                prompt,
                &instructions,
                &self.startup.session(),
                self.settings.workspace.is_none(),
                self.settings.keep_program_prompt,
            )?
        } else {
            arguments(
                &prompt.model,
                prompt.effort.as_deref(),
                prompt.speed.as_deref(),
                &instructions,
                &mcp_file,
                &schema,
                self.settings.max_turns,
                &self.startup.session(),
                &super::policy::tools_flag(prompt.tools),
                self.settings.workspace.is_none(),
                self.settings.keep_program_prompt,
            )?
        };
        if self.startup.resuming() {
            for argument in &mut arguments {
                if argument.as_ref() == b"--session-id" {
                    *argument = b"--resume".as_slice().into();
                }
            }
            self.resume_input()?;
        } else if super::compact::is_compaction(prompt) {
            self.compaction_input()?;
        } else {
            self.outgoing = super::stream::user_message(prompt, self.settings.input_bytes);
        }
        self.outgoing.as_ref()?;
        let program = self.executable(&mut arguments);
        Some(kernel::Spawn {
            reach: None,
            program,
            args: arguments,
            env: super::replies::environment(&self.settings.environment, &configuration, self.run_time)?,
            root,
            dir: directory,
            pipes: Box::new([
                kernel::Pipe { child: 0, way: kernel::Way::In, parent: None },
                kernel::Pipe { child: 1, way: kernel::Way::Out, parent: None },
                kernel::Pipe { child: 2, way: kernel::Way::Out, parent: None },
            ]),
        })
    }
}

/// The program's exact argv, keeping inline schema and empty built-ins as whole arguments.
#[expect(clippy::too_many_arguments, reason = "each independent argv value remains a whole argument")]
pub(super) fn arguments(
    model: &[u8],
    effort: Option<&[u8]>,
    speed: Option<&[u8]>,
    instructions: &[u8],
    mcp_file: &[u8],
    schema: &[u8],
    max_turns: u32,
    session: &[u8],
    tools: &[u8],
    no_workspace: bool,
    keep_program_prompt: bool,
) -> Option<Box<[Box<[u8]>]>> {
    let turns = Decimal::of(u64::from(max_turns));
    let mut arguments = List::with_capacity(36);
    for flag in [
        b"-p".as_slice(),
        b"--input-format",
        b"stream-json",
        b"--output-format",
        b"stream-json",
        b"--verbose",
        b"--include-partial-messages",
        b"--setting-sources",
        b"user",
        b"--model",
    ] {
        arguments.push(Box::from(flag)).ok()?;
    }
    arguments.push(Box::from(model)).ok()?;
    if let Some(effort) = effort {
        arguments.push(Box::from(b"--effort".as_slice())).ok()?;
        arguments.push(Box::from(effort)).ok()?;
    }
    if speed == Some(b"fast".as_slice()) {
        arguments.push(Box::from(b"--settings".as_slice())).ok()?;
        arguments.push(Box::from(br#"{"fastMode": true}"#.as_slice())).ok()?;
    }
    let permission = skein_lib::bytes::concat(&[b"mcp__", mcp::SERVER, b"__", mcp::PROMPT_TOOL]);
    let prompt_flag: &[u8] = if keep_program_prompt { b"--append-system-prompt-file" } else { b"--system-prompt-file" };
    for argument in [prompt_flag, instructions, b"--mcp-config", mcp_file, b"--strict-mcp-config"] {
        arguments.push(Box::from(argument)).ok()?;
    }
    if no_workspace {
        arguments.push(Box::from(b"--disable-slash-commands".as_slice())).ok()?;
    }
    for argument in [
        b"--permission-prompt-tool".as_slice(),
        permission.as_ref(),
        b"--tools",
        if no_workspace { b"" } else { tools },
        b"--max-turns",
        turns.as_bytes(),
        b"--session-id",
        session,
    ] {
        arguments.push(Box::from(argument)).ok()?;
    }
    if !schema.is_empty() {
        arguments.push(Box::from(b"--json-schema".as_slice())).ok()?;
        arguments.push(Box::from(schema)).ok()?;
    }
    Some(arguments.into_boxed())
}
