//! Delivery and isolation from a run's git, against real git and a throwaway HTTP remote.
//! temper/docs/design/protocol/git.md, 3, temper/docs/design/protocol/git-operations.md, 1.7, temper/docs/design/protocol/git.md, 9; domain/worker/checkouts.md, Two git directories.
use skein_lib::{Duration, Env, Queue, Secret, Time, Token, Wall};
use skein_throwaway_forgejo::{Forgejo, Init, Settings};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::Write,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};
const LIMITS: checkout::Limits =
    checkout::Limits { conflicts: 4, path_bytes: 128, ..temper_worker_checkout_world::LIMITS };
use temper_worker_domain_checkout::{self as checkout, git};
use temper_worker_protocol_git::{Identity, invocation};
mod head;
mod io;

fn store_token(remote: &[u8]) -> Token {
    let hash = skein_lib::sha256::digest(remote);
    Token::new(u64::from_be_bytes(hash[..8].try_into().expect("eight bytes")))
}

fn delivery_spec(remote: &[u8], push: &[u8], start: checkout::Start) -> checkout::Spec {
    checkout::Spec {
        files: None,
        documents: None,
        rerun: None,
        key: b"delivery".as_slice().into(),
        repositories: Box::new([checkout::Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"specimen".as_slice().into(),
            remote: remote.into(),
            git: None,
            start,
            identity: 1,
            account: None,
            push: Some(push.into()),
            expected: None,
            delivered: None,
            pin: None,
            landing: Some(b"goal".as_slice().into()),
            save: None,
        }]),
    }
}

fn directory_bytes(directory: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(directory).expect("git directory") {
        let entry = entry.expect("git entry");
        if entry.file_type().expect("entry kind").is_dir() {
            for (path, bytes) in directory_bytes(&entry.path()) {
                files.insert(PathBuf::from(entry.file_name()).join(path), bytes);
            }
        } else {
            files.insert(PathBuf::from(entry.file_name()), fs::read(entry.path()).expect("git file"));
        }
    }
    files
}

struct World {
    root: PathBuf,
    identity: Identity,
    domain: checkout::Domain,
    hold: Option<Token>,
    git: std::cell::RefCell<io::Driver>,
    operations: Vec<git::Kind>,
}

impl World {
    fn run_git(&self, directory: &str, args: &[&str]) -> Vec<u8> {
        self.run_git_at_index(directory, args, None)
    }

    fn run_git_at_index(&self, directory: &str, args: &[&str], index: Option<&Path>) -> Vec<u8> {
        let mut command = Command::new("/usr/bin/git");
        command.current_dir(self.root.join(directory)).env_clear();
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        let kind = if args.first() == Some(&"push") { git::Kind::Push } else { git::Kind::Commit };
        for entry in
            invocation::environment(self.root.join("home").as_os_str().as_bytes(), Some(kind), Some(&self.identity))
        {
            let at = entry.iter().position(|b| *b == b'=').expect("environment entry");
            command.env(OsStr::from_bytes(&entry[..at]), OsStr::from_bytes(&entry[at + 1..]));
        }
        let output = command.args(args).output().expect("run's git ran");
        assert!(output.status.success(), "run git {args:?}: {:?}", output.stderr);
        output.stdout
    }

    fn topic_head(&self, workspace: Token, remote: &[u8]) -> git::Commit {
        let git::Done::Fetched { commit } = self.perform(git::Op::Fetch {
            at: git::Place { workspace, repository: b"specimen".as_slice().into(), git: None },
            store: store_token(remote),
            remote: remote.into(),
            want: git::Want::Branch { branch: b"topic".as_slice().into() },
            into: git::Into::Fetched,
            identity: 1,
            account: None,
        }) else {
            panic!("remote topic fetched")
        };
        commit
    }

