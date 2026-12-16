//! Shared spawn fixtures, also used by the hosted world's program tests.
use skein_io::kernel::{Fd, Pipe, Spawn, Way};
use skein_lib::Secret;
use temper_worker_domain_checkout::git;
use temper_worker_protocol_git::{
    Identity,
    invocation::{self, Command, Source},
};
/// Only the header may hold this token's bytes.
pub const TOKEN: &[u8] = b"fake-git-identity-token";
/// The scenario's git identity.
#[must_use]
pub fn identity() -> Identity {
    Identity {
        token: Secret::new(TOKEN.into()),
        login: b"worker".as_slice().into(),
        name: b"Worker".as_slice().into(),
        email: b"worker@example.invalid".as_slice().into(),
    }
}
/// The spawn the component makes for the command's operation.
#[must_use]
pub fn spawn_of(command: &Command) -> Spawn {
    let kind = match command {
        Command::Documents(_) => panic!("documents plumbing is tested at its own protocol boundary"),
        Command::Base(_) => panic!("base invocations are not admitted by fake git"),
        Command::CountObjects { .. } | Command::Repack { .. } => Some(git::Kind::Pack),
        Command::Reds(_) => Some(git::Kind::Reds),
        Command::MergeBases { .. } | Command::BringsList { .. } => Some(git::Kind::Brings),
        Command::ReadMessage { .. } | Command::History(_) => Some(git::Kind::Message),
        Command::Format | Command::Clone { .. } | Command::Remote { .. } | Command::UpdateRef { .. } => {
            Some(git::Kind::Clone)
        }
        Command::Store { .. } => Some(git::Kind::Store),
        Command::SnapshotFetch { .. } | Command::Fetch { .. } => Some(git::Kind::Fetch),
        Command::FetchCounts { .. } => Some(git::Kind::Counts),
        Command::Create { .. } => Some(git::Kind::Create),
        Command::Push { .. } | Command::IsAncestor { .. } => Some(git::Kind::Push),
        Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Staged(_)
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::CommitTree { .. } => Some(git::Kind::Commit),
        Command::CheckOut { .. } => Some(git::Kind::CheckOut),
        Command::Merge { .. } | Command::MergeHistory { .. } | Command::TreeMerge(_) => Some(git::Kind::Merge),
        Command::Contents(_) => Some(git::Kind::Contents),
        Command::DiffPaths { .. } | Command::GoalTree { .. } | Command::Tracked { .. } => Some(git::Kind::DiffPaths),
        Command::Copy(..)
        | Command::Version
        | Command::Clean
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::Project(_)
        | Command::Overlay(_) => None,
        Command::Origin { .. } => Some(git::Kind::Look),
    };
    let mut pipes =
        vec![Pipe { child: 1, way: Way::Out, parent: None }, Pipe { child: 2, way: Way::Out, parent: None }];
    if matches!(
        command,
        Command::CommitTree { .. }
            | Command::UpdateIndex { .. }
            | Command::Project(invocation::Project::Make { .. })
            | Command::Overlay(
                temper_worker_protocol_git::overlay::Step::Make { .. }
                    | temper_worker_protocol_git::overlay::Step::Hash { .. }
            )
    ) {
        pipes.insert(0, Pipe { child: 0, way: Way::In, parent: None });
    }
    Spawn {
        reach: None,
        program: b"/usr/bin/git".as_slice().into(),
        args: invocation::arguments(command),
        env: invocation::environment(b"/worker/home", kind, Some(&identity())),
        root: Fd::new(1),
        dir: if matches!(command, Command::Origin { .. }) {
            b"".as_slice().into()
        } else {
            b"workspaces/1/app".as_slice().into()
        },
        pipes: pipes.into_boxed_slice(),
    }
}

