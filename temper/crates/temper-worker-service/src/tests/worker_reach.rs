//! The worker receives the assignment's Items in the same encoding as its link.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the focused worker world inspects the fake filesystem and compares emitted rules"
)]

use super::fixtures::{self, NOW, PROGRAM_PATH, PROGRAM_VERSION, WorkerStand, machine_path, worker_peers::AgentPeer};
use crate::worker_alone::{Note, SpawnReach};
use jig_domain_host::{self as hub, LinkDown};
use jig_domain_link::{Form, Grant, SourceName};
use jig_protocol_worker_link::Request;
use skein_io::{
    self as io,
    kernel::{Fd, Reach, Rights, Rule, Spawn, Unenforced},
};
use skein_lib::{Duration, List, Queue, Reader, Token, Wall};
use temper_protocol_worker_wire::{
    self as payload,
    v1::{self, Record},
};
use temper_worker_domain::{self as root, checkout::git};
use temper_worker_protocol_git_world::io::Node;

const WORKER: Fd = Fd::new(9);
const MACHINE: Fd = Fd::new(10);
const PROGRAMS: Fd = Fd::new(11);
const DUMP: &[u8] = b"TEMPER_INTERNAL_DUMP_LLM=/diagnostics";

fn settle(stand: &mut WorkerStand) {
    for _ in 0_u16..1000 {
        if !stand.turn() {
            assert!(stand.worker.git_ready());
            return;
        }
    }
    panic!("the worker's steps settle");
}

fn reach_note(stand: &mut WorkerStand) -> Note {
    let mut reach = None;
    while let Some(note) = stand.worker.notes().pop() {
        if let Note::AgentReach { .. } = note {
            assert!(reach.replace(note).is_none(), "one journal line per agent spawn");
        }
    }
    reach.expect("the run agent spawn is noted")
}

fn assignment(run: u64, confined: bool, workspace: bool, program: bool) -> Request {
    let fixture = if workspace { fixtures::repository_assignment() } else { fixtures::chat_assignment() };
    let Request::Down { down: LinkDown::Assign { mut assignment }, parts } = fixture else {
        panic!("run assignment");
    };
    let spec = &mut assignment.assignment;
    spec.run = Token::new(run);
    if program {
        spec.grants = Box::new([Grant {
            form: Form::Program(SourceName::new(b"alice").unwrap()),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(30),
        }]);
    }
    let parts = if workspace || confined {
        let mut items = if workspace {
            workspace_items(&parts[0].bytes)
        } else {
            v1::Items {
                confined: false,
                files: None,
                offer_answers: false,
                check_offer_way: false,
                read_goals: false,
                read_offer_wake: false,
                documents: None,
                repositories: List::with_capacity(0),
                rerun: None,
                hook_timeout_max_seconds: 3600,
            }
        };
        items.confined = confined;
        spec.workspace = Some(hub::Workspace { workstream: run, items: Token::new(1) });
        // Request saving even for mode-only Items; they must not enable it.
        spec.save = true;
        Box::from([jig_protocol_worker_wire::Part { token: Token::new(1), bytes: payload::items(&items) }])
    } else {
        Box::default()
    };
    Request::Down { down: LinkDown::Assign { assignment }, parts }
}

