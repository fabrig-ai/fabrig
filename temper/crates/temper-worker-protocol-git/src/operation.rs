//! One operation owns its identity until its terminal, and one child at a time
//! (temper/docs/design/protocol/git.md, 7).
use crate::{
    Identity, Limits, Outputs, Settings, Version, base,
    capped::Capped,
    contents::{self, Step as Contents},
    history::{self, Step as History},
    invocation::{self, BaseCommand, Command},
    output,
    ring::ByteRing,
    sequence::{self, Next},
    tree_merge::Step as Tree,
};
use alloc::boxed::Box;
use skein_io::{self as io, kernel};
use skein_lib::{Time, Token, stream};
use temper_worker_domain_checkout::{self as checkout, bases, git};

#[derive(Debug)]
pub(crate) struct Operation {
    pub(crate) owner: Token,
    pub(crate) io_owner: Token,
    pub(crate) deadline: Time,
    pub(crate) op: Option<git::Op>,
    pub(crate) identity: Option<Identity>,
    pub(crate) command: Command,
    /// The invocation or file task asked of io (temper/docs/design/protocol/git.md, section 6).
    pub(crate) word: Option<&'static [u8]>,
    pub(crate) admission: Token,
    pub(crate) store_lock: Option<crate::store_lock::Access>,
    pub(crate) after_version: Option<Box<Command>>,
    pub(crate) stop: Option<git::Fault>,
    pub(crate) aborted: bool,
    pub(crate) ran: bool,
    pub(crate) viewed: bool,
    pub(crate) view_done: Option<Box<git::Done>>,
    pub(crate) file: Option<crate::files::Task>,
    pub(crate) scan_index: Option<Box<[u8]>>,
    pub(crate) check_merge: Option<invocation::MergeParents>,
    phase: Phase,
}
#[derive(Debug)]
enum Phase {
    Waiting,
    Spawning { failed: bool, capture: Capture },
    Active(Child),
    Settled,
    CopyCleanup,
}
/// The two output ceilings this invocation read as it was spawned
/// (temper/docs/design/protocol/configuration/figures.md, 3.2).
#[derive(Debug)]
struct Capture {
    stdout: u32,
    stderr: u32,
}
#[derive(Debug)]
struct Child {
    token: Token,
    pipes: [Option<Token>; 3],
    ended: [bool; 3],
    closed: [bool; 3],
    exited: Option<kernel::Exit>,
    closing: bool,
    stdout: Capped,
    tree_paths: Option<Box<crate::tree_paths::Stream>>,
    conflict_listing: Option<Box<output::ConflictListing>>,
    listing: Option<Box<Listing>>,
    stderr: ByteRing,
    dropped: u64,
    message: Box<[u8]>,
    sent: usize,
}
#[derive(Debug)]
enum Listing {
    Missing(contents::Listing),
    Messages(history::Stream),
}

