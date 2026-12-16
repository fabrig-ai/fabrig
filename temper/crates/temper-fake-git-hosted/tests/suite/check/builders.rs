//! Every builder shape is admitted or has its refusal named (temper/docs/design/testing/fakes.md, 3).
use super::{Refusal, check, fixtures};
use skein_io::kernel::Spawn;
use skein_lib::Token;
use temper_worker_domain_checkout::{
    documents::{File, Operation},
    git::{self, Commit, Into, Kind, Op, Snapshot, Trees, Want},
};
use temper_worker_protocol_git::{
    contents::{Roots, Step as Contents},
    copies::Command as Copy,
    documents::Step as Documents,
    invocation::{self, Command, Format, MergeParents, Project},
    reds::CheckCommand as Reds,
    tree_merge::{RealHead, Side, Step as TreeMerge},
};

use super::super::documents;
mod recorded;

const HOME: &[u8] = b"/worker/home";
const REMOTE: &[u8] = b"https://forge.example/acme/app.git";
const BRANCH: &[u8] = b"topic";
const STORE: Token = Token::new(9);

// Vars that are decided in the Git component rather than in invocation::environment.
#[derive(Clone, Copy)]
enum Environment {
    Standard(Option<Kind>),
    Recorded,
}

fn classification(op: &Op, command: &Command, spawn: &Spawn) -> Result<(), Refusal> {
    match command {
        Command::Documents(step) => match step {
            Documents::Fetch { .. }
            | Documents::Ancestor { .. }
            | Documents::List { .. }
            | Documents::Blobs { .. }
            | Documents::Hash { .. }
            | Documents::Tree { .. }
            | Documents::Commit { .. }
            | Documents::Push { .. } => Ok(()),
        },
        Command::Contents(step) => match step {
            Contents::Bases { .. } | Contents::Missing { .. } | Contents::Fetch { .. } => Err(Refusal::Usage),
        },
        Command::TreeMerge(step) => match step {
            TreeMerge::Head => Err(Refusal::Broken("placeholder committer")),
            TreeMerge::Types { .. }
            | TreeMerge::Import { .. }
            | TreeMerge::Connected { .. }
            | TreeMerge::Commit { .. }
            | TreeMerge::Restore { .. } => Err(Refusal::Usage),
            TreeMerge::Checkout { .. } | TreeMerge::Merge { .. } => Ok(()),
        },
        Command::Copy(step) => match step {
            Copy::Clean
            | Copy::Quit
            | Copy::Replay { .. }
            | Copy::Head
            | Copy::Abort { .. }
            | Copy::HookDirectory { .. }
            | Copy::HookEntries { .. }
            | Copy::HookLink { .. } => Ok(()),
        },
        Command::Reds(step) => match step {
            Reds::Pin | Reds::Merge | Reds::Base { .. } | Reds::Ancestor { .. } => Ok(()),
        },
        Command::Project(step) => match step {
            Project::Base { .. }
            | Project::Source { .. }
            | Project::Make { .. }
            | Project::Tip { .. }
            | Project::Contains { .. } => Ok(()),
        },
        Command::Base(_) | Command::Tracked { .. } | Command::UpdateIndex { .. } => Err(Refusal::Usage),
        Command::Push { .. } => {
            if let Op::Push { lazy_blobs: true, .. } = op {
                Err(Refusal::Usage)
            } else {
                Ok(())
            }
        }
        Command::Unmerged if spawn.env.iter().any(|entry| entry.starts_with(b"GIT_INDEX_FILE=")) => {
            Err(Refusal::Broken("unexpected private index"))
        }
        Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotFetch { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Version
        | Command::Origin { .. }
        | Command::Clone { .. }
        | Command::Remote { .. }
        | Command::Store { .. }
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
        | Command::Staged(_)
        | Command::Unmerged
        | Command::Add
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::CommitTree { .. }
        | Command::MergeBases { .. }
        | Command::BringsList { .. }
        | Command::IsAncestor { .. }
        | Command::ReadMessage { .. }
        | Command::History(_)
        | Command::Overlay(_) => Ok(()),
    }
}

pub(super) fn check_all() {
    let examples = Examples::new();
    examples.store_and_checkout();
    examples.merge_and_commit();
    examples.queries_and_pushes();
    examples.documents();
    recorded::check_worker_environments(&examples);
}

struct Examples {
    one: Commit,
    two: Commit,
    at: git::Place,
}
impl Examples {
    fn new() -> Self {
        let counted = |n| invocation::object(&temper_fake_git::id::id(n)).expect("counted id");
        Self {
            one: counted(1),
            two: counted(2),
            at: git::Place { workspace: Token::new(7), repository: b"specimen".as_slice().into(), git: None },
        }
    }

    fn check(op: &Op, commands: impl IntoIterator<Item = Command>) {
        for command in commands {
            let environment = match &command {
                Command::Documents(step) => Environment::Standard(documents::kind(step)),
                Command::Clean
                | Command::Copy(Copy::Clean)
                | Command::Project(_)
                | Command::Overlay(_)
                | Command::Version => Environment::Standard(None),
                Command::SnapshotFetch { .. } => Environment::Standard(Some(Kind::Fetch)),
                Command::Unmerged if op.kind() == Kind::Merge => Environment::Standard(None),
                Command::UpdateRef { .. } | Command::UpdateCounts { .. } | Command::DeleteCounts
                    if matches!(op, Op::Fetch { .. } | Op::Counts { .. }) =>
                {
                    Environment::Recorded
                }
                _ => Environment::Standard(Some(op.kind())),
            };
            let Environment::Standard(kind) = environment else {
                panic!("record the worker's environment for {command:?}")
            };
            let settings = temper_worker_protocol_git_world::fixtures::settings();
            let spawn = Spawn {
                reach: None,
                program: settings.git.expect("fixture program"),
                args: invocation::arguments_for(op, &command),
                env: invocation::environment(HOME, kind, Some(&fixtures::identity())),
                root: settings.root,
                dir: Box::new([]),
                pipes: Box::new([]),
            };
            check_one(op, &command, &spawn);
        }
    }

    fn store_and_checkout(&self) {
        let (at, one) = (self.at.clone(), self.one);
        let store =
            Op::Store { store: STORE, aside: None, remote: REMOTE.into(), identity: 1, account: None, git: None };
        Self::check(
            &store,
            [Command::Version, Command::Store { directory: b"stores/9.new".as_slice().into(), remote: REMOTE.into() }],
        );
        Self::check(
            &Op::Look { at: at.clone(), remote: REMOTE.into(), store: STORE },
            [Command::Origin { directory: invocation::git_dir(&at) }],
        );
        let clone = Op::Clone { at: at.clone(), store: STORE, remote: REMOTE.into() };
        Self::check(&clone, [Command::Format]);
        for format in [Format::Sha1, Format::Sha256] {
            Self::check(&clone, [Command::Remote { remote: REMOTE.into(), format }]);
            for bare in [false, true] {
                Self::check(&clone, [Command::Clone { directory: invocation::git_dir(&at), bare, format }]);
            }
        }
        for into in [Into::Fetched, Into::Landing] {
            Self::check(&Op::Point { at: at.clone(), into, commit: one }, [Command::UpdateRef { into, commit: one }]);
            for want in [Want::Default, Want::Branch { branch: BRANCH.into() }, Want::Commit { commit: one }] {
                let op = Op::Fetch {
                    at: at.clone(),
                    store: STORE,
                    remote: REMOTE.into(),
                    want,
                    into,
                    identity: 1,
                    account: None,
                };
                let temper_worker_protocol_git::sequence::Next::Run(command @ Command::Fetch { .. }) =
                    temper_worker_protocol_git::sequence::first(&op)
                else {
                    panic!("fetch starts with fetch")
                };
                Self::check(&op, [command]);
            }
        }
        Self::check(
            &Op::Counts { at: at.clone(), store: STORE, remote: REMOTE.into(), identity: 1, account: None },
            [Command::FetchCounts { remote: REMOTE.into(), workspace: at.workspace }],
        );
        for store in [None, Some(STORE)] {
            Self::check(
                &Op::Pack { at: at.clone(), store },
                [Command::CountObjects { store }, Command::Repack { store }],
            );
        }
        let out = |keep_ignored| Op::CheckOut {
            at: at.clone(),
            commit: one,
            clean: true,
            keep_ignored,
            copied_index: false,
            identity: 1,
            account: None,
        };
        Self::check(&out(false), [Command::CheckOut { commit: one }, Command::Clean]);
        Self::check(&out(true), [Command::Copy(Copy::Clean)]);
        let replay = Op::Replay { at: at.clone(), from: one, onto: self.two, identity: 1, account: None };
        Self::check(
            &replay,
            [
                Command::Copy(Copy::Quit),
                Command::Copy(Copy::Replay { from: one, onto: self.two }),
                Command::Unmerged,
                Command::Copy(Copy::Abort { files: Box::new([]), cut: false }),
                Command::Copy(Copy::Head),
            ],
        );
        Self::check(
            &Op::FinishHook { at: at.clone(), commit: one },
            [
                Command::Copy(Copy::HookDirectory { commit: one }),
                Command::Copy(Copy::HookEntries { tree: self.two }),
                Command::Copy(Copy::HookLink { blob: self.two, hook: b"finish".as_slice().into() }),
            ],
        );
    }

    fn merge_and_commit(&self) {
        let (at, one, two) = (self.at.clone(), self.one, self.two);
        Self::check(
            &Op::Merge { at: at.clone(), theirs: two, trees: None, identity: 1, account: None },
            [Command::Merge { theirs: two }, Command::MergeHistory { theirs: two }, Command::Unmerged],
        );
        Self::check(&Op::Reset { at: at.clone(), commit: one }, [Command::SnapshotReset { commit: one }]);
        for merging in [None, Some(two)] {
            let op = self.commit(merging, false);
            Self::check(
                &op,
                [Command::Add, Command::WriteTree, Command::CommitTree { tree: two, parent: one, merging }],
            );
            if merging.is_none() {
                Self::check(&op, [Command::DiffIndex { parent: one }]);
            } else {
                Self::check(&op, [Command::Unmerged]);
            }
        }
        let op = self.commit(None, true);
        let parents = MergeParents { first: one, second: two };
        Self::check(
            &op,
            [
                Command::SnapshotHead,
                Command::SnapshotMerge { head: one, committed: None },
                Command::SnapshotFetch { remote: REMOTE.into(), head: one, merging: Some(two), parents },
                Command::SnapshotReachable { head: one, merging: Some(two), parents },
                Command::SnapshotReset { commit: two },
            ],
        );
        let op = Op::ProjectHead {
            at: at.clone(),
            tip: one,
            source: two,
            base: one,
            title: Box::new([]),
            identity: 1,
            account: None,
        };
        Self::check(
            &op,
            [
                Command::Project(Project::Base { commit: one }),
                Command::Project(Project::Source { commit: two, goal: Box::new([]) }),
                Command::Project(Project::Make { entries: Box::new([]) }),
                Command::Project(Project::Tip { commit: one, tree: two }),
                Command::Project(Project::Contains { tip: one, source: two, tree: two }),
                Command::CommitTree { tree: two, parent: one, merging: Some(two) },
            ],
        );
        let op = Op::Reds {
            at,
            action: git::Reds::Write {
                watch: Box::new([]),
                reds: Box::new([git::Red { key: b"check".as_slice().into(), head: two.raw()[..20].into() }]),
            },
        };
        Self::check(
            &op,
            [
                Command::Reds(Reds::Pin),
                Command::Reds(Reds::Merge),
                Command::Reds(Reds::Base { merging: false }),
                Command::Reds(Reds::Base { merging: true }),
                Command::Reds(Reds::Ancestor {
                    expected: two.raw()[..20].into(),
                    base: one,
                    width: 20,
                    index: 0,
                    kept: Box::new([]),
                }),
            ],
        );
    }

    fn commit(&self, merging: Option<Commit>, snapshot: bool) -> Op {
        Op::Commit {
            at: self.at.clone(),
            parent: self.one,
            merging,
            always: false,
            title: Box::new([]),
            body: Box::new([]),
            identity: 1,
            snapshot: snapshot.then(|| Snapshot { remote: REMOTE.into(), account: None, pushed: None }),
            staged: false,
        }
    }

    fn queries_and_pushes(&self) {
        let (at, one, two) = (self.at.clone(), self.one, self.two);
        Self::check(
            &Op::DiffPaths { at: at.clone(), before: one, after: two, markdown: false },
            [Command::DiffPaths { before: one, after: two }, Command::GoalTree { commit: two }],
        );
        Self::check(
            &Op::Brings { at: at.clone(), head: two, base: one, upstream: two },
            [
                Command::MergeBases { head: two, upstream: two },
                Command::BringsList { bases: Box::new([two]), base: one },
            ],
        );
        let ancestry = Command::IsAncestor { expected: one, commit: two };
        Self::check(&Op::IsAncestor { at: at.clone(), ancestor: one, commit: two }, [ancestry.clone()]);
        Self::check(&Op::Message { at: at.clone(), commit: two }, [Command::ReadMessage { commit: two }]);
        Self::check(
            &Op::Create {
                at: at.clone(),
                remote: REMOTE.into(),
                branch: BRANCH.into(),
                commit: one,
                identity: 1,
                account: None,
            },
            [Command::Create { remote: REMOTE.into(), branch: BRANCH.into(), commit: one }],
        );
        for expected in [None, Some(one)] {
            for lazy_blobs in [false, true] {
                let op = Op::Push {
                    at: at.clone(),
                    remote: REMOTE.into(),
                    commit: two,
                    branch: BRANCH.into(),
                    expected,
                    rewind: false,
                    lazy_blobs,
                    identity: 1,
                    account: None,
                };
                if expected.is_some() && !lazy_blobs {
                    Self::check(&op, [ancestry.clone()]);
                }
                Self::check(
                    &op,
                    [Command::Push { remote: REMOTE.into(), commit: two, branch: BRANCH.into(), expected }],
                );
            }
        }
        Self::check(
            &Op::PushLeased {
                at,
                remote: REMOTE.into(),
                commit: two,
                branch: BRANCH.into(),
                expected: one,
                identity: 1,
                account: None,
            },
            [Command::Push { remote: REMOTE.into(), commit: two, branch: BRANCH.into(), expected: Some(one) }],
        );
    }

    fn documents(&self) {
        let (one, two) = (self.one, self.two);
        let op = |operation| documents::op(documents::STORE, operation);
        let reference = documents::REFERENCE;
        let prepare = op(Operation::Prepare {
            start: one,
            remote: REMOTE.into(),
            reference: reference.into(),
            identity: 1,
            account: None,
        });
        Self::check(
            &prepare,
            [
                Command::Documents(Documents::Fetch {
                    workspace: documents::WORKSPACE,
                    remote: REMOTE.into(),
                    reference: reference.into(),
                }),
                Command::Documents(Documents::Ancestor { start: one, tip: two }),
                Command::Documents(Documents::List { start: one }),
                Command::Documents(Documents::Blobs { entries: Box::new([]) }),
            ],
        );
        for parent in [None, Some(one)] {
            let save = op(Operation::Commit {
                parent,
                files: Box::new([File { name: documents::FILE.into(), bytes: documents::FIRST.into() }]),
                title: documents::TITLE.into(),
                identity: 1,
            });
            Self::check(
                &save,
                [
                    Command::Documents(Documents::Hash { index: 0, tree: Box::new([]) }),
                    Command::Documents(Documents::Tree { input: Box::new([]) }),
                    Command::Documents(Documents::Commit { tree: two, parent }),
                ],
            );
            let push = op(Operation::Push {
                remote: REMOTE.into(),
                reference: reference.into(),
                commit: two,
                expected: parent,
                identity: 1,
                account: None,
            });
            Self::check(
                &push,
                [Command::Documents(Documents::Push {
                    remote: REMOTE.into(),
                    reference: reference.into(),
                    commit: two,
                    expected: parent,
                })],
            );
        }
    }
}

fn check_one(op: &Op, command: &Command, spawn: &Spawn) {
    let given = check(spawn);
    let expected = classification(op, command, spawn);
    match (expected, given) {
        (Ok(()), Ok(checked)) => {
            // Some steps carry sequence state not present in argv, or share
            // their vector with another command (e.g. Project::Contains).
            if !matches!(
                command,
                Command::CountObjects { store: Some(_) }
                    | Command::Repack { store: Some(_) }
                    | Command::SnapshotMerge { .. }
                    | Command::SnapshotFetch { .. }
                    | Command::SnapshotReachable { .. }
                    | Command::Remote { format: Format::Sha256, .. }
                    | Command::Reds(Reds::Merge | Reds::Ancestor { .. })
                    | Command::Project(Project::Tip { .. } | Project::Contains { .. })
                    | Command::Copy(Copy::HookLink { .. })
                    | Command::TreeMerge(TreeMerge::Checkout { .. } | TreeMerge::Merge { .. })
            ) {
                assert_eq!(&checked.command, command, "decoded invocation");
            }
            let tree = spawn.args.iter().find_map(|word| word.strip_prefix(b"--work-tree="));
            let dir = if matches!(command, Command::Origin { .. }) { None } else { checked.git_dir.as_deref() };
            assert_eq!(invocation::arguments_at(&checked.command, dir, tree), spawn.args, "{command:?}");
        }
        (Err(expected), Err(given)) => assert_eq!(given, expected, "{command:?}"),
        (expected, given) => panic!("{command:?}: expected {expected:?}, got {given:?}"),
    }
}