    fn inspect(&self, directory: &str, args: &[&str]) -> String {
        let mut command = Command::new("/usr/bin/git");
        command.env_clear();
        if directory.starts_with("workspaces/") {
            command.current_dir(self.root.join(directory));
        } else {
            command.current_dir(&self.root).arg(format!("--git-dir={directory}"));
        }
        let output = command.args(args).output().expect("inspection git ran");
        assert!(output.status.success(), "inspection {args:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).expect("git ids and settings")
    }

    fn worker(&self, directory: &str, args: &[&str]) -> String {
        let work_tree = format!("--work-tree={directory}");
        let mut worker_args = vec![work_tree.as_str()];
        worker_args.extend_from_slice(args);
        self.inspect(&directory.replacen("workspaces/", "gitdirs/", 1), &worker_args)
    }

    fn pre_pr_tree(&self, directory: &str) -> String {
        let root = self.root.join(directory);
        let cache = root.join(".git/temper-pre-pr");
        fs::create_dir_all(&cache).expect("check cache");
        let index = cache.join("index");
        fs::copy(root.join(".git/index"), &index).expect("private index");
        let mut tree = String::new();
        for args in [&["add", "-A"][..], &["write-tree"][..]] {
            let output = Command::new("/usr/bin/git")
                .current_dir(&root)
                .env_clear()
                .env("GIT_INDEX_FILE", &index)
                .args(args)
                .output()
                .expect("pre-pr git");
            assert!(output.status.success(), "pre-pr step {args:?}: {:?}", output.stderr);
            tree = String::from_utf8(output.stdout).expect("tree id");
        }
        let worktree = cache.join("base");
        self.inspect(
            directory,
            &[
                "worktree",
                "add",
                "--detach",
                "--force",
                worktree.to_str().expect("fixture path"),
                "refs/temper/landing",
            ],
        );
        tree
    }

    fn prepare_view(
        &mut self,
        start: checkout::Start,
        branch: &[u8],
        remote: &[u8],
    ) -> (Token, Box<[checkout::Conflicts]>) {
        let spec = checkout::Spec {
            files: None,
            documents: None,
            rerun: None,
            key: b"view".as_slice().into(),
            repositories: Box::new([checkout::Repository {
                copy: false,
                offer: None,
                admit: false,
                prefixes: Box::new([]),
                name: b"specimen".as_slice().into(),
                remote: remote.into(),
                git: None,
                start,
                identity: 1,
                account: None,
                push: Some(branch.into()),
                pin: None,
                expected: None,
                delivered: None,
                landing: Some(b"main".as_slice().into()),
                save: None,
            }]),
        };
        let answer = self.finish(checkout::Event::Prepare { client: Token::new(1), spec });
        let checkout::Request::Prepared {
            prepared: checkout::Prepared::Ready { replayed: _, workspace, conflicts },
            ..
        } = answer
        else {
            panic!("prepared: {answer:?}")
        };
        (workspace, conflicts)
    }

    fn push_view(&mut self) -> git::Commit {
        let answer = self.finish(checkout::Event::Push {
            way: None,
            hold: self.hold.expect("held"),
            message: checkout::Message { title: b"View".as_slice().into(), body: Box::default() },
        });
        let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
            panic!("delivered: {answer:?}")
        };
        let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("landed: {landings:?}") };
        *commit
    }

    fn release(&mut self) {
        let hold = self.hold.take().expect("held");
        assert!(matches!(self.finish(checkout::Event::Release { hold }), checkout::Request::Released { .. }));
    }

    fn plant_run_configuration(&self, directory: &str, moved: &str, unrelated: &str) {
        let run = self.root.join(directory).join(".git");
        for reference in ["HEAD", "refs/temper/landing", "refs/temper/fetched"] {
            // This is the run's tampering, not a worker operation. Suppress the hooks
            // already planted by the preceding story while moving its references.
            let output = Command::new("/usr/bin/git")
                .current_dir(self.root.join(directory))
                .env_clear()
                .args(["-c", "core.hooksPath=/dev/null", "update-ref", "--no-deref", reference, moved])
                .output()
                .expect("run's git");
            assert!(output.status.success(), "move run's {reference}: {:?}", output.stderr);
        }
        fs::write(run.join("MERGE_HEAD"), format!("{unrelated}\n")).expect("plant merge parent");
        self.plant_run_drivers(directory);
    }

    fn plant_run_drivers(&self, directory: &str) {
        let run = self.root.join(directory).join(".git");
        let hooks = self.root.join("planted-hooks");
        let markers = self.root.join("planted-markers");
        fs::create_dir_all(&hooks).expect("hook directory");
        fs::create_dir_all(&markers).expect("marker directory");
        for name in [
            "clean",
            "smudge",
            "pre-commit",
            "post-checkout",
            "reference-transaction",
            "post-index-change",
            "pre-push",
            "alias",
        ] {
            let script = hooks.join(name);
            let marker = markers.join(name);
            fs::write(&script, format!("#!/bin/sh\nprintf planted > '{}'\ncat\n", marker.display()))
                .expect("planted driver");
            fs::set_permissions(script, fs::Permissions::from_mode(0o700)).expect("executable driver");
        }
        let config = run.join("config");
        fs::OpenOptions::new()
            .append(true)
            .open(config)
            .expect("run config")
            .write_all(
                format!(
                    "\n[filter \"planted\"]\nclean = {}\nsmudge = {}\n[core]\nhooksPath = {}\n[alias]\nplanted = !{}\n",
                    hooks.join("clean").display(),
                    hooks.join("smudge").display(),
                    hooks.display(),
                    hooks.join("alias").display(),
                )
                .as_bytes(),
            )
            .expect("plant configuration");
        fs::write(self.root.join(directory).join(".gitattributes"), b"* filter=planted\n").expect("attributes");
    }

    fn no_planted_program_ran(&self) {
        let markers = self.root.join("planted-markers");
        if markers.exists() {
            let programs = fs::read_dir(markers)
                .expect("markers")
                .map(|entry| entry.expect("marker").file_name())
                .collect::<Vec<_>>();
            assert!(programs.is_empty(), "run's programs ran: {programs:?}");
        }
    }

    fn delivered_files(&self, directory: &str, commit: git::Commit, parent: &str) {
        self.no_planted_program_ran();
        let delivered = String::from_utf8(invocation::hex(commit).into_vec()).expect("id");
        assert_eq!(
            self.worker(directory, &["show", "-s", "--format=%P", &delivered]).trim(),
            parent,
            "delivery has exactly the worker's parent, not the run's HEAD or MERGE_HEAD"
        );
        assert_eq!(self.worker(directory, &["rev-parse", "HEAD"]).trim(), delivered, "worker advances its HEAD");
        let delivered_paths = self.worker(directory, &["ls-tree", "-r", "--name-only", &delivered]);
        let mut work_tree_paths = Vec::new();
        for entry in fs::read_dir(self.root.join(directory)).expect("work tree") {
            let entry = entry.expect("work tree entry");
            let name = entry.file_name().into_string().expect("fixture filename");
            if name != ".git" {
                assert!(entry.file_type().expect("entry kind").is_file(), "fixture files are flat");
                work_tree_paths.push(name);
            }
        }
        work_tree_paths.sort();
        assert_eq!(delivered_paths.lines().collect::<Vec<_>>(), work_tree_paths, "exact work tree paths");
        for name in delivered_paths.lines() {
            assert_eq!(
                self.worker(directory, &["show", &format!("{delivered}:{name}")]).as_bytes(),
                fs::read(self.root.join(directory).join(name)).expect("work tree file"),
                "delivered {name}"
            );
        }
        assert_eq!(self.worker(directory, &["show", &format!("{delivered}:.gitattributes")]), "* filter=planted\n");
    }

    fn redirected_delivery(&mut self, workspace: Token, remote: &[u8]) {
        let hold = self.hold.take().expect("held");
        assert!(matches!(self.finish(checkout::Event::Release { hold }), checkout::Request::Released { .. }));
        let answer = self.finish(checkout::Event::Prepare {
            client: Token::new(1),
            spec: delivery_spec(remote, b"change", checkout::Start::Branch { branch: b"change".as_slice().into() }),
        });
        assert!(
            matches!(answer, checkout::Request::Prepared {
            prepared: checkout::Prepared::Ready { workspace: reused, .. }, ..
        } if reused == workspace),
            "prepare before redirecting the run's git: {answer:?}"
        );
        self.no_planted_program_ran();
        let directory = format!("workspaces/{}/specimen", workspace.raw());
        let parent = self.worker(&directory, &["rev-parse", "HEAD"]);
        let moved = self.worker(&directory, &["rev-parse", "HEAD^"]);
        let store = format!("stores/{}", store_token(remote).raw());
        let unrelated = self.unrelated(&store, &directory);
        self.plant_run_configuration(&directory, moved.trim(), unrelated.trim());
        let elsewhere = self.root.join("elsewhere");
        let run = self.root.join(&directory).join(".git");
        fs::rename(&run, &elsewhere).expect("move run's git outside workspace");
        // Moving the run's directory changes the base of its borrowed object path.
        fs::write(
            elsewhere.join("objects/info/alternates"),
            format!("{}/gitdirs/{}/specimen/objects\n", self.root.display(), workspace.raw()),
        )
        .expect("run's borrowed objects");
        fs::write(&run, format!("gitdir: {}\n", elsewhere.display())).expect("redirect run's git");
        let before = directory_bytes(&elsewhere);
        let landing = self.worker(&directory, &["rev-parse", "refs/temper/landing"]);
        fs::write(self.root.join(&directory).join("design0.md"), b"# Files, not the run's git\n").expect("edit");
        let answer = self.finish(checkout::Event::Push {
            way: None,
            hold: self.hold.expect("held"),
            message: checkout::Message { title: b"Redirected git".as_slice().into(), body: Box::default() },
        });
        let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
            panic!("redirected delivery: {answer:?}")
        };
        let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("delivered: {landings:?}") };
        assert_eq!(
            self.perform(git::Op::Fetch {
                store: store_token(remote),
                at: git::Place { workspace, repository: b"specimen".as_slice().into(), git: None },
                remote: remote.into(),
                want: git::Want::Branch { branch: b"change".as_slice().into() },
                into: git::Into::Fetched,
                identity: 1,
                account: None,
            }),
            git::Done::Fetched { commit: *commit },
            "forge holds the redirected delivery"
        );
        self.delivered_files(&directory, *commit, parent.trim());
        let after = directory_bytes(&elsewhere);
        assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>(), "same redirected files");
        for (path, bytes) in before {
            assert_eq!(after.get(&path), Some(&bytes), "redirected file {} is untouched", path.display());
        }
        // Fetch updates only the worker's fetched reference; its landing pin stays put.
        assert_eq!(self.worker(&directory, &["rev-parse", "refs/temper/landing"]), landing);
        assert_eq!(
            self.worker(&directory, &["rev-parse", "refs/temper/fetched"]).trim(),
            String::from_utf8(invocation::hex(*commit).into_vec()).expect("id")
        );
    }

    fn unrelated(&self, store: &str, directory: &str) -> String {
        let tree = self.inspect(directory, &["rev-parse", "HEAD^{tree}"]);
        self.inspect(
            store,
            &[
                "-c",
                "user.name=Writer",
                "-c",
                "user.email=writer@example.invalid",
                "commit-tree",
                tree.trim(),
                "-m",
                "Unrelated root",
            ],
        )
    }

    fn missing(&self, directory: &str, revision: &str) -> Vec<String> {
        self.inspect(directory, &["rev-list", "--objects", "--missing=print", revision])
            .lines()
            .filter_map(|line| line.strip_prefix('?').map(str::to_owned))
            .collect()
    }

    fn refuse_goal_plan_link(&mut self, directory: &str) {
        let goal = self.root.join(directory).join(".goal");
        fs::create_dir(&goal).expect("plan directory");
        let link = goal.join("link.md");
        std::os::unix::fs::symlink("../README.md", &link).expect("Markdown-named symlink");
        let first = self.operations.len();
        let answer = self.finish(checkout::Event::Push {
            way: None,
            hold: self.hold.expect("held"),
            message: checkout::Message { title: b"A link in the plan".as_slice().into(), body: Box::default() },
        });
        let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
            panic!("design push terminal: {answer:?}");
        };
        assert_eq!(
            landings.as_ref(),
            &[checkout::Landing::DesignCode {
                path: b".goal/link.md".as_slice().into(),
                goal_plan: Some(checkout::goal_plan::Why::Link),
            }]
        );
        assert!(!self.operations[first..].contains(&git::Kind::Push), "refused before any push");
        assert!(
            self.worker(directory, &["ls-tree", "-r", "HEAD", "--", ".goal/"]).starts_with("120000 blob "),
            "the refused commit really holds a symlink"
        );
        fs::remove_file(link).expect("repair the plan");
        fs::remove_dir(goal).expect("empty plan directory");
    }

    fn advance_goal(&self, workspace: Token, remote: &[u8]) -> git::Commit {
        let at = git::Place { workspace, repository: b"peer".as_slice().into(), git: None };
        assert_eq!(
            self.perform(git::Op::Clone { at: at.clone(), remote: remote.into(), store: store_token(remote) }),
            git::Done::Succeeded
        );
        let git::Done::Fetched { commit: parent } = self.perform(git::Op::Fetch {
            store: store_token(remote),
            at: at.clone(),
            remote: remote.into(),
            want: git::Want::Branch { branch: b"goal".as_slice().into() },
            into: git::Into::Fetched,
            identity: 1,
            account: None,
        }) else {
            panic!("goal fetched")
        };
        assert_eq!(
            self.perform(git::Op::CheckOut {
                keep_ignored: false,
                copied_index: false,
                at: at.clone(),
                commit: parent,
                clean: true,
                identity: 1,
                account: None
            }),
            git::Done::Succeeded
        );
        fs::write(self.root.join(format!("workspaces/{}/peer/code.rs", workspace.raw())), b"inherited code\n")
            .expect("peer edit");
        let git::Done::Committed { commit } = self.perform(git::Op::Commit {
            at: at.clone(),
            parent,
            merging: None,
            always: false,
            title: b"Code".as_slice().into(),
            body: Box::default(),
            identity: 1,
            snapshot: Some(git::Snapshot { remote: remote.into(), account: None, pushed: None }),
            staged: false,
        }) else {
            panic!("peer committed")
        };
        assert_eq!(
            self.perform(git::Op::Push {
                rewind: false,
                lazy_blobs: false,
                at,
                remote: remote.into(),
                commit,
                branch: b"goal".as_slice().into(),
                expected: Some(parent),
                identity: 1,
                account: None,
            }),
            git::Done::Succeeded
        );
        commit
    }

    fn perform(&self, op: git::Op) -> git::Done {
        let looked_config = if let git::Op::Look { at, .. } = &op {
            let path = self.root.join(OsStr::from_bytes(&invocation::place(at))).join(".git/config");
            Some((path.clone(), fs::read(path).expect("kept config")))
        } else {
            None
        };
        let done = self.git.borrow_mut().perform(op, self.identity.clone());
        if let Some((path, config)) = looked_config {
            assert_eq!(
                fs::read(path).expect("run config after Look"),
                config,
                "Look leaves the run's config unchanged"
            );
        }
        done
    }

    fn finish(&mut self, mut event: checkout::Event) -> checkout::Request {
        let env = Env { now: Time::ZERO, wall: Wall::from_nanos(0), limits: LIMITS };
        let mut out = Queue::uncapped();
        for _ in 0..80 {
            checkout::step(&mut self.domain, &env, event, &mut out);
            let mut pending = None;
            while let Some(request) = out.pop() {
                match request {
                    checkout::Request::Held { hold, .. } => self.hold = Some(hold),
                    checkout::Request::Io { owner, op, .. } => pending = Some((owner, op)),
                    checkout::Request::PreMergeNote { .. } => {}
                    terminal => return terminal,
                }
            }
            while self.domain.pop_fact().is_some() {}
            self.domain.reclaim();
            let (owner, op) = pending.expect("one operation outstanding");
            self.operations.push(op.kind());
            event = checkout::Event::Done { owner, done: self.perform(op) };
        }
        panic!("delivery settles")
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one Forgejo scenario shares startup for lazy fetches and both run-git tampering stories"
)]
fn a_design_delivery_reaches_its_landing_branch_through_real_git() {
    let binary = temper_test_env::value(&temper_test_env::FORGEJO).expect("pinned Forgejo");
    let forgejo = Forgejo::from_path(std::path::Path::new(&binary)).expect("Forgejo");
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "design-delivery");
    let mut settings = Settings::small();
    settings.actions = false;
    let mut instance = forgejo.start(&scratch.path().join("forge"), &settings).expect("started");
    let writer = instance.admin().clone();
    let repository = instance.create_repository(&writer, "specimen", Init::Readme).expect("repository");
    let target = format!("/api/v1/repos/{}/{}", writer.login, repository.name);
    let response = instance
        .exchange(&skein_throwaway_forgejo::Outgoing::json(
            "PATCH",
            &target,
            Some(&writer.token),
            br#"{"private":true}"#,
        ))
        .expect("private repository");
    assert_eq!(response.status, 200);
    let readme = instance
        .exchange(&skein_throwaway_forgejo::Outgoing::get(
            &format!("{target}/raw/README.md?ref=main"),
            Some(&writer.token),
        ))
        .expect("remote README");
    assert_eq!(readme.status, 200);
    let root = scratch.path().join("worker");
    fs::create_dir_all(&root).expect("worker root");
    let mut world = World {
        git: std::cell::RefCell::new(io::Driver::new(&root)),
        root,
        identity: Identity {
            token: Secret::new(writer.token.value().as_bytes().into()),
            login: writer.login.as_bytes().into(),
            name: b"Writer".as_slice().into(),
            email: b"writer@example.invalid".as_slice().into(),
        },
        domain: checkout::Domain::new(&LIMITS),
        hold: None,
        operations: Vec::new(),
    };
    let remote: Box<[u8]> = format!("{}/{}/{}.git", instance.base(), writer.login, repository.name).into_bytes().into();
    for design in [true, false] {
        let push = if design { b"goal".as_slice() } else { b"change".as_slice() };
        let spec = || {
            delivery_spec(
                &remote,
                push,
                if design {
                    checkout::Start::Base { branch: push.into() }
                } else {
                    checkout::Start::Branch { branch: b"goal".as_slice().into() }
                },
            )
        };
        let checkout::Request::Prepared { prepared: checkout::Prepared::Ready { workspace, .. }, .. } =
            world.finish(checkout::Event::Prepare { client: Token::new(1), spec: spec() })
        else {
            panic!("prepared")
        };
        let directory = format!("workspaces/{}/specimen", workspace.raw());
        let store = format!("stores/{}", store_token(&remote).raw());
        if design {
            assert_eq!(world.inspect(&directory, &["status", "--porcelain"]), "", "fresh run is clean");
            for revision in ["HEAD", "refs/temper/landing"] {
                assert_eq!(
                    world.inspect(&directory, &["rev-parse", revision]),
                    world.worker(&directory, &["rev-parse", revision])
                );
            }
            let readme_blob = world.inspect(&directory, &["rev-parse", "HEAD:README.md"]);
            assert!(
                world.missing(&store, "--all").contains(&readme_blob.trim().to_owned()),
                "store lacks README contents"
            );
            assert_eq!(world.inspect(&store, &["config", "--get", "remote.origin.promisor"]), "true\n");
            assert_eq!(
                fs::read(world.root.join(&directory).join("README.md")).expect("checked-out README"),
                readme.body
            );
            let checked_out = world.inspect(&directory, &["rev-parse", "HEAD"]);
            assert!(world.missing(&directory, checked_out.trim()).is_empty(), "checkout owns all missing contents");
        }
        let parent = world.worker(&directory, &["rev-parse", "HEAD"]);
        if !design {
            let moved = world.worker(&directory, &["rev-parse", "HEAD^"]);
            let unrelated = world.unrelated(&store, &directory);
            let references = world.worker(&directory, &["show-ref"]);
            world.plant_run_configuration(&directory, moved.trim(), unrelated.trim());
            assert_eq!(world.worker(&directory, &["rev-parse", "HEAD"]), parent, "worker's HEAD is separate");
            assert_eq!(world.worker(&directory, &["show-ref"]), references, "worker's references are separate");
            fs::remove_file(world.root.join(&directory).join("README.md")).expect("force checkout to write a blob");
            let hold = world.hold.take().expect("held");
            assert!(matches!(world.finish(checkout::Event::Release { hold }), checkout::Request::Released { .. }));
            let answer = world.finish(checkout::Event::Prepare { client: Token::new(1), spec: spec() });
            assert!(
                matches!(answer, checkout::Request::Prepared {
                prepared: checkout::Prepared::Ready { workspace: reused, .. }, ..
            } if reused == workspace),
                "same workstream prepares its existing checkout: {answer:?}"
            );
            world.no_planted_program_ran();
            assert_eq!(world.worker(&directory, &["rev-parse", "HEAD"]), parent, "prepare keeps the worker's start");
            assert_eq!(world.worker(&directory, &["show-ref"]), references, "prepare restores worker's references");
            fs::write(world.root.join(&directory).join(".gitattributes"), b"* filter=planted\n").expect("attributes");
        }
        for index in 0..=LIMITS.conflicts {
            fs::write(
                world.root.join(&directory).join(format!("design{index}.md")),
                if design { b"# Design\n" } else { b"# Change\n" },
            )
            .expect("edit");
        }
        let tree = design.then(|| world.pre_pr_tree(&directory));
        let answer = world.finish(checkout::Event::Push {
            way: None,
            hold: world.hold.expect("held"),
            message: checkout::Message { title: b"Design".as_slice().into(), body: Box::default() },
        });
        world.no_planted_program_ran();
        let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
            panic!("push terminal")
        };
        let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("delivered: {landings:?}") };
        if let Some(tree) = tree {
            assert_eq!(world.worker(&directory, &["rev-parse", "HEAD^{tree}"]), tree, "delivery commits pre-pr's tree");
            assert_eq!(
                world.inspect(&directory, &["rev-parse", "HEAD"]),
                world.worker(&directory, &["rev-parse", "HEAD"])
            );
            assert_eq!(world.inspect(&directory, &["status", "--porcelain"]), "", "delivered run is clean");
        }
        assert_eq!(
            world.perform(git::Op::Fetch {
                store: store_token(&remote),
                at: git::Place { workspace, repository: b"specimen".as_slice().into(), git: None },
                remote: remote.clone(),
                want: git::Want::Branch { branch: push.into() },
                into: git::Into::Fetched,
                identity: 1,
                account: None,
            }),
            git::Done::Fetched { commit: *commit },
            "remote branch reached the delivered commit"
        );
        if !design {
            world.delivered_files(&directory, *commit, parent.trim());
            world.redirected_delivery(workspace, &remote);
        }
        if design {
            world.refuse_goal_plan_link(&directory);
            let moved = world.advance_goal(workspace, &remote);
            fs::write(world.root.join(&directory).join("later.md"), b"# More design\n").expect("later edit");
            let answer = world.finish(checkout::Event::Push {
                way: None,
                hold: world.hold.expect("held"),
                message: checkout::Message { title: b"More design".as_slice().into(), body: Box::default() },
            });
            assert!(
                matches!(answer, checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { ref landings, .. }, .. }
                if matches!(landings.as_ref(), [checkout::Landing::DesignMerged { tip, .. }] if *tip == moved)),
                "{answer:?}"
            );
            assert_eq!(
                fs::read(world.root.join(&directory).join("code.rs")).expect("merged code"),
                b"inherited code\n"
            );
            let code_blob = world.inspect(
                &directory,
                &[
                    "rev-parse",
                    &format!("{}:code.rs", String::from_utf8(invocation::hex(moved).into_vec()).expect("id")),
                ],
            );
            assert!(
                world.missing(&store, "--all").contains(&code_blob.trim().to_owned()),
                "merge contents never enter store"
            );
        }
        let hold = world.hold.take().expect("held");
        assert!(matches!(world.finish(checkout::Event::Release { hold }), checkout::Request::Released { .. }));
    }
    world.no_planted_program_ran();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