fn workspace_items(bytes: &[u8]) -> v1::Items {
    let mut items = v1::Items::decode(&fixtures::wire_limits(), &mut Reader::new(bytes)).unwrap();
    let [app]: [v1::Repository; 1] = items.repositories.into_boxed().into_vec().try_into().unwrap();
    let reference = v1::Repository {
        tag: 4,
        name: b"reference".as_slice().into(),
        remote: b"https://forge.example/acme/reference.git".as_slice().into(),
        save: None,
        access: v1::Access::ReadOnly,
        ..app.clone()
    };
    items.repositories = List::with_capacity(2);
    items.repositories.push(app).unwrap();
    items.repositories.push(reference).unwrap();
    items.documents = Some(v1::DocumentsItem {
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

fn entrance(stand: &mut WorkerStand, record: Request) -> Queue<root::Request> {
    stand.worker.link(NOW, record);
    let entered = stand.worker.engine.pop().expect("received the assignment");
    let mut out = Queue::uncapped();
    root::step(&mut stand.worker.root, &stand.worker.env, entered, &mut out);
    out
}

fn complete_make(stand: &mut WorkerStand, owner: Token, op: git::Op) -> git::Done {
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
fn finish_checkout(stand: &mut WorkerStand, mut out: Queue<root::Request>) -> (Token, [Token; 2]) {
    use git::{Commit, Done, Op};
    let mut clones = Vec::new();
    while let Some(request) = out.pop() {
        let event = match request {
            root::Request::Io { owner, op, .. } => {
                let done = match op {
                    Op::Look { .. } => Done::Looked { holds: false },
                    Op::Fetch { .. } => Done::Fetched { commit: Commit::new([1; 32]) },
                    Op::Clone { at, store, .. } => {
                        clones.push((at, store));
                        Done::Succeeded
                    }
                    Op::Documents { .. } => Done::DocumentFiles { files: Box::new([]) },
                    make @ Op::Make { .. } => complete_make(stand, owner, make),
                    Op::Reds { .. }
                    | Op::Create { .. }
                    | Op::Counts { .. }
                    | Op::Point { .. }
                    | Op::Pack { .. }
                    | Op::Store { .. }
                    | Op::Keep { .. }
                    | Op::CheckOut { .. } => Done::Succeeded,
                    other => panic!("unexpected prepare operation: {other:?}"),
                };
                root::Event::Done { owner, done }
            }
            root::Request::Decode { agent, run, start } => {
                crate::worker_route::decoded(agent, run, *start, &fixtures::worker_agent())
            }
            request => {
                stand.worker.route(request);
                continue;
            }
        };
        root::step(&mut stand.worker.root, &stand.worker.env, event, &mut out);
    }
    let [(app, app_store), (reference, reference_store)] = clones.as_slice() else { panic!("two clones") };
    assert_eq!((app.repository.as_ref(), reference.repository.as_ref()), (b"app".as_slice(), b"reference".as_slice()));
    assert_eq!(app.workspace, reference.workspace);
    assert_ne!(app_store, reference_store);
    (app.workspace, [*app_store, *reference_store])
}

fn rule(root: Fd, path: impl AsRef<[u8]>, rights: Rights) -> Rule {
    Rule { root, path: path.as_ref().into(), rights }
}

fn stock_rules(scratch: &[u8]) -> Vec<Rule> {
    vec![
        rule(MACHINE, "usr", Rights::READ_EXECUTE),
        rule(MACHINE, "etc/ssl", Rights::READ_EXECUTE),
        rule(MACHINE, "dev/null", Rights::READ_WRITE_FILE),
        rule(MACHINE, "dev/zero", Rights::READ_WRITE_FILE),
        rule(MACHINE, "dev/full", Rights::READ_WRITE_FILE),
        rule(MACHINE, "dev/random", Rights::READ_WRITE_FILE),
        rule(MACHINE, "dev/urandom", Rights::READ_WRITE_FILE),
        rule(MACHINE, "proc", Rights::READ),
        rule(MACHINE, "config/root.der", Rights::READ),
        rule(MACHINE, "events/trace", Rights::READ_WRITE_FILE),
        rule(MACHINE, "fetched/rg", Rights::READ_EXECUTE),
        rule(WORKER, "agent/temper", Rights::READ_EXECUTE),
        rule(WORKER, "agent/agent.json", Rights::READ),
        rule(WORKER, scratch, Rights::FULL),
    ]
}

fn workspace_rules((id, [app, reference]): (Token, [Token; 2])) -> [Rule; 7] {
    let id = id.raw();
    [
        rule(WORKER, format!("workspaces/{id}/app"), Rights::FULL),
        rule(WORKER, format!("workspaces/{id}/reference"), Rights::READ_EXECUTE),
        rule(WORKER, format!("workspaces/{id}/docs"), Rights::FULL),
        rule(WORKER, format!("gitdirs/{id}/app/objects"), Rights::READ),
        rule(WORKER, format!("gitdirs/{id}/reference/objects"), Rights::READ),
        rule(WORKER, format!("stores/{}/objects", app.raw()), Rights::READ),
        rule(WORKER, format!("stores/{}/objects", reference.raw()), Rights::READ),
    ]
}

fn assert_confined(stand: &WorkerStand, spawn: &Spawn, program: Option<&[u8]>, extra: &[Rule]) {
    assert!(
        spawn.dir.starts_with(b"scratch/run-") && spawn.dir.ends_with(b"/scratch"),
        "confined cwd: {:?}",
        spawn.dir
    );
    let reach = spawn.reach.as_ref().expect("confined run");
    assert_eq!(reach.abi, Reach::ABI);
    let mut expected = stock_rules(&spawn.dir);
    expected.extend_from_slice(extra);
    let mut env = vec![DUMP.into()];
    for name in [b"HOME=/worker/".as_slice(), b"TMPDIR=/worker/"] {
        env.push([name, &spawn.dir].concat().into_boxed_slice());
    }
    env.push(b"SMITH_REACH=1".as_slice().into());
    let Some(Node::Directory) = stand.below.tree.get(spawn.dir.as_ref()) else { panic!("private cwd") };
    let files = [run_directory(&spawn.dir), b"/program"].concat();
    if let Some(program) = program {
        expected.extend([
            rule(PROGRAMS, "alice", Rights::FULL_BUT_EXECUTE),
            rule(MACHINE, &program[1..], Rights::READ_EXECUTE),
            rule(WORKER, &files, Rights::FULL_BUT_EXECUTE),
        ]);
        let Some(Node::Directory) = stand.below.tree.get(&files) else { panic!("private program files") };
        env.push([b"SMITH_PROGRAM_FILES=/worker/".as_slice(), &files].concat().into_boxed_slice());
    } else {
        assert!(!stand.below.tree.contains_key(&files));
    }
    assert_eq!(spawn.env.as_ref(), env, "only the attempt's stock bindings");
    assert_eq!(reach.rules.len(), expected.len(), "no broad or foreign grants: {:?}", reach.rules);
    for rule in expected {
        assert!(reach.rules.contains(&rule), "missing grant: {rule:?}");
    }
}

fn assert_plain(spawn: &Spawn) {
    assert_eq!(spawn.dir.as_ref(), b".");
    assert_eq!(spawn.env.as_ref(), [Box::from(DUMP)]);
    assert!(spawn.reach.is_none());
}

fn observe(stand: &mut WorkerStand, run: u64, confined: bool) -> (Token, Spawn) {
    stand.expect_reach = Some(confined);
    let (owner, spawn) = fixtures::run_agent_spawn(stand);
    assert_eq!(spawn.program.as_ref(), fixtures::PINNED_TEMPER);
    let Note::AgentReach { run: number, attempt, reach } = reach_note(stand) else { panic!("mode note") };
    assert_eq!((number, attempt), (run, 2));
    match reach {
        SpawnReach::Unconfined => assert!(!confined),
        SpawnReach::Confined { paths } => {
            let rules = &spawn.reach.as_ref().unwrap().rules;
            assert_eq!(paths.len(), rules.len());
            for (path, rule) in paths.iter().zip(rules) {
                let prefix: &[u8] = if rule.root == MACHINE {
                    b"/".as_slice()
                } else if rule.root == PROGRAMS {
                    b"/programs/"
                } else {
                    b""
                };
                assert_eq!(path.path.as_ref(), [prefix, rule.path.as_ref()].concat());
                assert_eq!(path.rights, rule.rights);
            }
        }
    }
    (owner, spawn)
}

fn run_directory(home: &[u8]) -> &[u8] {
    home.strip_suffix(b"/scratch").expect("scratch is in the run directory")
}

fn launch(stand: &mut WorkerStand, owner: Token, spawn: Spawn) {
    let agent = stand.worker.process_owner(owner).unwrap();
    stand.worker.io().push(io::Request::Spawn { owner, spawn });
    let _peer = AgentPeer::launch_on_stand(stand, &fixtures::worker_agent(), agent);
}

fn exit_and_reap(stand: &mut WorkerStand, owner: Token, private: Option<&[u8]>) {
    use fixtures::worker_peers::{AGENT_ERROR, AGENT_INPUT, AGENT_OUTPUT};
    stand.worker.up(NOW, io::Event::Exited { owner, exit: io::kernel::Exit::Code(1) });
    stand.worker.iterate(NOW, Wall::EPOCH);
    if let Some(private) = private {
        assert!(stand.below.tree.contains_key(private), "exit is not the reap proof");
    }
    for owner in [AGENT_INPUT, AGENT_OUTPUT, AGENT_ERROR, owner] {
        stand.worker.up(NOW, io::Event::Closed { owner });
    }
    while stand.worker.io().pop().is_some() {} // The fake served every pipe terminal above.
    settle(stand);
    if let Some(private) = private {
        assert!(!stand.below.tree.keys().any(|entry| entry.starts_with(private)), "the reaped run's files are gone");
    }
}

fn assert_refusal(stand: &mut WorkerStand, run: u64, workspace: bool, cause: &[u8]) {
    let mut out = entrance(stand, assignment(run, true, workspace, false));
    let Some(note @ root::Request::FenceRefused { .. }) = out.pop() else { panic!("fence refusal note") };
    stand.worker.route(note);
    let why = [b"this worker cannot enforce the confinement fence: ".as_slice(), cause].concat();
    assert_eq!(stand.worker.notes().pop(), Some(Note::FenceRefused { run, attempt: 2, why: why.as_slice().into() }));
    let Some(root::Request::Answer { answer, preparation: None, .. }) = out.pop() else {
        panic!("invalid start answer")
    };
    let bound = usize::try_from(stand.worker.env.limits.host.detail_bytes).unwrap().min(why.len());
    assert_eq!(
        answer.ending,
        hub::Ending::Refused(hub::Refusal::Invalid(hub::Invalid::Start {
            cause: hub::StartCause::Other,
            why: why[..bound].into(),
        }))
    );
    assert!(out.is_empty(), "refused before checkout or process requests");
    assert_eq!(stand.worker.root.host().hosted(), 0);
}

#[test]
fn startup_notes_a_small_memlock_budget_once() {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.start_memlock(Some(crate::Memlock {
        limit_bytes: 378_880,
        own_ring_bytes: 73_728,
        agent_ring_bytes: 139_264,
    }));
    settle(&mut stand);
    let expected = Note::Memlock { limit_kib: 370, agents: 2, slots: 3 };
    assert_eq!(stand.worker.notes().iter().filter(|note| **note == expected).count(), 1);
    assert!(stand.worker.notes().iter().any(|note| *note == Note::FenceReady));
    stand.worker.notes().clear();
    settle(&mut stand);
    assert!(stand.worker.notes().is_empty());
}

#[test]
fn startup_without_a_memlock_budget_is_quiet_about_it() {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.start_memlock(None);
    settle(&mut stand);
    fixtures::read_no_cp(&mut stand.worker);
    assert_eq!(stand.worker.notes().pop(), Some(Note::FenceReady));
    assert_eq!(stand.worker.notes().pop(), Some(Note::ReachPath { path: b"/opt/tools".as_slice().into() }));
    assert!(stand.worker.notes().is_empty());
}

#[test]
fn unavailable_stock_fence_refuses_true_before_checkout_and_then_serves_false() {
    for (preparation, probe) in [
        (Some(b"stock machine path overlaps data".as_slice()), None),
        (None, Some(Unenforced::Absent)),
        (Some(Unenforced::Unsupported.to_string().as_bytes()), None),
    ] {
        let mut stand = fixtures::reach_stand(preparation);
        let cause = match probe {
            Some(why) => {
                stand.worker.restrict_failed(why);
                why.to_string().into_bytes()
            }
            None => preparation.unwrap().to_vec(),
        };
        stand.worker.dump_llm(b"/diagnostics");
        settle(&mut stand);
        assert!(
            stand.worker.notes().iter().any(|note| *note == Note::FenceUnavailable { why: cause.as_slice().into() })
        );
        stand.worker.notes().clear();
        assert_refusal(&mut stand, 7, true, &cause);
        assert_refusal(&mut stand, 8, false, &cause);
        let checkout = entrance(&mut stand, assignment(9, false, true, true));
        finish_checkout(&mut stand, checkout);
        let (owner, spawn) = observe(&mut stand, 9, false);
        assert_plain(&spawn);
        assert!(!stand.below.tree.keys().any(|entry| entry.starts_with(b"scratch/")));
        launch(&mut stand, owner, spawn);
        exit_and_reap(&mut stand, owner, None);
        assert!(stand.worker.agents_ended());
    }
}

#[test]
fn each_mode_survives_an_opposite_assignment_while_live_and_preparing() {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.dump_llm(b"/diagnostics");
    settle(&mut stand);
    assert!(stand.worker.notes().iter().any(|note| *note == Note::FenceReady));
    assert!(stand.worker.notes().iter().any(|note| *note == Note::ReachPath { path: b"/opt/tools".as_slice().into() }));
    for (first, before) in [(7, false), (10, true)] {
        // The worker never hears the policy edit: only later Items differ.
        stand.worker.link(NOW, assignment(first, before, false, true));
        let (old, spawn) = observe(&mut stand, first, before);
        let private = if before {
            assert_confined(&stand, &spawn, Some(PROGRAM_VERSION), &[]);
            let private = run_directory(&spawn.dir).to_vec();
            stand.below.tree.insert([private.as_slice(), b"/program/instructions"].concat(), Node::File(Box::new([7])));
            Some(private)
        } else {
            assert_plain(&spawn);
            assert!(stand.below.tree.keys().all(|entry| !entry.starts_with(b"scratch/")));
            None
        };
        launch(&mut stand, old, spawn);
        let checkout = entrance(&mut stand, assignment(first + 1, before, true, false));
        assert!(
            checkout.iter().any(|event| {
                let root::Request::Io { .. } = event else { return false };
                true
            }),
            "preparation is in flight"
        );
        stand.worker.link(NOW, assignment(first + 2, !before, false, true));
        let (new, spawn) = observe(&mut stand, first + 2, !before);
        let new_files = if before {
            assert_plain(&spawn);
            None
        } else {
            assert_confined(&stand, &spawn, Some(PROGRAM_VERSION), &[]);
            Some(run_directory(&spawn.dir).to_vec())
        };
        let workspace = finish_checkout(&mut stand, checkout);
        let (prepared, resumed) = observe(&mut stand, first + 1, before);
        let prepared_files = if before {
            assert_confined(&stand, &resumed, None, &workspace_rules(workspace));
            Some(run_directory(&resumed.dir).to_vec())
        } else {
            assert_plain(&resumed);
            None
        };
        assert!(stand.worker.root.host().is_hosting(Token::new(first), Token::new(2)));
        assert!(stand.worker.process_owner(old).is_some(), "the admitted agent is still live");
        assert!(stand.below.tree.keys().all(|entry| !entry.starts_with(b"caches")));
        exit_and_reap(&mut stand, old, private.as_deref());
        for path in [new_files.as_deref(), prepared_files.as_deref()].into_iter().flatten() {
            assert!(stand.below.tree.contains_key(path), "retiring the old run keeps the other attempts' files");
        }
        launch(&mut stand, new, spawn);
        exit_and_reap(&mut stand, new, new_files.as_deref());
        fail_spawn(&mut stand, prepared);
        settle(&mut stand);
        assert!(stand.worker.agents_ended());
        assert!(stand.below.tree.keys().all(|entry| !entry.starts_with(b"scratch/")));
        for run in first..first + 3 {
            stand.worker.link(
                NOW,
                Request::Down {
                    down: LinkDown::Acknowledge { run: Token::new(run), attempt: Token::new(2) },
                    parts: Box::new([]),
                },
            );
        }
        settle(&mut stand);
    }
}

fn assert_no_spawn_note(stand: &mut WorkerStand) {
    for note in stand.worker.notes().iter() {
        if let Note::AgentReach { .. } = note {
            panic!("unexpected launch: {note:?}");
        }
    }
}

fn fail_spawn(stand: &mut WorkerStand, owner: Token) {
    stand
        .worker
        .up(NOW, io::Event::Failed { owner, error: io::Error::Reach(Unenforced::Rule { index: 0, errno: 2_i32 }) });
    stand.worker.up(NOW, io::Event::Closed { owner });
}

#[test]
fn a_later_reached_spawn_failure_never_falls_back_and_reaps_its_files() {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.dump_llm(b"/diagnostics");
    settle(&mut stand);
    stand.worker.link(NOW, assignment(7, true, false, true));
    let (owner, spawn) = observe(&mut stand, 7, true);
    assert_confined(&stand, &spawn, Some(PROGRAM_VERSION), &[]);
    let private = run_directory(&spawn.dir);
    fail_spawn(&mut stand, owner);
    settle(&mut stand);
    assert!(stand.worker.agents_ended());
    assert!(!stand.below.tree.contains_key(private));
    assert!(stand.worker.notes().iter().any(|note| *note
        == Note::FenceSpawnFailed {
            run: 7,
            attempt: 2,
            path: Some(b"/usr".as_slice().into()),
            why: Unenforced::Rule { index: 0, errno: 2_i32 },
        }));
    let Some(hub::LinkUp::Answer { run, attempt, answer }) = stand.worker.root.host().answer_at(0) else {
        panic!("the failed agent has a terminal answer");
    };
    assert_eq!((run.raw(), attempt.raw()), (7, 2));
    let hub::Ending::Failed { failure: hub::Failure::Agent(_), .. } = &answer.ending else {
        panic!("a reached spawn failure ends as agent failed, not invalid start: {:?}", answer.ending);
    };
    assert_no_spawn_note(&mut stand);
}

#[test]
fn a_no_room_start_is_noted_once_for_its_attempt() {
    use fixtures::worker_peers::{AGENT_CHILD, AGENT_ERROR, AGENT_INPUT, AGENT_OUTPUT};
    use skein_lib::stream;
    use smith_host_domain::process::NO_ROOM_EXIT;

    const RUN: u64 = 7;
    const ATTEMPT: u64 = 2; // The chat assignment's attempt.
    let mut stand = fixtures::reach_stand(None);
    settle(&mut stand);
    stand.worker.link(NOW, assignment(RUN, false, false, false));
    let (owner, _) = fixtures::run_agent_spawn(&mut stand);
    stand.worker.notes().clear();
    stand.worker.up(
        NOW,
        io::Event::Spawned { owner, child: AGENT_CHILD, pipes: Box::new([AGENT_INPUT, AGENT_OUTPUT, AGENT_ERROR]) },
    );
    stand.worker.up(NOW, io::Event::Stream { owner: AGENT_OUTPUT, up: stream::Up::End });
    stand.worker.up(NOW, io::Event::Exited { owner, exit: io::kernel::Exit::Code(NO_ROOM_EXIT) });
    for owner in [AGENT_INPUT, AGENT_OUTPUT, AGENT_ERROR, owner] {
        stand.worker.up(NOW, io::Event::Closed { owner });
    }
    stand.worker.io().clear(); // The fake served the pipe and process terminals above.
    settle(&mut stand);
    assert_eq!(stand.worker.notes().pop(), Some(Note::AgentNoRoom { run: RUN, attempt: ATTEMPT }));
    assert!(stand.worker.notes().is_empty(), "the failed start has one journal note");
}

fn set_program_link(stand: &mut WorkerStand, target: &[u8]) {
    stand.below.tree.insert(machine_path(PROGRAM_PATH), Node::Link(target.into()));
}

fn start_with_program(stand: &mut WorkerStand, run: u64, executable: &[u8]) {
    stand.worker.link(NOW, assignment(run, true, false, true));
    let (owner, spawn) = observe(stand, run, true);
    // Exact equality of the sets of rules also rules out an old program grant.
    assert_confined(stand, &spawn, Some(executable), &[]);
    let private = run_directory(&spawn.dir).to_vec();
    launch(stand, owner, spawn);
    exit_and_reap(stand, owner, Some(&private));
}

fn program_stand() -> WorkerStand {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.dump_llm(b"/diagnostics");
    settle(&mut stand);
    stand.worker.notes().clear();
    stand
}

#[test]
fn a_moved_program_link_changes_the_next_attempts_rule_and_note() {
    let mut stand = program_stand();
    start_with_program(&mut stand, 7, PROGRAM_VERSION);
    let next = b"/home/u/.local/share/claude/versions/2";
    stand.below.tree.insert(machine_path(next), Node::File(Box::new([])));
    set_program_link(&mut stand, next);
    start_with_program(&mut stand, 8, next);
}

#[test]
fn the_program_walk_resolves_relative_absolute_and_parent_links() {
    for (target, version) in [
        (b"../share/./claude//versions/1".as_slice(), PROGRAM_VERSION),
        (b"/../../home/u/.local/share/claude/versions/1", PROGRAM_VERSION),
        (b"../lib/bin", b"/home/u/lib/bin/claude"),
    ] {
        let mut stand = program_stand();
        if version == PROGRAM_VERSION {
            set_program_link(&mut stand, target);
        } else {
            stand.below.tree.remove(&machine_path(PROGRAM_PATH));
            stand.below.tree.insert(machine_path(b"/home/u/.local/bin"), Node::Link(target.into()));
            for path in [b"/home/u/lib".as_slice(), b"/home/u/lib/bin"] {
                stand.below.tree.insert(machine_path(path), Node::Directory);
            }
            stand.below.tree.insert(machine_path(version), Node::File(Box::new([])));
        }
        start_with_program(&mut stand, 7, version);
    }
}

#[test]
fn a_program_already_covered_by_a_stock_rule_is_still_named_in_the_note() {
    let mut stand = program_stand();
    let program = b"/usr/bin/claude";
    for directory in [b"/usr".as_slice(), b"/usr/bin"] {
        stand.below.tree.insert(machine_path(directory), Node::Directory);
    }
    stand.below.tree.insert(machine_path(program), Node::File(Box::new([])));
    set_program_link(&mut stand, program);
    stand.expect_reach = Some(true);
    stand.worker.link(NOW, assignment(7, true, false, true));
    let (owner, spawn) = fixtures::run_agent_spawn(&mut stand);
    let reach = spawn.reach.as_ref().unwrap();
    assert!(reach.rules.contains(&rule(MACHINE, b"usr", Rights::READ_EXECUTE)));
    assert!(!reach.rules.contains(&rule(MACHINE, b"usr/bin/claude", Rights::READ_EXECUTE)));
    let Note::AgentReach { run: 7, attempt: 2, reach: SpawnReach::Confined { paths } } = reach_note(&mut stand) else {
        panic!("the confined attempt is noted");
    };
    assert!(paths.iter().any(|grant| grant.path.as_ref() == program && grant.rights == Rights::READ_EXECUTE));
    let private = run_directory(&spawn.dir).to_vec();
    launch(&mut stand, owner, spawn);
    exit_and_reap(&mut stand, owner, Some(&private));
}

fn assert_program_refused(stand: &mut WorkerStand, run: u64, reached: &[u8], why: &[u8]) {
    stand.worker.notes().clear();
    let spawns = stand.below.spawns;
    let open = stand.below.open_files();
    stand.worker.link(NOW, assignment(run, true, false, true));
    for _ in 0_u16..1000 {
        stand.worker.iterate(NOW, Wall::EPOCH);
        for submit in stand.worker.submitted().iter() {
            if let io::kernel::Op::MakeDirectory { .. } = &submit.kind {
                panic!("no run directory before resolution");
            }
        }
        stand.drain();
        if !stand.input() && !stand.worker.work_pending(NOW) {
            break;
        }
    }
    assert_eq!(stand.below.spawns, spawns, "no spawn after a refused walk");
    assert_eq!(stand.below.open_files(), open, "the walk released every temporary descriptor");
    assert!(stand.worker.agents_ended());
    let expected = [b"program path ", PROGRAM_PATH, b" reached ", reached, b": ", why].concat();
    let Some(hub::LinkUp::Answer { run: number, attempt, answer }) = stand.worker.root.host().answer_at(0) else {
        panic!("the refused program has a terminal answer");
    };
    assert_eq!((number.raw(), attempt.raw()), (run, 2));
    let hub::Ending::Failed { failure: hub::Failure::Agent(hub::AgentFailure::Unstarted), detail, .. } = &answer.ending
    else {
        panic!("a refused program ends as agent failed: {:?}", answer.ending);
    };
    assert_eq!(detail.as_ref(), expected);
    assert_no_spawn_note(stand);
    assert_eq!(
        stand
            .worker
            .notes()
            .iter()
            .filter(
                |note| **note == Note::FencePlanFailed { run, attempt: 2, detail: expected.clone().into_boxed_slice() }
            )
            .count(),
        1,
        "the journal names the same refusal once"
    );
}

#[test]
fn bad_program_targets_refuse_only_the_attempt() {
    for (target, reached, why) in [
        (
            b"/home/u/.local/share/claude/versions/3".as_slice(),
            b"/home/u/.local/share/claude/versions/3".as_slice(),
            b"no such file or directory".as_slice(),
        ),
        (b"/home/u/.local/share/claude/versions", b"/home/u/.local/share/claude/versions", b"not a regular file"),
        (b"/worker/tool", b"/worker/tool", b"in a protected worker directory /worker"),
        (b"/config/tool", b"/config/tool", b"in a protected worker directory /config"),
        (b"/data/tool", b"/data/tool", b"in a protected worker directory /data"),
        (b"/programs/tool", b"/programs/tool", b"in a protected worker directory /programs"),
        (b"/home/u/.local/share/claude/versions/1/", PROGRAM_VERSION, b"not a directory"),
    ] {
        let mut stand = program_stand();
        for directory in [b"/worker".as_slice(), b"/config", b"/data", b"/programs"] {
            let path = machine_path(directory);
            stand.below.tree.insert(path.clone(), Node::Directory);
            stand.below.tree.insert([&path[..], b"/tool"].concat(), Node::File(Box::new([])));
        }
        set_program_link(&mut stand, target);
        assert_program_refused(&mut stand, 7, reached, why);
        set_program_link(&mut stand, PROGRAM_VERSION);
        start_with_program(&mut stand, 8, PROGRAM_VERSION);
    }
}

#[test]
fn the_program_walk_follows_40_links_but_not_the_link_that_closes_the_loop() {
    let mut stand = program_stand();
    set_program_link(&mut stand, b"step-1");
    for step in 1_u8..40 {
        let path = machine_path(format!("/home/u/.local/bin/step-{step}").as_bytes());
        let target = if step == 39 {
            PROGRAM_VERSION.into()
        } else {
            format!("step-{}", step + 1).into_bytes().into_boxed_slice()
        };
        stand.below.tree.insert(path, Node::Link(target));
    }
    start_with_program(&mut stand, 7, PROGRAM_VERSION);
    stand.worker.link(
        NOW,
        Request::Down {
            down: LinkDown::Acknowledge { run: Token::new(7), attempt: Token::new(2) },
            parts: Box::new([]),
        },
    );
    stand.below.tree.insert(machine_path(b"/home/u/.local/bin/step-39"), Node::Link(b"step-40".as_slice().into()));
    stand.below.tree.insert(machine_path(b"/home/u/.local/bin/step-40"), Node::Link(b"claude".as_slice().into()));
    assert_program_refused(&mut stand, 8, b"/home/u/.local/bin/step-40", b"more than 40 symbolic links");
    set_program_link(&mut stand, PROGRAM_VERSION);
    start_with_program(&mut stand, 9, PROGRAM_VERSION);
}

#[test]
fn a_confined_start_without_a_program_source_does_not_read_the_program_path() {
    let mut stand = program_stand();
    set_program_link(&mut stand, b"missing");
    let reads = stand.below.read_links;
    stand.worker.link(NOW, assignment(7, true, false, false));
    let (owner, spawn) = observe(&mut stand, 7, true);
    assert_eq!(stand.below.read_links, reads);
    assert_confined(&stand, &spawn, None, &[]);
    let private = run_directory(&spawn.dir).to_vec();
    launch(&mut stand, owner, spawn);
    exit_and_reap(&mut stand, owner, Some(&private));
}

fn fail_mkdir(stand: &mut WorkerStand, directory: &[u8]) {
    for _ in 0_u16..1000 {
        stand.worker.iterate(NOW, Wall::EPOCH);
        let position = stand.worker.submitted().iter().position(|submit| {
            let io::kernel::Op::MakeDirectory { name, .. } = &submit.kind else { return false };
            name.as_ref() == directory
        });
        if let Some(index) = position {
            stand.below.script.file_failure = Some((
                stand.below.file_calls.checked_add(u32::try_from(index).unwrap()).unwrap().checked_add(1).unwrap(),
                io::kernel::Error::Permission,
            ));
            stand.drain();
            return;
        }
        stand.drain();
        assert!(stand.input() || stand.worker.work_pending(NOW), "a directory is in preparation");
    }
    panic!("the requested directory was not prepared");
}

#[test]
fn a_scratch_parent_failure_leaves_the_worker_open_for_plain_starts() {
    let mut stand = fixtures::reach_stand(None);
    stand.worker.dump_llm(b"/diagnostics");
    fail_mkdir(&mut stand, b"scratch");
    settle(&mut stand);
    let why = b"could not prepare worker-local scratch: Permission";
    assert!(stand.worker.notes().iter().any(|note| *note == Note::FenceUnavailable { why: why.as_slice().into() }));
    stand.worker.notes().clear();
    assert_refusal(&mut stand, 7, false, why);
    stand.worker.link(NOW, assignment(8, false, false, true));
    let (owner, spawn) = observe(&mut stand, 8, false);
    assert_plain(&spawn);
    launch(&mut stand, owner, spawn);
    exit_and_reap(&mut stand, owner, None);
}

#[test]
fn failing_to_prepare_program_files_cleans_up_without_spawning() {
    let mut stand = fixtures::reach_stand(None);
    settle(&mut stand);
    stand.worker.notes().clear();
    stand.worker.link(NOW, assignment(7, true, false, true));
    fail_mkdir(&mut stand, b"program");
    assert!(stand.below.tree.keys().any(|path| path.starts_with(b"scratch/run-") && path.ends_with(b"/scratch")));
    stand.expect_reach = Some(true);
    settle(&mut stand);
    assert!(stand.worker.agents_ended());
    assert!(!stand.below.tree.keys().any(|path| path.starts_with(b"scratch/")));
    assert_no_spawn_note(&mut stand);
}

#[test]
fn startup_sweeps_leftover_private_files_without_creating_a_cache() {
    let mut stand = fixtures::reach_stand(None);
    for path in [b"scratch".as_slice(), b"scratch/old-run", b"scratch/old-run/program"] {
        stand.below.tree.insert(path.to_vec(), Node::Directory);
    }
    stand.below.tree.insert(b"scratch/old-run/program/file".to_vec(), Node::File(Box::new([1])));
    settle(&mut stand);
    let Some(Node::Directory) = stand.below.tree.get(b"scratch".as_slice()) else { panic!("scratch parent") };
    assert!(stand.below.tree.keys().all(|path| !path.starts_with(b"scratch/") && !path.starts_with(b"caches")));
}
