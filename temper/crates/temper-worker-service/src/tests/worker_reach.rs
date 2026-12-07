use super::fixtures::{self, NOW, WorkerStand};
use crate::worker_alone::{Note, SpawnReach};

fn start(stand: &mut WorkerStand) {
    for _ in 0_u16..1000 {
        if !stand.turn() {
            assert!(stand.worker.git_ready());
            return;
        }
    }
    panic!("the worker's startup files settle");
}

fn reach_note(stand: &mut WorkerStand) -> Note {
    let mut reach = None;
    while let Some(note) = stand.worker.notes().pop() {
        if let Note::AgentReach { .. } = note {
            assert!(reach.replace(note).is_none(), "one journal line per run agent spawn");
        }
    }
    reach.expect("the run agent spawn is noted")
}

fn unconfined_spawn(stand: &mut WorkerStand) {
    start(stand);
    stand.worker.dump_llm(b"/diagnostics");
    stand.worker.link(NOW, fixtures::chat_assignment());
    let (_, spawn) = fixtures::run_agent_spawn(stand);
    assert_eq!(spawn.program.as_ref(), fixtures::PINNED_TEMPER);
    assert_eq!(spawn.dir.as_ref(), b".");
    assert_eq!(spawn.env.as_ref(), [Box::from(b"TEMPER_INTERNAL_DUMP_LLM=/diagnostics".as_slice())]);
    assert!(spawn.reach.is_none());
    for path in stand.below.tree.keys() {
        assert!(path != b"scratch" && !path.starts_with(b"scratch/"));
    }
}

#[test]
fn unconfined_keeps_the_old_spawn_and_names_the_switch() {
    let mut stand = fixtures::reach_stand(false);
    unconfined_spawn(&mut stand);
    assert_eq!(reach_note(&mut stand), Note::AgentReach { run: 7, attempt: 2, reach: SpawnReach::Unconfined });
}

#[cfg(target_os = "macos")]
#[test]
fn macos_keeps_the_old_spawn_and_names_its_absent_confinement() {
    let mut stand = fixtures::reach_stand(true);
    unconfined_spawn(&mut stand);
    assert_eq!(reach_note(&mut stand), Note::AgentReach { run: 7, attempt: 2, reach: SpawnReach::MacOs });
}

#[cfg(not(target_os = "macos"))]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the focused worker world inspects the fake filesystem and compares sets of emitted rules"
)]
mod confined {
    use super::{NOW, Note, SpawnReach, WorkerStand, fixtures, reach_note, start};
    use skein_io::{
        self as io,
        kernel::{Fd, Reach, Rights, Rule, Spawn},
    };
    use skein_lib::{Queue, Token, Wall};
    use temper_worker_domain::{self as root, checkout::git, wire};
    use temper_worker_protocol_git_world::io::Node;

    const WORKER: Fd = Fd::new(9);
    const MACHINE: Fd = Fd::new(10);
    const PROGRAMS: Fd = Fd::new(11);
    const EXTERNAL: Fd = Fd::new(12);
    const EXTERNAL_PARENT: &[u8] = b"/tmp/run-files";
    const EXTERNAL_LAYOUT: &[u8] = b"/tmp/run-files/worker-files";

    fn external_stand() -> WorkerStand {
        let scratch = crate::ScratchReach { root: EXTERNAL, path: EXTERNAL_LAYOUT.into() };
        let mut stand = fixtures::reach_stand_with_scratch(EXTERNAL_PARENT, scratch);
        for path in [EXTERNAL_PARENT.to_vec(), EXTERNAL_LAYOUT.to_vec(), external_path(b"trash")] {
            stand.below.tree.insert(path, Node::Directory);
        }
        stand.below.adopt_directory(EXTERNAL, EXTERNAL_LAYOUT);
        stand
    }

    fn external_path(relative: &[u8]) -> Vec<u8> {
        [EXTERNAL_LAYOUT, b"/", relative].concat()
    }

    fn rule(root: Fd, path: impl AsRef<[u8]>, rights: Rights) -> Rule {
        Rule { root, path: path.as_ref().into(), rights }
    }