fn view_fixture(name: &str) -> (skein_scratch::Scratch, skein_throwaway_forgejo::Instance, World, Box<[u8]>) {
    view_fixture_with(name, Init::Readme)
}

fn view_fixture_with(
    name: &str,
    init: Init,
) -> (skein_scratch::Scratch, skein_throwaway_forgejo::Instance, World, Box<[u8]>) {
    let binary = temper_test_env::value(&temper_test_env::FORGEJO).expect("pinned Forgejo");
    let forgejo = Forgejo::from_path(std::path::Path::new(&binary)).expect("Forgejo");
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), name);
    let mut settings = Settings::small();
    settings.actions = false;
    let mut instance = forgejo.start(&scratch.path().join("forge"), &settings).expect("started");
    let writer = instance.admin().clone();
    let repository = instance.create_repository(&writer, "specimen", init).expect("repository");
    let root = scratch.path().join("worker");
    fs::create_dir_all(&root).expect("worker root");
    let world = World {
        git: std::cell::RefCell::new(io::Driver::new(&root)),
        root,
        identity: Identity {
            token: Secret::new(writer.token.value().as_bytes().into()),
            login: writer.login.as_bytes().into(),
            name: b"Writer".as_slice().into(),
            email: b"writer@example.invalid".as_slice().into(),
        },
        domain: checkout::Domain::new(&LIMITS),
        hold: None,
        operations: Vec::new(),
    };
    let remote = format!("{}/{}/{}.git", instance.base(), writer.login, repository.name).into_bytes().into();
    (scratch, instance, world, remote)
}

