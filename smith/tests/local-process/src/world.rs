//! The shared harness owns every loop, hosted admission and descriptor lifecycle.
//! This module supplies scenario configuration and the fake machine's filesystem
//! and git face, never process routing (testing-tiers.md, section 1, and testing.md, sections 3.2 and 5).
use crate::credential_fixture;
use crate::{
    process::{self, Finalizer, Launch, Proc},
    referee::{CheckoutRead, Ending, Run},
    terminal::{Action, Terminal},
};
use skein_fake_checkout::git::{Remote, Tree};
use skein_fake_checkout::{Checkout, git};
use skein_fake_llm_domain::api;
use skein_fake_machine::{How, Is, Machine as Filesystem, Opened};
use skein_io::kernel;
use skein_lib::{Duration, Queue, Wall};
use skein_world::{HostedProgram, Memory, Outcome};
use smith_local_domain as local;
use smith_local_shell::credentials::token_limits;
use smith_local_world::git::History;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

mod checked;
mod composition;
mod key;
mod lending;
mod program;
pub use key::provider as key_provider;
pub(crate) use lending::login_token;
pub use lending::{Lending, login_at};

/// Both placements enter the same shell and local policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Placement {
    Spawned,
    InProcess,
}

/// Credential state at the next shell startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authentication {
    SignIn,
    Refresh,
    Refused,
    Proactive,
    /// An existing sign-in record serves the run without a token exchange.
    Current,
}

/// Files surviving separate invocations of the shared shell.
pub struct Files {
    scratch: skein_scratch::Scratch,
    programs: Rc<RefCell<program::Files>>,
}

impl Files {
    #[must_use]
    pub fn new() -> Self {
        Self { scratch: skein_scratch::Scratch::new("smith-local-process"), programs: Rc::default() }
    }
    #[must_use]
    pub fn path(&self) -> &Path {
        self.scratch.path()
    }
}
impl Default for Files {
    fn default() -> Self {
        Self::new()
    }
}

fn scripts() -> Box<[api::Script]> {
    let mut turns = Vec::new();
    for answer in ["First answer", "Second answer", "Third answer"] {
        turns.push(smith_agent_world::fixture::calls(
            Box::new([
                api::Line::Text { text: b"Finishing now".as_slice().into() },
                api::Line::Call {
                    name: b"finish".as_slice().into(),
                    arguments: format!("{{\"form\":\"report\",\"text\":\"{answer}\",\"fields\":{{}}}}")
                        .into_bytes()
                        .into(),
                },
            ]),
            1,
        ));
    }
    Box::new([api::Script { pace: None, cue: b"@local-shell".as_slice().into(), turns: turns.into() }])
}

fn reading_scripts() -> Box<[api::Script]> {
    let mut turns = Vec::new();
    for _ in 0..3 {
        turns.push(smith_agent_world::fixture::calls(
            Box::new([api::Line::Call {
                name: b"read".as_slice().into(),
                arguments: br#"{"path":"original.txt"}"#.as_slice().into(),
            }]),
            1,
        ));
    }
    turns.push(smith_agent_world::fixture::calls(
        Box::new([
            api::Line::Text { text: b"Finishing after the reads".as_slice().into() },
            api::Line::Call {
                name: b"finish".as_slice().into(),
                arguments: br#"{"form":"report","text":"After three tools","fields":{}}"#.as_slice().into(),
            },
        ]),
        1,
    ));
    Box::new([api::Script { pace: None, cue: b"@local-shell".as_slice().into(), turns: turns.into() }])
}

/// A wait call in the opening response, followed by the selected report.
#[must_use]
pub fn crossing_scripts(text: &[u8]) -> Box<[api::Script]> {
    let mut scripts = waiting_scripts();
    let mut turns = scripts[0].turns.to_vec();
    let wait = turns.remove(1).lines[0].clone();
    turns[0].lines = Box::new([api::Line::Text { text: b"Starting now".as_slice().into() }, wait]);
    turns[0].finish = api::Finish::ToolCalls;
    turns[1].lines = Box::new([api::Line::Call {
        name: b"finish".as_slice().into(),
        arguments: format!("{{\"form\":\"report\",\"text\":\"{}\",\"fields\":{{}}}}", String::from_utf8_lossy(text))
            .into_bytes()
            .into(),
    }]);
    scripts[0].turns = turns.into();
    scripts
}