    fn common_rules(spawn: &Spawn) -> Vec<Rule> {
        rules_with_scratch(rule(WORKER, &spawn.dir, Rights::FULL))
    }

    fn rules_with_scratch(scratch: Rule) -> Vec<Rule> {
        vec![
            rule(MACHINE, "usr", Rights::READ_EXECUTE),
            rule(MACHINE, "etc/ssl", Rights::READ_EXECUTE),
            rule(MACHINE, "toolchains/rust", Rights::READ_EXECUTE),
            rule(MACHINE, "var/cache/registry", Rights::READ_EXECUTE),
            rule(MACHINE, "var/cache/sccache", Rights::FULL),
            rule(MACHINE, "dev/null", Rights::READ_WRITE_FILE),
            rule(MACHINE, "dev/zero", Rights::READ_WRITE_FILE),
            rule(MACHINE, "dev/full", Rights::READ_WRITE_FILE),
            rule(MACHINE, "dev/random", Rights::READ_WRITE_FILE),
            rule(MACHINE, "dev/urandom", Rights::READ_WRITE_FILE),
            rule(MACHINE, "proc", Rights::READ),
            rule(WORKER, "agent/temper", Rights::READ_EXECUTE),
            rule(WORKER, "agent/agent.json", Rights::READ),
            scratch,
        ]
    }

    fn assert_rules(spawn: &Spawn, expected: &[Rule]) {
        let reach = spawn.reach.as_ref().expect("confined run");
        assert_eq!(reach.abi, Reach::ABI);
        assert_eq!(reach.rules.len(), expected.len(), "no broad or foreign grants: {:?}", reach.rules);
        for rule in expected {
            assert!(reach.rules.contains(rule), "absent grant: {rule:?}");
        }
    }

    fn workspace() -> wire::Workspace {
        let mut items = fixtures::one_repository();
        let [writable]: [wire::Repository; 1] = items.repositories.into_vec().try_into().unwrap();
        let readonly = wire::Repository {
            tag: 4,
            name: b"reference".as_slice().into(),
            remote: b"https://forge.example/acme/reference.git".as_slice().into(),
            save: None,
            start: wire::Start::Base { branch: b"main".as_slice().into() },
            access: wire::Access::ReadOnly,
            ..fixtures::one_repository().repositories.into_vec().pop().unwrap()
        };
        items.repositories = Box::new([writable, readonly]);
        items.documents = Some(wire::DocumentsItem {
            tag: 5,
            name: b"docs".as_slice().into(),
            remote: b"https://forge.example/acme/docs.git".as_slice().into(),
            git: None,
            identity: 1,
            account: None,
            reference: b"refs/temper/docs".as_slice().into(),
            start: None,
            writable: true,
            destination: None,
        });
        items
    }