// The SHA-1 of the deleted file's contents (one\ntwo\nthree\n) posted below.
const OLD_BLOB: &str = "4cb29ea38f70d7c61b2a3a25b02e3bdf44905402";

fn change_base_history_on_forge(instance: &skein_throwaway_forgejo::Instance) {
    let writer = instance.admin();
    let target = format!("/api/v1/repos/{}/specimen/contents", writer.login);
    let add = r#"{"branch":"main","message":"Add old file","files":[{"operation":"create","path":"old.md","content":"b25lCnR3bwp0aHJlZQo="}]}"#;
    let replace = format!(
        r#"{{"branch":"main","message":"Replace old file","files":[{{"operation":"delete","path":"old.md","sha":"{OLD_BLOB}"}},{{"operation":"create","path":"new.md","content":"c29tZXRoaW5nIGVsc2UgZW50aXJlbHkK"}}]}}"#
    );
    for body in [add, replace.as_str()] {
        let response = instance
            .exchange(&skein_throwaway_forgejo::Outgoing::json("POST", &target, Some(&writer.token), body.as_bytes()))
            .expect("commit on the forge");
        assert_eq!(response.status, 201, "{}", String::from_utf8_lossy(&response.body));
    }
}

#[test]
fn a_producer_conflict_is_visible_to_plain_git_and_pre_pr_can_stage_its_resolution() {
    let (_scratch, instance, mut world, remote) = view_fixture("producer-view");
    let mut base = None;
    for branch in [b"topic".as_slice(), b"main"] {
        if branch == b"main" {
            change_base_history_on_forge(&instance);
        }
        let (workspace, conflicts) =
            world.prepare_view(checkout::Start::Base { branch: branch.into() }, branch, &remote);
        assert!(conflicts.is_empty());
        let directory = format!("workspaces/{}/specimen", workspace.raw());
        assert_eq!(world.inspect(&directory, &["status", "--porcelain"]), "");
        fs::write(world.root.join(&directory).join("README.md"), branch).expect("opposing edit");
        base = Some(world.push_view());
        world.release();
    }
    let (workspace, conflicts) = world.prepare_view(
        checkout::Start::Merge { branch: b"topic".as_slice().into(), base: base.expect("main advanced") },
        b"topic",
        &remote,
    );
    assert_eq!(conflicts.len(), 1);
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    assert_eq!(world.inspect(&directory, &["status", "--porcelain"]), "UU README.md\nA  new.md\n");
    assert!(world.inspect(&directory, &["status"]).contains("unmerged paths"));
    for revision in ["HEAD", "MERGE_HEAD", "refs/temper/landing"] {
        assert_eq!(
            world.inspect(&directory, &["rev-parse", revision]),
            world.worker(&directory, &["rev-parse", revision])
        );
    }
    let store = format!("stores/{}", store_token(&remote).raw());
    assert!(world.missing(&store, "--all").iter().any(|blob| blob == OLD_BLOB), "old file never enters the store");
    // The README edit is the tip of main; its parent replaced the historical file.
    assert_eq!(
        world.inspect(&directory, &["diff-tree", "-r", "-z", "-M", "--name-status", "MERGE_HEAD^^", "MERGE_HEAD^"]),
        "A\0new.md\0D\0old.md\0"
    );
    fs::write(world.root.join(&directory).join("README.md"), b"resolved\n").expect("resolution");
    let tree = world.pre_pr_tree(&directory);
    let commit = world.push_view();
    assert_eq!(world.worker(&directory, &["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(world.inspect(&directory, &["rev-parse", "HEAD"]).trim().as_bytes(), invocation::hex(commit).as_ref());
    assert_eq!(world.inspect(&directory, &["status", "--porcelain"]), "");
    assert!(!world.root.join(&directory).join(".git/MERGE_HEAD").exists());
    world.release();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

fn contents(root: &std::path::Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut result = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).expect("directory snapshot") {
            let entry = entry.expect("snapshot entry");
            let path = entry.path();
            let directory = entry.file_type().expect("entry kind").is_dir();
            let bytes = if directory {
                pending.push(path.clone());
                None
            } else {
                Some(fs::read(&path).expect("snapshot bytes"))
            };
            result.insert(path.strip_prefix(root).expect("beneath snapshot").to_path_buf(), bytes);
        }
    }
    result
}

#[test]
fn a_gitdir_file_is_remade_without_touching_the_directory_it_names() {
    let (_scratch, instance, mut world, remote) = view_fixture("remade-view");
    let (workspace, _) =
        world.prepare_view(checkout::Start::Base { branch: b"main".as_slice().into() }, b"main", &remote);
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    let git = world.root.join(&directory).join(".git");
    let elsewhere = world.root.join("elsewhere");
    fs::rename(&git, &elsewhere).expect("move run metadata");
    fs::write(&git, format!("gitdir: {}\n", elsewhere.display())).expect("planted gitdir file");
    let before = contents(&elsewhere);
    let head = invocation::object(world.worker(&directory, &["rev-parse", "HEAD"]).trim().as_bytes()).expect("head");
    assert_eq!(
        world.perform(git::Op::Point {
            at: git::Place { workspace, repository: b"specimen".as_slice().into(), git: None },
            into: git::Into::Landing,
            commit: head
        }),
        git::Done::Succeeded
    );
    assert!(fs::symlink_metadata(&git).expect("remade metadata").is_dir());
    assert_eq!(world.inspect(&directory, &["rev-parse", "HEAD"]), world.worker(&directory, &["rev-parse", "HEAD"]));
    assert_eq!(contents(&elsewhere), before, "every byte and directory left alone");
    world.release();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

/// A kept one-directory checkout crosses the two-directory redeploy without
/// trusting the configuration that is now the run's (checkouts.md, Two git directories).
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one real-git scenario seeds the kept checkout, holds it and delivers its files"
)]
fn a_kept_one_directory_checkout_is_taken_on_without_running_its_filters() {
    let binary = temper_test_env::value(&temper_test_env::FORGEJO).expect("pinned Forgejo");
    let forgejo = Forgejo::from_path(std::path::Path::new(&binary)).expect("Forgejo");
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "take-on-checkout");
    let mut settings = Settings::small();
    settings.actions = false;
    let mut instance = forgejo.start(&scratch.path().join("forge"), &settings).expect("started");
    let writer = instance.admin().clone();
    let repository = instance.create_repository(&writer, "specimen", Init::Readme).expect("repository");
    let remote: Box<[u8]> = format!("{}/{}/{}.git", instance.base(), writer.login, repository.name).into_bytes().into();
    let root = scratch.path().join("worker");
    fs::create_dir_all(&root).expect("worker root");
    let mut world = World {
        git: std::cell::RefCell::new(io::Driver::new(&root)),
        root,
        identity: Identity {
            token: Secret::new(writer.token.value().as_bytes().into()),
            login: writer.login.as_bytes().into(),
            name: b"Writer".as_slice().into(),
            email: b"writer@example.invalid".as_slice().into(),
        },
        domain: checkout::Domain::new(&LIMITS),
        hold: None,
        operations: Vec::new(),
    };
    world.domain.reuse_workspaces();
    let store = store_token(&remote);
    assert_eq!(
        world.perform(git::Op::Store {
            store,
            aside: None,
            remote: remote.clone(),
            identity: 1,
            account: None,
            git: None,
        }),
        git::Done::Succeeded
    );
    let directory = "workspaces/0/specimen";
    let work_tree = world.root.join(directory);
    fs::create_dir_all(&work_tree).expect("kept work tree");
    // These commands make the checkout the one-directory way, before planting
    // the configuration. No worker command below discovers its directory here.
    for args in [vec!["init", "--quiet"], vec!["remote", "add", "origin", std::str::from_utf8(&remote).expect("URL")]] {
        let output = Command::new("/usr/bin/git")
            .current_dir(&work_tree)
            .env_clear()
            .args(["--git-dir=.git", "--work-tree=."])
            .args(args)
            .output()
            .expect("old checkout setup");
        assert!(output.status.success(), "old checkout: {:?}", output.stderr);
    }
    fs::write(
        work_tree.join(".git/objects/info/alternates"),
        format!("../../../../../stores/{}/objects\n", store.raw()),
    )
    .expect("old alternates");
    for args in [
        vec!["fetch", "--quiet", "origin", "main"],
        vec!["-c", "remote.origin.promisor=true", "checkout", "--quiet", "--detach", "FETCH_HEAD"],
    ] {
        let output = Command::new("/usr/bin/git")
            .current_dir(&work_tree)
            .env_clear()
            .args(["--git-dir=.git", "--work-tree=."])
            .args(args)
            .output()
            .expect("old checkout");
        assert!(output.status.success(), "old checkout: {:?}", output.stderr);
    }
    let original = fs::read(work_tree.join("README.md")).expect("old checkout wrote README");
    world.plant_run_drivers(directory);
    // A new worker index must cause every tracked file to be written, even
    // though the kept checkout's own index says that README is unchanged.
    fs::write(work_tree.join("README.md"), b"dirty kept README\n").expect("dirty tracked file");
    assert!(!world.root.join("gitdirs/0/specimen").exists());
    let spec = checkout::Spec {
        files: None,
        documents: None,
        rerun: None,
        key: b"kept".as_slice().into(),
        repositories: Box::new([checkout::Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"specimen".as_slice().into(),
            remote: remote.clone(),
            git: None,
            start: checkout::Start::Base { branch: b"main".as_slice().into() },
            identity: 1,
            account: None,
            push: Some(b"change".as_slice().into()),
            pin: None,
            expected: None,
            delivered: None,
            landing: Some(b"main".as_slice().into()),
            save: None,
        }]),
    };
    assert!(matches!(world.finish(checkout::Event::Prepare { client: Token::new(1), spec }),
        checkout::Request::Prepared { prepared: checkout::Prepared::Ready { workspace, .. }, .. } if workspace == Token::new(0)));
    assert!(world.operations.contains(&git::Kind::Look));
    assert!(!world.operations.contains(&git::Kind::Make));
    assert!(!world.operations.contains(&git::Kind::Clone));
    assert_eq!(fs::read(work_tree.join("README.md")).expect("fresh checkout"), original);
    world.no_planted_program_ran();
    fs::write(work_tree.join("delivered.txt"), b"work tree files\n").expect("run edit");
    // The checkout removed the untracked attributes. Keep them for the delivery
    // too, so staging files would run a planted clean driver if it read .git.
    fs::write(work_tree.join(".gitattributes"), b"* filter=planted\n").expect("delivery attributes");
    let answer = world.finish(checkout::Event::Push {
        way: None,
        hold: world.hold.expect("held"),
        message: checkout::Message { title: b"Kept checkout".as_slice().into(), body: Box::default() },
    });
    let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("push: {answer:?}")
    };
    let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("landed: {landings:?}") };
    assert_eq!(
        world.perform(git::Op::Fetch {
            at: git::Place { workspace: Token::new(0), repository: b"specimen".as_slice().into(), git: None },
            store,
            remote,
            want: git::Want::Branch { branch: b"change".as_slice().into() },
            into: git::Into::Fetched,
            identity: 1,
            account: None,
        }),
        git::Done::Fetched { commit: *commit }
    );
    let delivered = String::from_utf8(invocation::hex(*commit).into_vec()).expect("id");
    for name in ["README.md", ".gitattributes", "delivered.txt"] {
        assert_eq!(
            world.inspect(directory, &["show", &format!("{delivered}:{name}")]).as_bytes(),
            fs::read(work_tree.join(name)).expect("work tree file")
        );
    }
    world.no_planted_program_ran();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one merge story holds preparation, resolution, delivery and its index oracle together"
)]
fn a_merge_delivery_pages_past_the_bound_after_the_run_stages_two_files() {
    let binary = temper_test_env::value(&temper_test_env::FORGEJO).expect("pinned Forgejo");
    let forgejo = Forgejo::from_path(std::path::Path::new(&binary)).expect("Forgejo");
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "paged-merge");
    let mut settings = Settings::small();
    settings.actions = false;
    let mut instance = forgejo.start(&scratch.path().join("forge"), &settings).expect("started");
    let writer = instance.admin().clone();
    let repository = instance.create_repository(&writer, "specimen", Init::Empty).expect("repository");
    let remote_text = format!("{}/{}/{}.git", instance.base(), writer.login, repository.name);
    let root = scratch.path().join("worker");
    fs::create_dir_all(root.join("seed")).expect("seed directory");
    let mut world = World {
        git: std::cell::RefCell::new(io::Driver::new(&root)),
        root,
        identity: Identity {
            token: Secret::new(writer.token.value().as_bytes().into()),
            login: writer.login.as_bytes().into(),
            name: b"Worker".as_slice().into(),
            email: b"worker@example.invalid".as_slice().into(),
        },
        domain: checkout::Domain::new(&LIMITS),
        hold: None,
        operations: Vec::new(),
    };
    world.run_git("seed", &["init", "--initial-branch=main"]);
    let names: Vec<_> = (0..LIMITS.conflicts + 2).map(|n| format!("file{n}")).collect();
    let write_files = |content: &[u8]| {
        for name in &names {
            fs::write(world.root.join("seed").join(name), content).expect("seed file");
        }
    };
    write_files(b"original\n");
    world.run_git("seed", &["add", "--all"]);
    world.run_git("seed", &["commit", "-m", "Initial"]);
    world.run_git("seed", &["checkout", "-b", "topic"]);
    write_files(b"ours\n");
    world.run_git("seed", &["add", "--all"]);
    world.run_git("seed", &["commit", "-m", "Ours"]);
    let ours = invocation::object(world.run_git("seed", &["rev-parse", "HEAD"]).trim_ascii()).expect("ours");
    world.run_git("seed", &["push", &remote_text, "topic"]);
    world.run_git("seed", &["checkout", "main"]);
    write_files(b"theirs\n");
    world.run_git("seed", &["add", "--all"]);
    world.run_git("seed", &["commit", "-m", "Theirs"]);
    let base = invocation::object(world.run_git("seed", &["rev-parse", "HEAD"]).trim_ascii()).expect("base");
    world.run_git("seed", &["push", &remote_text, "main"]);
    let remote: Box<[u8]> = remote_text.as_bytes().into();
    let spec = checkout::Spec {
        files: None,
        documents: None,
        rerun: None,
        key: b"paged-merge".as_slice().into(),
        repositories: Box::new([checkout::Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"specimen".as_slice().into(),
            remote: remote.clone(),
            git: None,
            start: checkout::Start::Merge { branch: b"topic".as_slice().into(), base },
            identity: 1,
            account: None,
            push: Some(b"topic".as_slice().into()),
            pin: None,
            expected: Some(ours),
            delivered: None,
            landing: None,
            save: None,
        }]),
    };
    let prepared = world.finish(checkout::Event::Prepare { client: Token::new(1), spec });
    let checkout::Request::Prepared {
        prepared: checkout::Prepared::Ready { replayed: _, workspace, conflicts }, ..
    } = prepared
    else {
        panic!("merge prepared: {prepared:?}")
    };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].files.len(), usize::try_from(LIMITS.conflicts).expect("small bound"));
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    let git_directory = world.root.join(format!("gitdirs/{}/specimen", workspace.raw()));
    let unmerged_args = ["diff-files", "--name-only", "-z", "--diff-filter=U"];
    let unmerged = names.join("\0") + "\0";
    assert_eq!(world.worker(&directory, &unmerged_args), unmerged);
    for name in &names {
        fs::write(world.root.join(&directory).join(name), b"resolved\n").expect("settled file");
    }
    // The command stages into its own .git, not the worker's still-unmerged index.
    world.run_git(&directory, &["add", "--", &names[0], &names[1]]);
    assert_eq!(world.worker(&directory, &unmerged_args), unmerged);
    let answer = world.finish(checkout::Event::Push {
        way: None,
        hold: world.hold.expect("held"),
        message: checkout::Message { title: b"Resolve merge".as_slice().into(), body: Box::default() },
    });
    let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("push terminal")
    };
    let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("merge delivered: {landings:?}") };
    let head = String::from_utf8(invocation::hex(*commit).into_vec()).expect("commit id");
    assert_eq!(world.topic_head(workspace, &remote), *commit);
    let parents = world.inspect(&directory, &["show", "--no-patch", "--format=%P", &head]);
    assert_eq!(
        parents.split_whitespace().map(|id| invocation::object(id.as_bytes()).expect("parent")).collect::<Vec<_>>(),
        [ours, base]
    );
    for name in &names {
        assert_eq!(world.inspect(&directory, &["show", &format!("{head}:{name}")]), "resolved\n");
    }
    assert!(!git_directory.join("temper-scan").exists(), "no scan copy remains");
    let hold = world.hold.take().expect("held");
    assert!(matches!(world.finish(checkout::Event::Release { hold }), checkout::Request::Released { .. }));
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