/// The protocol world's synchronous forge configuration, shared by the worlds.
pub use crate::forge::config;
use skein_fake_forge_domain::{self as domain, api};
use skein_fake_peers::forge::Forge;
use skein_lib::{Duration, List};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use temper_fake_checkout::{
    Checkout,
    git::{self as local, Remote, Tree},
};
use temper_fake_git::{Answer, Typed, answer, check, id::id};
/// Each protocol or refusal case has its own equivalent checkout fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    MissingRepository,
    MissingBranch,
    MissingCommit,
    WrongToken,
    ProtectedBranch,
    Unreachable,
    NoPermission,
}
/// The forge and local files for one invocation or a hosted-world story.
#[derive(Debug)]
pub struct Scenario {
    pub transport: Typed,
    pub checkout: Checkout,
    pub base: u64,
    pub topic: u64,
    pub at: Vec<u8>,
    pub remote: Vec<u8>,
}
/// One repository, acme/app, with a base and a topic commit.
#[must_use]
pub fn scenario() -> Scenario {
    named(b"acme/app", None)
}
/// The API table the HTTP and git processes share.
#[must_use]
pub fn table(full: &[u8], protected: Option<&[u8]>) -> skein_fake_forge_forgejo::Config {
    let mut tokens = List::with_capacity(2);
    tokens.push((Secret::new(TOKEN.into()), 1)).expect("two tokens");
    tokens.push((Secret::new(b"fake-git-stranger-token".as_slice().into()), 2)).expect("two tokens");
    let mut users = List::with_capacity(2);
    users.push((1, b"worker".as_slice().into())).expect("two users");
    users.push((2, b"stranger".as_slice().into())).expect("two users");
    let mut repositories = List::with_capacity(1);
    repositories
        .push(skein_fake_forge_forgejo::Repository { id: 2, full: full.into(), protected: protected.map(Into::into) })
        .expect("one repository");
    skein_fake_forge_forgejo::Config {
        base: b"http://127.0.0.1:3000".as_slice().into(),
        tokens,
        users,
        repositories,
        max_response_items: 8,
        default_paging_num: 30,
        sources: Box::new([]),
        hooks: None,
        faults: skein_fake_forge_forgejo::Faults { reset: 0, drop: 0, server_error: 0 },
    }
}
/// The transcript's repository name, with an unborn fixture for fixture/empty.
#[must_use]
pub fn named(full: &[u8], protected: Option<&[u8]>) -> Scenario {
    let mut domain = domain::Domain::new(&config(), 1);
    let setup = api::Setup {
        workflows: Box::new([]),
        id: 2,
        name: full.into(),
        default: b"main".as_slice().into(),
        tree: files(tree(b"base\n")),
        labels: Box::new([]),
        checks: api::Checks {
            sequence: None,
            head_pace: Box::new([]),
            cues: Box::new([]),
            contexts: Box::new([]),
            latency_min: Duration::ZERO,
            latency_max: Duration::ZERO,
            silent: 0,
            passes: 1000,
            reruns: 0,
            cue: None,
        },
        protection: protected.map(|branch| api::Protection {
            branch: branch.into(),
            contexts: Box::new([]),
            approvals: 0,
            dismiss_stale: false,
            queue: false,
            linear: false,
            code_owners: false,
            bypassing_users: Box::new([]),
        }),
        hooked: false,
    };
    let base = if full == b"fixture/empty" {
        domain::unborn_repository(&mut domain, &config(), setup);
        0
    } else {
        domain::repository(&mut domain, &config(), setup)
    };
    domain::grant(&mut domain, full, 1, api::Permission::Write);
    domain::grant(&mut domain, full, 2, api::Permission::Read);
    let forge = Rc::new(RefCell::new(Forge::new(domain, config())));
    let mut transport = Typed::new(forge, &table(full, protected));
    let identity = identity();
    transport.authenticate(Some(&(identity.login, identity.token)));
    let topic = if base == 0 {
        0
    } else {
        transport.store(base, None, false, tree(b"topic\n"), b"topic").expect("changed tree")
    };
    if base != 0 {
        transport.push(&remote(full), b"topic", topic, None).expect("new topic");
    }
    let at = b"workspaces/1/specimen".to_vec();
    let mut checkout = Checkout::new();
    if base != 0 {
        local::clone_repository(&mut transport, &mut checkout, &remote(full), &at).expect("fixture clone");
        checkout.write(&[at.as_slice(), b"/.git/temper-remote"].concat(), &remote(full));
        local::check_out(&transport, &mut checkout, &at, base).expect("fixture checkout");
    }
    let mut scenario = Scenario { transport, checkout, base, topic, at, remote: remote(full) };
    if base != 0 {
        apply(&mut scenario, &Command::Add);
    }
    scenario
}
fn remote(full: &[u8]) -> Vec<u8> {
    [b"http://127.0.0.1:3000/".as_slice(), full, b".git"].concat()
}
fn tree(content: &[u8]) -> Tree {
    BTreeMap::from([(b"conflict.txt".to_vec(), content.to_vec())])
}
fn files(tree: Tree) -> Box<[api::File]> {
    tree.into_iter().map(|(path, content)| api::File { path: path.into(), content: content.into() }).collect()
}
fn commit(number: u64) -> git::Commit {
    invocation::object(&id(number)).expect("counted id")
}
/// Run the command through the fake program's invocation check and answer.
pub fn apply(scenario: &mut Scenario, command: &Command) -> Answer {
    apply_spawn(scenario, command, spawn_of(command))
}