fn emit(out: &mut Outputs, request: io::Request) {
    out.io.push(request);
}
fn demand(token: Token, read: stream::Read, room: u32, out: &mut Outputs) {
    emit(out, io::Request::Stream { stream: token, down: stream::Down::Demand { read, room } });
}
impl Operation {
    pub fn new(
        owner: Token,
        io_owner: Token,
        deadline: Time,
        op: Option<git::Op>,
        identity: Option<Identity>,
        command: Command,
    ) -> Operation {
        Operation {
            owner,
            io_owner,
            deadline,
            op,
            identity,
            command,
            word: None,
            admission: io_owner,
            store_lock: None,
            after_version: None,
            stop: None,
            aborted: false,
            ran: false,
            file: None,
            viewed: false,
            view_done: None,
            scan_index: None,
            check_merge: None,
            phase: Phase::Settled,
        }
    }
    pub fn settling_copy(&self) -> bool {
        match self.phase {
            Phase::CopyCleanup => true,
            Phase::Waiting | Phase::Spawning { .. } | Phase::Active(_) | Phase::Settled => false,
        }
    }
    pub fn settle_copy(&mut self) {
        self.phase = Phase::CopyCleanup;
    }
    pub fn waiting(&self) -> bool {
        match self.phase {
            Phase::Waiting => true,
            Phase::Spawning { .. } | Phase::Active(_) | Phase::Settled | Phase::CopyCleanup => false,
        }
    }
    pub fn wait(&mut self, command: Command) {
        self.phase = Phase::Waiting;
        self.command = command;
        self.word = None;
    }
    pub fn resume(&mut self) -> Command {
        assert!(self.waiting(), "only a store waiter resumes");
        self.phase = Phase::Settled;
        core::mem::replace(&mut self.command, Command::Version)
    }
    pub fn spawn(
        &mut self,
        io_owner: Token,
        command: Command,
        settings: &Settings,
        limits: &Limits,
        out: &mut Outputs,
    ) {
        self.io_owner = io_owner;
        self.word = Some(if self.view_done.is_some() { b"view" } else { invocation::word(&command) });
        let stdout = if let Command::Documents(step) = &command {
            step.stdout_cap(limits.stdout_bytes)
        } else if let Command::History(step) = &command {
            match step {
                History::Base { .. } => 65,
                History::Range { .. } => history::RANGE_STDOUT,
                History::Batch { .. } => 0,
            }
        } else {
            limits.stdout_bytes
        };
        self.command = command;
        self.phase = Phase::Spawning { failed: false, capture: Capture { stdout, stderr: limits.stderr_bytes } };
        let (directory, kind) = if self.command == Command::Version {
            (Box::from(&b""[..]), None)
        } else {
            match &self.op {
                Some(op) => (directory(op, &self.command), Some(op.kind())),
                None => (Box::from(&b""[..]), None),
            }
        };
        let kind = self.environment_kind(kind);
        let mut credentials = if let Some(git::Op::Base { operation, .. }) = &self.op {
            operation.identity_and_account().is_some()
        } else {
            true
        };
        if let Command::Documents(step) = &self.command {
            credentials = step.remote().is_some();
        }
        if let Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::History(_)
        | Command::DeleteCounts
        | Command::Contents(Contents::Bases { .. } | Contents::Missing { .. })
        | Command::TreeMerge(
            Tree::Head | Tree::Types { .. } | Tree::Import { .. } | Tree::Connected { .. } | Tree::Restore { .. },
        ) = self.command
        {
            credentials = false;
        }
        let run_objects = if let Command::TreeMerge(Tree::Types { .. } | Tree::Import { .. }) = self.command {
            let Some(git::Op::Merge { at, .. }) = &self.op else { unreachable!("supplied tree merge") };
            Some(at)
        } else if let Command::Staged(step) = &self.command
            && step.run_objects()
        {
            let Some(git::Op::Commit { at, .. }) = &self.op else { unreachable!("staged commit") };
            credentials = false;
            Some(at)
        } else {
            None
        };
        let mut pipes = skein_lib::List::with_capacity(3);
        if self.has_input() {
            pipes.push(kernel::Pipe { child: 0, way: kernel::Way::In, parent: None }).expect("three pipes");
        }
        for child in [1, 2] {
            pipes.push(kernel::Pipe { child, way: kernel::Way::Out, parent: None }).expect("three pipes");
        }
        emit(
            out,
            io::Request::Spawn {
                owner: io_owner,
                spawn: kernel::Spawn {
                    reach: None,
                    program: Box::from(self.program(settings, &self.command).expect("program checked before spawning")),
                    args: match &self.op {
                        Some(op) if self.view_done.is_some() && self.command == Command::Format => {
                            let directory = if let git::Op::Base { at, .. } = op {
                                crate::files::bases::git_dir(at.base)
                            } else {
                                invocation::git_dir(sequence::view_place(op).expect("view operation"))
                            };
                            invocation::arguments_at(&self.command, Some(&directory), None)
                        }
                        Some(op) => invocation::arguments_for(op, &self.command),
                        None => invocation::arguments(&self.command),
                    },
                    env: self.spawn_environment(settings, kind, credentials, run_objects),
                    root: settings.root,
                    dir: directory,
                    pipes: pipes.into_boxed(),
                },
            },
        );
    }
    fn spawn_environment(
        &self,
        settings: &Settings,
        kind: Option<git::Kind>,
        credentials: bool,
        run_objects: Option<&git::Place>,
    ) -> Box<[Box<[u8]>]> {
        let run_index = if let Command::Staged(step) = &self.command
            && step.run_index()
        {
            let Some(git::Op::Commit { at, .. }) = &self.op else { unreachable!("staged commit") };
            Some(at)
        } else if let Some(git::Op::Tracked { at, .. }) = &self.op
            && let Command::Tracked { staged: None, .. } = self.command
        {
            Some(at)
        } else {
            None
        };
        let scan_index = if run_index.is_some() { None } else { self.scan_index.as_deref() };
        let env = invocation::environment_for(
            &settings.home,
            kind,
            self.identity.as_ref(),
            credentials,
            scan_index,
            run_objects,
        );
        if let Some(at) = run_index {
            let count = u32::try_from(env.len()).expect("bounded git environment");
            let mut entries = skein_lib::List::with_capacity(count.checked_add(1).expect("index path entry"));
            for entry in env {
                entries.push(entry).expect("room for the git environment");
            }
            let root = settings.home.strip_suffix(b"/home").expect("worker home beneath its root");
            let index = invocation::joined(&[b"GIT_INDEX_FILE=", root, b"/", &invocation::place(at), b"/.git/index"]);
            entries.push(index).expect("room for the run's index path");
            return entries.into_boxed();
        }
        env
    }
    /// Name an unnamed failure before it leaves its invocation or task
    /// (temper/docs/design/protocol/git.md, section 6).
    pub fn named(&self, done: git::Done) -> git::Done {
        let Some(word) = self.word else { return done };
        match done {
            git::Done::FailedWithOutput { fault, diagnostic } => git::Done::FailedWithOutput {
                fault,
                diagnostic: diagnostic.named(diagnostic.command().unwrap_or(word)),
            },
            other @ (git::Done::DocumentFiles { .. }
            | git::Done::ChatFiles(_)
            | git::Done::Base(_)
            | git::Done::InvalidDocuments(_)
            | git::Done::Results { .. }
            | git::Done::Paths { .. }
            | git::Done::ParentUnreachable { .. }
            | git::Done::Looked { .. }
            | git::Done::IsAncestor { .. }
            | git::Done::Message { .. }
            | git::Done::CommitMessages { .. }
            | git::Done::Brings { .. }
            | git::Done::Replayed { .. }
            | git::Done::FinishHook { .. }
            | git::Done::Merged
            | git::Done::Conflicted { .. }
            | git::Done::Succeeded
            | git::Done::Fetched { .. }
            | git::Done::Committed { .. }
            | git::Done::Unchanged
            | git::Done::Exists
            | git::Done::Rejected
            | git::Done::Failed { .. }) => other,
        }
    }
    pub fn program<'a>(&'a self, settings: &'a Settings, command: &Command) -> Option<&'a [u8]> {
        if let Command::Base(step) = command
            && step.is_cp()
        {
            return settings.cp.as_deref();
        }
        if let Some(op) = &self.op
            && let Some(program) = invocation::item_program(op)
        {
            return Some(program);
        }
        settings.git.as_deref()
    }
    fn environment_kind(&self, kind: Option<git::Kind>) -> Option<git::Kind> {
        if self.view_done.is_some() {
            return None;
        }
        match &self.command {
            Command::Base(step) => step.environment_kind(),
            Command::Documents(crate::documents::Step::Push { .. }) => Some(git::Kind::Push),

            Command::Documents(
                crate::documents::Step::Ancestor { .. }
                | crate::documents::Step::List { .. }
                | crate::documents::Step::Blobs { .. }
                | crate::documents::Step::Hash { .. }
                | crate::documents::Step::Tree { .. },
            )
            | Command::Clean
            | Command::Project(_)
            | Command::Overlay(_)
            | Command::Contents(Contents::Missing { roots: contents::Roots::Projected(_), .. })
            | Command::Copy(crate::copies::Command::Clean) => None,
            Command::Documents(crate::documents::Step::Fetch { .. })
            | Command::SnapshotFetch { .. }
            | Command::Contents(Contents::Fetch { .. }) => Some(git::Kind::Fetch),
            Command::Documents(crate::documents::Step::Commit { .. }) | Command::TreeMerge(Tree::Commit { .. }) => {
                Some(git::Kind::Commit)
            }
            Command::Unmerged if kind == Some(git::Kind::Merge) => None,
            Command::Reds(_)
            | Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(_)
            | Command::SnapshotReset { .. }
            | Command::Version
            | Command::Origin { .. }
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Clone { .. }
            | Command::Store { .. }
            | Command::Remote { .. }
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Copy(..)
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::TreeMerge(
                Tree::Head
                | Tree::Types { .. }
                | Tree::Import { .. }
                | Tree::Connected { .. }
                | Tree::Checkout { .. }
                | Tree::Merge { .. }
                | Tree::Restore { .. },
            )
            | Command::Contents(Contents::Bases { .. } | Contents::Missing { .. })
            | Command::Staged(_)
            | Command::Unmerged
            | Command::UpdateIndex { .. }
            | Command::Add
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::MergeBases { .. }
            | Command::ReadMessage { .. }
            | Command::History(_)
            | Command::BringsList { .. }
            | Command::IsAncestor { .. }
            | Command::Push { .. } => kind,
        }
    }
    fn has_input(&self) -> bool {
        match &self.command {
            Command::Staged(step) => step.has_input(),
            Command::Documents(step) => step.has_input(),
            Command::Overlay(step) => step.has_input(),
            Command::CommitTree { .. }
            | Command::UpdateIndex { .. }
            | Command::History(History::Batch { .. })
            | Command::Project(crate::projection::Step::Make { .. })
            | Command::Contents(Contents::Fetch { .. })
            | Command::TreeMerge(Tree::Types { .. } | Tree::Import { .. } | Tree::Restore { .. }) => true,
            Command::Project(
                crate::projection::Step::Base { .. }
                | crate::projection::Step::Source { .. }
                | crate::projection::Step::Tip { .. }
                | crate::projection::Step::Contains { .. },
            )
            | Command::Reds(_)
            | Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotFetch { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(_)
            | Command::SnapshotReset { .. }
            | Command::Origin { .. }
            | Command::Version
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Clone { .. }
            | Command::Store { .. }
            | Command::Remote { .. }
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Copy(..)
            | Command::Clean
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::Unmerged
            | Command::Add
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::MergeBases { .. }
            | Command::ReadMessage { .. }
            | Command::History(History::Base { .. } | History::Range { .. })
            | Command::BringsList { .. }
            | Command::TreeMerge(
                Tree::Head | Tree::Connected { .. } | Tree::Commit { .. } | Tree::Checkout { .. } | Tree::Merge { .. },
            )
            | Command::Contents(Contents::Bases { .. } | Contents::Missing { .. })
            | Command::Base(_)
            | Command::IsAncestor { .. }
            | Command::Push { .. } => false,
        }
    }
    fn input(&self) -> Box<[u8]> {
        match &self.command {
            Command::Base(_) => Box::new([]),
            Command::Staged(step) => step.input(),
            Command::Documents(step) => step.input(self.op.as_ref().expect("documents invocation")),
            Command::Overlay(step) => step.input(self.op.as_ref().expect("overlay invocation")),
            Command::UpdateIndex { paths } => paths.clone(),
            Command::History(History::Batch { ids, .. }) => ids.clone(),
            Command::Project(crate::projection::Step::Make { entries }) => entries.clone(),
            Command::Contents(Contents::Fetch { input, .. }) => input.clone(),
            Command::TreeMerge(Tree::Types { trees, real } | Tree::Import { trees, real }) => invocation::joined(&[
                &invocation::hex_at(trees.base, real.format),
                b"\n",
                &invocation::hex_at(trees.head, real.format),
                b"\n",
                &invocation::hex_at(trees.theirs, real.format),
                b"\n",
            ]),
            Command::TreeMerge(Tree::Restore { real, .. }) => {
                let id = invocation::hex_at(real.commit, real.format);
                invocation::joined(&[b"option no-deref\nupdate HEAD ", &id, b"\nupdate ORIG_HEAD ", &id, b"\n"])
            }
            Command::Reds(_)
            | Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotFetch { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(_)
            | Command::SnapshotReset { .. }
            | Command::Origin { .. }
            | Command::Version
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Clone { .. }
            | Command::Store { .. }
            | Command::Remote { .. }
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Copy(..)
            | Command::Clean
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::Unmerged
            | Command::Add
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::Project(_)
            | Command::MergeBases { .. }
            | Command::ReadMessage { .. }
            | Command::History(_)
            | Command::BringsList { .. }
            | Command::TreeMerge(
                Tree::Head | Tree::Connected { .. } | Tree::Commit { .. } | Tree::Checkout { .. } | Tree::Merge { .. },
            )
            | Command::Contents(Contents::Bases { .. } | Contents::Missing { .. })
            | Command::IsAncestor { .. }
            | Command::Push { .. } => self.commit_input(),
        }
    }

    fn commit_input(&self) -> Box<[u8]> {
        match &self.op {
            Some(git::Op::Commit { title, body, .. }) if self.has_input() => invocation::message(title, body),
            Some(git::Op::ProjectHead { title, .. }) if self.has_input() => invocation::message(title, b""),
            Some(git::Op::WriteFiles { request, .. }) if self.has_input() => invocation::message(&request.message, b""),
            Some(
                git::Op::Store { .. }
                | git::Op::Keep { .. }
                | git::Op::Make { .. }
                | git::Op::Clone { .. }
                | git::Op::CopyBase { .. }
                | git::Op::Reds { .. }
                | git::Op::Reset { .. }
                | git::Op::Pack { .. }
                | git::Op::Point { .. }
                | git::Op::Fetch { .. }
                | git::Op::ProjectHead { .. }
                | git::Op::WriteFiles { .. }
                | git::Op::Counts { .. }
                | git::Op::Create { .. }
                | git::Op::CheckOut { .. }
                | git::Op::Replay { .. }
                | git::Op::FinishHook { .. }
                | git::Op::Look { .. }
                | git::Op::DiffPaths { .. }
                | git::Op::Tracked { .. }
                | git::Op::Message { .. }
                | git::Op::CommitMessages { .. }
                | git::Op::Brings { .. }
                | git::Op::IsAncestor { .. }
                | git::Op::Contents { .. }
                | git::Op::Merge { .. }
                | git::Op::Commit { .. }
                | git::Op::Push { .. }
                | git::Op::ChatFiles { .. }
                | git::Op::Base { .. }
                | git::Op::Documents { .. }
                | git::Op::PushLeased { .. },
            )
            | None => Box::from(&b""[..]),
        }
    }
    pub fn accepts(&self, owner: Token) -> bool {
        if self.io_owner == owner {
            return true;
        }
        match &self.phase {
            Phase::Active(child) => child.token == owner || child.pipes.contains(&Some(owner)),
            Phase::Waiting | Phase::Spawning { .. } | Phase::Settled | Phase::CopyCleanup => false,
        }
    }
    pub fn cancel(&mut self, fault: git::Fault, checkout: &checkout::Limits, out: &mut Outputs) {
        if self.settling_copy() || (self.stop.is_some() && !self.aborted) {
            return;
        }
        if fault == git::Fault::Cancelled
            && !self.aborted
            && self.op.is_some()
            && self.command != Command::Version
            && let Some(next) = self.ready(checkout)
        {
            match next {
                Next::End(done) => {
                    if self.viewed || !sequence::views(self.op.as_ref().expect("item operation"), &done) {
                        return;
                    }
                }
                Next::BaseMake
                | Next::BaseCopy { .. }
                | Next::CopyBase
                | Next::CopyViewAside
                | Next::BaseAlternates { .. }
                | Next::BasePlace
                | Next::BaseDiscard
                | Next::BaseRetire
                | Next::Probed { .. }
                | Next::ReadDocuments
                | Next::WriteDocuments { .. }
                | Next::Results { .. }
                | Next::Reds { .. }
                | Next::Run(_)
                | Next::Snapshot { .. }
                | Next::Look { .. }
                | Next::ChatFiles
                | Next::Keep
                | Next::Make
                | Next::Store
                | Next::InstallStore { .. }
                | Next::View { .. }
                | Next::RemakeView { .. }
                | Next::InitView { .. }
                | Next::Alternates { .. }
                | Next::Scan { .. }
                | Next::WriteMergeHead { .. } => {}
            }
        }
        if self.stop.is_none() {
            self.stop = Some(fault);
        }
        match &mut self.phase {
            Phase::Active(child) if !child.closing => child.close(self.aborted, stop_reason(self.stop), out),
            Phase::Active(_) | Phase::Waiting | Phase::Spawning { .. } | Phase::Settled | Phase::CopyCleanup => {}
        }
    }
    pub fn ready(&self, checkout: &checkout::Limits) -> Option<Next> {
        match &self.phase {
            Phase::Active(child) if child.exited.is_some() && child.outputs_ended() => {
                Some(self.result(child, checkout))
            }
            Phase::Active(_) | Phase::Waiting | Phase::Spawning { .. } | Phase::Settled | Phase::CopyCleanup => None,
        }
    }
    #[expect(clippy::too_many_lines, reason = "the terminal stdout rules cover every command in one table")]
    fn result(&self, child: &Child, checkout: &checkout::Limits) -> Next {
        let tail = child.stderr.tail();
        if self.command == Command::Base(BaseCommand::Probe) {
            return self.probe_result(child.exited, &tail);
        }
        if let Some(fault) = self.stop {
            return sequence::failed(fault, &tail, child.stderr.dropped());
        }
        if let Command::Contents(Contents::Missing { roots, .. }) = &self.command
            && child.exited == Some(kernel::Exit::Code(0))
        {
            let Some(Listing::Missing(listing)) = child.listing.as_deref() else {
                unreachable!("missing objects consume stdout as a stream");
            };
            return listing.finish(roots, &tail, child.stderr.dropped());
        }
        if let Some(Listing::Messages(messages)) = child.listing.as_deref() {
            return messages.finish(child.exited == Some(kernel::Exit::Code(0)), &tail, child.stderr.dropped());
        }
        let stdout = child.stdout.as_bytes();
        if let Command::Base(BaseCommand::Diff { .. }) = self.command
            && child.exited == Some(kernel::Exit::Code(0))
        {
            return match base::checked(stdout, child.dropped != 0, checkout) {
                Some(done) => Next::End(done),
                None => sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped()),
            };
        }
        if let Some(paths) = &child.tree_paths
            && child.exited == Some(kernel::Exit::Code(0))
        {
            return match paths.finish() {
                Some(next) => next,
                None => sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped()),
            };
        }
        if let Command::SnapshotCheck(check @ invocation::SnapshotCheck::Drops { .. }) = self.command
            && child.dropped != 0
            && child.exited == Some(kernel::Exit::Code(0))
        {
            let op = self.op.as_ref().expect("snapshot operation");
            return match crate::snapshot::drops(op, check, stdout, true, checkout) {
                Some(next) => next,
                None => sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped()),
            };
        }
        // A changed answer names a bounded prefix; a cut listing cannot be used to pass a hook.
        let prefix_listing = if let Command::Tracked { .. } = self.command {
            true
        } else {
            self.command == Command::Unmerged
                && match &self.op {
                    Some(git::Op::Merge { .. } | git::Op::Replay { .. } | git::Op::Commit { .. }) => true,
                    Some(
                        git::Op::Store { .. }
                        | git::Op::Keep { .. }
                        | git::Op::Make { .. }
                        | git::Op::Look { .. }
                        | git::Op::Clone { .. }
                        | git::Op::CopyBase { .. }
                        | git::Op::Reds { .. }
                        | git::Op::Reset { .. }
                        | git::Op::Pack { .. }
                        | git::Op::Point { .. }
                        | git::Op::Fetch { .. }
                        | git::Op::ProjectHead { .. }
                        | git::Op::WriteFiles { .. }
                        | git::Op::Counts { .. }
                        | git::Op::Create { .. }
                        | git::Op::CheckOut { .. }
                        | git::Op::Contents { .. }
                        | git::Op::FinishHook { .. }
                        | git::Op::DiffPaths { .. }
                        | git::Op::Tracked { .. }
                        | git::Op::Message { .. }
                        | git::Op::CommitMessages { .. }
                        | git::Op::Brings { .. }
                        | git::Op::IsAncestor { .. }
                        | git::Op::Push { .. }
                        | git::Op::ChatFiles { .. }
                        | git::Op::Base { .. }
                        | git::Op::Documents { .. }
                        | git::Op::PushLeased { .. },
                    )
                    | None => false,
                }
        };
        let invalid = match &self.command {
            Command::Documents(_) | Command::Overlay(_) | Command::History(_) => child.dropped != 0,
            Command::Copy(crate::copies::Command::HookLink { hook, .. }) => {
                if child.dropped > 0 && child.exited == Some(kernel::Exit::Code(0)) {
                    return Next::End(git::Done::FinishHook {
                        present: true,
                        finish: checkout::FinishHook::Other,
                        hook: Some(hook.clone()),
                    });
                }
                false
            }
            Command::ReadMessage { .. } => {
                if child.dropped > 0 && child.exited == Some(kernel::Exit::Code(0)) {
                    return Next::End(git::Done::Message { message: None });
                }
                // The raw message need not end with a newline.
                false
            }
            // Staged::Unmerged only needs to know whether any entry is left.
            Command::Staged(crate::staged::Step::Unmerged)
            | Command::Base(
                BaseCommand::Diff { .. }
                | BaseCommand::Refresh { .. }
                | BaseCommand::Copy { .. }
                | BaseCommand::Workspace(
                    invocation::WorkspaceCopy::Tree { .. } | invocation::WorkspaceCopy::Objects { .. },
                )
                | BaseCommand::Probe,
            )
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::TreeMerge(Tree::Merge { .. })
            | Command::Contents(Contents::Missing { .. } | Contents::Fetch { .. }) => false,
            Command::Base(
                BaseCommand::Fetch { .. }
                | BaseCommand::Hook { .. }
                | BaseCommand::CheckOut { .. }
                | BaseCommand::Workspace(invocation::WorkspaceCopy::Head { .. } | invocation::WorkspaceCopy::Refresh),
            )
            | Command::Reds(_)
            | Command::Staged(
                crate::staged::Step::Scan { .. }
                | crate::staged::Step::Remove { .. }
                | crate::staged::Step::WriteTree
                | crate::staged::Step::Import { .. },
            )
            | Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotFetch { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(_)
            | Command::SnapshotReset { .. }
            | Command::Version
            | Command::Origin { .. }
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Clone { .. }
            | Command::Store { .. }
            | Command::Remote { .. }
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Copy(
                crate::copies::Command::Clean
                | crate::copies::Command::Quit
                | crate::copies::Command::Replay { .. }
                | crate::copies::Command::Head
                | crate::copies::Command::Abort { .. }
                | crate::copies::Command::HookDirectory { .. }
                | crate::copies::Command::HookEntries { .. },
            )
            | Command::Clean
            | Command::Unmerged
            | Command::UpdateIndex { .. }
            | Command::Add
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::Project(_)
            | Command::MergeBases { .. }
            | Command::BringsList { .. }
            | Command::TreeMerge(
                Tree::Head
                | Tree::Types { .. }
                | Tree::Import { .. }
                | Tree::Connected { .. }
                | Tree::Commit { .. }
                | Tree::Checkout { .. }
                | Tree::Restore { .. },
            )
            | Command::Contents(Contents::Bases { .. })
            | Command::IsAncestor { .. }
            | Command::Push { .. } => {
                if child.dropped == 0 {
                    !stdout.is_empty() && stdout.last().copied() != Some(self.delimiter())
                } else {
                    !prefix_listing
                }
            }
        };
        if invalid {
            return sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped());
        }
        match child.exited {
            Some(kernel::Exit::Code(code)) => match &self.op {
                Some(op) => {
                    let mut next = if let Some(done) = &self.view_done {
                        sequence::after_view(op, &self.command, done, code, stdout, &tail, child.stderr.dropped())
                    } else {
                        sequence::after(op, &self.command, code, stdout, &tail, child.stderr.dropped(), checkout)
                    };
                    if let Next::End(git::Done::Conflicted { cut, .. })
                    | Next::Scan { cut, .. }
                    | Next::Run(Command::Copy(crate::copies::Command::Abort { cut, .. })) = &mut next
                    {
                        *cut |= child.dropped > 0;
                    }
                    if let Some(listing) = &child.conflict_listing
                        && let Next::End(git::Done::Conflicted { count, merge_hook_conflicted, .. }) = &mut next
                    {
                        *count = listing.count;
                        *merge_hook_conflicted = listing.hook_conflicted;
                    }
                    next
                }
                None => sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped()),
            },
            Some(kernel::Exit::Signal(_)) | None => sequence::failed(git::Fault::Broken, &tail, child.stderr.dropped()),
        }
    }
    fn probe_result(&self, exit: Option<kernel::Exit>, tail: &[u8]) -> Next {
        match self.stop {
            Some(git::Fault::TimedOut) => return base::probe_failed(tail, b"copy probe timed out"),
            Some(git::Fault::Cancelled) => return base::probe_failed(tail, b"copy probe cancelled"),
            Some(
                git::Fault::Broken
                | git::Fault::Missing { .. }
                | git::Fault::Refused
                | git::Fault::Workflows
                | git::Fault::Unreachable,
            ) => {
                return base::probe_failed(tail, b"copy probe did not complete");
            }
            None => {}
        }
        match exit {
            Some(kernel::Exit::Code(0)) => Next::Probed { copies: bases::Copies::Clone, why: None },
            Some(kernel::Exit::Code(_)) => base::probe_failed(tail, b"cp failed without stderr"),
            Some(kernel::Exit::Signal(_)) => base::probe_failed(tail, b"cp was terminated by a signal"),
            None => base::probe_failed(tail, b"cp did not exit"),
        }
    }
    fn stdout_read(&self) -> stream::Read {
        if let Command::History(_) = self.command {
            stream::Read::Arrived { max: 16_384 }
        } else {
            // max=1 delivers a final fragment even without a delimiter.
            stream::Read::Scan {
                until: stream::Delimiter::new(&[self.delimiter()]).expect("one-byte delimiter"),
                max: 1,
            }
        }
    }
    fn delimiter(&self) -> u8 {
        match &self.command {
            Command::Base(step) => step.delimiter(),
            Command::Project(step) => step.delimiter(),
            Command::Overlay(step) => step.delimiter(),
            Command::Unmerged
            | Command::Staged(crate::staged::Step::Unmerged)
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::SnapshotCheck(invocation::SnapshotCheck::Drops { .. }) => 0,
            Command::Copy(command) => command.delimiter(),
            Command::Staged(
                crate::staged::Step::Scan { .. }
                | crate::staged::Step::Remove { .. }
                | crate::staged::Step::WriteTree
                | crate::staged::Step::Import { .. },
            )
            | Command::Reds(_)
            | Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotFetch { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(
                invocation::SnapshotCheck::Stage { .. }
                | invocation::SnapshotCheck::Tree { .. }
                | invocation::SnapshotCheck::Bases { .. }
                | invocation::SnapshotCheck::Read { .. }
                | invocation::SnapshotCheck::Changed { .. },
            )
            | Command::SnapshotReset { .. }
            | Command::Origin { .. }
            | Command::Documents(_)
            | Command::Version
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Clone { .. }
            | Command::Store { .. }
            | Command::Remote { .. }
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Clean
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::UpdateIndex { .. }
            | Command::Add
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::MergeBases { .. }
            | Command::ReadMessage { .. }
            | Command::History(_)
            | Command::BringsList { .. }
            | Command::TreeMerge(_)
            | Command::Contents(_)
            | Command::IsAncestor { .. }
            | Command::Push { .. } => b'\n',
        }
    }
    pub fn up(
        &mut self,
        event: io::Event,
        settings: &Settings,
        checkout: &checkout::Limits,
        out: &mut Outputs,
    ) -> Option<Next> {
        let phase = core::mem::replace(&mut self.phase, Phase::Settled);
        match phase {
            Phase::Spawning { failed, capture } => self.spawning(event, failed, settings, checkout, capture, out),
            Phase::Active(child) => self.active(event, child, settings, checkout, out),
            Phase::Waiting => {
                self.phase = Phase::Waiting;
                None
            }
            Phase::Settled => None,
            Phase::CopyCleanup => {
                self.phase = Phase::CopyCleanup;
                None
            }
        }
    }
    fn spawning(
        &mut self,
        event: io::Event,
        mut failed: bool,
        settings: &Settings,
        checkout: &checkout::Limits,
        capture: Capture,
        out: &mut Outputs,
    ) -> Option<Next> {
        let read = self.stdout_read();
        let commit = self.has_input();
        self.phase = match event {
            io::Event::Spawned { owner, child, pipes } if owner == self.io_owner => {
                let message = self.input();
                assert_eq!(pipes.len(), if commit { 3 } else { 2 }, "requested standard pipes");
                let mut child = Child {
                    token: child,
                    pipes: if commit {
                        [pipes.first().copied(), pipes.get(1).copied(), pipes.get(2).copied()]
                    } else {
                        [None, pipes.first().copied(), pipes.get(1).copied()]
                    },
                    ended: [!commit, false, false],
                    closed: [!commit, false, false],
                    exited: None,
                    closing: false,
                    stdout: Capped::new(capture.stdout),
                    tree_paths: match &self.op {
                        Some(op) => crate::tree_paths::Stream::for_command(&self.command, op, checkout.path_bytes),
                        None => None,
                    },
                    conflict_listing: if self.command == Command::Unmerged
                        && let Some(git::Op::Merge { .. }) = &self.op
                    {
                        Some(Box::new(output::ConflictListing::new()))
                    } else {
                        None
                    },
                    listing: if let Command::Contents(Contents::Missing { previous, .. }) = self.command {
                        Some(Box::new(Listing::Missing(contents::Listing::new(previous))))
                    } else if let Command::History(History::Batch { base, count, .. }) = &self.command {
                        Some(Box::new(Listing::Messages(history::Stream::new(*base, *count))))
                    } else {
                        None
                    },
                    stderr: ByteRing::new(capture.stderr),
                    dropped: 0,
                    message,
                    sent: 0,
                };
                self.ran = true;
                if self.stop.is_some() || self.aborted {
                    child.close(self.aborted, stop_reason(self.stop), out);
                } else {
                    child.read(1, read, out);
                    child.read(2, read, out);
                    if let Some(input) = child.pipes.first().copied().flatten() {
                        if child.message.is_empty() {
                            child.finish_input(input, out);
                        } else {
                            demand(
                                input,
                                stream::Read::Nothing,
                                settings.largest_room.min(u32::try_from(child.message.len()).expect("bounded message")),
                                out,
                            );
                        }
                    }
                }
                Phase::Active(child)
            }
            io::Event::Failed { owner, .. } if owner == self.io_owner => {
                failed = true;
                Phase::Spawning { failed, capture }
            }
            io::Event::Closed { owner } if owner == self.io_owner && failed => return Some(self.spawn_failed()),
            io::Event::Listening { .. }
            | io::Event::Accepted { .. }
            | io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::Stream { .. }
            | io::Event::Output { .. }
            | io::Event::Spawned { .. }
            | io::Event::Exited { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. }
            | io::Event::Resized
            | io::Event::Window { .. }
            | io::Event::Shutdown { .. }
            | io::Event::Failed { .. }
            | io::Event::Closed { .. } => Phase::Spawning { failed, capture },
        };
        None
    }
    fn spawn_failed(&self) -> Next {
        if self.command == Command::Base(BaseCommand::Probe) {
            return if self.stop.is_some() {
                self.probe_result(None, b"")
            } else {
                base::probe_failed(b"", b"could not start cp")
            };
        }
        let fault = self.stop.unwrap_or(git::Fault::Broken);
        Next::End(if self.ran {
            git::Done::FailedWithOutput { fault, diagnostic: git::PushDiagnostic::empty() }
        } else {
            git::Done::Failed { fault }
        })
    }
    fn active(
        &mut self,
        event: io::Event,
        mut child: Child,
        settings: &Settings,
        checkout: &checkout::Limits,
        out: &mut Outputs,
    ) -> Option<Next> {
        let read = self.stdout_read();
        match event {
            io::Event::Exited { owner, exit } if owner == self.io_owner => child.exited = Some(exit),
            io::Event::Stream { owner, up } => {
                if let Some(i) = child.pipe(owner) {
                    match up {
                        stream::Up::Bytes(bytes) if i != 0 => {
                            if i == 1 {
                                if let Some(listing) = &mut child.conflict_listing {
                                    listing.feed(&bytes);
                                }
                                if let Some(paths) = &mut child.tree_paths {
                                    paths.feed(&bytes);
                                } else if let Some(Listing::Missing(listing)) = child.listing.as_deref_mut() {
                                    listing.feed(&bytes);
                                } else if let Some(Listing::Messages(messages)) = child.listing.as_deref_mut() {
                                    messages.feed(&bytes);
                                    if messages.stopped() && !child.closing {
                                        child.close(false, kernel::Reason::Closed, out);
                                    }
                                } else {
                                    let kept = if child.dropped == 0 {
                                        bytes.len().min(skein_lib::usize_of(child.stdout.room()))
                                    } else {
                                        0
                                    };
                                    child.stdout.write(bytes.get(..kept).expect("kept prefix")).expect("stdout room");
                                    let dropped = bytes.len().checked_sub(kept).expect("kept prefix");
                                    child.dropped = child.dropped.saturating_add(skein_lib::len_u64(dropped));
                                }
                            } else {
                                child.stderr.write(&bytes);
                            }
                            if !child.closing {
                                child.read(i, read, out);
                            }
                        }
                        stream::Up::Room if i == 0 && !child.closing => child.send(settings.largest_room, out),
                        stream::Up::End => {
                            *child.ended.get_mut(i).expect("standard pipe") = true;
                            if !child.closing {
                                emit(out, io::Request::Close { entity: owner });
                            }
                        }
                        stream::Up::Failed(_) => {
                            *child.ended.get_mut(i).expect("standard pipe") = true;
                            if self.stop.is_none() {
                                self.stop = Some(git::Fault::Broken);
                                child.close(self.aborted, stop_reason(self.stop), out);
                            }
                        }
                        stream::Up::Bytes(_) | stream::Up::Room => {}
                    }
                }
            }
            io::Event::Closed { owner } => {
                if owner == self.io_owner || owner == child.token {
                    // io's child Closed guarantees its pipes are closed too.
                    let next = self.result(&child, checkout);
                    return Some(next);
                }
                if let Some(i) = child.pipe(owner) {
                    *child.closed.get_mut(i).expect("standard pipe") = true;
                }
            }
            io::Event::Failed { owner, .. } if owner == self.io_owner => {
                if self.stop.is_none() {
                    self.stop = Some(git::Fault::Broken);
                    child.close(self.aborted, stop_reason(self.stop), out);
                }
            }
            io::Event::Listening { .. }
            | io::Event::Accepted { .. }
            | io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::Output { .. }
            | io::Event::Spawned { .. }
            | io::Event::Exited { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. }
            | io::Event::Resized
            | io::Event::Window { .. }
            | io::Event::Shutdown { .. }
            | io::Event::Failed { .. } => {}
        }
        if !child.closing && child.exited.is_some() && child.outputs_ended() {
            child.closing = true;
            emit(out, io::Request::Close { entity: child.token });
        }
        self.phase = Phase::Active(child);
        None
    }
    pub fn found_version(&self) -> Option<Version> {
        match &self.phase {
            Phase::Active(child)
                if child.exited == Some(kernel::Exit::Code(0)) && self.stop.is_none() && child.dropped == 0 =>
            {
                output::version(child.stdout.as_bytes())
            }
            Phase::Active(_) | Phase::Waiting | Phase::Spawning { .. } | Phase::Settled | Phase::CopyCleanup => None,
        }
    }
}
impl Child {
    fn outputs_ended(&self) -> bool {
        self.ended.get(1) == Some(&true) && self.ended.get(2) == Some(&true)
    }
    fn pipe(&self, token: Token) -> Option<usize> {
        for (i, pipe) in self.pipes.iter().enumerate() {
            if *pipe == Some(token) {
                return Some(i);
            }
        }
        None
    }
    fn read(&self, i: usize, stdout: stream::Read, out: &mut Outputs) {
        if let Some(token) = self.pipes.get(i).copied().flatten() {
            let read = if i == 1 { stdout } else { stream::Read::Line { max: 1 } };
            demand(token, read, 0, out);
        }
    }
    fn send(&mut self, room: u32, out: &mut Outputs) {
        let token = self.pipes.first().copied().flatten().expect("commit stdin");
        let remaining = self.message.len().checked_sub(self.sent).expect("sent within message");
        let amount = remaining.min(skein_lib::usize_of(room));
        let end = self.sent.checked_add(amount).expect("bounded message");
        let bytes = Box::from(self.message.get(self.sent..end).expect("message piece"));
        emit(out, io::Request::Stream { stream: token, down: stream::Down::Send(bytes) });
        self.sent = end;
        if end == self.message.len() {
            self.finish_input(token, out);
        } else {
            demand(
                token,
                stream::Read::Nothing,
                u32::try_from(remaining.checked_sub(amount).expect("remaining message"))
                    .expect("bounded message")
                    .min(room),
                out,
            );
        }
    }
    fn finish_input(&mut self, token: Token, out: &mut Outputs) {
        *self.ended.first_mut().expect("stdin") = true;
        emit(out, io::Request::Stream { stream: token, down: stream::Down::Finish });
        emit(out, io::Request::Close { entity: token });
    }
    fn close(&mut self, aborted: bool, reason: kernel::Reason, out: &mut Outputs) {
        if !aborted {
            emit(
                out,
                io::Request::Signal {
                    child: self.token,
                    signal: kernel::Signal::Kill,
                    to: kernel::Target::Group,
                    reason,
                },
            );
        }
        emit(
            out,
            if aborted { io::Request::Abort { entity: self.token } } else { io::Request::Close { entity: self.token } },
        );
        for token in self.pipes.iter().flatten() {
            emit(
                out,
                if aborted { io::Request::Abort { entity: *token } } else { io::Request::Close { entity: *token } },
            );
        }
        self.closing = true;
    }
}

fn stop_reason(fault: Option<git::Fault>) -> kernel::Reason {
    match fault {
        Some(git::Fault::TimedOut) => kernel::Reason::Deadline,
        Some(git::Fault::Cancelled) => kernel::Reason::Cancelled,
        Some(git::Fault::Broken) | None => kernel::Reason::Closed,
        Some(git::Fault::Missing { .. } | git::Fault::Refused | git::Fault::Workflows | git::Fault::Unreachable) => {
            kernel::Reason::Unknown
        }
    }
}

fn directory(_op: &git::Op, _command: &Command) -> Box<[u8]> {
    Box::new([])
}