// temper/docs/design/protocol/git-operations.md, 1.7; temper/docs/design/domain/landing-prepare.md, 1.2.
#[test]
fn delivery_cannot_drop_the_base_then_land_its_own_tree() {
    let (_scratch, instance, mut world, remote) = view_fixture_with("kept-merge", Init::Empty);
    let (b0, b1, first, topic) = seed_kept_merge(&world, &remote);
    let (workspace, conflicts) =
        world.prepare_view(checkout::Start::Merge { branch: b"topic".as_slice().into(), base: b1 }, b"topic", &remote);
    let [conflict] = conflicts.as_ref() else { panic!("shared.txt conflicts: {conflicts:?}") };
    assert_eq!(&*conflict.files, &[Box::<[u8]>::from(b"shared.txt".as_slice())]);
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    let index = world.root.join(format!("gitdirs/{}/specimen/index", workspace.raw()));
    let unmerged = fs::read(&index).expect("unmerged worker index");
    world.run_git(&directory, &["checkout", "HEAD", "--", "kept.txt"]);
    fs::write(world.root.join(&directory).join("shared.txt"), b"settled\n").expect("resolved shared.txt");
    world.run_git(&directory, &["add", "--", "shared.txt"]);
    let answer = world.finish(checkout::Event::Push {
        way: None,
        hold: world.hold.expect("held"),
        message: checkout::Message { title: b"Dropped file".as_slice().into(), body: Box::default() },
    });
    let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("delivery should explain the dropped file: {answer:?}")
    };
    let [checkout::Landing::Explained { fault: git::Fault::Refused, diagnostic }] = landings.as_ref() else {
        panic!("delivery should refuse: {landings:?}")
    };
    let base = id_string(b1);
    let ancestor = id_string(b0);
    assert_eq!(diagnostic.output(), format!(
        "delivery drops what merging {base} brings: kept.txt is as their merge base {ancestor} has it; take {base}'s side of each and deliver again"
    ).as_bytes());
    assert_eq!(world.topic_head(workspace, &remote), topic);
    assert_eq!(
        world.worker(&directory, &["rev-parse", "HEAD", "MERGE_HEAD"]),
        format!("{}\n{base}\n", id_string(topic))
    );
    assert_eq!(fs::read(&index).expect("unmerged worker index"), unmerged);
    assert!(!index.with_file_name("temper-scan").exists());

    world.run_git(&directory, &["checkout", "MERGE_HEAD", "--", "kept.txt"]);
    let head = world.push_view();
    assert_eq!(world.topic_head(workspace, &remote), head);
    assert_eq!(
        world.inspect(&directory, &["show", "-s", "--format=%P", "HEAD"]),
        format!("{} {base}\n", id_string(topic))
    );
    assert_kept_tree(&world, &directory, "settled\n");
    world.release();

    for (head, branch, shared) in [(head, b"round/kept".as_slice(), "settled\n"), (first, b"round/first", "theirs\n")] {
        squash_kept_merge(&mut world, &remote, branch, b1, head, shared);
    }
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