/// Run a sequence step with the operation's replay identity, including local reads.
pub fn apply_replay(scenario: &mut Scenario, command: &Command) -> Answer {
    let mut spawn = spawn_of(command);
    spawn.env = invocation::environment(b"/worker/home", Some(git::Kind::Replay), Some(&identity()));
    apply_spawn(scenario, command, spawn)
}

fn apply_spawn(scenario: &mut Scenario, command: &Command, mut spawn: Spawn) -> Answer {
    if !matches!(command, Command::Origin { .. } | Command::Version | Command::Clone { .. } | Command::Store { .. }) {
        let metadata = local::directory(&scenario.checkout, &scenario.at);
        spawn.args = invocation::arguments_at(command, Some(&metadata), Some(&scenario.at));
        spawn.dir = Box::new([]);
        if matches!(
            command,
            Command::SnapshotCheck(
                invocation::SnapshotCheck::Stage { .. }
                    | invocation::SnapshotCheck::Tree { .. }
                    | invocation::SnapshotCheck::Bases { .. }
                    | invocation::SnapshotCheck::Read { .. }
                    | invocation::SnapshotCheck::Drops { .. }
            )
        ) {
            let scratch = [metadata.as_slice(), b"/temper-scan"].concat();
            if matches!(command, Command::SnapshotCheck(invocation::SnapshotCheck::Stage { .. })) {
                let original = [metadata.as_slice(), b"/index"].concat();
                let bytes = scenario.checkout.content(&original).expect("worker index").to_vec();
                scenario.checkout.write(&scratch, &bytes);
            }
            let mut env = spawn.env.into_vec();
            env.push([b"GIT_INDEX_FILE=/worker/", &scratch[..]].concat().into());
            spawn.env = env.into();
        }
    } else if !matches!(command, Command::Origin { .. }) {
        spawn.dir = scenario.at.clone().into();
    }
    let checked = check(&spawn).expect("fixture spawn");
    answer(&checked, &mut scenario.checkout, &mut scenario.transport)
}
fn ours(scenario: &mut Scenario) -> u64 {
    let number = scenario.transport.store(scenario.base, None, false, tree(b"ours\n"), b"ours").expect("changed tree");
    scenario.checkout.write(&[scenario.at.as_slice(), format!("/.git/objects/{number}").as_bytes()].concat(), b"");
    number
}
fn conflicted(scenario: &mut Scenario) {
    let ours = ours(scenario);
    apply(scenario, &Command::CheckOut { commit: commit(ours) });
    apply(scenario, &Command::Merge { theirs: commit(scenario.topic) });
}
fn stage_ours(scenario: &mut Scenario) -> git::Commit {
    scenario.checkout.write(&[scenario.at.as_slice(), b"/conflict.txt"].concat(), b"ours\n");
    apply(scenario, &Command::Add);
    let result = apply(scenario, &Command::WriteTree);
    invocation::object(result.stdout.strip_suffix(b"\n").expect("tree terminator")).expect("tree id")
}
/// Prepare independently of the transcript files, then run the actual fake.
#[must_use]
pub fn answer_case(case: &str, fault: Fault) -> Answer {
    let protected = match case {
        "create-protected" => Some(b"blocked".as_slice()),
        "push-protected" => Some(b"main".as_slice()),
        _ => None,
    };
    let full = match case {
        "create-protected" | "push-protected" => b"fixture/guarded".as_slice(),
        "clone-stranger-private" => b"fixture/private",
        "fetch-sha256-branch" | "clone-sha256" | "object-format-sha256" => b"fixture/hashed",
        "clone-empty" => b"fixture/empty",
        _ => b"fixture/specimen",
    };
    let mut scenario = named(full, protected);
    if matches!(case, "counts-present" | "counts-update" | "counts-delete") {
        let mut forge = scenario.transport.forge.borrow_mut();
        let config = forge.config.clone();
        scenario.transport.counts.publish(&mut forge.domain, &config, full, b"{}\n");
    }
    let command = command_case(case, &mut scenario);
    if matches!(command, Command::Fetch { .. } | Command::FetchCounts { .. }) {
        scenario.at = b"stores/1".to_vec();
        local::init(&mut scenario.checkout, &scenario.at, true);
        if matches!(case, "fetch-commit" | "fetch-default" | "fetch-up-to-date") {
            let source =
                if case == "fetch-commit" { Source::Branch(b"topic".as_slice().into()) } else { Source::Default };
            let remote = scenario.remote.clone().into();
            apply(
                &mut scenario,
                &Command::Fetch { workspace: skein_lib::Token::new(1), into: git::Into::Fetched, remote, source },
            );
        }
    }
    let mut spawn = spawn_of(&command);
    if !matches!(command, Command::Origin { .. }) {
        spawn.dir = scenario.at.clone().into();
    }
    match fault {
        Fault::None | Fault::MissingBranch | Fault::MissingCommit | Fault::ProtectedBranch => {}
        Fault::MissingRepository => {
            if let Command::Store { directory, .. } = &command {
                spawn.args = invocation::arguments(&Command::Store {
                    directory: directory.clone(),
                    remote: remote(b"fixture/missing").into(),
                });
            }
        }
        Fault::WrongToken => {
            let mut identity = identity();
            identity.token = Secret::new(b"wrong-token".as_slice().into());
            spawn.env = invocation::environment(b"/worker/home", Some(git::Kind::Fetch), Some(&identity));
        }
        Fault::Unreachable => {
            let mut forge = scenario.transport.forge.borrow_mut();
            domain::set_reachable(&mut forge.domain, full, false);
        }
        Fault::NoPermission => {
            let mut identity = identity();
            identity.login = b"stranger".as_slice().into();
            identity.token = Secret::new(b"fake-git-stranger-token".as_slice().into());
            spawn.env = invocation::environment(b"/worker/home", Some(git::Kind::Push), Some(&identity));
        }
    }
    let mut checked = check(&spawn).expect("case builder spawn");
    checked.message = if case == "commit-tree-two-parents" {
        b"Merge\n\nTwo parents.\n".to_vec()
    } else {
        b"Fixture\n\nOne parent.\n".to_vec()
    };
    answer(&checked, &mut scenario.checkout, &mut scenario.transport)
}
#[expect(
    clippy::too_many_lines,
    reason = "the transcript fixture selects each command and its required disk setup together"
)]
fn command_case(case: &str, scenario: &mut Scenario) -> Command {
    let identity = identity();
    scenario.transport.authenticate(Some(&(identity.login, identity.token)));
    let remote: Box<[u8]> = scenario.remote.clone().into();
    let base = commit(scenario.base);
    match case {
        "version" => Command::Version,
        "object-format" => Command::Format,
        "object-format-sha256" => {
            local::init_with_format(&mut scenario.checkout, &scenario.at, false, local::ObjectFormat::Sha256);
            Command::Format
        }
        "init" | "init-sha256" => {
            scenario.at = b"workspaces/1".to_vec();
            Command::Clone {
                directory: if case == "init" { b"specimen".as_slice() } else { b"hashed" }.into(),
                format: if case == "init" { invocation::Format::Sha1 } else { invocation::Format::Sha256 },
                bare: false,
            }
        }
        "remote-add" => {
            scenario.checkout.remove(&[scenario.at.as_slice(), b"/.git/temper-remote"].concat());
            Command::Remote { remote, format: invocation::Format::Sha1 }
        }
        "update-ref" => Command::UpdateRef { into: git::Into::Fetched, commit: base },
        "counts-present" | "counts-absent" => Command::FetchCounts { remote, workspace: skein_lib::Token::new(1) },
        "counts-update" | "counts-delete" => {
            let full = b"fixture/specimen";
            let number = scenario.transport.counts.tip(full).expect("published fixture");
            scenario
                .checkout
                .write(&[scenario.at.as_slice(), format!("/.git/objects/{number}").as_bytes()].concat(), b"");
            let update = Command::UpdateCounts { commit: commit(number) };
            if case == "counts-delete" {
                assert_eq!(apply(scenario, &update).exit, 0);
                Command::DeleteCounts
            } else {
                update
            }
        }
        "origin-matches" => Command::Origin { directory: [scenario.at.as_slice(), b"/.git"].concat().into() },
        "origin-no-repository" => Command::Origin { directory: b"workspaces/1/absent".as_slice().into() },
        "origin-no-remote" => {
            let directory = b"workspaces/1/bare";
            local::init(&mut scenario.checkout, directory, false);
            Command::Origin { directory: [directory.as_slice(), b"/.git"].concat().into() }
        }
        "checkout-index-locked" => {
            scenario.checkout.write(&[scenario.at.as_slice(), b"/.git/index.lock"].concat(), b"");
            Command::CheckOut { commit: base }
        }
        "clone"
        | "clone-empty"
        | "clone-sha256"
        | "clone-missing-repository"
        | "clone-stranger-private"
        | "clone-wrong-token"
        | "clone-refused-connection" => clone_case(case, scenario, remote),
        "fetch-branch" => Command::Fetch {
            workspace: skein_lib::Token::new(1),
            into: temper_worker_domain_checkout::git::Into::Fetched,
            remote,
            source: Source::Branch(b"topic".as_slice().into()),
        },
        "fetch-sha256-branch" => Command::Fetch {
            workspace: skein_lib::Token::new(1),
            into: temper_worker_domain_checkout::git::Into::Fetched,
            remote,
            source: Source::Branch(b"main".as_slice().into()),
        },
        "fetch-missing-branch" => Command::Fetch {
            workspace: skein_lib::Token::new(1),
            into: temper_worker_domain_checkout::git::Into::Fetched,
            remote,
            source: Source::Branch(b"missing".as_slice().into()),
        },
        "fetch-missing-commit" => Command::Fetch {
            workspace: skein_lib::Token::new(1),
            into: temper_worker_domain_checkout::git::Into::Fetched,
            remote,
            source: Source::Commit(commit(u64::MAX)),
        },
        "fetch-wrong-token" => Command::Fetch {
            workspace: skein_lib::Token::new(1),
            into: temper_worker_domain_checkout::git::Into::Fetched,
            remote,
            source: Source::Default,
        },
        "fetch-commit" => {
            apply(
                scenario,
                &Command::Fetch {
                    workspace: skein_lib::Token::new(1),
                    into: temper_worker_domain_checkout::git::Into::Fetched,
                    remote: remote.clone(),
                    source: Source::Branch(b"topic".as_slice().into()),
                },
            );
            Command::Fetch {
                workspace: skein_lib::Token::new(1),
                into: temper_worker_domain_checkout::git::Into::Fetched,
                remote,
                source: Source::Commit(base),
            }
        }
        "fetch-default" | "fetch-up-to-date" => {
            apply(
                scenario,
                &Command::Fetch {
                    workspace: skein_lib::Token::new(1),
                    into: temper_worker_domain_checkout::git::Into::Fetched,
                    remote: remote.clone(),
                    source: Source::Default,
                },
            );
            Command::Fetch {
                workspace: skein_lib::Token::new(1),
                into: temper_worker_domain_checkout::git::Into::Fetched,
                remote,
                source: Source::Default,
            }
        }
        "checkout-1" => Command::CheckOut { commit: base },
        "checkout-2" => {
            scenario.checkout.write(&[scenario.at.as_slice(), b"/untracked"].concat(), b"discard\n");
            Command::Clean
        }
        "merge-clean" => Command::Merge { theirs: commit(scenario.topic) },
        "merge-in-progress" => {
            apply(scenario, &Command::Merge { theirs: commit(scenario.topic) });
            Command::Merge { theirs: base }
        }
        "merge-up-to-date" => Command::Merge { theirs: base },
        "merge-conflict" => {
            let ours = ours(scenario);
            apply(scenario, &Command::CheckOut { commit: commit(ours) });
            Command::Merge { theirs: commit(scenario.topic) }
        }
        "merge-conflict-2" | "commit-unmerged" => {
            conflicted(scenario);
            Command::Unmerged
        }
        "commit-add" => Command::Add,
        "commit-unchanged" => Command::DiffIndex { parent: base },
        "commit-changed" => {
            stage_ours(scenario);
            Command::DiffIndex { parent: base }
        }
        "commit-write-tree" => {
            stage_ours(scenario);
            Command::WriteTree
        }
        "commit-tree-one-parent" | "commit-tree-two-parents" => {
            let tree = stage_ours(scenario);
            Command::CommitTree {
                tree,
                parent: base,
                merging: (case == "commit-tree-two-parents").then(|| commit(scenario.topic)),
            }
        }
        "create-new-branch" | "create-exists-at-commit" | "create-exists-elsewhere" => {
            if case != "create-new-branch" {
                scenario.transport.create(&remote, b"created", scenario.base).expect("fixture branch");
            }
            Command::Create {
                remote,
                branch: b"created".as_slice().into(),
                commit: if case == "create-exists-elsewhere" { commit(scenario.topic) } else { base },
            }
        }
        "create-protected" => Command::Create { remote, branch: b"blocked".as_slice().into(), commit: base },
        "push-ancestor-yes" | "push-ancestor-no" => {
            let ours = commit(ours(scenario));
            if case == "push-ancestor-yes" {
                Command::IsAncestor { expected: base, commit: ours }
            } else {
                Command::IsAncestor { expected: ours, commit: base }
            }
        }
        "push-fast-forward"
        | "push-new-branch"
        | "push-up-to-date"
        | "push-non-fast-forward"
        | "push-lease-stale"
        | "push-no-permission"
        | "push-protected" => push_case(case, scenario),
        _ => panic!("unknown captured case {case}"),
    }
}
fn push_case(case: &str, scenario: &mut Scenario) -> Command {
    let mut ours = ours(scenario);
    let remote = scenario.remote.clone();
    if matches!(case, "push-up-to-date" | "push-non-fast-forward" | "push-lease-stale") {
        scenario.transport.push(&remote, b"main", ours, None).expect("fixture push");
    }
    if case == "push-lease-stale" {
        ours = scenario.transport.commit_tree(ours, None, tree(b"ours\n"), b"Stale lease\n");
        scenario.checkout.write(&[scenario.at.as_slice(), format!("/.git/objects/{ours}").as_bytes()].concat(), b"");
    }
    Command::Push {
        remote: remote.into(),
        commit: commit(if case == "push-non-fast-forward" { scenario.base } else { ours }),
        branch: Box::from(match case {
            "push-new-branch" => b"pushed".as_slice(),
            "push-no-permission" => b"forbidden",
            _ => b"main",
        }),
        expected: (case == "push-lease-stale").then(|| commit(scenario.base)),
    }
}
/// Ignore an id's width while preserving identity equality and zero ids.
/// Real captures contain SHA-256 and abbreviated SHA-1; the fake counts SHA-1.
#[must_use]
pub fn masked(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ids = BTreeMap::new();
    let mut at = 0;
    while at < bytes.len() {
        let length = bytes[at..].iter().take_while(|b| b.is_ascii_hexdigit()).count();
        if (7..=64).contains(&length)
            && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
            && bytes.get(at + length).is_none_or(|b| !b.is_ascii_alphanumeric())
        {
            let digits = &bytes[at..at + length];
            let counted = length == 40
                && u64::from_str_radix(std::str::from_utf8(&digits[16..32]).expect("ASCII count"), 16)
                    .is_ok_and(|count| id(count).as_slice() == digits);
            let digits = if counted { &digits[..16] } else { digits };
            let number =
                u64::from_str_radix(std::str::from_utf8(digits).expect("ASCII id"), 16).expect("masked or counted id");
            if number == 0 {
                out.extend(b"<zero>");
            } else {
                let next = ids.len() + 1;
                let value = *ids.entry(number).or_insert(next);
                out.extend(format!("<id:{value}>").as_bytes());
            }
            at += length;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    out
}

fn clone_case(case: &str, scenario: &mut Scenario, remote: Box<[u8]>) -> Command {
    scenario.at = b"stores".to_vec();
    if case == "clone-sha256" {
        scenario.transport.set_object_format(&remote, local::ObjectFormat::Sha256);
    }
    let directory = match case {
        "clone-empty" => b"new-2".as_slice(),
        "clone-missing-repository" => b"new-3",
        "clone-wrong-token" => b"new-4",
        "clone-stranger-private" => b"new-5",
        "clone-refused-connection" => b"new-6",
        "clone-sha256" => b"new-7",
        _ => b"new-1",
    };
    Command::Store { directory: directory.into(), remote }
}