    fn make_workspace(stand: &mut WorkerStand, owner: Token, op: git::Op) -> git::Done {
        stand.route_git(owner, op);
        for _ in 0_u8..64 {
            stand.drain();
            if let Some(root::Event::Done { owner: ended, done }) = stand.worker.events.pop() {
                assert_eq!(ended, owner);
                return done;
            }
            assert!(stand.input(), "the workspace's file operations reach their terminal");
        }
        panic!("the workspace's make settles");
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "the fixture rejects operations outside prepare")]
    fn prepare_workspace(stand: &mut WorkerStand) -> (Token, [Token; 2]) {
        use git::{Commit, Done, Op};
        use jig_domain_host::LinkDown;
        let jig_protocol_worker_link::Request::Down { down: LinkDown::Assign { assignment }, .. } =
            fixtures::repository_assignment()
        else {
            panic!("workspace assignment")
        };
        let mut out = Queue::uncapped();
        let mut starts = Vec::new();
        root::step(
            &mut stand.worker.root,
            &stand.worker.env,
            root::Event::Assign { assignment, items: Ok(workspace()) },
            &mut out,
        );
        while let Some(request) = out.pop() {
            if let root::Request::Io { owner, op, .. } = request {
                let done = match op {
                    Op::Look { .. } => Done::Looked { holds: false },
                    Op::Fetch { .. } => Done::Fetched { commit: Commit::new([1; 32]) },
                    Op::Clone { at, store, .. } => {
                        starts.push((at, store));
                        Done::Succeeded
                    }
                    Op::ChatFiles { .. } => unreachable!("this fixture has no chat files"),
                    Op::Documents { .. } => Done::DocumentFiles { files: Box::new([]) },
                    make @ Op::Make { .. } => make_workspace(stand, owner, make),
                    Op::Reds { .. }
                    | Op::Create { .. }
                    | Op::Counts { .. }
                    | Op::Point { .. }
                    | Op::Pack { .. }
                    | Op::Store { .. }
                    | Op::CheckOut { .. } => Done::Succeeded,
                    other => panic!("unexpected prepare operation: {other:?}"),
                };
                root::step(&mut stand.worker.root, &stand.worker.env, root::Event::Done { owner, done }, &mut out);
            } else if let root::Request::Decode { agent, run, start } = request {
                let event = crate::worker_route::decoded(agent, run, *start, &fixtures::worker_agent());
                root::step(&mut stand.worker.root, &stand.worker.env, event, &mut out);
            } else {
                stand.worker.route(request);
            }
        }
        let [(app, app_store), (reference, reference_store)] = starts.as_slice() else {
            panic!("both cloned: {starts:?}")
        };
        assert_eq!(app.repository.as_ref(), b"app");
        assert_eq!(reference.repository.as_ref(), b"reference");
        assert_eq!(app.workspace, reference.workspace);
        assert_ne!(app_store, reference_store);
        (app.workspace, [*app_store, *reference_store])
    }

    #[test]
    fn a_failed_fence_refuses_only_workspace_or_program_assignments_before_prepare() {
        use jig_domain_host::{Ending, Invalid, LinkDown, Refusal, StartCause};
        use jig_domain_link::{Form, Grant, SourceName};
        use skein_io::kernel::Unenforced;
        let expected = format!(
            "this worker cannot confine its runs: Landlock is absent (ENOSYS); run Linux 6.12 or later built with Landlock and let the container's seccomp profile admit Landlock calls; fix that, or set reach.unconfined = true in its {} and remove any command-line opt-in",
            temper_config_shell::FILE
        );
        let expected = expected.as_bytes();
        for (row, confined, failure, workspace, source, refused) in [
            ("workspace", true, true, true, false, true),
            ("program source", true, true, false, true, true),
            ("neither", true, true, false, false, false),
            ("checked", true, false, true, false, false),
            ("unconfined", false, false, true, false, false),
        ] {
            let mut stand = fixtures::reach_stand(confined);
            if failure {
                stand.worker.restrict_failed(Unenforced::Absent, temper_config_shell::FILE);
                stand.require_reach = false;
            }
            start(&mut stand);
            let record = if workspace { fixtures::repository_assignment() } else { fixtures::chat_assignment() };
            let jig_protocol_worker_link::Request::Down { down: LinkDown::Assign { mut assignment }, parts } = record
            else {
                panic!("run assignment");
            };
            if source {
                assignment.assignment.grants = Box::new([Grant {
                    form: Form::Program(SourceName::new(b"alice").unwrap()),
                    account: 1,
                    generation: 1,
                    valid: skein_lib::Duration::from_secs(30),
                }]);
            }
            if !workspace && !refused {
                stand.worker.link(
                    NOW,
                    jig_protocol_worker_link::Request::Down { down: LinkDown::Assign { assignment }, parts },
                );
                let (_, spawn) = fixtures::run_agent_spawn(&mut stand);
                assert!(spawn.reach.is_none(), "a plain chat runs without the unavailable fence");
                assert_eq!(
                    reach_note(&mut stand),
                    Note::AgentReach { run: 7, attempt: 2, reach: SpawnReach::FenceUnavailable }
                );
                continue;
            }
            let worker = &mut stand.worker;
            let items = if workspace {
                fixtures::one_repository()
            } else {
                wire::Workspace {
                    files: None,
                    repositories: Box::new([]),
                    documents: None,
                    hook_timeout_max_seconds: 3600,
                    rerun: None,
                }
            };
            let mut out = Queue::uncapped();
            root::step(&mut worker.root, &worker.env, root::Event::Assign { assignment, items: Ok(items) }, &mut out);
            if refused {
                let note = out.pop().expect("refusal has a journal line");
                let root::Request::FenceRefused { run, attempt, why } = &note else {
                    panic!("{row}: {note:?}");
                };
                assert_eq!((run.raw(), attempt.raw(), why.as_ref()), (7, 2, expected), "{row}");
                worker.notes().clear();
                worker.route(note);
                assert_eq!(worker.notes().pop(), Some(Note::FenceRefused { run: 7, attempt: 2, why: expected.into() }));
                let Some(root::Request::Answer { answer, preparation: None, .. }) = out.pop() else {
                    panic!("{row}: invalid start answer");
                };
                let bound = usize::try_from(worker.env.limits.host.detail_bytes).unwrap().min(expected.len());
                assert_eq!(
                    answer.ending,
                    Ending::Refused(Refusal::Invalid(Invalid::Start {
                        cause: StartCause::Other,
                        why: expected[..bound].into(),
                    })),
                    "{row}"
                );
                assert!(out.is_empty(), "{row}: no prepare or spawn");
                assert_eq!(worker.root.host().hosted(), 0, "{row}: no slot taken");
            } else {
                let mut prepares = false;
                for request in &out {
                    if let root::Request::Io { .. } = request {
                        prepares = true;
                    }
                }
                assert!(prepares, "{row}: workspace preparation proceeds");
            }
        }
    }

    #[test]
    fn reach_grants_the_prepared_workspace_borrowed_objects_and_private_caches() {
        let mut stand = fixtures::reach_stand(true);
        start(&mut stand);
        let (token, [app_store, reference_store]) = prepare_workspace(&mut stand);
        let (_, spawn) = fixtures::run_agent_spawn(&mut stand);
        let token = token.raw();
        let mut expected = common_rules(&spawn);
        expected.extend([
            rule(WORKER, format!("workspaces/{token}/app"), Rights::FULL),
            rule(WORKER, format!("workspaces/{token}/reference"), Rights::READ_EXECUTE),
            rule(WORKER, format!("workspaces/{token}/docs"), Rights::FULL),
            rule(WORKER, format!("gitdirs/{token}/app/objects"), Rights::READ),
            rule(WORKER, format!("gitdirs/{token}/reference/objects"), Rights::READ),
            rule(WORKER, format!("stores/{}/objects", app_store.raw()), Rights::READ),
            rule(WORKER, format!("stores/{}/objects", reference_store.raw()), Rights::READ),
            rule(WORKER, format!("caches/{token}/cargo"), Rights::FULL),
            rule(WORKER, format!("caches/{token}/npm"), Rights::FULL),
        ]);
        assert_rules(&spawn, &expected);
        for (variable, name) in
            [("CARGO_TARGET_DIR", "cargo"), ("CARGO_BUILD_BUILD_DIR", "cargo"), ("npm_config_cache", "npm")]
        {
            let binding = format!("{variable}=/worker/caches/{token}/{name}").into_bytes().into_boxed_slice();
            assert!(spawn.env.contains(&binding), "missing absolute workstream cache binding: {binding:?}");
        }
        let Note::AgentReach { reach: SpawnReach::Confined { paths, shared }, .. } = reach_note(&mut stand) else {
            panic!("the workspace spawn has a reach note");
        };
        assert_eq!(shared.len(), 1, "the workstream caches are not shared");
        for name in ["cargo", "npm"] {
            let path = format!("caches/{token}/{name}");
            assert!(paths.iter().any(|grant| grant.path.as_ref() == path.as_bytes() && grant.rights == Rights::FULL));
            let Some(Node::Directory) = stand.below.tree.get(path.as_bytes()) else {
                panic!("the worker passes the configured cache name to make: {path}");
            };
            let nested = format!("{path}/");
            assert!(!stand.below.tree.keys().any(|entry| entry.starts_with(nested.as_bytes())), "a new cache is empty");
        }
    }

    fn program_path(spawn: &Spawn) -> Vec<u8> {
        [spawn.dir.strip_suffix(b"scratch").expect("scratch cwd"), b"program"].concat()
    }

    #[test]
    fn a_program_source_grants_only_its_directory_executable_and_run_files() {
        use jig_domain_host::LinkDown;
        use jig_domain_link::{Form, Grant, SourceName};
        let mut stand = fixtures::reach_stand(true);
        start(&mut stand);
        let jig_protocol_worker_link::Request::Down { down: LinkDown::Assign { mut assignment }, parts } =
            fixtures::chat_assignment()
        else {
            panic!("run assignment")
        };
        assignment.assignment.grants = Box::new([Grant {
            form: Form::Program(SourceName::new(b"alice").unwrap()),
            account: 1,
            generation: 1,
            valid: skein_lib::Duration::from_secs(30),
        }]);
        stand
            .worker
            .link(NOW, jig_protocol_worker_link::Request::Down { down: LinkDown::Assign { assignment }, parts });
        let (_, spawn) = fixtures::run_agent_spawn(&mut stand);
        let program = program_path(&spawn);
        let mut expected = common_rules(&spawn);
        expected.extend([
            rule(PROGRAMS, "alice", Rights::FULL_BUT_EXECUTE),
            rule(MACHINE, "opt/bin/claude", Rights::READ_EXECUTE),
            rule(WORKER, &program, Rights::FULL_BUT_EXECUTE),
        ]);
        assert_rules(&spawn, &expected);
        let Some(Node::Directory) = stand.below.tree.get(&program) else { panic!("the directory exists") };
        assert!(spawn.env.contains(&[b"SMITH_PROGRAM_FILES=/worker/", program.as_slice()].concat().into_boxed_slice()));
    }

    #[test]
    fn confined_spawn_names_the_runs_scratch_and_tools_in_its_environment() {
        let mut stand = fixtures::reach_stand(true);
        start(&mut stand);
        stand.worker.dump_llm(b"/diagnostics");
        stand.worker.link(NOW, fixtures::chat_assignment());
        let (_, spawn) = fixtures::run_agent_spawn(&mut stand);
        assert_rules(&spawn, &common_rules(&spawn));
        let mut observed: Vec<_> = spawn.env.iter().map(AsRef::as_ref).collect();
        let home = [b"HOME=/worker/", spawn.dir.as_ref()].concat();
        let tmp = [b"TMPDIR=/worker/", spawn.dir.as_ref()].concat();
        let mut expected = [
            b"TEMPER_INTERNAL_DUMP_LLM=/diagnostics".as_slice(),
            home.as_slice(),
            tmp.as_slice(),
            b"RUSTUP_HOME=/toolchains/rust",
            b"CARGO_HOME=/var/cache/registry",
            b"SCCACHE_DIR=/var/cache/sccache",
            b"SMITH_REACH=1",
        ];
        observed.sort_unstable();
        expected.sort_unstable();
        assert_eq!(observed, expected, "existing entries survive; workstream cache and program files are absent");
    }

    #[test]
    fn one_reach_note_names_the_run_paths_and_shared_caches() {
        let mut stand = fixtures::reach_stand(true);
        start(&mut stand);
        stand.worker.link(NOW, fixtures::chat_assignment());
        let (_, spawn) = fixtures::run_agent_spawn(&mut stand);
        let Note::AgentReach { run: 7, attempt: 2, reach: SpawnReach::Confined { paths, shared } } =
            reach_note(&mut stand)
        else {
            panic!("the reach note names the hosted attempt")
        };
        let expected = common_rules(&spawn);
        assert_eq!(paths.len(), expected.len());
        for (path, rule) in paths.iter().zip(expected) {
            let prefix = if rule.root == MACHINE { b"/".as_slice() } else { b"" };
            assert_eq!(path.path.as_ref(), [prefix, rule.path.as_ref()].concat());
            assert_eq!(path.rights, rule.rights);
        }
        assert_eq!(
            shared.as_ref(),
            [crate::worker_alone::SharedCache {
                name: b"sccache".as_slice().into(),
                path: b"/var/cache/sccache".as_slice().into(),
            }]
        );
    }

    fn scratch_chat(stand: &mut WorkerStand) -> (Token, Spawn) {
        start(stand);
        stand.worker.link(NOW, fixtures::chat_assignment());
        fixtures::run_agent_spawn(stand)
    }

    fn external_chat() -> (WorkerStand, Token, Spawn, Vec<u8>) {
        let mut stand = external_stand();
        let (owner, spawn) = scratch_chat(&mut stand);
        let home = external_path(&spawn.dir);
        (stand, owner, spawn, home)
    }

    fn run_directory(home: &[u8]) -> &[u8] {
        home.strip_suffix(b"/scratch").expect("scratch is in the run directory")
    }

    fn exit_agent(stand: &mut WorkerStand, owner: Token, spawn: Spawn) {
        use fixtures::worker_peers::AgentPeer;
        let agent = stand.worker.process_owner(owner).unwrap();
        stand.worker.io().push(io::Request::Spawn { owner, spawn });
        let _peer = AgentPeer::launch(&mut stand.worker, &fixtures::worker_agent(), agent, true);
        stand.worker.up(NOW, io::Event::Exited { owner, exit: io::kernel::Exit::Code(1) });
        stand.worker.iterate(NOW, Wall::EPOCH);
    }

    fn reap_agent(stand: &mut WorkerStand, owner: Token) {
        use fixtures::worker_peers::{AGENT_ERROR, AGENT_INPUT, AGENT_OUTPUT};
        for owner in [AGENT_INPUT, AGENT_OUTPUT, AGENT_ERROR, owner] {
            stand.worker.up(NOW, io::Event::Closed { owner });
        }
        while stand.worker.io().pop().is_some() {} // The fake served every pipe terminal above.
    }

    fn settle_reap(stand: &mut WorkerStand, moved: Option<(&[u8], &[u8])>) {
        let mut set_aside = moved.is_none();
        for _ in 0_u16..1000 {
            if !stand.turn() {
                assert!(stand.worker.agents_ended());
                assert!(set_aside, "the nested file moved to trash on the same filesystem");
                return;
            }
            if let Some((trash, name)) = moved {
                set_aside |= stand.below.tree.keys().any(|path| path.starts_with(trash) && path.ends_with(name));
            }
        }
        panic!("retirement and sweep settle");
    }

    #[test]
    fn scratch_lives_through_the_agent_exit_then_is_swept_on_reap() {
        let mut stand = fixtures::reach_stand(true);
        let (owner, spawn) = scratch_chat(&mut stand);
        assert!(spawn.dir.starts_with(b"scratch/run-") && spawn.dir.ends_with(b"/scratch"), "{:?}", spawn.dir);
        let private = run_directory(&spawn.dir).to_vec();
        let Some(Node::Directory) = stand.below.tree.get(spawn.dir.as_ref()) else { panic!("the directory exists") };
        let nested = [spawn.dir.as_ref(), b"/file"].concat();
        stand.below.tree.insert(nested.clone(), Node::File(Box::new([1])));
        exit_agent(&mut stand, owner, spawn);
        assert!(stand.worker.submitted().is_empty(), "exit is not the reap proof");
        assert!(stand.below.tree.contains_key(&private));
        reap_agent(&mut stand, owner);
        settle_reap(&mut stand, None);
        assert!(!stand.below.tree.contains_key(&private));
        assert!(!stand.below.tree.contains_key(&nested));
        assert!(stand.below.tree.keys().all(|path| !path.starts_with(b"trash/scratch-")));
    }

    fn fail_spawn(stand: &mut WorkerStand, owner: Token) {
        stand.worker.up(NOW, io::Event::Failed { owner, error: io::Error::Other });
        stand.worker.iterate(NOW, Wall::EPOCH);
    }

    #[test]
    fn an_unspawned_agent_also_loses_its_scratch() {
        let mut stand = fixtures::reach_stand(true);
        let (owner, spawn) = scratch_chat(&mut stand);
        let private = run_directory(&spawn.dir);
        fail_spawn(&mut stand, owner);
        assert!(stand.below.tree.contains_key(private));
        stand.worker.up(NOW, io::Event::Closed { owner });
        settle_reap(&mut stand, None);
        assert!(!stand.below.tree.contains_key(private));
    }

    #[test]
    fn a_confined_start_removes_previous_runs_scratch() {
        let mut stand = fixtures::reach_stand(true);
        for path in [b"scratch".as_slice(), b"scratch/old-run", b"scratch/old-run/program"] {
            stand.below.tree.insert(path.to_vec(), Node::Directory);
        }
        stand.below.tree.insert(b"scratch/old-run/program/file".to_vec(), Node::File(Box::new([1])));
        start(&mut stand);
        let Some(Node::Directory) = stand.below.tree.get(b"scratch".as_slice()) else { panic!("the directory exists") };
        assert!(
            stand.below.tree.keys().all(|path| !path.starts_with(b"scratch/") && !path.starts_with(b"trash/scratch-"))
        );
    }

    #[test]
    fn a_confined_run_uses_only_its_private_external_scratch() {
        let (stand, _, spawn, home) = external_chat();
        assert_eq!(spawn.root, EXTERNAL);
        let private = run_directory(&home);
        // The stand checks the mode on each mkdir before completing it.
        for path in [private, home.as_slice()] {
            let Some(Node::Directory) = stand.below.tree.get(path) else {
                panic!("missing external directory: {}", String::from_utf8_lossy(path));
            };
        }
        assert!(!stand.below.tree.contains_key(b"scratch".as_slice()));
        for name in [b"HOME=".as_slice(), b"TMPDIR="] {
            assert!(spawn.env.contains(&[name, &home].concat().into_boxed_slice()));
        }
        assert_rules(&spawn, &rules_with_scratch(rule(EXTERNAL, &spawn.dir, Rights::FULL)));
    }

    #[test]
    fn reaping_sets_aside_external_scratch_in_its_own_trash() {
        let (mut stand, owner, spawn, home) = external_chat();
        let private = run_directory(&home);
        let nested = [home.as_slice(), b"/file"].concat();
        stand.below.tree.insert(nested.clone(), Node::File(Box::new([1])));
        let trash = external_path(b"trash/scratch-");
        let name = nested.strip_prefix(external_path(b"scratch/").as_slice()).unwrap();

        exit_agent(&mut stand, owner, spawn);
        assert!(stand.below.tree.contains_key(private), "exit alone leaves scratch in place");
        reap_agent(&mut stand, owner);
        settle_reap(&mut stand, Some((&trash, name)));
        assert!(!stand.below.tree.contains_key(private));
        assert!(stand.below.tree.keys().all(|path| !path.starts_with(&trash)));
    }

    #[test]
    fn an_unspawned_agent_loses_its_external_scratch() {
        let (mut stand, owner, _, home) = external_chat();
        let private = run_directory(&home);
        let trash = external_path(b"trash/");
        fail_spawn(&mut stand, owner);
        stand.worker.up(NOW, io::Event::Closed { owner });
        settle_reap(&mut stand, None);
        assert!(!stand.below.tree.contains_key(private));
        assert!(stand.below.tree.keys().all(|path| !path.starts_with(&trash)));
    }

    #[test]
    fn start_sweeps_only_this_workers_external_scratch() {
        let mut stand = external_stand();
        for path in [b"scratch".as_slice(), b"scratch/first", b"scratch/first/program", b"scratch/second", b"trash/old"]
        {
            stand.below.tree.insert(external_path(path), Node::Directory);
        }
        stand.below.tree.insert(external_path(b"scratch/first/program/file"), Node::File(Box::new([1])));
        let neighbor = [EXTERNAL_PARENT, b"/other-worker"].concat();
        stand.below.tree.insert(neighbor.clone(), Node::Directory);
        start(&mut stand);
        let entries: Vec<_> =
            stand.below.tree.keys().filter(|path| path.starts_with(EXTERNAL_PARENT)).cloned().collect();
        assert_eq!(
            entries,
            [
                EXTERNAL_PARENT.to_vec(),
                neighbor,
                EXTERNAL_LAYOUT.to_vec(),
                external_path(b"scratch"),
                external_path(b"trash")
            ]
        );
    }
}