fn seed_kept_merge(world: &World, remote: &[u8]) -> (git::Commit, git::Commit, git::Commit, git::Commit) {
    let seed = world.root.join("seed");
    fs::create_dir_all(&seed).expect("seed directory");
    world.run_git("seed", &["init", "--initial-branch=main"]);
    let commit = |message| {
        world.run_git("seed", &["add", "--all"]);
        world.run_git("seed", &["commit", "-m", message]);
        invocation::object(world.run_git("seed", &["rev-parse", "HEAD"]).trim_ascii()).expect("seed commit")
    };
    fs::write(seed.join("kept.txt"), b"old\n").expect("kept.txt at B0");
    fs::write(seed.join("shared.txt"), b"common\n").expect("shared.txt at B0");
    let b0 = commit("B0");
    world.run_git("seed", &["checkout", "-b", "topic"]);
    fs::write(seed.join("work.txt"), b"work\n").expect("topic's work");
    let first = commit("Work before either side changes shared.txt");
    fs::write(seed.join("shared.txt"), b"ours\n").expect("topic edits shared.txt");
    let topic = commit("Topic edits shared.txt");
    world.run_git("seed", &["checkout", "main"]);
    fs::write(seed.join("kept.txt"), b"base work\n").expect("kept.txt at B1");
    fs::write(seed.join("shared.txt"), b"theirs\n").expect("shared.txt at B1");
    let b1 = commit("B1");
    world.run_git("seed", &["push", std::str::from_utf8(remote).expect("fixture remote"), "main", "topic"]);
    (b0, b1, first, topic)
}

fn squash_kept_merge(
    world: &mut World,
    remote: &[u8],
    branch: &[u8],
    base: git::Commit,
    head: git::Commit,
    shared: &str,
) {
    let start = checkout::Start::Prepare {
        request: Box::new(checkout::CandidateSpec {
            hooks: None,
            base,
            from: base,
            upstream: None,
            members: Box::new([checkout::CandidateMember {
                number: 1,
                head,
                message: b"Merge".as_slice().into(),
                squash_message: b"Squash".as_slice().into(),
                squash: true,
                head_trailers: false,
            }]),
        }),
    };
    let mut spec = delivery_spec(remote, branch, start);
    spec.repositories[0].landing = None;
    let prepared = world.finish(checkout::Event::Prepare { client: Token::new(1), spec });
    let checkout::Request::Prepared { prepared: checkout::Prepared::Candidate { workspace, outcome }, .. } = prepared
    else {
        panic!("prepared squash: {prepared:?}")
    };
    let [checkout::Combination::Combined { commit, squash: true, .. }] = outcome.members.as_ref() else {
        panic!("prepared squash: {outcome:?}")
    };
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    assert_eq!(world.push_view(), *commit);
    assert_eq!(world.inspect(&directory, &["show", "-s", "--format=%P", "HEAD"]), format!("{}\n", id_string(base)));
    assert_kept_tree(world, &directory, shared);
    world.release();
}

fn assert_kept_tree(world: &World, directory: &str, shared: &str) {
    for (path, content) in [("kept.txt", "base work\n"), ("work.txt", "work\n"), ("shared.txt", shared)] {
        assert_eq!(world.inspect(directory, &["show", &format!("HEAD:{path}")]), content, "{path}");
    }
}

// temper/docs/design/protocol/git-operations.md, 1.6 and 1.15.
const MOVED: &str = "## Section\nold text\n";
const HEAD_EDIT: &str = "## Section\nhead edit\n";
const BASE_EDIT: &str = "## Section\nbase edit\n";