fn waiting_scripts() -> Box<[api::Script]> {
    Box::new([api::Script {
        pace: None,
        cue: b"@local-shell".as_slice().into(),
        turns: Box::new([
            smith_agent_world::fixture::says(
                Box::new([api::Line::Text { text: b"Starting now".as_slice().into() }]),
                1,
            ),
            smith_agent_world::fixture::calls(
                Box::new([api::Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                1,
            ),
            smith_agent_world::fixture::calls(
                Box::new([
                    api::Line::Text { text: b"Read follow-up".as_slice().into() },
                    api::Line::Call {
                        name: b"finish".as_slice().into(),
                        arguments: br#"{"form":"report","text":"Read follow-up","fields":{}}"#.as_slice().into(),
                    },
                ]),
                1,
            ),
        ]),
    }])
}

fn filtered_scripts() -> Box<[api::Script]> {
    Box::new([api::Script {
        pace: None,
        cue: b"@local-shell".as_slice().into(),
        turns: Box::new([api::Turn {
            lines: Box::new([api::Line::Text { text: b"Filtered".as_slice().into() }]),
            finish: api::Finish::ContentFilter,
            tokens: 1,
        }]),
    }])
}

fn change_scripts() -> Box<[api::Script]> {
    let turns = [
        ("write", "{\"path\":\"result.txt\",\"content\":\"new\\n\"}"),
        (
            "finish",
            "{\"form\":\"change\",\"text\":\"\",\"fields\":{\"title\":\"Updated result\",\"body\":\"Created the result file\"}}",
        ),
        (
            "finish",
            "{\"form\":\"change\",\"text\":\"\",\"fields\":{\"title\":\"Updated result\",\"body\":\"Created the result file\"}}",
        ),
        (
            "finish",
            "{\"form\":\"change\",\"text\":\"\",\"fields\":{\"title\":\"Updated result\",\"body\":\"Created the result file\"}}",
        ),
    ];
    Box::new([api::Script {
        pace: None,
        cue: b"@local-shell".as_slice().into(),
        turns: turns
            .into_iter()
            .map(|(name, arguments)| {
                smith_agent_world::fixture::calls(
                    Box::new([api::Line::Call {
                        name: name.as_bytes().into(),
                        arguments: arguments.as_bytes().into(),
                    }]),
                    1,
                )
            })
            .collect(),
    }])
}

// Shared scenario data: any tier can select these same provider turns.
fn tool_scripts() -> Box<[api::Script]> {
    let turns = [
        ("read", r#"{"path":"original.txt"}"#),
        ("search", r#"{"pattern":"original","path":"original.txt"}"#),
        ("edit", r#"{"path":"original.txt","edits":[{"old":"original","new":"edited"}]}"#),
        ("write", r#"{"path":"result.txt","content":"new\n"}"#),
        ("shell", r#"{"command":"printf 'ran\n' > command.txt"}"#),
        (
            "finish",
            r#"{"form":"change","text":"","fields":{"title":"Updated result","body":"Created the result file"}}"#,
        ),
    ];
    Box::new([api::Script {
        pace: None,
        cue: b"@local-shell".as_slice().into(),
        turns: turns
            .into_iter()
            .map(|(name, arguments)| {
                smith_agent_world::fixture::calls(
                    Box::new([api::Line::Call {
                        name: name.as_bytes().into(),
                        arguments: arguments.as_bytes().into(),
                    }]),
                    1,
                )
            })
            .collect(),
    }])
}

/// Checkout observations shared only by the machine and outside referee.
#[derive(Clone)]
pub struct CheckoutView(Rc<RefCell<Option<(Checkout, History, u64)>>>, Option<Vec<u8>>);
impl CheckoutRead for CheckoutView {
    fn borrowed_notice(&self) -> Option<Vec<u8>> {
        self.1.clone()
    }
    fn head(&self) -> Option<Vec<u8>> {
        self.0.borrow().as_ref().map(|(_, _, head)| format!("{head:040x}").into_bytes())
    }
    fn message(&self, commit: &[u8]) -> Vec<u8> {
        let commit = u64::from_str_radix(std::str::from_utf8(commit).expect("head"), 16).expect("object");
        self.0.borrow().as_ref().expect("checkout").1.commit_message(commit).to_vec()
    }
    fn files(&self, commit: &[u8]) -> Tree {
        let commit = u64::from_str_radix(std::str::from_utf8(commit).expect("head"), 16).expect("object");
        self.0.borrow().as_ref().expect("checkout").1.tree(commit)
    }
}
/// The fake disk and checkout, outside every process heap.
pub struct Machine {
    files: Filesystem,
    master: Opened,
    checkout: CheckoutView,
    commands: Vec<Box<[Box<[u8]>]>>,
    chat_path: PathBuf,
    foreign_on_turn: Option<(PathBuf, Box<[u8]>)>,
    head_unreadable: bool,
    checked_change: bool,
}

// Like Git's symlink blobs, the byte-only tree keeps a link's target, not the contents it names.
fn current_tree(files: &mut Filesystem, master: Opened) -> Tree {
    let root = files.open(master, b"repo", How::Directory).expect("repo");
    let mut pending = vec![(root, Vec::<u8>::new())];
    let mut tree = Tree::new();
    while let Some((directory, prefix)) = pending.pop() {
        for (kind, name) in files.list(directory, 32, 4096).expect("bounded fixture tree") {
            if name.as_ref() == b".git" {
                continue;
            }
            let path = [prefix.as_slice(), name.as_ref()].concat();
            match kind {
                skein_fake_machine::Is::Directory => {
                    let opened = files.open(directory, &name, How::Directory).expect("directory");
                    pending.push((opened, [path.as_slice(), b"/"].concat()));
                }
                skein_fake_machine::Is::File => {
                    let opened = files.open(directory, &name, How::ReadNoFollow).expect("file");
                    tree.insert(path, files.read(opened, 0, 8192).expect("fixture bytes"));
                    files.close(opened);
                }
                skein_fake_machine::Is::Link => {
                    let opened = files.open(directory, &name, How::PathNoFollow).expect("link");
                    tree.insert(path, files.link_target(opened).expect("fixture link target"));
                    files.close(opened);
                }
                _ => panic!("fixture uses only directories, regular files and symbolic links"),
            }
        }
        files.close(directory);
    }
    tree
}

impl Machine {
    fn git_reply(&mut self, args: &[Box<[u8]>]) -> (Box<[u8]>, u8) {
        if self.head_unreadable && args.iter().map(AsRef::as_ref).eq([b"rev-parse".as_slice(), b"HEAD"]) {
            return (Box::new([]), 128);
        }
        let tree = current_tree(&mut self.files, self.master);
        let mut shared = self.checkout.0.borrow_mut();
        let (checkout, history, head) = shared.as_mut().expect("git fixture");
        checkout.replace_tree(b"work", &tree);
        let verb = args.first().expect("git verb").as_ref();
        let bytes = match verb {
            b"rev-parse" if args.len() == 2 => format!("{head:040x}\n").into_bytes(),
            b"rev-parse" => return (Box::new([]), 1),
            b"status" => {
                let previous = history.tree(*head);
                let mut changed = Vec::new();
                for (path, bytes) in &tree {
                    if previous.get(path) != Some(bytes) {
                        changed.extend_from_slice(b" M ");
                        changed.extend_from_slice(path);
                        changed.push(0);
                    }
                }
                for path in previous.keys() {
                    if !tree.contains_key(path) {
                        changed.extend_from_slice(b" D ");
                        changed.extend_from_slice(path);
                        changed.push(0);
                    }
                }
                changed
            }
            b"add" => Vec::new(),
            b"-c" => {
                *head = git::commit(history, checkout, b"work", *head, args.last().expect("commit message"))
                    .expect("local commit parent")
                    .expect("changed tree");
                Vec::new()
            }
            b"log" => {
                let pattern = &args[3];
                let trailer = &pattern[b"--grep=^".len()..pattern.len() - 1];
                let mut at = Some(*head);
                let mut found = Vec::new();
                while let Some(commit) = at {
                    let message = history.commit_message(commit);
                    if message.split(|byte| *byte == b'\n').any(|line| line == trailer) {
                        found = format!("{commit:040x}\0").into_bytes();
                        found.extend_from_slice(message);
                        found.push(b'\n');
                        break;
                    }
                    at = history.parent(commit);
                }
                found
            }
            b"push" => panic!("push was not configured"),
            _ => panic!("unexpected git command {args:?}"),
        };
        (bytes.into(), 0)
    }
}
impl skein_world::Machine for Machine {
    fn open_root(&mut self, path: &[u8]) -> Result<skein_sim::Handle, kernel::Error> {
        if let Some(arguments) = path.strip_prefix(b".smith-test/git/") {
            assert!(self.commands.len() < 128, "bounded git commands");
            let arguments: Box<[Box<[u8]>]> = serde_json::from_slice(arguments).expect("exact git arguments");
            let (bytes, code) = self.git_reply(&arguments);
            self.commands.push(arguments);
            let name = format!("git-{}", self.commands.len()).into_bytes();
            let temporary =
                self.files.open(self.master, b".smith-test", How::Directory).expect("fake result namespace");
            self.files.make_directory(temporary, &name, 0o700).expect("fresh result directory");
            let root = self.files.open(temporary, &name, How::Directory).expect("result root");
            self.files.close(temporary);
            let file = self.files.open(root, b"result", How::Create { mode: 0o600 }).expect("result file");
            let mut result = vec![code];
            result.extend_from_slice(&bytes);
            self.files.write(file, 0, &result).expect("bounded result");
            self.files.close(file);
            Ok(skein_sim::Handle::new(root.raw()))
        } else {
            let path = if path == self.chat_path.as_os_str().as_encoded_bytes() {
                b"chat"
            } else {
                path.strip_prefix(b"/").unwrap_or(path)
            };
            self.files
                .open(self.master, path, How::Directory)
                .map(|root| skein_sim::Handle::new(root.raw()))
                .map_err(|_| kernel::Error::NotFound)
        }
    }
    fn open_append(
        &mut self,
        root: skein_sim::Handle,
        path: &[u8],
        mode: u32,
    ) -> Result<skein_sim::Handle, kernel::Error> {
        self.files
            .open(Opened::new(root.raw()), path, How::Append { mode })
            .map(|file| skein_sim::Handle::new(file.raw()))
            .map_err(|_| kernel::Error::NotFound)
    }
    fn close_root(&mut self, root: skein_sim::Handle) {
        self.files.close(Opened::new(root.raw()));
    }
    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        let root = self.files.open(self.master, b"chat", How::Directory).expect("chat fixture");
        for entry in std::fs::read_dir(&self.chat_path).expect("outside chat faults") {
            let entry = entry.expect("fixture entry");
            if entry.path().is_dir() {
                let _ = self.files.make_directory(root, entry.file_name().as_encoded_bytes(), 0o700);
            }
        }
        self.files.close(root);
        // The first saved turn is a live store operation, after initial layout admission.
        if matches!(&call.ask, skein_sim::Ask::Rename { to, .. } if to.as_ref() == b"0000000001.turn")
            && let Some((path, bytes)) = self.foreign_on_turn.take()
        {
            let file = self
                .files
                .open(self.master, path.as_os_str().as_encoded_bytes(), How::Create { mode: 0o600 })
                .expect("foreign file in live private store");
            self.files.write(file, 0, &bytes).expect("foreign bytes");
            self.files.close(file);
        }
        if self.checked_change && checked::command(&mut self.files, &call, answers) {
            return;
        }
        skein_fake_machine::step(&mut self.files, call, answers);
        if let Ok(root) = self.files.open(self.master, b"tokens", How::Directory) {
            if let Ok(file) = self.files.open(root, b"0.json", How::Read) {
                let bytes = self.files.read(file, 0, token_limits().record_bytes).expect("native kept record");
                self.files.close(file);
                let directory = self.chat_path.parent().expect("fixture home").join("tokens");
                credential_fixture::Tokens::new(&directory, token_limits())
                    .expect("fixture directory")
                    .save(0, &bytes)
                    .expect("outside native record observation");
            }
            self.files.close(root);
        }
    }
}

/// Choices shared by the world's named story constructors.
#[derive(Default)]
struct Behaviour {
    interrupt_on_query: bool,
    discard_facts: bool,
    change: bool,
    checked: bool,
}

/// The provider's answer in a headless product story.
#[derive(Clone, Copy)]
pub enum HeadlessReply {
    Accept,
    Wait,
    Filter,
}

/// A reusable story and its immutable hosted-launch settings.
pub struct Scenario {
    pub launch: Launch,
    pub commands: Vec<Action>,
    pub ending: Ending,
    pub interrupt_on_query: bool,
    pub terminate_on_output_end: bool,
    /// Keep the answered spawned process alive until its host sends a signal.
    pub linger_agent: bool,
    pub authentication: Option<Authentication>,
    first_query_grant: Option<(&'static [u8], u64)>,
    pub scripts: Option<Box<[api::Script]>>,
    /// Kernel faults are independent of the seed and story text.
    pub faults: skein_sim::Faults,
    /// A person line delivered when the agent reaches its wait fence.
    pub line_on_wait: Option<Box<[u8]>>,
}
/// Simulated configuration and the settled shared-harness result.
pub struct World {
    pub scenario: Scenario,
    machine: Option<Machine>,
    checkout: CheckoutView,
    memory: Memory,
    outcome: Option<Outcome<Proc, Machine>>,
    commit_message: Vec<u8>,
    first_post: Option<Wall>,
    saved_before_query: Rc<Cell<bool>>,
    programs: Rc<RefCell<program::Files>>,
    program_story: Option<smith_fake_claude::Story>,
    program_interrupt: Option<program::InterruptOnStatus>,
}
impl World {
    /// Check the ending using the invocation's retained seed.
    pub fn assert_ended(&self, ending: Ending) {
        crate::referee::review(&self.seen(), self, ending).assert_passed(self.scenario.launch.seed);
    }

    /// Adopt the workspace's chats root with its initial private chat.
    pub fn interactive(&mut self) {
        self.scenario.launch.interactive = true;
        let machine = self.machine.as_mut().expect("before the invocation");
        let root = machine.files.open(machine.master, b"chat", How::Directory).unwrap();
        machine.files.make_directory(root, b"main", 0o700).unwrap();
        machine.files.close(root);
        std::fs::create_dir_all(machine.chat_path.join("main")).unwrap();
    }

    /// The settled private records of one selected chat, observed from the fake disk.
    pub fn chat_files(&mut self, name: &[u8]) -> Vec<Box<[u8]>> {
        let machine = &mut self.outcome.as_mut().expect("settled").machine;
        let path = [b"chat/".as_slice(), name].concat();
        let root = machine.files.open(machine.master, &path, How::Directory).unwrap();
        let entries = machine.files.list(root, 16384, 1 << 20).unwrap();
        machine.files.close(root);
        entries.into_iter().map(|(_, name)| name).collect()
    }
    #[must_use]
    pub fn new(seed: u64, files: &Files, placement: Placement, answer: &[u8]) -> Self {
        Self::configured(
            seed,
            files,
            placement,
            vec![Action::Send(b"hello\n".as_slice().into()), Action::Wait(answer.into()), Action::Eof],
            Ending::Report(answer.to_vec()),
            Behaviour::default(),
        )
    }

    /// Run one headless product invocation over preopened fake-machine directories.
    #[must_use]
    pub fn headless(seed: u64, files: &Files, destinations: Finalizer, reply: HeadlessReply, exit: u8) -> Self {
        let mut world = Self::configured(
            seed,
            files,
            Placement::InProcess,
            vec![Action::Eof],
            Ending::Headless { exit },
            Behaviour::default(),
        );
        if let Some(path) = &destinations.private {
            let machine = world.machine.as_mut().expect("before invocation");
            let base = path.parent().expect("runtime base").as_os_str().as_encoded_bytes();
            machine.files.make_directory(machine.master, base, 0o700).expect("runtime base");
            let parent = machine.files.open(machine.master, base, How::Directory).expect("runtime parent");
            let name = path.file_name().expect("private leaf").as_encoded_bytes();
            machine.files.make_directory(parent, name, 0o700).expect("private startup directory");
            machine.files.close(parent);
        }
        world.scenario.launch.headless = true;
        world.scenario.launch.finalizer = Some(destinations);
        world.scenario.scripts = Some(match reply {
            HeadlessReply::Accept => scripts(),
            HeadlessReply::Wait => waiting_scripts(),
            HeadlessReply::Filter => filtered_scripts(),
        });
        world
    }

    /// Put a foreign file into the private store at its first saved turn.
    pub fn foreign_on_turn(&mut self, name: &str, bytes: &[u8]) {
        let path = self
            .scenario
            .launch
            .finalizer
            .as_ref()
            .and_then(|files| files.private.as_ref())
            .expect("private chat configured")
            .join(name);
        self.machine.as_mut().expect("before invocation").foreign_on_turn = Some((path, bytes.into()));
    }

    /// Seed a directory at a result file's destination before the invocation.
    pub fn make_directory(&mut self, path: &[u8]) {
        let machine = self.machine.as_mut().expect("before invocation");
        machine.files.make_directory(machine.master, path, 0o700).expect("fixture directory");
    }

    /// Seed the bytes of a result before the invocation.
    pub fn write_file(&mut self, path: &[u8], bytes: &[u8]) {
        let machine = self.machine.as_mut().expect("before invocation");
        let file = machine.files.open(machine.master, path, How::Create { mode: 0o600 }).expect("fixture file");
        machine.files.write(file, 0, bytes).expect("fixture bytes");
        machine.files.close(file);
    }

    /// Observe the entries and their kinds from the settled fake disk.
    pub fn directory_entries(&mut self, path: &[u8]) -> Vec<(Is, Box<[u8]>)> {
        let machine = &mut self.outcome.as_mut().expect("settled world").machine;
        let directory = machine.files.open(machine.master, path, How::Directory).expect("observed directory");
        let entries = machine.files.list(directory, 16384, 1 << 20).expect("directory entries");
        machine.files.close(directory);
        entries
    }

    /// Observe a file's complete contents from the settled fake disk.
    pub fn file_bytes(&mut self, path: &[u8]) -> Vec<u8> {
        let machine = &mut self.outcome.as_mut().expect("settled world").machine;
        let file = machine.files.open(machine.master, path, How::Read).expect("observed file");
        let size = u32::try_from(machine.files.stat(file).size).expect("finite fixture file size");
        let bytes = machine.files.read(file, 0, size).expect("file contents");
        machine.files.close(file);
        bytes
    }

    /// Keep provider reasoning before the opening report's finish call for replay.
    #[must_use]
    pub fn reasoning(seed: u64, files: &Files, placement: Placement, answer: &[u8], reasoning: &[u8]) -> Self {
        let mut world = Self::new(seed, files, placement, answer);
        let mut scripts = scripts();
        let mut lines = vec![api::Line::Opaque { bytes: reasoning.into() }];
        lines.extend_from_slice(&scripts[0].turns[0].lines);
        scripts[0].turns[0].lines = lines.into();
        world.scenario.scripts = Some(scripts);
        world
    }

    /// Three workspace reads followed by an accepted report in the same process.
    #[must_use]
    pub fn reading(seed: u64, files: &Files, placement: Placement) -> Self {
        let mut world = Self::configured(
            seed,
            files,
            placement,
            vec![
                Action::Send(b"read then report\n".as_slice().into()),
                Action::Wait(b"After three tools".as_slice().into()),
                Action::Eof,
            ],
            Ending::ReadReport(b"After three tools".to_vec()),
            Behaviour { change: true, ..Behaviour::default() },
        );
        world.scenario.launch.traced = true;
        world.scenario.launch.read_report = true;
        world.scenario.scripts = Some(reading_scripts());
        world
    }

    /// Name the product's event destination while retaining the ordinary chat story.
    #[must_use]
    pub fn traced(seed: u64, files: &Files, placement: Placement, answer: &[u8]) -> Self {
        let mut world = Self::new(seed, files, placement, answer);
        world.scenario.launch.traced = true;
        world
    }

    /// Read the settled append bytes independently of the local service.
    #[must_use]
    pub fn records(&mut self) -> Vec<smith_events::Record> {
        self.trace_records(b"events.jsonl")
    }

    /// The agent process's own stream, not its host's product observations.
    #[must_use]
    pub fn agent_records(&mut self) -> Vec<smith_events::Record> {
        self.trace_records(b"events.jsonl.agent")
    }

    fn trace_records(&mut self, path: &[u8]) -> Vec<smith_events::Record> {
        decode_records(&self.file_bytes(path))
    }

    /// Decode the headless product's JSON stdout independently of the local service.
    #[must_use]
    pub fn output_records(&self) -> Vec<smith_events::Record> {
        decode_records(self.shown())
    }

    #[must_use]
    pub fn finishing(seed: u64, files: &Files, placement: Placement) -> Self {
        Self::configured(
            seed,
            files,
            placement,
            vec![
                Action::Send(b"hello\n".as_slice().into()),
                Action::Wait(b"Finishing now".as_slice().into()),
                Action::Send(b"follow-up\n".as_slice().into()),
                Action::Wait(b"Second answer".as_slice().into()),
                Action::Eof,
            ],
            Ending::Report(b"Second answer".to_vec()),
            Behaviour::default(),
        )
    }

    /// Send a follow-up across the first turn's wait fence.
    #[must_use]
    pub fn waiting(seed: u64, files: &Files, placement: Placement) -> Self {
        let mut world = Self::configured(
            seed,
            files,
            placement,
            vec![
                Action::Send(b"hello\n".as_slice().into()),
                Action::Wait(b"Starting now".as_slice().into()),
                Action::Send(b"follow-up\n".as_slice().into()),
                Action::Wait(b"Read follow-up".as_slice().into()),
                Action::Eof,
            ],
            Ending::Report(b"Read follow-up".to_vec()),
            Behaviour::default(),
        );
        world.scenario.scripts = Some(waiting_scripts());
        world
    }

    #[must_use]
    pub fn interrupted(seed: u64, files: &Files, placement: Placement) -> Self {
        Self::configured(
            seed,
            files,
            placement,
            vec![
                Action::Send(b"hello\n".as_slice().into()),
                Action::Wait(b"interrupted: the run was cancelled".as_slice().into()),
                Action::Eof,
            ],
            Ending::Cancelled,
            Behaviour { interrupt_on_query: true, ..Behaviour::default() },
        )
    }

    /// Deliver both interrupts from the world's controls while the provider holds its response.
    #[must_use]
    pub fn dropped(seed: u64, files: &Files, placement: Placement) -> Self {
        let mut world = Self::interrupted(seed, files, placement);
        world.scenario.ending = Ending::Dropped;
        world.scenario.commands = vec![Action::Send(b"hello\n".as_slice().into())];
        world
    }

    /// Fail the second durable turn rename after the provider receives its first request.
    #[must_use]
    pub fn failed_store(seed: u64, files: &Files, placement: Placement) -> Self {
        let mut world = Self::new(seed, files, placement, b"could not be kept: write failed");
        world.scenario.ending = Ending::HostFailure;
        world
    }

    /// Fail the turn save while its read call keeps the run from answering.
    #[must_use]
    pub fn failed_store_before_answer(seed: u64, files: &Files, placement: Placement) -> Self {
        let mut world = Self::changed(seed, files, placement);
        world.scenario.ending = Ending::HostFailureBeforeAnswer;
        world
    }
    #[must_use]
    pub fn without_facts(seed: u64, files: &Files, placement: Placement, answer: &[u8]) -> Self {
        Self::configured(
            seed,
            files,
            placement,
            vec![Action::Send(b"hello\n".as_slice().into()), Action::Wait(answer.into()), Action::Eof],
            Ending::Report(answer.to_vec()),
            Behaviour { discard_facts: true, ..Behaviour::default() },
        )
    }
    #[must_use]
    pub fn changed(seed: u64, files: &Files, placement: Placement) -> Self {
        Self::changing(seed, files, placement, false)
    }

    fn changing(seed: u64, files: &Files, placement: Placement, checked: bool) -> Self {
        let mut world = Self::configured(
            seed,
            files,
            placement,
            vec![
                Action::Send(b"change it\n".as_slice().into()),
                Action::Wait(b"Change delivered".as_slice().into()),
                Action::Eof,
            ],
            Ending::Change { before: format!("{:040x}", 1).into_bytes() },
            Behaviour { change: true, checked, ..Behaviour::default() },
        );
        let local::Event::Loaded { transcript, .. } =
            load_chat(&world.scenario.launch.state_directory, &process::lower_configuration().channel_endpoints)
        else {
            unreachable!("chat codec terminal")
        };
        if let Some(history) = transcript {
            let assistant_messages = history
                .value()
                .turns
                .iter()
                .flat_map(|turn| turn.messages.iter())
                .filter(|message| message.role == smith_domain::session::llm::Role::Assistant)
                .count();
            let mut scripts = change_scripts();
            // System-cued scripts count saved assistant messages too
            // (skein/docs/design/testing/fakes/llm.md, 2.4). The skipped prefix keeps
            // the write as the first answer to this invocation.
            let mut turns = vec![scripts[0].turns[0].clone(); assistant_messages];
            turns.extend_from_slice(&scripts[0].turns);
            scripts[0].turns = turns.into();
            world.scenario.scripts = Some(scripts);
        }
        world
    }
    fn configured(
        seed: u64,
        files: &Files,
        placement: Placement,
        commands: Vec<Action>,
        ending: Ending,
        behaviour: Behaviour,
    ) -> Self {
        let Behaviour { interrupt_on_query, discard_facts, change, checked } = behaviour;
        let keep_facts = !discard_facts;
        let mut disk = Filesystem::for_user(skein_shell::effective_user());
        std::fs::create_dir_all(files.path().join("chat")).expect("chat fixture");
        let mut items =
            vec![skein_fake_machine::Item::directory(b".smith-test"), skein_fake_machine::Item::directory(b"chat")];
        for entry in std::fs::read_dir(files.path().join("chat")).expect("previous chat") {
            let entry = entry.expect("chat entry");
            let path = [b"chat/".as_slice(), entry.file_name().as_encoded_bytes()].concat();
            items.push(if entry.path().is_dir() {
                skein_fake_machine::Item::directory(&path)
            } else {
                skein_fake_machine::Item::file(&path, &std::fs::read(entry.path()).expect("chat record"))
            });
        }
        if change {
            items.push(skein_fake_machine::Item::directory(b"repo"));
            items.push(skein_fake_machine::Item::file(b"repo/original.txt", b"original\n"));
        }
        if checked {
            items.extend(checked::files());
        }
        let master = disk.lay(&items);
        let checkout = CheckoutView(
            Rc::new(RefCell::new(if change {
                let mut history = History::new(current_tree(&mut disk, master));
                let mut checkout = Checkout::new();
                git::clone_repository(&mut history, &mut checkout, b"repo", b"work").expect("clone fixture");
                git::check_out(&history, &mut checkout, b"work", 1).expect("checkout fixture");
                Some((checkout, history, 1))
            } else {
                None
            })),
            None,
        );
        let token_directory = files.path().join("tokens");
        let tokens = credential_fixture::Tokens::new(&token_directory, token_limits()).expect("token directory");
        if tokens.load(0).expect("token record").is_none() {
            let saved = skein_oauth::SavedToken {
                issued_client_id: None,
                granted_scopes: None,
                subject: None,
                id_token: None,
                earliest_refresh_at: None,
                key: 0,
                generation: 1,
                access_token: skein_lib::Secret::new(b"token".as_slice().into()),
                refresh_token: Some(skein_lib::Secret::new(b"refresh".as_slice().into())),
                metadata: None,
                expires_at: Wall::from_nanos(
                    skein_tls_kit::pki::VALID.as_nanos() + Duration::from_secs(7200).as_nanos(),
                ),
            };
            tokens
                .save(0, &skein_oauth::encode_record(&saved, &token_limits()).expect("token fixture"))
                .expect("durable token");
        }
        Self {
            scenario: Scenario {
                launch: Launch {
                    seed,
                    tls: false,
                    commands_path: None,
                    trust_der: None,
                    change,
                    tools: checked,
                    standard_profile: false,
                    repository_name: None,
                    refresh_lead_ms: None,
                    read_report: false,
                    headless: false,
                    finalizer: None,
                    interactive: false,
                    choices: false,
                    budget_failure: false,
                    plain: None,
                    program: None,
                    headless_prompt: None,
                    placement,
                    keep_facts,
                    traced: false,
                    authenticated: false,
                    lending: None,
                    state_directory: files.path().join("chat"),
                    token_directory,
                    root_path: ".".into(),
                },
                commands,
                ending,
                interrupt_on_query,
                terminate_on_output_end: false,
                linger_agent: false,
                authentication: None,
                first_query_grant: None,
                scripts: None,
                faults: skein_sim::Faults::NONE,
                line_on_wait: None,
            },
            machine: Some(Machine {
                files: disk,
                master,
                checkout: checkout.clone(),
                commands: Vec::new(),
                chat_path: files.path().join("chat"),
                foreign_on_turn: None,
                head_unreadable: false,
                checked_change: checked,
            }),
            checkout,
            memory: Memory::Unchecked,
            outcome: None,
            commit_message: Vec::new(),
            first_post: None,
            saved_before_query: Rc::new(Cell::new(false)),
            programs: files.programs.clone(),
            program_story: None,
            program_interrupt: None,
        }
    }
    #[must_use]
    pub fn authenticated(seed: u64, files: &Files, placement: Placement, mode: Authentication) -> Self {
        let mut world = Self::new(
            seed,
            files,
            placement,
            if mode == Authentication::Refused { b"not delivered" } else { b"First answer" },
        );
        world.with_authentication(mode);
        world
    }

    fn with_authentication(&mut self, mode: Authentication) {
        self.scenario.launch.authenticated = true;
        self.scenario.authentication = Some(mode);
        if mode == Authentication::Refused {
            self.scenario.ending = Ending::Unavailable;
        }
        let tokens = credential_fixture::Tokens::new(&self.scenario.launch.token_directory, token_limits())
            .expect("private store");
        if mode == Authentication::SignIn {
            std::fs::remove_file(self.scenario.launch.token_directory.join("0.json")).expect("no saved token");
        } else {
            let saved = skein_oauth::SavedToken {
                issued_client_id: None,
                granted_scopes: None,
                subject: None,
                id_token: None,
                earliest_refresh_at: None,
                key: 0,
                generation: 1,
                access_token: if matches!(mode, Authentication::Proactive | Authentication::Current) {
                    skein_lib::Secret::new(b"access-new".as_slice().into())
                } else {
                    skein_lib::Secret::new(b"old".as_slice().into())
                },
                refresh_token: Some(if mode == Authentication::Refused {
                    skein_lib::Secret::new(b"wrong".as_slice().into())
                } else {
                    skein_lib::Secret::new(b"refresh-old".as_slice().into())
                }),
                metadata: None,
                expires_at: Wall::from_nanos(
                    skein_tls_kit::pki::VALID.as_nanos()
                        + match mode {
                            Authentication::Proactive => Duration::from_secs(61).as_nanos(),
                            Authentication::Current => Duration::from_secs(3600).as_nanos(),
                            Authentication::SignIn | Authentication::Refresh | Authentication::Refused => 0,
                        },
                ),
            };
            tokens
                .save(0, &skein_oauth::encode_record(&saved, &token_limits()).expect("prior token"))
                .expect("expired grant");
        }
    }

    /// Run a checked repository change using the grant obtained from a browser sign-in.
    #[must_use]
    pub fn signed_in_change(seed: u64, files: &Files) -> Self {
        let mut world = Self::changing(seed, files, Placement::InProcess, true);
        world.scenario.scripts = Some(checked::scripts(false));
        world.with_authentication(Authentication::SignIn);
        world
    }

    /// Run the large coding write and deliver its checked change under the shipped profile.
    #[must_use]
    pub fn standard_coding_change(seed: u64, files: &Files) -> Self {
        let mut world = Self::changing(seed, files, Placement::InProcess, true);
        world.scenario.launch.standard_profile = true;
        world.scenario.scripts = Some(checked::scripts(true));
        world
    }

    /// Start a headless run in a writable repository whose HEAD lookup fails.
    #[must_use]
    pub fn without_head(seed: u64, files: &Files) -> Self {
        let mut world = Self::changed(seed, files, Placement::InProcess);
        world.scenario.launch.repository_name = Some("workspace".into());
        world.scenario.launch.headless = true;
        world.scenario.commands = vec![Action::Eof];
        world.scenario.ending = Ending::UnreadableHead;
        world.machine.as_mut().expect("unstarted world").head_unreadable = true;
        world
    }

    /// Start a headless run with a timed record and the grant expected on its first query.
    #[must_use]
    pub fn with_refresh_window(
        seed: u64,
        files: &Files,
        lead: Duration,
        expires_at: Wall,
        earliest_refresh_at: Option<Wall>,
        held: &'static [u8],
        expected: (&'static [u8], u64),
    ) -> Self {
        let mut world = Self::authenticated(
            seed,
            files,
            Placement::InProcess,
            if expected.1 == 1 { Authentication::Current } else { Authentication::Refresh },
        );
        world.scenario.launch.headless = true;
        world.scenario.commands = vec![Action::Eof];
        world.scenario.launch.refresh_lead_ms = Some(lead.as_millis());
        world.scenario.first_query_grant = Some(expected);
        let tokens = credential_fixture::Tokens::new(&world.scenario.launch.token_directory, token_limits())
            .expect("private store");
        let mut record = tokens.load(0).expect("fixture record").expect("held grant");
        record.expires_at = expires_at;
        record.earliest_refresh_at = earliest_refresh_at;
        record.access_token = skein_lib::Secret::new(held.into());
        tokens
            .save(0, &skein_oauth::encode_record(&record, &token_limits()).expect("timed record"))
            .expect("timed record kept");
        world
    }

    /// The statuses sent by the fake issuer for this account's token exchanges.
    #[must_use]
    pub fn oauth_statuses(&self) -> Vec<u16> {
        self.issuer()
            .into_iter()
            .flat_map(|issuer| issuer.peer().observations())
            .filter_map(|event| match event {
                skein_fake_peers::oauth::Observation::Answered { status, .. } => Some(*status),
                _ => None,
            })
            .collect()
    }

    /// Use the shared per-process construction, iteration and drop meter.
    pub fn check_memory(&mut self) {
        self.memory = Memory::Checked;
    }
    pub fn settle(&mut self) {
        let launch = &self.scenario.launch;
        let mut config = skein_sim::Config::calm();
        config.wall = skein_tls_kit::pki::VALID;
        config.faults = self.scenario.faults;
        let mut machine = self.machine.take().expect("one invocation");
        if launch.authenticated {
            machine.files.make_directory(machine.master, b"tokens", 0o700).expect("native keeper directory");
            if let Ok(bytes) = std::fs::read(launch.token_directory.join("0.json")) {
                let file = machine
                    .files
                    .open(machine.master, b"tokens/0.json", How::Create { mode: 0o600 })
                    .expect("native input record");
                machine.files.write(file, 0, &bytes).expect("native fixture bytes");
                machine.files.close(file);
            }
        }
        if let Some(story) = &self.program_story {
            self.programs.borrow().plant(&mut machine, story);
        }
        let opened = machine.files.open_handles();
        assert_eq!(opened, 1);
        let terminal_root = machine.files.open(machine.master, b".", How::Directory).expect("terminal root");
        let mut referee = Run::new(
            launch.seed,
            self.scenario.ending.clone(),
            Box::new(self.checkout.clone()),
            launch.token_directory.clone(),
            self.scenario.interrupt_on_query,
            launch.keep_facts,
            self.scenario.expected_token_posts(),
        );
        referee.observe_grant(self.scenario.expected_query_grant());
        self.saved_before_query = referee.saved_before_query();
        if let Some(line) = &self.scenario.line_on_wait {
            referee.line_on_wait(line.clone());
        }
        if matches!(self.scenario.ending, Ending::HostFailure | Ending::HostFailureBeforeAnswer) {
            referee.fail_turn_at_query(launch.state_directory.clone(), 2);
        }
        let mut signal_controls = None;
        let mut world = skein_world::World::new_controlled(launch.seed, config, self.memory, |controls| {
            if self.program_interrupt.is_some() {
                signal_controls = Some(controls.clone());
            }
            referee.controlled(controls)
        })
        .with_machine(machine);
        let lower = process::lower_configuration();
        let local_operations =
            smith_local_shell::local_host::Local::kernel_operations(&lower.limits.io, lower.limits.routes, true)
                .expect("local shell and handed accounts fit")
                .checked_add(smith_local_shell::compose::RESULT_FILE_OPERATIONS)
                .and_then(|operations| operations.checked_add(1))
                .expect("four result-file operations and diagnostic pipe fit");
        world.host_startup(
            HostedProgram {
                program: b"smith-local".as_slice().into(),
                make: process::make_local,
                instances: 1,
                operations: local_operations,
            },
            process::local_roots,
            process::local_appends,
        );
        let agent_routes =
            if launch.program.is_some() { program::host_children(&mut world, launch) } else { lower.limits.routes };
        if matches!(self.scenario.ending, Ending::AgentEnded) {
            world.host(HostedProgram {
                program: b"smith-agent".as_slice().into(),
                make: process::make_exited_agent,
                instances: 1,
                operations: 1,
            });
        } else {
            world.host_startup(
                HostedProgram {
                    program: b"smith-agent".as_slice().into(),
                    make: if self.scenario.linger_agent { process::make_lingering_agent } else { process::make_agent },
                    instances: 8,
                    // Workspace root, stderr and its capture, plus the extra plain root's close when present.
                    operations: agent_routes + 3 + u32::from(launch.plain.is_some()),
                },
                process::agent_roots,
                process::agent_appends,
            );
        }
        world.host_roots(
            HostedProgram {
                program: b"/usr/bin/git".as_slice().into(),
                make: crate::git::make,
                instances: 1,
                operations: 4,
            },
            crate::git::roots,
        );
        // The terminal owns a fresh handle, never the machine's master.
        world.spawn_root(skein_sim::Handle::new(terminal_root.raw()), |root| {
            let mut environment = Vec::new();
            if launch.lending.is_some() {
                let home = launch.token_directory.parent().expect("scratch home");
                for (name, path) in [
                    ("HOME", home.to_path_buf()),
                    ("XDG_CONFIG_HOME", home.join("config")),
                    ("XDG_STATE_HOME", home.join("state")),
                ] {
                    environment.push(format!("{name}={}", path.display()).into_bytes().into_boxed_slice());
                }
                if launch.lending == Some(Lending::Env) {
                    let mut value = b"SMITH_FIXTURE_TOKEN=".to_vec();
                    value.extend_from_slice(&login_token(false));
                    environment.push(value.into());
                }
            }
            let mut terminal = Terminal::with_environment(
                root,
                self.scenario.commands.clone(),
                launch.arguments(),
                environment.into(),
            );
            if self.scenario.terminate_on_output_end {
                terminal.terminate_when_output_ends();
            }
            Proc::Terminal(Box::new(terminal))
        });
        world.spawn(|| Proc::Peer(Box::new(self.scenario.provider())));
        if launch.authenticated {
            world.spawn(|| {
                Proc::Issuer(Box::new(process::IssuerProcess::configured(if launch.tls {
                    skein_fake_peers::Transport::Tls
                } else {
                    skein_fake_peers::Transport::Plaintext
                })))
            });
            world.spawn(|| Proc::Browser(Box::default()));
        }
        self.outcome = Some(if let Some(interrupt) = &mut self.program_interrupt {
            let controls = signal_controls.expect("the world's signal controls");
            world.run_with_inputs(|sim, pids, procs| interrupt.observe(sim, pids, procs, &controls))
        } else {
            world.run()
        });
        let machine = &mut self.outcome.as_mut().expect("settled").machine;
        if launch.program.is_some() {
            self.programs.borrow_mut().remember(machine);
            assert_eq!(machine.files.open_handles(), 1, "only the machine's master root remains");
        }
        let (path, outside) = if launch.interactive {
            (b"chat/main".as_slice(), machine.chat_path.join("main"))
        } else {
            (b"chat".as_slice(), machine.chat_path.clone())
        };
        let root = machine.files.open(machine.master, path, How::Directory).expect("settled chat");
        for entry in std::fs::read_dir(&outside).expect("outside fixture") {
            let entry = entry.expect("chat entry");
            if entry.path().is_file() {
                std::fs::remove_file(entry.path()).expect("replace outside fixture");
            }
        }
        for (kind, name) in machine.files.list(root, 16384, 1 << 20).expect("chat fixture entries") {
            if kind == skein_fake_machine::Is::File {
                let file = machine.files.open(root, &name, How::Read).expect("chat file");
                let bytes = machine.files.read(file, 0, 64 << 20).expect("chat bytes");
                std::fs::write(outside.join(std::str::from_utf8(&name).expect("chat record name")), bytes)
                    .expect("outside record");
                machine.files.close(file);
            }
        }
        machine.files.close(root);
        let head = self.checkout.head();
        self.commit_message = head.as_ref().map_or_else(Vec::new, |head| self.checkout.message(head));
        // The shared referee's observed values are retained by the peers.
        self.first_post = self.issuer().and_then(process::IssuerProcess::first_post);
    }
    fn procs(&self) -> &[Proc] {
        &self.outcome.as_ref().expect("settled world").procs
    }
    fn terminal(&self) -> &Terminal {
        self.procs()
            .iter()
            .find_map(|p| if let Proc::Terminal(p) = p { Some(p.as_ref()) } else { None })
            .expect("terminal")
    }

    /// The settled terminal's operator output.
    #[must_use]
    pub fn errors(&self) -> &[u8] {
        self.terminal().errors()
    }
    fn peer(&self) -> &crate::llm::Peer {
        self.procs().iter().find_map(|p| if let Proc::Peer(p) = p { Some(p.as_ref()) } else { None }).expect("peer")
    }
    fn issuer(&self) -> Option<&process::IssuerProcess> {
        self.procs().iter().find_map(|p| if let Proc::Issuer(p) = p { Some(p.as_ref()) } else { None })
    }
    fn browser(&self) -> Option<&process::BrowserProcess> {
        self.procs().iter().find_map(|p| if let Proc::Browser(p) = p { Some(p.as_ref()) } else { None })
    }
    #[must_use]
    pub fn commit_message(&self) -> &[u8] {
        &self.commit_message
    }
    #[must_use]
    pub fn commit_files(&self) -> Tree {
        self.checkout.head().as_ref().map_or_else(Tree::new, |head| self.checkout.files(head))
    }
    #[must_use]
    pub fn git_commands(&self) -> &[Box<[Box<[u8]>]>] {
        &self.outcome.as_ref().expect("settled world").machine.commands
    }
    #[must_use]
    pub fn first_token_post(&self) -> Option<Wall> {
        self.first_post
    }
    #[must_use]
    pub fn oauth_posts(&self) -> u64 {
        self.issuer().map_or(0, |issuer| crate::oauth::posts(issuer.peer()))
    }
    #[must_use]
    pub fn page_visits(&self) -> u32 {
        self.browser().map_or(0, process::BrowserProcess::pages)
    }
    #[must_use]
    pub fn browser_replied(&self) -> bool {
        self.browser().is_some_and(process::BrowserProcess::replied)
    }
    #[must_use]
    pub fn saved_before_query(&self) -> bool {
        self.saved_before_query.get()
    }
    #[must_use]
    pub fn shown(&self) -> &[u8] {
        self.terminal().shown()
    }
    #[must_use]
    pub fn queries(&self) -> Vec<api::Query> {
        crate::llm::queries(self.peer()).cloned().collect()
    }
    #[must_use]
    pub fn facts(&self) -> &[local::Fact] {
        self.procs().iter().find_map(|p| if let Proc::Local(p) = p { Some(p.facts()) } else { None }).expect("local")
    }
    #[must_use]
    pub fn exit(&self) -> Option<kernel::Exit> {
        self.terminal().exit()
    }
    #[must_use]
    pub fn trace(&self) -> Vec<String> {
        self.outcome.as_ref().expect("settled world").trace.iter().map(|entry| format!("{entry:?}")).collect()
    }
    #[must_use]
    pub fn steps(&self) -> u32 {
        self.outcome.as_ref().expect("settled world").iterations
    }
    /// The most heap each surviving process held at once, by its index in the world.
    #[must_use]
    pub fn peaks(&self) -> Vec<u64> {
        self.outcome.as_ref().expect("settled world").peaks().expect("memory checked")
    }
    #[must_use]
    pub fn seen(&self) -> crate::referee::Seen {
        crate::referee::seen(
            self.procs(),
            self.saved_before_query(),
            self.git_commands().iter().any(|args| args[0].as_ref() == b"push"),
        )
    }
    #[must_use]
    pub fn turns(&mut self) -> usize {
        let local::Event::Loaded { transcript, .. } =
            load_chat(&self.scenario.launch.state_directory, &process::lower_configuration().channel_endpoints)
        else {
            unreachable!("chat codec terminal")
        };
        transcript.map_or(0, |history| history.value().turns.len())
    }
}
impl CheckoutRead for World {
    fn expected_token_posts(&self) -> u64 {
        self.scenario.expected_token_posts()
    }
    fn borrowed_notice(&self) -> Option<Vec<u8>> {
        self.checkout.borrowed_notice()
    }
    fn head(&self) -> Option<Vec<u8>> {
        self.checkout.head()
    }
    fn message(&self, commit: &[u8]) -> Vec<u8> {
        self.checkout.message(commit)
    }
    fn files(&self, commit: &[u8]) -> Tree {
        self.checkout.files(commit)
    }
}
fn decode_records(bytes: &[u8]) -> Vec<smith_events::Record> {
    let lower = process::lower_configuration();
    let mut events = smith_agent_service::event_limits(
        &lower.limits,
        smith_protocol_events::sinks::Capture::Everything,
        1,
        0,
        &[],
        Duration::from_secs(1),
    )
    .expect("trace limits");
    let size = u32::try_from(bytes.len()).expect("finite event stream size");
    events.sinks.records.items = events.sinks.records.items.max(size);
    smith_agent_process_world::events::read(bytes, &events)
}

impl Scenario {
    /// Token requests this scenario expects its issuer to observe.
    #[must_use]
    pub fn expected_token_posts(&self) -> u64 {
        match self.authentication {
            Some(Authentication::Current) => 0,
            Some(
                Authentication::SignIn | Authentication::Refresh | Authentication::Refused | Authentication::Proactive,
            )
            | None => 1,
        }
    }

    /// Synthetic bearer and optional generation the referee should find at first use.
    #[must_use]
    pub fn expected_query_grant(&self) -> Option<(&'static [u8], Option<u64>)> {
        self.launch.authenticated.then(|| {
            self.first_query_grant
                .map_or((b"access-new".as_slice(), None), |(bearer, generation)| (bearer, Some(generation)))
        })
    }

    /// Provider scripts and credentials are scenario data, shared across tiers.
    #[must_use]
    pub fn provider(&self) -> crate::llm::Peer {
        if self.launch.lending == Some(Lending::Key) {
            return self.provider_with(skein_llm::Credential::key(b"key-for-work".as_slice().into()));
        }
        let token = if self.launch.lending.is_some() {
            login_token(false)
        } else if let Some((bearer, _)) = self.expected_query_grant() {
            bearer.into()
        } else {
            b"token".as_slice().into()
        };
        self.provider_with(if self.launch.lending == Some(Lending::Env) {
            skein_llm::Credential::key(token)
        } else {
            skein_llm::Credential::bearer(token)
        })
    }

    /// Use the same scripts with the synthetic credential selected by the binary tier.
    #[must_use]
    pub fn provider_with(&self, credential: skein_llm::Credential) -> crate::llm::Peer {
        let mut provider_scripts = if self.launch.tools {
            tool_scripts()
        } else if self.launch.change {
            change_scripts()
        } else {
            scripts()
        };
        if let Some(scripts) = &self.scripts {
            provider_scripts = scripts.clone();
        }
        if self.launch.choices {
            let mut combined = vec![api::Script {
                pace: None,
                cue: b"Summarise the work so far".as_slice().into(),
                turns: Box::new([smith_agent_world::fixture::says(
                    Box::new([api::Line::Text { text: b"The task is kept".as_slice().into() }]),
                    1,
                )]),
            }];
            combined.extend(Vec::from(provider_scripts));
            provider_scripts = combined.into();
        }
        if matches!(self.ending, Ending::HostFailureBeforeAnswer) {
            for turn in &mut provider_scripts[0].turns {
                turn.lines = Box::new([api::Line::Call {
                    name: b"read".as_slice().into(),
                    arguments: br#"{"path":"original.txt"}"#.as_slice().into(),
                }]);
            }
        }
        if self.launch.lending == Some(Lending::Key) {
            return smith_agent_process_world::fake::configured_anthropic(provider_scripts, credential);
        }
        smith_agent_process_world::fake::configured_openai(
            provider_scripts,
            credential,
            if self.interrupt_on_query {
                Duration::from_secs(3600)
            } else if self.authentication == Some(Authentication::Proactive) {
                Duration::from_secs(2)
            } else {
                Duration::ZERO
            },
            if self.launch.tls { skein_fake_peers::Transport::Tls } else { skein_fake_peers::Transport::Plaintext },
        )
    }
}

/// Decode the settled files outside every process, through the shared record codecs.
pub fn load_chat(path: &Path, endpoints: &smith_protocol_translate::Endpoints) -> local::Event {
    let state = std::fs::read(path.join("state"))
        .ok()
        .map(|bytes| smith_local_protocol::decode_state(&bytes).expect("state record"));
    let mut entries = std::fs::read_dir(path)
        .expect("chat directory")
        .map(|entry| entry.expect("chat entry").path())
        .collect::<Vec<_>>();
    entries.sort();
    let turns = entries
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "turn"))
        .map(|path| std::fs::read(path).expect("turn file").into_boxed_slice())
        .collect::<Vec<_>>();
    let (transcript, read) =
        smith_local_protocol::decode_turns(&turns, &smith_transcript::CEILINGS, endpoints).expect("chat transcript");
    let state = state.map(|mut state| {
        if transcript.is_some() {
            state.read = read;
        }
        state
    });
    let deliveries = entries
        .iter()
        .filter(|path| path.file_name().is_some_and(|name| name.as_encoded_bytes().len() == 42))
        .map(|path| {
            smith_local_protocol::decode_delivery(&std::fs::read(path).expect("delivery file"), 1 << 20)
                .expect("delivery record")
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();
    local::Event::Loaded { state, transcript, deliveries }
}

/// Existing report or waiting script, with the product story's synthetic credential.
#[must_use]
pub fn headless_provider(wait: bool, credential: skein_llm::Credential) -> crate::llm::Peer {
    smith_agent_process_world::fake::configured_openai(
        if wait { waiting_scripts() } else { scripts() },
        credential,
        Duration::ZERO,
        skein_fake_peers::Transport::Tls,
    )
}