struct MovedSection {
    at: git::Place,
    directory: String,
    head: git::Commit,
    theirs: git::Commit,
    ancestor: String,
    remote: Box<[u8]>,
}

fn seed_moved_section(world: &mut World, remote: Box<[u8]>, moved: &str) -> MovedSection {
    let seed = world.root.join("seed");
    fs::create_dir(&seed).expect("seed directory");
    world.run_git("seed", &["init", "--initial-branch=main"]);
    fs::write(seed.join("a.md"), format!("# A\n\n{MOVED}")).expect("original section");
    fs::write(seed.join("base-only.md"), "unchanged at the head\n").expect("unrelated file");
    world.run_git("seed", &["add", "--all"]);
    world.run_git("seed", &["commit", "-m", "Before the move"]);
    let ancestor = String::from_utf8(world.run_git("seed", &["rev-parse", "HEAD"])).expect("ancestor id");
    world.run_git("seed", &["checkout", "-b", "topic"]);
    fs::write(seed.join("a.md"), format!("# A\n\n{HEAD_EDIT}")).expect("head's edit");
    world.run_git("seed", &["commit", "-am", "Edit the section"]);
    let url = std::str::from_utf8(&remote).expect("remote URL");
    world.run_git("seed", &["push", url, "topic"]);
    world.run_git("seed", &["checkout", "main"]);
    fs::write(seed.join("a.md"), "# A\n").expect("section removed");
    fs::write(seed.join("b.md"), moved).expect("section moved");
    fs::write(seed.join("base-only.md"), "changed on the base\n").expect("base-only edit");
    world.run_git("seed", &["add", "--all"]);
    world.run_git("seed", &["commit", "-m", "Move the section"]);
    world.run_git("seed", &["push", url, "main"]);

    let (workspace, conflicts) =
        world.prepare_view(checkout::Start::Branch { branch: b"topic".as_slice().into() }, b"topic", &remote);
    assert!(conflicts.is_empty());
    let at = git::Place { workspace, repository: b"specimen".as_slice().into(), git: None };
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    let head = invocation::object(world.run_git(&directory, &["rev-parse", "HEAD"]).trim_ascii()).expect("head");
    let git::Done::Fetched { commit: theirs } = world.perform(git::Op::Fetch {
        at: at.clone(),
        store: store_token(&remote),
        remote: remote.clone(),
        want: git::Want::Branch { branch: b"main".as_slice().into() },
        into: git::Into::Fetched,
        identity: 1,
        account: None,
    }) else {
        panic!("base fetched")
    };
    MovedSection { at, directory, head, theirs, ancestor, remote }
}

fn id_string(commit: git::Commit) -> String {
    String::from_utf8(invocation::hex(commit).into_vec()).expect("object id")
}

fn move_section_in_index(world: &World, directory: &str, original: &str, moved: &str) -> git::Commit {
    // Like the hook, write objects in the view without changing its index or work tree.
    let index = world.root.join("hook-index");
    let scratch = world.root.join("hook-file");
    world.run_git_at_index(directory, &["read-tree", original], Some(&index));
    for (path, text) in [("a.md", "# A\n"), ("b.md", moved)] {
        fs::write(&scratch, text).expect("hook scratch file");
        let blob = world.inspect(directory, &["hash-object", "-w", scratch.to_str().expect("fixture path")]);
        let entry = format!("100644,{},{}", blob.trim_end(), path);
        world.run_git_at_index(directory, &["update-index", "--add", "--cacheinfo", &entry], Some(&index));
    }
    let tree = world.run_git_at_index(directory, &["write-tree"], Some(&index));
    fs::remove_file(index).expect("discard hook index");
    fs::remove_file(scratch).expect("discard hook scratch file");
    invocation::object(tree.trim_ascii()).expect("hook tree")
}

fn fetch_contents(world: &World, section: &MovedSection) {
    assert_eq!(
        world.perform(git::Op::Contents { at: section.at.clone(), theirs: section.theirs, identity: 1, account: None }),
        git::Done::Succeeded
    );
}

fn merge_supplied_trees(world: &World, section: &MovedSection) -> git::Done {
    let directory = &section.directory;
    let head = move_section_in_index(world, directory, "HEAD", HEAD_EDIT);
    let base = move_section_in_index(world, directory, section.ancestor.trim_end(), MOVED);
    let their_tree = world.run_git(directory, &["rev-parse", &format!("{}^{{tree}}", id_string(section.theirs))]);
    let trees =
        git::Trees { head, theirs: invocation::object(their_tree.trim_ascii()).expect("base branch tree"), base };
    world.perform(git::Op::Merge {
        at: section.at.clone(),
        theirs: section.theirs,
        trees: Some(trees),
        identity: 1,
        account: None,
    })
}

fn assert_real_merge_parents(world: &World, section: &MovedSection) {
    let refs = world.inspect(&section.directory, &["rev-parse", "HEAD", "MERGE_HEAD"]);
    assert_eq!(refs.lines().collect::<Vec<_>>(), [id_string(section.head), id_string(section.theirs)]);
}

#[test]
fn supplied_trees_deliver_the_edit_in_its_new_file_with_real_parents() {
    let (_scratch, instance, mut world, remote) = view_fixture_with("tree-merge", Init::Empty);
    let section = seed_moved_section(&mut world, remote, MOVED);
    let base = id_string(section.theirs);
    let root = format!("{base}^{{tree}}");
    let list = ["rev-list", "--objects", "--no-object-names", "--missing=print", root.as_str()];
    assert!(world.inspect(&section.directory, &list).lines().any(|line| line.starts_with('?')), "blob-less view");
    let view = world.root.join(&section.directory).join(".git");
    let before = directory_bytes(&view);
    fetch_contents(&world, &section);
    assert_eq!(directory_bytes(&view), before, "Contents writes no view");
    assert_eq!(world.inspect(&section.directory, &["remote"]), "", "plain git has no remote");
    for (file, text) in [("a.md", "# A\n"), ("b.md", MOVED), ("base-only.md", "changed on the base\n")] {
        assert_eq!(world.inspect(&section.directory, &["cat-file", "-p", &format!("{base}:{file}")]), text);
    }
    assert_eq!(merge_supplied_trees(&world, &section), git::Done::Merged);
    assert_real_merge_parents(&world, &section);
    assert_eq!(fs::read_to_string(world.root.join(&section.directory).join("b.md")).expect("merged file"), HEAD_EDIT);
    let delivered = world.push_view();
    assert_eq!(world.topic_head(section.at.workspace, &section.remote), delivered);
    let head = id_string(delivered);
    let parents = world.inspect(&section.directory, &["show", "--no-patch", "--format=%P", &head]);
    assert_eq!(parents.trim_end(), format!("{} {base}", id_string(section.head)));
    assert_eq!(world.inspect(&section.directory, &["show", &format!("{head}:b.md")]), HEAD_EDIT);
    world.release();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

#[test]
fn supplied_trees_leave_the_moved_path_conflicted_in_the_view() {
    let (_scratch, instance, mut world, remote) = view_fixture_with("tree-conflict", Init::Empty);
    let section = seed_moved_section(&mut world, remote, BASE_EDIT);
    fetch_contents(&world, &section);
    assert_eq!(
        merge_supplied_trees(&world, &section),
        git::Done::conflicted(Box::new([b"b.md".as_slice().into()]), false)
    );
    assert_real_merge_parents(&world, &section);
    assert_eq!(world.inspect(&section.directory, &["diff-files", "--name-only", "--diff-filter=U"]), "b.md\n");
    assert_eq!(world.inspect(&section.directory, &["show", ":1:b.md"]), MOVED);
    assert_eq!(world.inspect(&section.directory, &["show", ":2:b.md"]), HEAD_EDIT);
    assert_eq!(world.inspect(&section.directory, &["show", ":3:b.md"]), BASE_EDIT);
    world.release();
    world.git.borrow_mut().close();
    instance.stop().expect("stopped");
}

fn bare_remote_world(scratch: &Path) -> World {
    let root = scratch.join("worker");
    fs::create_dir_all(&root).expect("workspace root");
    // Only the bare-remote fixture permits file transport.
    let git = scratch.join("fixture-git");
    fs::write(&git, b"#!/bin/sh\nexec /usr/bin/git -c protocol.file.allow=always \"$@\"\n")
        .expect("fixture git program");
    fs::set_permissions(&git, fs::Permissions::from_mode(0o700)).expect("fixture program is executable");
    World {
        git: std::cell::RefCell::new(io::Driver::with_program(&root, git.as_os_str().as_bytes())),
        root,
        identity: Identity {
            token: Secret::new(Box::new([])),
            login: b"writer".as_slice().into(),
            name: b"Writer".as_slice().into(),
            email: b"writer@example.invalid".as_slice().into(),
        },
        domain: checkout::Domain::new(&LIMITS),
        hold: None,
        operations: Vec::new(),
    }
}

#[test]
fn a_settled_prepare_prefix_records_the_staged_tree_and_parents() {
    const REMOTE: &[u8] = b"./round.git";
    const BRANCH: &[u8] = b"round/settled";
    const HOOK_SECONDS: u32 = 5;
    const ATTEMPT_SECONDS: u64 = 600;
    use checkout::{Combination, Event, HookKind, PreMerge, PreMergeAnswer, PreMergeNote, Prepared, Request};
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "prepare-settlement");
    let mut world = bare_remote_world(scratch.path());
    world.run_git(".", &["init", "--bare", "--initial-branch=main", "round.git"]);
    let (_, prefix, _, head) = seed_kept_merge(&world, b"../round.git");
    let start = checkout::Start::Prepare {
        request: Box::new(checkout::CandidateSpec {
            base: prefix,
            from: prefix,
            upstream: None,
            hooks: Some(checkout::CandidateHooks {
                deadline: Time::ZERO.saturating_add(Duration::from_secs(ATTEMPT_SECONDS)),
                ceiling: HOOK_SECONDS,
            }),
            members: Box::new([checkout::CandidateMember {
                number: 1,
                head,
                message: b"Settle the topic".as_slice().into(),
                squash_message: b"Not a squash".as_slice().into(),
                squash: false,
                head_trailers: false,
            }]),
        }),
    };
    let mut spec = delivery_spec(REMOTE, BRANCH, start);
    spec.repositories[0].landing = None;
    let check = world.finish(Event::Prepare { client: Token::new(1), spec });
    let Request::PreMerge { hold, op: PreMerge::Check { kind: HookKind::PreMerge, .. }, .. } = check else {
        panic!("pre-merge from the member's head: {check:?}")
    };
    let check = world.finish(Event::PreMerge { hold, answer: PreMergeAnswer::Absent });
    let Request::PreMerge { op: PreMerge::Check { kind: HookKind::Merge, conflicted: false, .. }, .. } = check else {
        panic!("merge in progress: {check:?}")
    };
    let run = world.finish(Event::PreMerge { hold, answer: PreMergeAnswer::Found { seconds: Some(HOOK_SECONDS) } });
    let Request::PreMerge { op: PreMerge::Run { at, head: asked_head, base: asked_base, .. }, .. } = run else {
        panic!("run merge hook: {run:?}")
    };
    let directory = format!("workspaces/{}/specimen", at.workspace.raw());
    assert_eq!((asked_head, asked_base), (head, prefix));
    assert_eq!(
        world.inspect(&directory, &["rev-parse", "HEAD", "MERGE_HEAD"]),
        format!("{}\n{}\n", id_string(head), id_string(prefix))
    );
    let work = world.root.join(&directory);
    fs::write(work.join("shared.txt"), b"settled\n").expect("hook's edited file");
    world.run_git(&directory, &["add", "--", "shared.txt"]);
    fs::write(work.join("shared.txt"), b"<<<<<<< unstaged\n").expect("unstaged edit after resolving");
    fs::write(work.join("unstaged.txt"), b"not part of the resolution\n").expect("unstaged new file");
    let prepared = world.finish(Event::PreMerge {
        hold,
        answer: PreMergeAnswer::MergeRan {
            left: None,
            note: PreMergeNote::Said { text: Box::new([]), stderr: Box::new([]) },
        },
    });
    let Request::Prepared { prepared: Prepared::Candidate { outcome, .. }, .. } = prepared else {
        panic!("prepared settlement: {prepared:?}")
    };
    let [Combination::Combined { commit, squash: false, settled: Some(conflict), .. }] = outcome.members.as_ref()
    else {
        panic!("prepared settlement: {outcome:?}")
    };
    assert_eq!(conflict.count, 1);
    assert_eq!(world.push_view(), *commit);
    assert_eq!(
        world.inspect(&directory, &["show", "-s", "--format=%P%n%s", "HEAD"]),
        format!("{} {}\nSettle the topic\n", id_string(prefix), id_string(head))
    );
    assert_kept_tree(&world, &directory, "settled\n");
    assert_eq!(world.inspect(&directory, &["ls-tree", "--name-only", "HEAD", "unstaged.txt"]), "");
    world.release();
    world.git.borrow_mut().close();
}

#[test]
#[expect(clippy::too_many_lines, reason = "the real save and restore use one bare repository fixture")]
fn documents_save_to_a_bare_remotes_full_ref_and_restore_an_ancestor() {
    use checkout::documents::Saved;
    const REF: &str = "refs/temper/temper/1/d2";
    // Worker git runs at the fixture's root. Keep the remote within the
    // checkout name limit regardless of the path to the scratch directory.
    const REMOTE: &str = "./documents.git";
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "documents-delivery");
    let mut world = bare_remote_world(scratch.path());
    world.run_git(".", &["init", "--bare", REMOTE]);
    let spec = |start| checkout::Spec {
        files: None,
        key: b"documents".as_slice().into(),
        rerun: None,
        repositories: Box::new([]),
        documents: Some(Box::new(checkout::documents::Item {
            destination: None,
            name: b"documents-2".as_slice().into(),
            remote: REMOTE.as_bytes().into(),
            git: None,
            identity: 1,
            account: None,
            reference: REF.as_bytes().into(),
            start,
            writable: true,
            task: 2,
            run: 3,
        })),
    };
    let client = Token::new(27);
    let answer = world.finish(checkout::Event::Prepare { client, spec: spec(None) });
    let checkout::Request::Prepared { prepared: checkout::Prepared::Ready { workspace, .. }, .. } = answer else {
        panic!("empty documents: {answer:?}")
    };
    let directory = world.root.join(format!("workspaces/{}/documents-2", workspace.raw()));
    assert!(directory.is_dir() && !directory.join(".git").exists());
    let first = b"plan\0first\r\n";
    let mut prior = None;
    let mut start = None;
    for (index, bytes) in [first.as_slice(), b"second".as_slice()].into_iter().enumerate() {
        fs::write(directory.join("plan.md"), bytes).expect("edit plain documents");
        let hold = world.hold.expect("held documents");
        let event = if index == 0 {
            checkout::Event::Push {
                hold,
                message: checkout::Message { title: b"Delivery".as_slice().into(), body: Box::new([]) },
                way: None,
            }
        } else {
            checkout::Event::Save {
                hold,
                message: checkout::Message { title: b"Save".as_slice().into(), body: Box::new([]) },
            }
        };
        let answer = world.finish(event);
        let checkout::Request::AdmitPush {
            branch,
            expected,
            commit,
            admission: checkout::Admission::Documents { .. },
            ..
        } = answer
        else {
            panic!("admit a documents push: {answer:?}")
        };
        assert_eq!(&*branch, REF.as_bytes());
        assert_eq!(expected, prior);
        let told = world.finish(checkout::Event::PushAdmission { hold, answer: Ok(checkout::Admitted::Push) });
        assert!(
            matches!(told, checkout::Request::TellDocuments { outcome, .. } if *outcome == (checkout::Landing::Landed { commit }))
        );
        let answer = world.finish(checkout::Event::DocumentsTold { hold, answer: Ok(()) });
        let outcome = match answer {
            checkout::Request::Pushed { outcome, .. } | checkout::Request::Saved { outcome, .. } => outcome,
            other => panic!("write terminal: {other:?}"),
        };
        assert!(
            matches!(outcome, checkout::Outcome::Pushed { documents: Some(documents), .. } if *documents == Saved::Landing(Box::new(checkout::Landing::Landed { commit })))
        );
        assert_eq!(world.run_git(REMOTE, &["show", &format!("{REF}:plan.md")]), bytes);
        let subject = if index == 0 { "delivered" } else { "ended" };
        assert_eq!(
            world.run_git(REMOTE, &["log", "-1", "--format=%s", REF]),
            format!("Documents of task 2, saved by run 3 as it {subject}\n").as_bytes()
        );
        let mut parent = if let Some(commit) = prior { invocation::hex(commit).into_vec() } else { Vec::new() };
        parent.push(b'\n');
        assert_eq!(world.run_git(REMOTE, &["log", "-1", "--format=%P", REF]), parent);
        if index == 0 {
            start = Some(commit);
        }
        prior = Some(commit);
    }
    world.release();
    let answer = world.finish(checkout::Event::Prepare { client, spec: spec(start) });
    let checkout::Request::Prepared { prepared: checkout::Prepared::Ready { workspace, .. }, .. } = answer else {
        panic!("reachable older documents: {answer:?}")
    };
    assert_eq!(
        fs::read(world.root.join(format!("workspaces/{}/documents-2/plan.md", workspace.raw())))
            .expect("fetched by the full ref"),
        first
    );
    world.release();
    world.git.borrow_mut().close();
}
